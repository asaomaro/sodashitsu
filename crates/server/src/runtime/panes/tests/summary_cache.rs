use super::*;
use crate::runtime::{
    agent_summary::{
        Input as SummaryInput, Mode, Plan,
        record::{Key, Settings},
    },
    lifecycle::ClientLease,
};
use sodashitsu_agent_observation::Request as Location;
use sodashitsu_agent_usage::Sources;
use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
};

fn settings() -> Settings {
    Settings {
        engine: Engine::Codex,
        model: "summary-test-model".to_owned(),
        effort: "medium".to_owned(),
    }
}

fn row(role: &str, text: &str) -> String {
    json!({"message":{"role":role,"content":text}}).to_string() + "\n"
}

fn append(path: &Path, content: &str) {
    fs::OpenOptions::new()
        .append(true)
        .open(path)
        .unwrap()
        .write_all(content.as_bytes())
        .unwrap();
}

async fn report(f: &AgentHttpFixture, pane: Uuid, engine: Engine, id: &str) {
    let (socket, mut request) = child_scope(&f.server, &f.secret(), pane).await;
    request.operation = start(engine, id);
    assert_eq!(
        invoke(&socket, &request).await,
        Reply::ReportAccepted(request.target)
    );
}

async fn fixture() -> (AgentHttpFixture, PathBuf, ClientLease, Location) {
    let f = AgentHttpFixture::new().await;
    let home = f.root.join("summary-fixture-home");
    let directory = home.join(".claude/projects/selected");
    fs::create_dir_all(&directory).unwrap();
    let source = directory.join(format!("{A_SESSION}.jsonl"));
    fs::write(&source, row("user", "入力") + &row("assistant", "応答")).unwrap();
    let shared = &f.server.shared;
    let lease = shared.clients.register(&shared.auth, f.secret()).unwrap();
    shared
        .agent_usage
        .fixture_sources(Sources::new(Some(home), None, None));
    report(&f, f.pane, Engine::Claude, A_SESSION).await;
    let target = Location::new(f.workspace, f.pane, f.run).unwrap();
    (f, source, lease, target)
}

async fn plan(f: &AgentHttpFixture, lease: &ClientLease, target: Location, mode: Mode) -> Plan {
    let shared = f.server.shared.clone();
    shared
        .agent_summaries
        .prepare(shared.clone(), lease, target, mode)
        .await
        .unwrap()
}

fn generate(plan: Plan) -> SummaryInput {
    let Plan::Generate(input) = plan else {
        panic!("expected a generation request")
    };
    input
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn summary_cache_service_reuses_only_matching_cursor_and_checkpoints_a_filtered_append() {
    let (f, source, lease, target) = fixture().await;
    assert!(matches!(
        plan(&f, &lease, target, Mode::Cached).await,
        Plan::Cached(None)
    ));
    let input = generate(plan(&f, &lease, target, Mode::Update(settings())).await);
    assert_eq!(input.snapshot.messages.len(), 2);
    assert_eq!(input.snapshot.start.offset(), 0);
    assert_eq!(input.previous, None);
    let first = input.complete("保存した要約".to_owned()).await.unwrap();
    assert!(!first.stale && first.publish(|| ()).is_ok());
    assert_eq!(first.record.text, "保存した要約");
    let Plan::Cached(Some(same)) = plan(&f, &lease, target, Mode::Update(settings())).await else {
        panic!("no cache reuse")
    };
    assert_eq!(first.record, same.record);

    append(&source, "{}\n");
    let Plan::Cached(Some(advanced)) = plan(&f, &lease, target, Mode::Update(settings())).await
    else {
        panic!("filtered append unexpectedly needs a model")
    };
    assert_eq!(advanced.record.text, first.record.text);
    assert_eq!(
        advanced.record.cursor.offset(),
        first.record.cursor.offset() + 3
    );
    append(&source, &row("user", "新しい入力"));
    let delta = generate(plan(&f, &lease, target, Mode::Update(settings())).await);
    assert_eq!(delta.snapshot.start, advanced.record.cursor);
    assert_eq!(delta.previous.as_deref(), Some("保存した要約"));
    assert_eq!(delta.snapshot.messages.len(), 1);
    assert_eq!(delta.snapshot.messages[0].text, "新しい入力");
    let saved = delta.complete("更新した要約".to_owned()).await.unwrap();
    assert!(!saved.stale);

    let mut different = settings();
    different.model.push_str("-new");
    let rebuilt = generate(plan(&f, &lease, target, Mode::Update(different)).await);
    assert_eq!(rebuilt.snapshot.start.offset(), 0);
    assert!(rebuilt.previous.is_none());
    rebuilt.complete("別モデルの要約".to_owned()).await.unwrap();
    let forced = generate(plan(&f, &lease, target, Mode::Rebuild(settings())).await);
    assert_eq!(forced.snapshot.start.offset(), 0);
    assert!(forced.previous.is_none());
    drop(forced);
    drop(lease);
    f.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn summary_cache_service_rechecks_the_actual_record_before_replacing_saved_cache() {
    let (f, source, lease, target) = fixture().await;
    let initial = generate(plan(&f, &lease, target, Mode::Update(settings())).await)
        .complete("元の要約".to_owned())
        .await
        .unwrap();
    append(&source, &row("user", "新しい入力"));
    let input = generate(plan(&f, &lease, target, Mode::Update(settings())).await);
    fs::rename(&source, source.with_extension("old")).unwrap();
    fs::write(&source, row("user", "違う同名ファイル")).unwrap();
    assert!(matches!(
        input.complete("入れ替え前の要約".to_owned()).await,
        Err(Error::Conflict)
    ));
    let key = Key {
        engine: Engine::Claude,
        session: SessionId::parse(A_SESSION).unwrap(),
    };
    assert_eq!(
        f.server
            .shared
            .files
            .load_summary_record(key)
            .await
            .unwrap(),
        Some(initial.record)
    );
    assert!(matches!(
        plan(&f, &lease, target, Mode::Cached).await,
        Plan::Cached(None)
    ));
    let new = generate(plan(&f, &lease, target, Mode::Update(settings())).await);
    assert_eq!(new.snapshot.start.offset(), 0);
    assert!(new.previous.is_none());
    drop(new);
    drop(lease);
    f.finish().await;
}

#[derive(Clone, Copy)]
enum Loss {
    Report,
    Run,
    Logout,
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn summary_cache_service_fences_storage_and_result_at_separate_boundaries() {
    use crate::runtime::agent_summary::Point;
    for (point, replaced) in [(Point::BeforeSave, false), (Point::BeforeResult, true)] {
        for loss in [Loss::Report, Loss::Run, Loss::Logout] {
            assert_loss(point, replaced, loss).await;
        }
    }
}

async fn assert_loss(point: crate::runtime::agent_summary::Point, replaced: bool, loss: Loss) {
    use super::pane_question_ws::{Socket, another_cookie};
    use std::time::Duration;
    let (f, source, lease, target) = fixture().await;
    let independent_cookie = another_cookie(&f).await;
    let mut independent = Socket::open(&f, &independent_cookie).await;
    let initial = generate(plan(&f, &lease, target, Mode::Update(settings())).await)
        .complete("古い要約".to_owned())
        .await
        .unwrap();
    append(&source, &row("user", "追加テキスト"));
    let input = generate(plan(&f, &lease, target, Mode::Update(settings())).await);
    let shared = &f.server.shared;
    let key = initial.record.key.clone();
    let (reached, release) = shared.agent_summaries.pause(point);
    let work = tokio::spawn(input.complete("新しい要約".to_owned()));
    tokio::time::timeout(Duration::from_secs(3), reached)
        .await
        .unwrap()
        .unwrap();
    let expected = if replaced {
        "新しい要約"
    } else {
        "古い要約"
    };
    assert_eq!(
        shared
            .files
            .load_summary_record(key.clone())
            .await
            .unwrap()
            .unwrap()
            .text,
        expected
    );
    match loss {
        Loss::Report => report(&f, f.pane, Engine::Claude, "another-summary-source").await,
        Loss::Run => {
            let grant = lease.grant(&shared.auth).unwrap();
            shared
                .panes
                .call(f.secret(), Operation::Stop(f.pane, f.run, grant))
                .await
                .unwrap();
        }
        Loss::Logout => {
            let response = f
                .client
                .post(format!("{}/api/v1/logout", f.server.url()))
                .header("cookie", &f.cookie)
                .send()
                .await
                .unwrap();
            assert!(response.status().is_success());
        }
    }
    release.send(()).unwrap();
    assert!(
        tokio::time::timeout(Duration::from_secs(3), work)
            .await
            .unwrap()
            .unwrap()
            .is_err()
    );
    assert_eq!(
        shared
            .files
            .load_summary_record(key)
            .await
            .unwrap()
            .unwrap()
            .text,
        expected
    );
    assert_eq!(
        independent.call("ping", None).await["result"],
        json!({"pong":true})
    );
    independent.close().await;
    drop(lease);
    f.finish().await;
}

async fn another_source(f: &AgentHttpFixture, id: &str) -> Location {
    let shared = &f.server.shared;
    let created = shared
        .panes
        .call(
            f.secret(),
            Operation::Create {
                cwd: f.root.to_str().unwrap().to_owned(),
                shell: f.root.join("claude").to_str().unwrap().to_owned(),
            },
        )
        .await
        .unwrap();
    let pane = created["pane_id"].as_str().unwrap().parse().unwrap();
    let workspace = created["workspace_id"].as_str().unwrap().parse().unwrap();
    let status = shared
        .panes
        .call(f.secret(), Operation::Status(pane))
        .await
        .unwrap();
    let run = status["run_id"].as_str().unwrap().parse().unwrap();
    let file = f
        .root
        .join("summary-fixture-home/.claude/projects/selected")
        .join(format!("{id}.jsonl"));
    fs::write(file, row("assistant", "別の会話の入力")).unwrap();
    report(f, pane, Engine::Claude, id).await;
    Location::new(workspace, pane, run).unwrap()
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn summary_cache_service_retains_reservations_until_physical_reads_finish() {
    use std::time::Duration;
    use tokio::sync::oneshot;
    const WAIT: Duration = Duration::from_secs(3);
    let (f, _, lease, first) = fixture().await;
    let second = another_source(&f, "summary-source-two").await;
    let third = another_source(&f, "summary-source-three").await;
    let shared = &f.server.shared;
    let service = &shared.agent_summaries;
    let sources = shared.agent_usage.sources();
    let paused_read = || {
        let (opened, ready) = oneshot::channel();
        let (release, resume) = std::sync::mpsc::channel();
        sources.after_conversation_open_for_test(move |_| {
            let _ = opened.send(());
            resume.recv_timeout(WAIT).unwrap();
        });
        (ready, release)
    };
    let prepare = |target, owned: std::sync::Arc<ClientLease>| {
        let shared = shared.clone();
        tokio::spawn(async move {
            let service = shared.agent_summaries.clone();
            service
                .prepare(shared, &owned, target, Mode::Update(settings()))
                .await
        })
    };
    let (opened, first_opened) = oneshot::channel();
    let (cancelled, first_cancelled) = oneshot::channel();
    let (release_first, resume) = std::sync::mpsc::channel();
    sources.after_conversation_open_for_test(move |context| {
        let _ = opened.send(());
        let result = context.wait(Duration::from_secs(8));
        let _ = cancelled.send(result);
        resume.recv_timeout(WAIT).unwrap();
    });
    let old_lease = std::sync::Arc::new(shared.clients.register(&shared.auth, f.secret()).unwrap());
    let old = prepare(first, old_lease.clone());
    tokio::time::timeout(WAIT, first_opened)
        .await
        .unwrap()
        .unwrap();
    let (second_opened, release_second) = paused_read();
    let peer_lease =
        std::sync::Arc::new(shared.clients.register(&shared.auth, f.secret()).unwrap());
    let peer = prepare(second, peer_lease.clone());
    tokio::time::timeout(WAIT, second_opened)
        .await
        .unwrap()
        .unwrap();
    old.abort();
    assert!(old.await.err().unwrap().is_cancelled());
    assert!(
        tokio::time::timeout(Duration::from_secs(1), first_cancelled)
            .await
            .expect("caller cancellation must reach the live file reader before its own deadline")
            .unwrap()
            .is_err()
    );
    assert!(old_lease.grant(&shared.auth).is_ok());
    release_second.send(()).unwrap();
    let peer = generate(
        tokio::time::timeout(WAIT, peer)
            .await
            .unwrap()
            .unwrap()
            .unwrap(),
    );
    for target in [first, third] {
        assert!(matches!(
            service
                .prepare(shared.clone(), &lease, target, Mode::Update(settings()))
                .await,
            Err(Error::Busy)
        ));
    }
    release_first.send(()).unwrap();
    let next = tokio::time::timeout(WAIT, async {
        loop {
            let result = service
                .prepare(shared.clone(), &lease, first, Mode::Update(settings()))
                .await;
            match result {
                Err(Error::Busy) => tokio::time::sleep(Duration::from_millis(10)).await,
                result => break result.unwrap(),
            }
        }
    })
    .await
    .unwrap();
    assert!(matches!(next, Plan::Generate(_)));
    drop(next);
    drop(peer);
    drop(old_lease);
    drop(peer_lease);
    drop(lease);
    f.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn summary_cache_cancelled_prepare_keeps_the_previous_filtered_checkpoint() {
    use crate::runtime::agent_summary::Point;
    use std::{sync::Arc, time::Duration};
    const WAIT: Duration = Duration::from_secs(3);
    let (f, source, lease, target) = fixture().await;
    let lease = Arc::new(lease);
    let initial = generate(plan(&f, &lease, target, Mode::Update(settings())).await)
        .complete("保存済み".to_owned())
        .await
        .unwrap();
    append(&source, "{}\n");

    let shared = f.server.shared.clone();
    let service = shared.agent_summaries.clone();
    let (ready, release) = service.pause(Point::BeforeSave);
    let work = {
        let (shared, service, lease) = (shared.clone(), service.clone(), lease.clone());
        tokio::spawn(async move {
            service
                .prepare(shared, &lease, target, Mode::Update(settings()))
                .await
        })
    };
    tokio::time::timeout(WAIT, ready).await.unwrap().unwrap();
    work.abort();
    assert!(work.await.err().unwrap().is_cancelled());
    release.send(()).unwrap();

    let cached = tokio::time::timeout(WAIT, async {
        loop {
            match service
                .prepare(shared.clone(), &lease, target, Mode::Cached)
                .await
            {
                Err(Error::Busy) => tokio::time::sleep(Duration::from_millis(10)).await,
                result => break result.unwrap(),
            }
        }
    })
    .await
    .unwrap();
    let Plan::Cached(Some(cached)) = cached else {
        panic!("old cache was lost")
    };
    assert_eq!(cached.record, initial.record);
    assert!(cached.stale);
    let Plan::Cached(Some(updated)) = plan(&f, &lease, target, Mode::Update(settings())).await
    else {
        panic!("filtered append needs no generation")
    };
    assert_eq!(updated.record.text, initial.record.text);
    assert_eq!(
        updated.record.cursor.offset(),
        initial.record.cursor.offset() + 3
    );
    drop(lease);
    f.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn summary_cache_log_replaced_after_save_cannot_publish_old_summary() {
    use crate::runtime::agent_summary::Point;
    use std::time::Duration;
    const WAIT: Duration = Duration::from_secs(3);
    let (f, source, lease, target) = fixture().await;
    let initial = generate(plan(&f, &lease, target, Mode::Update(settings())).await)
        .complete("元の要約".to_owned())
        .await
        .unwrap();
    append(&source, &row("user", "追加の本文"));
    let input = generate(plan(&f, &lease, target, Mode::Update(settings())).await);
    let shared = &f.server.shared;
    let (reached, release) = shared.agent_summaries.pause(Point::BeforeResult);
    let work = tokio::spawn(input.complete("保存した要約".to_owned()));
    tokio::time::timeout(WAIT, reached).await.unwrap().unwrap();
    let replaced = shared
        .files
        .load_summary_record(initial.record.key.clone())
        .await
        .unwrap()
        .unwrap();
    assert_eq!(replaced.text, "保存した要約");

    fs::rename(&source, source.with_extension("old")).unwrap();
    fs::write(&source, row("user", "同じパスの別ファイル")).unwrap();
    release.send(()).unwrap();
    assert!(matches!(
        tokio::time::timeout(WAIT, work).await.unwrap().unwrap(),
        Err(Error::Conflict)
    ));
    assert_eq!(
        shared
            .files
            .load_summary_record(initial.record.key)
            .await
            .unwrap(),
        Some(replaced)
    );
    assert!(matches!(
        plan(&f, &lease, target, Mode::Cached).await,
        Plan::Cached(None)
    ));
    drop(lease);
    f.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn summary_cache_cancelled_at_commit_admission_preserves_even_a_finished_generation() {
    use crate::runtime::agent_summary::Point;
    use std::time::Duration;
    const WAIT: Duration = Duration::from_secs(3);
    let (f, source, lease, target) = fixture().await;
    let initial = generate(plan(&f, &lease, target, Mode::Update(settings())).await)
        .complete("元の要約".to_owned())
        .await
        .unwrap();
    append(&source, &row("user", "新しい本文"));
    let input = generate(plan(&f, &lease, target, Mode::Update(settings())).await);
    let shared = &f.server.shared;
    let service = &shared.agent_summaries;
    let (reached, release) = service.pause(Point::CommitAdmission);
    let work = tokio::spawn(input.complete("生成済みの要約".to_owned()));
    tokio::time::timeout(WAIT, reached).await.unwrap().unwrap();
    work.abort();
    assert!(work.await.err().unwrap().is_cancelled());
    release.send(()).unwrap();

    let cached = tokio::time::timeout(WAIT, async {
        loop {
            match service
                .prepare(shared.clone(), &lease, target, Mode::Cached)
                .await
            {
                Err(Error::Busy) => tokio::time::sleep(Duration::from_millis(10)).await,
                result => break result.unwrap(),
            }
        }
    })
    .await
    .unwrap();
    let Plan::Cached(Some(cached)) = cached else {
        panic!("old cache was lost")
    };
    assert_eq!(cached.record, initial.record);
    assert!(cached.stale);
    drop(lease);
    f.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn summary_cache_shared_read_capacity_after_replacement_returns_unknown_outcome() {
    use super::pane_question_ws::Socket;
    use crate::runtime::agent_summary::Point;
    use std::time::Duration;
    use tokio::sync::oneshot;
    const WAIT: Duration = Duration::from_secs(3);
    let (f, _, lease, target) = fixture().await;
    let input = generate(plan(&f, &lease, target, Mode::Update(settings())).await);
    let shared = &f.server.shared;
    let (reached, release) = shared.agent_summaries.pause(Point::BeforeResult);
    let work = tokio::spawn(input.complete("保存済みの要約".to_owned()));
    tokio::time::timeout(WAIT, reached).await.unwrap().unwrap();
    let params = json!({"workspace_id":f.workspace,"pane_id":f.pane,"run_id":f.run,"kind":"claude","session_id":A_SESSION});
    let mut readers = Vec::new();
    for _ in 0..2 {
        let mut ws = Socket::open(&f, &f.cookie).await;
        let (opened, ready) = oneshot::channel();
        let (resume, held) = std::sync::mpsc::channel();
        shared
            .agent_usage
            .sources()
            .after_conversation_open_for_test(move |_| {
                let _ = opened.send(());
                held.recv_timeout(WAIT).unwrap();
            });
        let id = ws
            .send_call("agent_conversation", Some(params.clone()))
            .await;
        tokio::time::timeout(WAIT, ready).await.unwrap().unwrap();
        readers.push((ws, id, resume));
    }
    release.send(()).unwrap();
    assert!(matches!(
        tokio::time::timeout(WAIT, work).await.unwrap().unwrap(),
        Err(Error::OutcomeUnknown)
    ));

    for (mut ws, id, resume) in readers {
        resume.send(()).unwrap();
        assert_eq!(ws.reply(id).await["result"]["session_id"], A_SESSION);
        ws.close().await;
    }
    tokio::time::timeout(WAIT, shared.agent_usage.wait_for_read_capacity())
        .await
        .unwrap();
    let Plan::Cached(Some(saved)) = plan(&f, &lease, target, Mode::Cached).await else {
        panic!("cache already replaced")
    };
    assert_eq!(saved.record.text, "保存済みの要約");
    drop(lease);
    f.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn summary_cache_state_directory_replaced_during_source_check_rejects_commit() {
    use crate::runtime::agent_summary::Point;
    use std::{os::unix::fs::DirBuilderExt, time::Duration};
    const WAIT: Duration = Duration::from_secs(3);
    let (f, source, lease, target) = fixture().await;
    let old = generate(plan(&f, &lease, target, Mode::Update(settings())).await)
        .complete("元の要約".to_owned())
        .await
        .unwrap();
    let filename = old.record.key.filename();
    let directory = &f.config.state_dir;
    let original = fs::read(directory.join(&filename)).unwrap();
    append(&source, &row("user", "追記"));
    let input = generate(plan(&f, &lease, target, Mode::Update(settings())).await);
    let (reached, release) = f.server.shared.agent_summaries.pause(Point::BeforeSave);
    let work = tokio::spawn(input.complete("新しい要約".to_owned()));
    tokio::time::timeout(WAIT, reached).await.unwrap().unwrap();

    let moved = directory.with_extension("moved");
    fs::rename(directory, &moved).unwrap();
    fs::DirBuilder::new().mode(0o700).create(directory).unwrap();
    release.send(()).unwrap();
    let outcome = tokio::time::timeout(WAIT, work).await.unwrap().unwrap();
    let moved_bytes = fs::read(moved.join(&filename)).unwrap();
    let new_has_record = directory.join(&filename).exists();
    fs::remove_dir(directory).unwrap();
    fs::rename(&moved, directory).unwrap();

    assert!(matches!(outcome, Err(Error::Persistence)));
    assert_eq!(moved_bytes, original);
    assert!(!new_has_record);
    drop(lease);
    f.finish().await;
}
