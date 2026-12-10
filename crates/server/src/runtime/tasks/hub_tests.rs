//! Private real Hub/Controller fixtures. SDK/browser transport is covered later.
use super::*;
use crate::runtime::bridge::{peer::fixture::PeerFixture, realm::Actor};
use crate::{
    auth::{AuthService, Command, Reply, Secret},
    runtime::{
        auth_command,
        panes::{Hub, Operation},
    },
};
use serde_json::json;
use sodashitsu_domain::{AppEdit, SessionDocument, Snapshot, Workspace};
use sodashitsu_extension_host::controller::{
    Controller, Options,
    ports::{Features, HandlerFuture, Ports},
    runtime::Clock,
};
use sodashitsu_machines::control::Role;
use sodashitsu_tasks::{extension_operator, machine_operator};
use std::{
    fs,
    os::unix::fs::PermissionsExt,
    path::PathBuf,
    sync::atomic::{AtomicU64, Ordering},
};
struct TestClock(AtomicU64);
impl Clock for TestClock {
    fn monotonic_ms(&self) -> u64 {
        self.0.load(Ordering::Acquire)
    }
    fn utc_ms(&self) -> u64 {
        self.monotonic_ms() + 10000
    }
}
struct Capture {
    ports: Arc<crate::runtime::extensions::ScreenPorts>,
    send: mpsc::Sender<RunContext>,
}
impl Ports for Capture {
    fn features(&self, c: &RunContext) -> std::result::Result<Features, BusinessError> {
        let features = self.ports.features(c)?;
        let _ = self.send.try_send(c.clone());
        Ok(features)
    }
    fn handle<'a>(
        &'a self,
        c: &'a RunContext,
        r: &'a sodashitsu_extension_host::request::Request,
    ) -> HandlerFuture<'a> {
        self.ports.handle(c, r)
    }
    fn stopped(&self, c: &RunContext) {
        self.ports.stopped(c);
    }
}
struct Fixture {
    path: PathBuf,
    files: Arc<StateFiles>,
    clients: Arc<Clients>,
    auth: AuthService,
    secret: Secret,
    hub: Hub,
    broker: Arc<Broker>,
    controller: Controller,
    context: RunContext,
    input: Prepare,
    clock: Arc<TestClock>,
    ports: Arc<crate::runtime::extensions::ScreenPorts>,
    displays: Arc<crate::runtime::displays::Broker>,
    apps: Arc<crate::runtime::apps::Broker>,
}
impl Fixture {
    async fn extension_request(&self, method: &str, params: Value) -> extension_operator::Summary {
        let request = sodashitsu_extension_host::request::parse_request(
            &json!({"id":1,"method":method,"params":params}).to_string(),
        )
        .unwrap();
        let result = self
            .broker
            .handle_operator(&self.context, &request)
            .await
            .unwrap();
        extension_operator::Summary::from_value(result).unwrap()
    }

    async fn operator_request(&self) -> extension_operator::Summary {
        self.extension_request(
            extension_operator::REQUEST_METHOD,
            json!({
                "pane_id": self.input.target().pane_id(),
                "instance_id": self.input.target().instance_id(),
                "task_file": "task.md",
                "kind": "codex"
            }),
        )
        .await
    }

    async fn new() -> Self {
        Self::configured(None, true, true).await
    }
    async fn configured(producer: Option<&str>, allow: bool, bound: bool) -> Self {
        let path = std::env::temp_dir().join(format!(
            "soda-task-hub-{}",
            sodashitsu_domain::new_id().unwrap()
        ));
        fs::create_dir(&path).unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o700)).unwrap();
        for name in ["project", "bin", "home"] {
            fs::create_dir(path.join(name)).unwrap();
        }
        fs::write(
            path.join("project/task.md"),
            "literal ' $(touch NEVER) 日本語",
        )
        .unwrap();
        fs::write(path.join("expected.txt"), "literal ' $(touch NEVER) 日本語").unwrap();
        for kind in Kind::ALL {
            let program = path.join("bin").join(kind.name());
            fs::write(&program,r##"#!/usr/bin/python3
from pathlib import Path
import os,sys,json
root=Path(__file__).parent.parent
kind=Path(__file__).name
flags={'agy':'--prompt-interactive','copilot':'-i'}
args=sys.argv[1:]
valid_flag=(len(args)==2 and args[0]==flags[kind]) if kind in flags else len(args)==1
message=args[-1] if args else ''
result={'kind':kind,'flag':valid_flag,'snapshot':message.startswith('Carry out') and message.endswith((root/'expected.txt').read_text()),'cwd':os.path.samefile('.',root/'project'),'tty':all(os.isatty(i) for i in range(3)),'home':os.environ.get('HOME')==str(root/'home'),'no_soda_secret':'SODA_TOKEN' not in os.environ and 'SODA_SESSION' not in os.environ}
with (root/'runs.jsonl').open('a') as output:output.write(json.dumps(result)+'\n')
print('TASK_RUN')
"##).unwrap();
            fs::set_permissions(program, fs::Permissions::from_mode(0o700)).unwrap();
        }
        let execution = if let Some(script) = producer {
            fs::write(path.join("producer.py"), script).unwrap();
            json!({"kind":"native","program":"/usr/bin/python3","args":[path.join("producer.py")]})
        } else {
            json!({"kind":"native","program":"/bin/sleep","args":["60"]})
        };
        let config = json!({"schema_version":1,"extensions":[{"id":"fixture","allow":if allow {vec!["agent-start"]} else {vec![]},"execution":execution,"main_view":{"title":"Task","display":"main","requires_project":true}}]});
        fs::write(
            path.join("extensions.json"),
            serde_json::to_vec(&config).unwrap(),
        )
        .unwrap();
        fs::set_permissions(
            path.join("extensions.json"),
            fs::Permissions::from_mode(0o600),
        )
        .unwrap();
        let clients = Clients::new();
        let (files, existing) = StateFiles::open(path.clone(), clients.clone())
            .await
            .unwrap();
        let disk = files.initialize_domain(existing).await.unwrap();
        let mut workspace = Workspace::single(
            path.join("project").to_str().unwrap().into(),
            "/bin/sh".into(),
        )
        .unwrap();
        workspace.project_dir = Some(path.join("project").to_str().unwrap().into());
        let wid = workspace.id;
        let mut snapshot = Snapshot::empty(0);
        snapshot.workspaces.push(workspace);
        let change = SessionDocument::new(snapshot)
            .unwrap()
            .plan_app(
                AppEdit::Create {
                    workspace_id: wid,
                    extension_key: "user:fixture".into(),
                    label: "App".into(),
                    cwd: "/tmp".into(),
                    shell: "/bin/sh".into(),
                },
                1,
            )
            .unwrap();
        let pane = change.added[0].id;
        let instance = match &change.added[0].content {
            sodashitsu_domain::PaneContent::App { binding } => binding.id,
            _ => panic!("app"),
        };
        let document = Arc::new(change.document);
        assert_eq!(
            files
                .save_domain(disk, document.clone())
                .await
                .unwrap()
                .result,
            Ok(())
        );
        let auth = AuthService::start(
            files.clone(),
            crate::auth::Options::default(),
            clients.clone(),
        )
        .unwrap();
        auth_command(&auth, Command::Initialize).await.unwrap();
        let Reply::TokenIssue {
            token: Some(token), ..
        } = auth_command(&auth, Command::EnsureToken).await.unwrap()
        else {
            panic!("token")
        };
        let Reply::Login {
            session_id: Some(secret),
        } = auth_command(&auth, Command::Login { token }).await.unwrap()
        else {
            panic!("login")
        };
        let hub = Hub::start(
            document,
            files.clone(),
            auth.clone(),
            clients.clone(),
            None,
            0,
        )
        .unwrap();
        let clock = Arc::new(TestClock(AtomicU64::new(0)));
        let env = [
            ("HOME".into(), path.join("home").into_os_string()),
            ("PATH".into(), path.join("bin").into_os_string()),
            ("TERM".into(), "xterm-256color".into()),
        ]
        .into();
        let broker = Broker::new_with_environment(
            hub.source(),
            clients.clone(),
            clock.clone(),
            files.clone(),
            path.join("bin").into_os_string(),
            env,
        )
        .unwrap();
        if bound {
            broker.bind(hub.task_handle()).unwrap();
        }
        let displays =
            crate::runtime::displays::Broker::new(hub.source(), clients.clone(), clock.clone())
                .unwrap();
        let apps =
            crate::runtime::apps::Broker::new(hub.source(), clients.clone(), auth.clone()).unwrap();
        let ports = Arc::new(
            crate::runtime::extensions::ScreenPorts::new(
                clients.clone(),
                displays.clone(),
                Some(apps.clone()),
            )
            .unwrap()
            .with_tasks(broker.clone()),
        );
        let (send, mut receive) = mpsc::channel(8);
        let mut options = Options::new(path.clone(), path.clone(), path.clone());
        options.clock = clock.clone();
        options
            .base_env
            .insert("HOME".into(), path.join("home").into_os_string());
        let controller = Controller::with_ports(
            options,
            Arc::new(Capture {
                ports: ports.clone(),
                send,
            }),
        )
        .unwrap();
        hub.source().bind_scope(controller.link()).unwrap();
        displays.bind(controller.link()).unwrap();
        apps.bind_controller(controller.link()).unwrap();
        controller.start().await.unwrap();
        let context = tokio::time::timeout(Duration::from_secs(5), receive.recv())
            .await
            .unwrap()
            .unwrap();
        assert_eq!(context.app_declarations().key(), "user:fixture");
        let input = Prepare::new(
            sodashitsu_tasks::Target::new(
                Id::parse(&pane.to_string()).unwrap(),
                Id::parse(&instance.to_string()).unwrap(),
            ),
            Kind::Codex,
            sodashitsu_tasks::RelativePath::parse("task.md").unwrap(),
        );
        Self {
            path,
            files,
            clients,
            auth,
            secret,
            hub,
            broker,
            controller,
            context,
            input,
            clock,
            ports,
            displays,
            apps,
        }
    }
    async fn prepare(&self) -> TaskStatus {
        self.broker
            .prepare(&self.context, self.input.clone())
            .await
            .unwrap()
    }
    fn start(&self, id: Id) -> std::result::Result<TaskStatus, BusinessError> {
        let value = self.broker.start(&self.context, id.as_uuid())?;
        Ok(TaskStatus::from_value(value).unwrap())
    }
    async fn settled(&self, id: Id) -> TaskStatus {
        tokio::time::timeout(Duration::from_secs(5), async {
            loop {
                let status=match self.broker.status(&self.context,id.as_uuid()) {
                    Ok(status)=>status,
                    Err(Error::Busy)=>{tokio::time::sleep(Duration::from_millis(1)).await;continue;},
                    Err(error)=>{
                        let records=self.broker.records.lock().unwrap();let record=records.values.get(&id.as_uuid());
                        panic!("private fixture status: {error:?}; clients={:?}; record={:?}; scope={}",self.clients.status(),record.map(|r|(r.state,r.error,r.effect,r.cleanup_incomplete)),self.context.authority.with_run(||()).is_ok());
                    }
                };
                if status.state().terminal() {
                    return status;
                }
                tokio::time::sleep(Duration::from_millis(1)).await;
            }
        })
        .await
        .unwrap()
    }
    async fn exited(&self, pane: Uuid) -> Value {
        tokio::time::timeout(Duration::from_secs(4), async {
            loop {
                let info = self
                    .hub
                    .call(self.secret.clone(), Operation::Info(pane))
                    .await
                    .unwrap();
                if info["status"] == "exited" {
                    return info;
                }
                tokio::time::sleep(Duration::from_millis(1)).await;
            }
        })
        .await
        .unwrap()
    }
    async fn audit_settled(&self, id: Id) -> TaskStatus {
        tokio::time::timeout(Duration::from_secs(5), async {
            loop {
                let status = {
                    let records = self.broker.records.lock().unwrap();
                    records.values.get(&id.as_uuid()).unwrap().status().unwrap()
                };
                if status.state().terminal() {
                    return status;
                }
                tokio::time::sleep(Duration::from_millis(1)).await;
            }
        })
        .await
        .unwrap()
    }
    async fn reload(&self) {
        tokio::time::timeout(Duration::from_secs(4), async {
            loop {
                match self.controller.reload().await {
                    Ok(()) => return,
                    Err(sodashitsu_extension_host::controller::Error::Busy) => {
                        tokio::time::sleep(Duration::from_millis(1)).await
                    }
                    Err(error) => panic!("private reload category {error:?}"),
                }
            }
        })
        .await
        .unwrap();
    }
    async fn close(self) {
        self.clients.stop();
        self.hub.wait_stopped().await.unwrap();
        let report = self.controller.stop().await;
        self.broker.shutdown().await.unwrap();
        self.apps.shutdown().await.unwrap();
        self.displays.wait_stopped().await.unwrap();
        let _ = auth_command(&self.auth, Command::Shutdown).await;
        self.auth.wait_stopped().await.unwrap();
        drop(self.ports);
        drop(self.apps);
        drop(self.displays);
        drop(self.broker);
        drop(self.controller);
        drop(self.hub);
        drop(self.auth);
        drop(self.files);
        fs::remove_dir_all(self.path).unwrap();
        assert!(report.complete);
    }
    fn count(&self) -> usize {
        fs::read_to_string(self.path.join("runs.jsonl"))
            .map(|text| text.lines().count())
            .unwrap_or(0)
    }
}
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn actual_start_persists_background_shell_then_runs_one_checked_agent() {
    let f = Fixture::new().await;
    let before = f.hub.current().unwrap();
    let prepared = f.prepare().await;
    fs::write(
        f.path.join("project/task.md"),
        "changed after snapshot, must not reread",
    )
    .unwrap();
    let queued = f.start(prepared.task_id()).unwrap();
    assert_eq!(queued.state(), TaskState::Queued);
    let started = f.settled(prepared.task_id()).await;
    assert_eq!(started.state(), TaskState::Started);
    let pane = started.pane_id().unwrap().as_uuid();
    let info = f.exited(pane).await;
    assert_eq!(info["exit"]["code"], json!(0));
    let after = f.hub.current().unwrap();
    assert_eq!(before.snapshot().focus, after.snapshot().focus);
    let persisted =
        SessionDocument::parse(&fs::read(f.path.join("session.json")).unwrap()).unwrap();
    assert_eq!(persisted, *after);
    let p = persisted
        .snapshot()
        .workspaces
        .iter()
        .flat_map(|w| &w.tabs)
        .flat_map(|t| &t.panes)
        .find(|p| p.id == pane)
        .unwrap();
    assert_eq!(p.content.terminal().unwrap().1, "/bin/sh");
    assert!(
        !String::from_utf8_lossy(&fs::read(f.path.join("session.json")).unwrap())
            .contains("literal '")
    );
    let body = fs::read_to_string(f.path.join("runs.jsonl")).unwrap();
    let result: Value = serde_json::from_str(body.lines().next().unwrap()).unwrap();
    assert_eq!(
        result,
        json!({"kind":"codex","flag":true,"snapshot":true,"cwd":true,"tty":true,"home":true,"no_soda_secret":true})
    );
    assert_eq!(f.count(), 1);
    assert_eq!(
        f.start(prepared.task_id()).unwrap().state(),
        TaskState::Started
    );
    assert_eq!(f.count(), 1);
    f.close().await;
}
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn unknown_cancelled_and_not_ready_ids_never_create_panes_or_agents() {
    let f = Fixture::new().await;
    let before = f.hub.current().unwrap();
    let unknown = Id::parse(&sodashitsu_domain::new_id().unwrap().to_string()).unwrap();
    assert_eq!(f.start(unknown).unwrap_err().code, "task_not_found");
    let ready = f.prepare().await;
    f.broker
        .cancel(&f.context, ready.task_id().as_uuid())
        .unwrap();
    assert_eq!(
        f.start(ready.task_id()).unwrap().state(),
        TaskState::Cancelled
    );
    assert_eq!(*f.hub.current().unwrap(), *before);
    assert_eq!(f.count(), 0);
    f.close().await;
}
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn normal_restart_opens_shell_without_replaying_task_arguments() {
    let f = Fixture::new().await;
    let ready = f.prepare().await;
    f.start(ready.task_id()).unwrap();
    let started = f.settled(ready.task_id()).await;
    let pane = started.pane_id().unwrap().as_uuid();
    let _ = f.exited(pane).await;
    assert_eq!(f.count(), 1);
    f.hub
        .call(f.secret.clone(), Operation::Start(pane))
        .await
        .unwrap();
    let info = f
        .hub
        .call(f.secret.clone(), Operation::Status(pane))
        .await
        .unwrap();
    assert_eq!(info["status"], "running");
    assert_eq!(f.count(), 1);
    f.close().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn ready_expiry_rejects_start_without_mutating_saved_domain() {
    let f = Fixture::new().await;
    let ready = f.prepare().await;
    let before = f.hub.current().unwrap();
    f.clock.0.store(limits::RECORD_TTL_MS, Ordering::Release);
    let rejected = f.start(ready.task_id()).is_err();
    let unchanged = *f.hub.current().unwrap() == *before;
    let empty = f.count() == 0;
    f.close().await;
    assert!(rejected && unchanged && empty);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn cancel_during_saved_pane_creation_preserves_unstarted_pane_and_no_agent() {
    let f = Fixture::new().await;
    let ready = f.prepare().await;
    let (entered, release) = f.files.pause_next_domain_prepared();
    f.start(ready.task_id()).unwrap();
    entered.await.unwrap();
    let no_early_agent = f.count() == 0;
    let ack = f
        .broker
        .cancel(&f.context, ready.task_id().as_uuid())
        .unwrap();
    assert_eq!(ack.state(), TaskState::Creating);
    release.send(()).unwrap();
    let status = f.settled(ready.task_id()).await;
    let pane = status.pane_id().unwrap().as_uuid();
    let info = f
        .hub
        .call(f.secret.clone(), Operation::Status(pane))
        .await
        .unwrap();
    let no_agent = f.count() == 0;
    f.close().await;
    assert!(no_early_agent && no_agent);
    assert_eq!(status.state(), TaskState::Cancelled);
    assert_eq!(status.save_effect(), SaveEffect::Replaced);
    assert_eq!(info["status"], "not_running");
    assert!(status.run_id().is_none());
}
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn start_deadline_during_save_prevents_activation_after_publication() {
    let f = Fixture::new().await;
    let ready = f.prepare().await;
    let (entered, release) = f.files.pause_next_domain_prepared();
    f.start(ready.task_id()).unwrap();
    entered.await.unwrap();
    f.clock.0.store(limits::START_TIMEOUT_MS, Ordering::Release);
    release.send(()).unwrap();
    let status = f.settled(ready.task_id()).await;
    let no_agent = f.count() == 0;
    f.close().await;
    assert!(no_agent);
    assert_eq!(status.state(), TaskState::Cancelled);
    assert_eq!(status.save_effect(), SaveEffect::Replaced);
    assert!(status.pane_id().is_some());
    assert!(status.run_id().is_none());
}
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn failed_save_before_replacement_never_launches_or_publishes_pane() {
    let f = Fixture::new().await;
    let before = f.hub.current().unwrap();
    let ready = f.prepare().await;
    let (entered, release) = f.files.pause_next_domain_save();
    f.start(ready.task_id()).unwrap();
    entered.await.unwrap();
    fs::rename(
        f.path.join("session.json"),
        f.path.join("original-session.json"),
    )
    .unwrap();
    fs::create_dir(f.path.join("session.json")).unwrap();
    release.send(()).unwrap();
    let status = f.audit_settled(ready.task_id()).await;
    let unchanged = *f.hub.current().unwrap() == *before;
    let no_agent = f.count() == 0;
    f.close().await;
    assert!(unchanged && no_agent);
    assert_eq!(status.state(), TaskState::Failed);
    assert_eq!(status.error(), Some(ErrorCode::TaskSaveFailed));
    assert_eq!(status.save_effect(), SaveEffect::None);
    assert!(status.run_id().is_none());
}
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn unknown_atomic_replace_keeps_unknown_result_and_never_launches_agent() {
    let f = Fixture::new().await;
    let before = f.hub.current().unwrap();
    let ready = f.prepare().await;
    let (entered, release) = f.files.pause_next_domain_prepared();
    f.start(ready.task_id()).unwrap();
    entered.await.unwrap();
    fs::rename(
        f.path.join("session.json"),
        f.path.join("original-session.json"),
    )
    .unwrap();
    fs::create_dir(f.path.join("session.json")).unwrap();
    release.send(()).unwrap();
    let status = f.audit_settled(ready.task_id()).await;
    let unchanged = *f.hub.current().unwrap() == *before;
    let no_agent = f.count() == 0;
    f.close().await;
    assert!(unchanged && no_agent);
    assert_eq!(status.state(), TaskState::Unknown);
    assert_eq!(status.error(), Some(ErrorCode::TaskResultUnknown));
    assert_eq!(status.save_effect(), SaveEffect::Unknown);
    assert!(status.run_id().is_none());
}
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn replaced_save_with_cleanup_failure_keeps_published_unstarted_pane() {
    let f = Fixture::new().await;
    let ready = f.prepare().await;
    let (entered, release) = f.files.pause_next_domain_prepared();
    f.start(ready.task_id()).unwrap();
    entered.await.unwrap();
    let temporary = fs::read_dir(&f.path)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .find(|path| {
            path.file_name()
                .unwrap()
                .to_str()
                .unwrap()
                .starts_with(".soda-tmp-")
                && fs::read(path.join("data"))
                    .ok()
                    .is_some_and(|bytes| SessionDocument::parse(&bytes).is_ok())
        })
        .unwrap();
    fs::write(temporary.join("foreign"), "owned fixture only").unwrap();
    release.send(()).unwrap();
    let status = f.audit_settled(ready.task_id()).await;
    let pane = status.pane_id().unwrap().as_uuid();
    let published = f
        .hub
        .current()
        .unwrap()
        .snapshot()
        .workspaces
        .iter()
        .flat_map(|w| &w.tabs)
        .flat_map(|t| &t.panes)
        .any(|p| p.id == pane);
    let saved = SessionDocument::parse(&fs::read(f.path.join("session.json")).unwrap()).unwrap();
    let saved_pane = saved
        .snapshot()
        .workspaces
        .iter()
        .flat_map(|w| &w.tabs)
        .flat_map(|t| &t.panes)
        .any(|p| p.id == pane);
    let no_agent = f.count() == 0;
    f.close().await;
    assert!(published && saved_pane && no_agent);
    assert_eq!(status.state(), TaskState::Failed);
    assert_eq!(status.save_effect(), SaveEffect::Replaced);
    assert!(status.cleanup_incomplete());
    assert!(status.run_id().is_none());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn preparing_id_rejects_start_and_records_no_execution() {
    let f = Fixture::new().await;
    let gate = super::tests::Gate::new();
    *f.broker.prepared_gate.lock().unwrap() = Some(gate.clone());
    let broker = f.broker.clone();
    let context = f.context.clone();
    let input = f.input.clone();
    let caller = tokio::spawn(async move { broker.prepare(&context, input).await });
    tokio::time::timeout(Duration::from_secs(4), async {
        while gate.entered.load(Ordering::Acquire) == 0 {
            tokio::time::sleep(Duration::from_millis(1)).await;
        }
    })
    .await
    .unwrap();
    let id = Id::parse(
        &f.broker
            .records
            .lock()
            .unwrap()
            .values
            .keys()
            .next()
            .unwrap()
            .to_string(),
    )
    .unwrap();
    let code = f.start(id).unwrap_err().code;
    gate.release.send_replace(true);
    caller.await.unwrap().unwrap();
    let count = f.count();
    f.close().await;
    assert_eq!(code, "task_not_ready");
    assert_eq!(count, 0);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn ignored_start_receipt_and_repeat_known_id_never_replays_creation() {
    let f = Fixture::new().await;
    let ready = f.prepare().await;
    let (entered, release) = f.files.pause_next_domain_prepared();
    // A lost response after enqueue cannot cancel the already-owned Hub operation.
    let broker = f.broker.clone();
    let context = f.context.clone();
    let id = ready.task_id();
    let caller = tokio::spawn(async move { broker.start(&context, id.as_uuid()) });
    let _ = caller.await.unwrap().unwrap();
    entered.await.unwrap();
    let repeated = f.start(id).unwrap();
    assert_eq!(repeated.state(), TaskState::Creating);
    release.send(()).unwrap();
    let started = f.settled(id).await;
    f.exited(started.pane_id().unwrap().as_uuid()).await;
    let again = f.start(id).unwrap();
    let count = f.count();
    f.close().await;
    assert_eq!(again.state(), TaskState::Started);
    assert_eq!(count, 1);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn shared_hub_queue_32_busy_keeps_prepared_task_ready_and_auth_path_intact() {
    let f = Fixture::new().await;
    let ready = f.prepare().await;
    let mut permits = Vec::new();
    for _ in 0..32 {
        permits.push(f.hub.task_handle().reserve().unwrap());
    }
    let busy = f.start(ready.task_id()).unwrap_err().code;
    let authenticated_busy = matches!(
        f.hub
            .call(
                f.secret.clone(),
                Operation::Info(f.input.target().pane_id().as_uuid())
            )
            .await,
        Err(Error::Busy)
    );
    let still_ready = f
        .broker
        .status(&f.context, ready.task_id().as_uuid())
        .unwrap()
        .state();
    drop(permits);
    f.start(ready.task_id()).unwrap();
    let status = f.settled(ready.task_id()).await;
    f.exited(status.pane_id().unwrap().as_uuid()).await;
    let count = f.count();
    f.close().await;
    assert_eq!(busy, "task_busy");
    assert!(authenticated_busy);
    assert_eq!(still_ready, TaskState::Ready);
    assert_eq!(count, 1);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn each_supported_kind_uses_its_interactive_argv_on_actual_pty() {
    let f = Fixture::new().await;
    for kind in Kind::ALL {
        let input = Prepare::new(f.input.target(), kind, f.input.task_file().clone());
        let ready = f.broker.prepare(&f.context, input).await.unwrap();
        f.start(ready.task_id()).unwrap();
        let started = f.settled(ready.task_id()).await;
        assert_eq!(started.state(), TaskState::Started);
        f.exited(started.pane_id().unwrap().as_uuid()).await;
    }
    let results = fs::read_to_string(f.path.join("runs.jsonl")).unwrap();
    let valid = results.lines().all(|line| {
        let value: Value = serde_json::from_str(line).unwrap();
        ["flag", "snapshot", "cwd", "tty", "home", "no_soda_secret"]
            .iter()
            .all(|field| value[field] == true)
    });
    let count = f.count();
    f.close().await;
    assert!(valid);
    assert_eq!(count, 5);
}
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn failed_exec_after_save_keeps_existing_pane_and_reports_spawn_failure() {
    let f = Fixture::new().await;
    let ready = f.prepare().await;
    fs::write(f.path.join("bin/codex"), "#!/no-soda-fixture-interpreter\n").unwrap();
    f.start(ready.task_id()).unwrap();
    let status = f.settled(ready.task_id()).await;
    let pane = status.pane_id().unwrap().as_uuid();
    let info = f
        .hub
        .call(f.secret.clone(), Operation::Status(pane))
        .await
        .unwrap();
    let count = f.count();
    f.close().await;
    assert_eq!(status.state(), TaskState::Failed);
    assert_eq!(status.error(), Some(ErrorCode::TaskSpawnFailed));
    assert_eq!(status.save_effect(), SaveEffect::Replaced);
    assert_eq!(info["status"], "not_running");
    assert_eq!(count, 0);
}
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn project_directory_replacement_during_save_prevents_agent_activation() {
    let f = Fixture::new().await;
    let ready = f.prepare().await;
    let (entered, release) = f.files.pause_next_domain_prepared();
    f.start(ready.task_id()).unwrap();
    entered.await.unwrap();
    fs::rename(f.path.join("project"), f.path.join("retired-project")).unwrap();
    fs::create_dir(f.path.join("project")).unwrap();
    release.send(()).unwrap();
    let status = f.settled(ready.task_id()).await;
    let count = f.count();
    f.close().await;
    assert_eq!(status.state(), TaskState::Failed);
    assert_eq!(status.error(), Some(ErrorCode::TaskChanged));
    assert_eq!(status.save_effect(), SaveEffect::Replaced);
    assert!(status.pane_id().is_some());
    assert!(status.run_id().is_none());
    assert_eq!(count, 0);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn machine_operator_claim_moves_the_snapshot_once_and_keeps_the_physical_owner() {
    use extension_operator::State;
    use machine_operator::{Claim, Reply, Request};

    let f = Fixture::new().await;
    let pending = f.operator_request().await;
    assert_eq!(pending.state, State::Pending);
    let instance = sodashitsu_domain::new_id().unwrap();
    let link = PeerFixture::new(instance).await;
    let second = link.another_peer().await;
    let actor = Actor::authenticated_fixture(&f.auth, &link.proof, Role::TerminalClient);
    let other = Actor::authenticated_fixture(&f.auth, &second.proof, Role::TerminalClient);
    let summary = Actor::authenticated_fixture(&f.auth, &link.proof, Role::Summary);
    let workspace_id = pending.workspace_id;
    let request_id = pending.request_id;
    let list = Request::List {
        workspace_id,
        after_request_id: None,
    };
    let request = Request::Claim {
        workspace_id,
        request_id,
    };
    assert!(matches!(
        f.broker.machine_operator(&summary, &list).await,
        Err(Error::Unauthorized)
    ));
    assert!(
        matches!(f.broker.machine_operator(&actor, &list).await, Ok(Reply::Listed { requests, .. }) if requests == [pending.clone()])
    );
    fs::write(f.path.join("project/task.md"), "new text after prepare").unwrap();
    let (first, second_claim) = tokio::join!(
        f.broker.machine_operator(&actor, &request),
        f.broker.machine_operator(&other, &request),
    );
    let (first, winner, loser, rejected) = if first.is_ok() {
        (first, &actor, &other, second_claim)
    } else {
        (second_claim, &other, &actor, first)
    };
    assert!(matches!(rejected, Err(Error::Conflict)));
    let Reply::Claimed {
        request: approved,
        instruction,
        claim,
    } = first.unwrap()
    else {
        panic!("successful owner must receive the prepared request");
    };
    assert_eq!(approved, pending);
    assert_eq!(instruction.as_str(), "literal ' $(touch NEVER) 日本語");
    assert!(matches!(
        f.broker.machine_operator(winner, &request).await,
        Err(Error::Conflict)
    ));
    let mut wrong = *claim.bytes();
    wrong[0] ^= 1;
    let wrong = Request::Check {
        workspace_id,
        request_id,
        claim: Claim::new(wrong).unwrap(),
    };
    let check = Request::Check {
        workspace_id,
        request_id,
        claim,
    };
    assert!(matches!(
        f.broker.machine_operator(winner, &wrong).await,
        Err(Error::NotFound)
    ));
    assert!(matches!(
        f.broker.machine_operator(loser, &check).await,
        Err(Error::NotFound)
    ));
    assert!(matches!(
        f.broker.machine_operator(winner, &check).await,
        Ok(Reply::Current { .. })
    ));
    assert!(
        matches!(f.broker.machine_operator(winner, &list).await, Ok(Reply::Listed { requests, .. }) if requests.is_empty())
    );
    let status = f
        .extension_request(
            extension_operator::CANCEL_METHOD,
            json!({"request_id": request_id}),
        )
        .await;
    assert_eq!(status.state, State::Claimed);
    assert!(
        f.broker.records.lock().unwrap().operators[&request_id]
            .body_for_test()
            .is_none()
    );
    if std::ptr::eq(winner, &actor) {
        link.close_peer();
    } else {
        second.close_peer();
    }
    assert!(matches!(
        f.broker.machine_operator(winner, &check).await,
        Err(Error::Unauthorized)
    ));
    let status = f
        .extension_request(
            extension_operator::STATUS_METHOD,
            json!({"request_id": request_id}),
        )
        .await;
    assert_eq!(
        status.state,
        State::Failed(extension_operator::Failure::Changed)
    );
    assert!(matches!(
        f.broker.machine_operator(loser, &request).await,
        Err(Error::Conflict)
    ));
    f.close().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn machine_operator_finishes_once_and_keeps_the_result_only_for_the_current_project() {
    use extension_operator::State;
    use machine_operator::{Claim, Reply, Request};
    use sodashitsu_tasks::operator::{Activation, Location};

    let f = Fixture::new().await;
    let pending = f.operator_request().await;
    let link = PeerFixture::new(sodashitsu_domain::new_id().unwrap()).await;
    let other_link = link.another_peer().await;
    let actor = Actor::authenticated_fixture(&f.auth, &link.proof, Role::TerminalClient);
    let other = Actor::authenticated_fixture(&f.auth, &other_link.proof, Role::TerminalClient);
    let summary = Actor::authenticated_fixture(&f.auth, &link.proof, Role::Summary);
    let workspace_id = pending.workspace_id;
    let request_id = pending.request_id;
    let claim_request = Request::Claim {
        workspace_id,
        request_id,
    };
    let Reply::Claimed { claim, .. } = f
        .broker
        .machine_operator(&actor, &claim_request)
        .await
        .unwrap()
    else {
        panic!("the current actor must receive the claim");
    };
    let new_id = || Id::parse(&sodashitsu_domain::new_id().unwrap().to_string()).unwrap();
    let location = Location {
        workspace: new_id(),
        tab: new_id(),
        pane: new_id(),
        run: new_id(),
    };
    let report = |proof, result| Request::Finish {
        workspace_id,
        request_id,
        claim: proof,
        result,
    };
    let make_claim = || Claim::new(*claim.bytes()).unwrap();
    let launch = report(make_claim(), Activation::Launched(location));
    let replacement = report(make_claim(), Activation::Unknown);
    let mut wrong = *claim.bytes();
    wrong[0] ^= 1;
    let incorrect = report(Claim::new(wrong).unwrap(), Activation::Unknown);
    for (caller, request, expected) in [
        (&other, &launch, Error::NotFound),
        (&summary, &launch, Error::Unauthorized),
        (&actor, &incorrect, Error::NotFound),
    ] {
        assert_eq!(
            f.broker
                .machine_operator(caller, request)
                .await
                .unwrap_err(),
            expected
        );
    }
    assert!(
        matches!(f.broker.machine_operator(&actor, &launch).await.unwrap(), Reply::Finished {
        workspace_id: replied_workspace, request_id: replied_request,
    } if replied_workspace == workspace_id && replied_request == request_id)
    );
    assert!(matches!(
        f.broker.machine_operator(&actor, &replacement).await,
        Err(Error::Conflict)
    ));
    assert!(matches!(
        f.broker.machine_operator(&other, &replacement).await,
        Err(Error::NotFound)
    ));

    let status = || {
        f.extension_request(
            extension_operator::STATUS_METHOD,
            json!({"request_id":request_id}),
        )
    };
    let result = status().await;
    assert_eq!(result.state, State::Launched);
    assert!(
        result.to_value().get("claim").is_none() && result.to_value().get("location").is_none()
    );
    let stored_activation =
        || f.broker.records.lock().unwrap().operators[&request_id].activation_for_test();
    assert_eq!(stored_activation(), Some(Activation::Launched(location)));
    link.close_peer();
    assert_eq!(status().await.state, State::Launched);
    assert_eq!(stored_activation(), Some(Activation::Launched(location)));
    let project = f.path.join("project");
    let former = f.path.join("former-project");
    fs::rename(&project, &former).unwrap();
    fs::create_dir(&project).unwrap();
    let request = sodashitsu_extension_host::request::parse_request(
        &json!({"id":1,
            "method":extension_operator::STATUS_METHOD, "params":{"request_id":request_id},
        })
        .to_string(),
    )
    .unwrap();
    assert!(
        f.broker
            .handle_operator(&f.context, &request)
            .await
            .is_err()
    );
    assert_eq!(stored_activation(), None);
    fs::rename(&project, f.path.join("replacement-project")).unwrap();
    fs::rename(former, project).unwrap();
    assert!(
        f.broker
            .handle_operator(&f.context, &request)
            .await
            .is_err()
    );
    f.close().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn machine_operator_check_retires_a_changed_project_and_expired_requests() {
    use extension_operator::State;
    use machine_operator::{Reply, Request};

    let f = Fixture::new().await;
    let pending = f.operator_request().await;
    let link = PeerFixture::new(sodashitsu_domain::new_id().unwrap()).await;
    let actor = Actor::authenticated_fixture(&f.auth, &link.proof, Role::TerminalClient);
    let workspace_id = pending.workspace_id;
    let request_id = pending.request_id;
    let request = Request::Claim {
        workspace_id,
        request_id,
    };
    let wrong = Request::Claim {
        workspace_id: request_id,
        request_id,
    };
    assert!(matches!(
        f.broker.machine_operator(&actor, &wrong).await,
        Err(Error::NotFound)
    ));
    let Reply::Claimed { claim, .. } = f.broker.machine_operator(&actor, &request).await.unwrap()
    else {
        panic!("expected claim");
    };
    let check = Request::Check {
        workspace_id,
        request_id,
        claim,
    };
    fs::rename(f.path.join("project"), f.path.join("previous")).unwrap();
    fs::create_dir(f.path.join("project")).unwrap();
    assert!(matches!(
        f.broker.machine_operator(&actor, &check).await,
        Err(Error::Conflict)
    ));
    let status = f
        .extension_request(
            extension_operator::STATUS_METHOD,
            json!({"request_id": request_id}),
        )
        .await;
    assert_eq!(
        status.state,
        State::Failed(extension_operator::Failure::Changed)
    );
    f.clock.0.store(600_000, Ordering::Release);
    assert!(matches!(
        f.broker.machine_operator(&actor, &request).await,
        Err(Error::NotFound)
    ));
    f.close().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn machine_operator_does_not_consume_the_request_when_the_link_closes_during_project_io() {
    use extension_operator::State;
    use machine_operator::{Reply, Request};

    let f = Fixture::new().await;
    let pending = f.operator_request().await;
    let link = PeerFixture::new(sodashitsu_domain::new_id().unwrap()).await;
    let next = link.another_peer().await;
    let actor = Actor::authenticated_fixture(&f.auth, &link.proof, Role::TerminalClient);
    let next_actor = Actor::authenticated_fixture(&f.auth, &next.proof, Role::TerminalClient);
    let request = Request::Claim {
        workspace_id: pending.workspace_id,
        request_id: pending.request_id,
    };

    let (entered, observed) = oneshot::channel();
    let (release, resume) = std::sync::mpsc::channel();
    *f.broker.operator_observed_pause.lock().unwrap() = Some(super::tests::OperatorPause {
        entered,
        release: resume,
    });
    let revoke = async {
        observed.await.unwrap();
        link.close_peer();
        release.send(()).unwrap();
    };
    let (first, ()) = tokio::join!(f.broker.machine_operator(&actor, &request), revoke);
    assert!(matches!(first, Err(Error::Unauthorized)));
    let current = f
        .extension_request(
            extension_operator::STATUS_METHOD,
            json!({"request_id": pending.request_id}),
        )
        .await;
    assert_eq!(current.state, State::Pending);
    assert!(matches!(
        f.broker.machine_operator(&next_actor, &request).await,
        Ok(Reply::Claimed { .. })
    ));
    f.close().await;
}
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn actual_run_permission_revocation_during_save_blocks_old_activation() {
    let f = Fixture::new().await;
    let ready = f.prepare().await;
    let (entered, release) = f.files.pause_next_domain_prepared();
    f.start(ready.task_id()).unwrap();
    entered.await.unwrap();
    let path = f.path.join("extensions.json");
    let mut config: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    config["extensions"][0]["allow"] = json!([]);
    fs::write(path, serde_json::to_vec(&config).unwrap()).unwrap();
    f.reload().await;
    release.send(()).unwrap();
    let status = f.audit_settled(ready.task_id()).await;
    let count = f.count();
    f.close().await;
    assert_ne!(status.state(), TaskState::Started);
    assert_eq!(status.save_effect(), SaveEffect::Replaced);
    assert!(status.run_id().is_none());
    assert_eq!(count, 0);
}
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn shutdown_waits_for_accepted_save_and_cancels_uncommitted_activation() {
    let f = Fixture::new().await;
    let ready = f.prepare().await;
    let (entered, release) = f.files.pause_next_domain_prepared();
    f.start(ready.task_id()).unwrap();
    entered.await.unwrap();
    f.clients.stop();
    let waiting = tokio::time::timeout(Duration::from_millis(30), f.hub.wait_stopped())
        .await
        .is_err();
    let owned = f.files.in_flight() > 0;
    release.send(()).unwrap();
    let status = f.audit_settled(ready.task_id()).await;
    let count = f.count();
    f.close().await;
    assert!(waiting && owned);
    assert_eq!(status.state(), TaskState::Cancelled);
    assert_eq!(status.save_effect(), SaveEffect::Replaced);
    assert!(status.run_id().is_none());
    assert_eq!(count, 0);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn committed_activation_survives_late_cancel_and_actual_permission_revocation() {
    let f = Fixture::new().await;
    let gate = super::tests::Gate::new();
    *f.broker.commit_gate.lock().unwrap() = Some(gate.clone());
    let ready = f.prepare().await;
    f.start(ready.task_id()).unwrap();
    tokio::time::timeout(Duration::from_secs(4), async {
        while gate.entered.load(Ordering::Acquire) == 0 {
            tokio::time::sleep(Duration::from_millis(1)).await;
        }
    })
    .await
    .unwrap();
    let pane = f
        .broker
        .status(&f.context, ready.task_id().as_uuid())
        .unwrap()
        .pane_id()
        .unwrap()
        .as_uuid();
    let committed = f.broker.cancel(&f.context, ready.task_id().as_uuid());
    let no_early_process = f.count() == 0;
    let path = f.path.join("extensions.json");
    let mut config: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    config["extensions"][0]["allow"] = json!([]);
    fs::write(path, serde_json::to_vec(&config).unwrap()).unwrap();
    f.reload().await;
    gate.release.send_replace(true);
    f.exited(pane).await;
    let started = f.audit_settled(ready.task_id()).await;
    let count = f.count();
    f.close().await;
    let committed = committed.unwrap();
    assert_eq!(committed.state(), TaskState::Committed);
    assert!(!committed.cancel_allowed());
    assert!(no_early_process);
    assert_eq!(started.state(), TaskState::Started);
    assert_eq!(count, 1);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn permission_revocation_after_resource_preparation_is_checked_at_final_commit() {
    let f = Fixture::new().await;
    let gate = super::tests::Gate::new();
    *f.broker.before_commit_gate.lock().unwrap() = Some(gate.clone());
    let ready = f.prepare().await;
    f.start(ready.task_id()).unwrap();
    tokio::time::timeout(Duration::from_secs(4), async {
        while gate.entered.load(Ordering::Acquire) == 0 {
            tokio::time::sleep(Duration::from_millis(1)).await;
        }
    })
    .await
    .unwrap();
    let phase = f
        .broker
        .status(&f.context, ready.task_id().as_uuid())
        .unwrap()
        .state();
    let path = f.path.join("extensions.json");
    let mut config: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    config["extensions"][0]["allow"] = json!([]);
    fs::write(path, serde_json::to_vec(&config).unwrap()).unwrap();
    f.reload().await;
    gate.release.send_replace(true);
    let status = f.audit_settled(ready.task_id()).await;
    let count = f.count();
    f.close().await;
    assert_eq!(phase, TaskState::Creating);
    assert_eq!(status.state(), TaskState::Failed);
    assert_eq!(status.error(), Some(ErrorCode::TaskStale));
    assert!(status.run_id().is_none());
    assert_eq!(count, 0);
}

async fn transport_result(f: &Fixture) -> Value {
    tokio::time::timeout(Duration::from_secs(12), async {
        loop {
            if let Ok(bytes) = fs::read(f.path.join("transport.json"))
                && let Ok(value) = serde_json::from_slice::<Value>(&bytes)
            {
                return value;
            }
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    })
    .await
    .unwrap()
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn actual_stdio_screen_provider_hello_five_methods_save_spawn_status_and_cancel() {
    let f = Fixture::configured(Some(include_str!("stdio_fixture.py")), true, true).await;
    let result = transport_result(&f).await;
    if let Some(pane) = result["pane_id"].as_str() {
        f.exited(Uuid::parse_str(pane).unwrap()).await;
    }
    let runs = f.count();
    let records = f.broker.records.lock().unwrap().values.len();
    f.close().await;
    assert_eq!(
        result["available"], true,
        "private producer result: {result}"
    );
    assert_eq!(result["started"], true);
    assert_eq!(result["repeat"], true);
    assert_eq!(result["cancelled"], true);
    assert_eq!(runs, 1);
    assert_eq!(records, 2);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn actual_stdio_without_allow_or_bound_hub_has_no_task_feature_or_effect() {
    for (allow, bound) in [(false, true), (true, false)] {
        let f = Fixture::configured(Some(include_str!("stdio_fixture.py")), allow, bound).await;
        let result = transport_result(&f).await;
        let empty = f.broker.records.lock().unwrap().values.is_empty();
        let no_runs = f.count() == 0;
        let unchanged = f.hub.source().current().unwrap().snapshot().workspaces[0].tabs[0]
            .panes
            .len()
            == 1;
        f.close().await;
        assert_eq!(result, json!({"available":false,"rejected":true}));
        assert!(empty && no_runs && unchanged);
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn feature_admission_uses_actual_authority_not_copied_allow_and_closes_with_provider() {
    for allow in [true, false] {
        let f = Fixture::configured(None, allow, true).await;
        let mut context = f.context.clone();
        context.allow = if allow {
            vec![]
        } else {
            vec![Allow::AgentStart]
        };
        let methods = f.ports.features(&context).unwrap().methods;
        let mut advertised: Vec<_> = methods
            .iter()
            .map(String::as_str)
            .filter(|name| name.starts_with("task."))
            .collect();
        advertised.sort_unstable();
        let unavailable = crate::runtime::extensions::ScreenPorts::new(
            f.clients.clone(),
            f.displays.clone(),
            Some(f.apps.clone()),
        )
        .unwrap();
        let without_provider = unavailable.features(&context).unwrap().methods;
        f.broker.shutdown().await.unwrap();
        let after_shutdown = f.ports.features(&context).unwrap().methods;
        f.close().await;
        let expected: &[&str] = if allow {
            &[
                "task.cancel",
                "task.kinds",
                "task.operator_cancel",
                "task.operator_prompt",
                "task.operator_prompt_status",
                "task.operator_request",
                "task.operator_status",
                "task.prepare",
                "task.start",
                "task.status",
            ]
        } else {
            &[]
        };
        assert_eq!(advertised, expected);
        assert!(!without_provider.iter().any(|m| m.starts_with("task.")));
        assert!(!after_shutdown.iter().any(|m| m.starts_with("task.")));
    }
}

async fn prompt_call(
    fixture: &Fixture,
    method: &str,
    params: Value,
) -> std::result::Result<Value, BusinessError> {
    let request = sodashitsu_extension_host::request::parse_request(
        &json!({"id":1,"method":method,"params":params}).to_string(),
    )
    .unwrap();
    fixture
        .broker
        .handle(&fixture.context, &request)
        .await
        .map(|reply| reply.expect("prompt request handled"))
}

async fn finish_prompt_fixture(
    fixture: &Fixture,
    actor: &Actor,
    pending: &extension_operator::Summary,
    result: sodashitsu_tasks::operator::Activation,
) -> machine_operator::Claim {
    let machine_operator::Reply::Claimed { claim, .. } = fixture
        .broker
        .machine_operator(
            actor,
            &machine_operator::Request::Claim {
                workspace_id: pending.workspace_id,
                request_id: pending.request_id,
            },
        )
        .await
        .unwrap()
    else {
        panic!("expected a current operator claim")
    };
    let proof = machine_operator::Claim::new(*claim.bytes()).unwrap();
    fixture
        .broker
        .machine_operator(
            actor,
            &machine_operator::Request::Finish {
                workspace_id: pending.workspace_id,
                request_id: pending.request_id,
                claim,
                result,
            },
        )
        .await
        .unwrap();
    proof
}

fn prompt_launch_fixture() -> sodashitsu_tasks::operator::Activation {
    use sodashitsu_tasks::operator::{Activation, Location};
    let id = || Id::parse(&sodashitsu_domain::new_id().unwrap().to_string()).unwrap();
    Activation::Launched(Location {
        workspace: id(),
        tab: id(),
        pane: id(),
        run: id(),
    })
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn operator_prompt_confines_content_to_a_live_launch_and_immutable_receipt() {
    use extension_operator::{PROMPT_METHOD, PROMPT_STATUS_METHOD};
    use std::os::unix::fs::symlink;

    let f = Fixture::new().await;
    let pending = f.operator_request().await;
    let link = PeerFixture::new(sodashitsu_domain::new_id().unwrap()).await;
    let actor = Actor::authenticated_fixture(&f.auth, &link.proof, Role::TerminalClient);
    let root = f.path.join("project");
    let prompt = |file| {
        json!({
            "pane_id": pending.origin.target().pane_id(),
            "instance_id": pending.origin.target().instance_id(),
            "request_id": pending.request_id, "task_file":file,
        })
    };
    fs::write(root.join("more.md"), "original instructions").unwrap();
    assert_eq!(
        prompt_call(&f, PROMPT_METHOD, prompt("more.md"))
            .await
            .unwrap_err()
            .code,
        "task_not_found"
    );
    finish_prompt_fixture(&f, &actor, &pending, prompt_launch_fixture()).await;

    let source = f.hub.source();
    let current = source.current().unwrap();
    let other = current
        .plan_app(
            AppEdit::Create {
                workspace_id: pending.workspace_id.as_uuid(),
                extension_key: f.context.app_declarations().key().into(),
                label: "App".into(),
                cwd: "/tmp".into(),
                shell: "/bin/sh".into(),
            },
            2,
        )
        .unwrap();
    let sodashitsu_domain::PaneContent::App { binding } = &other.added[0].content else {
        panic!("expected another app instance")
    };
    let mut other_app = prompt("more.md");
    other_app["pane_id"] = json!(other.added[0].id);
    other_app["instance_id"] = json!(binding.id);
    source
        .publish_fixture(&current, Arc::new(other.document), &f.clients)
        .unwrap();
    assert_eq!(
        prompt_call(&f, PROMPT_METHOD, other_app)
            .await
            .unwrap_err()
            .code,
        "task_not_found"
    );

    fs::write(root.join("empty.md"), b"").unwrap();
    fs::write(root.join("bad.md"), [0xff]).unwrap();
    fs::write(root.join("large.md"), vec![b'x'; 64 * 1024 + 1]).unwrap();
    fs::write(f.path.join("outside.md"), "outside project").unwrap();
    symlink(f.path.join("outside.md"), root.join("outside.md")).unwrap();
    for (file, reason) in [
        ("empty.md", "task_file_invalid"),
        ("bad.md", "task_file_invalid"),
        ("large.md", "task_file_invalid"),
        ("outside.md", "task_unavailable"),
    ] {
        assert_eq!(
            prompt_call(&f, PROMPT_METHOD, prompt(file))
                .await
                .unwrap_err()
                .code,
            reason,
            "{file}"
        );
    }
    let receipt = prompt_call(&f, PROMPT_METHOD, prompt("more.md"))
        .await
        .unwrap();
    let query = json!({
        "pane_id": pending.origin.target().pane_id(),
        "instance_id": pending.origin.target().instance_id(),
        "request_id": pending.request_id, "instruction_id": receipt["instruction_id"],
    });
    assert_eq!(
        receipt,
        json!({"request_id":pending.request_id,
        "instruction_id":receipt["instruction_id"], "task_file":"more.md", "state":"queued"})
    );
    fs::remove_file(root.join("more.md")).unwrap();
    assert_eq!(
        prompt_call(&f, PROMPT_METHOD, prompt("more.md"))
            .await
            .unwrap(),
        receipt
    );
    assert_eq!(
        prompt_call(&f, PROMPT_STATUS_METHOD, query.clone())
            .await
            .unwrap(),
        receipt
    );
    assert_eq!(
        f.broker.records.lock().unwrap().operators[&pending.request_id]
            .prompt_for_test()
            .as_deref(),
        Some("original instructions")
    );
    fs::write(root.join("next.md"), "other instructions").unwrap();
    assert_eq!(
        prompt_call(&f, PROMPT_METHOD, prompt("next.md"))
            .await
            .unwrap_err()
            .code,
        "task_conflict"
    );
    link.close_peer();
    assert_eq!(
        prompt_call(&f, PROMPT_STATUS_METHOD, query)
            .await
            .unwrap_err()
            .code,
        "task_not_found"
    );
    assert!(
        f.broker.records.lock().unwrap().operators[&pending.request_id]
            .prompt_for_test()
            .is_none()
    );
    f.close().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn operator_prompt_serializes_overlapping_submissions_and_retires_a_changed_project() {
    use extension_operator::PROMPT_METHOD;
    for (second_file, replace_project, invalid_first) in [
        ("one.md", false, false),
        ("two.md", false, false),
        ("one.md", true, false),
        ("one.md", false, true),
        ("two.md", false, true),
    ] {
        let f = Fixture::new().await;
        let pending = f.operator_request().await;
        let link = PeerFixture::new(sodashitsu_domain::new_id().unwrap()).await;
        let actor = Actor::authenticated_fixture(&f.auth, &link.proof, Role::TerminalClient);
        finish_prompt_fixture(&f, &actor, &pending, prompt_launch_fixture()).await;
        let project = f.path.join("project");
        let initial = if invalid_first { "" } else { "first version" };
        fs::write(project.join("one.md"), initial).unwrap();
        fs::write(project.join("two.md"), "second file").unwrap();
        let params = |file| {
            json!({
                "pane_id": pending.origin.target().pane_id(),
                "instance_id": pending.origin.target().instance_id(),
                "request_id": pending.request_id, "task_file":file,
            })
        };
        let (entered, release) = f.broker.pause_next_operator_observation();
        let first = prompt_call(&f, PROMPT_METHOD, params("one.md"));
        let compete = async {
            tokio::time::timeout(Duration::from_secs(4), entered)
                .await
                .unwrap()
                .unwrap();
            let second = if replace_project {
                fs::rename(&project, f.path.join("former-project")).unwrap();
                fs::create_dir(&project).unwrap();
                None
            } else {
                fs::write(project.join("one.md"), "edited after first read").unwrap();
                Some(
                    prompt_call(&f, PROMPT_METHOD, params(second_file))
                        .await
                        .unwrap(),
                )
            };
            release.send(()).unwrap();
            second
        };
        let (first, second) = tokio::join!(first, compete);
        let retained =
            || f.broker.records.lock().unwrap().operators[&pending.request_id].prompt_for_test();
        match (second, second_file) {
            (None, _) => {
                assert_eq!(first.unwrap_err().code, "task_not_found");
                assert_eq!(retained(), None);
                fs::rename(&project, f.path.join("replacement-project")).unwrap();
                fs::rename(f.path.join("former-project"), &project).unwrap();
                assert_eq!(
                    prompt_call(&f, PROMPT_METHOD, params("one.md"))
                        .await
                        .unwrap_err()
                        .code,
                    "task_not_found"
                );
            }
            (Some(second), "one.md") => {
                assert_eq!(first.unwrap(), second);
                assert_eq!(retained().as_deref(), Some("edited after first read"));
            }
            (Some(_), _) => {
                assert_eq!(first.unwrap_err().code, "task_conflict");
                assert_eq!(retained().as_deref(), Some("second file"));
            }
        }
        f.close().await;
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn operator_prompt_rejects_claims_without_success_and_reclaims_expired_content() {
    use extension_operator::PROMPT_METHOD;
    use sodashitsu_tasks::operator::{Activation, LaunchFailure};

    for outcome in [
        Activation::Failed(LaunchFailure::EngineUnavailable),
        Activation::Unknown,
        prompt_launch_fixture(),
    ] {
        let f = Fixture::new().await;
        let pending = f.operator_request().await;
        let link = PeerFixture::new(sodashitsu_domain::new_id().unwrap()).await;
        let actor = Actor::authenticated_fixture(&f.auth, &link.proof, Role::TerminalClient);
        let machine_operator::Reply::Claimed { claim, .. } = f
            .broker
            .machine_operator(
                &actor,
                &machine_operator::Request::Claim {
                    workspace_id: pending.workspace_id,
                    request_id: pending.request_id,
                },
            )
            .await
            .unwrap()
        else {
            panic!("expected current claim")
        };
        let params = json!({
            "pane_id": pending.origin.target().pane_id(),
            "instance_id": pending.origin.target().instance_id(),
            "request_id": pending.request_id, "task_file":"task.md",
        });
        assert_eq!(
            prompt_call(&f, PROMPT_METHOD, params.clone())
                .await
                .unwrap_err()
                .code,
            "task_not_found"
        );
        f.broker
            .machine_operator(
                &actor,
                &machine_operator::Request::Finish {
                    workspace_id: pending.workspace_id,
                    request_id: pending.request_id,
                    claim,
                    result: outcome,
                },
            )
            .await
            .unwrap();
        if matches!(outcome, Activation::Launched(_)) {
            prompt_call(&f, PROMPT_METHOD, params.clone())
                .await
                .unwrap();
            f.clock.0.store(600_000, Ordering::Release);
            f.broker.sweep().unwrap();
            assert!(
                !f.broker
                    .records
                    .lock()
                    .unwrap()
                    .operators
                    .contains_key(&pending.request_id)
            );
        }
        assert_eq!(
            prompt_call(&f, PROMPT_METHOD, params)
                .await
                .unwrap_err()
                .code,
            "task_not_found"
        );
        f.close().await;
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn operator_prompt_keeps_a_project_invalidation_observed_inside_the_read() {
    use extension_operator::PROMPT_METHOD;

    let f = Fixture::new().await;
    let pending = f.operator_request().await;
    let link = PeerFixture::new(sodashitsu_domain::new_id().unwrap()).await;
    let actor = Actor::authenticated_fixture(&f.auth, &link.proof, Role::TerminalClient);
    finish_prompt_fixture(&f, &actor, &pending, prompt_launch_fixture()).await;
    let path = f.path.join("project");
    let former = f.path.join("former-project");
    let (entered, at_read) = tokio::sync::oneshot::channel();
    let (resume_read, release) = std::sync::mpsc::channel();
    *f.broker.operator_prompt_read_pause.lock().unwrap() =
        Some(super::tests::OperatorPause { entered, release });
    let (after_read, resume_after) = f.broker.pause_next_operator_observation();
    let input = json!({
        "pane_id": pending.origin.target().pane_id(),
        "instance_id": pending.origin.target().instance_id(),
        "request_id": pending.request_id, "task_file":"task.md",
    });
    let change = async {
        tokio::time::timeout(Duration::from_secs(4), at_read)
            .await
            .unwrap()
            .unwrap();
        fs::rename(&path, &former).unwrap();
        fs::create_dir(&path).unwrap();
        fs::write(path.join("task.md"), "replacement text").unwrap();
        resume_read.send(()).unwrap();
        tokio::time::timeout(Duration::from_secs(4), after_read)
            .await
            .unwrap()
            .unwrap();
        fs::rename(&path, f.path.join("replacement-project")).unwrap();
        fs::rename(&former, &path).unwrap();
        resume_after.send(()).unwrap();
    };
    let (result, ()) = tokio::join!(prompt_call(&f, PROMPT_METHOD, input.clone()), change);
    assert_eq!(result.unwrap_err().code, "task_not_found");
    assert_eq!(
        prompt_call(&f, PROMPT_METHOD, input)
            .await
            .unwrap_err()
            .code,
        "task_not_found"
    );
    f.close().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn take_operator_prompt_checks_run_and_actor_then_moves_one_snapshot() {
    use extension_operator::{PROMPT_METHOD, PROMPT_STATUS_METHOD};
    use machine_operator::{Claim, PromptRunId, Reply::Prompt, Request::TakePrompt};
    use sodashitsu_tasks::operator::Activation;

    let f = Fixture::new().await;
    let pending = f.operator_request().await;
    let link = PeerFixture::new(sodashitsu_domain::new_id().unwrap()).await;
    let other_link = link.another_peer().await;
    let actor = Actor::authenticated_fixture(&f.auth, &link.proof, Role::TerminalClient);
    let other = Actor::authenticated_fixture(&f.auth, &other_link.proof, Role::TerminalClient);
    let reader = Actor::authenticated_fixture(&f.auth, &link.proof, Role::Summary);
    let activation = prompt_launch_fixture();
    let Activation::Launched(location) = activation else {
        unreachable!()
    };
    let proof = finish_prompt_fixture(&f, &actor, &pending, activation).await;
    let take = || TakePrompt {
        workspace_id: pending.workspace_id,
        request_id: pending.request_id,
        run_id: PromptRunId(location.run),
        claim: Claim::new(*proof.bytes()).unwrap(),
    };
    assert!(matches!(
        f.broker.machine_operator(&actor, &take()).await.unwrap(),
        Prompt { delivery: None, .. }
    ));
    let root = f.path.join("project");
    fs::write(root.join("more.md"), "retained prompt").unwrap();
    let params = json!({
        "pane_id": pending.origin.target().pane_id(),
        "instance_id": pending.origin.target().instance_id(),
        "request_id": pending.request_id, "task_file":"more.md",
    });
    let receipt = prompt_call(&f, PROMPT_METHOD, params.clone())
        .await
        .unwrap();
    fs::write(root.join("more.md"), "must not reread").unwrap();

    assert_eq!(
        f.broker
            .machine_operator(&other, &take())
            .await
            .unwrap_err(),
        Error::NotFound
    );
    assert_eq!(
        f.broker
            .machine_operator(&reader, &take())
            .await
            .unwrap_err(),
        Error::Unauthorized
    );
    let wrong = TakePrompt {
        workspace_id: pending.workspace_id,
        request_id: pending.request_id,
        run_id: PromptRunId(pending.request_id),
        claim: Claim::new(*proof.bytes()).unwrap(),
    };
    assert_eq!(
        f.broker.machine_operator(&actor, &wrong).await.unwrap_err(),
        Error::NotFound
    );
    let mut bytes = *proof.bytes();
    bytes[0] ^= 1;
    let wrong = TakePrompt {
        workspace_id: pending.workspace_id,
        request_id: pending.request_id,
        run_id: PromptRunId(location.run),
        claim: Claim::new(bytes).unwrap(),
    };
    assert_eq!(
        f.broker.machine_operator(&actor, &wrong).await.unwrap_err(),
        Error::NotFound
    );

    let (entered, release) = f.broker.pause_next_operator_observation();
    let first_request = take();
    let first = f.broker.machine_operator(&actor, &first_request);
    let second = async {
        tokio::time::timeout(Duration::from_secs(4), entered)
            .await
            .unwrap()
            .unwrap();
        let result = f.broker.machine_operator(&actor, &take()).await;
        release.send(()).unwrap();
        result
    };
    let (first, second) = tokio::join!(first, second);
    assert!(matches!(first.unwrap(), Prompt { delivery: None, .. }));
    let Prompt {
        workspace_id,
        request_id,
        run_id,
        delivery: Some(delivery),
    } = second.unwrap()
    else {
        panic!("expected one successful transfer");
    };
    assert_eq!(
        (workspace_id, request_id, run_id.0),
        (pending.workspace_id, pending.request_id, location.run)
    );
    assert_eq!(json!(delivery.instruction_id), receipt["instruction_id"]);
    assert_eq!(delivery.instruction.as_str(), "retained prompt");
    assert!(
        f.broker.records.lock().unwrap().operators[&pending.request_id]
            .prompt_for_test()
            .is_none()
    );

    let mut delivering = receipt.clone();
    delivering["state"] = json!("delivering");
    assert_eq!(
        prompt_call(&f, PROMPT_METHOD, params).await.unwrap(),
        delivering
    );
    let status = json!({
        "pane_id": pending.origin.target().pane_id(), "instance_id": pending.origin.target().instance_id(),
        "request_id": pending.request_id, "instruction_id": receipt["instruction_id"],
    });
    assert_eq!(
        prompt_call(&f, PROMPT_STATUS_METHOD, status.clone())
            .await
            .unwrap(),
        delivering
    );
    assert!(matches!(
        f.broker.machine_operator(&actor, &take()).await.unwrap(),
        Prompt { delivery: None, .. }
    ));
    link.close_peer();
    assert_eq!(
        f.broker
            .machine_operator(&other, &take())
            .await
            .unwrap_err(),
        Error::NotFound
    );
    let mut unknown = delivering;
    unknown["state"] = json!("unknown");
    assert_eq!(
        prompt_call(&f, PROMPT_STATUS_METHOD, status).await.unwrap(),
        unknown
    );
    f.close().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn take_operator_prompt_retires_a_project_replaced_before_transfer() {
    use extension_operator::PROMPT_METHOD;
    use machine_operator::{Claim, PromptRunId, Request::TakePrompt};
    use sodashitsu_tasks::operator::Activation;
    let f = Fixture::new().await;
    let pending = f.operator_request().await;
    let link = PeerFixture::new(sodashitsu_domain::new_id().unwrap()).await;
    let actor = Actor::authenticated_fixture(&f.auth, &link.proof, Role::TerminalClient);
    let activation = prompt_launch_fixture();
    let Activation::Launched(location) = activation else {
        unreachable!()
    };
    let proof = finish_prompt_fixture(&f, &actor, &pending, activation).await;
    prompt_call(&f, PROMPT_METHOD, json!({
        "pane_id": pending.origin.target().pane_id(), "instance_id": pending.origin.target().instance_id(),
        "request_id": pending.request_id, "task_file": "task.md",
    })).await.unwrap();
    let root = f.path.join("project");
    let original = f.path.join("original");
    fs::rename(&root, &original).unwrap();
    fs::create_dir(&root).unwrap();
    let request = TakePrompt {
        workspace_id: pending.workspace_id,
        request_id: pending.request_id,
        run_id: PromptRunId(location.run),
        claim: Claim::new(*proof.bytes()).unwrap(),
    };
    assert_eq!(
        f.broker
            .machine_operator(&actor, &request)
            .await
            .unwrap_err(),
        Error::Conflict
    );
    assert!(
        f.broker.records.lock().unwrap().operators[&pending.request_id]
            .prompt_for_test()
            .is_none()
    );
    fs::rename(&root, f.path.join("replacement")).unwrap();
    fs::rename(original, &root).unwrap();
    assert_eq!(
        f.broker
            .machine_operator(&actor, &request)
            .await
            .unwrap_err(),
        Error::NotFound
    );
    f.close().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn take_operator_prompt_never_returns_the_body_after_a_delayed_project_change() {
    use extension_operator::PROMPT_METHOD;
    use machine_operator::{PromptRunId, Reply::Prompt, Request::TakePrompt};
    use sodashitsu_tasks::operator::Activation;
    let f = Fixture::new().await;
    let pending = f.operator_request().await;
    let link = PeerFixture::new(sodashitsu_domain::new_id().unwrap()).await;
    let actor = Actor::authenticated_fixture(&f.auth, &link.proof, Role::TerminalClient);
    let activation = prompt_launch_fixture();
    let Activation::Launched(location) = activation else {
        unreachable!()
    };
    let claim = finish_prompt_fixture(&f, &actor, &pending, activation).await;
    prompt_call(&f, PROMPT_METHOD, json!({
        "pane_id": pending.origin.target().pane_id(), "instance_id": pending.origin.target().instance_id(),
        "request_id": pending.request_id, "task_file":"task.md",
    })).await.unwrap();
    let request = TakePrompt {
        workspace_id: pending.workspace_id,
        request_id: pending.request_id,
        run_id: PromptRunId(location.run),
        claim,
    };
    let root = f.path.join("project");
    let original = f.path.join("original");
    let (observed, release) = f.broker.pause_next_operator_observation();
    let replace = async {
        tokio::time::timeout(Duration::from_secs(4), observed)
            .await
            .unwrap()
            .unwrap();
        fs::rename(&root, &original).unwrap();
        fs::create_dir(&root).unwrap();
        release.send(()).unwrap();
    };
    let (result, ()) = tokio::join!(f.broker.machine_operator(&actor, &request), replace);
    assert!(
        !matches!(
            result,
            Ok(Prompt {
                delivery: Some(_),
                ..
            })
        ),
        "body escaped the formerly observed project"
    );
    assert_eq!(result.unwrap_err(), Error::Conflict);
    assert!(
        f.broker.records.lock().unwrap().operators[&pending.request_id]
            .prompt_for_test()
            .is_none()
    );
    fs::rename(&root, f.path.join("replacement")).unwrap();
    fs::rename(original, &root).unwrap();
    assert_eq!(
        f.broker
            .machine_operator(&actor, &request)
            .await
            .unwrap_err(),
        Error::NotFound
    );
    f.close().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn operator_project_search_uses_the_current_actor_and_rejects_changed_project_results() {
    use machine_operator::{Claim, Reply, Request, project_search as search};
    use sodashitsu_tasks::operator::Activation;
    use sodashitsu_workspace_files::{SearchMode, operator_search::Filter};

    let f = Fixture::new().await;
    let pending = f.operator_request().await;
    let link = PeerFixture::new(sodashitsu_domain::new_id().unwrap()).await;
    let foreign = link.another_peer().await;
    let actor = Actor::authenticated_fixture(&f.auth, &link.proof, Role::TerminalClient);
    let other = Actor::authenticated_fixture(&f.auth, &foreign.proof, Role::TerminalClient);
    let activation = prompt_launch_fixture();
    let Activation::Launched(location) = activation else {
        unreachable!()
    };
    let claim = finish_prompt_fixture(&f, &actor, &pending, activation).await;
    let request = |filter, current_run| {
        Request::ProjectSearch(search::Request {
            query: search::Query {
                workspace_id: pending.workspace_id,
                request_id: pending.request_id,
                run_id: current_run,
                read_id: location.pane,
                filter,
            },
            claim: Claim::new(*claim.bytes()).unwrap(),
        })
    };

    let project = f.path.join("project");
    fs::create_dir_all(project.join("docs")).unwrap();
    fs::write(project.join("docs/CASE.md"), "one\nNeedle [literal]").unwrap();
    fs::write(project.join("other.md"), "Needle [literal] outside").unwrap();
    let name = Filter::new("docs", "case", SearchMode::Name, false).unwrap();
    let text = Filter::new("docs", "needle [literal]", SearchMode::Text, false).unwrap();
    for (filter, line) in [(name, None), (text.clone(), Some(2))] {
        let selected = request(filter, location.run);
        let reply = f.broker.machine_operator(&actor, &selected).await.unwrap();
        let encoded = reply.encode_for(&selected).unwrap();
        let Reply::ProjectSearch(reply) = selected.parse_reply(encoded.as_bytes()).unwrap() else {
            panic!("expected the current search response")
        };
        let matches = reply.results().matches();
        assert_eq!(matches.len(), 1);
        assert_eq!(matches[0].path().as_str(), "docs/CASE.md");
        assert_eq!(*matches[0].line(), line);
    }

    let selected = request(text.clone(), location.run);
    let foreign_run = request(text, location.tab);
    assert_eq!(
        f.broker
            .machine_operator(&actor, &foreign_run)
            .await
            .unwrap_err(),
        Error::NotFound
    );
    assert_eq!(
        f.broker
            .machine_operator(&other, &selected)
            .await
            .unwrap_err(),
        Error::NotFound
    );
    let (observed, release) = f.broker.pause_next_operator_observation();
    let previous = f.path.join("old-project");
    let replace = async {
        tokio::time::timeout(Duration::from_secs(4), observed)
            .await
            .unwrap()
            .unwrap();
        fs::rename(&project, &previous).unwrap();
        fs::create_dir(&project).unwrap();
        release.send(()).unwrap();
    };
    let (stale, ()) = tokio::join!(f.broker.machine_operator(&actor, &selected), replace);
    assert_eq!(stale.unwrap_err(), Error::Conflict);
    fs::rename(&project, f.path.join("new-project")).unwrap();
    fs::rename(previous, project).unwrap();
    assert_eq!(
        f.broker
            .machine_operator(&actor, &selected)
            .await
            .unwrap_err(),
        Error::NotFound
    );
    f.close().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn operator_project_list_requires_current_actor_run_and_original_root() {
    use machine_operator::{Claim, Reply, Request, project_list as list};
    use sodashitsu_tasks::operator::Activation;
    use std::os::unix::fs::symlink;

    let f = Fixture::new().await;
    let pending = f.operator_request().await;
    let link = PeerFixture::new(sodashitsu_domain::new_id().unwrap()).await;
    let foreign = link.another_peer().await;
    let actor = Actor::authenticated_fixture(&f.auth, &link.proof, Role::TerminalClient);
    let other = Actor::authenticated_fixture(&f.auth, &foreign.proof, Role::TerminalClient);
    let activation = prompt_launch_fixture();
    let Activation::Launched(location) = activation else {
        unreachable!()
    };
    let claim = finish_prompt_fixture(&f, &actor, &pending, activation).await;
    let query = list::Query {
        workspace_id: pending.workspace_id,
        request_id: pending.request_id,
        run_id: location.run,
        read_id: location.pane,
        path: list::Path::parse("docs").unwrap(),
    };
    let request = |query, proof| {
        Request::ProjectList(list::Request {
            query,
            claim: Claim::new(proof).unwrap(),
        })
    };
    let selected = request(query.clone(), *claim.bytes());
    let original = f.path.join("project");
    fs::create_dir_all(original.join("docs/chapter")).unwrap();
    fs::write(original.join("docs/原稿"), "fixture body").unwrap();
    symlink("原稿", original.join("docs/link")).unwrap();
    let value = f.broker.machine_operator(&actor, &selected).await.unwrap();
    let reply = value.encode_for(&selected).unwrap();
    let Reply::ProjectList(reply) = selected.parse_reply(reply.as_bytes()).unwrap() else {
        panic!("expected the matching directory listing");
    };
    assert_eq!(reply.listing().path().as_str(), "docs");
    assert_eq!(reply.listing().entries().len(), 2);
    assert_eq!(reply.listing().entries()[0].name().as_str(), "chapter");
    assert_eq!(reply.listing().entries()[1].name().as_str(), "原稿");
    assert_eq!(*reply.listing().skipped(), 1);
    assert_eq!(
        f.broker
            .machine_operator(&other, &selected)
            .await
            .unwrap_err(),
        Error::NotFound
    );
    for wrong in [
        request(
            list::Query {
                run_id: location.tab,
                ..query.clone()
            },
            *claim.bytes(),
        ),
        request(query.clone(), [7; 32]),
    ] {
        assert_eq!(
            f.broker.machine_operator(&actor, &wrong).await.unwrap_err(),
            Error::NotFound
        );
    }

    let (observed, release) = f.broker.pause_next_operator_observation();
    let previous = f.path.join("hold-project");
    let changed = async {
        tokio::time::timeout(Duration::from_secs(4), observed)
            .await
            .unwrap()
            .unwrap();
        fs::rename(&original, &previous).unwrap();
        fs::create_dir_all(original.join("docs/different")).unwrap();
        release.send(()).unwrap();
    };
    let (retired, ()) = tokio::join!(f.broker.machine_operator(&actor, &selected), changed);
    assert_eq!(retired.unwrap_err(), Error::Conflict);
    fs::rename(&original, f.path.join("other-project")).unwrap();
    fs::rename(previous, &original).unwrap();
    assert_eq!(
        f.broker
            .machine_operator(&actor, &selected)
            .await
            .unwrap_err(),
        Error::NotFound
    );
    f.close().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn operator_project_read_uses_only_the_launched_run_actor_and_project() {
    use machine_operator::{Claim, Reply, Request, project_read as read};
    use sodashitsu_tasks::operator::Activation;
    use std::os::unix::fs::symlink;

    let f = Fixture::new().await;
    let pending = f.operator_request().await;
    let link = PeerFixture::new(sodashitsu_domain::new_id().unwrap()).await;
    let another = link.another_peer().await;
    let actor = Actor::authenticated_fixture(&f.auth, &link.proof, Role::TerminalClient);
    let different_actor =
        Actor::authenticated_fixture(&f.auth, &another.proof, Role::TerminalClient);
    let activation = prompt_launch_fixture();
    let Activation::Launched(location) = activation else {
        unreachable!()
    };
    let claim = finish_prompt_fixture(&f, &actor, &pending, activation).await;
    let query = read::Query {
        workspace_id: pending.workspace_id,
        request_id: pending.request_id,
        run_id: location.run,
        read_id: location.pane,
        path: read::Path::parse("notes.md").unwrap(),
    };
    let request = |query| {
        Request::ProjectRead(read::Request {
            query,
            claim: Claim::new(*claim.bytes()).unwrap(),
        })
    };
    let project = f.path.join("project");
    let original = "private テキスト\u{1b}\n";
    fs::write(project.join("notes.md"), original).unwrap();
    let encoded = request(query.clone()).encode().unwrap();
    let selected = Request::parse(encoded.as_bytes()).unwrap();
    let reply = f.broker.machine_operator(&actor, &selected).await.unwrap();
    let encoded = reply.encode_for(&selected).unwrap();
    let Reply::ProjectRead(decoded) = selected.parse_reply(encoded.as_bytes()).unwrap() else {
        panic!("expected the matching project reply");
    };
    assert_eq!(decoded.query(), &query);
    assert_eq!(decoded.text(), original);
    assert_eq!(
        f.broker
            .machine_operator(&different_actor, &selected)
            .await
            .unwrap_err(),
        Error::NotFound
    );
    let wrong_run = request(read::Query {
        run_id: location.tab,
        ..query.clone()
    });
    assert_eq!(
        f.broker
            .machine_operator(&actor, &wrong_run)
            .await
            .unwrap_err(),
        Error::NotFound
    );
    let wrong_claim = Request::ProjectRead(read::Request {
        query: query.clone(),
        claim: Claim::new([3; 32]).unwrap(),
    });
    assert_eq!(
        f.broker
            .machine_operator(&actor, &wrong_claim)
            .await
            .unwrap_err(),
        Error::NotFound
    );
    let lookup = |path| {
        request(read::Query {
            path: read::Path::parse(path).unwrap(),
            ..query.clone()
        })
    };
    assert_eq!(
        f.broker
            .machine_operator(&actor, &lookup("missing.md"))
            .await
            .unwrap_err(),
        Error::NotFound
    );
    let outside = f.path.join("outside.md");
    fs::write(&outside, b"unrelated").unwrap();
    symlink(&outside, project.join("foreign.md")).unwrap();
    for path in [".git/config", "foreign.md"] {
        assert_eq!(
            f.broker
                .machine_operator(&actor, &lookup(path))
                .await
                .unwrap_err(),
            Error::InvalidInput
        );
    }
    fs::write(project.join("large.md"), vec![b'x'; read::TEXT_BYTES + 1]).unwrap();
    assert_eq!(
        f.broker
            .machine_operator(&actor, &lookup("large.md"))
            .await
            .unwrap_err(),
        Error::ResourceLimit
    );
    f.close().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn operator_project_read_discards_buffered_text_and_retires_a_replaced_project() {
    use machine_operator::{Request, project_read as read};
    use sodashitsu_tasks::operator::Activation;

    let f = Fixture::new().await;
    let pending = f.operator_request().await;
    let link = PeerFixture::new(sodashitsu_domain::new_id().unwrap()).await;
    let actor = Actor::authenticated_fixture(&f.auth, &link.proof, Role::TerminalClient);
    let activation = prompt_launch_fixture();
    let Activation::Launched(location) = activation else {
        unreachable!()
    };
    let claim = finish_prompt_fixture(&f, &actor, &pending, activation).await;
    let request = Request::ProjectRead(read::Request {
        query: read::Query {
            workspace_id: pending.workspace_id,
            request_id: pending.request_id,
            run_id: location.run,
            read_id: location.pane,
            path: read::Path::parse("notes.md").unwrap(),
        },
        claim,
    });
    let project = f.path.join("project");
    let previous = f.path.join("previous");
    fs::write(project.join("notes.md"), "old private text").unwrap();
    let (first, release_first) = f.broker.pause_next_operator_observation();
    let pause_final = async {
        first.await.unwrap();
        tokio::time::sleep(Duration::from_millis(1100)).await;
        let (final_observation, release_final) = f.broker.pause_next_operator_observation();
        release_first.send(()).unwrap();
        final_observation.await.unwrap();
        release_final
    };
    let (failed, release_final) = tokio::join!(
        tokio::time::timeout(
            Duration::from_millis(2550),
            f.broker.machine_operator(&actor, &request)
        ),
        pause_final,
    );
    release_final.send(()).unwrap();
    assert_eq!(
        failed
            .expect("B exceeds the shared two second project IO limit")
            .unwrap_err(),
        Error::Unavailable
    );
    let (observed, release) = f.broker.pause_next_operator_observation();
    let read_file = f.broker.machine_operator(&actor, &request);
    let replace_project = async {
        tokio::time::timeout(Duration::from_secs(4), observed)
            .await
            .unwrap()
            .unwrap();
        fs::rename(&project, &previous).unwrap();
        fs::create_dir(&project).unwrap();
        fs::write(project.join("notes.md"), "replacement").unwrap();
        release.send(()).unwrap();
    };
    let (result, ()) = tokio::join!(read_file, replace_project);
    assert_eq!(result.unwrap_err(), Error::Conflict);
    fs::rename(&project, f.path.join("replacement")).unwrap();
    fs::rename(previous, project).unwrap();
    assert_eq!(
        f.broker
            .machine_operator(&actor, &request)
            .await
            .unwrap_err(),
        Error::NotFound
    );
    f.close().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn operator_prompt_keeps_sequential_receipts_and_rejects_new_names_at_capacity() {
    use extension_operator::{PROMPT_METHOD, PROMPT_STATUS_METHOD, PromptOutcome};
    use machine_operator::{Claim, PromptRunId, Reply, Request};
    use sodashitsu_tasks::operator::Activation;

    let f = Fixture::new().await;
    let pending = f.operator_request().await;
    let link = PeerFixture::new(sodashitsu_domain::new_id().unwrap()).await;
    let actor = Actor::authenticated_fixture(&f.auth, &link.proof, Role::TerminalClient);
    let activation = prompt_launch_fixture();
    let Activation::Launched(location) = activation else {
        unreachable!()
    };
    let claim = finish_prompt_fixture(&f, &actor, &pending, activation).await;
    let proof = || Claim::new(*claim.bytes()).unwrap();
    let run_id = PromptRunId(location.run);
    let report = |instruction_id, result| Request::FinishPrompt {
        workspace_id: pending.workspace_id,
        request_id: pending.request_id,
        run_id,
        instruction_id,
        claim: proof(),
        result,
    };
    let take = Request::TakePrompt {
        workspace_id: pending.workspace_id,
        request_id: pending.request_id,
        run_id,
        claim: proof(),
    };
    let target = json!({
        "pane_id": pending.origin.target().pane_id(),
        "instance_id": pending.origin.target().instance_id(),
        "request_id": pending.request_id,
    });
    let queue = |name: &str| {
        let mut payload = target.clone();
        payload["task_file"] = json!(name);
        payload
    };
    let lookup = |id: Id| {
        let mut payload = target.clone();
        payload["instruction_id"] = json!(id);
        payload
    };
    let project = f.path.join("project");
    let mut finished: Vec<(Id, Value)> = Vec::new();
    for n in 0..16 {
        let name = format!("prompt-{n}.md");
        let path = project.join(&name);
        let contents = format!("private instruction {n}");
        fs::write(&path, &contents).unwrap();
        let mut receipt = prompt_call(&f, PROMPT_METHOD, queue(&name)).await.unwrap();
        assert_eq!(receipt["state"], "queued");
        let current = Id::parse(receipt["instruction_id"].as_str().unwrap()).unwrap();
        fs::remove_file(&path).unwrap();
        if let Some((old_id, old)) = finished.first() {
            assert_eq!(
                &prompt_call(&f, PROMPT_METHOD, queue("prompt-0.md"))
                    .await
                    .unwrap(),
                old
            );
            assert_eq!(
                f.broker
                    .machine_operator(&actor, &report(*old_id, PromptOutcome::Unknown))
                    .await
                    .unwrap_err(),
                Error::Conflict
            );
        }
        assert_eq!(
            prompt_call(&f, PROMPT_METHOD, queue("next-before-finish.md"))
                .await
                .unwrap_err()
                .code,
            "task_conflict"
        );
        let Reply::Prompt {
            delivery: Some(delivery),
            ..
        } = f.broker.machine_operator(&actor, &take).await.unwrap()
        else {
            panic!("current prompt must supply one body");
        };
        assert_eq!(delivery.instruction_id, current);
        assert_eq!(delivery.instruction.as_str(), contents);
        assert!(matches!(
            f.broker.machine_operator(&actor, &take).await.unwrap(),
            Reply::Prompt { delivery: None, .. }
        ));
        let outcome = if n % 2 == 0 {
            PromptOutcome::Sent
        } else {
            PromptOutcome::Failed
        };
        let finish = report(current, outcome);
        let result = if n == 0 {
            let (observed, release) = f.broker.pause_next_operator_observation();
            let competing = prompt_call(&f, PROMPT_METHOD, queue("prompt-1.md"));
            let complete_first = async {
                tokio::time::timeout(Duration::from_secs(4), observed)
                    .await
                    .unwrap()
                    .unwrap();
                let result = f.broker.machine_operator(&actor, &finish).await;
                release.send(()).unwrap();
                result
            };
            let (competing, result) = tokio::join!(competing, complete_first);
            assert_eq!(competing.unwrap_err().code, "task_conflict");
            result
        } else {
            f.broker.machine_operator(&actor, &finish).await
        };
        assert!(matches!(
            result.unwrap(),
            Reply::PromptFinished { instruction_id, .. } if instruction_id == current
        ));
        receipt["state"] = json!(if n % 2 == 0 { "sent" } else { "failed" });
        finished.push((current, receipt));
    }
    fs::write(project.join("seventeenth.md"), "too many").unwrap();
    assert_eq!(
        prompt_call(&f, PROMPT_METHOD, queue("seventeenth.md"))
            .await
            .unwrap_err()
            .code,
        "task_busy"
    );
    link.close_peer();
    for (id, receipt) in finished {
        assert_eq!(
            prompt_call(&f, PROMPT_STATUS_METHOD, lookup(id))
                .await
                .unwrap(),
            receipt
        );
    }
    f.close().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn finish_operator_prompt_requires_the_handoff_and_keeps_the_result_after_disconnect() {
    use extension_operator::{PROMPT_METHOD, PROMPT_STATUS_METHOD, PromptOutcome};
    use machine_operator::{Claim, PromptRunId, Reply, Request};
    use sodashitsu_tasks::operator::Activation;

    for (outcome, expected) in [
        (PromptOutcome::Sent, "sent"),
        (PromptOutcome::Failed, "failed"),
        (PromptOutcome::Unknown, "unknown"),
    ] {
        let f = Fixture::new().await;
        let pending = f.operator_request().await;
        let link = PeerFixture::new(sodashitsu_domain::new_id().unwrap()).await;
        let next = link.another_peer().await;
        let actor = Actor::authenticated_fixture(&f.auth, &link.proof, Role::TerminalClient);
        let other = Actor::authenticated_fixture(&f.auth, &next.proof, Role::TerminalClient);
        let activation = prompt_launch_fixture();
        let Activation::Launched(location) = activation else {
            unreachable!()
        };
        let claim = finish_prompt_fixture(&f, &actor, &pending, activation).await;
        let proof = || Claim::new(*claim.bytes()).unwrap();
        let mut scope = json!({
            "pane_id": pending.origin.target().pane_id(),
            "instance_id": pending.origin.target().instance_id(),
            "request_id": pending.request_id,
        });
        let mut create = scope.clone();
        create["task_file"] = json!("task.md");
        let receipt = prompt_call(&f, PROMPT_METHOD, create.clone())
            .await
            .unwrap();
        let instruction_id = Id::parse(receipt["instruction_id"].as_str().unwrap()).unwrap();
        scope["instruction_id"] = json!(instruction_id);
        let report = |run, instruction_id, result| Request::FinishPrompt {
            workspace_id: pending.workspace_id,
            request_id: pending.request_id,
            run_id: PromptRunId(run),
            instruction_id,
            claim: proof(),
            result,
        };
        let correct = report(location.run, instruction_id, outcome);
        assert_eq!(
            f.broker
                .machine_operator(&actor, &correct)
                .await
                .unwrap_err(),
            Error::Conflict
        );
        let take = Request::TakePrompt {
            workspace_id: pending.workspace_id,
            request_id: pending.request_id,
            run_id: PromptRunId(location.run),
            claim: proof(),
        };
        assert!(matches!(
            f.broker.machine_operator(&actor, &take).await.unwrap(),
            Reply::Prompt {
                delivery: Some(_),
                ..
            }
        ));
        for (caller, request) in [
            (&other, report(location.run, instruction_id, outcome)),
            (&actor, report(pending.request_id, instruction_id, outcome)),
            (&actor, report(location.run, pending.request_id, outcome)),
        ] {
            assert_eq!(
                f.broker
                    .machine_operator(caller, &request)
                    .await
                    .unwrap_err(),
                Error::NotFound
            );
        }
        let (observed, release) = f.broker.pause_next_operator_observation();
        let blocked = report(location.run, instruction_id, PromptOutcome::Unknown);
        let first = f.broker.machine_operator(&actor, &blocked);
        let second = async {
            tokio::time::timeout(Duration::from_secs(4), observed)
                .await
                .unwrap()
                .unwrap();
            let result = f.broker.machine_operator(&actor, &correct).await;
            release.send(()).unwrap();
            result
        };
        let (first, second) = tokio::join!(first, second);
        assert_eq!(first.unwrap_err(), Error::Conflict);
        assert!(
            matches!(second.unwrap(), Reply::PromptFinished { instruction_id: actual, .. }
            if actual == instruction_id)
        );
        let mut completed = receipt;
        completed["state"] = json!(expected);
        assert_eq!(
            prompt_call(&f, PROMPT_STATUS_METHOD, scope.clone())
                .await
                .unwrap(),
            completed
        );
        assert!(matches!(
            f.broker.machine_operator(&actor, &take).await.unwrap(),
            Reply::Prompt { delivery: None, .. }
        ));
        link.close_peer();
        assert_eq!(
            prompt_call(&f, PROMPT_STATUS_METHOD, scope.clone())
                .await
                .unwrap(),
            completed
        );
        assert_eq!(
            prompt_call(&f, PROMPT_METHOD, create)
                .await
                .unwrap_err()
                .code,
            "task_not_found"
        );
        assert_eq!(
            f.broker
                .machine_operator(&other, &correct)
                .await
                .unwrap_err(),
            Error::NotFound
        );
        let root = f.path.join("project");
        let (observed, release) = f.broker.pause_next_operator_observation();
        let change = async {
            tokio::time::timeout(Duration::from_secs(4), observed)
                .await
                .unwrap()
                .unwrap();
            fs::rename(&root, f.path.join("retired")).unwrap();
            fs::create_dir(&root).unwrap();
            release.send(()).unwrap();
        };
        let (status, ()) =
            tokio::join!(prompt_call(&f, PROMPT_STATUS_METHOD, scope.clone()), change);
        assert_eq!(status.unwrap_err().code, "task_not_found");
        fs::rename(&root, f.path.join("replacement")).unwrap();
        fs::rename(f.path.join("retired"), &root).unwrap();
        assert_eq!(
            prompt_call(&f, PROMPT_STATUS_METHOD, scope)
                .await
                .unwrap_err()
                .code,
            "task_not_found"
        );
        f.close().await;
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn operator_prompt_finish_rejects_project_replacement_after_initial_proof() {
    operator_prompt_rejects_project_replacement_after_initial_proof(false).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn operator_prompt_history_rejects_project_replacement_after_initial_proof() {
    operator_prompt_rejects_project_replacement_after_initial_proof(true).await;
}

async fn handed_off_operator_prompt(
    f: &Fixture,
    actor: &Actor,
) -> (Value, machine_operator::Request) {
    use extension_operator::{PROMPT_METHOD, PromptOutcome};
    use machine_operator::{Claim, PromptRunId, Reply, Request};
    use sodashitsu_tasks::operator::Activation;
    let pending = f.operator_request().await;
    let activation = prompt_launch_fixture();
    let Activation::Launched(location) = activation else {
        unreachable!()
    };
    let claim = finish_prompt_fixture(f, actor, &pending, activation).await;
    let receipt = prompt_call(f, PROMPT_METHOD, json!({
        "pane_id": pending.origin.target().pane_id(), "instance_id": pending.origin.target().instance_id(),
        "request_id": pending.request_id, "task_file":"task.md",
    })).await.unwrap();
    let instruction = Id::parse(receipt["instruction_id"].as_str().unwrap()).unwrap();
    let scope = json!({
        "pane_id": pending.origin.target().pane_id(), "instance_id": pending.origin.target().instance_id(),
        "request_id": pending.request_id, "instruction_id": instruction,
    });
    let take = Request::TakePrompt {
        workspace_id: pending.workspace_id,
        request_id: pending.request_id,
        run_id: PromptRunId(location.run),
        claim: Claim::new(*claim.bytes()).unwrap(),
    };
    assert!(matches!(
        f.broker.machine_operator(actor, &take).await.unwrap(),
        Reply::Prompt {
            delivery: Some(_),
            ..
        }
    ));
    let report = Request::FinishPrompt {
        workspace_id: pending.workspace_id,
        request_id: pending.request_id,
        run_id: PromptRunId(location.run),
        instruction_id: instruction,
        claim,
        result: PromptOutcome::Sent,
    };
    (scope, report)
}

async fn operator_prompt_rejects_project_replacement_after_initial_proof(history: bool) {
    use extension_operator::PROMPT_STATUS_METHOD;
    let f = Fixture::new().await;
    let link = PeerFixture::new(sodashitsu_domain::new_id().unwrap()).await;
    let actor = Actor::authenticated_fixture(&f.auth, &link.proof, Role::TerminalClient);
    let (scope, report) = handed_off_operator_prompt(&f, &actor).await;
    if history {
        f.broker.machine_operator(&actor, &report).await.unwrap();
    }
    let root = f.path.join("project");
    let former = f.path.join("former-project");
    let (entered, observed) = tokio::sync::oneshot::channel();
    let (release, resume) = std::sync::mpsc::channel();
    *f.broker.operator_commit_pause.lock().unwrap() = Some(super::tests::OperatorPause {
        entered,
        release: resume,
    });
    let replace = async {
        tokio::time::timeout(Duration::from_secs(4), observed)
            .await
            .unwrap()
            .unwrap();
        fs::rename(&root, &former).unwrap();
        fs::create_dir(&root).unwrap();
        release.send(()).unwrap();
    };
    if history {
        let (result, ()) = tokio::join!(
            prompt_call(&f, PROMPT_STATUS_METHOD, scope.clone()),
            replace
        );
        assert_eq!(result.unwrap_err().code, "task_not_found");
    } else {
        let (result, ()) = tokio::join!(f.broker.machine_operator(&actor, &report), replace);
        assert_eq!(result.unwrap_err(), Error::Conflict);
    }
    fs::rename(&root, f.path.join("replacement")).unwrap();
    fs::rename(former, &root).unwrap();
    assert_eq!(
        prompt_call(&f, PROMPT_STATUS_METHOD, scope)
            .await
            .unwrap_err()
            .code,
        "task_not_found"
    );
    f.close().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn finish_operator_prompt_rejects_a_project_replaced_at_the_final_check() {
    let f = Fixture::new().await;
    let link = PeerFixture::new(sodashitsu_domain::new_id().unwrap()).await;
    let actor = Actor::authenticated_fixture(&f.auth, &link.proof, Role::TerminalClient);
    let (_, report) = handed_off_operator_prompt(&f, &actor).await;
    let root = f.path.join("project");
    let former = f.path.join("former-project");
    let (first, release) = f.broker.pause_next_operator_observation();
    let replace = async {
        tokio::time::timeout(Duration::from_secs(4), first)
            .await
            .unwrap()
            .unwrap();
        let (last, release_last) = f.broker.pause_next_operator_observation();
        release.send(()).unwrap();
        tokio::time::timeout(Duration::from_secs(4), last)
            .await
            .unwrap()
            .unwrap();
        fs::rename(&root, &former).unwrap();
        fs::create_dir(&root).unwrap();
        release_last.send(()).unwrap();
    };
    let (result, ()) = tokio::join!(f.broker.machine_operator(&actor, &report), replace);
    assert_eq!(result.unwrap_err(), Error::Conflict);
    fs::rename(&root, f.path.join("replacement")).unwrap();
    fs::rename(former, &root).unwrap();
    assert_eq!(
        f.broker
            .machine_operator(&actor, &report)
            .await
            .unwrap_err(),
        Error::NotFound
    );
    f.close().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn slow_final_operator_prompt_io_releases_scope_without_finishing() {
    use extension_operator::PROMPT_STATUS_METHOD;
    let f = Fixture::new().await;
    let link = PeerFixture::new(sodashitsu_domain::new_id().unwrap()).await;
    let actor = Actor::authenticated_fixture(&f.auth, &link.proof, Role::TerminalClient);
    let (scope, request) = handed_off_operator_prompt(&f, &actor).await;
    let (entered, observed) = tokio::sync::oneshot::channel();
    let (release, resume) = std::sync::mpsc::channel();
    *f.broker.operator_final_io_pause.lock().unwrap() = Some(super::tests::OperatorPause {
        entered,
        release: resume,
    });
    let result = {
        let report = f.broker.machine_operator(&actor, &request);
        tokio::pin!(report);
        tokio::select! {
            entered = tokio::time::timeout(Duration::from_secs(2), observed) => entered.unwrap().unwrap(),
            result = &mut report => panic!("report finished before the pause: {result:?}"),
        }
        match tokio::time::timeout(Duration::from_millis(750), &mut report).await {
            Ok(result) => result,
            Err(_) => {
                release.send(()).unwrap();
                let _ = report.await;
                panic!("the report waited for the stalled physical lookup");
            }
        }
    };
    assert_eq!(result.unwrap_err(), Error::Unavailable);
    assert!(f.broker.records.try_lock().is_ok());
    let history = prompt_call(&f, PROMPT_STATUS_METHOD, scope.clone())
        .await
        .unwrap();
    assert_eq!(history["state"], "delivering");
    release.send(()).unwrap();
    f.broker.machine_operator(&actor, &request).await.unwrap();
    let history = prompt_call(&f, PROMPT_STATUS_METHOD, scope).await.unwrap();
    assert_eq!(history["state"], "sent");
    f.close().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn slow_final_operator_prompt_io_retires_a_late_symlink_retarget() {
    use extension_operator::PROMPT_STATUS_METHOD;
    use std::os::unix::fs::symlink;
    let f = Fixture::new().await;
    let logical = f.path.join("project");
    let original = f.path.join("original");
    let replacement = f.path.join("replacement");
    fs::rename(&logical, &original).unwrap();
    fs::create_dir(&replacement).unwrap();
    symlink(&original, &logical).unwrap();
    let link = PeerFixture::new(sodashitsu_domain::new_id().unwrap()).await;
    let actor = Actor::authenticated_fixture(&f.auth, &link.proof, Role::TerminalClient);
    let (scope, request) = handed_off_operator_prompt(&f, &actor).await;
    f.broker.machine_operator(&actor, &request).await.unwrap();
    assert_eq!(
        prompt_call(&f, PROMPT_STATUS_METHOD, scope.clone())
            .await
            .unwrap()["state"],
        "sent"
    );
    let (entered, initial) = tokio::sync::oneshot::channel();
    let (release_initial, resume) = std::sync::mpsc::channel();
    *f.broker.operator_commit_pause.lock().unwrap() = Some(super::tests::OperatorPause {
        entered,
        release: resume,
    });
    let (entered, observed) = tokio::sync::oneshot::channel();
    let (release, resume) = std::sync::mpsc::channel();
    *f.broker.operator_final_io_pause.lock().unwrap() = Some(super::tests::OperatorPause {
        entered,
        release: resume,
    });
    let result = {
        let history = prompt_call(&f, PROMPT_STATUS_METHOD, scope.clone());
        tokio::pin!(history);
        tokio::select! {
            entered = tokio::time::timeout(Duration::from_secs(2), initial) => entered.unwrap().unwrap(),
            result = &mut history => panic!("history returned before initial proof paused: {result:?}"),
        }
        fs::remove_file(&logical).unwrap();
        symlink(&replacement, &logical).unwrap();
        release_initial.send(()).unwrap();
        tokio::select! {
            entered = tokio::time::timeout(Duration::from_secs(2), observed) => entered.unwrap().unwrap(),
            result = &mut history => panic!("history returned before final proof paused: {result:?}"),
        }
        tokio::time::timeout(Duration::from_millis(750), &mut history).await
    };
    fs::remove_file(&logical).unwrap();
    symlink(&original, &logical).unwrap();
    release.send(()).unwrap();
    assert_eq!(result.unwrap().unwrap_err().code, "task_unavailable");

    let request_id = Id::parse(scope["request_id"].as_str().unwrap()).unwrap();
    tokio::time::timeout(Duration::from_secs(2), async {
        while f.broker.records.lock().unwrap().operators[&request_id]
            .activation_for_test()
            .is_some()
        {
            tokio::time::sleep(Duration::from_millis(1)).await;
        }
    })
    .await
    .unwrap();
    assert_eq!(
        prompt_call(&f, PROMPT_STATUS_METHOD, scope)
            .await
            .unwrap_err()
            .code,
        "task_not_found"
    );
    f.close().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn check_operator_prompt_accepts_only_the_current_handoff() {
    use extension_operator::{PROMPT_METHOD, PROMPT_STATUS_METHOD, PromptOutcome};
    use machine_operator::{Claim, PromptRunId, Reply, Request};
    use sodashitsu_tasks::operator::Activation;

    let f = Fixture::new().await;
    let pending = f.operator_request().await;
    let link = PeerFixture::new(sodashitsu_domain::new_id().unwrap()).await;
    let other_link = link.another_peer().await;
    let actor = Actor::authenticated_fixture(&f.auth, &link.proof, Role::TerminalClient);
    let other = Actor::authenticated_fixture(&f.auth, &other_link.proof, Role::TerminalClient);
    let activation = prompt_launch_fixture();
    let Activation::Launched(location) = activation else {
        unreachable!()
    };
    let claim = finish_prompt_fixture(&f, &actor, &pending, activation).await;
    let proof = || Claim::new(*claim.bytes()).unwrap();
    let receipt = prompt_call(&f, PROMPT_METHOD, json!({
        "pane_id": pending.origin.target().pane_id(), "instance_id": pending.origin.target().instance_id(),
        "request_id": pending.request_id, "task_file": "task.md",
    })).await.unwrap();
    let instruction_id = Id::parse(receipt["instruction_id"].as_str().unwrap()).unwrap();
    let scope = json!({
        "pane_id":pending.origin.target().pane_id(), "instance_id":pending.origin.target().instance_id(),
        "request_id":pending.request_id, "instruction_id":instruction_id,
    });
    let check = |run, id, claim| Request::CheckPrompt {
        workspace_id: pending.workspace_id,
        request_id: pending.request_id,
        run_id: PromptRunId(run),
        instruction_id: id,
        claim,
    };
    let current = check(location.run, instruction_id, proof());
    assert_eq!(
        f.broker
            .machine_operator(&actor, &current)
            .await
            .unwrap_err(),
        Error::Conflict
    );
    let take = Request::TakePrompt {
        workspace_id: pending.workspace_id,
        request_id: pending.request_id,
        run_id: PromptRunId(location.run),
        claim: proof(),
    };
    assert!(matches!(
        f.broker.machine_operator(&actor, &take).await.unwrap(),
        Reply::Prompt {
            delivery: Some(_),
            ..
        }
    ));
    for (caller, invalid) in [
        (&other, check(location.run, instruction_id, proof())),
        (
            &actor,
            check(
                location.run,
                instruction_id,
                Claim::new([0xfa; 32]).unwrap(),
            ),
        ),
        (&actor, check(location.run, pending.request_id, proof())),
        (&actor, check(pending.request_id, instruction_id, proof())),
    ] {
        assert_eq!(
            f.broker
                .machine_operator(caller, &invalid)
                .await
                .unwrap_err(),
            Error::NotFound
        );
    }
    for _ in 0..2 {
        assert!(
            matches!(f.broker.machine_operator(&actor, &current).await.unwrap(),
            Reply::PromptCurrent { instruction_id: actual, .. } if actual == instruction_id)
        );
    }
    assert_eq!(
        prompt_call(&f, PROMPT_STATUS_METHOD, scope.clone())
            .await
            .unwrap()["state"],
        "delivering"
    );

    let root = f.path.join("project");
    let former = f.path.join("former-project");
    let (entered, observed) = tokio::sync::oneshot::channel();
    let (release, resume) = std::sync::mpsc::channel();
    *f.broker.operator_commit_pause.lock().unwrap() = Some(super::tests::OperatorPause {
        entered,
        release: resume,
    });
    let replace = async {
        tokio::time::timeout(Duration::from_secs(2), observed)
            .await
            .unwrap()
            .unwrap();
        fs::rename(&root, &former).unwrap();
        fs::create_dir(&root).unwrap();
        release.send(()).unwrap();
    };
    let (checked, ()) = tokio::join!(f.broker.machine_operator(&actor, &current), replace);
    assert_eq!(checked.unwrap_err(), Error::Conflict);
    fs::rename(&root, f.path.join("replacement")).unwrap();
    fs::rename(former, &root).unwrap();
    assert_eq!(
        f.broker
            .machine_operator(&actor, &current)
            .await
            .unwrap_err(),
        Error::NotFound
    );
    assert_eq!(
        prompt_call(&f, PROMPT_STATUS_METHOD, scope)
            .await
            .unwrap_err()
            .code,
        "task_not_found"
    );
    let finish = Request::FinishPrompt {
        workspace_id: pending.workspace_id,
        request_id: pending.request_id,
        run_id: PromptRunId(location.run),
        instruction_id,
        claim,
        result: PromptOutcome::Sent,
    };
    assert_eq!(
        f.broker
            .machine_operator(&actor, &finish)
            .await
            .unwrap_err(),
        Error::NotFound
    );
    f.close().await;
}

mod operator_edit;
mod operator_exec;
mod operator_skill;
