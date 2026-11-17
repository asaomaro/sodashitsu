use super::*;
use crate::{
    auth::{Command, Options, Reply as AuthReply},
    runtime::{auth_command, finish_auth},
};
use sodashitsu_domain::{SessionDocument, Snapshot, Workspace};
use sodashitsu_extension_host::controller::{Controller, Options as ControllerOptions};
use std::{
    fs,
    os::unix::fs::DirBuilderExt,
    path::PathBuf,
    sync::atomic::{AtomicBool, AtomicU64, Ordering},
};
pub(super) struct Gate {
    started: AtomicBool,
    entered: tokio::sync::Notify,
    cancelled: AtomicBool,
    cancellation: tokio::sync::Notify,
    panic_after: AtomicBool,
    release: Mutex<Option<std::sync::mpsc::Receiver<()>>>,
}
impl Gate {
    fn new() -> (Arc<Self>, std::sync::mpsc::Sender<()>) {
        let (send, receive) = std::sync::mpsc::channel();
        (
            Arc::new(Self {
                started: AtomicBool::new(false),
                entered: tokio::sync::Notify::new(),
                cancelled: AtomicBool::new(false),
                cancellation: tokio::sync::Notify::new(),
                panic_after: AtomicBool::new(false),
                release: Mutex::new(Some(receive)),
            }),
            send,
        )
    }
    pub(super) fn enter(&self, context: &sodashitsu_persist::operation::Context) {
        self.started.store(true, Ordering::Release);
        self.entered.notify_one();
        let release = self.release.lock().unwrap().take().unwrap();
        loop {
            if context.ensure_live().is_err() {
                self.cancelled.store(true, Ordering::Release);
                self.cancellation.notify_one();
            }
            match release.recv_timeout(Duration::from_millis(1)) {
                Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {}
                _ => break,
            }
        }
        assert!(
            !self.panic_after.load(Ordering::Acquire),
            "fixture worker panic"
        );
    }
    async fn wait_cancelled(&self) {
        while !self.cancelled.load(Ordering::Acquire) {
            self.cancellation.notified().await;
        }
    }
    async fn wait(&self) {
        while !self.started.load(Ordering::Acquire) {
            self.entered.notified().await;
        }
    }
}
struct Time(AtomicU64);
impl Clock for Time {
    fn monotonic_ms(&self) -> u64 {
        self.0.load(Ordering::Acquire)
    }
    fn utc_ms(&self) -> u64 {
        1_700_000_000_000 + self.monotonic_ms()
    }
}
struct Fixture {
    broker: Arc<Broker>,
    auth: AuthService,
    files: Arc<StateFiles>,
    clients: Arc<Clients>,
    source: Source,
    controller: Controller,
    clock: Arc<Time>,
    secret: Secret,
    token: Secret,
    workspace: Id,
    workspaces: Vec<Id>,
    path: PathBuf,
    project: PathBuf,
}
impl Fixture {
    async fn new() -> Self {
        let path = std::env::temp_dir().join(format!(
            "soda-files-broker-{}",
            sodashitsu_domain::new_id().unwrap()
        ));
        fs::DirBuilder::new().mode(0o700).create(&path).unwrap();
        let project = path.join("project");
        fs::create_dir(&project).unwrap();
        fs::write(project.join("a.txt"), "first\n日本語\n").unwrap();
        let clients = Clients::new();
        let (files, _) = StateFiles::open(path.join("state"), clients.clone())
            .await
            .unwrap();
        let auth = AuthService::start(files.clone(), Options::default(), clients.clone()).unwrap();
        auth_command(&auth, Command::Initialize).await.unwrap();
        let AuthReply::TokenIssue {
            token: Some(token), ..
        } = auth_command(&auth, Command::EnsureToken).await.unwrap()
        else {
            panic!("token")
        };
        let AuthReply::Login {
            session_id: Some(secret),
        } = auth_command(
            &auth,
            Command::Login {
                token: token.clone(),
            },
        )
        .await
        .unwrap()
        else {
            panic!("login")
        };
        let mut snapshot = Snapshot::empty(0);
        for _ in 0..9 {
            let mut w =
                Workspace::single(project.to_str().unwrap().into(), "/bin/sh".into()).unwrap();
            w.project_dir = Some(project.to_str().unwrap().into());
            snapshot.workspaces.push(w);
        }
        let workspaces: Vec<_> = snapshot
            .workspaces
            .iter()
            .map(|w| Id::parse(&w.id.to_string()).unwrap())
            .collect();
        let workspace = workspaces[0];
        let source = Source::new(Arc::new(SessionDocument::new(snapshot).unwrap()));
        let controller = Controller::new(ControllerOptions::new(
            path.clone(),
            path.clone(),
            path.clone(),
        ))
        .unwrap();
        source.bind_scope(controller.link()).unwrap();
        let clock = Arc::new(Time(AtomicU64::new(0)));
        let broker = Broker::new(
            auth.clone(),
            source.clone(),
            clients.clone(),
            files.clone(),
            clock.clone(),
        )
        .unwrap();
        Self {
            broker,
            auth,
            files,
            clients,
            source,
            controller,
            clock,
            secret,
            token,
            workspace,
            workspaces,
            path,
            project,
        }
    }
    fn caller(&self) -> CallerGrant {
        self.broker.caller(self.secret.clone()).unwrap()
    }
    async fn another(&self) -> CallerGrant {
        let AuthReply::Login {
            session_id: Some(secret),
        } = auth_command(
            &self.auth,
            Command::Login {
                token: self.token.clone(),
            },
        )
        .await
        .unwrap()
        else {
            panic!("login")
        };
        self.broker.caller(secret).unwrap()
    }
    async fn scope(&self) -> ScopeReply {
        self.broker
            .scope(self.caller(), ScopeRequest::new(self.workspace).unwrap())
            .await
            .unwrap()
    }
    fn list_request(scope: Id) -> ListRequest {
        ListRequest::new(scope, core::RelativePath::parse("").unwrap()).unwrap()
    }
    fn read_request(scope: Id) -> ReadRequest {
        ReadRequest::new(scope, core::FilePath::parse("a.txt").unwrap()).unwrap()
    }
    fn edit(&self, edit: impl FnOnce(&mut Snapshot)) {
        let before = self.source.current().unwrap();
        let mut next = before.snapshot().clone();
        next.saved_ms += 1;
        edit(&mut next);
        self.source
            .publish_fixture(
                &before,
                Arc::new(SessionDocument::new(next).unwrap()),
                &self.clients,
            )
            .unwrap();
    }
    async fn finish(self) {
        self.broker.shutdown().await.unwrap();
        self.controller.stop_now();
        finish_auth(&self.auth, &self.files).await.unwrap();
        let path = self.path.clone();
        drop(self);
        fs::remove_dir_all(path).unwrap();
    }
}
#[tokio::test]
async fn actual_session_scope_list_read_search_and_idle_document_status() {
    let f = Fixture::new().await;
    let scope = f.scope().await;
    assert_eq!(*scope.workspace_id(), f.workspace);
    assert_eq!(scope.project_dir().as_str(), f.project.to_str().unwrap());
    let list = f
        .broker
        .list(f.caller(), Fixture::list_request(*scope.scope_id()))
        .await
        .unwrap();
    assert_eq!(list.entries().len(), 1);
    assert_eq!(list.entries()[0].name().as_str(), "a.txt");
    let read = f
        .broker
        .read(f.caller(), Fixture::read_request(*scope.scope_id()))
        .await
        .unwrap();
    assert_eq!(read.text().as_str(), "first\n日本語\n");
    assert_eq!(
        read.version(),
        &core::Version::of(read.text().as_str().as_bytes())
    );
    let query = SearchRequest::new(
        *scope.scope_id(),
        core::RelativePath::parse("").unwrap(),
        core::Query::parse("日本語").unwrap(),
        core::SearchMode::Text,
        true,
    )
    .unwrap();
    let found = f.broker.search(f.caller(), query).await.unwrap();
    assert_eq!(found.matches().len(), 1);
    assert_eq!(*found.matches()[0].line(), Some(2));
    let status = f
        .broker
        .status(
            &f.caller(),
            StatusRequest::new(*read.document_id()).unwrap(),
        )
        .unwrap();
    assert_eq!(*status.state(), core::State::Idle);
    assert_eq!(*status.effect(), core::Effect::None);
    f.finish().await;
}
#[tokio::test]
async fn same_scope_identity_is_reused_without_extending_its_expiry() {
    let f = Fixture::new().await;
    let first = f.scope().await;
    f.clock.0.fetch_add(1000, Ordering::AcqRel);
    let second = f.scope().await;
    assert_eq!(first.scope_id(), second.scope_id());
    assert_eq!(first.expires_at(), second.expires_at());
    assert_eq!(f.broker.records.lock().unwrap().scopes.len(), 1);
    f.finish().await;
}
#[tokio::test]
async fn scopes_and_documents_belong_to_the_actual_session_owner() {
    let f = Fixture::new().await;
    let scope = f.scope().await;
    let read = f
        .broker
        .read(f.caller(), Fixture::read_request(*scope.scope_id()))
        .await
        .unwrap();
    let other = f.another().await;
    assert!(matches!(
        f.broker
            .list(other.clone(), Fixture::list_request(*scope.scope_id()))
            .await,
        Err(Failure::NotFound)
    ));
    assert!(matches!(
        f.broker
            .status(&other, StatusRequest::new(*read.document_id()).unwrap()),
        Err(Failure::NotFound)
    ));
    assert!(matches!(
        f.broker.caller(f.token.clone()),
        Err(Failure::Unauthorized)
    ));
    drop(other);
    f.finish().await;
}
#[tokio::test]
async fn a_real_session_from_another_native_runtime_is_not_this_brokers_caller() {
    let f = Fixture::new().await;
    let other = Fixture::new().await;
    assert!(matches!(
        f.broker
            .scope(other.caller(), ScopeRequest::new(f.workspace).unwrap())
            .await,
        Err(Failure::Unauthorized)
    ));
    other.finish().await;
    f.finish().await;
}
#[tokio::test]
async fn project_unset_aba_and_late_read_cannot_publish_a_ticket_for_old_scope() {
    let f = Fixture::new().await;
    let scope = f.scope().await;
    let (gate, release) = Gate::new();
    *f.broker.gate.lock().unwrap() = Some(gate.clone());
    let b = f.broker.clone();
    let caller = f.caller();
    let request = Fixture::read_request(*scope.scope_id());
    let waiting = tokio::spawn(async move { b.read(caller, request).await });
    gate.wait().await;
    f.edit(|s| s.workspaces[0].project_dir = None);
    f.edit(|s| s.workspaces[0].project_dir = Some(f.project.to_str().unwrap().into()));
    release.send(()).unwrap();
    assert!(matches!(
        waiting.await.unwrap(),
        Err(Failure::Stale | Failure::Cancelled)
    ));
    assert!(f.broker.records.lock().unwrap().documents.is_empty());
    assert!(matches!(
        f.broker
            .list(f.caller(), Fixture::list_request(*scope.scope_id()))
            .await,
        Err(Failure::Stale)
    ));
    let next = f.scope().await;
    assert_ne!(scope.scope_id(), next.scope_id());
    f.finish().await;
}
#[tokio::test]
async fn unconfigured_project_and_unknown_workspace_never_start_io() {
    let f = Fixture::new().await;
    f.edit(|s| s.workspaces[0].project_dir = None);
    let (gate, _release) = Gate::new();
    *f.broker.gate.lock().unwrap() = Some(gate.clone());
    assert!(matches!(
        f.broker
            .scope(f.caller(), ScopeRequest::new(f.workspace).unwrap())
            .await,
        Err(Failure::Stale)
    ));
    let missing = Id::parse(&sodashitsu_domain::new_id().unwrap().to_string()).unwrap();
    assert!(matches!(
        f.broker
            .scope(f.caller(), ScopeRequest::new(missing).unwrap())
            .await,
        Err(Failure::NotFound)
    ));
    assert!(!gate.started.load(Ordering::Acquire));
    f.finish().await;
}
#[tokio::test]
async fn transient_publication_busy_and_unrelated_focus_do_not_invalidate_scope() {
    let f = Fixture::new().await;
    let scope = f.scope().await;
    let fence = f.source.block_publication_for_test();
    assert!(matches!(
        f.broker
            .list(f.caller(), Fixture::list_request(*scope.scope_id()))
            .await,
        Err(Failure::Busy)
    ));
    drop(fence);
    f.edit(|s| {
        s.workspaces[0].label = "renamed".into();
        s.workspaces[1].project_dir = None;
    });
    let value = f
        .broker
        .list(f.caller(), Fixture::list_request(*scope.scope_id()))
        .await
        .unwrap();
    assert_eq!(value.entries().len(), 1);
    assert_eq!(f.scope().await.scope_id(), scope.scope_id());
    f.finish().await;
}
#[tokio::test]
async fn physical_project_replacement_needs_a_new_scope_identity() {
    let f = Fixture::new().await;
    let first = f.scope().await;
    fs::rename(&f.project, f.path.join("old-project")).unwrap();
    fs::create_dir(&f.project).unwrap();
    fs::write(f.project.join("a.txt"), b"other").unwrap();
    assert!(matches!(
        f.broker
            .read(f.caller(), Fixture::read_request(*first.scope_id()))
            .await,
        Err(Failure::Changed)
    ));
    let next = f.scope().await;
    assert_ne!(first.scope_id(), next.scope_id());
    let value = f
        .broker
        .read(f.caller(), Fixture::read_request(*next.scope_id()))
        .await
        .unwrap();
    assert_eq!(value.text().as_str(), "other");
    f.finish().await;
}
#[tokio::test]
async fn document_quota_and_expiry_are_finite_without_lookup_or_rebinding_extension() {
    let f = Fixture::new().await;
    let scope = f.scope().await;
    let mut first = None;
    for _ in 0..limits::DOCUMENTS_PER_SESSION {
        let read = f
            .broker
            .read(f.caller(), Fixture::read_request(*scope.scope_id()))
            .await
            .unwrap();
        first.get_or_insert(*read.document_id());
    }
    assert!(matches!(
        f.broker
            .read(f.caller(), Fixture::read_request(*scope.scope_id()))
            .await,
        Err(Failure::Busy)
    ));
    f.clock.0.fetch_add(limits::TTL_MS + 1, Ordering::AcqRel);
    assert!(matches!(
        f.broker
            .status(&f.caller(), StatusRequest::new(first.unwrap()).unwrap()),
        Err(Failure::NotFound)
    ));
    assert!(matches!(
        f.broker
            .list(f.caller(), Fixture::list_request(*scope.scope_id()))
            .await,
        Err(Failure::NotFound)
    ));
    let next = f.scope().await;
    assert_ne!(scope.scope_id(), next.scope_id());
    assert!(
        f.broker
            .read(f.caller(), Fixture::read_request(*next.scope_id()))
            .await
            .is_ok()
    );
    f.finish().await;
}
#[tokio::test]
async fn scope_quotas_apply_per_session_and_globally() {
    let f = Fixture::new().await;
    for index in 0..limits::SCOPES_PER_SESSION {
        f.broker
            .scope(f.caller(), ScopeRequest::new(f.workspaces[index]).unwrap())
            .await
            .unwrap();
    }
    assert!(matches!(
        f.broker
            .scope(f.caller(), ScopeRequest::new(f.workspaces[8]).unwrap())
            .await,
        Err(Failure::Busy)
    ));
    let mut owners = Vec::new();
    for _ in 1..8 {
        owners.push(f.another().await);
    }
    for owner in &owners {
        for index in 0..8 {
            f.broker
                .scope(
                    owner.clone(),
                    ScopeRequest::new(f.workspaces[index]).unwrap(),
                )
                .await
                .unwrap();
        }
    }
    assert_eq!(
        f.broker.records.lock().unwrap().scopes.len(),
        limits::SCOPES
    );
    let ninth = f.another().await;
    assert!(matches!(
        f.broker
            .scope(ninth.clone(), ScopeRequest::new(f.workspace).unwrap())
            .await,
        Err(Failure::Busy)
    ));
    drop(ninth);
    drop(owners);
    f.finish().await;
}
#[tokio::test]
async fn global_document_quota_cannot_be_bypassed_with_more_sessions() {
    let f = Fixture::new().await;
    for _ in 0..4 {
        let owner = f.another().await;
        let scope = f
            .broker
            .scope(owner.clone(), ScopeRequest::new(f.workspace).unwrap())
            .await
            .unwrap();
        for _ in 0..limits::DOCUMENTS_PER_SESSION {
            f.broker
                .read(owner.clone(), Fixture::read_request(*scope.scope_id()))
                .await
                .unwrap();
        }
    }
    assert_eq!(
        f.broker.records.lock().unwrap().documents.len(),
        limits::DOCUMENTS
    );
    let scope = f.scope().await;
    assert!(matches!(
        f.broker
            .read(f.caller(), Fixture::read_request(*scope.scope_id()))
            .await,
        Err(Failure::Busy)
    ));
    assert_eq!(
        f.broker.records.lock().unwrap().documents.len(),
        limits::DOCUMENTS
    );
    f.finish().await;
}
#[tokio::test]
async fn abandoned_read_waiter_keeps_worker_owned_without_publishing_ticket() {
    let f = Fixture::new().await;
    let scope = *f.scope().await.scope_id();
    let baseline_leases = Arc::strong_count(&f.files);
    let (gate, release) = Gate::new();
    *f.broker.gate.lock().unwrap() = Some(gate.clone());
    let b = f.broker.clone();
    let caller = f.caller();
    let waiting = tokio::spawn(async move { b.read(caller, Fixture::read_request(scope)).await });
    gate.wait().await;
    waiting.abort();
    assert!(waiting.await.unwrap_err().is_cancelled());
    // Blocking closure owns its own namespace lease until actual settlement.
    assert_eq!(Arc::strong_count(&f.files), baseline_leases + 1);
    release.send(()).unwrap();
    f.broker.shutdown().await.unwrap();
    assert!(f.broker.records.lock().unwrap().documents.is_empty());
    f.finish().await;
}
#[tokio::test]
async fn queue_and_actual_io_are_bounded_and_overload_does_not_create_documents() {
    let f = Fixture::new().await;
    let scope = *f.scope().await.scope_id();
    let mut tasks = Vec::new();
    let mut releases = Vec::new();
    for _ in 0..limits::IO_ACTIVE {
        let (gate, release) = Gate::new();
        *f.broker.gate.lock().unwrap() = Some(gate.clone());
        let b = f.broker.clone();
        let caller = f.caller();
        tasks.push(tokio::spawn(async move {
            b.list(caller, Fixture::list_request(scope)).await
        }));
        gate.wait().await;
        releases.push(release);
    }
    for _ in 0..limits::IO_QUEUE {
        let b = f.broker.clone();
        let caller = f.caller();
        tasks.push(tokio::spawn(async move {
            b.list(caller, Fixture::list_request(scope)).await
        }));
    }
    tokio::time::timeout(Duration::from_secs(2), async {
        while f.broker.queue.available_permits() != 0 {
            tokio::task::yield_now().await;
        }
    })
    .await
    .unwrap();
    assert!(matches!(
        f.broker
            .read(f.caller(), Fixture::read_request(scope))
            .await,
        Err(Failure::Busy)
    ));
    assert!(f.broker.records.lock().unwrap().documents.is_empty());
    for release in releases {
        release.send(()).unwrap();
    }
    for task in tasks {
        assert!(task.await.unwrap().is_ok());
    }
    f.finish().await;
}
#[tokio::test]
async fn lost_waiter_timeout_and_cancelled_shutdown_wait_keep_actual_work_owned() {
    let f = Fixture::new().await;
    let scope = *f.scope().await.scope_id();
    let (gate, release) = Gate::new();
    *f.broker.gate.lock().unwrap() = Some(gate.clone());
    let b = f.broker.clone();
    let caller = f.caller();
    let waiting = tokio::spawn(async move { b.read(caller, Fixture::read_request(scope)).await });
    gate.wait().await;
    tokio::time::pause();
    tokio::time::advance(Duration::from_millis(limits::READ_TIMEOUT_MS + 1)).await;
    assert!(matches!(waiting.await.unwrap(), Err(Failure::Timeout)));
    let stopping = f.broker.clone();
    let stop_waiter = tokio::spawn(async move {
        tokio::time::timeout(Duration::from_millis(1), stopping.shutdown()).await
    });
    while !f.broker.records.lock().unwrap().closed {
        tokio::task::yield_now().await;
    }
    tokio::time::advance(Duration::from_millis(2)).await;
    assert!(stop_waiter.await.unwrap().is_err());
    assert!(f.broker.records.lock().unwrap().closed);
    tokio::time::resume();
    release.send(()).unwrap();
    f.broker.shutdown().await.unwrap();
    f.broker.shutdown().await.unwrap();
    assert!(f.broker.records.lock().unwrap().documents.is_empty());
    f.finish().await;
}
#[tokio::test]
async fn actual_logout_during_blocking_read_never_publishes_private_data_or_ticket() {
    let f = Fixture::new().await;
    let scope = *f.scope().await.scope_id();
    let (gate, release) = Gate::new();
    *f.broker.gate.lock().unwrap() = Some(gate.clone());
    let b = f.broker.clone();
    let caller = f.caller();
    let waiting = tokio::spawn(async move { b.read(caller, Fixture::read_request(scope)).await });
    gate.wait().await;
    auth_command(
        &f.auth,
        Command::Logout {
            session_id: f.secret.clone(),
        },
    )
    .await
    .unwrap();
    tokio::time::timeout(Duration::from_secs(1), gate.wait_cancelled())
        .await
        .unwrap();
    release.send(()).unwrap();
    assert!(matches!(waiting.await.unwrap(), Err(Failure::Cancelled)));
    assert!(f.broker.records.lock().unwrap().documents.is_empty());
    f.finish().await;
}

mod inspection;
mod writes;

impl Broker {
    pub(in crate::runtime) fn pause_committed_for_test(
        &self,
    ) -> (
        impl std::future::Future<Output = ()> + Send + 'static,
        std::sync::mpsc::Sender<()>,
    ) {
        let (gate, release) = Gate::new();
        *self.after_current.lock().unwrap() = Some(gate.clone());
        (async move { gate.wait().await }, release)
    }
}
