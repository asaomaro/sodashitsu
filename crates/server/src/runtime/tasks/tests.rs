use super::*;
use serde_json::json;
use sodashitsu_domain::{AppEdit, SessionDocument, Snapshot, ViewPlacement, ViewTarget, Workspace};
use sodashitsu_extension_host::controller::{
    Controller, Options,
    ports::{Features, HandlerFuture, NoServices, Ports},
};
use std::{
    fs,
    os::unix::fs::PermissionsExt,
    path::PathBuf,
    sync::atomic::{AtomicU64, AtomicUsize, Ordering},
};
pub(super) struct GuardPause {
    pub thread: std::thread::ThreadId,
    pub entered: oneshot::Sender<()>,
    pub release: std::sync::mpsc::Receiver<()>,
}
pub(super) struct OperatorPause {
    pub(super) entered: oneshot::Sender<()>,
    pub(super) release: std::sync::mpsc::Receiver<()>,
}
pub(super) struct ResponsePause {
    pub(super) entered: oneshot::Sender<()>,
    pub(super) release: oneshot::Receiver<()>,
}
impl OperatorPause {
    pub(super) fn wait(self) {
        self.entered.send(()).unwrap();
        self.release.recv_timeout(Duration::from_secs(4)).unwrap();
    }
}

pub(super) struct Gate {
    pub entered: AtomicUsize,
    pub release: watch::Sender<bool>,
}
impl Gate {
    pub(super) fn new() -> Arc<Self> {
        let (release, _) = watch::channel(false);
        Arc::new(Self {
            entered: AtomicUsize::new(0),
            release,
        })
    }
}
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
    base: NoServices,
    broker: Arc<Broker>,
    send: mpsc::Sender<RunContext>,
}
impl Ports for Capture {
    fn features(&self, c: &RunContext) -> std::result::Result<Features, BusinessError> {
        let _ = self.send.try_send(c.clone());
        self.base.features(c)
    }
    fn handle<'a>(
        &'a self,
        c: &'a RunContext,
        r: &'a sodashitsu_extension_host::request::Request,
    ) -> HandlerFuture<'a> {
        Box::pin(async move { self.broker.handle(c, r).await })
    }
    fn stopped(&self, c: &RunContext) {
        self.broker.stopped(c);
    }
}
pub(super) struct Fixture {
    path: PathBuf,
    files: Arc<StateFiles>,
    clients: Arc<Clients>,
    source: Source,
    pub(super) broker: Arc<Broker>,
    controller: Controller,
    pub(super) contexts: Vec<RunContext>,
    clock: Arc<TestClock>,
    pane: Uuid,
    instance: Uuid,
    workspace: Uuid,
    tab: Uuid,
}
impl Fixture {
    pub(super) async fn new() -> Self {
        Self::with_runs(3).await
    }
    async fn with_runs(count: usize) -> Self {
        let path = std::env::temp_dir().join(format!(
            "soda-task-runtime-{}",
            sodashitsu_domain::new_id().unwrap()
        ));
        fs::create_dir(&path).unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o700)).unwrap();
        fs::create_dir(path.join("bin")).unwrap();
        fs::create_dir(path.join("project")).unwrap();
        for kind in Kind::ALL {
            let p = path.join("bin").join(kind.name());
            fs::write(&p, "#!/bin/sh\nexit 0\n").unwrap();
            fs::set_permissions(p, fs::Permissions::from_mode(0o700)).unwrap();
        }
        fs::write(
            path.join("project/task.md"),
            "private fixture checked instruction",
        )
        .unwrap();
        let entries:Vec<_>=(0..count).map(|i|json!({"id":format!("fixture{i}"),"allow":if i!=2{vec!["agent-start"]}else{vec![]},"execution":{"kind":"native","program":"/bin/sleep","args":["60"]},"main_view":{"title":"Task fixture","display":"main","requires_project":true},"views":[{"id":"details","title":"Details","placements":["right"],"targets":["tab","pane"],"requires_project":true}]})).collect();
        fs::write(
            path.join("extensions.json"),
            serde_json::to_vec(&json!({"schema_version":1,"extensions":entries})).unwrap(),
        )
        .unwrap();
        fs::set_permissions(
            path.join("extensions.json"),
            fs::Permissions::from_mode(0o600),
        )
        .unwrap();
        let clients = Clients::new();
        let (files, _) = StateFiles::open(path.clone(), clients.clone())
            .await
            .unwrap();
        let mut w = Workspace::single(path.to_str().unwrap().into(), "/bin/sh".into()).unwrap();
        w.project_dir = Some(path.join("project").to_str().unwrap().into());
        let workspace = w.id;
        let mut snapshot = Snapshot::empty(0);
        snapshot.workspaces.push(w);
        let source = Source::new(Arc::new(SessionDocument::new(snapshot).unwrap()));
        let clock = Arc::new(TestClock(AtomicU64::new(0)));
        let broker = Broker::new(
            source.clone(),
            clients.clone(),
            clock.clone(),
            files.clone(),
            path.join("bin").into_os_string(),
        )
        .unwrap();
        let (send, mut receive) = mpsc::channel(16);
        let mut options = Options::new(path.clone(), path.clone(), path.clone());
        options.clock = clock.clone();
        options
            .base_env
            .insert("HOME".into(), path.clone().into_os_string());
        let controller = Controller::with_ports(
            options,
            Arc::new(Capture {
                base: NoServices::new().unwrap(),
                broker: broker.clone(),
                send,
            }),
        )
        .unwrap();
        source.bind_scope(controller.link()).unwrap();
        controller.start().await.unwrap();
        let mut contexts: Vec<RunContext> = Vec::new();
        tokio::time::timeout(Duration::from_secs(5), async {
            while contexts.len() < count {
                let c = receive.recv().await.unwrap();
                if !contexts.iter().any(|v| v.id == c.id) {
                    contexts.push(c);
                }
            }
        })
        .await
        .unwrap();
        contexts.sort_by(|a, b| a.id.cmp(&b.id));
        let document = source.current().unwrap();
        let change = document
            .plan_app(
                AppEdit::Create {
                    workspace_id: workspace,
                    extension_key: contexts[0].app_declarations().key().into(),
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
            _ => panic!("expected app"),
        };
        let tab = change.document.snapshot().workspaces[0].active_tab_id;
        source
            .publish_fixture(&document, Arc::new(change.document), &clients)
            .unwrap();
        Self {
            path,
            files,
            clients,
            source,
            broker,
            controller,
            contexts,
            clock,
            pane,
            instance,
            workspace,
            tab,
        }
    }
    pub(super) fn input(&self) -> Prepare {
        Prepare::new(
            sodashitsu_tasks::Target::new(
                Id::parse(&self.pane.to_string()).unwrap(),
                Id::parse(&self.instance.to_string()).unwrap(),
            ),
            Kind::Codex,
            sodashitsu_tasks::RelativePath::parse("task.md").unwrap(),
        )
    }
    fn add_binding(&self, index: usize) -> Prepare {
        let current = self.source.current().unwrap();
        let change = current
            .plan_app(
                AppEdit::Create {
                    workspace_id: self.workspace,
                    extension_key: self.contexts[index].app_declarations().key().into(),
                    label: "App".into(),
                    cwd: "/tmp".into(),
                    shell: "/bin/sh".into(),
                },
                3,
            )
            .unwrap();
        let pane = change.added[0].id;
        let instance = match &change.added[0].content {
            sodashitsu_domain::PaneContent::App { binding } => binding.id,
            _ => panic!("app binding"),
        };
        self.source
            .publish_fixture(&current, Arc::new(change.document), &self.clients)
            .unwrap();
        Prepare::new(
            sodashitsu_tasks::Target::new(
                Id::parse(&pane.to_string()).unwrap(),
                Id::parse(&instance.to_string()).unwrap(),
            ),
            Kind::Codex,
            sodashitsu_tasks::RelativePath::parse("task.md").unwrap(),
        )
    }
    fn publish(&self, edit: AppEdit) {
        let current = self.source.current().unwrap();
        let next = current.plan_app(edit, 2).unwrap().document;
        self.source
            .publish_fixture(&current, Arc::new(next), &self.clients)
            .unwrap();
    }
    fn project(&self, project: Option<String>) {
        self.publish(AppEdit::SetProject {
            workspace_id: self.workspace,
            project_dir: project,
        });
    }
    fn gate(&self) -> Arc<Gate> {
        let gate = Gate::new();
        *self.broker.prepared_gate.lock().unwrap() = Some(gate.clone());
        gate
    }
    async fn reload(&self) {
        tokio::time::timeout(Duration::from_secs(4), async {
            loop {
                match self.controller.reload().await {
                    Ok(()) => return,
                    Err(sodashitsu_extension_host::controller::Error::Busy) => {
                        tokio::time::sleep(Duration::from_millis(1)).await
                    }
                    Err(error) => panic!("unexpected private reload category {error:?}"),
                }
            }
        })
        .await
        .unwrap();
    }
    pub(super) async fn close(self) {
        if let Some(gate) = self.broker.prepared_gate.lock().unwrap().as_ref() {
            gate.release.send_replace(true);
        }
        self.clients.stop();
        let report = self.controller.stop().await;
        self.broker.shutdown().await.unwrap();
        drop(self.broker);
        drop(self.controller);
        drop(self.source);
        drop(self.files);
        fs::remove_dir_all(self.path).unwrap();
        assert!(report.complete);
    }
}
async fn wait(mut check: impl FnMut() -> bool) {
    tokio::time::timeout(Duration::from_secs(4), async {
        while !check() {
            tokio::time::sleep(Duration::from_millis(1)).await;
        }
    })
    .await
    .unwrap();
}
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn actual_main_prepare_status_cancel_and_own_view_binding() {
    let f = Fixture::new().await;
    let status = f.broker.prepare(&f.contexts[0], f.input()).await.unwrap();
    assert_eq!(status.state(), TaskState::Ready);
    assert!(status.pane_id().is_none());
    assert_eq!(
        f.broker
            .status(&f.contexts[0], status.task_id().as_uuid())
            .unwrap(),
        status
    );
    let cancelled = f
        .broker
        .cancel(&f.contexts[0], status.task_id().as_uuid())
        .unwrap();
    assert_eq!(cancelled.state(), TaskState::Cancelled);
    assert!(
        f.broker.records.lock().unwrap().values[&status.task_id().as_uuid()]
            .prepared
            .is_none()
    );
    f.publish(AppEdit::AddView {
        tab_id: f.tab,
        extension_key: f.contexts[0].app_declarations().key().into(),
        view_id: "details".into(),
        target: ViewTarget::Pane,
        pane_id: f.pane,
        placement: ViewPlacement::Right,
    });
    let doc = f.source.current().unwrap();
    let view = doc.snapshot().workspaces[0]
        .tabs
        .iter()
        .find(|t| t.id == f.tab)
        .unwrap()
        .views[0]
        .id;
    let input = Prepare::new(
        sodashitsu_tasks::Target::new(
            Id::parse(&f.pane.to_string()).unwrap(),
            Id::parse(&view.to_string()).unwrap(),
        ),
        Kind::Muse,
        sodashitsu_tasks::RelativePath::parse("task.md").unwrap(),
    );
    assert_eq!(
        f.broker
            .prepare(&f.contexts[0], input)
            .await
            .unwrap()
            .state(),
        TaskState::Ready
    );
    f.close().await;
}
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn other_run_missing_allow_wrong_binding_and_no_project_have_no_reservations() {
    let f = Fixture::new().await;
    let other_denied = f.broker.prepare(&f.contexts[1], f.input()).await.is_err();
    let own = f.add_binding(2);
    let allow_denied = f.broker.prepare(&f.contexts[2], own).await.is_err();
    let wrong = Prepare::new(
        sodashitsu_tasks::Target::new(
            Id::parse(&f.pane.to_string()).unwrap(),
            Id::parse(&sodashitsu_domain::new_id().unwrap().to_string()).unwrap(),
        ),
        Kind::Codex,
        sodashitsu_tasks::RelativePath::parse("task.md").unwrap(),
    );
    let binding_denied = f.broker.prepare(&f.contexts[0], wrong).await.is_err();
    f.project(None);
    let project_denied = f.broker.prepare(&f.contexts[0], f.input()).await.is_err();
    let empty = f.broker.records.lock().unwrap().values.is_empty();
    f.close().await;
    assert!(other_denied && allow_denied && binding_denied && project_denied && empty);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn duplicate_prepare_is_one_record_and_other_kind_conflicts() {
    let f = Fixture::new().await;
    let a = f.broker.prepare(&f.contexts[0], f.input()).await.unwrap();
    let b = f.broker.prepare(&f.contexts[0], f.input()).await.unwrap();
    let other = Prepare::new(
        f.input().target(),
        Kind::Muse,
        f.input().task_file().clone(),
    );
    let conflict = matches!(
        f.broker.prepare(&f.contexts[0], other).await,
        Err(Error::Conflict)
    );
    let count = f.broker.records.lock().unwrap().values.len();
    let private = f
        .broker
        .status(&f.contexts[1], a.task_id().as_uuid())
        .is_err();
    let unknown = f
        .broker
        .status(&f.contexts[0], sodashitsu_domain::new_id().unwrap())
        .is_err();
    f.close().await;
    assert_eq!(a.task_id(), b.task_id());
    assert!(conflict && private && unknown);
    assert_eq!(count, 1);
}

#[tokio::test]
async fn project_aba_rejects_late_preparation() {
    let f = Fixture::new().await;
    let gate = f.gate();
    let broker = f.broker.clone();
    let context = f.contexts[0].clone();
    let input = f.input();
    let job = tokio::spawn(async move { broker.prepare(&context, input).await });
    wait(|| gate.entered.load(Ordering::Acquire) == 1).await;
    // Same runtime thread: no sweep can observe the temporary B binding between these synchronous publications.
    let old = f.path.join("project").to_str().unwrap().to_string();
    f.project(Some(f.path.join("other").to_str().unwrap().into()));
    f.project(Some(old));
    gate.release.send_replace(true);
    let rejected = job.await.unwrap().is_err();
    let no_ready = f
        .broker
        .records
        .lock()
        .unwrap()
        .values
        .values()
        .all(|r| r.prepared.is_none() && r.state != TaskState::Ready);
    f.close().await;
    assert!(rejected && no_ready);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn caller_drop_keeps_owned_prepare_and_cancel_blocks_late_ready() {
    let f = Fixture::new().await;
    let gate = f.gate();
    let broker = f.broker.clone();
    let context = f.contexts[0].clone();
    let input = f.input();
    let job = tokio::spawn(async move { broker.prepare(&context, input).await });
    wait(|| gate.entered.load(Ordering::Acquire) == 1).await;
    let id = *f
        .broker
        .records
        .lock()
        .unwrap()
        .values
        .keys()
        .next()
        .unwrap();
    job.abort();
    assert!(matches!(job.await,Err(e) if e.is_cancelled()));
    let status = f.broker.cancel(&f.contexts[0], id).unwrap();
    assert_eq!(status.state(), TaskState::Cancelled);
    gate.release.send_replace(true);
    wait(|| f.broker.io.resources().active == 0).await;
    assert_eq!(
        f.broker.status(&f.contexts[0], id).unwrap().state(),
        TaskState::Cancelled
    );
    assert!(
        f.broker.records.lock().unwrap().values[&id]
            .prepared
            .is_none()
    );
    f.close().await;
}
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn finite_record_budget_expiry_never_recreates_unknown_task() {
    let f = Fixture::new().await;
    for i in 0..limits::RECORDS_PER_RUN {
        fs::write(
            f.path.join("project").join(format!("task-{i}.md")),
            "bounded instruction",
        )
        .unwrap();
        let input = Prepare::new(
            f.input().target(),
            Kind::Codex,
            sodashitsu_tasks::RelativePath::parse(&format!("task-{i}.md")).unwrap(),
        );
        assert_eq!(
            f.broker
                .prepare(&f.contexts[0], input)
                .await
                .unwrap()
                .state(),
            TaskState::Ready
        );
    }
    let extra_busy = matches!(
        f.broker.prepare(&f.contexts[0], f.input()).await,
        Err(Error::Busy)
    );
    let id = *f
        .broker
        .records
        .lock()
        .unwrap()
        .values
        .keys()
        .next()
        .unwrap();
    f.clock.0.store(limits::RECORD_TTL_MS, Ordering::Release);
    assert!(f.broker.status(&f.contexts[0], id).is_err());
    f.broker.sweep().unwrap();
    assert!(f.broker.records.lock().unwrap().values.is_empty());
    assert!(f.broker.status(&f.contexts[0], id).is_err());
    assert!(f.broker.records.lock().unwrap().values.is_empty());
    f.close().await;
    assert!(extra_busy);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn instance_removal_rejects_late_preparation_and_releases_payload() {
    let f = Fixture::new().await;
    let gate = f.gate();
    let broker = f.broker.clone();
    let context = f.contexts[0].clone();
    let input = f.input();
    let job = tokio::spawn(async move { broker.prepare(&context, input).await });
    wait(|| gate.entered.load(Ordering::Acquire) == 1).await;
    let current = f.source.current().unwrap();
    let next = current
        .plan(sodashitsu_domain::Edit::ClosePane { pane_id: f.pane }, 3)
        .unwrap()
        .document;
    f.source
        .publish_fixture(&current, Arc::new(next), &f.clients)
        .unwrap();
    gate.release.send_replace(true);
    assert!(job.await.unwrap().is_err());
    assert!(
        f.broker
            .records
            .lock()
            .unwrap()
            .values
            .values()
            .all(|r| r.prepared.is_none() && r.state != TaskState::Ready)
    );
    f.close().await;
}
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn unrelated_terminal_addition_preserves_current_preparation() {
    let f = Fixture::new().await;
    let status = f.broker.prepare(&f.contexts[0], f.input()).await.unwrap();
    let current = f.source.current().unwrap();
    let change = current
        .plan_task_pane(
            sodashitsu_domain::TaskPane {
                workspace_id: f.workspace,
                tab_id: f.tab,
                pane_id: f.pane,
                project_dir: f.path.join("project").to_str().unwrap().into(),
            },
            3,
        )
        .unwrap();
    f.source
        .publish_fixture(&current, Arc::new(change.document), &f.clients)
        .unwrap();
    assert_eq!(
        f.broker
            .status(&f.contexts[0], status.task_id().as_uuid())
            .unwrap()
            .state(),
        TaskState::Ready
    );
    f.close().await;
}
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn lost_prepare_reply_retains_one_owned_result_for_explicit_prepare() {
    let f = Fixture::new().await;
    let gate = f.gate();
    let broker = f.broker.clone();
    let context = f.contexts[0].clone();
    let input = f.input();
    let job = tokio::spawn(async move { broker.prepare(&context, input).await });
    wait(|| gate.entered.load(Ordering::Acquire) == 1).await;
    let id = *f
        .broker
        .records
        .lock()
        .unwrap()
        .values
        .keys()
        .next()
        .unwrap();
    job.abort();
    assert!(matches!(job.await,Err(e) if e.is_cancelled()));
    gate.release.send_replace(true);
    wait(|| {
        f.broker
            .status(&f.contexts[0], id)
            .is_ok_and(|s| s.state() == TaskState::Ready)
    })
    .await;
    let status = f.broker.prepare(&f.contexts[0], f.input()).await.unwrap();
    assert_eq!(status.task_id().as_uuid(), id);
    assert_eq!(f.broker.records.lock().unwrap().values.len(), 1);
    assert!(status.pane_id().is_none());
    f.close().await;
}
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn actual_allow_revocation_and_restore_does_not_revive_old_run_preparation() {
    let f = Fixture::new().await;
    let gate = f.gate();
    let broker = f.broker.clone();
    let context = f.contexts[0].clone();
    let input = f.input();
    let job = tokio::spawn(async move { broker.prepare(&context, input).await });
    wait(|| gate.entered.load(Ordering::Acquire) == 1).await;
    let path = f.path.join("extensions.json");
    let original = fs::read(&path).unwrap();
    let mut denied: Value = serde_json::from_slice(&original).unwrap();
    denied["extensions"][0]["allow"] = json!([]);
    fs::write(&path, serde_json::to_vec(&denied).unwrap()).unwrap();
    f.reload().await;
    fs::write(&path, original).unwrap();
    f.reload().await;
    gate.release.send_replace(true);
    assert!(job.await.unwrap().is_err());
    assert!(
        f.broker
            .records
            .lock()
            .unwrap()
            .values
            .values()
            .all(|r| r.prepared.is_none() && r.state != TaskState::Ready)
    );
    assert!(f.broker.prepare(&f.contexts[0], f.input()).await.is_err());
    f.close().await;
}
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn global_64_records_are_shared_across_actual_runs_without_eviction() {
    let f = Fixture::with_runs(10).await;
    let mut first = None;
    for i in 0..limits::RECORDS_PER_RUN {
        fs::write(
            f.path.join("project").join(format!("global-{i}.md")),
            "bounded global instruction",
        )
        .unwrap();
    }
    for n in (0..9).filter(|n| *n != 2) {
        let binding = if n == 0 { f.input() } else { f.add_binding(n) };
        for i in 0..limits::RECORDS_PER_RUN {
            let input = Prepare::new(
                binding.target(),
                Kind::Codex,
                sodashitsu_tasks::RelativePath::parse(&format!("global-{i}.md")).unwrap(),
            );
            let ready = f.broker.prepare(&f.contexts[n], input).await.unwrap();
            assert_eq!(ready.state(), TaskState::Ready);
            if first.is_none() {
                first = Some(ready.task_id().as_uuid());
            }
        }
    }
    assert_eq!(f.broker.records.lock().unwrap().values.len(), 64);
    let extra = f.add_binding(9);
    let extra_busy = matches!(
        f.broker.prepare(&f.contexts[9], extra).await,
        Err(Error::Busy)
    );
    let count = f.broker.records.lock().unwrap().values.len();
    let retained = f.broker.status(&f.contexts[0], first.unwrap()).is_ok();
    f.close().await;
    assert!(extra_busy && retained);
    assert_eq!(count, 64);
}
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn preparing_active_two_queue_eight_rejects_extra_before_record_insertion() {
    let f = Fixture::new().await;
    let peer = f.add_binding(1);
    let gate = f.gate();
    let mut jobs = Vec::new();
    for i in 0..11 {
        fs::write(
            f.path.join("project").join(format!("queue-{i}.md")),
            "bounded queued instruction",
        )
        .unwrap();
    }
    for i in 0..10 {
        let context = f.contexts[if i < 8 { 0 } else { 1 }].clone();
        let target = if i < 8 {
            f.input().target()
        } else {
            peer.target()
        };
        let input = Prepare::new(
            target,
            Kind::Codex,
            sodashitsu_tasks::RelativePath::parse(&format!("queue-{i}.md")).unwrap(),
        );
        let broker = f.broker.clone();
        jobs.push(tokio::spawn(async move {
            broker.prepare(&context, input).await
        }));
        if i == 1 {
            wait(|| gate.entered.load(Ordering::Acquire) == 2).await;
        }
    }
    wait(|| f.broker.records.lock().unwrap().values.len() == 10).await;
    let extra = Prepare::new(
        peer.target(),
        Kind::Codex,
        sodashitsu_tasks::RelativePath::parse("queue-10.md").unwrap(),
    );
    let extra_busy = matches!(
        f.broker.prepare(&f.contexts[1], extra).await,
        Err(Error::Busy)
    );
    let count = f.broker.records.lock().unwrap().values.len();
    gate.release.send_replace(true);
    let mut ready = true;
    for job in jobs {
        ready &= job
            .await
            .unwrap()
            .is_ok_and(|status| status.state() == TaskState::Ready);
    }
    f.close().await;
    assert!(extra_busy && ready);
    assert_eq!(count, 10);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn current_task_method_codec_and_guarded_kind_presence_use_real_context() {
    let f = Fixture::new().await;
    let request = sodashitsu_extension_host::request::parse_request(
        &json!({"id":1,"method":"task.kinds","params":f.input().target()}).to_string(),
    )
    .unwrap();
    let kinds = f
        .broker
        .handle(&f.contexts[0], &request)
        .await
        .unwrap()
        .unwrap();
    let kinds = sodashitsu_tasks::Kinds::from_value(kinds).unwrap();
    for kind in Kind::ALL {
        assert!(kinds.available(kind));
    }
    assert_eq!(
        f.broker
            .handle(&f.contexts[1], &request)
            .await
            .unwrap_err()
            .code,
        "task_not_found"
    );
    let request = sodashitsu_extension_host::request::parse_request(
        r#"{"id":1,"method":"task.prepare","params":{"paneId":"legacy"}}"#,
    )
    .unwrap();
    assert_eq!(
        f.broker
            .handle(&f.contexts[0], &request)
            .await
            .unwrap_err()
            .code,
        "invalid_params"
    );
    let request = sodashitsu_extension_host::request::parse_request(
        r#"{"id":1,"method":"task.status","params":{"task_id":1}}"#,
    )
    .unwrap();
    assert_eq!(
        f.broker
            .handle(&f.contexts[0], &request)
            .await
            .unwrap_err()
            .code,
        "invalid_params"
    );
    assert!(f.broker.records.lock().unwrap().values.is_empty());
    f.close().await;
}

async fn operator_call(
    f: &Fixture,
    context: usize,
    method: &str,
    params: Value,
) -> std::result::Result<sodashitsu_tasks::extension_operator::Summary, BusinessError> {
    let request = sodashitsu_extension_host::request::parse_request(
        &json!({"id":1,"method":method,"params":params}).to_string(),
    )
    .unwrap();
    let response = f
        .broker
        .handle(&f.contexts[context], &request)
        .await?
        .unwrap();
    Ok(sodashitsu_tasks::extension_operator::Summary::from_value(response).unwrap())
}

fn operator_input(f: &Fixture, path: &str) -> Value {
    json!({"pane_id": f.pane, "instance_id": f.instance, "task_file": path, "kind": "codex"})
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn extension_operator_holds_the_first_file_and_needs_no_local_engine() {
    use sodashitsu_tasks::extension_operator::{
        CANCEL_METHOD, REQUEST_METHOD, STATUS_METHOD, State,
    };

    let f = Fixture::new().await;
    fs::remove_file(f.path.join("bin/codex")).unwrap();
    let input = operator_input(&f, "task.md");
    let pending = operator_call(&f, 0, REQUEST_METHOD, input.clone())
        .await
        .unwrap();
    assert_eq!(pending.state, State::Pending);
    assert_eq!(pending.extension, "fixture0");
    assert_eq!(pending.workspace_id.as_uuid(), f.workspace);
    let reference = json!({"request_id":pending.request_id});
    assert_eq!(
        operator_call(&f, 1, STATUS_METHOD, reference.clone())
            .await
            .unwrap_err()
            .code,
        "task_not_found"
    );
    assert_eq!(
        operator_call(&f, 2, REQUEST_METHOD, input.clone())
            .await
            .unwrap_err()
            .code,
        "task_not_found"
    );
    assert_eq!(
        operator_call(&f, 0, REQUEST_METHOD, operator_input(&f, "other.md"))
            .await
            .unwrap_err()
            .code,
        "task_conflict"
    );
    fs::write(f.path.join("project/task.md"), "edited after acceptance").unwrap();
    let duplicate = operator_call(&f, 0, REQUEST_METHOD, input.clone())
        .await
        .unwrap();
    assert_eq!(duplicate, pending);
    {
        let records = f.broker.records.lock().unwrap();
        assert!(records.values.is_empty());
        assert_eq!(records.operators.len(), 1);
        assert_eq!(
            records.operators[&pending.request_id].body_for_test(),
            Some("private fixture checked instruction")
        );
    }
    assert_eq!(
        operator_call(&f, 0, CANCEL_METHOD, reference.clone())
            .await
            .unwrap()
            .state,
        State::Cancelled
    );
    assert_eq!(
        operator_call(&f, 0, REQUEST_METHOD, input)
            .await
            .unwrap()
            .state,
        State::Cancelled
    );
    assert!(
        f.broker.records.lock().unwrap().operators[&pending.request_id]
            .body_for_test()
            .is_none()
    );
    f.broker.stopped(&f.contexts[0]);
    assert_eq!(
        operator_call(&f, 0, STATUS_METHOD, reference)
            .await
            .unwrap_err()
            .code,
        "task_not_found"
    );
    f.close().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn extension_operator_invalidates_the_physical_project_without_reading_new_instructions() {
    use sodashitsu_tasks::extension_operator::{Failure, REQUEST_METHOD, STATUS_METHOD, State};

    let f = Fixture::new().await;
    let input = operator_input(&f, "task.md");
    let pending = operator_call(&f, 0, REQUEST_METHOD, input.clone())
        .await
        .unwrap();
    assert_eq!(pending.state, State::Pending);
    let project = f.path.join("project");
    fs::rename(&project, f.path.join("previous-project")).unwrap();
    fs::create_dir(&project).unwrap();
    fs::write(project.join("task.md"), "replacement project").unwrap();
    let current = operator_call(
        &f,
        0,
        STATUS_METHOD,
        json!({"request_id":pending.request_id}),
    )
    .await
    .unwrap();
    assert_eq!(current.request_id, pending.request_id);
    assert_eq!(current.state, State::Failed(Failure::Changed));
    assert!(
        f.broker.records.lock().unwrap().operators[&pending.request_id]
            .body_for_test()
            .is_none()
    );
    assert_eq!(
        operator_call(&f, 0, REQUEST_METHOD, input).await.unwrap(),
        current
    );
    f.close().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn extension_operator_retires_observed_replacement_during_source_publication() {
    use sodashitsu_tasks::extension_operator::{Failure, REQUEST_METHOD, STATUS_METHOD, State};

    let f = Fixture::new().await;
    let pending = operator_call(&f, 0, REQUEST_METHOD, operator_input(&f, "task.md"))
        .await
        .unwrap();
    assert_eq!(pending.state, State::Pending);
    let root = f.path.join("project");
    let saved = f.path.join("saved-project");
    fs::rename(&root, &saved).unwrap();
    fs::create_dir(&root).unwrap();
    let (entered, observed) = oneshot::channel();
    let (release, resume) = std::sync::mpsc::channel();
    *f.broker.operator_observed_pause.lock().unwrap() = Some(OperatorPause {
        entered,
        release: resume,
    });

    let request = sodashitsu_extension_host::request::parse_request(
        &json!({"id":1,"method":STATUS_METHOD,"params":{"request_id":pending.request_id}})
            .to_string(),
    )
    .unwrap();
    let broker = f.broker.clone();
    let context = f.contexts[0].clone();
    let query = tokio::spawn(async move { broker.handle(&context, &request).await });
    tokio::time::timeout(Duration::from_secs(4), observed)
        .await
        .unwrap()
        .unwrap();
    let publication = f.source.block_publication_for_test();
    release.send(()).unwrap();
    let during = query.await.unwrap();
    drop(publication);

    fs::remove_dir(&root).unwrap();
    fs::rename(&saved, &root).unwrap();
    let restored = operator_call(
        &f,
        0,
        STATUS_METHOD,
        json!({"request_id":pending.request_id}),
    )
    .await
    .unwrap();
    let body_discarded = f.broker.records.lock().unwrap().operators[&pending.request_id]
        .body_for_test()
        .is_none();
    f.close().await;

    assert_eq!(during.unwrap_err().code, "task_busy");
    assert_eq!(restored.state, State::Failed(Failure::Changed));
    assert!(body_discarded);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn extension_operator_stale_list_cannot_retire_the_new_project_request() {
    use crate::{
        auth::{AuthService, Command, Reply},
        runtime::{auth_command, caller::CallerGrant, finish_auth},
    };
    use sodashitsu_tasks::extension_operator::{REQUEST_METHOD, STATUS_METHOD, State};

    let f = Fixture::new().await;
    let old = operator_call(&f, 0, REQUEST_METHOD, operator_input(&f, "task.md"))
        .await
        .unwrap();
    assert_eq!(old.state, State::Pending);
    let auth = AuthService::start(
        f.files.clone(),
        crate::auth::Options::default(),
        f.clients.clone(),
    )
    .unwrap();
    auth_command(&auth, Command::Initialize).await.unwrap();
    let Reply::TokenIssue {
        token: Some(token), ..
    } = auth_command(&auth, Command::EnsureToken).await.unwrap()
    else {
        panic!("auth token");
    };
    let Reply::Login {
        session_id: Some(session),
    } = auth_command(&auth, Command::Login { token }).await.unwrap()
    else {
        panic!("auth session");
    };
    let caller = CallerGrant::new(auth.clone(), f.clients.clone(), session).unwrap();
    let workspace = Id::parse(&f.workspace.to_string()).unwrap();
    let gate = Gate::new();
    *f.broker.operator_list_snapshot.lock().unwrap() = Some(gate.clone());
    let broker = f.broker.clone();
    let ongoing = {
        let caller = caller.clone();
        tokio::spawn(async move {
            broker
                .list_operator_requests(&caller, workspace, None)
                .await
        })
    };
    wait(|| gate.entered.load(Ordering::Acquire) == 1).await;

    let replacement = f.path.join("new-project");
    fs::create_dir(&replacement).unwrap();
    fs::write(replacement.join("next.md"), "new project instruction").unwrap();
    f.project(Some(replacement.to_str().unwrap().into()));
    let new = operator_call(&f, 0, REQUEST_METHOD, operator_input(&f, "next.md"))
        .await
        .unwrap();
    assert_eq!(new.state, State::Pending);
    assert_ne!(old.request_id, new.request_id);
    gate.release.send_replace(true);
    let stale = ongoing.await.unwrap();
    let current = operator_call(&f, 0, STATUS_METHOD, json!({"request_id":new.request_id}))
        .await
        .unwrap();
    let body_retained = f.broker.records.lock().unwrap().operators[&new.request_id]
        .body_for_test()
        .map(str::to_owned);
    let listing = f
        .broker
        .list_operator_requests(&caller, workspace, None)
        .await;
    drop(caller);
    finish_auth(&auth, &f.files).await.unwrap();
    drop(auth);
    f.close().await;

    assert_eq!(stale, Err(Error::Conflict));
    assert_eq!(current, new);
    assert_eq!(body_retained.as_deref(), Some("new project instruction"));
    assert_eq!(listing.unwrap()["requests"], json!([new.to_value()]));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn extension_operator_admits_a_different_file_after_the_project_is_replaced() {
    use sodashitsu_tasks::extension_operator::{Failure, REQUEST_METHOD, STATUS_METHOD, State};

    let f = Fixture::new().await;
    let project = f.path.join("project");
    let saved = f.path.join("saved-project");
    let old = operator_call(&f, 0, REQUEST_METHOD, operator_input(&f, "task.md"))
        .await
        .unwrap();
    assert_eq!(old.state, State::Pending);
    let next = operator_input(&f, "next.md");
    fs::write(project.join("next.md"), "original project instruction").unwrap();
    assert_eq!(
        operator_call(&f, 0, REQUEST_METHOD, next.clone())
            .await
            .unwrap_err()
            .code,
        "task_conflict"
    );

    let mut same_file = operator_input(&f, "task.md");
    same_file["kind"] = json!("claude");
    assert_eq!(
        operator_call(&f, 0, REQUEST_METHOD, same_file)
            .await
            .unwrap_err()
            .code,
        "task_conflict"
    );

    fs::rename(&project, &saved).unwrap();
    fs::create_dir(&project).unwrap();
    fs::write(project.join("next.md"), "replacement project instruction").unwrap();
    let pending = operator_call(&f, 0, REQUEST_METHOD, next).await.unwrap();
    assert_eq!(pending.state, State::Pending);
    assert_ne!(pending.request_id, old.request_id);
    let visible = operator_call(
        &f,
        0,
        STATUS_METHOD,
        json!({"request_id":pending.request_id}),
    )
    .await
    .unwrap();
    assert_eq!(visible, pending);
    {
        let records = f.broker.records.lock().unwrap();
        assert_eq!(records.operators.len(), 2);
        assert!(records.operators[&old.request_id].body_for_test().is_none());
        assert_eq!(
            records.operators[&pending.request_id].body_for_test(),
            Some("replacement project instruction")
        );
    }

    fs::rename(&project, f.path.join("replacement-project")).unwrap();
    fs::rename(&saved, &project).unwrap();
    let restored = operator_call(&f, 0, STATUS_METHOD, json!({"request_id":old.request_id}))
        .await
        .unwrap();
    assert_eq!(restored.state, State::Failed(Failure::Changed));
    f.close().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn extension_operator_records_share_the_existing_per_generation_limit_and_expire() {
    use sodashitsu_tasks::extension_operator::{
        CANCEL_METHOD, REQUEST_METHOD, STATUS_METHOD, State,
    };

    let f = Fixture::new().await;
    let mut last = None;
    for index in 0..limits::RECORDS_PER_RUN {
        let name = format!("request-{index}.md");
        fs::write(f.path.join("project").join(&name), "one request").unwrap();
        let pending = operator_call(&f, 0, REQUEST_METHOD, operator_input(&f, &name))
            .await
            .unwrap();
        let reference = json!({"request_id":pending.request_id});
        assert_eq!(
            operator_call(&f, 0, CANCEL_METHOD, reference.clone())
                .await
                .unwrap()
                .state,
            State::Cancelled
        );
        last = Some(reference);
    }
    assert_eq!(
        f.broker
            .prepare(&f.contexts[0], f.input())
            .await
            .unwrap_err(),
        Error::Busy
    );
    f.clock.0.store(600_001, Ordering::Release);
    f.broker.sweep().unwrap();
    assert_eq!(
        operator_call(&f, 0, STATUS_METHOD, last.unwrap())
            .await
            .unwrap_err()
            .code,
        "task_not_found"
    );
    assert_eq!(
        f.broker
            .prepare(&f.contexts[0], f.input())
            .await
            .unwrap()
            .state(),
        TaskState::Ready
    );
    f.close().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn invalid_executable_search_budget_is_unavailable_without_file_or_record() {
    let f = Fixture::new().await;
    let broker = Broker::new(
        f.source.clone(),
        f.clients.clone(),
        f.clock.clone(),
        f.files.clone(),
        OsString::from("x".repeat(limits::PATH_BYTES + 1)),
    )
    .unwrap();
    let request = sodashitsu_extension_host::request::parse_request(
        &json!({"id":1,"method":"task.kinds","params":f.input().target()}).to_string(),
    )
    .unwrap();
    assert_eq!(
        broker
            .handle(&f.contexts[0], &request)
            .await
            .unwrap_err()
            .code,
        "task_unavailable"
    );
    assert!(broker.records.lock().unwrap().values.is_empty());
    broker.shutdown().await.unwrap();
    drop(broker);
    f.close().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn cancelled_prepare_cannot_become_ready_after_owned_job_settles() {
    let f = Fixture::new().await;
    let gate = f.gate();
    let broker = f.broker.clone();
    let context = f.contexts[0].clone();
    let input = f.input();
    let job = tokio::spawn(async move { broker.prepare(&context, input).await });
    wait(|| gate.entered.load(Ordering::Acquire) == 1).await;
    let id = *f
        .broker
        .records
        .lock()
        .unwrap()
        .values
        .keys()
        .next()
        .unwrap();
    let accepted = f.broker.cancel(&f.contexts[0], id).unwrap().state() == TaskState::Cancelled;
    gate.release.send_replace(true);
    let cancelled = job
        .await
        .unwrap()
        .is_ok_and(|status| status.state() == TaskState::Cancelled);
    let payload_absent = f.broker.records.lock().unwrap().values[&id]
        .prepared
        .is_none();
    f.close().await;
    assert!(accepted && cancelled && payload_absent);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn normal_source_publication_race_is_busy_not_missing_task() {
    let f = Fixture::new().await;
    let ready = f.broker.prepare(&f.contexts[0], f.input()).await.unwrap();
    let (entered, wait_entered) = oneshot::channel();
    let (release, wait_release) = std::sync::mpsc::channel();
    let broker = f.broker.clone();
    let context = f.contexts[0].clone();
    let id = ready.task_id().as_uuid();
    let status = tokio::task::spawn_blocking(move || {
        *broker.guard_pause.lock().unwrap() = Some(GuardPause {
            thread: std::thread::current().id(),
            entered,
            release: wait_release,
        });
        broker.status(&context, id)
    });
    wait_entered.await.unwrap();
    let current = f.source.current().unwrap();
    let change = current
        .plan_task_pane(
            sodashitsu_domain::TaskPane {
                workspace_id: f.workspace,
                tab_id: f.tab,
                pane_id: f.pane,
                project_dir: f.path.join("project").to_str().unwrap().into(),
            },
            3,
        )
        .unwrap();
    f.source
        .publish_fixture(&current, Arc::new(change.document), &f.clients)
        .unwrap();
    release.send(()).unwrap();
    let busy = matches!(status.await.unwrap(), Err(Error::Busy));
    let recovered = f.broker.status(&f.contexts[0], id).unwrap().state() == TaskState::Ready;
    f.close().await;
    assert!(busy && recovered);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn sweep_defers_transient_publication_without_recording_stale_intent() {
    let f = Fixture::new().await;
    let ready = f.broker.prepare(&f.contexts[0], f.input()).await.unwrap();
    let (entered, wait_entered) = oneshot::channel();
    let (release, wait_release) = std::sync::mpsc::channel();
    let broker = f.broker.clone();
    let id = ready.task_id().as_uuid();
    let status = tokio::task::spawn_blocking(move || {
        *broker.guard_pause.lock().unwrap() = Some(GuardPause {
            thread: std::thread::current().id(),
            entered,
            release: wait_release,
        });
        broker.sweep()
    });
    wait_entered.await.unwrap();
    let current = f.source.current().unwrap();
    let change = current
        .plan_task_pane(
            sodashitsu_domain::TaskPane {
                workspace_id: f.workspace,
                tab_id: f.tab,
                pane_id: f.pane,
                project_dir: f.path.join("project").to_str().unwrap().into(),
            },
            3,
        )
        .unwrap();
    f.source
        .publish_fixture(&current, Arc::new(change.document), &f.clients)
        .unwrap();
    release.send(()).unwrap();
    status.await.unwrap().unwrap();
    let recovered = f.broker.status(&f.contexts[0], id).unwrap();
    let intent = f
        .broker
        .records
        .lock()
        .unwrap()
        .values
        .get(&id)
        .unwrap()
        .cancel_reason;
    f.close().await;
    assert_eq!(recovered.state(), TaskState::Ready);
    assert!(intent.is_none());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn extension_operator_finishes_preparation_when_the_source_is_publishing() {
    use sodashitsu_tasks::extension_operator::{Failure, REQUEST_METHOD, STATUS_METHOD, State};

    let f = Fixture::new().await;
    let gate = Gate::new();
    *f.broker.prepared_gate.lock().unwrap() = Some(gate.clone());
    let mut jobs = Vec::new();
    for name in ["busy-one.md", "busy-two.md"] {
        fs::write(f.path.join("project").join(name), "hold local preparation").unwrap();
        let input = Prepare::new(
            f.input().target(),
            Kind::Codex,
            sodashitsu_tasks::RelativePath::parse(name).unwrap(),
        );
        let broker = f.broker.clone();
        let context = f.contexts[0].clone();
        jobs.push(tokio::spawn(async move {
            broker.prepare(&context, input).await
        }));
    }
    wait(|| gate.entered.load(Ordering::Acquire) == 2).await;
    let input = operator_input(&f, "task.md");
    let broker = f.broker.clone();
    let context = f.contexts[0].clone();
    let call = tokio::spawn(async move {
        let request = sodashitsu_extension_host::request::parse_request(
            &json!({"id":1,"method":REQUEST_METHOD,"params":input}).to_string(),
        )
        .unwrap();
        broker.handle(&context, &request).await
    });
    wait(|| f.broker.records.lock().unwrap().operators.len() == 1).await;
    let id = *f
        .broker
        .records
        .lock()
        .unwrap()
        .operators
        .keys()
        .next()
        .unwrap();
    let publishing = f.source.block_publication_for_test();
    gate.release.send_replace(true);
    assert_eq!(call.await.unwrap().unwrap_err().code, "task_busy");
    drop(publishing);
    for job in jobs {
        let _ = job.await.unwrap();
    }
    let result = operator_call(&f, 0, STATUS_METHOD, json!({"request_id":id}))
        .await
        .unwrap();
    f.close().await;
    assert_eq!(result.state, State::Failed(Failure::Unavailable));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn extension_operator_reuses_the_cancelled_request_in_either_uuid_order() {
    use sodashitsu_tasks::extension_operator::{CANCEL_METHOD, REQUEST_METHOD, State};

    let f = Fixture::new().await;
    let old_input = operator_input(&f, "task.md");
    let old = operator_call(&f, 0, REQUEST_METHOD, old_input.clone())
        .await
        .unwrap();
    let cancelled = operator_call(&f, 0, CANCEL_METHOD, json!({"request_id":old.request_id}))
        .await
        .unwrap();
    assert_eq!(cancelled.state, State::Cancelled);
    fs::write(f.path.join("project/next.md"), "new work").unwrap();
    let new = operator_call(&f, 0, REQUEST_METHOD, operator_input(&f, "next.md"))
        .await
        .unwrap();
    assert_eq!(new.state, State::Pending);
    let low = Id::parse("00000000-0000-4000-8000-000000000001").unwrap();
    let high = Id::parse("ffffffff-ffff-4fff-8fff-ffffffffffff").unwrap();
    let mut prior = [old.request_id, new.request_id];
    for order in [[low, high], [high, low]] {
        {
            let mut records = f.broker.records.lock().unwrap();
            let old = records.operators.remove(&prior[0]).unwrap();
            let new = records.operators.remove(&prior[1]).unwrap();
            for (id, mut record) in order.into_iter().zip([old, new]) {
                record.set_id_for_test(id);
                records.operators.insert(id, record);
            }
        }
        let result = operator_call(&f, 0, REQUEST_METHOD, old_input.clone()).await;
        assert!(result.is_ok(), "expected exact retry for order {order:?}");
        let result = result.unwrap();
        assert_eq!(result.request_id, order[0]);
        assert_eq!(result.state, State::Cancelled);
        prior = order;
    }
    f.close().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn extension_operator_project_reads_do_not_exhaust_auth_storage() {
    use crate::auth::{AuthService, Command, Reply};
    use crate::runtime::auth_command;
    use sodashitsu_tasks::extension_operator::{Failure, REQUEST_METHOD, STATUS_METHOD, State};

    let f = Fixture::new().await;
    let pending = operator_call(&f, 0, REQUEST_METHOD, operator_input(&f, "task.md"))
        .await
        .unwrap();
    assert_eq!(pending.state, State::Pending);
    let auth = AuthService::start(
        f.files.clone(),
        crate::auth::Options::default(),
        f.clients.clone(),
    )
    .unwrap();
    auth_command(&auth, Command::Initialize).await.unwrap();
    let Reply::TokenIssue {
        token: Some(token), ..
    } = auth_command(&auth, Command::EnsureToken).await.unwrap()
    else {
        panic!("auth token");
    };
    let mut readers = Vec::new();
    for _ in 0..2 {
        let (entered, ready) = oneshot::channel();
        let (release, gate) = std::sync::mpsc::channel();
        let broker = f.broker.clone();
        let reader = tokio::spawn(async move {
            broker
                .operator_io(move |_| {
                    entered.send(()).unwrap();
                    gate.recv_timeout(Duration::from_secs(4)).unwrap();
                    Ok(())
                })
                .await
        });
        tokio::time::timeout(Duration::from_secs(2), ready)
            .await
            .unwrap()
            .unwrap();
        readers.push((reader, release));
    }
    readers[0].0.abort();
    let third = f.broker.operator_io(|_| Ok(())).await;
    let status = operator_call(
        &f,
        0,
        STATUS_METHOD,
        json!({"request_id":pending.request_id}),
    )
    .await;
    let instruction_retained = f.broker.records.lock().unwrap().operators[&pending.request_id]
        .body_for_test()
        .is_some();
    let login = auth_command(&auth, Command::Login { token }).await;
    let server_healthy = f.clients.status() == Status::Running;

    let broker = f.broker.clone();
    let shutdown = tokio::spawn(async move { broker.shutdown().await });
    wait(|| f.broker.records.lock().unwrap().closed).await;
    let waits_for_workers = !shutdown.is_finished();
    for (reader, release) in readers {
        release.send(()).unwrap();
        let _ = reader.await;
    }
    assert!(shutdown.await.unwrap().is_ok());
    let auth_cleanup = crate::runtime::finish_auth(&auth, &f.files).await;
    drop(auth);
    f.close().await;
    assert!(
        matches!(
            login,
            Ok(Reply::Login {
                session_id: Some(_)
            })
        ),
        "auth storage was exhausted: {login:?}"
    );
    assert!(server_healthy);
    assert!(matches!(third, Err(Failure::Unavailable)));
    assert_eq!(status.unwrap_err().code, "task_unavailable");
    assert!(instruction_retained);
    assert!(waits_for_workers);
    assert!(auth_cleanup.is_ok());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn extension_operator_never_revives_after_losing_access_to_a_project() {
    use sodashitsu_tasks::extension_operator::{Failure, REQUEST_METHOD, STATUS_METHOD, State};

    enum Replacement {
        File,
        LinkLoop,
        UnreadableDirectory,
    }

    let f = Fixture::new().await;
    let root = f.path.join("project");
    let saved = f.path.join("saved-project");
    for (name, replacement) in [
        ("regular-file.md", Replacement::File),
        ("link-loop.md", Replacement::LinkLoop),
        ("unreadable-directory.md", Replacement::UnreadableDirectory),
    ] {
        if matches!(replacement, Replacement::UnreadableDirectory)
            && nix::unistd::geteuid().is_root()
        {
            continue;
        }
        fs::write(root.join(name), "instruction").unwrap();
        let pending = operator_call(&f, 0, REQUEST_METHOD, operator_input(&f, name))
            .await
            .unwrap();
        assert_eq!(pending.state, State::Pending);
        let query = json!({"request_id":pending.request_id});
        fs::rename(&root, &saved).unwrap();
        match replacement {
            Replacement::File => fs::write(&root, "project is now a regular file").unwrap(),
            Replacement::LinkLoop => std::os::unix::fs::symlink(&root, &root).unwrap(),
            Replacement::UnreadableDirectory => {
                fs::create_dir(&root).unwrap();
                fs::set_permissions(&root, fs::Permissions::from_mode(0o000)).unwrap();
                assert_eq!(
                    fs::read_dir(&root).err().unwrap().kind(),
                    std::io::ErrorKind::PermissionDenied
                );
            }
        }
        let during = operator_call(&f, 0, STATUS_METHOD, query.clone()).await;
        match replacement {
            Replacement::File | Replacement::LinkLoop => fs::remove_file(&root).unwrap(),
            Replacement::UnreadableDirectory => fs::remove_dir(&root).unwrap(),
        }
        fs::rename(&saved, &root).unwrap();
        let restored = operator_call(&f, 0, STATUS_METHOD, query).await.unwrap();
        assert_eq!(restored.state, State::Failed(Failure::Changed), "{name}");
        assert_eq!(during.unwrap().state, restored.state);
        assert!(
            f.broker.records.lock().unwrap().operators[&pending.request_id]
                .body_for_test()
                .is_none()
        );
    }
    f.close().await;
}

#[tokio::test]
async fn extension_operator_returns_timeout_with_the_worker_still_in_flight() {
    use sodashitsu_tasks::extension_operator::Failure;

    let f = Fixture::new().await;
    let (entered, ready) = oneshot::channel();
    let (release, gate) = std::sync::mpsc::channel();
    let broker = f.broker.clone();
    let mut read = tokio::spawn(async move {
        broker
            .operator_io(move |_| {
                entered.send(()).unwrap();
                gate.recv_timeout(Duration::from_secs(10)).unwrap();
                Ok(())
            })
            .await
    });
    tokio::time::timeout(Duration::from_secs(2), ready)
        .await
        .unwrap()
        .unwrap();
    tokio::time::pause();
    tokio::time::advance(Duration::from_millis(limits::IO_TIMEOUT_MS + 1)).await;
    tokio::time::resume();
    let before_release = tokio::time::timeout(Duration::from_millis(100), &mut read).await;

    let broker = f.broker.clone();
    let shutdown = tokio::spawn(async move { broker.shutdown().await });
    wait(|| f.broker.records.lock().unwrap().closed).await;
    let waits_for_worker = !shutdown.is_finished();
    release.send(()).unwrap();
    if before_release.is_err() {
        let _ = read.await;
    }
    assert!(shutdown.await.unwrap().is_ok());
    f.close().await;
    assert!(
        matches!(before_release, Ok(Ok(Err(Failure::Timeout)))),
        "deadline waited for worker: {before_release:?}"
    );
    assert!(waits_for_worker);
}
