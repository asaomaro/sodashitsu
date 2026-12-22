//! Serialized management with an independently revocable process admission fence.
use super::{
    model::*,
    ports::{NoServices, OwnedEvent, Ports, RunContext},
    pump::{self, Item, Mailbox},
    reconcile::{CheckError, Desired, Files},
};
use crate::{
    launch::{self, Environment, PrepareError},
    logs::{LogBuffer, LogSnapshot},
    process::{self, LaunchSpec, Process, ReadLimits, SharedInput, StartError},
};
use sodashitsu_persist::operation::{OperationPool, Outcome};
use std::{
    collections::BTreeMap,
    ffi::OsString,
    fmt,
    path::PathBuf,
    sync::{
        Arc, Mutex, Weak,
        atomic::{AtomicBool, AtomicU8, AtomicUsize, Ordering},
    },
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};
use tokio::sync::{Notify, Semaphore};

#[derive(Debug)]
pub enum Error {
    Busy,
    Stale,
    Limit,
    Scope,
    Unsupported,
    Check(CheckError),
    Prepare(PrepareError),
    Spawn(StartError),
    InvalidOptions,
    NotFound,
    Internal,
    ScreenRequired,
    StaleRegistration,
    TargetUnavailable,
    Store(crate::store::StoreError),
}
impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "extension controller rejected: {self:?}")
    }
}
impl std::error::Error for Error {}
impl From<CheckError> for Error {
    fn from(e: CheckError) -> Self {
        Self::Check(e)
    }
}
pub enum Executable {
    Javascript {
        script: PathBuf,
        args: Vec<OsString>,
        node: Option<PathBuf>,
    },
    Native {
        program: PathBuf,
        args: Vec<OsString>,
    },
}
/// Trusted registry adapter: selects an executable, never executes it. All modes
/// still pass identical file/approval/disabled/epoch admission checks.
pub trait Clock: Send + Sync {
    fn monotonic_ms(&self) -> u64;
    fn utc_ms(&self) -> u64;
}
pub struct RealClock(Instant);
impl Default for RealClock {
    fn default() -> Self {
        Self(Instant::now())
    }
}
impl Clock for RealClock {
    fn monotonic_ms(&self) -> u64 {
        self.0.elapsed().as_millis().min(u64::MAX as u128) as u64
    }
    fn utc_ms(&self) -> u64 {
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.as_millis().min(253_402_300_799_999) as u64)
    }
}
pub trait LaunchResolver: Send + Sync {
    fn select(&self, entry: &Desired) -> Result<Executable, PrepareError>;
    /// Called inside the owned preparation worker. A resolver that does not
    /// implement actual package verification must reject managed registrations.
    fn select_checked(
        &self,
        entry: &Desired,
        context: &sodashitsu_persist::operation::Context,
    ) -> Result<Executable, PrepareError> {
        let _ = context;
        if entry.entry.package().is_some() {
            return Err(PrepareError::PackageUnverified);
        }
        self.select(entry)
    }
}
pub struct Registered;
impl LaunchResolver for Registered {
    fn select(&self, desired: &Desired) -> Result<Executable, PrepareError> {
        use crate::registration::Execution;
        Ok(match desired.entry.execution() {
            Execution::Native { program, args } => Executable::Native {
                program: program.into(),
                args: args.iter().map(OsString::from).collect(),
            },
            Execution::Javascript { script, args, node } => Executable::Javascript {
                script: script.into(),
                args: args.iter().map(OsString::from).collect(),
                node: node.as_ref().map(PathBuf::from),
            },
        })
    }
}
#[derive(Clone)]
pub struct Options {
    pub state_dir: PathBuf,
    pub session_root: PathBuf,
    pub home_dir: PathBuf,
    pub base_env: Environment,
    pub server_url: Option<OsString>,
    pub resolver: Arc<dyn LaunchResolver>,
    pub clock: Arc<dyn Clock>,
}
impl Options {
    pub fn new(state_dir: PathBuf, session_root: PathBuf, home_dir: PathBuf) -> Self {
        Self {
            state_dir,
            session_root,
            home_dir,
            base_env: Environment::new(),
            server_url: None,
            resolver: Arc::new(Registered),
            clock: Arc::new(RealClock::default()),
        }
    }
}
impl fmt::Debug for Options {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Options").finish_non_exhaustive()
    }
}
pub(super) struct Run {
    pub(super) process: Arc<Process>,
    authority: Authority,
    pub(super) context: RunContext,
    pub(super) log: Mutex<LogBuffer>,
    pub(super) notify: Arc<Notify>,
    reason: AtomicU8,
    cleaned: AtomicBool,
    started: u64,
}
#[derive(Default)]
pub(super) struct State {
    pub(super) desired: Vec<Desired>,
    pub(super) approval_document: Option<crate::trust::Document>,
    pub(super) approval_problem: Option<String>,
    status: BTreeMap<String, Status>,
    active: BTreeMap<String, Arc<Run>>,
    logs: BTreeMap<String, (Arc<LogSnapshot>, u64)>,
    evicted: BTreeMap<String, u64>,
    log_bytes: usize,
    log_sequence: u64,
    problems: Vec<super::reconcile::Problem>,
    roots_uncertain: bool,
    retries: TimeoutRetries,
    next_scope: u64,
    panes_first: Option<u64>,
    panes_due: Option<u64>,
    next_poll: u64,
    signature: Option<crate::store::Signature>,
    pub(super) pending: Option<super::actions::WriteTicket>,
}
impl State {
    fn store_log(&mut self, key: String, log: LogSnapshot) {
        if !self.desired.iter().any(|d| d.key == key) {
            return;
        }
        if let Some((old, _)) = self.logs.remove(&key) {
            self.log_bytes = self.log_bytes.saturating_sub(log_bytes(&old));
        }
        self.evicted.remove(&key);
        self.log_sequence = self.log_sequence.saturating_add(1);
        self.log_bytes = self.log_bytes.saturating_add(log_bytes(&log));
        self.logs.insert(key, (Arc::new(log), self.log_sequence));
        while self.logs.len() > 32 || self.log_bytes > 8 * 1024 * 1024 {
            let Some(key) = self
                .logs
                .iter()
                .min_by_key(|(_, (_, seq))| *seq)
                .map(|(key, _)| key.clone())
            else {
                break;
            };
            let (log, _) = self.logs.remove(&key).expect("selected log");
            self.log_bytes = self.log_bytes.saturating_sub(log_bytes(&log));
            self.evicted
                .insert(key, log.dropped.saturating_add(log.lines.len() as u64));
        }
        self.evicted
            .retain(|key, _| self.desired.iter().any(|d| &d.key == key));
    }
}
fn log_bytes(log: &LogSnapshot) -> usize {
    log.lines.iter().fold(
        log.lines
            .capacity()
            .saturating_mul(std::mem::size_of::<String>()),
        |n, line| n.saturating_add(line.capacity()),
    )
}
pub(super) struct Shared {
    pub(super) registry: Registry,
    pub(super) ports: Arc<dyn Ports>,
    pub(super) mailbox: Mailbox,
    pub(super) work: OperationPool,
    pub(super) work_notify: Notify,
    pub(super) files: Files,
    pub(super) options: Options,
    pub(super) operations: Semaphore,
    input: SharedInput,
    pub(super) state: Mutex<State>,
    maintenance_started: AtomicBool,
    polling: Semaphore,
    maintenance_wake: Arc<Notify>,
    poll_wake: Arc<Notify>,
    dirty: AtomicBool,
    changed: tokio::sync::watch::Sender<u64>,
    pub(super) users: AtomicUsize,
}
/// User handles are counted independently of worker/monitor Arcs. Last user
/// drop revokes the registry even while a monitor still owns Shared.
pub struct Controller {
    pub(super) shared: Arc<Shared>,
}
impl Clone for Controller {
    fn clone(&self) -> Self {
        self.shared.users.fetch_add(1, Ordering::Relaxed);
        Self {
            shared: self.shared.clone(),
        }
    }
}
impl Drop for Controller {
    fn drop(&mut self) {
        if self.shared.users.fetch_sub(1, Ordering::AcqRel) == 1 {
            self.shared.stop_all();
        }
    }
}
#[derive(Clone, Debug)]
pub struct View {
    pub key: String,
    pub id: String,
    pub scope: crate::registration::Scope,
    pub configured_enabled: bool,
    pub disabled_by_user: bool,
    pub group_writable: bool,
    pub decision: Decision,
    pub state: RunState,
    pub failures: u32,
    pub run_id: Option<RunId>,
    pub digest: crate::trust::Digest,
    pub last_exit: Option<LastExit>,
}
#[derive(Debug)]
pub struct CatalogRow {
    pub view: View,
    pub root: Option<String>,
    pub config_path: PathBuf,
    pub description: Option<String>,
    pub allow: Vec<&'static str>,
    pub on_unresponsive: &'static str,
    pub approval: Option<&'static str>,
    pub managed: bool,
    pub saved_decision: Option<&'static str>,
}
#[derive(Debug)]
pub struct CatalogSnapshot {
    pub rows: Vec<CatalogRow>,
    pub problems: Vec<super::reconcile::Problem>,
    pub user_config_path: PathBuf,
}
#[derive(Debug)]
pub struct ApprovalHistoryRow {
    pub key: String,
    pub root: String,
    pub id: String,
    pub state: &'static str,
    pub at_ms: u64,
    pub digest: crate::trust::Digest,
    pub fingerprint: crate::trust::Digest,
    pub active: bool,
}
#[derive(Debug)]
pub struct ApprovalHistory {
    pub records: Vec<ApprovalHistoryRow>,
    pub problem: Option<String>,
    pub path: PathBuf,
}
/// Diagnostic samples of bounded host resources. Counts can change during an
/// operation; this is not an atomic or permanent quiescence certificate.
#[derive(Debug)]
pub struct ResourceUsage {
    pub controlled_children: usize,
    pub io_workers: usize,
    pub request_workers: usize,
    pub management_busy: bool,
    pub approval_poll_busy: bool,
    pub write: Option<super::actions::WriteTicket>,
}
#[derive(Debug)]
pub struct StopReport {
    pub complete: bool,
    pub reports: Vec<process::ExitReport>,
    /// A captured write may outlive child shutdown; wait on this separately.
    pub write: Option<super::actions::WriteTicket>,
}
impl Controller {
    pub fn new(options: Options) -> Result<Self, Error> {
        Self::with_ports(
            options,
            Arc::new(NoServices::new().map_err(|_| Error::Internal)?),
        )
    }
    pub fn with_ports(options: Options, ports: Arc<dyn Ports>) -> Result<Self, Error> {
        if !cfg!(any(target_os = "linux", target_os = "windows")) {
            return Err(Error::Unsupported);
        }
        if !options.state_dir.is_absolute()
            || !options.session_root.is_absolute()
            || !options.home_dir.is_absolute()
        {
            return Err(Error::InvalidOptions);
        }
        let registry = Registry::new();
        let files = Files::new(
            registry.clone(),
            OperationPool::new(),
            options.state_dir.clone(),
            options.session_root.clone(),
        )?;
        Ok(Self {
            shared: Arc::new(Shared {
                registry,
                ports,
                mailbox: Mailbox::default(),
                work: OperationPool::new(),
                work_notify: Notify::new(),
                files,
                options,
                operations: Semaphore::new(1),
                input: SharedInput::new(),
                state: Mutex::default(),
                maintenance_started: AtomicBool::new(false),
                polling: Semaphore::new(1),
                maintenance_wake: Arc::new(Notify::new()),
                poll_wake: Arc::new(Notify::new()),
                dirty: AtomicBool::new(false),
                changed: tokio::sync::watch::channel(0).0,
                users: AtomicUsize::new(1),
            }),
        })
    }
    pub fn watch(&self) -> tokio::sync::watch::Receiver<u64> {
        self.shared.changed.subscribe()
    }
    pub fn problems(&self) -> Vec<super::reconcile::Problem> {
        self.shared
            .state
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .problems
            .clone()
    }
    pub fn registrations(&self) -> Vec<Desired> {
        self.shared
            .state
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .desired
            .clone()
    }
    /// One coherent current registration; does not reload or grant execution.
    pub fn registration(&self, key: &str) -> Option<Desired> {
        if key.len() > crate::state::KEY_BYTES_MAX {
            return None;
        }
        self.shared
            .state
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .desired
            .iter()
            .find(|d| d.key == key)
            .cloned()
    }
    pub fn link(&self) -> ControllerLink {
        ControllerLink {
            shared: Arc::downgrade(&self.shared),
        }
    }
    pub fn publish_snapshot(&self, snapshot: SessionSnapshot) -> Result<(), Error> {
        self.shared.publish_snapshot(snapshot)
    }
    pub fn log(&self, key: &str) -> Result<LogSnapshot, Error> {
        let (run, saved, evicted) = {
            let mut s = self.shared.state.lock().unwrap_or_else(|p| p.into_inner());
            if !s.desired.iter().any(|d| d.key == key) {
                return Err(Error::NotFound);
            }
            let run = s.active.get(key).cloned();
            s.log_sequence = s.log_sequence.saturating_add(1);
            let seq = s.log_sequence;
            let saved = s.logs.get_mut(key).map(|(log, stamp)| {
                *stamp = seq;
                log.clone()
            });
            (run, saved, s.evicted.get(key).copied().unwrap_or(0))
        };
        if let Some(run) = run {
            return Ok(run.log.lock().unwrap_or_else(|p| p.into_inner()).snapshot());
        }
        Ok(saved.map_or(
            LogSnapshot {
                lines: Vec::new(),
                dropped: evicted,
            },
            |log| LogSnapshot {
                lines: log.lines.clone(),
                dropped: log.dropped,
            },
        ))
    }
    pub fn owned_event(&self, run_id: &RunId, event: OwnedEvent) -> bool {
        self.shared.owned_event(run_id, event)
    }
    pub fn completion(&self, key: &str) -> Option<process::Completion> {
        self.shared
            .state
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .active
            .get(key)
            .map(|r| r.process.completion())
    }
    pub fn stop_now(&self) {
        self.shared.stop_all();
    }
    pub async fn stop(&self) -> StopReport {
        let cut = self.shared.stop_all();
        let completions = cut.completions;
        let mut reports = Vec::new();
        let wait = async {
            for c in completions {
                reports.push(c.wait().await);
            }
        };
        let complete = tokio::time::timeout(Duration::from_secs(3), wait)
            .await
            .is_ok()
            && reports.iter().all(process_complete);
        StopReport {
            complete,
            reports,
            write: cut.write,
        }
    }
    pub fn snapshot(&self) -> Vec<View> {
        let s = self.shared.state.lock().unwrap_or_else(|p| p.into_inner());
        s.desired.iter().map(|d| Self::view_of(&s, d)).collect()
    }
    fn view_of(s: &State, d: &Desired) -> View {
        let st = s.status.get(&d.key);
        let run = s.active.get(&d.key).filter(|r| r.authority.is_current());
        View {
            key: d.key.clone(),
            id: d.entry.id().to_owned(),
            scope: d.scope,
            configured_enabled: d.entry.enabled(),
            disabled_by_user: d.disabled_by_user,
            group_writable: d.group_writable,
            decision: d.decision,
            state: if run.is_some() {
                RunState::Running
            } else {
                st.map_or(RunState::Exited, |s| s.state)
            },
            failures: st.map_or(0, |s| s.failures),
            run_id: run.map(|r| r.authority.run_id().clone()),
            digest: d.digest,
            last_exit: st.and_then(|s| s.last_exit.clone()),
        }
    }
    pub fn catalog_snapshot(&self) -> CatalogSnapshot {
        let s = self.shared.state.lock().unwrap_or_else(|p| p.into_inner());
        let rows = s
            .desired
            .iter()
            .map(|d| {
                let approval = d.root.as_deref().and_then(|root| {
                    s.approval_document.as_ref().map(|doc| {
                        match doc.lookup(root, d.entry.id(), d.digest) {
                            crate::trust::Lookup::Approved => "approved",
                            crate::trust::Lookup::Denied => "denied",
                            _ => "none",
                        }
                    })
                });
                CatalogRow {
                    view: Self::view_of(&s, d),
                    root: d.root.clone(),
                    config_path: d.config_path.clone(),
                    description: d.entry.description().map(str::to_owned),
                    allow: d.entry.allow().iter().map(|a| a.as_str()).collect(),
                    on_unresponsive: d.entry.on_unresponsive().as_str(),
                    approval,
                    managed: d.entry.package().is_some(),
                    saved_decision: d.root.as_deref().and_then(|root| {
                        s.approval_document
                            .as_ref()?
                            .find(root, d.entry.id())
                            .map(|r| match r.decision() {
                                crate::trust::Decision::Approved { .. } => "approved",
                                crate::trust::Decision::Denied { .. } => "denied",
                            })
                    }),
                }
            })
            .collect();
        CatalogSnapshot {
            rows,
            problems: s.problems.clone(),
            user_config_path: self.shared.options.state_dir.join("extensions.json"),
        }
    }
    pub fn candidate_snapshot(&self, key: &str) -> Option<(Desired, Option<crate::trust::Record>)> {
        if key.len() > crate::state::KEY_BYTES_MAX {
            return None;
        }
        let s = self.shared.state.lock().unwrap_or_else(|p| p.into_inner());
        let d = s.desired.iter().find(|d| d.key == key)?;
        let record = d
            .root
            .as_deref()
            .and_then(|root| s.approval_document.as_ref()?.find(root, d.entry.id()))
            .cloned();
        Some((d.clone(), record))
    }
    pub fn approval_history(&self) -> ApprovalHistory {
        let s = self.shared.state.lock().unwrap_or_else(|p| p.into_inner());
        let records = s
            .approval_document
            .as_ref()
            .map(|doc| {
                doc.records()
                    .iter()
                    .map(|r| {
                        let key = crate::trust::project_key(r.root(), r.id())
                            .expect("validated trust identity");
                        let active = s.desired.iter().any(|d| d.key == key);
                        let state = match r.decision() {
                            crate::trust::Decision::Approved { .. } => "approved",
                            crate::trust::Decision::Denied { .. } => "denied",
                        };
                        ApprovalHistoryRow {
                            key,
                            root: r.root().to_owned(),
                            id: r.id().to_owned(),
                            state,
                            at_ms: r.decision().at_ms(),
                            digest: r.decision().digest(),
                            fingerprint: crate::trust::record_fingerprint(r),
                            active,
                        }
                    })
                    .collect()
            })
            .unwrap_or_default();
        let problem = s.approval_problem.clone().or_else(|| {
            s.approval_document.is_none().then(|| {
                "extension approvals unavailable; project extensions require approval".into()
            })
        });
        ApprovalHistory {
            records,
            problem,
            path: self
                .shared
                .options
                .session_root
                .join("extension-approvals.json"),
        }
    }
    pub async fn start(&self) -> Result<(), Error> {
        let _permit = self
            .shared
            .operations
            .try_acquire()
            .map_err(|_| Error::Busy)?;
        let epoch = self.shared.registry.begin().map_err(|_| Error::Stale)?;
        let result = self.shared.reconcile(epoch, false).await;
        if self.shared.registry.is_live(epoch) {
            self.shared.ensure_maintenance();
        }
        result
    }
    pub async fn reload(&self) -> Result<(), Error> {
        let _permit = self
            .shared
            .operations
            .try_acquire()
            .map_err(|_| Error::Busy)?;
        let epoch = self.shared.registry.epoch();
        if !self.shared.registry.is_live(epoch) {
            return Ok(());
        }
        if self.shared.files.write_pending() {
            return Err(Error::Busy);
        }
        {
            let mut s = self.shared.state.lock().unwrap_or_else(|p| p.into_inner());
            let cleared: Vec<_> = s
                .status
                .iter()
                .filter(|(_, st)| matches!(st.state, RunState::Failed | RunState::Exited))
                .map(|(key, _)| key.clone())
                .collect();
            for key in cleared {
                s.status.remove(&key);
                if let Some((log, _)) = s.logs.remove(&key) {
                    s.log_bytes = s.log_bytes.saturating_sub(log_bytes(&log));
                }
                s.evicted.remove(&key);
            }
        }
        self.shared.reconcile(epoch, true).await
    }
    pub async fn restart(&self, key: &str) -> Result<(), Error> {
        if key.len() > 640 {
            return Err(Error::NotFound);
        }
        let _permit = self
            .shared
            .operations
            .try_acquire()
            .map_err(|_| Error::Busy)?;
        let epoch = self.shared.registry.epoch();
        if !self.shared.registry.is_live(epoch) {
            return Ok(());
        }
        let run = {
            let mut s = self.shared.state.lock().unwrap_or_else(|p| p.into_inner());
            let d = s
                .desired
                .iter()
                .find(|d| d.key == key)
                .cloned()
                .ok_or(Error::NotFound)?;
            let r = s.active.remove(key);
            if let Some(run) = &r
                && let Some(st) = s.status.get_mut(key)
            {
                st.last_exit = Some(stopped_exit(
                    run.authority.run_id().clone(),
                    self.shared.options.clock.utc_ms(),
                ));
            }
            s.status
                .entry(key.into())
                .or_insert_with(|| Status::new(d.digest))
                .reset(d.digest);
            r
        };
        if let Some(run) = run {
            self.shared.registry.revoke(key, run.authority.run_id());
            self.shared.cleanup(&run);
            run.process.request_stop();
            let report = run.process.wait().await;
            if process_complete(&report) {
                self.shared.registry.child_finished(run.authority.run_id());
            }
        }
        self.shared.start_one(epoch, key).await
    }
    pub fn live_children(&self) -> usize {
        self.shared.registry.live_children()
    }
    /// Observe retained worker slots even after child shutdown has completed.
    /// Coordinate callers to prevent concurrent start/write while inspecting.
    pub fn resources(&self) -> ResourceUsage {
        ResourceUsage {
            controlled_children: self.shared.registry.live_children(),
            io_workers: self.shared.files.pool().in_flight(),
            request_workers: self.shared.work.in_flight(),
            management_busy: self.shared.operations.available_permits() == 0,
            approval_poll_busy: self.shared.polling.available_permits() == 0,
            write: self.pending_write(),
        }
    }
}
/// providerがControllerを強参照する循環を作らない同期接点。
/// workerだけがSharedを保持していても、最後の利用者の解放後は拒否する。
#[derive(Clone)]
pub struct ControllerLink {
    shared: Weak<Shared>,
}
/// 実mailboxへの受付結果。現在guardを抜けてからnotifyする。
pub struct OwnedPost {
    accepted: bool,
    notify: Option<Arc<Notify>>,
}
impl OwnedPost {
    pub fn accepted(&self) -> bool {
        self.accepted
    }
    pub fn notify(self) -> bool {
        if let Some(notify) = self.notify {
            notify.notify_one();
        }
        self.accepted
    }
}
impl ControllerLink {
    pub fn publish_snapshot(&self, snapshot: SessionSnapshot) -> Result<(), Error> {
        let shared = self.shared.upgrade().ok_or(Error::Stale)?;
        if shared.users.load(Ordering::Acquire) == 0 {
            return Err(Error::Stale);
        }
        shared.publish_snapshot(snapshot)
    }
    pub fn owned_event(&self, run_id: &RunId, event: OwnedEvent) -> bool {
        self.owned_event_deferred(run_id, event).notify()
    }
    /// trusted adapterだけが現在Authority/target guard内で使い、通知はguard外で行う。
    pub fn owned_event_deferred(&self, run_id: &RunId, event: OwnedEvent) -> OwnedPost {
        let Some(shared) = self
            .shared
            .upgrade()
            .filter(|shared| shared.users.load(Ordering::Acquire) > 0)
        else {
            return OwnedPost {
                accepted: false,
                notify: None,
            };
        };
        let (accepted, notify) = shared.mailbox.post_deferred(run_id, Item::owned(event));
        OwnedPost { accepted, notify }
    }
}
impl Shared {
    pub fn publish_snapshot(&self, snapshot: SessionSnapshot) -> Result<(), Error> {
        self.registry
            .publish_checked(snapshot)
            .map_err(|(_, epoch)| {
                self.retire_through(epoch);
                Error::Scope
            })?;
        {
            let mut state = self.state.lock().unwrap_or_else(|p| p.into_inner());
            let now = self.now();
            let first = *state.panes_first.get_or_insert(now);
            state.panes_due = Some(now.saturating_add(100).min(first.saturating_add(500)));
        }
        self.request_reconcile();
        Ok(())
    }
    pub fn owned_event(&self, run_id: &RunId, event: OwnedEvent) -> bool {
        self.mailbox.post(run_id, Item::owned(event))
    }

    fn stop_all(&self) -> super::model::StopCapture {
        let cut = self.registry.stop_cut();
        self.retire_through(cut.epoch);
        self.maintenance_wake.notify_one();
        self.poll_wake.notify_one();
        cut
    }
    fn retire_through(&self, epoch: u64) {
        let mut s = self.state.lock().unwrap_or_else(|p| p.into_inner());
        let keys: Vec<_> = s
            .active
            .iter()
            .filter(|(_, run)| run.authority.epoch() <= epoch)
            .map(|(key, _)| key.clone())
            .collect();
        let mut removed = Vec::new();
        for key in keys {
            let run = s.active.remove(&key).expect("selected active run");
            if let Some(st) = s.status.get_mut(&key) {
                st.state = RunState::Backoff;
                st.next_retry_at = None;
                st.last_exit = Some(stopped_exit(
                    run.authority.run_id().clone(),
                    self.options.clock.utc_ms(),
                ));
            }
            removed.push(run);
        }
        let current = self.registry.epoch();
        if current <= epoch && !self.registry.is_live(current) {
            for st in s.status.values_mut() {
                st.next_retry_at = None;
            }
        }
        drop(s);
        for run in removed {
            self.cleanup(&run);
        }
        self.changed.send_modify(|v| *v = v.saturating_add(1));
    }
    pub(super) fn now(&self) -> u64 {
        self.options.clock.monotonic_ms()
    }
    pub(super) async fn reconcile(self: &Arc<Self>, epoch: u64, force: bool) -> Result<(), Error> {
        let force = {
            let mut state = self.state.lock().unwrap_or_else(|p| p.into_inner());
            if !self.registry.is_live(epoch) {
                return Err(Error::Stale);
            }
            state.roots_uncertain |= force;
            state.roots_uncertain
        };
        let pass = self.files.collect(epoch, force).await?;
        let (stop, keys) = {
            let mut s = self.state.lock().unwrap_or_else(|p| p.into_inner());
            if !self.registry.is_live(epoch) {
                return Err(Error::Stale);
            }
            let desired = pass.effective_desired(&s.desired);
            let mut stop = Vec::new();
            let old: Vec<_> = s.active.keys().cloned().collect();
            for key in old {
                let run = s.active[&key].clone();
                let matches = run.authority.is_current()
                    && desired.iter().any(|d| {
                        d.key == key
                            && d.decision == Decision::Eligible
                            && s.status.get(&key).is_some_and(|st| st.digest == d.digest)
                    });
                if !matches {
                    s.active.remove(&key);
                    if let Some(st) = s.status.get_mut(&key) {
                        let reason = run.requested_reason().unwrap_or(ExitReason::Stopped);
                        if reason != ExitReason::Stopped {
                            st.exited(reason, self.now().saturating_sub(run.started), self.now());
                        }
                        let mut exit = stopped_exit(
                            run.authority.run_id().clone(),
                            self.options.clock.utc_ms(),
                        );
                        exit.reason = reason;
                        st.last_exit = Some(exit);
                    }
                    self.registry.revoke(&key, run.authority.run_id());
                    stop.push(run);
                }
            }
            s.status
                .retain(|key, _| desired.iter().any(|d| &d.key == key));
            for d in &desired {
                let st = s
                    .status
                    .entry(d.key.clone())
                    .or_insert_with(|| Status::new(d.digest));
                if st.digest != d.digest || d.decision != Decision::Eligible {
                    st.reset(d.digest);
                }
                if pass.transient
                    && d.decision == Decision::Eligible
                    && !s.active.contains_key(&d.key)
                {
                    s.status.get_mut(&d.key).unwrap().state = RunState::Waiting;
                }
            }
            let keys = if pass.transient {
                Vec::new()
            } else {
                desired
                    .iter()
                    .filter(|d| d.decision == Decision::Eligible)
                    .map(|d| d.key.clone())
                    .collect()
            };
            s.approval_document = pass
                .approvals
                .available
                .then(|| pass.approvals.document.clone());
            s.approval_problem = if pass.approvals.available {
                None
            } else {
                Some(pass.approvals.problem.clone().unwrap_or_else(|| {
                    "extension approvals unavailable; project extensions require approval".into()
                }))
            };
            s.roots_uncertain = pass.saw_timeout;
            s.problems = pass.problems;
            s.retries.after_pass(pass.saw_timeout, false, self.now());
            s.desired = desired;
            (stop, keys)
        };
        // Revocation already happened. Parallel transport managers stop independently;
        // await completions only, with their existing bounded manager deadlines.
        for run in stop {
            self.cleanup(&run);
            run.process.request_stop();
            let report = run.process.wait().await;
            if process_complete(&report) {
                self.registry.child_finished(run.authority.run_id());
            }
        }
        for key in keys {
            if !self.registry.is_live(epoch) {
                return Err(Error::Stale);
            }
            let _ = self.start_one(epoch, &key).await;
        }
        if !pass.transient
            && !self.files.write_pending()
            && let Ok(candidates) = self.files.prune_candidates(epoch, &pass.approvals).await
            && let Some((root, id)) = candidates.into_iter().next()
        {
            let _ = self.start_prune(root, id);
        }
        self.changed.send_modify(|v| *v = v.saturating_add(1));
        if self.registry.is_live(epoch) {
            Ok(())
        } else {
            Err(Error::Stale)
        }
    }
    async fn prepare(&self, epoch: u64, d: &Desired, id: &RunId) -> Result<LaunchSpec, Error> {
        let d = d.clone();
        let options = self.options.clone();
        let run_id = id.as_str().to_owned();
        let operation = self
            .files
            .pool()
            .start(Duration::from_secs(2), move |ctx| {
                ctx.ensure_live()?;
                let result = (|| {
                    let e = &d.entry;
                    let cwd = if d.scope == crate::registration::Scope::Project {
                        PathBuf::from(
                            d.root
                                .as_deref()
                                .ok_or(PrepareError::AbsolutePathRequired)?,
                        )
                    } else {
                        e.cwd().map(PathBuf::from).unwrap_or(options.home_dir)
                    };
                    let context = launch::Context {
                        id: e.id().to_owned(),
                        scope: d.scope,
                        root: d.root.as_ref().map(PathBuf::from),
                        run_id,
                        server_url: options.server_url,
                    };
                    match options.resolver.select_checked(&d, ctx)? {
                        Executable::Native { program, args } => launch::prepare_native(
                            &program,
                            args,
                            &cwd,
                            &options.base_env,
                            &context,
                        ),
                        Executable::Javascript { script, args, node } => {
                            launch::prepare_javascript(
                                &script,
                                args,
                                &cwd,
                                &options.base_env,
                                &context,
                                node.as_deref(),
                            )
                        }
                    }
                })();
                ctx.ensure_live()?;
                Ok(result)
            })
            .map_err(|_| Error::Busy)?;
        let outcome = tokio::select! {biased;_=self.registry.aborted(epoch)=>return Err(Error::Stale),o=operation.wait()=>o};
        match outcome {
            Outcome::Finished(Ok(Ok(spec))) => Ok(spec),
            Outcome::Finished(Ok(Err(e))) => Err(Error::Prepare(e)),
            _ => Err(Error::Busy),
        }
    }
    async fn start_one(self: &Arc<Self>, epoch: u64, key: &str) -> Result<(), Error> {
        let d = {
            let s = self.state.lock().unwrap_or_else(|p| p.into_inner());
            if s.active.contains_key(key) {
                return Ok(());
            }
            let d = s
                .desired
                .iter()
                .find(|d| d.key == key && d.decision == Decision::Eligible)
                .cloned()
                .ok_or(Error::NotFound)?;
            if let Some(st) = s.status.get(key)
                && (matches!(st.state, RunState::Failed | RunState::Exited)
                    || st.next_retry_at.is_some_and(|at| at > self.now()))
            {
                return Ok(());
            }
            d
        };
        if self.registry.live_children() >= RUNS_MAX {
            self.status(epoch, key, RunState::OverLimit);
            return Err(Error::Limit);
        }
        if let Err(e) = self.files.recheck(epoch, &d).await {
            self.status(epoch, key, RunState::Waiting);
            return Err(e.into());
        }
        let id = RunId::new().map_err(|_| Error::Internal)?;
        let spec = match self.prepare(epoch, &d, &id).await {
            Ok(spec) => spec,
            Err(e) => {
                if matches!(e, Error::Prepare(_)) {
                    let mut state = self.state.lock().unwrap_or_else(|p| p.into_inner());
                    if self.registry.is_live(epoch)
                        && let Some(st) = state.status.get_mut(key)
                    {
                        st.exited(ExitReason::SpawnFailed, 0, self.now());
                        let mut exit = stopped_exit(id.clone(), self.options.clock.utc_ms());
                        exit.reason = ExitReason::SpawnFailed;
                        st.last_exit = Some(exit);
                    }
                } else {
                    self.status(epoch, key, RunState::Waiting);
                }
                return Err(e);
            }
        };
        if let Err(e) = self.files.recheck(epoch, &d).await {
            self.status(epoch, key, RunState::Waiting);
            return Err(e.into());
        }
        let run = {
            let mut s = self.state.lock().unwrap_or_else(|p| p.into_inner());
            if self.files.write_pending() {
                return Err(Error::Check(CheckError::WritePending));
            }
            if !s.desired.iter().any(|cur| {
                cur.key == key && cur.digest == d.digest && cur.decision == Decision::Eligible
            }) {
                return Err(Error::Stale);
            }
            let (authority, mut process) = match self.registry.admit(
                epoch,
                &d,
                id.clone(),
                spec,
                ReadLimits::standard(self.input.clone()),
            ) {
                Ok(r) => r,
                Err(e) => {
                    let st = s
                        .status
                        .entry(key.into())
                        .or_insert_with(|| Status::new(d.digest));
                    match e {
                        Error::Spawn(_) => {
                            st.exited(ExitReason::SpawnFailed, 0, self.now());
                            let mut exit = stopped_exit(id.clone(), self.options.clock.utc_ms());
                            exit.reason = ExitReason::SpawnFailed;
                            st.last_exit = Some(exit);
                        }
                        Error::Limit => st.state = RunState::OverLimit,
                        _ => {}
                    }
                    return Err(e);
                }
            };
            let stdout = process.take_stdout().expect("new piped process");
            let stderr = process.take_stderr().expect("new piped process");
            let context = RunContext::new(&d, authority.clone());
            let run = Arc::new(Run {
                process: Arc::new(process),
                authority,
                context,
                log: Mutex::new(LogBuffer::default()),
                notify: Arc::new(Notify::new()),
                reason: AtomicU8::new(0),
                cleaned: AtomicBool::new(false),
                started: self.now(),
            });
            self.mailbox
                .register(run.authority.run_id().clone(), run.notify.clone());
            s.active.insert(key.into(), run.clone());
            let st = s
                .status
                .entry(key.into())
                .or_insert_with(|| Status::new(d.digest));
            st.state = RunState::Running;
            st.next_retry_at = None;
            (run, stdout, stderr)
        };
        pump::attach(self.clone(), run.0, run.1, run.2);
        Ok(())
    }
    pub(super) fn finished(&self, run: &Run, report: process::ExitReport) {
        let key = run.authority.key().to_owned();
        self.registry.revoke(&key, run.authority.run_id());
        self.cleanup(run);
        if process_complete(&report) {
            self.registry.child_finished(run.authority.run_id());
        }
        let mut s = self.state.lock().unwrap_or_else(|p| p.into_inner());
        let current = s
            .active
            .get(&key)
            .is_some_and(|r| r.authority.run_id() == run.authority.run_id());
        let reason = if let Some(reason) = run.requested_reason() {
            reason
        } else if current
            && report.code == Some(0)
            && report.signal.is_none()
            && report.cause == process::Cause::Exited
        {
            ExitReason::Exited
        } else if current && report.cause != process::Cause::StopRequested {
            ExitReason::Crashed
        } else {
            ExitReason::Stopped
        };
        if current {
            s.active.remove(&key);
            self.registry.revoke(&key, run.authority.run_id());
            let now = self.now();
            if let Some(st) = s.status.get_mut(&key) {
                st.exited(reason, self.now().saturating_sub(run.started), now);
                st.last_exit = Some(last_exit(
                    run.authority.run_id().clone(),
                    reason,
                    &report,
                    self.options.clock.utc_ms(),
                ));
            }
        } else if let Some(exit) = s
            .status
            .get_mut(&key)
            .and_then(|s| s.last_exit.as_mut())
            .filter(|e| &e.run_id == run.authority.run_id())
        {
            exit.code = report.code;
            exit.signal = report.signal;
        }
        drop(s);
        self.capture_log(run);
        // Reclaimed slots can unblock other eligible registrations even when
        // this registration exited normally and has no backoff of its own.
        self.request_reconcile();
        self.changed.send_modify(|v| *v = v.saturating_add(1));
    }
    fn capture_log(&self, run: &Run) {
        let log = run.log.lock().unwrap_or_else(|p| p.into_inner()).snapshot();
        let mut s = self.state.lock().unwrap_or_else(|p| p.into_inner());
        if s.status
            .get(run.authority.key())
            .and_then(|s| s.last_exit.as_ref())
            .is_some_and(|e| &e.run_id == run.authority.run_id())
        {
            s.store_log(run.authority.key().into(), log);
        }
    }
    fn cleanup(&self, run: &Run) {
        if !run.cleaned.swap(true, Ordering::AcqRel) {
            self.capture_log(run);
            self.mailbox.remove(run.authority.run_id());
            let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                self.ports.stopped(&run.context)
            }));
        }
    }
    pub(super) fn fail_run(&self, run: &Run, reason: ExitReason) {
        let _ =
            run.reason
                .compare_exchange(0, reason as u8 + 1, Ordering::AcqRel, Ordering::Acquire);
        self.registry
            .revoke(run.authority.key(), run.authority.run_id());
        self.cleanup(run);
        run.process.request_stop();
    }
    fn status(&self, epoch: u64, key: &str, state: RunState) {
        let mut s = self.state.lock().unwrap_or_else(|p| p.into_inner());
        if self.registry.is_live(epoch)
            && let Some(st) = s.status.get_mut(key)
        {
            st.state = state;
        }
    }
}
impl Run {
    fn requested_reason(&self) -> Option<ExitReason> {
        let n = self.reason.load(Ordering::Acquire);
        if n == 0 {
            None
        } else {
            [
                ExitReason::Exited,
                ExitReason::Crashed,
                ExitReason::SpawnFailed,
                ExitReason::BadLines,
                ExitReason::NotReading,
                ExitReason::Stopped,
            ]
            .get((n - 1) as usize)
            .copied()
        }
    }
}
fn last_exit(run_id: RunId, reason: ExitReason, report: &process::ExitReport, ms: u64) -> LastExit {
    let ms = ms.min(253_402_300_799_999);
    LastExit {
        run_id,
        code: report.code,
        signal: report.signal,
        at: Timestamp::from_epoch_millis(ms).expect("clamped"),
        reason,
    }
}

fn process_complete(r: &process::ExitReport) -> bool {
    r.leader_reaped && !r.timed_out && !r.group_signal_error
}
fn stopped_exit(run_id: RunId, ms: u64) -> LastExit {
    let ms = ms.min(253_402_300_799_999);
    LastExit {
        run_id,
        code: None,
        signal: None,
        at: Timestamp::from_epoch_millis(ms).expect("clamped"),
        reason: ExitReason::Stopped,
    }
}

#[cfg(test)]
mod generation_tests {
    use super::*;
    #[tokio::test]
    async fn delayed_old_stop_cleanup_preserves_a_new_generation_child() {
        use std::os::unix::fs::{DirBuilderExt, PermissionsExt};
        let path = std::env::temp_dir().join(format!(
            "soda-controller-stop-generation-{}",
            RunId::new().unwrap().as_str()
        ));
        std::fs::DirBuilder::new()
            .mode(0o700)
            .create(&path)
            .unwrap();
        let file = path.join("extensions.json");
        std::fs::write(
            &file,
            r#"{"schema_version":1,"extensions":[{"id":"fixture","execution":{"kind":"native","program":"/bin/sleep","args":["60"]}}]}"#,
        )
        .unwrap();
        std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o600)).unwrap();
        let c = Controller::new(Options::new(path.clone(), path.clone(), path.clone())).unwrap();
        // Deterministic interleaving of the two actual stop phases: the old
        // stop has revoked its epoch; a later start fully admits a new child.
        c.start().await.unwrap();
        let old_id = c.snapshot()[0].run_id.clone().unwrap();
        let cut = c.shared.registry.stop_cut();
        assert_eq!(cut.completions.len(), 1);
        c.start().await.unwrap();
        assert_ne!(c.snapshot()[0].run_id.as_ref(), Some(&old_id));
        let id = c.snapshot()[0].run_id.clone().unwrap();
        c.shared.retire_through(cut.epoch);
        c.shared
            .status(cut.epoch, "user:fixture", RunState::Waiting);
        let after = c.snapshot();
        let report = c.stop().await;
        drop(c);
        std::fs::remove_dir_all(path).unwrap();
        assert!(report.complete);
        assert_eq!(after[0].run_id.as_ref(), Some(&id));
        assert_eq!(after[0].state, RunState::Running);
    }
}

#[cfg(test)]
mod retained_log_tests {
    use super::*;
    fn controller() -> Controller {
        use crate::{
            registration::{Entry, Scope},
            trust::fingerprint,
        };
        let root = std::env::temp_dir();
        let c = Controller::new(Options::new(root.clone(), root.clone(), root)).unwrap();
        let mut state = c.shared.state.lock().unwrap();
        for i in 0..40 {
            let entry = Entry::from_value(serde_json::json!({"id":format!("fixture{i}"),"execution":{"kind":"native","program":"/fixture"}}), Scope::User).unwrap();
            state.desired.push(Desired {
                key: format!("user:fixture{i}"),
                digest: fingerprint(None, &entry).unwrap(),
                entry,
                scope: Scope::User,
                root: None,
                config_path: PathBuf::new(),
                decision: Decision::Eligible,
                disabled_by_user: false,
                group_writable: false,
            });
        }
        drop(state);
        c
    }
    #[test]
    fn retained_logs_obey_total_byte_budget_and_report_evicted_lines() {
        let c = controller();
        let mut state = c.shared.state.lock().unwrap();
        for i in 0..12 {
            state.store_log(
                format!("user:fixture{i}"),
                LogSnapshot {
                    lines: vec!["A".repeat(4096); 200],
                    dropped: 7,
                },
            );
        }
        assert!(state.log_bytes <= 8 * 1024 * 1024);
        assert_eq!(state.logs.len(), 10);
        drop(state);
        let old = c.log("user:fixture0").unwrap();
        assert!(old.lines.is_empty());
        assert_eq!(old.dropped, 207);
    }
    #[test]
    fn reading_a_retained_log_updates_lru_and_count_never_exceeds_32() {
        let c = controller();
        {
            let mut state = c.shared.state.lock().unwrap();
            for i in 0..32 {
                state.store_log(
                    format!("user:fixture{i}"),
                    LogSnapshot {
                        lines: vec![i.to_string()],
                        dropped: 0,
                    },
                );
            }
        }
        assert_eq!(c.log("user:fixture0").unwrap().lines, vec!["0"]);
        {
            let mut state = c.shared.state.lock().unwrap();
            state.store_log(
                "user:fixture32".into(),
                LogSnapshot {
                    lines: vec!["32".into()],
                    dropped: 0,
                },
            );
            assert_eq!(state.logs.len(), 32);
        }
        assert_eq!(c.log("user:fixture0").unwrap().lines, vec!["0"]);
        let old = c.log("user:fixture1").unwrap();
        assert!(old.lines.is_empty());
        assert_eq!(old.dropped, 1);
    }
}

impl Shared {
    pub(super) fn isolate(&self, epoch: u64, predicate: impl Fn(&Desired) -> bool) {
        let removed = {
            let mut state = self.state.lock().unwrap_or_else(|p| p.into_inner());
            if !self.registry.is_live(epoch) {
                return;
            }
            let keys: Vec<_> = state
                .desired
                .iter()
                .filter(|d| predicate(d))
                .map(|d| d.key.clone())
                .collect();
            let mut removed = Vec::new();
            for key in keys {
                if let Some(run) = state.active.remove(&key) {
                    self.registry.revoke(&key, run.authority.run_id());
                    if let Some(status) = state.status.get_mut(&key) {
                        status.reset(status.digest);
                        status.last_exit = Some(stopped_exit(
                            run.authority.run_id().clone(),
                            self.options.clock.utc_ms(),
                        ));
                    }
                    removed.push(run);
                }
            }
            removed
        };
        for run in removed {
            self.cleanup(&run);
            run.process.request_stop();
        }
        self.changed.send_modify(|v| *v = v.saturating_add(1));
    }
    pub(super) fn request_reconcile(&self) {
        self.dirty.store(true, Ordering::Release);
        self.maintenance_wake.notify_one();
    }
    fn ensure_maintenance(self: &Arc<Self>) {
        if self.maintenance_started.swap(true, Ordering::AcqRel) {
            self.maintenance_wake.notify_one();
            self.poll_wake.notify_one();
            return;
        }
        let weak = Arc::downgrade(self);
        let wake = self.maintenance_wake.clone();
        tokio::spawn(async move {
            loop {
                let delay = {
                    let Some(shared) = weak.upgrade() else {
                        return;
                    };
                    if shared.users.load(Ordering::Acquire) == 0 {
                        return;
                    }
                    if !shared.registry.is_live(shared.registry.epoch()) {
                        None
                    } else {
                        let _ = shared.maintain().await;
                        let state = shared.state.lock().unwrap_or_else(|p| p.into_inner());
                        let now = shared.now();
                        let at = state
                            .status
                            .values()
                            .filter_map(|s| s.next_retry_at)
                            .chain(state.retries.next_at)
                            .chain(state.panes_due)
                            .chain([state.next_scope])
                            .min()
                            .unwrap_or(now.saturating_add(2000));
                        Some(
                            if shared.dirty.load(Ordering::Acquire) || shared.files.write_pending()
                            {
                                Duration::from_millis(50)
                            } else {
                                Duration::from_millis(at.saturating_sub(now).clamp(50, 2000))
                            },
                        )
                    }
                };
                tokio::select! { _=driver_sleep(delay)=>{}, _=wake.notified()=>{} }
            }
        });
        // One independent poll path; stopped controllers wait only for notification.
        let weak = Arc::downgrade(self);
        let wake = self.poll_wake.clone();
        tokio::spawn(async move {
            loop {
                let delay = {
                    let Some(shared) = weak.upgrade() else {
                        return;
                    };
                    if shared.users.load(Ordering::Acquire) == 0 {
                        return;
                    }
                    if !shared.registry.is_live(shared.registry.epoch()) {
                        None
                    } else {
                        shared.poll_approvals(false).await;
                        let state = shared.state.lock().unwrap_or_else(|p| p.into_inner());
                        Some(Duration::from_millis(
                            state.next_poll.saturating_sub(shared.now()).clamp(50, 5000),
                        ))
                    }
                };
                tokio::select! { _=driver_sleep(delay)=>{}, _=wake.notified()=>{} }
            }
        });
    }
    async fn maintain(self: &Arc<Self>) -> Result<(), Error> {
        let _permit = self.operations.try_acquire().map_err(|_| Error::Busy)?;
        self.maintenance_pass().await
    }
    async fn maintenance_pass(self: &Arc<Self>) -> Result<(), Error> {
        let epoch = self.registry.epoch();
        if !self.registry.is_live(epoch) || self.files.write_pending() {
            return Ok(());
        }
        let now = self.now();
        let pane_ids: Vec<_> = {
            let mut state = self.state.lock().unwrap_or_else(|p| p.into_inner());
            if state.panes_due.is_some_and(|at| at <= now) {
                state.panes_due = None;
                state.panes_first = None;
                state
                    .active
                    .values()
                    .map(|r| r.authority.run_id().clone())
                    .collect()
            } else {
                Vec::new()
            }
        };
        for id in pane_ids {
            self.mailbox.panes(&id);
        }
        let (due, runs) = {
            let mut state = self.state.lock().unwrap_or_else(|p| p.into_inner());
            let retry = state.retries.next_at.is_some_and(|at| at <= now);
            if retry {
                state.retries.next_at = None;
            }
            let backoff = state
                .status
                .values()
                .any(|s| s.next_retry_at.is_some_and(|at| at <= now));
            let runs = if state.next_scope <= now {
                state.next_scope = now.saturating_add(2000);
                state.active.values().cloned().collect::<Vec<_>>()
            } else {
                Vec::new()
            };
            (
                self.dirty.swap(false, Ordering::AcqRel) || retry || backoff,
                runs,
            )
        };
        for run in runs {
            if !run.authority.is_current() {
                continue;
            }
            let owned = self.ports.owned_panes(&run.context);
            if owned.len() > 16 {
                self.fail_run(&run, ExitReason::NotReading);
                continue;
            }
            for pane in owned {
                if !is_uuid(&pane) || run.authority.with_pane(&pane, || ()).is_err() {
                    self.ports.close_owned(&run.context, &pane);
                }
            }
        }
        if due {
            self.reconcile(epoch, false).await?;
        }
        Ok(())
    }
    async fn poll_approvals(self: &Arc<Self>, force: bool) {
        let Ok(_permit) = self.polling.try_acquire() else {
            return;
        };
        let epoch = self.registry.epoch();
        if !self.registry.is_live(epoch) {
            return;
        }
        {
            let mut state = self.state.lock().unwrap_or_else(|p| p.into_inner());
            if !force && state.next_poll > self.now() {
                return;
            }
            state.next_poll = self.now().saturating_add(5000);
        }
        let signature = self
            .files
            .read(epoch, self.files.approvals().signature())
            .await
            .ok()
            .flatten();
        let changed = {
            let mut state = self.state.lock().unwrap_or_else(|p| p.into_inner());
            if !self.registry.is_live(epoch) {
                return;
            }
            let changed = signature != state.signature
                || !matches!(signature, Some(crate::store::Signature::Present(_)));
            state.signature = signature;
            changed
        };
        if !changed {
            return;
        }
        let approvals = self
            .files
            .read(epoch, self.files.approvals().load())
            .await
            .ok()
            .flatten();
        let removed = {
            let mut state = self.state.lock().unwrap_or_else(|p| p.into_inner());
            if !self.registry.is_live(epoch) {
                return;
            }
            let keys: Vec<_> = state
                .desired
                .iter()
                .filter(|d| {
                    d.scope == crate::registration::Scope::Project
                        && !approvals.as_ref().is_some_and(|a| {
                            matches!(
                                a.document.lookup(
                                    d.root.as_deref().unwrap_or(""),
                                    d.entry.id(),
                                    d.digest
                                ),
                                crate::trust::Lookup::Approved
                            )
                        })
                })
                .map(|d| d.key.clone())
                .collect();
            let mut removed = Vec::new();
            for key in keys {
                if let Some(run) = state.active.remove(&key) {
                    self.registry.revoke(&key, run.authority.run_id());
                    if let Some(status) = state.status.get_mut(&key) {
                        status.state = RunState::Waiting;
                        status.last_exit = Some(stopped_exit(
                            run.authority.run_id().clone(),
                            self.options.clock.utc_ms(),
                        ));
                    }
                    removed.push(run);
                }
            }
            removed
        };
        for run in removed {
            self.cleanup(&run);
            run.process.request_stop();
        }
        self.request_reconcile();
    }
}
impl Controller {
    /// Deterministic maintenance hook; the same finite paths are driven in background.
    pub async fn maintain_once(&self) -> Result<(), Error> {
        let _permit = self
            .shared
            .operations
            .try_acquire()
            .map_err(|_| Error::Busy)?;
        self.shared.poll_approvals(true).await;
        self.shared.maintenance_pass().await
    }
}

#[cfg(test)]
mod write_tracking_tests {
    use super::*;
    use crate::controller::actions::WriteProgress;
    use crate::store::{WriteOperation, WriteReport};
    fn controller() -> Controller {
        let root = std::env::temp_dir();
        Controller::new(Options::new(root.clone(), root.clone(), root)).unwrap()
    }
    #[tokio::test]
    async fn stop_captures_and_cancels_exact_write_but_retains_slot_until_worker_settles() {
        let c = controller();
        c.shared.registry.begin().unwrap();
        let pool = c.shared.files.pool().clone();
        let (entered, ready) = tokio::sync::oneshot::channel();
        let (release, gate) = std::sync::mpsc::channel();
        let ticket = c
            .shared
            .start_write(|| {
                let op = pool
                    .start(Duration::from_secs(10), move |ctx| {
                        let _ = entered.send(());
                        let _ = gate.recv();
                        ctx.ensure_live()?;
                        Ok(Ok(WriteReport { changed: true }))
                    })
                    .unwrap();
                Ok(WriteOperation::from_test_operation(op))
            })
            .unwrap();
        ready.await.unwrap();
        let cut = c.shared.stop_all();
        let captured = cut.write.unwrap();
        assert_eq!(captured.id(), ticket.id());
        tokio::task::yield_now().await;
        let retained = c.shared.files.write_pending();
        let resources = c.resources();
        c.shared.registry.begin().unwrap();
        let second = c
            .shared
            .start_write(|| panic!("occupied slot must reject before starting work"));
        let _ = release.send(());
        let progress = timeout_ticket(&ticket).await;
        assert!(retained);
        assert_eq!(resources.io_workers, 1);
        assert_eq!(resources.controlled_children, 0);
        assert_eq!(resources.write.as_ref().map(|t| t.id()), Some(ticket.id()));
        assert!(matches!(
            second,
            Err(Error::Check(CheckError::WritePending))
        ));
        assert!(
            matches!(progress, WriteProgress::Cancelled(s) if s.effect == sodashitsu_persist::TargetEffect::None)
        );
        assert!(!c.shared.files.write_pending());
        assert!(c.pending_write().is_none());
        assert_eq!(pool.in_flight(), 0);
    }
    #[tokio::test]
    async fn dropping_caller_ticket_does_not_cancel_admitted_intent() {
        let c = controller();
        c.shared.registry.begin().unwrap();
        let pool = c.shared.files.pool().clone();
        let (entered, ready) = tokio::sync::oneshot::channel();
        let (release, gate) = std::sync::mpsc::channel();
        let written = Arc::new(AtomicBool::new(false));
        let done = written.clone();
        let ticket = c
            .shared
            .start_write(|| {
                let op = pool
                    .start(Duration::from_secs(10), move |ctx| {
                        let _ = entered.send(());
                        let _ = gate.recv();
                        ctx.ensure_live()?;
                        done.store(true, Ordering::Release);
                        Ok(Ok(WriteReport { changed: true }))
                    })
                    .unwrap();
                Ok(WriteOperation::from_test_operation(op))
            })
            .unwrap();
        ready.await.unwrap();
        drop(ticket);
        let tracked = c.pending_write().unwrap();
        let _ = release.send(());
        assert!(matches!(
            timeout_ticket(&tracked).await,
            WriteProgress::Finished(Ok(_))
        ));
        assert!(written.load(Ordering::Acquire));
        assert!(c.pending_write().is_none());
    }
    #[tokio::test(start_paused = true)]
    async fn deadline_reports_uncertainty_and_retains_worker_until_cleanup() {
        let c = controller();
        c.shared.registry.begin().unwrap();
        let pool = c.shared.files.pool().clone();
        let (entered, ready) = tokio::sync::oneshot::channel();
        let (release, gate) = std::sync::mpsc::channel();
        let ticket = c
            .shared
            .start_write(|| {
                let op = pool
                    .start(Duration::from_secs(2), move |ctx| {
                        let _ = entered.send(());
                        let _ = gate.recv();
                        ctx.ensure_live()?;
                        Ok(Ok(WriteReport { changed: true }))
                    })
                    .unwrap();
                Ok(WriteOperation::from_test_operation(op))
            })
            .unwrap();
        ready.await.unwrap();
        tokio::task::yield_now().await;
        tokio::time::advance(Duration::from_secs(2)).await;
        for _ in 0..20 {
            tokio::task::yield_now().await;
            if ticket.progress() == WriteProgress::Uncertain {
                break;
            }
        }
        let uncertain = ticket.progress();
        let retained = c.shared.files.write_pending();
        let _ = release.send(());
        let result = timeout_ticket(&ticket).await;
        assert_eq!(uncertain, WriteProgress::Uncertain);
        assert!(retained);
        assert!(matches!(result, WriteProgress::TimedOut(_)));
        assert!(!c.shared.files.write_pending());
    }
    async fn timeout_ticket(ticket: &super::super::actions::WriteTicket) -> WriteProgress {
        tokio::time::timeout(Duration::from_secs(3), ticket.wait())
            .await
            .unwrap()
    }
}

#[cfg(test)]
mod maintenance_race_tests {
    use super::super::ports::{BusinessError, Features, HandlerFuture};
    use super::*;
    struct CleanupGate {
        base: NoServices,
        entered: Mutex<Option<tokio::sync::oneshot::Sender<()>>>,
        release: Mutex<std::sync::mpsc::Receiver<()>>,
    }
    impl Ports for CleanupGate {
        fn features(&self, c: &RunContext) -> Result<Features, BusinessError> {
            self.base.features(c)
        }
        fn handle<'a>(
            &'a self,
            c: &'a RunContext,
            r: &'a crate::request::Request,
        ) -> HandlerFuture<'a> {
            self.base.handle(c, r)
        }
        fn stopped(&self, _: &RunContext) {
            if let Some(tx) = self.entered.lock().unwrap().take() {
                let _ = tx.send(());
                let _ = self.release.lock().unwrap().recv();
            }
        }
    }
    #[tokio::test]
    async fn reconcile_during_bad_line_cleanup_preserves_failure_reason_and_backoff() {
        use std::os::unix::fs::{DirBuilderExt, PermissionsExt};
        let root = std::env::temp_dir().join(format!(
            "soda-controller-cleanup-race-{}",
            RunId::new().unwrap().as_str()
        ));
        std::fs::DirBuilder::new()
            .mode(0o700)
            .create(&root)
            .unwrap();
        let config = root.join("extensions.json");
        std::fs::write(
            &config,
            r#"{"schema_version":1,"extensions":[{"id":"fixture","execution":{"kind":"native","program":"/bin/sleep","args":["60"]}}]}"#,
        )
        .unwrap();
        std::fs::set_permissions(&config, std::fs::Permissions::from_mode(0o600)).unwrap();
        let (tx, ready) = tokio::sync::oneshot::channel();
        let (release, rx) = std::sync::mpsc::channel();
        struct Frozen;
        impl Clock for Frozen {
            fn monotonic_ms(&self) -> u64 {
                0
            }
            fn utc_ms(&self) -> u64 {
                0
            }
        }
        let mut options = Options::new(root.clone(), root.clone(), root.clone());
        options.clock = Arc::new(Frozen);
        let c = Controller::with_ports(
            options,
            Arc::new(CleanupGate {
                base: NoServices::new().unwrap(),
                entered: Mutex::new(Some(tx)),
                release: Mutex::new(rx),
            }),
        )
        .unwrap();
        c.start().await.unwrap();
        let permit = c.shared.operations.acquire().await.unwrap();
        let run = c.shared.state.lock().unwrap().active["user:fixture"].clone();
        let shared = c.shared.clone();
        let failure = std::thread::spawn(move || shared.fail_run(&run, ExitReason::BadLines));
        ready.await.unwrap();
        let result = c.shared.reconcile(c.shared.registry.epoch(), false).await;
        let view = c.snapshot().remove(0);
        let _ = release.send(());
        failure.join().unwrap();
        drop(permit);
        assert!(c.stop().await.complete);
        drop(c);
        std::fs::remove_dir_all(root).unwrap();
        result.unwrap();
        assert_eq!(view.last_exit.unwrap().reason, ExitReason::BadLines);
        assert_eq!(view.failures, 1);
        assert_eq!(view.state, RunState::Backoff);
    }
}

async fn driver_sleep(delay: Option<Duration>) {
    match delay {
        Some(delay) => tokio::time::sleep(delay).await,
        None => std::future::pending().await,
    }
}

#[cfg(test)]
mod weak_link_tests {
    use super::*;
    fn controller() -> Controller {
        let private =
            std::env::temp_dir().join(format!("soda-link-{}", RunId::new().unwrap().as_str()));
        Controller::new(Options::new(
            private.join("state"),
            private.join("session"),
            private,
        ))
        .unwrap()
    }
    fn event() -> OwnedEvent {
        OwnedEvent::from_value(serde_json::json!({"type":"display.closed",
            "paneId":"11111111-1111-4111-8111-111111111111","name":"x",
            "displayId":"22222222-2222-4222-8222-222222222222",
            "version":"33333333-3333-4333-8333-333333333333",
            "reason":"closed","at":"2026-11-16T00:00:00.000Z"}))
        .unwrap()
    }
    #[test]
    fn weak_link_shares_publication_and_bounded_mailbox_without_counting_as_user() {
        let c = controller();
        let before = Arc::strong_count(&c.shared);
        let link = c.link();
        assert_eq!(Arc::strong_count(&c.shared), before);
        assert_eq!(c.shared.users.load(Ordering::Relaxed), 1);
        link.publish_snapshot(SessionSnapshot::default()).unwrap();
        c.publish_snapshot(SessionSnapshot::default()).unwrap();
        let run = RunId::new().unwrap();
        c.shared
            .mailbox
            .register(run.clone(), Arc::new(Notify::new()));
        for _ in 0..16 {
            assert!(link.owned_event(&run, event()));
            assert!(c.owned_event(&run, event()));
        }
        assert!(!link.owned_event(&run, event()));
        assert!(!c.owned_event(&run, event()));
        c.stop_now();
        assert!(link.publish_snapshot(SessionSnapshot::default()).is_err());
        assert!(c.publish_snapshot(SessionSnapshot::default()).is_err());
        c.shared.mailbox.remove(&run);
    }
    #[test]
    fn last_user_drop_revokes_weak_link_even_when_worker_retains_shared() {
        let c = controller();
        let link = c.link();
        let worker = c.shared.clone();
        let run = RunId::new().unwrap();
        worker
            .mailbox
            .register(run.clone(), Arc::new(Notify::new()));
        let clone = c.clone();
        drop(c);
        assert!(link.owned_event(&run, event()));
        drop(clone);
        assert_eq!(worker.users.load(Ordering::Relaxed), 0);
        assert!(!link.owned_event(&run, event()));
        assert!(link.publish_snapshot(SessionSnapshot::default()).is_err());
        drop(worker);
        assert!(link.shared.upgrade().is_none());
        assert!(!link.owned_event(&run, event()));
        assert!(link.publish_snapshot(SessionSnapshot::default()).is_err());
    }
}
