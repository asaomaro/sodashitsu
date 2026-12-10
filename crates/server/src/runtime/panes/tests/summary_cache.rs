use super::*;
use crate::runtime::{
    agent_summary::{
        Input as SummaryInput, Mode, Plan,
        record::{Settings, SourceKey},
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
        engine: Engine::Codex.into(),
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
        Plan::Missing(_)
    ));
    let input = generate(plan(&f, &lease, target, Mode::Update(settings())).await);
    assert_eq!(input.snapshot.messages.len(), 2);
    assert_eq!(input.snapshot.start.offset(), 0);
    assert_eq!(input.previous, None);
    let first = input.complete("保存した要約".to_owned()).await.unwrap();
    assert!(!first.stale && first.publish(|| ()).is_ok());
    assert_eq!(first.record.text, "保存した要約");
    let Plan::Cached(same) = plan(&f, &lease, target, Mode::Update(settings())).await else {
        panic!("no cache reuse")
    };
    assert_eq!(first.record, same.record);

    append(&source, "{}\n");
    let Plan::Cached(advanced) = plan(&f, &lease, target, Mode::Update(settings())).await else {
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
    let key = SourceKey {
        engine: Engine::Claude.into(),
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
        Plan::Missing(_)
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
    let Plan::Cached(cached) = cached else {
        panic!("old cache was lost")
    };
    assert_eq!(cached.record, initial.record);
    assert!(cached.stale);
    let Plan::Cached(updated) = plan(&f, &lease, target, Mode::Update(settings())).await else {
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
        Plan::Missing(_)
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
    let Plan::Cached(cached) = cached else {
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
    let Plan::Cached(saved) = plan(&f, &lease, target, Mode::Cached).await else {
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

pub(super) fn install_runner_fixture(f: &AgentHttpFixture) -> PathBuf {
    use std::os::unix::fs::PermissionsExt;

    let fixture_dir = f.root.join("summary-bin");
    fs::create_dir(&fixture_dir).unwrap();
    let programs = ["claude", "codex"].map(|name| {
        let path = fixture_dir.join(name);
        fs::write(
            &path,
            include_str!("../../agent_summary/executor/fixture.py"),
        )
        .unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o700)).unwrap();
        path
    });
    let original = f.root.join("original-codex");
    fs::create_dir(&original).unwrap();
    f.server
        .shared
        .agent_summaries
        .fixture_programs(programs, original);
    fs::write(fixture_dir.join("mode"), "normal").unwrap();

    fixture_dir
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn summary_runner_management_ws_preserves_cache_and_requires_a_current_issued_id() {
    for engine in ["claude", "codex"] {
        verify_summary_runner_management_ws(engine).await;
    }
}

async fn verify_summary_runner_management_ws(engine: &str) {
    use super::pane_question_ws::Socket;

    let (f, source, lease, _) = fixture().await;
    let fixture_dir = install_runner_fixture(&f);
    fs::write(fixture_dir.join("mode"), "numbered").unwrap();

    let mut summary = Socket::open(&f, &f.cookie).await;
    let mut sibling = Socket::open(&f, &f.cookie).await;
    let target = json!({
        "workspace_id":f.workspace,"pane_id":f.pane,"run_id":f.run,
        "kind":"claude","session_id":A_SESSION,
    });
    let generate = "agent_summary";
    let cached = "agent_summary_cached";
    let mut request = target.clone();
    request["settings"] = json!({"kind":engine,"model":"fixture-model","effort":"medium"});
    let child_log = || {
        fs::read_to_string(fixture_dir.join("invocations"))
            .unwrap_or_default()
            .lines()
            .map(|line| serde_json::from_str::<Value>(line).unwrap())
            .collect::<Vec<_>>()
    };
    assert_eq!(
        summary.call(cached, Some(target.clone())).await["result"],
        json!({"summary":null})
    );
    for (field, value, error) in [
        ("run_id", json!(Uuid::from_u128(91)), "agent_changed"),
        ("session_id", json!("other-source"), "agent_changed"),
        ("extra", json!("private/path"), "invalid_request"),
    ] {
        let mut other = request.clone();
        other[field] = value;
        let denied = summary.call(generate, Some(other)).await;
        assert_eq!(denied["error"]["code"], error, "{denied}");
    }
    let mut unknown = request.clone();
    unknown["settings"]["session_id"] = json!(Uuid::from_u128(92));
    let denied = summary.call(generate, Some(unknown)).await;
    assert_eq!(denied["error"]["code"], "invalid_request", "{denied}");
    assert!(child_log().is_empty());

    let first = summary.call(generate, Some(request.clone())).await;
    let first = first
        .get("result")
        .unwrap_or_else(|| panic!("generation failed: {first}"));
    assert_eq!(first["text"], "要約結果 1");
    assert_eq!(first["source_session_id"], A_SESSION);
    assert_eq!(first["model"], "fixture-model");
    assert_eq!(first["effort"], "medium");
    assert!(first["updated_at_ms"].as_u64().unwrap() > 0);
    let dedicated = first["session_id"].as_str().unwrap();
    let seen = child_log();
    assert_eq!(seen.len(), 1);
    let first_args = seen[0]["args"].as_array().unwrap();
    assert!(first_args.iter().any(|arg| arg == "--model"));
    assert!(first_args.iter().any(|arg| arg == "fixture-model"));
    let prompt = |index: usize| -> Value {
        let rows = child_log();
        serde_json::from_str(
            rows[index]["prompt"]
                .as_str()
                .unwrap()
                .split_once('\n')
                .unwrap()
                .1,
        )
        .unwrap()
    };
    assert_eq!(prompt(0)["previousSummary"], Value::Null);
    assert_eq!(
        prompt(0)["additionalConversation"]
            .as_array()
            .unwrap()
            .len(),
        2
    );
    assert_eq!(
        summary.call(generate, Some(request.clone())).await["result"],
        *first
    );
    append(&source, "{}\n");
    assert_eq!(
        summary.call(generate, Some(request.clone())).await["result"],
        *first
    );
    assert_eq!(child_log().len(), 1);
    append(&source, &row("user", "更新内容"));
    let update = summary.call(generate, Some(request.clone())).await;
    assert_eq!(update["result"]["text"], "要約結果 2", "{update}");
    assert_eq!(child_log().len(), 2);
    let delta = prompt(1);
    assert_eq!(delta["previousSummary"], "要約結果 1");
    assert_eq!(delta["additionalConversation"].as_array().unwrap().len(), 1);
    assert_eq!(delta["additionalConversation"][0]["text"], "更新内容");

    assert_eq!(
        summary.call(cached, Some(target.clone())).await["result"]["summary"],
        update["result"]
    );
    let mut rebuild = request.clone();
    rebuild["mode"] = json!("rebuild");
    let rebuilt = summary.call(generate, Some(rebuild)).await;
    assert_eq!(rebuilt["result"]["text"], "要約結果 3", "{rebuilt}");
    assert_ne!(rebuilt["result"]["session_id"], dedicated);
    let seen = child_log();
    assert_eq!(seen.len(), 3);
    let fresh_args = seen[2]["args"].as_array().unwrap();
    assert!(
        !fresh_args
            .iter()
            .any(|arg| arg == "resume" || arg == "--resume")
    );
    assert_eq!(prompt(2)["previousSummary"], Value::Null);
    assert_eq!(
        prompt(2)["additionalConversation"]
            .as_array()
            .unwrap()
            .len(),
        3
    );
    assert_eq!(
        summary.call(cached, Some(target.clone())).await["result"]["summary"],
        rebuilt["result"]
    );

    let mut resume = request;
    resume["settings"]["session_id"] = json!(dedicated);
    let resumed = summary.call(generate, Some(resume)).await;
    assert_eq!(
        resumed["result"]["session_id"],
        json!(dedicated),
        "{resumed}"
    );
    let seen = child_log();
    assert_eq!(seen.len(), 4);
    let args = seen[3]["args"].as_array().unwrap();
    let flag = if engine == "claude" {
        "--resume"
    } else {
        "resume"
    };
    let resume_flag = args.iter().position(|arg| arg == flag).unwrap();
    assert_eq!(args[resume_flag + 1], json!(dedicated));
    assert_eq!(prompt(3)["previousSummary"], Value::Null);
    assert_eq!(
        prompt(3)["additionalConversation"]
            .as_array()
            .unwrap()
            .len(),
        3
    );
    assert_eq!(
        summary.call(cached, Some(target.clone())).await["result"]["summary"],
        resumed["result"]
    );
    let conversation = sibling.call("agent_conversation", Some(target)).await;
    assert_eq!(
        conversation["result"]["messages"].as_array().unwrap().len(),
        3
    );
    assert_eq!(
        sibling.call("ping", None).await["result"],
        json!({"pong":true})
    );
    drop(summary);
    drop(sibling);
    drop(lease);
    f.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn summary_runner_management_ws_rejects_live_codex_id_before_issue() {
    use super::pane_question_ws::Socket;

    let (f, _, lease, _) = fixture().await;
    let fixture_dir = install_runner_fixture(&f);
    let other = another_source(&f, "second-summary-source").await;
    let conflicting = "dc1970d1-611e-4e63-8ef3-a9bd536788fc";
    report(&f, other.pane_id(), Engine::Codex, conflicting).await;
    let mut peer = Socket::open(&f, &f.cookie).await;
    let request = json!({
        "workspace_id":f.workspace,"pane_id":f.pane,"run_id":f.run,
        "kind":"claude","session_id":A_SESSION,
        "settings":{"kind":"codex","model":"GPT-5.Fixture","effort":"medium"},
    });
    let rejected = peer.call("agent_summary", Some(request.clone())).await;
    assert_eq!(rejected["error"]["code"], "invalid_request", "{rejected}");
    assert!(rejected.get("result").is_none());
    let rows = fs::read_to_string(fixture_dir.join("invocations")).unwrap();
    assert_eq!(rows.lines().count(), 1);
    let registry = fs::read_to_string(f.config.state_dir.join("summary-session-registry.json"))
        .unwrap_or_default();
    assert!(!registry.contains(conflicting));

    drop(peer);
    drop(lease);
    f.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn summary_runner_management_ws_reports_unknown_cache_save_without_publishing() {
    use super::pane_question_ws::Socket;

    let (f, _, lease, _) = fixture().await;
    install_runner_fixture(&f);
    let mut peer = Socket::open(&f, &f.cookie).await;
    let request = json!({
        "workspace_id":f.workspace,"pane_id":f.pane,"run_id":f.run,
        "kind":"claude","session_id":A_SESSION,
        "settings":{"kind":"claude","model":"","effort":""},
    });
    f.server.shared.files.fail_next_summary_after_replace();
    let unknown = peer.call("agent_summary", Some(request)).await;
    assert_eq!(
        unknown["error"],
        json!({"code":"outcome_unknown"}),
        "{unknown}"
    );
    assert!(unknown.get("result").is_none());
    assert!(!unknown.to_string().contains("要約結果"));
    assert_eq!(
        peer.call("ping", None).await["result"],
        json!({"pong":true})
    );
    drop(peer);
    drop(lease);
    f.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn summary_runner_management_ws_rechecks_codex_id_at_physical_issue() {
    use super::pane_question_ws::Socket;
    use crate::runtime::agent_summary::Point;
    use std::time::Duration;

    let (f, _, lease, _) = fixture().await;
    install_runner_fixture(&f);
    let other = another_source(&f, "other-work-before-issue").await;
    let (staged, release) = f.server.shared.agent_summaries.pause(Point::BeforeIssue);
    let mut peer = Socket::open(&f, &f.cookie).await;
    let request = json!({
        "workspace_id":f.workspace,"pane_id":f.pane,"run_id":f.run,
        "kind":"claude","session_id":A_SESSION,
        "settings":{"kind":"codex","model":"GPT-5.Fixture","effort":"medium"},
    });
    let pending = peer.send_call("agent_summary", Some(request)).await;
    tokio::time::timeout(Duration::from_secs(3), staged)
        .await
        .unwrap()
        .unwrap();
    let conflicting = "dc1970d1-611e-4e63-8ef3-a9bd536788fc";
    report(&f, other.pane_id(), Engine::Codex, conflicting).await;
    release.send(()).unwrap();
    let denied = peer.reply(pending).await;
    assert_eq!(denied["error"]["code"], "invalid_request", "{denied}");
    assert!(denied.get("result").is_none());
    assert!(
        !fs::read_to_string(f.config.state_dir.join("summary-session-registry.json"))
            .unwrap_or_default()
            .contains(conflicting)
    );
    drop(peer);
    drop(lease);
    f.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn summary_runner_management_ws_retains_capacity_until_real_descendants_exit() {
    use super::pane_question_ws::Socket;
    use nix::{
        sys::{
            ptrace,
            signal::Signal,
            wait::{WaitPidFlag, WaitStatus, waitpid},
        },
        unistd::Pid,
    };
    use std::time::Duration;
    use tokio::sync::oneshot;

    const WAIT: Duration = Duration::from_secs(5);
    let (f, _, lease, first_location) = fixture().await;
    let second_location = another_source(&f, "summary-exit-second").await;
    let third_location = another_source(&f, "summary-exit-third").await;
    let fixture_dir = install_runner_fixture(&f);
    fs::write(fixture_dir.join("mode"), "hang").unwrap();
    let request = |location: Location, session| {
        json!({
            "workspace_id":location.workspace_id(),"pane_id":location.pane_id(),
            "run_id":location.run_id(),"kind":"claude","session_id":session,
            "settings":{"kind":"claude","model":"","effort":""},
        })
    };
    let processes = |previous: Option<[i32; 2]>| {
        let path = fixture_dir.join("processes");
        async move {
            tokio::time::timeout(WAIT, async {
                loop {
                    if let Ok(bytes) = fs::read(&path) {
                        let pids: [i32; 2] = serde_json::from_slice(&bytes).unwrap();
                        if Some(pids) != previous {
                            break pids;
                        }
                    }
                    tokio::time::sleep(Duration::from_millis(10)).await;
                }
            })
            .await
            .unwrap()
        }
    };
    let mut first = Socket::open(&f, &f.cookie).await;
    let mut second = Socket::open(&f, &f.cookie).await;
    let mut third = Socket::open(&f, &f.cookie).await;
    first
        .send_call("agent_summary", Some(request(first_location, A_SESSION)))
        .await;
    let first_group = processes(None).await;
    let descendant = Pid::from_raw(first_group[1]);
    let (seized, ready) = oneshot::channel();
    let (suspended, in_exit) = oneshot::channel();
    let (release, resume) = std::sync::mpsc::channel();
    let tracer = std::thread::spawn(move || {
        let seized_result = ptrace::seize(descendant, ptrace::Options::PTRACE_O_TRACEEXIT);
        let _ = seized.send(seized_result);
        seized_result.unwrap();
        let _ = suspended.send(waitpid(descendant, Some(WaitPidFlag::__WALL)).unwrap());
        let _ = resume.recv_timeout(WAIT);
        ptrace::cont(descendant, None).unwrap();
        waitpid(descendant, Some(WaitPidFlag::__WALL)).unwrap()
    });
    tokio::time::timeout(WAIT, ready)
        .await
        .unwrap()
        .unwrap()
        .unwrap();
    second
        .send_call(
            "agent_summary",
            Some(request(second_location, "summary-exit-second")),
        )
        .await;
    let second_group = processes(Some(first_group)).await;
    assert_ne!(second_group[1], first_group[1]);
    drop(first);
    let event = tokio::time::timeout(WAIT, in_exit).await.unwrap().unwrap();
    assert_eq!(
        event,
        WaitStatus::PtraceEvent(descendant, Signal::SIGTRAP, nix::libc::PTRACE_EVENT_EXIT)
    );
    let next = request(third_location, "summary-exit-third");
    let busy = third.call("agent_summary", Some(next.clone())).await;
    assert_eq!(busy["error"]["code"], "capacity", "{busy}");
    assert!(busy.get("result").is_none());
    let mut same_source = request(first_location, A_SESSION);
    same_source.as_object_mut().unwrap().remove("settings");
    let held = third.call("agent_summary_cached", Some(same_source)).await;
    assert_eq!(held["error"]["code"], "capacity", "{held}");
    assert_eq!(
        third.call("ping", None).await["result"],
        json!({"pong":true})
    );

    fs::write(fixture_dir.join("mode"), "normal").unwrap();
    release.send(()).unwrap();
    let exited = tokio::task::spawn_blocking(move || tracer.join().unwrap())
        .await
        .unwrap();
    assert_eq!(
        exited,
        WaitStatus::Signaled(descendant, Signal::SIGKILL, false)
    );
    let available = tokio::time::timeout(WAIT, async {
        loop {
            let result = third.call("agent_summary", Some(next.clone())).await;
            if result["error"]["code"] != "capacity" {
                return result;
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
    })
    .await
    .unwrap();
    assert_eq!(available["result"]["text"], "要約結果", "{available}");
    drop(second);
    drop(third);
    drop(lease);
    f.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn summary_runner_refuses_duplicate_fresh_ids_and_omits_retired_cache_ids() {
    use super::pane_question_ws::Socket;
    const WAIT: Duration = Duration::from_secs(3);

    let (f, _, lease, _) = fixture().await;
    install_runner_fixture(&f);
    let other = another_source(&f, "other-source-for-duplicate-id").await;
    let mut peer = Socket::open(&f, &f.cookie).await;
    let source = |workspace, pane, run, session| {
        json!({
            "workspace_id":workspace,"pane_id":pane,"run_id":run,
            "kind":"claude","session_id":session,
        })
    };
    let first = source(f.workspace, f.pane, f.run, A_SESSION);
    let second = source(
        other.workspace_id(),
        other.pane_id(),
        other.run_id(),
        "other-source-for-duplicate-id",
    );
    let generate = |mut base: Value| {
        base["settings"] = json!({"kind":"codex","model":"fixture-model","effort":""});
        base
    };
    let reply = peer
        .call("agent_summary", Some(generate(first.clone())))
        .await;
    let initial = reply
        .get("result")
        .unwrap_or_else(|| panic!("fresh run: {reply}"));
    let issued = initial["session_id"].as_str().unwrap();
    assert!(!issued.is_empty());

    let duplicate = peer
        .call("agent_summary", Some(generate(second.clone())))
        .await;
    assert_eq!(duplicate["error"]["code"], "invalid_request", "{duplicate}");
    assert!(duplicate.get("result").is_none());
    assert_eq!(
        peer.call("agent_summary_cached", Some(second.clone()))
            .await["result"],
        json!({"summary":null})
    );
    let mut explicit = generate(first.clone());
    explicit["settings"]["session_id"] = json!(issued);
    let resumed = peer.call("agent_summary", Some(explicit.clone())).await;
    assert_eq!(resumed["result"]["session_id"], issued, "{resumed}");

    let mut queued = Socket::open(&f, &f.cookie).await;
    let gate = f.server.shared.agent_usage.publication_fixture();
    let queued_id = queued
        .send_call("agent_summary_cached", Some(first.clone()))
        .await;
    tokio::time::timeout(WAIT, gate.ready.notified())
        .await
        .unwrap();
    let registry = f.config.state_dir.join("summary-session-registry.json");
    fs::write(&registry, r#"{"schema_version":2,"sessions":[]}"#).unwrap();
    let cached = peer.call("agent_summary_cached", Some(first.clone())).await;
    let mut without_id = resumed["result"].clone();
    without_id["session_id"] = Value::Null;
    assert_eq!(cached["result"]["summary"], without_id, "{cached}");

    let retired = peer.call("agent_summary", Some(explicit)).await;
    assert_eq!(retired["error"]["code"], "invalid_request", "{retired}");

    let fresh = peer.call("agent_summary", Some(generate(second))).await;
    assert_eq!(fresh["result"]["session_id"], issued, "{fresh}");
    gate.resume.notify_one();
    let pre_retirement = queued.reply(queued_id).await;
    assert_eq!(
        pre_retirement["result"]["summary"], without_id,
        "{pre_retirement}"
    );
    let old = peer.call("agent_summary_cached", Some(first)).await;
    assert_eq!(old["result"]["summary"], without_id, "{old}");
    drop(queued);
    drop(peer);
    drop(lease);
    f.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn summary_runner_management_ws_finishes_without_keepalive_past_inbound_idle() {
    use super::pane_question_ws::Socket;
    const WAIT: Duration = Duration::from_secs(3);

    let (f, _, lease, _) = fixture().await;
    let fixture_dir = install_runner_fixture(&f);
    fs::write(fixture_dir.join("mode"), "wait-for-release").unwrap();
    f.server.shared.agent_summaries.set_management_idle_ms(750);
    let mut owner = Socket::open(&f, &f.cookie).await;
    let idle = Socket::open(&f, &f.cookie).await;
    let summary = owner
        .send_call(
            "agent_summary",
            Some(json!({
                "workspace_id":f.workspace,"pane_id":f.pane,"run_id":f.run,
                "kind":"claude","session_id":A_SESSION,
                "settings":{"kind":"claude","model":"fixture-model","effort":""},
            })),
        )
        .await;
    let invocations = fixture_dir.join("invocations");
    tokio::time::timeout(WAIT, async {
        while !invocations.exists() {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    })
    .await
    .unwrap();
    idle.closed_without_reply(1).await;
    // The idle peer opened before the generation request. Cross the owner's
    // later idle boundary as well without sending any frames on it.
    tokio::time::sleep(Duration::from_millis(750)).await;
    fs::write(fixture_dir.join("release"), "finish").unwrap();
    let completed = owner.reply(summary).await;
    assert_eq!(completed["result"]["text"], "要約結果", "{completed}");
    assert_eq!(
        owner.call("ping", None).await["result"],
        json!({"pong":true})
    );
    drop(owner);
    drop(lease);
    f.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn summary_runner_management_ws_cancels_only_its_own_pending_generation() {
    use super::pane_question_ws::Socket;
    use crate::runtime::agent_summary::fixture_process_alive;
    use std::time::Duration;
    const WAIT: Duration = Duration::from_secs(4);
    const CANCEL: &str = "agent_summary_cancel";

    let (f, _, lease, _) = fixture().await;
    let dir = install_runner_fixture(&f);
    fs::write(dir.join("mode"), "hang").unwrap();
    let mut owner = Socket::open(&f, &f.cookie).await;
    let mut sibling = Socket::open(&f, &f.cookie).await;
    let input = json!({
        "workspace_id":f.workspace,"pane_id":f.pane,"run_id":f.run,
        "kind":"claude","session_id":A_SESSION,
        "settings":{"kind":"claude","model":"","effort":""},
    });
    let request_id = owner.send_call("agent_summary", Some(input.clone())).await;
    let pids: [u32; 2] = tokio::time::timeout(WAIT, async {
        loop {
            if let Ok(bytes) = fs::read(dir.join("processes")) {
                break serde_json::from_slice(&bytes).unwrap();
            }
            tokio::time::sleep(Duration::from_millis(15)).await;
        }
    })
    .await
    .unwrap();
    assert!(pids.into_iter().all(fixture_process_alive));
    let subscription = uuid::Uuid::from_u128(19);
    let source = owner.call(
        "agent_conversation_source_watch",
        Some(json!({"workspace_id":f.workspace,"pane_id":f.pane,"run_id":f.run,"subscription_id":subscription})),
    ).await;
    assert_eq!(
        source["result"],
        json!({"subscription_id":subscription,
        "source":{"kind":"claude","session_id":A_SESSION}}),
        "{source}"
    );
    assert!(pids.into_iter().all(fixture_process_alive));
    let params = json!({"request_id":request_id});
    assert_eq!(
        sibling.call(CANCEL, Some(params.clone())).await["result"],
        json!({"cancelled":false})
    );
    assert!(pids.into_iter().all(fixture_process_alive));
    let cancel = owner.send_call(CANCEL, Some(params.clone())).await;
    assert_eq!(
        owner.reply(request_id).await["error"],
        json!({"code":"agent_cancelled"})
    );
    assert_eq!(
        owner.reply(cancel).await["result"],
        json!({"cancelled":true})
    );
    tokio::time::timeout(WAIT, async {
        while pids.into_iter().any(fixture_process_alive) {
            tokio::time::sleep(Duration::from_millis(15)).await;
        }
    })
    .await
    .unwrap();
    assert_eq!(
        owner.call(CANCEL, Some(params)).await["result"],
        json!({"cancelled":false})
    );

    fs::write(dir.join("mode"), "normal").unwrap();
    let replacement = tokio::time::timeout(WAIT, async {
        loop {
            let reply = owner.call("agent_summary", Some(input.clone())).await;
            if reply["error"]["code"] != "capacity" {
                break reply;
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
    })
    .await
    .unwrap();
    assert_eq!(replacement["result"]["text"], "要約結果", "{replacement}");
    owner.close().await;
    sibling.close().await;
    drop(lease);
    f.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn copilot_current_report_reuses_source_cache_updates_and_rebuilds_without_changing_runner() {
    const ID: &str = "0452ef55-ed70-4f22-9fd7-0c2b457f8f2e";
    let f = AgentHttpFixture::new().await;
    let home = f.root.join("copilot-summary-home");
    let directory = home.join(".copilot/session-state").join(ID);
    fs::create_dir_all(&directory).unwrap();
    let path = directory.join("events.jsonl");
    let header = json!({"type":"session.start","data":{"sessionId":ID}}).to_string() + "\n";
    let line = |text| json!({"type":"user.message","data":{"content":text}}).to_string() + "\n";
    fs::write(&path, header.clone() + &line("最初")).unwrap();
    f.server
        .shared
        .agent_usage
        .fixture_sources(Sources::new(Some(home), None, None));
    let (socket, mut request) = child_scope(&f.server, &f.secret(), f.pane).await;
    request.operation = Invocation::AgentReport(Event::CopilotStart {
        session: CopilotSessionId::parse(ID).unwrap(),
    });
    assert_eq!(
        invoke(&socket, &request).await,
        Reply::ReportAccepted(request.target)
    );
    let lease = f
        .server
        .shared
        .clients
        .register(&f.server.shared.auth, f.secret())
        .unwrap();
    let target = Location::new(f.workspace, f.pane, f.run).unwrap();
    assert!(matches!(
        plan(&f, &lease, target, Mode::Cached).await,
        Plan::Missing(_)
    ));
    let first = generate(plan(&f, &lease, target, Mode::Update(settings())).await);
    assert_eq!(first.snapshot.engine, ReportedEngine::Copilot);
    assert_eq!(first.snapshot.messages[0].text, "最初");
    let saved = first.complete("要約".into()).await.unwrap();
    assert_eq!(saved.record.settings.engine, Engine::Codex.into());
    assert!(matches!(
        plan(&f, &lease, target, Mode::Cached).await,
        Plan::Cached(_)
    ));
    append(&path, &line("追記"));
    let delta = generate(plan(&f, &lease, target, Mode::Update(settings())).await);
    assert_eq!(delta.previous.as_deref(), Some("要約"));
    assert_eq!(delta.snapshot.messages[0].text, "追記");
    delta.complete("更新".into()).await.unwrap();
    let rebuild = generate(plan(&f, &lease, target, Mode::Rebuild(settings())).await);
    assert!(rebuild.previous.is_none());
    assert_eq!(rebuild.snapshot.messages.len(), 2);
    fs::write(
        &path,
        header.replace(ID, "1452ef55-ed70-4f22-9fd7-0c2b457f8f2e") + &line("違う会話"),
    )
    .unwrap();
    assert!(matches!(
        rebuild.complete("間違い".into()).await,
        Err(Error::Conflict)
    ));
    fs::write(&path, header + &line("元の会話")).unwrap();
    let stale = generate(plan(&f, &lease, target, Mode::Rebuild(settings())).await);
    let (socket, mut changed) = child_scope(&f.server, &f.secret(), f.pane).await;
    changed.operation = Invocation::AgentReport(Event::CopilotStart {
        session: CopilotSessionId::parse("1452ef55-ed70-4f22-9fd7-0c2b457f8f2e").unwrap(),
    });
    assert_eq!(
        invoke(&socket, &changed).await,
        Reply::ReportAccepted(changed.target)
    );
    assert!(stale.complete("旧会話".into()).await.is_err());
    drop(lease);
    f.finish().await;
}
