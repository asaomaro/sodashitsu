use super::*;
use crate::runtime::{http::AgentHttpFixture, lifecycle::Status, project_exec::Failure};
use sodashitsu_schedules::{Action, ResultKind, Run, RunState, StartMode, Trigger};
use std::{fs, path::Path, sync::Mutex, time::Duration};

fn caller(fixture: &AgentHttpFixture) -> CallerGrant {
    let shared = &fixture.server.shared;
    let secret = shared.auth.cookies().parse(Some(&fixture.cookie)).unwrap();
    CallerGrant::new(shared.auth.clone(), shared.clients.clone(), secret).unwrap()
}

fn draft(workspace: Id, script: &str, trigger: Trigger, enabled: bool, seconds: u32) -> Draft {
    Draft::new(
        "実行".into(),
        enabled,
        trigger,
        Action::Command {
            workspace_id: workspace,
            command: script.into(),
        },
        seconds,
    )
    .unwrap()
}

fn once() -> Trigger {
    Trigger::Once {
        at_ms: now().unwrap(),
    }
}

async fn save(broker: &Broker, caller: &CallerGrant, draft: Draft) -> Id {
    broker
        .change(caller.clone(), Change::Save(None, draft))
        .await
        .unwrap()
        .id
}

async fn manual(broker: &Broker, caller: &CallerGrant, job: Id) -> Id {
    broker
        .change(caller.clone(), Change::Run(job))
        .await
        .unwrap()
        .id
}

pub(super) async fn until(mut condition: impl FnMut() -> bool) {
    tokio::time::timeout(Duration::from_secs(5), async {
        while !condition() {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .unwrap();
}

fn outcome(row: &Run) -> Option<ResultKind> {
    match row.state() {
        RunState::Running {} => None,
        RunState::Finished { kind, .. } => Some(*kind),
    }
}

pub(super) async fn finished(broker: &Broker, id: Id) -> Arc<Document> {
    let mut changes = broker.changes();
    tokio::time::timeout(Duration::from_secs(5), async {
        loop {
            let document = changes.borrow_and_update().clone();
            if document
                .runs()
                .any(|run| run.id() == id && outcome(run).is_some())
            {
                return document;
            }
            changes.changed().await.unwrap();
        }
    })
    .await
    .unwrap()
}

fn process_running(pid: &str) -> bool {
    fs::read_to_string(format!("/proc/{pid}/stat")).is_ok_and(|stat| {
        stat.rsplit_once(')')
            .is_some_and(|(_, state)| !state.trim_start().starts_with('Z'))
    })
}

async fn group_pids(directory: &Path) -> (String, String) {
    let leader = directory.join("leader");
    let descendant = directory.join("descendant");
    until(|| {
        [&leader, &descendant]
            .iter()
            .all(|path| fs::read_to_string(path).is_ok_and(|pid| process_running(&pid)))
    })
    .await;
    (
        fs::read_to_string(leader).unwrap(),
        fs::read_to_string(descendant).unwrap(),
    )
}

const WAIT_CHILD: &str = "sleep 600 & printf %s \"$!\" >descendant; printf %s \"$$\" >leader; wait";

#[tokio::test]
async fn four_children_block_fifth_manual_and_hold_fifth_auto_until_one_slot_frees() {
    let fixture = AgentHttpFixture::with_nested_project().await;
    let directory = fixture.root.join("project");
    let workspace = Id::new(fixture.workspace).unwrap();
    let broker = fixture.server.shared.schedules.clone();
    let caller = caller(&fixture);

    let mut runs = Vec::new();
    for number in 0..4 {
        let command = format!(
            "printf %s \"$$\" >pid-{number}; while [ ! -f go-{number} ]; do sleep .02; done; printf stdout; printf stderr >&2; exit 7"
        );
        let job = save(
            &broker,
            &caller,
            draft(workspace, &command, once(), false, 15),
        )
        .await;
        runs.push((job, manual(&broker, &caller, job).await));
    }
    until(|| (0..4).all(|number| directory.join(format!("pid-{number}")).is_file())).await;

    let at = UtcMillis::new(now().unwrap().value() + 100).unwrap();
    let fifth = save(
        &broker,
        &caller,
        draft(
            workspace,
            "printf ready >fifth",
            Trigger::Interval {
                start_ms: at,
                every_minutes: 1,
            },
            true,
            15,
        ),
    )
    .await;
    assert!(matches!(
        broker.change(caller.clone(), Change::Run(fifth)).await,
        Err(Error::Conflict)
    ));
    assert!(matches!(
        broker.change(caller.clone(), Change::Run(runs[0].0)).await,
        Err(Error::Conflict)
    ));
    let response = fixture
        .client
        .post(format!(
            "{}/api/v1/schedules/{fifth}/run",
            fixture.server.url()
        ))
        .header("cookie", &fixture.cookie)
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), reqwest::StatusCode::CONFLICT);
    until(|| broker.snapshot().due(now().unwrap()).contains(&fifth)).await;
    assert!(!directory.join("fifth").exists());

    fs::write(directory.join("go-0"), "").unwrap();
    let document = finished(&broker, runs[0].1).await;
    let first = document.runs().find(|row| row.id() == runs[0].1).unwrap();
    assert!(
        matches!(first.state(), RunState::Finished { kind: ResultKind::Failed, exit_code: Some(7), output, .. }
        if output == "stdoutstderr")
    );
    until(|| directory.join("fifth").is_file()).await;
    until(|| {
        broker
            .snapshot()
            .runs()
            .any(|run| run.job_id() == fifth && outcome(run).is_some())
    })
    .await;
    let current = broker.snapshot();
    assert!(current.job(fifth).unwrap().next_ms().unwrap() > at);
    assert_eq!(
        current
            .runs()
            .filter(|item| outcome(item).is_none())
            .count(),
        3
    );

    let pid = fs::read_to_string(directory.join("pid-1")).unwrap();
    let clients = fixture.server.shared.clients.clone();
    clients.stop();
    let document = finished(&broker, runs[1].1).await;
    assert!(matches!(
        document
            .runs()
            .find(|row| row.id() == runs[1].1)
            .unwrap()
            .state(),
        RunState::Finished {
            kind: ResultKind::Interrupted,
            ..
        }
    ));
    assert!(!Path::new(&format!("/proc/{pid}")).exists());
    fixture.finish().await;
}

#[tokio::test]
async fn stores_timeout_and_workspace_removal_after_reaping_real_shell_group() {
    let fixture = AgentHttpFixture::with_nested_project().await;
    let directory = fixture.root.join("project");
    let workspace = Id::new(fixture.workspace).unwrap();
    let broker = fixture.server.shared.schedules.clone();
    let caller = caller(&fixture);

    for seconds in [1, 20] {
        let job = save(
            &broker,
            &caller,
            draft(workspace, WAIT_CHILD, once(), false, seconds),
        )
        .await;
        let id = manual(&broker, &caller, job).await;
        let (leader, descendant) = group_pids(&directory).await;
        if seconds == 20 {
            let response = fixture
                .client
                .delete(format!(
                    "{}/api/v1/workspaces/{}",
                    fixture.server.url(),
                    fixture.workspace
                ))
                .header("cookie", &fixture.cookie)
                .send()
                .await
                .unwrap();
            assert!(
                response.status().is_success(),
                "{}",
                response.text().await.unwrap()
            );
        }
        let snapshot = finished(&broker, id).await;
        let run = snapshot.runs().find(|row| row.id() == id).unwrap();
        assert_eq!(outcome(run), Some(ResultKind::Interrupted));
        assert!(!Path::new(&format!("/proc/{leader}")).exists());
        until(|| !process_running(&descendant)).await;
        fs::remove_file(directory.join("leader")).unwrap();
        fs::remove_file(directory.join("descendant")).unwrap();
    }
    fixture.finish().await;
}

#[tokio::test]
async fn pinned_directory_replacement_prevents_shell_spawn() {
    let fixture = AgentHttpFixture::with_nested_project().await;
    let directory = fixture.root.join("project");
    let workspace = Id::new(fixture.workspace).unwrap();
    let shared = &fixture.server.shared;
    let commands = command::Commands::new(shared.panes.source(), shared.clients.clone()).unwrap();
    let run = run_with_marker(workspace);
    let target = commands
        .pin(commands.location(workspace).unwrap())
        .await
        .unwrap();
    let previous = fixture.root.join("previous");
    fs::rename(&directory, &previous).unwrap();
    fs::create_dir(&directory).unwrap();

    assert!(matches!(
        commands.start(run.clone(), target).unwrap().wait().await,
        Err(Failure::ProjectChanged)
    ));
    assert!(!directory.join("started").exists());
    assert!(!previous.join("started").exists());

    let target = commands
        .pin(commands.location(workspace).unwrap())
        .await
        .unwrap();
    let removed = fixture
        .client
        .delete(format!(
            "{}/api/v1/workspaces/{}",
            fixture.server.url(),
            fixture.workspace
        ))
        .header("cookie", &fixture.cookie)
        .send()
        .await
        .unwrap();
    assert!(removed.status().is_success());
    assert!(matches!(
        commands.start(run, target).unwrap().wait().await,
        Err(Failure::Process(
            crate::runtime::project_exec::ProcessFailure::Start(sodashitsu_persist::Error {
                kind: sodashitsu_persist::Kind::ConditionChanged,
                ..
            })
        ))
    ));
    assert!(!directory.join("started").exists());
    fixture.finish().await;
}

#[tokio::test]
async fn save_failure_does_not_launch_and_accepted_disconnect_does_not_cancel() {
    let fixture = AgentHttpFixture::with_nested_project().await;
    let directory = fixture.root.join("project");
    let workspace = Id::new(fixture.workspace).unwrap();
    let broker = fixture.server.shared.schedules.clone();
    let caller = caller(&fixture);
    let job = save(
        &broker,
        &caller,
        draft(workspace, "printf ok >>started", once(), false, 10),
    )
    .await;

    let (reply, receive) = oneshot::channel();
    assert!(
        broker
            .jobs
            .try_send(Job {
                caller: caller.clone(),
                change: Change::Run(job),
                reply
            })
            .is_ok()
    );
    drop(receive);
    until(|| {
        broker
            .snapshot()
            .runs()
            .any(|run| run.job_id() == job && outcome(run).is_some())
    })
    .await;
    let confirmed = broker.snapshot();
    let run = confirmed.runs().next().unwrap().id();
    assert_eq!(fs::read(directory.join("started")).unwrap(), b"ok");

    let root = &fixture.config.state_dir;
    let relocated = fixture.root.join("relocated");
    fs::rename(root, &relocated).unwrap();
    fs::create_dir(root).unwrap();
    assert!(matches!(
        broker.change(caller, Change::Run(job)).await,
        Err(Error::InvalidState)
    ));
    assert_eq!(fixture.server.shared.clients.status(), Status::Fault);
    let observed = broker.snapshot();
    assert_eq!(observed.revision(), confirmed.revision());
    assert_eq!(observed.runs().next().unwrap().id(), run);
    assert_eq!(fs::read(directory.join("started")).unwrap(), b"ok");
    let AgentHttpFixture { root, server, .. } = fixture;
    assert!(server.shutdown().await.is_err());
    fs::remove_dir_all(root).unwrap();
}

fn run_with_marker(workspace: Id) -> Arc<Run> {
    let draft = draft(workspace, "printf bad >started", once(), false, 10);
    let job = new_id().unwrap();
    Document::default()
        .insert(job, draft, now().unwrap())
        .unwrap()
        .start(job, new_id().unwrap(), StartMode::Manual, now().unwrap())
        .unwrap()
        .unwrap()
        .into_parts()
        .1
}

#[tokio::test]
async fn stop_between_directory_check_and_spawn_prevents_new_child() {
    let fixture = AgentHttpFixture::with_nested_project().await;
    let shared = &fixture.server.shared;
    let clients = shared.clients.clone();
    let workspace = Id::new(fixture.workspace).unwrap();
    let mut commands = command::Commands::new(shared.panes.source(), clients.clone()).unwrap();
    let target = commands
        .pin(commands.location(workspace).unwrap())
        .await
        .unwrap();
    commands.before_authority = Some(Arc::new(move || clients.stop()));

    let stopped = commands
        .start(run_with_marker(workspace), target)
        .unwrap()
        .wait()
        .await
        .unwrap();
    assert_eq!(
        stopped.termination,
        crate::runtime::project_exec::Termination::Cancelled
    );
    assert!(!fixture.root.join("project/started").exists());
    fixture.finish().await;
}

#[tokio::test]
async fn failed_cleanup_of_another_worker_prevents_an_admitted_spawn() {
    let fixture = AgentHttpFixture::with_nested_project().await;
    let shared = &fixture.server.shared;
    let workspace = Id::new(fixture.workspace).unwrap();
    let mut commands =
        command::Commands::new(shared.panes.source(), shared.clients.clone()).unwrap();
    let target = commands
        .pin(commands.location(workspace).unwrap())
        .await
        .unwrap();
    let (ready, arrived) = std::sync::mpsc::sync_channel(1);
    let (resume, release) = std::sync::mpsc::sync_channel(1);
    let release = Mutex::new(release);
    commands.before_authority = Some(Arc::new(move || {
        ready.send(()).unwrap();
        release
            .lock()
            .unwrap()
            .recv_timeout(Duration::from_secs(5))
            .unwrap();
    }));
    let delayed = commands.start(run_with_marker(workspace), target).unwrap();
    arrived.recv_timeout(Duration::from_secs(3)).unwrap();
    let fault = commands.fail_cleanup_for_test().wait().await;
    assert!(matches!(
        fault,
        Err(Failure::Process(
            crate::runtime::project_exec::ProcessFailure::Cleanup
        ))
    ));
    resume.send(()).unwrap();
    assert!(matches!(
        command::completed(delayed.wait().await),
        Err(Error::ShutdownIncomplete)
    ));
    assert!(!fixture.root.join("project/started").exists());
    fixture.finish().await;
}

#[tokio::test]
async fn physical_name_replacement_after_worker_open_is_rejected_at_final_check() {
    let fixture = AgentHttpFixture::with_nested_project().await;
    let workspace = Id::new(fixture.workspace).unwrap();
    let shared = &fixture.server.shared;
    let mut commands =
        command::Commands::new(shared.panes.source(), shared.clients.clone()).unwrap();
    let target = commands
        .pin(commands.location(workspace).unwrap())
        .await
        .unwrap();
    let directory = fixture.root.join("project");
    let previous = fixture.root.join("previous");
    commands.before_authority = Some(Arc::new({
        let directory = directory.clone();
        let previous = previous.clone();
        move || {
            fs::rename(&directory, &previous).unwrap();
            fs::create_dir(&directory).unwrap();
        }
    }));
    assert!(
        commands
            .start(run_with_marker(workspace), target)
            .unwrap()
            .wait()
            .await
            .is_err()
    );
    assert!(!directory.join("started").exists());
    assert!(!previous.join("started").exists());
    fixture.finish().await;
}

#[tokio::test]
async fn an_owned_spawn_orders_concurrent_stop_after_the_launch() {
    let fixture = AgentHttpFixture::with_nested_project().await;
    let workspace = Id::new(fixture.workspace).unwrap();
    let shared = &fixture.server.shared;
    let clients = shared.clients.clone();
    let mut commands = command::Commands::new(shared.panes.source(), clients.clone()).unwrap();
    let target = commands
        .pin(commands.location(workspace).unwrap())
        .await
        .unwrap();
    let (ready, begin_stop) = std::sync::mpsc::sync_channel(1);
    let (attempted, observed) = std::sync::mpsc::sync_channel(1);
    let (stopped, released) = std::sync::mpsc::sync_channel(1);
    let observed = Mutex::new(observed);
    let released = Mutex::new(released);
    let stopper = std::thread::spawn(move || {
        begin_stop.recv_timeout(Duration::from_secs(3)).unwrap();
        attempted.send(()).unwrap();
        clients.stop();
        let _ = stopped.send(());
    });
    commands.before_spawn = Some(Arc::new(move || {
        ready.send(()).unwrap();
        observed
            .lock()
            .unwrap()
            .recv_timeout(Duration::from_secs(3))
            .unwrap();
        assert_eq!(
            released
                .lock()
                .unwrap()
                .recv_timeout(Duration::from_millis(30)),
            Err(std::sync::mpsc::RecvTimeoutError::Timeout)
        );
    }));

    let result = commands
        .start(run_with_marker(workspace), target)
        .unwrap()
        .wait()
        .await
        .unwrap();
    stopper.join().unwrap();
    assert_eq!(
        result.termination,
        crate::runtime::project_exec::Termination::Exited(0)
    );
    assert!(fixture.root.join("project/started").is_file());
    assert_eq!(shared.clients.status(), Status::Stopping);
    fixture.finish().await;
}

#[tokio::test]
async fn stopping_reaps_a_live_group_before_an_unrelated_schedule_save_resumes() {
    let fixture = AgentHttpFixture::with_nested_project().await;
    let directory = fixture.root.join("project");
    let broker = fixture.server.shared.schedules.clone();
    let caller = caller(&fixture);
    let workspace = Id::new(fixture.workspace).unwrap();

    let other = fixture
        .client
        .post(format!("{}/api/v1/workspaces", fixture.server.url()))
        .header("cookie", &fixture.cookie)
        .json(&serde_json::json!({"cwd": fixture.root, "shell": "/bin/sh"}))
        .send()
        .await
        .unwrap();
    assert_eq!(other.status(), reqwest::StatusCode::CREATED);
    let other: serde_json::Value = other.json().await.unwrap();
    let other = Id::parse(other["workspace_id"].as_str().unwrap()).unwrap();
    assert_ne!(workspace, other);

    let job = save(
        &broker,
        &caller,
        draft(workspace, WAIT_CHILD, once(), false, 40),
    )
    .await;
    let running = manual(&broker, &caller, job).await;
    let (leader, descendant) = group_pids(&directory).await;
    let (entered, release) = fixture.server.shared.files.pause_next_schedule_save();
    let saving = {
        let broker = broker.clone();
        tokio::spawn(async move {
            save(&broker, &caller, draft(other, "true", once(), false, 10)).await
        })
    };
    tokio::time::timeout(Duration::from_secs(2), entered)
        .await
        .unwrap()
        .unwrap();

    fixture.server.shared.clients.stop();
    let stopped = tokio::time::timeout(Duration::from_secs(2), async {
        while Path::new(&format!("/proc/{leader}")).exists() || process_running(&descendant) {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await;
    assert!(
        stopped.is_ok(),
        "live schedule group was not reaped during unrelated persistence"
    );
    assert!(!saving.is_finished());
    release.send(()).unwrap();
    saving.await.unwrap();
    let result = finished(&broker, running).await;
    assert_eq!(
        outcome(result.runs().find(|row| row.id() == running).unwrap()),
        Some(ResultKind::Interrupted)
    );
    fixture.finish().await;
}
