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
    pub(super) fn new() -> (Arc<Self>, std::sync::mpsc::Sender<()>) {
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
    pub fn enter(&self, ctx: &sodashitsu_persist::operation::Context) {
        self.started.store(true, Ordering::Release);
        self.entered.notify_one();
        let receive = self.release.lock().unwrap().take().unwrap();
        loop {
            if ctx.ensure_live().is_err() {
                self.cancelled.store(true, Ordering::Release);
                self.cancellation.notify_one();
            }
            match receive.recv_timeout(Duration::from_millis(1)) {
                Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {}
                _ => break,
            }
        }
        assert!(
            !self.panic_after.load(Ordering::Acquire),
            "private fixture worker panic"
        );
    }
    pub(super) async fn wait(&self) {
        while !self.started.load(Ordering::Acquire) {
            self.entered.notified().await;
        }
    }
    async fn wait_cancelled(&self) {
        while !self.cancelled.load(Ordering::Acquire) {
            self.cancellation.notified().await;
        }
    }
}
struct Time(AtomicU64);
pub(super) struct AfterIo {
    entered: tokio::sync::Notify,
    started: AtomicBool,
    release: Mutex<Option<oneshot::Receiver<()>>>,
}
impl AfterIo {
    fn new() -> (Arc<Self>, oneshot::Sender<()>) {
        let (send, receive) = oneshot::channel();
        (
            Arc::new(Self {
                entered: tokio::sync::Notify::new(),
                started: AtomicBool::new(false),
                release: Mutex::new(Some(receive)),
            }),
            send,
        )
    }
    pub async fn enter(&self) {
        self.started.store(true, Ordering::Release);
        self.entered.notify_one();
        let receive = self.release.lock().unwrap().take().unwrap();
        let _ = receive.await;
    }
    async fn wait(&self) {
        while !self.started.load(Ordering::Acquire) {
            self.entered.notified().await;
        }
    }
}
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
    binding: Arc<files::Broker>,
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
            "soda-work-broker-{}",
            sodashitsu_domain::new_id().unwrap()
        ));
        fs::DirBuilder::new().mode(0o700).create(&path).unwrap();
        let project = path.join("project");
        fs::create_dir(&project).unwrap();
        fs::create_dir(project.join(".git")).unwrap();
        fs::create_dir_all(project.join(".agents/skills/a")).unwrap();
        fs::write(
            project.join(".agents/skills/a/SKILL.md"),
            "---\nname: a\ndescription: d\n---\nBody",
        )
        .unwrap();
        fs::write(project.join(".agents/skills/a/data.txt"), "resource").unwrap();
        fs::write(project.join("AGENTS.md"), "rule").unwrap();
        let home = path.join("home");
        fs::create_dir(&home).unwrap();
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
            panic!("token");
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
            panic!("login");
        };
        let mut snapshot = Snapshot::empty(0);
        for _ in 0..9 {
            let mut w =
                Workspace::single(project.to_str().unwrap().into(), "/bin/cat".into()).unwrap();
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
        let binding = files::Broker::new(
            auth.clone(),
            source.clone(),
            clients.clone(),
            files.clone(),
            clock.clone(),
        )
        .unwrap();
        let broker = Broker::new(
            auth.clone(),
            source.clone(),
            clients.clone(),
            files.clone(),
            binding.clone(),
            clock.clone(),
            core::TrustedSources::new(Some(home), None, None, None),
        )
        .unwrap();
        Self {
            broker,
            binding,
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
            panic!("login");
        };
        self.broker.caller(secret).unwrap()
    }
    async fn inspect(&self) -> core::InspectReply {
        self.broker
            .inspect(
                self.caller(),
                core::InspectRequest::new(self.workspace, Kind::Codex).unwrap(),
            )
            .await
            .unwrap()
    }
    fn request(r: &core::InspectReply) -> core::ReadRequest {
        core::ReadRequest::new(*r.catalogue_id(), *r.skills()[0].id(), None).unwrap()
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
    fn pause(&self) -> (Arc<Gate>, std::sync::mpsc::Sender<()>) {
        let (gate, release) = Gate::new();
        *self.broker.gate.lock().unwrap() = Some(gate.clone());
        (gate, release)
    }
    fn after_io(&self) -> (Arc<AfterIo>, oneshot::Sender<()>) {
        let (gate, release) = AfterIo::new();
        *self.broker.after_io.lock().unwrap() = Some(gate.clone());
        (gate, release)
    }
    async fn finish(self) {
        self.broker.shutdown().await.unwrap();
        self.binding.shutdown().await.unwrap();
        self.controller.stop_now();
        finish_auth(&self.auth, &self.files).await.unwrap();
        let path = self.path.clone();
        drop(self);
        fs::remove_dir_all(path).unwrap();
    }
}
#[tokio::test]
async fn actual_session_core_catalogue_rule_skill_and_resource_are_readable() {
    let f = Fixture::new().await;
    let r = f.inspect().await;
    assert_eq!(*r.workspace_id(), f.workspace);
    assert_eq!(r.skills().len(), 1);
    assert_eq!(r.rules().len(), 1);
    let body = f
        .broker
        .read(f.caller(), Fixture::request(&r))
        .await
        .unwrap();
    assert!(body.text().as_str().contains("Body"));
    let request = core::ReadRequest::new(
        *r.catalogue_id(),
        *r.skills()[0].id(),
        Some(core::FilePath::parse("data.txt").unwrap()),
    )
    .unwrap();
    assert_eq!(
        f.broker
            .read(f.caller(), request)
            .await
            .unwrap()
            .text()
            .as_str(),
        "resource"
    );
    f.finish().await;
}
#[tokio::test]
async fn another_actual_owner_and_another_runtime_cannot_use_the_catalogue() {
    let f = Fixture::new().await;
    let other = Fixture::new().await;
    let r = f.inspect().await;
    assert!(matches!(
        f.broker.read(f.another().await, Fixture::request(&r)).await,
        Err(Failure::NotFound)
    ));
    assert!(matches!(
        f.broker.read(other.caller(), Fixture::request(&r)).await,
        Err(Failure::Unauthorized)
    ));
    other.finish().await;
    f.finish().await;
}
#[tokio::test]
async fn project_aba_invalidates_but_unrelated_publication_keeps_the_catalogue() {
    let f = Fixture::new().await;
    let r = f.inspect().await;
    f.edit(|s| s.workspaces[1].project_dir = None);
    assert!(
        f.broker
            .read(f.caller(), Fixture::request(&r))
            .await
            .is_ok()
    );
    f.edit(|s| s.workspaces[0].project_dir = None);
    f.edit(|s| s.workspaces[0].project_dir = Some(f.project.to_str().unwrap().into()));
    assert!(
        f.broker
            .read(f.caller(), Fixture::request(&r))
            .await
            .is_err()
    );
    f.finish().await;
}
#[tokio::test]
async fn cache_refresh_replaces_old_ids_and_same_owner_evicts_without_touching_other_owners() {
    let f = Fixture::new().await;
    let other = f.another().await;
    let other_r = f
        .broker
        .inspect(
            other.clone(),
            core::InspectRequest::new(f.workspace, Kind::Codex).unwrap(),
        )
        .await
        .unwrap();
    let first = f.inspect().await;
    for _ in 0..8 {
        let _ = f.inspect().await;
    }
    assert!(matches!(
        f.broker.read(f.caller(), Fixture::request(&first)).await,
        Err(Failure::NotFound)
    ));
    for workspace in &f.workspaces[1..7] {
        let _ = f
            .broker
            .inspect(
                f.caller(),
                core::InspectRequest::new(*workspace, Kind::Codex).unwrap(),
            )
            .await
            .unwrap();
    }
    assert!(
        f.broker
            .read(other, Fixture::request(&other_r))
            .await
            .is_ok()
    );
    {
        let records = f.broker.records.lock().unwrap();
        assert!(
            records
                .entries
                .values()
                .filter(|e| e.record.owner == f.caller().owner())
                .count()
                <= limits::CATALOGUES_PER_SESSION
        );
        assert!(records.bytes <= limits::RETAINED_BYTES);
    }
    f.finish().await;
}

async fn eventually(mut condition: impl FnMut() -> bool) {
    tokio::time::timeout(Duration::from_secs(2), async {
        while !condition() {
            tokio::task::yield_now().await;
        }
    })
    .await
    .unwrap();
}
#[tokio::test]
async fn inspection_does_not_consume_the_public_write_document_quota() {
    let f = Fixture::new().await;
    for n in 0..100 {
        let p = f.project.join(format!(".agents/skills/extra{n:03}"));
        fs::create_dir(&p).unwrap();
        fs::write(
            p.join("SKILL.md"),
            format!("---\nname: extra{n:03}\ndescription: d\n---\nBody"),
        )
        .unwrap();
    }
    let scope = f
        .binding
        .scope(
            f.caller(),
            sodashitsu_workspace_files::ScopeRequest::new(f.workspace).unwrap(),
        )
        .await
        .unwrap();
    let request = || {
        sodashitsu_workspace_files::ReadRequest::new(
            *scope.scope_id(),
            core::FilePath::parse("AGENTS.md").unwrap(),
        )
        .unwrap()
    };
    for _ in 0..sodashitsu_workspace_files::limits::DOCUMENTS_PER_SESSION {
        f.binding.read(f.caller(), request()).await.unwrap();
    }
    assert!(matches!(
        f.binding.read(f.caller(), request()).await,
        Err(Failure::Busy)
    ));
    let r = f.inspect().await;
    assert!(r.skills().len() > sodashitsu_workspace_files::limits::DOCUMENTS_PER_SESSION);
    assert!(
        f.broker
            .read(f.caller(), Fixture::request(&r))
            .await
            .is_ok()
    );
    f.finish().await;
}
#[tokio::test]
async fn global_cache_count_rejects_a_new_owner_without_evicting_existing_owners() {
    let f = Fixture::new().await;
    let mut keep = None;
    for _ in 0..4 {
        let owner = f.another().await;
        for w in &f.workspaces[..4] {
            let r = f
                .broker
                .inspect(
                    owner.clone(),
                    core::InspectRequest::new(*w, Kind::Codex).unwrap(),
                )
                .await
                .unwrap();
            if keep.is_none() {
                keep = Some((owner.clone(), r));
            }
        }
    }
    let (before, bytes) = {
        let r = f.broker.records.lock().unwrap();
        (r.entries.keys().copied().collect::<Vec<_>>(), r.bytes)
    };
    assert_eq!(before.len(), limits::CATALOGUES);
    assert!(matches!(
        f.broker
            .inspect(
                f.caller(),
                core::InspectRequest::new(f.workspace, Kind::Codex).unwrap()
            )
            .await,
        Err(Failure::Busy)
    ));
    {
        let r = f.broker.records.lock().unwrap();
        assert_eq!(r.entries.keys().copied().collect::<Vec<_>>(), before);
        assert_eq!(r.bytes, bytes);
    }
    let (owner, r) = keep.unwrap();
    assert!(f.broker.read(owner, Fixture::request(&r)).await.is_ok());
    f.finish().await;
}
#[tokio::test]
async fn global_byte_budget_is_not_hidden_by_small_catalogue_counts() {
    let f = Fixture::new().await;
    for n in 0..140 {
        let p = f.project.join(format!(".agents/skills/large{n:03}"));
        fs::create_dir(&p).unwrap();
        fs::write(
            p.join("SKILL.md"),
            format!(
                "---\nname: large{n:03}\ndescription: '{}'\n---\nBody",
                "d".repeat(1000)
            ),
        )
        .unwrap();
    }
    let mut successful = 0;
    for _ in 0..8 {
        let owner = f.another().await;
        match f
            .broker
            .inspect(
                owner,
                core::InspectRequest::new(f.workspace, Kind::Codex).unwrap(),
            )
            .await
        {
            Ok(_) => successful += 1,
            Err(Failure::Busy) => break,
            _ => panic!("unexpected byte admission result"),
        }
    }
    assert!(successful > 0 && successful < 8);
    {
        let r = f.broker.records.lock().unwrap();
        assert_eq!(r.entries.len(), successful);
        assert!(r.entries.len() < limits::CATALOGUES);
        assert!(r.bytes <= limits::RETAINED_BYTES);
        assert!(r.entries.values().all(|e| e.record.bytes > 100 * 1024));
    }
    f.finish().await;
}
#[tokio::test]
async fn catalogue_expiry_is_not_extended_by_reading_or_cache_cleanup() {
    let f = Fixture::new().await;
    let r = f.inspect().await;
    let expiry = *r.expires_at();
    f.clock.0.store(limits::TTL_MS - 1, Ordering::Release);
    assert!(
        f.broker
            .read(f.caller(), Fixture::request(&r))
            .await
            .is_ok()
    );
    f.broker.prune().unwrap();
    {
        let records = f.broker.records.lock().unwrap();
        assert_eq!(
            records.entries[&r.catalogue_id().as_uuid()].record.expiry,
            expiry
        );
    }
    f.clock.0.store(limits::TTL_MS, Ordering::Release);
    assert!(matches!(
        f.broker.read(f.caller(), Fixture::request(&r)).await,
        Err(Failure::NotFound)
    ));
    assert!(f.broker.records.lock().unwrap().entries.is_empty());
    f.finish().await;
}
#[tokio::test]
async fn observer_abort_cancels_the_actual_worker_but_keeps_its_namespace_lease() {
    let f = Fixture::new().await;
    let baseline = Arc::strong_count(&f.files);
    let (gate, release) = f.pause();
    let b = f.broker.clone();
    let caller = f.caller();
    let workspace = f.workspace;
    let waiting = tokio::spawn(async move {
        b.inspect(
            caller,
            core::InspectRequest::new(workspace, Kind::Codex).unwrap(),
        )
        .await
    });
    gate.wait().await;
    waiting.abort();
    assert!(waiting.await.unwrap_err().is_cancelled());
    tokio::time::timeout(Duration::from_secs(1), gate.wait_cancelled())
        .await
        .unwrap();
    assert_eq!(Arc::strong_count(&f.files), baseline + 1);
    assert!(f.broker.records.lock().unwrap().entries.is_empty());
    release.send(()).unwrap();
    f.finish().await;
}
#[tokio::test]
async fn actual_io_and_queue_are_bounded_and_pending_abort_releases_admission() {
    let f = Fixture::new().await;
    let (gate, release) = f.pause();
    let b = f.broker.clone();
    let caller = f.caller();
    let workspace = f.workspace;
    let active = tokio::spawn(async move {
        b.inspect(
            caller,
            core::InspectRequest::new(workspace, Kind::Codex).unwrap(),
        )
        .await
    });
    gate.wait().await;
    let mut pending = vec![];
    for w in &f.workspaces[1..=limits::IO_QUEUE] {
        let b = f.broker.clone();
        let caller = f.caller();
        let w = *w;
        pending.push(tokio::spawn(async move {
            b.inspect(caller, core::InspectRequest::new(w, Kind::Codex).unwrap())
                .await
        }));
    }
    eventually(|| f.broker.queue.available_permits() == 0).await;
    assert!(matches!(
        f.broker
            .inspect(
                f.caller(),
                core::InspectRequest::new(f.workspaces[5], Kind::Codex).unwrap()
            )
            .await,
        Err(Failure::Busy)
    ));
    let abandoned = pending.pop().unwrap();
    abandoned.abort();
    assert!(abandoned.await.unwrap_err().is_cancelled());
    eventually(|| f.broker.queue.available_permits() == 1).await;
    assert!(f.broker.records.lock().unwrap().entries.is_empty());
    release.send(()).unwrap();
    assert!(active.await.unwrap().is_ok());
    for task in pending {
        assert!(task.await.unwrap().is_ok());
    }
    f.finish().await;
}
#[tokio::test]
async fn source_aba_after_actual_io_never_publishes_a_new_catalogue() {
    let f = Fixture::new().await;
    let baseline = Arc::strong_count(&f.files);
    let (gate, release) = f.after_io();
    let b = f.broker.clone();
    let caller = f.caller();
    let workspace = f.workspace;
    let waiting = tokio::spawn(async move {
        b.inspect(
            caller,
            core::InspectRequest::new(workspace, Kind::Codex).unwrap(),
        )
        .await
    });
    gate.wait().await;
    assert_eq!(Arc::strong_count(&f.files), baseline);
    f.edit(|s| s.workspaces[0].project_dir = None);
    f.edit(|s| s.workspaces[0].project_dir = Some(f.project.to_str().unwrap().into()));
    release.send(()).unwrap();
    assert!(matches!(waiting.await.unwrap(), Err(Failure::Stale)));
    assert!(f.broker.records.lock().unwrap().entries.is_empty());
    f.finish().await;
}
#[tokio::test]
async fn logout_after_actual_io_never_publishes_metadata_or_touches_another_owner() {
    let f = Fixture::new().await;
    let other = f.another().await;
    let kept = f
        .broker
        .inspect(
            other.clone(),
            core::InspectRequest::new(f.workspace, Kind::Codex).unwrap(),
        )
        .await
        .unwrap();
    let (gate, release) = f.after_io();
    let b = f.broker.clone();
    let caller = f.caller();
    let workspace = f.workspace;
    let waiting = tokio::spawn(async move {
        b.inspect(
            caller,
            core::InspectRequest::new(workspace, Kind::Codex).unwrap(),
        )
        .await
    });
    gate.wait().await;
    auth_command(
        &f.auth,
        Command::Logout {
            session_id: f.secret.clone(),
        },
    )
    .await
    .unwrap();
    release.send(()).unwrap();
    assert!(matches!(waiting.await.unwrap(), Err(Failure::Unauthorized)));
    assert!(f.broker.read(other, Fixture::request(&kept)).await.is_ok());
    f.finish().await;
}
#[tokio::test]
async fn observer_abort_after_actual_io_does_not_adopt_an_unseen_catalogue() {
    let f = Fixture::new().await;
    let (gate, release) = f.after_io();
    let b = f.broker.clone();
    let caller = f.caller();
    let workspace = f.workspace;
    let waiting = tokio::spawn(async move {
        b.inspect(
            caller,
            core::InspectRequest::new(workspace, Kind::Codex).unwrap(),
        )
        .await
    });
    gate.wait().await;
    waiting.abort();
    assert!(waiting.await.unwrap_err().is_cancelled());
    release.send(()).unwrap();
    // A second owner can finish only after the abandoned job has settled. Do
    // not mask an accidental adoption by shutting the service down first.
    let original = f.caller().owner();
    let other = f.another().await;
    f.broker
        .inspect(
            other,
            core::InspectRequest::new(f.workspaces[1], Kind::Codex).unwrap(),
        )
        .await
        .unwrap();
    assert!(
        !f.broker
            .records
            .lock()
            .unwrap()
            .entries
            .values()
            .any(|e| e.record.owner == original)
    );
    f.finish().await;
}
#[tokio::test]
async fn expired_rows_stay_charged_until_the_actual_read_and_job_references_settle() {
    let f = Fixture::new().await;
    let r = f.inspect().await;
    let bytes = f.broker.records.lock().unwrap().bytes;
    let (gate, release) = f.pause();
    let b = f.broker.clone();
    let caller = f.caller();
    let request = Fixture::request(&r);
    let waiting = tokio::spawn(async move { b.read(caller, request).await });
    gate.wait().await;
    f.clock.0.store(limits::TTL_MS, Ordering::Release);
    f.broker.prune().unwrap();
    {
        let records = f.broker.records.lock().unwrap();
        assert_eq!(records.bytes, bytes);
        assert_eq!(records.entries.len(), 1);
        assert!(!records.entries[&r.catalogue_id().as_uuid()].current);
    }
    f.edit(|_| {});
    tokio::time::timeout(Duration::from_secs(1), gate.wait_cancelled())
        .await
        .unwrap();
    release.send(()).unwrap();
    assert!(waiting.await.unwrap().is_err());
    eventually(|| f.broker.records.lock().unwrap().entries.is_empty()).await;
    assert_eq!(f.broker.records.lock().unwrap().bytes, 0);
    f.finish().await;
}
#[tokio::test]
async fn observer_deadline_and_abandoned_shutdown_waiter_do_not_release_actual_io() {
    let f = Fixture::new().await;
    let baseline = Arc::strong_count(&f.files);
    let (gate, release) = f.pause();
    let b = f.broker.clone();
    let caller = f.caller();
    let binding = f.binding.inspection_binding(&caller, f.workspace).unwrap();
    let waiting = tokio::spawn(async move {
        b.submit_until(
            caller,
            binding,
            Input::Inspect(Kind::Codex),
            Instant::now() + Duration::from_millis(60),
        )
        .await
    });
    gate.wait().await;
    assert!(matches!(waiting.await.unwrap(), Err(Failure::Timeout)));
    assert_eq!(Arc::strong_count(&f.files), baseline + 1);
    let result = tokio::time::timeout(Duration::from_millis(10), f.broker.shutdown()).await;
    assert!(result.is_err());
    assert_eq!(Arc::strong_count(&f.files), baseline + 1);
    release.send(()).unwrap();
    f.broker.shutdown().await.unwrap();
    f.broker.shutdown().await.unwrap();
    f.finish().await;
}
#[tokio::test]
async fn physical_project_replacement_is_rejected_even_when_source_string_did_not_change() {
    let f = Fixture::new().await;
    let r = f.inspect().await;
    fs::rename(&f.project, f.path.join("old-project")).unwrap();
    fs::create_dir(&f.project).unwrap();
    assert!(matches!(
        f.broker.read(f.caller(), Fixture::request(&r)).await,
        Err(Failure::Changed)
    ));
    f.finish().await;
}
#[tokio::test]
async fn inspection_whose_monotonic_cache_deadline_passed_is_not_adopted() {
    let f = Fixture::new().await;
    let (gate, release) = f.after_io();
    let b = f.broker.clone();
    let caller = f.caller();
    let workspace = f.workspace;
    let waiting = tokio::spawn(async move {
        b.inspect(
            caller,
            core::InspectRequest::new(workspace, Kind::Codex).unwrap(),
        )
        .await
    });
    gate.wait().await;
    f.clock.0.store(limits::TTL_MS, Ordering::Release);
    release.send(()).unwrap();
    assert!(matches!(waiting.await.unwrap(), Err(Failure::Timeout)));
    assert!(f.broker.records.lock().unwrap().entries.is_empty());
    f.finish().await;
}

#[tokio::test]
async fn unrelated_source_publication_after_actual_io_keeps_the_inspection_current() {
    let f = Fixture::new().await;
    let (gate, release) = f.after_io();
    let b = f.broker.clone();
    let caller = f.caller();
    let workspace = f.workspace;
    let waiting = tokio::spawn(async move {
        b.inspect(
            caller,
            core::InspectRequest::new(workspace, Kind::Codex).unwrap(),
        )
        .await
    });
    gate.wait().await;
    f.edit(|s| s.workspaces[1].project_dir = None);
    release.send(()).unwrap();
    let r = waiting.await.unwrap().unwrap();
    assert_eq!(*r.workspace_id(), f.workspace);
    assert!(
        f.broker
            .read(f.caller(), Fixture::request(&r))
            .await
            .is_ok()
    );
    f.finish().await;
}
#[tokio::test]
async fn logout_during_actual_io_cancels_context_and_retains_the_lease_until_release() {
    let f = Fixture::new().await;
    let baseline = Arc::strong_count(&f.files);
    let (gate, release) = f.pause();
    let b = f.broker.clone();
    let caller = f.caller();
    let workspace = f.workspace;
    let waiting = tokio::spawn(async move {
        b.inspect(
            caller,
            core::InspectRequest::new(workspace, Kind::Codex).unwrap(),
        )
        .await
    });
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
    assert_eq!(Arc::strong_count(&f.files), baseline + 1);
    release.send(()).unwrap();
    assert!(waiting.await.unwrap().is_err());
    assert!(f.broker.records.lock().unwrap().entries.is_empty());
    f.finish().await;
}
async fn finish_fault(f: Fixture) {
    let _ = f.broker.shutdown().await;
    let _ = f.binding.shutdown().await;
    f.controller.stop_now();
    let _ = finish_auth(&f.auth, &f.files).await;
    let path = f.path.clone();
    drop(f);
    fs::remove_dir_all(path).unwrap();
}
#[tokio::test]
async fn worker_panic_faults_the_runtime_only_after_owned_io_settles() {
    let f = Fixture::new().await;
    let baseline = Arc::strong_count(&f.files);
    let (gate, release) = f.pause();
    gate.panic_after.store(true, Ordering::Release);
    let b = f.broker.clone();
    let caller = f.caller();
    let workspace = f.workspace;
    let waiting = tokio::spawn(async move {
        b.inspect(
            caller,
            core::InspectRequest::new(workspace, Kind::Codex).unwrap(),
        )
        .await
    });
    gate.wait().await;
    assert_eq!(Arc::strong_count(&f.files), baseline + 1);
    release.send(()).unwrap();
    assert!(matches!(waiting.await.unwrap(), Err(Failure::Internal)));
    assert_eq!(f.clients.status(), Status::Fault);
    assert!(f.broker.records.lock().unwrap().entries.is_empty());
    assert_eq!(f.broker.shutdown().await, Err(Failure::Internal));
    finish_fault(f).await;
}
#[tokio::test]
async fn owner_abort_faults_and_keeps_actual_worker_namespace_and_cache_cleanup_owned() {
    let f = Fixture::new().await;
    let weak_files = Arc::downgrade(&f.files);
    let (gate, release) = f.pause();
    let b = f.broker.clone();
    let caller = f.caller();
    let workspace = f.workspace;
    let waiting = tokio::spawn(async move {
        b.inspect(
            caller,
            core::InspectRequest::new(workspace, Kind::Codex).unwrap(),
        )
        .await
    });
    gate.wait().await;
    f.broker.owner.get().unwrap().abort_for_test().await;
    assert!(waiting.await.unwrap().is_err());
    assert_eq!(f.clients.status(), Status::Fault);
    tokio::time::timeout(Duration::from_secs(1), gate.wait_cancelled())
        .await
        .unwrap();
    // Fault also stops other managers, so aggregate Arc counts are not a stable
    // lease assertion. Remove every public owner, then test the real lock.
    let _ = f.broker.shutdown().await;
    let _ = f.binding.shutdown().await;
    f.controller.stop_now();
    let _ = finish_auth(&f.auth, &f.files).await;
    let path = f.path.clone();
    drop(f);
    assert!(weak_files.strong_count() > 0);
    assert!(matches!(
        StateFiles::open(path.join("state"), Clients::new()).await,
        Err(crate::runtime::Error::StateInUse)
    ));
    release.send(()).unwrap();
    eventually(|| weak_files.strong_count() == 0).await;
    fs::remove_dir_all(path).unwrap();
}

#[tokio::test]
async fn a_read_whose_catalogue_expires_after_io_is_not_published() {
    let f = Fixture::new().await;
    let r = f.inspect().await;
    let (gate, release) = f.after_io();
    let b = f.broker.clone();
    let caller = f.caller();
    let request = Fixture::request(&r);
    let waiting = tokio::spawn(async move { b.read(caller, request).await });
    gate.wait().await;
    f.clock.0.store(limits::TTL_MS, Ordering::Release);
    release.send(()).unwrap();
    assert!(matches!(waiting.await.unwrap(), Err(Failure::NotFound)));
    f.finish().await;
}

#[tokio::test]
async fn failed_byte_admission_keeps_the_same_owners_existing_cache_usable() {
    let f = Fixture::new().await;
    let old = f.inspect().await;
    for n in 0..40 {
        let p = f.project.join(format!(".agents/skills/medium{n:03}"));
        fs::create_dir(&p).unwrap();
        fs::write(
            p.join("SKILL.md"),
            format!(
                "---\nname: medium{n:03}\ndescription: '{}'\n---\nBody",
                "d".repeat(600)
            ),
        )
        .unwrap();
    }
    let mut saturated = false;
    for _ in 0..14 {
        let owner = f.another().await;
        match f
            .broker
            .inspect(
                owner,
                core::InspectRequest::new(f.workspace, Kind::Codex).unwrap(),
            )
            .await
        {
            Ok(_) => {}
            Err(Failure::Busy) => {
                saturated = true;
                break;
            }
            _ => panic!("unexpected saturation result"),
        }
    }
    assert!(saturated);
    assert!(f.broker.records.lock().unwrap().entries.len() < limits::CATALOGUES);
    for n in 0..140 {
        let p = f.project.join(format!(".agents/skills/large{n:03}"));
        fs::create_dir(&p).unwrap();
        fs::write(
            p.join("SKILL.md"),
            format!(
                "---\nname: large{n:03}\ndescription: '{}'\n---\nBody",
                "d".repeat(1000)
            ),
        )
        .unwrap();
    }
    let before = {
        let records = f.broker.records.lock().unwrap();
        (
            records.entries.keys().copied().collect::<Vec<_>>(),
            records.bytes,
        )
    };
    assert!(matches!(
        f.broker
            .inspect(
                f.caller(),
                core::InspectRequest::new(f.workspace, Kind::Codex).unwrap()
            )
            .await,
        Err(Failure::Busy)
    ));
    {
        let records = f.broker.records.lock().unwrap();
        assert_eq!(
            records.entries.keys().copied().collect::<Vec<_>>(),
            before.0
        );
        assert_eq!(records.bytes, before.1);
    }
    assert!(
        f.broker
            .read(f.caller(), Fixture::request(&old))
            .await
            .is_ok()
    );
    f.finish().await;
}

#[derive(Clone, Copy)]
enum PublicationDelay {
    Deadline,
    Ttl,
    Logout,
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn lock_delayed_inspection_rechecks_the_actual_session_inside_adoption() {
    let f = Fixture::new().await;
    let (new, result) =
        publication_blocked_at_records(&f, Input::Inspect(Kind::Codex), PublicationDelay::Logout)
            .await;
    assert!(matches!(result, Err(Failure::Unauthorized)));
    assert!(
        !f.broker
            .records
            .lock()
            .unwrap()
            .entries
            .contains_key(&new.as_uuid())
    );
    f.finish().await;
}
async fn publication_blocked_at_records(
    f: &Fixture,
    input: Input,
    delay: PublicationDelay,
) -> (Id, Result<Reply>) {
    let caller = f.caller();
    let binding = match &input {
        Input::Inspect(_) => f.binding.inspection_binding(&caller, f.workspace).unwrap(),
        Input::Read { record, .. } => record.binding.clone(),
    };
    // Real scoped caller and Core IO; only the finalization envelope is built
    // here so its observer can remain alive past a lock-delayed deadline.
    let lease = f.files.clone();
    let work_input = input.clone();
    let work_binding = binding.clone();
    let sources = f.broker.sources.clone();
    let op = sodashitsu_persist::operation::OperationPool::new()
        .start(Duration::from_secs(5), move |ctx| {
            let _lease = lease;
            Ok(Job::perform(
                work_input,
                work_binding,
                sources,
                ctx,
                Instant::now() + Duration::from_secs(4),
            ))
        })
        .unwrap();
    let monitor = op.cancellation();
    let produced = match op.wait().await {
        sodashitsu_persist::operation::Outcome::Finished(Ok(Ok(v))) => v,
        _ => panic!("actual Core production"),
    };
    monitor.settled().await;
    let id = Id::parse(&sodashitsu_domain::new_id().unwrap().to_string()).unwrap();
    let (reply, observer) = oneshot::channel();
    let deadline = Instant::now()
        + match delay {
            PublicationDelay::Deadline => Duration::from_millis(200),
            _ => Duration::from_secs(5),
        };
    let job = Job {
        id,
        caller,
        binding,
        input,
        deadline,
        expires: f.broker.now() + limits::TTL_MS,
        expiry: core::Expiry::new(f.clock.utc_ms() + limits::TTL_MS).unwrap(),
        reply,
        queue: None,
    };
    let (entered, wait) = oneshot::channel();
    *f.broker.before_final.lock().unwrap() = Some(entered);
    let records = f.broker.records.lock().unwrap();
    let broker = f.broker.clone();
    let finishing = tokio::task::spawn_blocking(move || broker.finish(&job, produced));
    wait.await.unwrap();
    match delay {
        PublicationDelay::Ttl => f.clock.0.store(limits::TTL_MS, Ordering::Release),
        PublicationDelay::Logout => {
            auth_command(
                &f.auth,
                Command::Logout {
                    session_id: f.secret.clone(),
                },
            )
            .await
            .unwrap();
        }
        PublicationDelay::Deadline => {
            tokio::time::sleep_until(tokio::time::Instant::from_std(
                deadline + Duration::from_millis(20),
            ))
            .await
        }
    }
    drop(records);
    let result = finishing.await.unwrap();
    drop(observer);
    (id, result)
}
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn lock_delayed_inspection_never_adopts_or_replaces_after_its_hard_deadline() {
    let f = Fixture::new().await;
    let old = f.inspect().await;
    let (new, result) =
        publication_blocked_at_records(&f, Input::Inspect(Kind::Codex), PublicationDelay::Deadline)
            .await;
    assert!(matches!(result, Err(Failure::Timeout)));
    assert!(
        !f.broker
            .records
            .lock()
            .unwrap()
            .entries
            .contains_key(&new.as_uuid())
    );
    assert!(
        f.broker
            .read(f.caller(), Fixture::request(&old))
            .await
            .is_ok()
    );
    f.finish().await;
}
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn lock_delayed_inspection_rechecks_its_monotonic_expiry_inside_adoption() {
    let f = Fixture::new().await;
    let (new, result) =
        publication_blocked_at_records(&f, Input::Inspect(Kind::Codex), PublicationDelay::Ttl)
            .await;
    assert!(matches!(result, Err(Failure::Timeout)));
    assert!(
        !f.broker
            .records
            .lock()
            .unwrap()
            .entries
            .contains_key(&new.as_uuid())
    );
    f.finish().await;
}
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn lock_delayed_read_never_publishes_success_after_its_hard_deadline() {
    let f = Fixture::new().await;
    let old = f.inspect().await;
    let record = f.broker.records.lock().unwrap().entries[&old.catalogue_id().as_uuid()]
        .record
        .clone();
    let (_, result) = publication_blocked_at_records(
        &f,
        Input::Read {
            record,
            request: Fixture::request(&old),
        },
        PublicationDelay::Deadline,
    )
    .await;
    assert!(matches!(result, Err(Failure::Timeout)));
    f.finish().await;
}

#[tokio::test]
async fn external_runtime_fault_does_not_turn_a_settled_owner_into_incomplete_shutdown() {
    let f = Fixture::new().await;
    let _ = f.inspect().await;
    f.clients.fault();
    assert_eq!(f.broker.shutdown().await, Ok(()));
    assert!(f.broker.records.lock().unwrap().entries.is_empty());
    finish_fault(f).await;
}
