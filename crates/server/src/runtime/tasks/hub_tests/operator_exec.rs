use super::*;
use sodashitsu_tasks::{
    machine_operator::{Claim, project_edit::Scope, project_exec as wire},
    operator::Activation,
};
use sodashitsu_workspace_files::RelativePath;
use sodashitsu_workspace_files::Version;

struct AcceptedScope {
    scope: Scope,
    claim: [u8; 32],
}

impl AcceptedScope {
    async fn new(fixture: &Fixture, actor: &Actor) -> Self {
        Self::finish(fixture, actor, fixture.operator_request().await).await
    }

    async fn finish(
        fixture: &Fixture,
        actor: &Actor,
        pending: extension_operator::Summary,
    ) -> Self {
        let activation = prompt_launch_fixture();
        let Activation::Launched(location) = activation else {
            unreachable!()
        };
        let claim = finish_prompt_fixture(fixture, actor, &pending, activation).await;
        Self {
            scope: Scope {
                workspace_id: pending.workspace_id,
                request_id: pending.request_id,
                run_id: location.run,
            },
            claim: *claim.bytes(),
        }
    }

    fn request(&self, exec_id: Id, operation: wire::Operation) -> wire::Request {
        wire::Request {
            expected_input: None,
            scope: self.scope,
            claim: Claim::new(self.claim).unwrap(),
            exec_id,
            operation,
        }
    }

    fn start(&self, id: Id, script: &str, directory: &str) -> wire::Request {
        self.request(
            id,
            wire::Operation::Start {
                command: wire::CommandText::new(script.into()).unwrap(),
                directory: RelativePath::parse(directory).unwrap(),
                timeout: wire::Timeout::from_millis(30_000).unwrap(),
            },
        )
    }
}

fn exec_id() -> Id {
    Id::parse(&sodashitsu_domain::new_id().unwrap().to_string()).unwrap()
}

async fn wait_until(mut done: impl FnMut() -> bool) {
    tokio::time::timeout(Duration::from_secs(5), async {
        while !done() {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .unwrap();
}

async fn terminal(fixture: &Fixture, actor: &Actor, scope: &AcceptedScope, id: Id) -> wire::State {
    let request = scope.request(id, wire::Operation::Status);
    tokio::time::timeout(Duration::from_secs(5), async {
        loop {
            let outcome = fixture
                .broker
                .machine_operator_exec(actor, &request)
                .await
                .unwrap()
                .result;
            if !matches!(outcome, wire::State::Accepted) {
                return outcome;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .unwrap()
}

fn fixture_pid(path: &std::path::Path) -> i32 {
    fs::read_to_string(path).unwrap().parse().unwrap()
}

fn reaped(pid: i32) -> bool {
    nix::sys::signal::kill(nix::unistd::Pid::from_raw(pid), None) == Err(nix::errno::Errno::ESRCH)
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn operator_project_exec_correlates_one_shell_and_rejects_foreign_scope() {
    let f = Fixture::new().await;
    let link = PeerFixture::new(sodashitsu_domain::new_id().unwrap()).await;
    let foreign_link = link.another_peer().await;
    let actor = Actor::authenticated_fixture(&f.auth, &link.proof, Role::TerminalClient);
    let foreign = Actor::authenticated_fixture(&f.auth, &foreign_link.proof, Role::TerminalClient);
    let scope = AcceptedScope::new(&f, &actor).await;
    let id = exec_id();
    let cwd = f.path.join("project/nested dir");
    fs::create_dir(&cwd).unwrap();
    let script = "printf 'once\\n' >> invocations; pwd -P; printf 'stderr' >&2; exit 19";
    let start = scope.start(id, script, "nested dir");
    assert_eq!(
        f.broker.machine_operator_exec(&foreign, &start).await.err(),
        Some(Error::NotFound)
    );
    let mut wrong = scope.start(id, script, "nested dir");
    wrong.scope.run_id = exec_id();
    assert_eq!(
        f.broker.machine_operator_exec(&actor, &wrong).await.err(),
        Some(Error::NotFound)
    );
    let (one, two) = tokio::join!(
        f.broker.machine_operator_exec(&actor, &start),
        f.broker.machine_operator_exec(&actor, &start),
    );
    assert!(matches!(
        one.unwrap().result,
        wire::State::Accepted | wire::State::Exited { code: 19, .. }
    ));
    assert!(matches!(
        two.unwrap().result,
        wire::State::Accepted | wire::State::Exited { code: 19, .. }
    ));
    let wire::State::Exited { code, output } = terminal(&f, &actor, &scope, id).await else {
        panic!("expected exit result")
    };
    assert_eq!(code, 19);
    assert_eq!(
        output.stdout.trim_end(),
        fs::canonicalize(&cwd).unwrap().to_str().unwrap()
    );
    assert_eq!(output.stderr, "stderr");
    assert_eq!(
        fs::read_to_string(cwd.join("invocations")).unwrap(),
        "once\n"
    );
    assert_eq!(
        f.broker
            .machine_operator_exec(&actor, &scope.start(id, script, ""))
            .await
            .err(),
        Some(Error::Conflict)
    );
    assert_eq!(
        f.broker
            .machine_operator_exec(&actor, &scope.start(id, "exit 0", "nested dir"))
            .await
            .err(),
        Some(Error::Conflict)
    );
    let mut wrong_timeout = scope.start(id, script, "nested dir");
    if let wire::Operation::Start { timeout, .. } = &mut wrong_timeout.operation {
        *timeout = wire::Timeout::from_millis(29_999).unwrap();
    }
    assert_eq!(
        f.broker
            .machine_operator_exec(&actor, &wrong_timeout)
            .await
            .err(),
        Some(Error::Conflict)
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn operator_project_exec_preserves_ids_when_the_result_detail_is_evicted() {
    let f = Fixture::new().await;
    let link = PeerFixture::new(sodashitsu_domain::new_id().unwrap()).await;
    let actor = Actor::authenticated_fixture(&f.auth, &link.proof, Role::TerminalClient);
    let first = AcceptedScope::new(&f, &actor).await;
    let earliest = exec_id();
    let script = "printf x >> executions";
    for index in 0..16 {
        let id = if index == 0 { earliest } else { exec_id() };
        let reply = f
            .broker
            .machine_operator_exec(&actor, &first.start(id, script, ""))
            .await
            .unwrap();
        assert!(matches!(reply.result, wire::State::Accepted));
        assert!(matches!(
            terminal(&f, &actor, &first, id).await,
            wire::State::Exited { code: 0, .. }
        ));
    }
    assert_eq!(
        f.broker
            .machine_operator_exec(&actor, &first.start(exec_id(), script, ""))
            .await
            .err(),
        Some(Error::Busy)
    );
    let exact = first.start(earliest, script, "");
    assert!(matches!(
        f.broker
            .machine_operator_exec(&actor, &exact)
            .await
            .unwrap()
            .result,
        wire::State::Exited { code: 0, .. }
    ));

    fs::write(f.path.join("project/second-task.md"), "second test request").unwrap();
    let second = f
        .extension_request(
            extension_operator::REQUEST_METHOD,
            json!({
                "pane_id": f.input.target().pane_id(),
                "instance_id": f.input.target().instance_id(),
                "task_file": "second-task.md",
                "kind": "codex"
            }),
        )
        .await;
    let second = AcceptedScope::finish(&f, &actor, second).await;
    assert_ne!(second.scope.request_id, first.scope.request_id);
    let latest = exec_id();
    f.broker
        .machine_operator_exec(&actor, &second.start(latest, script, ""))
        .await
        .unwrap();
    assert!(matches!(
        terminal(&f, &actor, &second, latest).await,
        wire::State::Exited { code: 0, .. }
    ));
    for request in [
        exact,
        first.request(earliest, wire::Operation::Status),
        first.request(earliest, wire::Operation::Cancel),
    ] {
        assert!(matches!(
            f.broker
                .machine_operator_exec(&actor, &request)
                .await
                .unwrap()
                .result,
            wire::State::ResultExpired
        ));
    }
    assert_eq!(
        f.broker
            .machine_operator_exec(&actor, &first.start(earliest, "exit 0", ""))
            .await
            .err(),
        Some(Error::Conflict)
    );
    assert_eq!(
        fs::read_to_string(f.path.join("project/executions")).unwrap(),
        "x".repeat(17)
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn operator_project_exec_cancels_live_children_and_drains_on_shutdown() {
    let f = Fixture::new().await;
    let link = PeerFixture::new(sodashitsu_domain::new_id().unwrap()).await;
    let actor = Actor::authenticated_fixture(&f.auth, &link.proof, Role::TerminalClient);
    let scope = AcceptedScope::new(&f, &actor).await;
    let work = "printf started; printf error >&2; printf '%s' \"$$\" > pid; /usr/bin/touch ready; /bin/sleep 20; /usr/bin/touch leaked";
    let a = exec_id();
    let b = exec_id();
    let c = exec_id();
    let project = f.path.join("project");
    for (id, directory) in [(a, "a"), (b, "b"), (c, "c")] {
        fs::create_dir(project.join(directory)).unwrap();
        if id != c {
            f.broker
                .machine_operator_exec(&actor, &scope.start(id, work, directory))
                .await
                .unwrap();
        }
    }
    wait_until(|| {
        ["a", "b"]
            .iter()
            .all(|dir| project.join(dir).join("ready").is_file())
    })
    .await;
    let a_pid = fixture_pid(&project.join("a/pid"));
    let b_pid = fixture_pid(&project.join("b/pid"));
    assert!(!reaped(a_pid) && !reaped(b_pid));
    assert_eq!(f.broker.operator_exec.active_for_test(), 2);
    let file_operations = f.broker.hold_operator_project_io_for_exec_test();
    tokio::time::sleep(Duration::from_millis(1_100)).await;
    assert!(!reaped(a_pid) && !reaped(b_pid));
    assert_eq!(f.broker.operator_exec.active_for_test(), 2);
    drop(file_operations);
    let third = scope.start(c, work, "c");
    assert_eq!(
        f.broker.machine_operator_exec(&actor, &third).await.err(),
        Some(Error::Busy)
    );
    for action in [wire::Operation::Status, wire::Operation::Cancel] {
        let mut request = scope.request(a, action);
        request.expected_input = Some(Version::of(b"another start input"));
        assert_eq!(
            f.broker.machine_operator_exec(&actor, &request).await.err(),
            Some(Error::Conflict)
        );
    }
    assert!(!reaped(a_pid));
    let cancel = scope.request(a, wire::Operation::Cancel);
    f.broker
        .machine_operator_exec(&actor, &cancel)
        .await
        .unwrap();
    let wire::State::Cancelled { output } = terminal(&f, &actor, &scope, a).await else {
        panic!("expected committed stop")
    };
    assert_eq!(output.stdout, "started");
    assert_eq!(output.stderr, "error");
    assert!(reaped(a_pid) && !reaped(b_pid));
    wait_until(|| f.broker.operator_exec.active_for_test() == 1).await;
    f.broker
        .machine_operator_exec(&actor, &third)
        .await
        .unwrap();
    wait_until(|| project.join("c/ready").is_file()).await;
    let c_pid = fixture_pid(&project.join("c/pid"));
    f.broker.shutdown().await.unwrap();
    assert!(reaped(b_pid) && reaped(c_pid));
    assert!(
        ["a", "b", "c"]
            .iter()
            .all(|dir| !project.join(dir).join("leaked").exists())
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn operator_project_exec_revocation_at_the_launch_boundary_prevents_spawn() {
    let f = Fixture::new().await;
    let link = PeerFixture::new(sodashitsu_domain::new_id().unwrap()).await;
    let actor = Actor::authenticated_fixture(&f.auth, &link.proof, Role::TerminalClient);
    let scope = AcceptedScope::new(&f, &actor).await;
    let id = exec_id();
    let (entered, resume) = f.broker.operator_exec.pause_before_launch();
    let reply = f
        .broker
        .machine_operator_exec(&actor, &scope.start(id, "/usr/bin/touch launched", ""))
        .await
        .unwrap();
    assert!(matches!(reply.result, wire::State::Accepted));
    entered.await.unwrap();
    assert_eq!(f.broker.operator_exec.active_for_test(), 1);
    link.close_peer();
    wait_until(|| !actor.current()).await;
    resume.send(()).unwrap();
    wait_until(|| f.broker.operator_exec.active_for_test() == 0).await;
    assert!(!f.path.join("project/launched").exists());
    assert!(
        f.broker
            .machine_operator_exec(&actor, &scope.request(id, wire::Operation::Status))
            .await
            .is_err()
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn operator_project_exec_stops_after_physical_project_replacement_without_polling() {
    let f = Fixture::new().await;
    let link = PeerFixture::new(sodashitsu_domain::new_id().unwrap()).await;
    let actor = Actor::authenticated_fixture(&f.auth, &link.proof, Role::TerminalClient);
    let scope = AcceptedScope::new(&f, &actor).await;
    let id = exec_id();
    let project = f.path.join("project");
    let retired = f.path.join("retired-project");
    let work =
        "printf '%s' \"$$\" > pid; /usr/bin/touch ready; /bin/sleep 20; /usr/bin/touch leaked";
    f.broker
        .machine_operator_exec(&actor, &scope.start(id, work, ""))
        .await
        .unwrap();
    wait_until(|| project.join("ready").is_file()).await;
    let pid = fixture_pid(&project.join("pid"));
    fs::rename(&project, &retired).unwrap();
    fs::create_dir(&project).unwrap();
    // The execution must stop even when the caller makes no status request.
    wait_until(|| reaped(pid) && f.broker.operator_exec.active_for_test() == 0).await;
    assert!(!retired.join("leaked").exists());
    fs::remove_dir(&project).unwrap();
    fs::rename(&retired, &project).unwrap();
    assert!(
        f.broker
            .machine_operator_exec(&actor, &scope.request(id, wire::Operation::Status))
            .await
            .is_err()
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn operator_project_exec_loses_physical_proof_while_project_io_stays_busy() {
    let f = Fixture::new().await;
    let link = PeerFixture::new(sodashitsu_domain::new_id().unwrap()).await;
    let actor = Actor::authenticated_fixture(&f.auth, &link.proof, Role::TerminalClient);
    let scope = AcceptedScope::new(&f, &actor).await;
    let id = exec_id();
    let project = f.path.join("project");
    let retired = f.path.join("retired-during-busy-io");
    let work =
        "printf '%s' \"$$\" > pid; /usr/bin/touch ready; /bin/sleep 20; /usr/bin/touch leaked";
    f.broker
        .machine_operator_exec(&actor, &scope.start(id, work, ""))
        .await
        .unwrap();
    wait_until(|| project.join("ready").is_file()).await;
    let pid = fixture_pid(&project.join("pid"));
    let ordinary_io = f.broker.hold_operator_project_io_for_exec_test();
    fs::rename(&project, &retired).unwrap();
    fs::create_dir(&project).unwrap();
    tokio::time::timeout(Duration::from_secs(9), async {
        while !reaped(pid) {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    })
    .await
    .unwrap();
    assert!(!retired.join("leaked").exists());
    drop(ordinary_io);
    assert!(
        f.broker
            .machine_operator_exec(&actor, &scope.request(id, wire::Operation::Status))
            .await
            .is_err()
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn operator_project_exec_reaps_live_child_when_parent_request_expires() {
    let f = Fixture::new().await;
    let link = PeerFixture::new(sodashitsu_domain::new_id().unwrap()).await;
    let actor = Actor::authenticated_fixture(&f.auth, &link.proof, Role::TerminalClient);
    let scope = AcceptedScope::new(&f, &actor).await;
    let id = exec_id();
    let project = f.path.join("project");
    let work = "printf x >> invocations; printf '%s' \"$$\" > pid; /usr/bin/touch ready; /bin/sleep 20; /usr/bin/touch leaked";
    let start = scope.start(id, work, "");
    let status = scope.request(id, wire::Operation::Status);
    let cancel = scope.request(id, wire::Operation::Cancel);
    f.broker
        .machine_operator_exec(&actor, &start)
        .await
        .unwrap();
    wait_until(|| project.join("ready").is_file()).await;
    let pid = fixture_pid(&project.join("pid"));

    f.clock.0.store(599_999, Ordering::Release);
    assert!(matches!(
        f.broker
            .machine_operator_exec(&actor, &status)
            .await
            .unwrap()
            .result,
        wire::State::Accepted
    ));
    assert!(!reaped(pid));
    assert_eq!(f.broker.operator_exec.active_for_test(), 1);

    f.clock.0.store(600_000, Ordering::Release);
    // The original request expires without a second caller action.
    wait_until(|| reaped(pid) && f.broker.operator_exec.active_for_test() == 0).await;
    assert!(actor.current());
    for request in [start, status, cancel] {
        assert_eq!(
            f.broker.machine_operator_exec(&actor, &request).await.err(),
            Some(Error::NotFound)
        );
    }
    assert!(!project.join("leaked").exists());
    assert_eq!(fs::read(project.join("invocations")).unwrap(), b"x");
}
