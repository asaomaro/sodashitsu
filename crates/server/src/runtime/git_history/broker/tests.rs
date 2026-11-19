use super::*;
use crate::runtime::{
    Config, Server,
    git_history::tests::{GIT, TestDir, fixture_git, program},
};
use serde_json::json;

#[test]
fn git_discovery_uses_an_absolute_daemon_path() {
    let path = std::env::join_paths([Path::new("relative"), Path::new("/usr/bin")]).unwrap();
    assert_eq!(find_git(Some(&path)), fs::canonicalize(GIT).ok());
    assert!(find_git(Some(".".as_ref())).is_none());
}

async fn open_server(dir: &TestDir) -> crate::runtime::ServerHandle {
    Server::start(Config {
        state_dir: dir.0.join("state"),
        listen: "127.0.0.1:0".parse().unwrap(),
        tls: None,
    })
    .await
    .unwrap()
}

fn input(id: uuid::Uuid) -> ScopeRequest {
    ScopeRequest::parse(&serde_json::to_vec(&json!({ "workspace_id": id })).unwrap()).unwrap()
}

struct Fixture {
    _dir: TestDir,
    server: crate::runtime::ServerHandle,
    caller: CallerGrant,
    workspace: uuid::Uuid,
    pane: uuid::Uuid,
    project: PathBuf,
}

impl Fixture {
    async fn new() -> Self {
        use crate::{
            auth::{Command, Reply},
            runtime::{auth_command, panes::Operation},
        };
        let dir = TestDir::new();
        let project = dir.0.join("project");
        fs::create_dir(&project).unwrap();
        fixture_git(&project, &["init", "-b", "main"]);
        let mut server = open_server(&dir).await;
        let token = server.take_initial_token().unwrap();
        let shared = &server.shared;
        let Reply::Login {
            session_id: Some(secret),
        } = auth_command(&shared.auth, Command::Login { token })
            .await
            .unwrap()
        else {
            panic!("login")
        };
        let reply = shared
            .panes
            .call(
                secret.clone(),
                Operation::Create {
                    cwd: project.to_str().unwrap().into(),
                    shell: "/bin/cat".into(),
                },
            )
            .await
            .unwrap();
        let workspace = serde_json::from_value(reply["workspace_id"].clone()).unwrap();
        let pane = serde_json::from_value(reply["pane_id"].clone()).unwrap();
        let caller = shared.workspace_files.caller(secret).unwrap();
        let fixture = Self {
            _dir: dir,
            server,
            caller,
            workspace,
            pane,
            project,
        };
        fixture.set_project(Some(&fixture.project));
        fixture
    }

    fn set_project(&self, project: Option<&Path>) {
        let shared = &self.server.shared;
        let source = shared.panes.source();
        let previous = source.current().unwrap();
        let mut snapshot = previous.snapshot().clone();
        snapshot
            .workspaces
            .iter_mut()
            .find(|workspace| workspace.id == self.workspace)
            .unwrap()
            .project_dir = project.map(|path| path.to_str().unwrap().to_owned());
        source
            .publish_fixture(
                &previous,
                Arc::new(sodashitsu_domain::SessionDocument::new(snapshot).unwrap()),
                &shared.clients,
            )
            .unwrap();
    }

    fn broker(&self, tool: PathBuf) -> Arc<Broker> {
        let shared = &self.server.shared;
        Broker::with_git(
            shared.clients.clone(),
            shared.workspace_files.clone(),
            Some(Tool::Fixture(tool)),
        )
    }

    async fn marker(&self, name: &str) -> String {
        let path = self.project.join(".git").join(name);
        tokio::time::timeout(Duration::from_secs(3), async {
            loop {
                if let Ok(value) = fs::read_to_string(&path)
                    && !value.is_empty()
                {
                    return value;
                }
                tokio::time::sleep(Duration::from_millis(5)).await;
            }
        })
        .await
        .unwrap_or_else(|_| panic!("the child did not create {name}"))
    }

    fn request(
        &self,
        broker: &Arc<Broker>,
        deadline: Instant,
    ) -> tokio::task::JoinHandle<Result<String>> {
        let broker = broker.clone();
        let caller = self.caller.clone();
        let id = self.workspace;
        tokio::spawn(async move { broker.execute(caller, input(id), deadline).await })
    }
}

#[tokio::test]
async fn git_history_broker_rechecks_workspace_generation_and_rejects_foreign_caller() {
    let f = Fixture::new().await;
    let foreign = Fixture::new().await;
    let tool = program(
        &f._dir.0,
        "#!/bin/sh\nprintf '%s' \"$$\" > in-process\nwhile [ ! -f finished ]; do /bin/sleep .02; done\n",
    );
    let broker = f.broker(tool);
    assert_eq!(
        broker
            .execute(foreign.caller.clone(), input(f.workspace), deadline())
            .await,
        Err(Failure::Scope(files::Failure::Unauthorized))
    );
    let waiting = f.request(&broker, deadline());
    let pid = f.marker("in-process").await;
    f.set_project(None);
    f.set_project(Some(&f.project));
    fs::write(f.project.join(".git/finished"), []).unwrap();
    assert_eq!(
        waiting.await.unwrap(),
        Err(Failure::Scope(files::Failure::Stale))
    );
    broker.drain().await.unwrap();
    assert!(fs::read_to_string(format!("/proc/{pid}/stat")).is_err());
    foreign.server.shutdown().await.unwrap();
    f.server.shutdown().await.unwrap();
}

#[tokio::test]
async fn git_history_broker_bounds_jobs_keeps_pty_responsive_and_reaps_on_cancel() {
    use crate::runtime::panes::Operation;
    let f = Fixture::new().await;
    let tool = program(
        &f._dir.0,
        "#!/bin/sh\n(set -C; printf '%s' \"$$\" > first-pid) 2>/dev/null || printf '%s' \"$$\" > second-pid\nexec /bin/sleep 30\n",
    );
    let broker = f.broker(tool);
    let first = f.request(&broker, Instant::now() + Duration::from_secs(2));
    let first_pid = f.marker("first-pid").await;
    let second = f.request(&broker, deadline());
    let second_pid = f.marker("second-pid").await;
    assert_eq!(
        broker
            .execute(f.caller.clone(), input(f.workspace), deadline())
            .await,
        Err(Failure::Scope(files::Failure::Busy))
    );

    let shared = &f.server.shared;
    let secret = f.caller.session();
    let status = shared
        .panes
        .call(secret.clone(), Operation::Status(f.pane))
        .await
        .unwrap();
    let run = serde_json::from_value(status["run_id"].clone()).unwrap();
    let connection = shared
        .clients
        .register(&shared.auth, secret.clone())
        .unwrap();
    let grant = connection.grant(&shared.auth).unwrap();
    shared
        .panes
        .call(
            secret.clone(),
            Operation::Input(f.pane, run, grant, b"git-io-other-pty\r".to_vec()),
        )
        .await
        .unwrap();
    tokio::time::timeout(Duration::from_secs(1), async {
        loop {
            let info = shared
                .panes
                .call(secret.clone(), Operation::Info(f.pane))
                .await
                .unwrap();
            if info["terminal"]["screen"]
                .as_array()
                .unwrap()
                .iter()
                .any(|line| {
                    line.as_str()
                        .is_some_and(|line| line.contains("git-io-other-pty"))
                })
            {
                break;
            }
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    })
    .await
    .unwrap();
    drop(connection);

    second.abort();
    assert!(second.await.unwrap_err().is_cancelled());
    assert_eq!(
        first.await.unwrap(),
        Err(Failure::Scope(files::Failure::Timeout))
    );
    broker.drain().await.unwrap();
    assert!(fs::read_to_string(format!("/proc/{first_pid}/stat")).is_err());
    assert!(fs::read_to_string(format!("/proc/{second_pid}/stat")).is_err());
    f.server.shutdown().await.unwrap();
}

#[tokio::test]
async fn git_history_broker_cancels_actual_process_on_logout() {
    use crate::{auth::Command, runtime::auth_command};
    let f = Fixture::new().await;
    let tool = program(
        &f._dir.0,
        "#!/bin/sh\nprintf '%s' \"$$\" > logout-pid\nexec /bin/sleep 30\n",
    );
    let broker = f.broker(tool);
    let pending = f.request(&broker, deadline());
    let pid = f.marker("logout-pid").await;
    auth_command(
        &f.server.shared.auth,
        Command::Logout {
            session_id: f.caller.session(),
        },
    )
    .await
    .unwrap();
    assert_eq!(
        tokio::time::timeout(Duration::from_secs(2), pending)
            .await
            .unwrap()
            .unwrap(),
        Err(Failure::Scope(files::Failure::Unauthorized))
    );
    broker.drain().await.unwrap();
    assert!(fs::read_to_string(format!("/proc/{pid}/stat")).is_err());
    f.server.shutdown().await.unwrap();
}

fn diff_input(id: uuid::Uuid) -> GitCommitDiffRequest {
    let payload = json!({"workspace_id":id,"commit_id":"a".repeat(40),"path":null});
    GitCommitDiffRequest::parse(&serde_json::to_vec(&payload).unwrap()).unwrap()
}

#[tokio::test]
async fn git_commit_diff_and_history_share_capacity_and_deadline_across_actual_children() {
    let f = Fixture::new().await;
    let tool = program(
        &f._dir.0,
        r#"#!/bin/sh
case " $* " in
  *" cat-file "*)
    printf '%s' "$$" > probe-process
    /bin/sleep .8
    printf '%s commit\n' aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa
    ;;
  *" show "*)
    printf '%s' "$$" > diff-process
    exec /bin/sleep 30
    ;;
  *" log "*)
    printf '%s' "$$" > history-process
    exec /bin/sleep 30
    ;;
esac
"#,
    );
    let broker = f.broker(tool);
    let started = Instant::now();
    let pending_diff = {
        let broker = broker.clone();
        let caller = f.caller.clone();
        let input = diff_input(f.workspace);
        tokio::spawn(async move {
            broker
                .commit_diff(caller, input, started + Duration::from_secs(2))
                .await
        })
    };
    let probe_pid = f.marker("probe-process").await;
    let pending_history = f.request(&broker, deadline());
    let history_pid = f.marker("history-process").await;
    let busy = Err(Failure::Scope(files::Failure::Busy));
    assert_eq!(
        broker
            .commit_diff(f.caller.clone(), diff_input(f.workspace), deadline())
            .await,
        busy
    );
    assert_eq!(
        broker
            .execute(f.caller.clone(), input(f.workspace), deadline())
            .await,
        busy
    );
    assert_eq!(
        broker
            .changes(f.caller.clone(), input(f.workspace), deadline())
            .await,
        busy
    );
    let worktree = GitWorktreeDiffRequest::new(
        *input(f.workspace).workspace_id(),
        sodashitsu_workspace_files::GitDiffMode::Unstaged,
        None,
    )
    .unwrap();
    assert_eq!(
        broker
            .worktree_diff(f.caller.clone(), worktree, deadline())
            .await,
        busy
    );
    let diff_pid = f.marker("diff-process").await;
    assert!(fs::read_to_string(format!("/proc/{probe_pid}/stat")).is_err());
    let limit = tokio::time::Instant::from_std(started + Duration::from_millis(2450));
    let result = tokio::time::timeout_at(limit, pending_diff)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(result, Err(Failure::Scope(files::Failure::Timeout)));
    pending_history.abort();
    assert!(pending_history.await.unwrap_err().is_cancelled());
    broker.drain().await.unwrap();
    for pid in [history_pid, diff_pid] {
        assert!(fs::read_to_string(format!("/proc/{pid}/stat")).is_err());
    }
    f.server.shutdown().await.unwrap();
}

#[tokio::test]
async fn git_history_scoped_status_holds_shared_capacity_and_rejects_a_replaced_project() {
    let f = Fixture::new().await;
    let tool = program(
        &f._dir.0,
        "#!/bin/sh\nprintf '%s' \"$$\" > scoped-status-pid\nwhile [ ! -f release-status ]; do /bin/sleep .02; done\nprintf '?? original\\000'\n",
    );
    let broker = f.broker(tool);
    let scoped = broker.reserve_project_status().unwrap();
    let other = broker.reserve_project_status().unwrap();
    let pool = OperationPool::new();
    let operation = pool
        .start(Duration::from_secs(4), {
            let project = f.project.clone();
            move |context| {
                let result = core::project_instance(context, &project)
                    .and_then(|expected| scoped.read(context, &project, &expected));
                Ok(result)
            }
        })
        .unwrap();

    let pid = tokio::time::timeout(Duration::from_secs(2), async {
        loop {
            if let Ok(pid) = fs::read_to_string(f.project.join("scoped-status-pid"))
                && !pid.is_empty()
            {
                break pid;
            }
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    })
    .await
    .unwrap();
    assert_eq!(
        broker
            .changes(f.caller.clone(), input(f.workspace), deadline())
            .await,
        Err(Failure::Scope(files::Failure::Busy))
    );
    let original = f.project.with_file_name("original-project");
    fs::rename(&f.project, &original).unwrap();
    fs::create_dir(&f.project).unwrap();
    fs::write(original.join("release-status"), []).unwrap();
    assert!(matches!(
        operation.wait().await,
        Outcome::Finished(Ok(Err(core::Error::Stale)))
    ));
    assert!(!Path::new(&format!("/proc/{pid}")).exists());
    let slot = broker.reserve_project_status().unwrap();
    assert!(matches!(
        broker.reserve_project_status(),
        Err(crate::runtime::Error::Busy)
    ));
    drop(slot);
    drop(other);
    broker.drain().await.unwrap();
    f.server.shutdown().await.unwrap();
}
