#[cfg(target_os = "linux")]
use super::agent_summary::record::{
    FILE_LIMIT as SUMMARY_FILE_LIMIT, Key as SummaryKey, Record as SummaryRecord,
    SourceKey as SummarySourceKey,
};
#[cfg(target_os = "linux")]
use super::lifecycle::RunSendGate;
use super::{Error, Result, lifecycle::Clients};
use crate::auth::{self, AuthData, AuthStorage, StorageFuture};
use sodashitsu_domain::SessionDocument;
use sodashitsu_persist::{
    Kind, TargetEffect,
    atomic::PreparedWrite,
    file::{self, BoundedFile, Identity, ParentDir, ReadPolicy},
    operation::{Context, Operation, OperationPool, Outcome},
};
use std::{
    path::{Path, PathBuf},
    sync::Arc,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

const IO_TIMEOUT: Duration = Duration::from_secs(5);
#[cfg(target_os = "linux")]
const SCHEDULE_FILE: &str = "schedules.json";
#[cfg(target_os = "linux")]
const REMINDERS_FILE: &str = "desktop-reminders.json";
#[cfg(target_os = "linux")]
const NOTIFICATIONS_FILE: &str = "notifications.json";
#[cfg(target_os = "linux")]
const GRAPH_LINKS_FILE: &str = "graph-links.json";
#[cfg(target_os = "linux")]
pub(super) enum NotificationGuard {
    Current(super::panes::ObservedNotice),
    Reply(Arc<super::panes::NotificationWrite>, Instant),
}
struct ServerLease {
    directory: PathBuf,
    identity: Identity,
    #[cfg(target_os = "linux")]
    lock: nix::fcntl::Flock<std::fs::File>,
    #[cfg(target_os = "windows")]
    _lock: std::fs::File,
}
#[cfg(test)]
struct PausedSave {
    entered: tokio::sync::oneshot::Sender<()>,
    release: std::sync::mpsc::Receiver<()>,
}
#[cfg(all(test, target_os = "linux"))]
enum GraphLinksSave {
    Pause { gate: PausedSave, reject: bool },
    Reject,
    LoseResult,
}
impl ServerLease {
    #[cfg(target_os = "linux")]
    fn acquire(ctx: &Context, path: &Path) -> Result<Self> {
        use nix::fcntl::{Flock, FlockArg, OFlag};
        use std::{
            fs::OpenOptions,
            os::unix::fs::{MetadataExt, OpenOptionsExt},
        };
        match std::fs::symlink_metadata(path) {
            Ok(meta) if meta.file_type().is_symlink() => return Err(Error::InvalidState),
            Ok(_) => (),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => (),
            Err(_) => return Err(Error::Persistence),
        }
        let parent = ParentDir::create_private(ctx, path).map_err(|_| Error::Persistence)?;
        let directory = parent.path().to_owned();
        let meta = file::metadata(ctx, &directory).map_err(|_| Error::Persistence)?;
        if meta.mode & 0o077 != 0 {
            return Err(Error::InvalidState);
        }
        let lock = OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .mode(0o600)
            .custom_flags((OFlag::O_NOFOLLOW | OFlag::O_NONBLOCK | OFlag::O_CLOEXEC).bits())
            .open(directory.join("server.lock"))
            .map_err(|_| Error::Persistence)?;
        let lock_meta = lock.metadata().map_err(|_| Error::Persistence)?;
        if !lock_meta.is_file()
            || lock_meta.uid() != meta.uid
            || lock_meta.mode() & 0o077 != 0
            || lock_meta.nlink() != 1
        {
            return Err(Error::InvalidState);
        }
        let lock = Flock::lock(lock, FlockArg::LockExclusiveNonblock).map_err(|(_, e)| {
            if e == nix::errno::Errno::EWOULDBLOCK {
                Error::StateInUse
            } else {
                Error::Persistence
            }
        })?;
        parent.verify_current(ctx).map_err(|_| Error::Persistence)?;
        let lease = Self {
            directory,
            identity: parent.identity(),
            lock,
        };
        lease.parent(ctx)?;
        Ok(lease)
    }
    #[cfg(target_os = "windows")]
    fn acquire(ctx: &Context, path: &Path) -> Result<Self> {
        use std::{fs::OpenOptions, os::windows::fs::OpenOptionsExt};
        match std::fs::symlink_metadata(path) {
            Ok(meta) if meta.file_type().is_symlink() => return Err(Error::InvalidState),
            Ok(_) => (),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => (),
            Err(_) => return Err(Error::Persistence),
        }
        let parent = ParentDir::create_private(ctx, path).map_err(|_| Error::Persistence)?;
        let directory = parent.path().to_owned();
        let lock = OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .share_mode(0)
            .open(directory.join("server.lock"))
            .map_err(|e| {
                if e.raw_os_error() == Some(32) || e.raw_os_error() == Some(33) {
                    Error::StateInUse
                } else {
                    Error::Persistence
                }
            })?;
        parent.verify_current(ctx).map_err(|_| Error::Persistence)?;
        let lease = Self {
            directory,
            identity: parent.identity(),
            _lock: lock,
        };
        lease.parent(ctx)?;
        Ok(lease)
    }
    #[cfg(not(any(target_os = "linux", target_os = "windows")))]
    fn acquire(_: &Context, _: &Path) -> Result<Self> {
        Err(Error::Unsupported)
    }
    fn parent<'a>(&self, ctx: &'a Context) -> Result<ParentDir<'a>> {
        let parent = ParentDir::open(ctx, &self.directory).map_err(|_| Error::Persistence)?;
        let meta = file::metadata(ctx, parent.path()).map_err(|_| Error::Persistence)?;
        if parent.identity() != self.identity || meta.mode & 0o077 != 0 {
            return Err(Error::InvalidState);
        }
        #[cfg(target_os = "linux")]
        {
            use std::os::unix::fs::MetadataExt;
            let held = self.lock.metadata().map_err(|_| Error::Persistence)?;
            let current = std::fs::symlink_metadata(self.directory.join("server.lock"))
                .map_err(|_| Error::Persistence)?;
            if !current.is_file()
                || current.dev() != held.dev()
                || current.ino() != held.ino()
                || current.nlink() != 1
                || current.mode() & 0o077 != 0
            {
                return Err(Error::InvalidState);
            }
        }
        Ok(parent)
    }
}
async fn settle<T>(operation: Operation<Result<T>>) -> Result<T> {
    match operation.wait().await {
        Outcome::Finished(result) => result.map_err(|_| Error::Persistence)?,
        Outcome::CommitInProgress(pending) => {
            pending.wait().await.map_err(|_| Error::Persistence)?
        }
        Outcome::Cancelled(monitor) | Outcome::TimedOut(monitor) => {
            monitor.settled().await;
            Err(Error::Persistence)
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct DomainSave {
    pub effect: TargetEffect,
    pub cleanup_incomplete: bool,
    pub unchanged_verified: bool,
    pub result: Result<()>,
}
async fn settle_domain(operation: Operation<Result<()>>) -> DomainSave {
    let monitor = operation.cancellation();
    let result = match operation.wait().await {
        Outcome::Finished(result) => result.map_err(|_| Error::Persistence).and_then(|r| r),
        Outcome::CommitInProgress(pending) => pending
            .wait()
            .await
            .map_err(|_| Error::Persistence)
            .and_then(|r| r),
        Outcome::Cancelled(_) | Outcome::TimedOut(_) => Err(Error::Persistence),
    };
    let actual = monitor.settled().await;
    DomainSave {
        effect: actual.effect,
        cleanup_incomplete: actual.cleanup_incomplete,
        unchanged_verified: false,
        result,
    }
}
// Fields drop in declaration order: retain the monitored slot until files/lease
// and the owned report have been reclaimed, including after caller cancellation.
struct DomainOwner {
    files: StateFiles,
    _permit: tokio::sync::OwnedSemaphorePermit,
}
#[derive(Clone)]
pub(super) struct StateFiles {
    lease: Arc<ServerLease>,
    pub pool: OperationPool,
    pub(super) workspace_write: Arc<tokio::sync::Semaphore>,
    writer: Arc<tokio::sync::Mutex<()>>,
    domain_monitors: Arc<tokio::sync::Semaphore>,
    namespace_checks: Arc<tokio::sync::Semaphore>,
    clients: Arc<Clients>,
    #[cfg(test)]
    pause: Arc<std::sync::Mutex<Option<PausedSave>>>,
    #[cfg(test)]
    domain_pause: Arc<std::sync::Mutex<Option<PausedSave>>>,
    #[cfg(all(test, target_os = "linux"))]
    schedule_pause: Arc<std::sync::Mutex<Option<PausedSave>>>,
    #[cfg(all(test, target_os = "linux"))]
    fail_notification_replace: Arc<std::sync::atomic::AtomicBool>,
    #[cfg(all(test, target_os = "linux"))]
    fail_notification_after_replace: Arc<std::sync::atomic::AtomicBool>,
    #[cfg(all(test, target_os = "linux"))]
    fail_summary_after_replace: Arc<std::sync::atomic::AtomicBool>,
    #[cfg(all(test, target_os = "linux"))]
    graph_links_save: Arc<std::sync::Mutex<Option<GraphLinksSave>>>,
    #[cfg(all(test, target_os = "linux"))]
    reminder_save_control: Arc<std::sync::atomic::AtomicU8>,
    #[cfg(all(test, target_os = "linux"))]
    reminder_pause: Arc<std::sync::Mutex<Option<PausedSave>>>,
    #[cfg(all(test, target_os = "linux"))]
    graph_arrangement_compute: Arc<std::sync::Mutex<Option<PausedSave>>>,
    #[cfg(all(test, target_os = "linux"))]
    graph_arrangement_budget: Arc<std::sync::atomic::AtomicUsize>,
    #[cfg(test)]
    domain_prepared_pause: Arc<std::sync::Mutex<Option<PausedSave>>>,
    #[cfg(test)]
    domain_commit_pause: Arc<std::sync::Mutex<Option<PausedSave>>>,
    #[cfg(test)]
    domain_publish_pause: Arc<std::sync::Mutex<Option<PublishPause>>>,
    #[cfg(test)]
    recovery_read_pause: Arc<std::sync::Mutex<Option<PausedSave>>>,
    #[cfg(test)]
    operator_routing_pauses: Arc<std::sync::Mutex<[Option<PublishPause>; 2]>>,
}
#[cfg(test)]
#[derive(Clone, Copy)]
pub(super) enum OperatorRoutingPoint {
    BeforeRelease,
    BeforeDrain,
}
#[cfg(test)]
type PublishPause = (
    tokio::sync::oneshot::Sender<()>,
    tokio::sync::oneshot::Receiver<()>,
);
impl StateFiles {
    /// Used only after an actual current-root validation failed. Call outside
    /// Auth/Clients/Source guards, never for a malformed or unauthorized peer.
    pub(in crate::runtime) fn invalidate_namespace(&self) {
        self.clients.fault();
    }
    pub(in crate::runtime) fn reserve_namespace_check(
        &self,
    ) -> Result<tokio::sync::OwnedSemaphorePermit> {
        self.namespace_checks
            .clone()
            .try_acquire_owned()
            .map_err(|_| Error::Busy)
    }
    /// Preferencesは既存lease/同Contextを検査し、public effectを保つ専用IOを所有する。
    pub(in crate::runtime) fn checked_parent<'a>(&self, ctx: &'a Context) -> Result<ParentDir<'a>> {
        self.lease.parent(ctx)
    }

    #[cfg(test)]
    pub(super) async fn before_domain_publish(&self) {
        let gate = self.domain_publish_pause.lock().unwrap().take();
        if let Some((entered, release)) = gate {
            let _ = entered.send(());
            let _ = release.await;
        }
    }
    #[cfg(test)]
    pub(super) fn pause_next_domain_publication(
        &self,
    ) -> (
        tokio::sync::oneshot::Receiver<()>,
        tokio::sync::oneshot::Sender<()>,
    ) {
        let (entered, published) = tokio::sync::oneshot::channel();
        let (resume, gate) = tokio::sync::oneshot::channel();
        assert!(
            self.domain_publish_pause
                .lock()
                .unwrap()
                .replace((entered, gate))
                .is_none()
        );
        (published, resume)
    }
    #[cfg(test)]
    pub(super) fn pause_operator_routing(
        &self,
        point: OperatorRoutingPoint,
    ) -> (
        tokio::sync::oneshot::Receiver<()>,
        tokio::sync::oneshot::Sender<()>,
    ) {
        let (entered, observed) = tokio::sync::oneshot::channel();
        let (resume, release) = tokio::sync::oneshot::channel();
        assert!(
            self.operator_routing_pauses.lock().unwrap()[point as usize]
                .replace((entered, release))
                .is_none()
        );
        (observed, resume)
    }

    #[cfg(test)]
    pub(super) async fn operator_routing_gate(&self, point: OperatorRoutingPoint) {
        let gate = self.operator_routing_pauses.lock().unwrap()[point as usize].take();
        if let Some((entered, release)) = gate {
            let _ = entered.send(());
            let _ = release.await;
        }
    }
    pub(super) fn in_flight(&self) -> usize {
        self.pool.in_flight()
            + (2 - self.domain_monitors.available_permits())
            + (8 - self.namespace_checks.available_permits())
    }
    pub(super) fn directory(&self) -> &Path {
        &self.lease.directory
    }
    #[cfg(target_os = "linux")]
    pub(super) fn directory_identity(&self) -> Identity {
        self.lease.identity
    }
    pub async fn open(
        path: PathBuf,
        clients: Arc<Clients>,
    ) -> Result<(Arc<Self>, Option<SessionDocument>)> {
        let pool = OperationPool::with_limit(2).map_err(|_| Error::Internal)?;
        let op = pool
            .start(IO_TIMEOUT, move |ctx| Ok(ServerLease::acquire(ctx, &path)))
            .map_err(|_| Error::Persistence)?;
        let lease = Arc::new(settle(op).await?);
        let files = Arc::new(Self {
            lease,
            pool,
            workspace_write: Arc::new(tokio::sync::Semaphore::new(1)),
            writer: Arc::new(tokio::sync::Mutex::new(())),
            domain_monitors: Arc::new(tokio::sync::Semaphore::new(2)),
            namespace_checks: Arc::new(tokio::sync::Semaphore::new(8)),
            clients,
            #[cfg(test)]
            pause: Arc::new(std::sync::Mutex::new(None)),
            #[cfg(test)]
            domain_pause: Arc::new(std::sync::Mutex::new(None)),
            #[cfg(all(test, target_os = "linux"))]
            schedule_pause: Arc::new(std::sync::Mutex::new(None)),
            #[cfg(all(test, target_os = "linux"))]
            fail_notification_replace: Arc::default(),
            #[cfg(all(test, target_os = "linux"))]
            fail_notification_after_replace: Arc::default(),
            #[cfg(all(test, target_os = "linux"))]
            fail_summary_after_replace: Arc::default(),
            #[cfg(all(test, target_os = "linux"))]
            graph_links_save: Arc::default(),
            #[cfg(all(test, target_os = "linux"))]
            reminder_save_control: Arc::default(),
            #[cfg(all(test, target_os = "linux"))]
            reminder_pause: Arc::default(),
            #[cfg(all(test, target_os = "linux"))]
            graph_arrangement_compute: Arc::default(),
            #[cfg(all(test, target_os = "linux"))]
            graph_arrangement_budget: Arc::default(),
            #[cfg(test)]
            domain_prepared_pause: Arc::new(std::sync::Mutex::new(None)),
            #[cfg(test)]
            domain_commit_pause: Arc::new(std::sync::Mutex::new(None)),
            #[cfg(test)]
            domain_publish_pause: Arc::new(std::sync::Mutex::new(None)),
            #[cfg(test)]
            recovery_read_pause: Arc::new(std::sync::Mutex::new(None)),
            #[cfg(test)]
            operator_routing_pauses: Arc::new(std::sync::Mutex::new([None, None])),
        });
        let document = files
            .work(false, |ctx, files| {
                files.read_auth(ctx)?;
                files
                    .read(ctx, "session.json", sodashitsu_domain::MAX_DOCUMENT_BYTES)?
                    .map(|bytes| {
                        SessionDocument::parse_storage(&bytes).map_err(|_| Error::InvalidState)
                    })
                    .transpose()
            })
            .await?;
        Ok((files, document))
    }
    #[cfg(test)]
    pub(super) fn pause_next_auth_save(
        &self,
    ) -> (
        tokio::sync::oneshot::Receiver<()>,
        std::sync::mpsc::Sender<()>,
    ) {
        let (entered, receiver) = tokio::sync::oneshot::channel();
        let (release, blocked) = std::sync::mpsc::channel();
        assert!(
            self.pause
                .lock()
                .unwrap()
                .replace(PausedSave {
                    entered,
                    release: blocked
                })
                .is_none()
        );
        (receiver, release)
    }
    #[cfg(test)]
    pub(super) fn pause_next_domain_prepared(
        &self,
    ) -> (
        tokio::sync::oneshot::Receiver<()>,
        std::sync::mpsc::Sender<()>,
    ) {
        let (entered, ready) = tokio::sync::oneshot::channel();
        let (release, blocked) = std::sync::mpsc::channel();
        assert!(
            self.domain_prepared_pause
                .lock()
                .unwrap()
                .replace(PausedSave {
                    entered,
                    release: blocked
                })
                .is_none()
        );
        (ready, release)
    }
    #[cfg(test)]
    pub(super) fn pause_next_domain_save(
        &self,
    ) -> (
        tokio::sync::oneshot::Receiver<()>,
        std::sync::mpsc::Sender<()>,
    ) {
        let (entered, receive) = tokio::sync::oneshot::channel();
        let (release, blocked) = std::sync::mpsc::channel();
        assert!(
            self.domain_pause
                .lock()
                .unwrap()
                .replace(PausedSave {
                    entered,
                    release: blocked
                })
                .is_none()
        );
        (receive, release)
    }
    #[cfg(all(test, target_os = "linux"))]
    pub(super) fn pause_next_schedule_save(
        &self,
    ) -> (
        tokio::sync::oneshot::Receiver<()>,
        std::sync::mpsc::Sender<()>,
    ) {
        let (entered, receive) = tokio::sync::oneshot::channel();
        let (release, blocked) = std::sync::mpsc::channel();
        assert!(
            self.schedule_pause
                .lock()
                .unwrap()
                .replace(PausedSave {
                    entered,
                    release: blocked
                })
                .is_none()
        );
        (receive, release)
    }
    #[cfg(test)]
    pub(super) fn pause_next_recovery_read(
        &self,
    ) -> (
        tokio::sync::oneshot::Receiver<()>,
        std::sync::mpsc::Sender<()>,
    ) {
        let (entered, ready) = tokio::sync::oneshot::channel();
        let (release, blocked) = std::sync::mpsc::channel();
        assert!(
            self.recovery_read_pause
                .lock()
                .unwrap()
                .replace(PausedSave {
                    entered,
                    release: blocked
                })
                .is_none()
        );
        (ready, release)
    }
    #[cfg(test)]
    fn paused_save(&self, ctx: &Context) -> Result<()> {
        let gate = self.pause.lock().unwrap().take();
        if let Some(gate) = gate {
            let _ = gate.entered.send(());
            let _ = gate.release.recv();
            ctx.ensure_live().map_err(|_| Error::Persistence)?;
        }
        Ok(())
    }
    async fn work<T: Send + 'static>(
        &self,
        writing: bool,
        work: impl FnOnce(&Context, &Self) -> Result<T> + Send + 'static,
    ) -> Result<T> {
        // The worker owns exclusion even after its caller is cancelled.
        let serial = if writing {
            Some(self.writer.clone().lock_owned().await)
        } else {
            None
        };
        let owned = self.clone();
        let job = move |ctx: &Context| {
            let _serial = serial;
            Ok(work(ctx, &owned))
        };
        let operation = self.pool.start(IO_TIMEOUT, job);
        let result = match operation {
            Ok(op) => settle(op).await,
            Err(_) => Err(Error::Persistence),
        };
        if result.is_err() {
            self.clients.fault();
        }
        result
    }
    #[cfg(target_os = "linux")]
    pub(super) async fn load_custom_commands(
        &self,
    ) -> Result<(Option<Vec<u8>>, Option<String>, Option<String>)> {
        self.work(false, |ctx, files| {
            let failure = || {
                (
                    None,
                    None,
                    Some("commands.json: 読取りまたは権限を確認できません".into()),
                )
            };
            let Ok(parent) = files.lease.parent(ctx) else {
                return Ok(failure());
            };
            let Ok(uid) = file::current_uid() else {
                return Ok(failure());
            };
            let policy = ReadPolicy {
                max_bytes: 65_536,
                expected_uid: Some(uid),
                forbidden_mode: 0o022,
            };
            let file = match BoundedFile::open_at(ctx, &parent, Path::new("commands.json"), policy)
            {
                Ok(file) => file,
                Err(error) if error.kind == Kind::Io(std::io::ErrorKind::NotFound) => {
                    return Ok((None, None, None));
                }
                Err(_) => return Ok(failure()),
            };
            let warning = (file.metadata().mode & 0o044 != 0)
                .then(|| "commands.json は他の利用者にも読取可能です".into());
            match file.read_stable(ctx) {
                Ok(bytes) => Ok((Some(bytes), warning, None)),
                Err(_) => Ok(failure()),
            }
        })
        .await
    }
    pub(super) fn read(
        &self,
        ctx: &Context,
        name: &str,
        maximum: usize,
    ) -> Result<Option<Vec<u8>>> {
        let parent = self.lease.parent(ctx)?;
        let policy = ReadPolicy {
            max_bytes: maximum,
            expected_uid: Some(file::current_uid().map_err(|_| Error::Unsupported)?),
            forbidden_mode: 0o077,
        };
        match BoundedFile::open_at(ctx, &parent, Path::new(name), policy) {
            Ok(file) => file.read(ctx).map(Some).map_err(|_| Error::Persistence),
            Err(e) if e.kind == Kind::Io(std::io::ErrorKind::NotFound) => Ok(None),
            Err(_) => Err(Error::InvalidState),
        }
    }
    fn read_auth(&self, ctx: &Context) -> Result<Option<AuthData>> {
        self.read(ctx, "auth.json", auth::MAX_AUTH_DATA_BYTES)?
            .map(|bytes| AuthData::parse(&bytes).map_err(|_| Error::InvalidState))
            .transpose()
    }
    fn replace(&self, ctx: &Context, name: &str, bytes: &[u8]) -> Result<()> {
        let parent = self.lease.parent(ctx)?;
        let write = PreparedWrite::prepare(ctx, &parent, Path::new(name), bytes)
            .map_err(|_| Error::Persistence)?;
        let report = write.commit(ctx, None).map_err(|_| Error::Persistence)?;
        if !report.replaced || report.cleanup_incomplete {
            return Err(Error::Persistence);
        }
        Ok(())
    }
    #[cfg(target_os = "linux")]
    pub(super) async fn load_graph_links(
        &self,
    ) -> Result<Option<sodashitsu_domain::graph_links::Document>> {
        use sodashitsu_domain::{MAX_DOCUMENT_BYTES, graph_links::Document};
        let files = self.clone();
        let operation = self
            .pool
            .start_waiting(IO_TIMEOUT, move |ctx| {
                Ok(files
                    .read(ctx, GRAPH_LINKS_FILE, MAX_DOCUMENT_BYTES)
                    .and_then(|bytes| {
                        bytes
                            .map(|bytes| Document::parse(&bytes).map_err(|_| Error::InvalidState))
                            .transpose()
                    }))
            })
            .await
            .map_err(|_| Error::Persistence)?;
        settle(operation).await
    }

    #[cfg(target_os = "linux")]
    pub(super) async fn save_graph_links(
        &self,
        bytes: Vec<u8>,
        lineage_runs: Option<[Arc<super::lifecycle::RunSendGate>; 2]>,
        admission: Option<(super::caller::CallerGrant, std::time::Instant)>,
        catalog: Option<super::machines::graph_catalog::CatalogGuards>,
    ) -> Result<()> {
        let serial = if let Some((_, deadline)) = admission.as_ref() {
            tokio::time::timeout_at((*deadline).into(), self.writer.clone().lock_owned())
                .await
                .map_err(|_| Error::Unavailable)?
        } else {
            self.writer.clone().lock_owned().await
        };
        let files = self.clone();
        let work = move |ctx: &sodashitsu_persist::operation::Context| {
            let _serial = serial;
            #[cfg(test)]
            let control = files.graph_links_save.lock().unwrap().take();
            #[cfg(test)]
            let lose_result = match control {
                Some(GraphLinksSave::Pause { gate, reject }) => {
                    let _ = gate.entered.send(());
                    let _ = gate.release.recv();
                    if reject {
                        return Ok(Err(Error::Persistence));
                    }
                    false
                }
                Some(GraphLinksSave::Reject) => return Ok(Err(Error::Persistence)),
                Some(GraphLinksSave::LoseResult) => true,
                None => false,
            };
            let result = match (lineage_runs.as_ref(), catalog.as_ref()) {
                (Some(runs), None) => files.replace_lineage(ctx, &bytes, runs),
                (None, Some(catalog)) => files.replace_graph_catalog(ctx, &bytes, catalog),
                (None, None) => files.replace(ctx, GRAPH_LINKS_FILE, &bytes),
                (Some(_), Some(_)) => Err(Error::InvalidInput),
            };
            #[cfg(test)]
            if result.is_ok() && lose_result {
                return Ok(Err(Error::Persistence));
            }
            Ok(result)
        };
        let operation = if let Some((caller, deadline)) = admission {
            caller
                .with_held_login(|| {
                    (std::time::Instant::now() < deadline)
                        .then(|| self.pool.start(IO_TIMEOUT, work))
                })
                .ok_or(Error::Unauthorized)?
                .map_err(|_| Error::Busy)?
        } else {
            self.pool
                .start_waiting(IO_TIMEOUT, work)
                .await
                .map_err(|_| Error::Persistence)?
        };
        let report = settle_domain(operation).await;
        match report.effect {
            TargetEffect::Replaced if report.result.is_ok() && !report.cleanup_incomplete => Ok(()),
            TargetEffect::None if !report.cleanup_incomplete => {
                Err(report.result.err().unwrap_or(Error::Persistence))
            }
            _ => Err(Error::OutcomeUnknown),
        }
    }

    #[cfg(target_os = "linux")]
    fn replace_graph_catalog(
        &self,
        ctx: &Context,
        bytes: &[u8],
        catalog: &super::machines::graph_catalog::CatalogGuards,
    ) -> Result<()> {
        use sodashitsu_persist::{Stage, atomic::CommitMode};
        let parent = self.lease.parent(ctx)?;
        let write = PreparedWrite::prepare(ctx, &parent, Path::new(GRAPH_LINKS_FILE), bytes)
            .map_err(|_| Error::Persistence)?;
        let changed = || sodashitsu_persist::Error::new(Kind::ConditionChanged, Stage::Commit);
        let report = write
            .commit_with_publication(
                ctx,
                None,
                CommitMode::Replace,
                || Ok(()),
                |rename| {
                    self.clients
                        .while_running(|| catalog.with_current(rename))
                        .ok_or_else(changed)?
                },
            )
            .map_err(|error| {
                if error.kind == Kind::ConditionChanged {
                    Error::Conflict
                } else {
                    Error::Persistence
                }
            })?;
        if !report.replaced || report.cleanup_incomplete {
            return Err(Error::Persistence);
        }
        Ok(())
    }

    #[cfg(target_os = "linux")]
    fn replace_lineage(
        &self,
        ctx: &Context,
        bytes: &[u8],
        runs: &[Arc<super::lifecycle::RunSendGate>; 2],
    ) -> Result<()> {
        use sodashitsu_persist::{Stage, atomic::CommitMode};

        let parent = self.lease.parent(ctx)?;
        let write = PreparedWrite::prepare(ctx, &parent, Path::new(GRAPH_LINKS_FILE), bytes)
            .map_err(|_| Error::Persistence)?;
        let changed = || sodashitsu_persist::Error::new(Kind::ConditionChanged, Stage::Commit);
        let report = write
            .commit_with_publication(
                ctx,
                None,
                CommitMode::Replace,
                || Ok(()),
                |rename| {
                    self.clients
                        .while_running(|| {
                            runs[0].while_open(|| runs[1].while_open(rename)).flatten()
                        })
                        .ok_or_else(changed)?
                },
            )
            .map_err(|error| {
                if error.kind == Kind::ConditionChanged {
                    Error::Conflict
                } else {
                    Error::Persistence
                }
            })?;
        if !report.replaced || report.cleanup_incomplete {
            return Err(Error::Persistence);
        }
        Ok(())
    }

    #[cfg(all(test, target_os = "linux"))]
    pub(super) fn reject_next_graph_save(&self, after_replace: bool) {
        let control = if after_replace {
            GraphLinksSave::LoseResult
        } else {
            GraphLinksSave::Reject
        };
        assert!(
            self.graph_links_save
                .lock()
                .unwrap()
                .replace(control)
                .is_none()
        );
    }

    #[cfg(all(test, target_os = "linux"))]
    pub(super) fn pause_next_graph_save(
        &self,
        reject: bool,
    ) -> (
        tokio::sync::oneshot::Receiver<()>,
        std::sync::mpsc::Sender<()>,
    ) {
        let (entered, installed) = tokio::sync::oneshot::channel();
        let (resume, release) = std::sync::mpsc::channel();
        let gate = PausedSave { entered, release };
        assert!(
            self.graph_links_save
                .lock()
                .unwrap()
                .replace(GraphLinksSave::Pause { gate, reject })
                .is_none()
        );
        (installed, resume)
    }
    #[cfg(all(test, target_os = "linux"))]
    pub(super) fn pause_next_graph_arrangement(
        &self,
    ) -> (
        tokio::sync::oneshot::Receiver<()>,
        std::sync::mpsc::Sender<()>,
    ) {
        let (entered, installed) = tokio::sync::oneshot::channel();
        let (resume, release) = std::sync::mpsc::channel();
        let gate = PausedSave { entered, release };
        assert!(
            self.graph_arrangement_compute
                .lock()
                .unwrap()
                .replace(gate)
                .is_none()
        );
        (installed, resume)
    }

    #[cfg(all(test, target_os = "linux"))]
    pub(super) fn before_graph_arrangement_compute(&self) {
        let gate = self.graph_arrangement_compute.lock().unwrap().take();
        if let Some(gate) = gate {
            let _ = gate.entered.send(());
            let _ = gate.release.recv();
        }
    }

    #[cfg(all(test, target_os = "linux"))]
    pub(super) fn limit_next_graph_arrangement_response(&self, budget: usize) {
        use std::sync::atomic::Ordering;
        assert_ne!(budget, 0);
        assert_eq!(
            self.graph_arrangement_budget.swap(budget, Ordering::SeqCst),
            0
        );
    }

    #[cfg(all(test, target_os = "linux"))]
    pub(super) fn graph_arrangement_budget(&self) -> Option<usize> {
        use std::sync::atomic::Ordering;
        let budget = self.graph_arrangement_budget.swap(0, Ordering::SeqCst);
        (budget > 0).then_some(budget)
    }

    #[cfg(target_os = "linux")]
    pub(super) async fn load_notifications(
        &self,
    ) -> Result<sodashitsu_protocol::notifications::Snapshot> {
        use sodashitsu_protocol::notifications::{LIMITS, Snapshot};
        self.work(false, |ctx, files| {
            match files.read(ctx, NOTIFICATIONS_FILE, LIMITS.input_bytes)? {
                Some(bytes) => Snapshot::parse(&bytes).map_err(|_| Error::InvalidState),
                None => Ok(Snapshot::default()),
            }
        })
        .await
    }

    #[cfg(target_os = "linux")]
    fn summary_sessions(
        &self,
        context: &Context,
    ) -> Result<super::agent_summary::sessions::Registry> {
        use super::agent_summary::sessions::{FILE, FILE_LIMIT, Registry};

        self.read(context, FILE, FILE_LIMIT)?
            .map(|bytes| Registry::parse(&bytes))
            .unwrap_or_else(|| Ok(Registry::default()))
    }

    #[cfg(target_os = "linux")]
    pub(super) async fn load_summary_sessions(
        &self,
    ) -> Result<super::agent_summary::sessions::Registry> {
        let files = self.clone();
        let operation = self
            .pool
            .start(IO_TIMEOUT, move |context| {
                Ok(files.summary_sessions(context))
            })
            .map_err(|_| Error::Persistence)?;
        settle(operation).await
    }

    #[cfg(target_os = "linux")]
    pub(super) async fn record_summary_session(
        &self,
        issued: SummaryKey,
        generation: uuid::Uuid,
        active: Vec<SummaryKey>,
        resumed: bool,
        changes: tokio::sync::OwnedMutexGuard<()>,
        idle: Option<Arc<super::lifecycle::RunSendGate>>,
        admit: impl FnOnce() -> Result<()> + Send + 'static,
    ) -> Result<()> {
        use super::agent_summary::sessions::FILE;
        use sodashitsu_persist::{Error as PersistError, Stage, atomic::CommitMode};

        let files = self.clone();
        let operation = self
            .pool
            .start_waiting(IO_TIMEOUT, move |context| {
                let _changes = changes;
                let record = || -> Result<()> {
                    let mut current = files.summary_sessions(context)?;
                    if resumed {
                        if current.generation(&issued) != Some(generation) {
                            return Err(Error::InvalidInput);
                        }
                        admit()?;
                        if let Some(idle) = &idle {
                            let _guard = idle.lock_open().ok_or(Error::InvalidInput)?;
                        }
                        return Ok(());
                    }
                    current.issue(issued, generation, &active)?;
                    let parent = files.lease.parent(context)?;
                    let encoded = current.encode()?;
                    let write = PreparedWrite::prepare(
                        context,
                        &parent,
                        Path::new(FILE),
                        encoded.as_bytes(),
                    )
                    .map_err(|_| Error::Persistence)?;
                    let mut refused = None;
                    let mut still_idle = None;
                    let report = write
                        .commit_with_final_check(
                            context,
                            None,
                            CommitMode::Replace,
                            || Ok(()),
                            || {
                                let mut reject = |error| {
                                    refused = Some(error);
                                    PersistError::new(Kind::ConditionChanged, Stage::Commit)
                                };
                                admit().map_err(&mut reject)?;
                                if let Some(idle) = &idle {
                                    still_idle = Some(
                                        idle.lock_open()
                                            .ok_or_else(|| reject(Error::InvalidInput))?,
                                    );
                                }
                                Ok(())
                            },
                        )
                        .map_err(|_| refused.unwrap_or(Error::Persistence))?;
                    drop(still_idle);
                    if !report.replaced || report.cleanup_incomplete {
                        return Err(Error::Persistence);
                    }
                    Ok(())
                };
                Ok(record())
            })
            .await
            .map_err(|_| Error::Persistence)?;
        let report = settle_domain(operation).await;
        match report.effect {
            TargetEffect::None if !report.cleanup_incomplete => report.result,
            TargetEffect::Replaced if report.result.is_ok() && !report.cleanup_incomplete => Ok(()),
            _ => Err(Error::OutcomeUnknown),
        }
    }

    #[cfg(target_os = "linux")]
    pub(super) async fn load_summary_record(
        &self,
        key: SummarySourceKey,
    ) -> Result<Option<SummaryRecord>> {
        self.load_summary_record_with_check(key, |_| Ok(())).await
    }

    #[cfg(target_os = "linux")]
    pub(super) async fn load_summary_record_with_check(
        &self,
        key: SummarySourceKey,
        check: impl FnOnce(&Context) -> Result<()> + Send + 'static,
    ) -> Result<Option<SummaryRecord>> {
        let files = self.clone();
        let operation = self
            .pool
            .start(IO_TIMEOUT, move |context| {
                Ok(check(context).and_then(|()| {
                    files
                        .read(context, &key.filename(), SUMMARY_FILE_LIMIT)
                        .and_then(|bytes| {
                            bytes
                                .map(|bytes| SummaryRecord::parse(&bytes, &key))
                                .transpose()
                        })
                }))
            })
            .map_err(|_| Error::Persistence)?;
        settle(operation).await
    }

    #[cfg(target_os = "linux")]
    pub(super) async fn save_summary_record(
        &self,
        record: &SummaryRecord,
        verify_source: impl FnOnce(&Context) -> Result<()> + Send + 'static,
        admit: impl FnOnce(&Context) -> Result<()> + Send + 'static,
    ) -> Result<()> {
        use sodashitsu_persist::{Error as PersistError, Stage, atomic::CommitMode};

        let bytes = record.encode()?;
        let name = record.key.filename();
        // The summary service serializes each source. Leave the shared
        // authentication writer available during final source verification.
        let files = self.clone();
        let operation = self
            .pool
            .start_waiting(IO_TIMEOUT, move |context| {
                let save = || -> Result<()> {
                    let parent = files.lease.parent(context)?;
                    let write = PreparedWrite::prepare(
                        context,
                        &parent,
                        Path::new(&name),
                        bytes.as_bytes(),
                    )
                    .map_err(|_| Error::Persistence)?;
                    let refused = std::cell::Cell::new(None);
                    let rejected = |error| {
                        refused.set(Some(error));
                        PersistError::new(Kind::ConditionChanged, Stage::Commit)
                    };
                    let report = write
                        .commit_with_final_check(
                            context,
                            None,
                            CommitMode::Replace,
                            || verify_source(context).map_err(rejected),
                            || admit(context).map_err(rejected),
                        )
                        .map_err(|_| refused.get().unwrap_or(Error::Persistence))?;
                    if !report.replaced || report.cleanup_incomplete {
                        return Err(Error::Persistence);
                    }
                    #[cfg(test)]
                    if files
                        .fail_summary_after_replace
                        .swap(false, std::sync::atomic::Ordering::AcqRel)
                    {
                        return Err(Error::Persistence);
                    }
                    Ok(())
                };
                Ok(save())
            })
            .await
            .map_err(|_| Error::Persistence)?;
        let report = settle_domain(operation).await;
        match report.effect {
            TargetEffect::Replaced if report.result.is_ok() && !report.cleanup_incomplete => Ok(()),
            TargetEffect::None if !report.cleanup_incomplete => {
                Err(report.result.err().unwrap_or(Error::Persistence))
            }
            _ => Err(Error::OutcomeUnknown),
        }
    }

    #[cfg(all(test, target_os = "linux"))]
    pub(super) fn fail_next_summary_after_replace(&self) {
        self.fail_summary_after_replace
            .store(true, std::sync::atomic::Ordering::Release);
    }

    #[cfg(target_os = "linux")]
    pub(super) async fn save_notifications(
        &self,
        document: Arc<sodashitsu_protocol::notifications::Snapshot>,
        guard: Option<NotificationGuard>,
    ) -> Result<()> {
        let bytes = document.encode().map_err(|_| Error::InvalidState)?;
        let serial = self.writer.clone().lock_owned().await;
        let files = self.clone();
        let operation = self
            .pool
            .start_waiting(IO_TIMEOUT, move |ctx| {
                let _serial = serial;
                let save = || -> Result<()> {
                    let parent = files.lease.parent(ctx)?;
                    let write = PreparedWrite::prepare(
                        ctx,
                        &parent,
                        Path::new(NOTIFICATIONS_FILE),
                        bytes.as_bytes(),
                    )
                    .map_err(|_| Error::Persistence)?;
                    #[cfg(test)]
                    if files
                        .fail_notification_replace
                        .swap(false, std::sync::atomic::Ordering::AcqRel)
                    {
                        return Err(Error::Persistence);
                    }
                    let report = match guard {
                        Some(guard) => {
                            use sodashitsu_persist::{Stage, atomic::CommitMode};
                            let changed = || {
                                sodashitsu_persist::Error::new(
                                    Kind::ConditionChanged,
                                    Stage::Commit,
                                )
                            };
                            write
                                .commit_with_publication(
                                    ctx,
                                    None,
                                    CommitMode::Replace,
                                    || Ok(()),
                                    |rename| match guard {
                                        NotificationGuard::Current(guard) => {
                                            guard.publish(rename).map_err(|_| changed())?
                                        }
                                        NotificationGuard::Reply(guard, verified) => guard
                                            .publish_resolution(verified, rename)
                                            .map_err(|_| changed())?,
                                    },
                                )
                                .map_err(|error| {
                                    if error.kind == Kind::ConditionChanged {
                                        Error::Conflict
                                    } else {
                                        Error::Persistence
                                    }
                                })?
                        }
                        None => write.commit(ctx, None).map_err(|_| Error::Persistence)?,
                    };
                    if !report.replaced || report.cleanup_incomplete {
                        return Err(Error::Persistence);
                    }
                    #[cfg(test)]
                    if files
                        .fail_notification_after_replace
                        .swap(false, std::sync::atomic::Ordering::AcqRel)
                    {
                        return Err(Error::Persistence);
                    }
                    Ok(())
                };
                Ok(save())
            })
            .await
            .map_err(|_| Error::Persistence)?;
        let report = settle_domain(operation).await;
        match report.effect {
            TargetEffect::Replaced if report.result.is_ok() && !report.cleanup_incomplete => Ok(()),
            TargetEffect::None if !report.cleanup_incomplete => {
                Err(report.result.err().unwrap_or(Error::Persistence))
            }
            _ => Err(Error::OutcomeUnknown),
        }
    }

    #[cfg(all(test, target_os = "linux"))]
    pub(super) fn fail_next_notification_replace(&self) {
        self.fail_notification_replace
            .store(true, std::sync::atomic::Ordering::Release);
    }

    #[cfg(all(test, target_os = "linux"))]
    pub(super) fn fail_after_next_notification_replace(&self) {
        self.fail_notification_after_replace
            .store(true, std::sync::atomic::Ordering::Release);
    }

    #[cfg(all(test, target_os = "linux"))]
    pub(super) fn pause_next_reminder_save(
        &self,
    ) -> (
        tokio::sync::oneshot::Receiver<()>,
        std::sync::mpsc::Sender<()>,
    ) {
        let (entered, receiver) = tokio::sync::oneshot::channel();
        let (sender, release) = std::sync::mpsc::channel();
        assert!(
            self.reminder_pause
                .lock()
                .unwrap()
                .replace(PausedSave { entered, release })
                .is_none()
        );
        (receiver, sender)
    }
    #[cfg(all(test, target_os = "linux"))]
    pub(super) fn fail_next_reminder_save(&self, after_replace: bool) {
        self.reminder_save_control.store(
            if after_replace { 2 } else { 1 },
            std::sync::atomic::Ordering::SeqCst,
        );
    }

    #[cfg(target_os = "linux")]
    pub(super) async fn load_reminders(&self) -> Result<super::reminders::Document> {
        let files = self.clone();
        let operation = self
            .pool
            .start_waiting(IO_TIMEOUT, move |ctx| {
                Ok(files
                    .read(ctx, REMINDERS_FILE, super::reminders::MAX_DOCUMENT_BYTES)
                    .and_then(|bytes| match bytes {
                        Some(bytes) => super::reminders::Document::parse(&bytes),
                        None => Ok(super::reminders::Document::default()),
                    }))
            })
            .await
            .map_err(|_| Error::Persistence)?;
        settle(operation).await
    }

    #[cfg(target_os = "linux")]
    pub(super) async fn save_reminders(&self, bytes: Vec<u8>) -> Result<()> {
        let serial = self.writer.clone().lock_owned().await;
        let files = self.clone();
        #[cfg(test)]
        let control = self
            .reminder_save_control
            .swap(0, std::sync::atomic::Ordering::SeqCst);
        let operation = self
            .pool
            .start_waiting(IO_TIMEOUT, move |ctx| {
                let _serial = serial;
                #[cfg(test)]
                if let Some(gate) = files.reminder_pause.lock().unwrap().take() {
                    let _ = gate.entered.send(());
                    let _ = gate.release.recv();
                }
                #[cfg(test)]
                if control == 1 {
                    return Ok(Err(Error::Persistence));
                }
                Ok(files.replace(ctx, REMINDERS_FILE, &bytes))
            })
            .await
            .map_err(|_| Error::Persistence)?;
        let report = settle_domain(operation).await;
        #[cfg(test)]
        if control == 2 && report.effect == TargetEffect::Replaced {
            return Err(Error::OutcomeUnknown);
        }
        match report.effect {
            TargetEffect::Replaced => Ok(()),
            TargetEffect::None if !report.cleanup_incomplete => {
                Err(report.result.err().unwrap_or(Error::Persistence))
            }
            _ => Err(Error::OutcomeUnknown),
        }
    }

    #[cfg(target_os = "linux")]
    pub(super) async fn load_schedules(&self) -> Result<sodashitsu_schedules::Document> {
        use sodashitsu_schedules::{Document, MAX_DOCUMENT_BYTES};

        self.work(false, |ctx, files| {
            match files.read(ctx, SCHEDULE_FILE, MAX_DOCUMENT_BYTES)? {
                Some(bytes) => Document::parse(&bytes).map_err(|_| Error::InvalidState),
                None => Ok(Document::default()),
            }
        })
        .await
    }

    #[cfg(target_os = "linux")]
    pub(super) async fn save_schedules(
        &self,
        document: Arc<sodashitsu_schedules::Document>,
    ) -> Result<()> {
        // A busy shared pool delays the accepted save. The scheduler owns the
        // transaction through actual settlement, even if the requester leaves.
        let serial = self.writer.clone().lock_owned().await;
        let files = self.clone();
        let job = move |ctx: &Context| {
            let _serial = serial;
            #[cfg(test)]
            if let Some(gate) = files.schedule_pause.lock().unwrap().take() {
                let _ = gate.entered.send(());
                let _ = gate.release.recv();
            }
            let result = document
                .to_json()
                .map_err(|_| Error::InvalidState)
                .and_then(|bytes| files.replace(ctx, SCHEDULE_FILE, &bytes));
            Ok(result)
        };
        let result = match self.pool.start_waiting(IO_TIMEOUT, job).await {
            Ok(operation) => settle(operation).await,
            Err(_) => Err(Error::Persistence),
        };
        if result.is_err() {
            self.clients.fault();
        }
        result
    }

    pub async fn initialize_domain(
        &self,
        existing: Option<SessionDocument>,
    ) -> Result<Arc<SessionDocument>> {
        if let Some(doc) = existing {
            return Ok(Arc::new(doc));
        }
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_err(|_| Error::Internal)?
            .as_millis()
            .try_into()
            .map_err(|_| Error::Internal)?;
        let doc = SessionDocument::empty(now);
        let bytes = doc.to_storage_json().map_err(|_| Error::InvalidState)?;
        self.work(true, move |ctx, files| {
            // The process lease owns creation; never replace an unexpected new file.
            if files
                .read(ctx, "session.json", sodashitsu_domain::MAX_DOCUMENT_BYTES)?
                .is_some()
            {
                return Err(Error::InvalidState);
            }
            files.replace(ctx, "session.json", &bytes)
        })
        .await?;
        Ok(Arc::new(doc))
    }
    pub async fn save_domain(
        &self,
        expected: Arc<SessionDocument>,
        document: Arc<SessionDocument>,
    ) -> Result<DomainSave> {
        self.save_domain_with_policy(
            expected,
            document,
            false,
            #[cfg(target_os = "linux")]
            None,
            #[cfg(target_os = "linux")]
            None,
        )
        .await
    }

    pub(super) async fn save_operator_domain(
        &self,
        expected: Arc<SessionDocument>,
        document: Arc<SessionDocument>,
    ) -> Result<DomainSave> {
        self.save_domain_with_policy(
            expected,
            document,
            true,
            #[cfg(target_os = "linux")]
            None,
            #[cfg(target_os = "linux")]
            None,
        )
        .await
    }

    #[cfg(target_os = "linux")]
    pub(super) async fn save_graph_operator_domain(
        &self,
        expected: Arc<SessionDocument>,
        document: Arc<SessionDocument>,
        caller: super::caller::CallerGrant,
        deadline: std::time::Instant,
    ) -> Result<DomainSave> {
        self.save_domain_with_policy(expected, document, true, None, Some((caller, deadline)))
            .await
    }

    #[cfg(target_os = "linux")]
    pub(super) async fn save_waiting_focus(
        &self,
        expected: Arc<SessionDocument>,
        document: Arc<SessionDocument>,
        gates: [Arc<RunSendGate>; 2],
        completion: Option<(Arc<super::panes::CompletionScope>, Instant)>,
        connection: super::lifecycle::ConnectionGrant,
    ) -> Result<DomainSave> {
        self.save_domain_with_policy(
            expected,
            document,
            true,
            Some((gates, completion, connection)),
            None,
        )
        .await
    }

    fn verify_domain(&self, ctx: &Context, expected: &SessionDocument) -> Result<()> {
        let current = self
            .read(ctx, "session.json", sodashitsu_domain::MAX_DOCUMENT_BYTES)?
            .ok_or(Error::InvalidState)?;
        if SessionDocument::parse_storage(&current).map_err(|_| Error::InvalidState)? != *expected {
            return Err(Error::InvalidState);
        }
        Ok(())
    }

    fn verify_unchanged_domain(&self, ctx: &Context, expected: &SessionDocument) -> Result<()> {
        let parent = self.lease.parent(ctx)?;
        let name = Path::new("session.json");
        let policy = ReadPolicy {
            max_bytes: sodashitsu_domain::MAX_DOCUMENT_BYTES,
            expected_uid: Some(file::current_uid().map_err(|_| Error::Unsupported)?),
            forbidden_mode: 0o077,
        };
        let opened =
            BoundedFile::open_at(ctx, &parent, name, policy).map_err(|_| Error::InvalidState)?;
        let opened_version = opened.metadata();
        #[cfg(test)]
        if let Some(gate) = self.recovery_read_pause.lock().unwrap().take() {
            let _ = gate.entered.send(());
            let _ = gate.release.recv();
        }
        let bytes = opened.read_stable(ctx).map_err(|_| Error::Persistence)?;
        if SessionDocument::parse_storage(&bytes).map_err(|_| Error::InvalidState)? != *expected {
            return Err(Error::InvalidState);
        }
        let current =
            BoundedFile::open_at(ctx, &parent, name, policy).map_err(|_| Error::InvalidState)?;
        if current.metadata() != opened_version {
            return Err(Error::InvalidState);
        }
        parent.verify_current(ctx).map_err(|_| Error::Persistence)?;
        self.lease.parent(ctx)?;
        Ok(())
    }

    async fn save_domain_with_policy(
        &self,
        expected: Arc<SessionDocument>,
        document: Arc<SessionDocument>,
        keep_when_unchanged: bool,
        #[cfg(target_os = "linux")] focus_gates: Option<(
            [Arc<RunSendGate>; 2],
            Option<(Arc<super::panes::CompletionScope>, Instant)>,
            super::lifecycle::ConnectionGrant,
        )>,
        #[cfg(target_os = "linux")] graph_admission: Option<(
            super::caller::CallerGrant,
            std::time::Instant,
        )>,
    ) -> Result<DomainSave> {
        let bytes = document
            .to_storage_json()
            .map_err(|_| Error::InvalidState)?;
        // No work is accepted before this exclusion/admission. After pool.start,
        // a bounded monitor owns the Operation, not the caller's reply future.
        #[cfg(target_os = "linux")]
        let serial = if let Some((_, deadline)) = graph_admission.as_ref() {
            tokio::time::timeout_at((*deadline).into(), self.writer.clone().lock_owned())
                .await
                .map_err(|_| Error::Unavailable)?
        } else {
            self.writer.clone().lock_owned().await
        };
        #[cfg(not(target_os = "linux"))]
        let serial = self.writer.clone().lock_owned().await;
        let permit = self
            .domain_monitors
            .clone()
            .try_acquire_owned()
            .map_err(|_| Error::Busy)?;
        let files = self.clone();
        let before = keep_when_unchanged.then(|| expected.clone());
        let work = move |ctx: &sodashitsu_persist::operation::Context| {
            let _serial = serial;
            let work = || -> Result<()> {
                #[cfg(test)]
                if let Some(gate) = files.domain_pause.lock().unwrap().take() {
                    let _ = gate.entered.send(());
                    let _ = gate.release.recv();
                    ctx.ensure_live().map_err(|_| Error::Persistence)?;
                }
                files.verify_domain(ctx, &expected)?;
                let parent = files.lease.parent(ctx)?;
                let write = PreparedWrite::prepare(ctx, &parent, Path::new("session.json"), &bytes)
                    .map_err(|_| Error::Persistence)?;
                #[cfg(test)]
                if let Some(gate) = files.domain_prepared_pause.lock().unwrap().take() {
                    let _ = gate.entered.send(());
                    let _ = gate.release.recv();
                }
                let committed = write.commit_with_publication(
                    ctx,
                    None,
                    sodashitsu_persist::atomic::CommitMode::Replace,
                    || {
                        #[cfg(test)]
                        if let Some(gate) = files.domain_commit_pause.lock().unwrap().take() {
                            let _ = gate.entered.send(());
                            let _ = gate.release.recv();
                        }
                        Ok(())
                    },
                    |rename| {
                        #[cfg(target_os = "linux")]
                        if let Some(([run, notice], completion, connection)) = &focus_gates {
                            let changed = || {
                                sodashitsu_persist::Error::new(
                                    Kind::ConditionChanged,
                                    sodashitsu_persist::Stage::Commit,
                                )
                            };
                            let commit = || {
                                // The owner uses run, notice, proof, then manual-input order.
                                let _run = run.lock_open().ok_or_else(changed)?;
                                let _notice = notice.lock_open().ok_or_else(changed)?;
                                let _proof = match completion {
                                    Some((proof, verified)) => {
                                        Some(proof.lock_focus(*verified).ok_or_else(changed)?)
                                    }
                                    None => None,
                                };
                                rename()
                            };
                            return connection.publish(commit).map_err(|_| changed())?;
                        }
                        rename()
                    },
                );
                committed.map_err(|error| {
                    #[cfg(target_os = "linux")]
                    if focus_gates.is_some() && error.kind == Kind::ConditionChanged {
                        return Error::Conflict;
                    }
                    let _ = error;
                    Error::Persistence
                })?;
                Ok(())
            };
            Ok(work())
        };
        #[cfg(target_os = "linux")]
        let operation = if let Some((caller, deadline)) = graph_admission {
            caller
                .with_held_login(|| {
                    (std::time::Instant::now() < deadline)
                        .then(|| self.pool.start(IO_TIMEOUT, work))
                })
                .ok_or(Error::Unauthorized)?
        } else {
            self.pool.start(IO_TIMEOUT, work)
        };
        #[cfg(not(target_os = "linux"))]
        let operation = self.pool.start(IO_TIMEOUT, work);
        let operation = operation.map_err(|_| {
            if keep_when_unchanged {
                Error::Busy
            } else {
                Error::Persistence
            }
        })?;
        let owner = DomainOwner {
            files: self.clone(),
            _permit: permit,
        };
        let (send, receive) = tokio::sync::oneshot::channel();
        tokio::spawn(async move {
            let mut report = settle_domain(operation).await;
            let failed = report.result.is_err();
            let replaced = report.effect == TargetEffect::Replaced;
            if failed
                && report.effect == TargetEffect::None
                && !report.cleanup_incomplete
                && let Some(before) = before
            {
                // The previous worker might have expired before it could reread
                // the file. Use a fresh bounded operation under the same lease.
                let files = owner.files.clone();
                if let Ok(verify) = owner.files.pool.start(IO_TIMEOUT, move |ctx| {
                    Ok(files.verify_unchanged_domain(ctx, &before))
                }) {
                    report.unchanged_verified = settle(verify).await.is_ok();
                }
            }
            let recoverable = report.unchanged_verified;
            // Give the Hub a completed replacement before revoking old scope.
            let absent = send.send(report).is_err();
            if failed && !recoverable && (!replaced || absent) {
                owner.files.clients.fault();
            }
            drop(owner);
        });
        receive.await.map_err(|_| Error::Persistence)
    }
}
impl AuthStorage for StateFiles {
    fn load(&self) -> StorageFuture<'_, Option<AuthData>> {
        Box::pin(async move {
            self.work(false, |ctx, files| files.read_auth(ctx))
                .await
                .map_err(|_| auth::Error::Storage)
        })
    }
    fn save(&self, data: AuthData) -> StorageFuture<'_, ()> {
        Box::pin(async move {
            let bytes = data.to_json()?;
            self.work(true, move |ctx, files| {
                #[cfg(test)]
                files.paused_save(ctx)?;
                files.read_auth(ctx)?;
                files.replace(ctx, "auth.json", &bytes)
            })
            .await
            .map_err(|_| auth::Error::Storage)
        })
    }
}

#[cfg(all(test, target_os = "linux"))]
mod tests {
    use super::*;
    struct DomainFixture(std::path::PathBuf);
    impl Drop for DomainFixture {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }
    #[cfg(target_os = "linux")]
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn graph_domain_writer_deadline_prevents_admission_but_accepted_save_settles() {
        use crate::runtime::http::AgentHttpFixture;
        let f = AgentHttpFixture::new().await;
        let files = f.server.shared.files.clone();
        let caller = f.server.shared.agents.caller(f.secret()).unwrap();
        let original = f.server.shared.panes.source().current().unwrap();
        let next = original.clone();
        let held = files.writer.clone().lock_owned().await;
        let before = files.pool.in_flight();
        let rejected = files
            .save_graph_operator_domain(
                original.clone(),
                next.clone(),
                caller.clone(),
                Instant::now(),
            )
            .await;
        assert!(matches!(rejected, Err(Error::Unavailable)));
        assert_eq!(files.pool.in_flight(), before);
        drop(held);

        let (entered, release) = pause(&files.domain_pause);
        let writer = files.clone();
        let task = tokio::spawn(async move {
            writer
                .save_graph_operator_domain(
                    original,
                    next,
                    caller,
                    Instant::now() + Duration::from_millis(100),
                )
                .await
        });
        entered.await.unwrap();
        tokio::time::sleep(Duration::from_millis(150)).await;
        release.send(()).unwrap();
        let result = task.await.unwrap().unwrap();
        assert_eq!(result.effect, TargetEffect::Replaced);
        assert!(result.result.is_ok());
        drop(files);
        f.finish().await;
    }
    #[cfg(target_os = "linux")]
    #[tokio::test(flavor = "multi_thread", worker_threads = 3)]
    async fn graph_domain_logout_before_writer_admission_rejects_save() {
        use crate::{
            auth::Command,
            runtime::{auth_command, http::AgentHttpFixture},
        };
        let f = AgentHttpFixture::new().await;
        let files = f.server.shared.files.clone();
        let secret = f.secret();
        let caller = f.server.shared.agents.caller(secret.clone()).unwrap();
        let original = f.server.shared.panes.source().current().unwrap();
        let held = files.writer.clone().lock_owned().await;
        let writer = files.clone();
        let candidate_caller = caller.clone();
        let task = tokio::spawn(async move {
            writer
                .save_graph_operator_domain(
                    original.clone(),
                    original,
                    candidate_caller,
                    Instant::now() + Duration::from_secs(3),
                )
                .await
        });
        let auth = f.server.shared.auth.clone();
        let logout = tokio::spawn(async move {
            auth_command(&auth, Command::Logout { session_id: secret }).await
        });
        tokio::time::timeout(Duration::from_secs(3), async {
            while caller.check().is_ok() {
                tokio::task::yield_now().await;
            }
        })
        .await
        .unwrap();
        drop(held);
        assert!(matches!(task.await.unwrap(), Err(Error::Unauthorized)));
        logout.await.unwrap().unwrap();
        drop(caller);
        drop(files);
        f.finish().await;
    }
    #[cfg(target_os = "linux")]
    #[tokio::test(flavor = "multi_thread", worker_threads = 3)]
    async fn graph_domain_accepted_save_survives_logout() {
        use crate::{
            auth::Command,
            runtime::{auth_command, http::AgentHttpFixture},
        };
        let f = AgentHttpFixture::new().await;
        let files = f.server.shared.files.clone();
        let secret = f.secret();
        let caller = f.server.shared.agents.caller(secret.clone()).unwrap();
        let original = f.server.shared.panes.source().current().unwrap();
        let (entered, release) = pause(&files.domain_pause);
        let writer = files.clone();
        let admitted_caller = caller.clone();
        let task = tokio::spawn(async move {
            writer
                .save_graph_operator_domain(
                    original.clone(),
                    original,
                    admitted_caller,
                    Instant::now() + Duration::from_secs(3),
                )
                .await
        });
        entered.await.unwrap();
        let auth = f.server.shared.auth.clone();
        let logout = tokio::spawn(async move {
            auth_command(&auth, Command::Logout { session_id: secret }).await
        });
        tokio::time::timeout(Duration::from_secs(3), async {
            while caller.check().is_ok() {
                tokio::task::yield_now().await;
            }
        })
        .await
        .unwrap();
        release.send(()).unwrap();
        let saved = task.await.unwrap().unwrap();
        assert_eq!(saved.effect, TargetEffect::Replaced);
        assert!(saved.result.is_ok());
        logout.await.unwrap().unwrap();
        drop(caller);
        drop(files);
        f.finish().await;
    }
    async fn domain_fixture() -> (DomainFixture, Arc<StateFiles>, Arc<SessionDocument>) {
        let path = std::env::temp_dir().join(format!(
            "soda-domain-report-{}",
            sodashitsu_domain::new_id().unwrap()
        ));
        let (files, existing) = StateFiles::open(path.clone(), Clients::new())
            .await
            .unwrap();
        let initial = files.initialize_domain(existing).await.unwrap();
        (DomainFixture(path), files, initial)
    }
    fn pause(
        slot: &std::sync::Mutex<Option<PausedSave>>,
    ) -> (
        tokio::sync::oneshot::Receiver<()>,
        std::sync::mpsc::Sender<()>,
    ) {
        let (entered, ready) = tokio::sync::oneshot::channel();
        let (release, blocked) = std::sync::mpsc::channel();
        assert!(
            slot.lock()
                .unwrap()
                .replace(PausedSave {
                    entered,
                    release: blocked
                })
                .is_none()
        );
        (ready, release)
    }

    #[tokio::test]
    async fn waiting_focus_does_not_commit_after_the_run_or_notice_has_ended() {
        for ended in 0..2 {
            use crate::auth::{Command, Reply};
            use crate::runtime::{Config, Server, auth_command};
            let path = std::env::temp_dir().join(format!(
                "soda-focus-gate-{}",
                sodashitsu_domain::new_id().unwrap()
            ));
            let temp = DomainFixture(path.clone());
            let mut server = Server::start(Config {
                state_dir: path,
                listen: "127.0.0.1:0".parse().unwrap(),
                tls: None,
            })
            .await
            .unwrap();
            let token = server.take_initial_token().unwrap();
            let Reply::Login {
                session_id: Some(secret),
            } = auth_command(&server.shared.auth, Command::Login { token })
                .await
                .unwrap()
            else {
                panic!("login")
            };
            let lease = server
                .shared
                .clients
                .register(&server.shared.auth, secret)
                .unwrap();
            let grant = lease.grant(&server.shared.auth).unwrap();
            let files = server.shared.files.clone();
            let initial = server.shared.panes.source().current().unwrap();
            let next = Arc::new(SessionDocument::empty(1));
            let (prepared, release) = files.pause_next_domain_prepared();
            let gates = [
                Arc::new(RunSendGate::default()),
                Arc::new(RunSendGate::default()),
            ];
            let retiring = gates[ended].clone();
            let (owned, before, proposed) = (files.clone(), initial.clone(), next.clone());
            let saved_grant = grant.clone();
            let save = tokio::spawn(async move {
                owned
                    .save_waiting_focus(before, proposed, gates, None, saved_grant)
                    .await
            });
            prepared.await.unwrap();
            retiring.close();
            release.send(()).unwrap();
            let report = save.await.unwrap().unwrap();
            assert_eq!(report.result, Err(Error::Conflict));
            assert_eq!(report.effect, TargetEffect::None);
            assert!(report.unchanged_verified && !report.cleanup_incomplete);
            let saved = || {
                SessionDocument::parse(&std::fs::read(temp.0.join("session.json")).unwrap())
                    .unwrap()
            };
            assert_eq!(saved(), *initial);
            let gates = [
                Arc::new(RunSendGate::default()),
                Arc::new(RunSendGate::default()),
            ];
            let retried = files
                .save_waiting_focus(initial, next.clone(), gates, None, grant)
                .await
                .unwrap();
            assert_eq!(retried.result, Ok(()));
            assert_eq!(retried.effect, TargetEffect::Replaced);
            assert_eq!(saved(), *next);
        }
    }

    #[tokio::test]
    async fn waiting_focus_does_not_commit_after_disconnect_or_logout() {
        use crate::auth::{Command, Reply};
        use crate::runtime::{Config, Server, auth_command};
        for logout in [false, true] {
            let path = std::env::temp_dir().join(format!(
                "soda-focus-auth-{}",
                sodashitsu_domain::new_id().unwrap()
            ));
            let temp = DomainFixture(path.clone());
            let mut server = Server::start(Config {
                state_dir: path,
                listen: "127.0.0.1:0".parse().unwrap(),
                tls: None,
            })
            .await
            .unwrap();
            let token = server.take_initial_token().unwrap();
            let Reply::Login {
                session_id: Some(secret),
            } = auth_command(&server.shared.auth, Command::Login { token })
                .await
                .unwrap()
            else {
                panic!("login")
            };
            let lease = server
                .shared
                .clients
                .register(&server.shared.auth, secret.clone())
                .unwrap();
            let grant = server
                .shared
                .clients
                .connection(&server.shared.auth, secret.clone(), lease.id())
                .unwrap();
            let files = server.shared.files.clone();
            let initial = server.shared.panes.source().current().unwrap();
            let next = Arc::new(SessionDocument::empty(1));
            let (prepared, release) = files.pause_next_domain_prepared();
            let gates = [
                Arc::new(RunSendGate::default()),
                Arc::new(RunSendGate::default()),
            ];
            let before = initial.clone();
            let save = tokio::spawn(async move {
                files
                    .save_waiting_focus(before, next, gates, None, grant)
                    .await
            });
            prepared.await.unwrap();
            let logout_task = if logout {
                let auth = server.shared.auth.clone();
                let revoked = secret.clone();
                let task = tokio::spawn(async move {
                    auth_command(
                        &auth,
                        Command::Logout {
                            session_id: revoked,
                        },
                    )
                    .await
                    .unwrap()
                });
                tokio::time::timeout(Duration::from_secs(3), async {
                    while server.shared.auth.verify_session(Some(&secret)) {
                        tokio::task::yield_now().await;
                    }
                })
                .await
                .unwrap();
                Some(task)
            } else {
                drop(lease);
                None
            };
            release.send(()).unwrap();
            let report = save.await.unwrap().unwrap();
            if let Some(task) = logout_task {
                task.await.unwrap();
            }
            assert_eq!(report.result, Err(Error::Conflict));
            assert_eq!(report.effect, TargetEffect::None);
            assert_eq!(
                SessionDocument::parse(&std::fs::read(temp.0.join("session.json")).unwrap())
                    .unwrap(),
                *initial
            );
        }
    }

    async fn drained(files: &StateFiles) {
        tokio::time::timeout(Duration::from_secs(3), async {
            while files.in_flight() != 0 {
                tokio::time::sleep(Duration::from_millis(1)).await;
            }
        })
        .await
        .unwrap();
    }
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn hub_publishes_replaced_domain_before_cleanup_failure_can_stop_scope() {
        use crate::auth::{Command, Reply};
        use crate::runtime::{Config, Server, auth_command, panes::Operation};
        let path = std::env::temp_dir().join(format!(
            "soda-hub-cleanup-{}",
            sodashitsu_domain::new_id().unwrap()
        ));
        let temp = DomainFixture(path.clone());
        let mut server = Server::start(Config {
            state_dir: path.clone(),
            listen: "127.0.0.1:0".parse().unwrap(),
            tls: None,
        })
        .await
        .unwrap();
        let token = server.take_initial_token().unwrap();
        let Reply::Login {
            session_id: Some(secret),
        } = auth_command(&server.shared.auth, Command::Login { token })
            .await
            .unwrap()
        else {
            panic!("login")
        };
        let source = server.shared.panes.source();
        let (prepared, release) = pause(&server.shared.files.domain_prepared_pause);
        let (published, resume) = server.shared.files.pause_next_domain_publication();
        let shared = server.shared.clone();
        let request = tokio::spawn(async move {
            shared
                .panes
                .call(
                    secret,
                    Operation::Create {
                        cwd: "/tmp".into(),
                        shell: "/bin/cat".into(),
                    },
                )
                .await
        });
        prepared.await.unwrap();
        let temporary = std::fs::read_dir(&path)
            .unwrap()
            .map(|e| e.unwrap().path())
            .find(|p| {
                p.file_name()
                    .unwrap()
                    .to_str()
                    .unwrap()
                    .starts_with(".soda-tmp-")
            })
            .unwrap();
        std::fs::write(temporary.join("foreign"), b"private test marker").unwrap();
        release.send(()).unwrap();
        published.await.unwrap();
        // Force the actual lifecycle interleaving only if storage has already
        // broadcast Fault: Controller retirement precedes Hub publication.
        let early_fault =
            server.shared.clients.status() != super::super::lifecycle::Status::Running;
        if early_fault {
            server.shared.extensions.test_stop_controller_now();
        }
        resume.send(()).unwrap();
        let result = request.await.unwrap();
        let current = source.current().unwrap();
        let saved =
            SessionDocument::parse(&std::fs::read(path.join("session.json")).unwrap()).unwrap();
        let final_fault = server.shared.clients.status() == super::super::lifecycle::Status::Fault;
        let _ = server.shutdown().await;
        assert!(
            !early_fault,
            "replacement must reach Source before Fault can retire scope"
        );
        assert_eq!(*current, saved);
        assert_eq!(saved.snapshot().workspaces.len(), 1);
        assert!(result.is_err() && final_fault);
        drop(temp);
    }
    #[tokio::test]
    async fn domain_monitor_capacity_is_bounded_and_counted_until_report_reclaimed() {
        let (temp, files, initial) = domain_fixture().await;
        let a = files.domain_monitors.clone().try_acquire_owned().unwrap();
        let b = files.domain_monitors.clone().try_acquire_owned().unwrap();
        let actual = files.in_flight();
        let rejected = files
            .save_domain(initial.clone(), Arc::new(SessionDocument::empty(1)))
            .await;
        let unchanged =
            SessionDocument::parse(&std::fs::read(temp.0.join("session.json")).unwrap()).unwrap()
                == *initial;
        drop(a);
        drop(b);
        drained(&files).await;
        assert_eq!(actual, 2);
        assert!(matches!(rejected, Err(Error::Busy)));
        assert!(unchanged);
    }
    #[tokio::test]
    async fn domain_report_preserves_actual_replacement_and_expected_document_conflict() {
        let (temp, files, initial) = domain_fixture().await;
        let next = Arc::new(SessionDocument::empty(1));
        let report = files
            .save_domain(initial.clone(), next.clone())
            .await
            .unwrap();
        assert_eq!(
            report,
            DomainSave {
                effect: TargetEffect::Replaced,
                cleanup_incomplete: false,
                unchanged_verified: false,
                result: Ok(())
            }
        );
        let rejected = files
            .save_domain(initial, Arc::new(SessionDocument::empty(2)))
            .await
            .unwrap();
        drained(&files).await;
        assert_eq!(rejected.effect, TargetEffect::None);
        assert_eq!(rejected.result, Err(Error::InvalidState));
        assert_eq!(
            SessionDocument::parse(&std::fs::read(temp.0.join("session.json")).unwrap()).unwrap(),
            *next
        );
    }
    #[tokio::test]
    async fn domain_cleanup_failure_after_real_rename_retains_replaced_effect_and_foreign_entry() {
        let (temp, files, initial) = domain_fixture().await;
        let (ready, release) = pause(&files.domain_prepared_pause);
        let owned = files.clone();
        let next = Arc::new(SessionDocument::empty(1));
        let wanted = next.clone();
        let task = tokio::spawn(async move { owned.save_domain(initial, next).await });
        ready.await.unwrap();
        let temporary = std::fs::read_dir(&temp.0)
            .unwrap()
            .map(|e| e.unwrap().path())
            .find(|p| {
                p.file_name()
                    .unwrap()
                    .to_str()
                    .unwrap()
                    .starts_with(".soda-tmp-")
            })
            .unwrap();
        std::fs::write(temporary.join("foreign"), b"owned test marker").unwrap();
        release.send(()).unwrap();
        let report = task.await.unwrap().unwrap();
        drained(&files).await;
        assert_eq!(report.effect, TargetEffect::Replaced);
        assert!(report.cleanup_incomplete);
        assert_eq!(report.result, Err(Error::Persistence));
        assert_eq!(
            SessionDocument::parse(&std::fs::read(temp.0.join("session.json")).unwrap()).unwrap(),
            *wanted
        );
        assert!(temporary.join("foreign").is_file());
        assert_eq!(
            files.clients.status(),
            super::super::lifecycle::Status::Running
        );
        // A received Replaced report transfers fault responsibility to its
        // consumer, so Hub can publish the new document before scope retires.
        files.clients.fault();
    }
    #[tokio::test]
    async fn accepted_domain_save_survives_caller_drop_and_retains_monitor_and_lease() {
        let (temp, files, initial) = domain_fixture().await;
        let (ready, release) = pause(&files.domain_prepared_pause);
        let owned = files.clone();
        let task = tokio::spawn(async move {
            owned
                .save_domain(initial, Arc::new(SessionDocument::empty(1)))
                .await
        });
        ready.await.unwrap();
        task.abort();
        let _ = task.await;
        let retained = files.in_flight() > 0;
        let denied = matches!(
            StateFiles::open(temp.0.clone(), Clients::new()).await,
            Err(Error::StateInUse)
        );
        release.send(()).unwrap();
        drained(&files).await;
        let actual =
            SessionDocument::parse(&std::fs::read(temp.0.join("session.json")).unwrap()).unwrap();
        let running = files.clients.status() == super::super::lifecycle::Status::Running;
        drop(files);
        let (reopened, restored) = StateFiles::open(temp.0.clone(), Clients::new())
            .await
            .unwrap();
        assert!(retained && denied && running);
        assert_eq!(actual, SessionDocument::empty(1));
        assert_eq!(restored.unwrap(), actual);
        drop(reopened);
    }
    #[tokio::test]
    async fn unreceived_replaced_cleanup_failure_is_faulted_by_the_monitor() {
        let (temp, files, initial) = domain_fixture().await;
        let (ready, release) = pause(&files.domain_prepared_pause);
        let owned = files.clone();
        let task = tokio::spawn(async move {
            owned
                .save_domain(initial, Arc::new(SessionDocument::empty(1)))
                .await
        });
        ready.await.unwrap();
        let temporary = std::fs::read_dir(&temp.0)
            .unwrap()
            .map(|e| e.unwrap().path())
            .find(|p| {
                p.file_name()
                    .unwrap()
                    .to_str()
                    .unwrap()
                    .starts_with(".soda-tmp-")
            })
            .unwrap();
        std::fs::write(temporary.join("foreign"), b"private test marker").unwrap();
        task.abort();
        let _ = task.await;
        release.send(()).unwrap();
        drained(&files).await;
        assert_eq!(
            files.clients.status(),
            super::super::lifecycle::Status::Fault
        );
        assert_eq!(
            SessionDocument::parse(&std::fs::read(temp.0.join("session.json")).unwrap()).unwrap(),
            SessionDocument::empty(1)
        );
        assert!(temporary.join("foreign").is_file());
    }
    #[tokio::test]
    async fn domain_started_commit_finishes_after_deadline_with_actual_report() {
        let (temp, files, initial) = domain_fixture().await;
        let (ready, release) = pause(&files.domain_commit_pause);
        let owned = files.clone();
        let task = tokio::spawn(async move {
            owned
                .save_domain(initial, Arc::new(SessionDocument::empty(1)))
                .await
        });
        ready.await.unwrap();
        tokio::time::pause();
        tokio::time::advance(IO_TIMEOUT + Duration::from_secs(1)).await;
        tokio::task::yield_now().await;
        let waiting = !task.is_finished();
        let retained = files.in_flight() > 0;
        release.send(()).unwrap();
        tokio::time::resume();
        let report = task.await.unwrap().unwrap();
        drained(&files).await;
        assert!(waiting && retained);
        assert_eq!(report.effect, TargetEffect::Replaced);
        assert_eq!(report.result, Ok(()));
        assert!(!report.cleanup_incomplete);
        assert_eq!(
            SessionDocument::parse(&std::fs::read(temp.0.join("session.json")).unwrap()).unwrap(),
            SessionDocument::empty(1)
        );
    }
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn parallel_writers_wait_and_started_writer_cancellation_keeps_exclusion() {
        let path = std::env::temp_dir().join(format!(
            "soda-writer-owner-{}",
            sodashitsu_domain::new_id().unwrap()
        ));
        let clients = Clients::new();
        let (files, _) = StateFiles::open(path.clone(), clients.clone())
            .await
            .unwrap();
        let (entered, started) = tokio::sync::oneshot::channel();
        let (release, blocked) = std::sync::mpsc::channel::<()>();
        let first = files.clone();
        let first = tokio::spawn(async move {
            first
                .work(true, move |ctx, _| {
                    let _ = entered.send(());
                    let _ = blocked.recv();
                    ctx.ensure_live().map_err(|_| Error::Persistence)?;
                    Ok(())
                })
                .await
        });
        started.await.unwrap();
        let second = files.clone();
        let mut second = tokio::spawn(async move { second.work(true, |_, _| Ok(())).await });
        let initially_waited = tokio::time::timeout(Duration::from_millis(30), &mut second)
            .await
            .is_err();
        first.abort();
        let _ = first.await;
        let still_waited = if initially_waited {
            tokio::time::timeout(Duration::from_millis(30), &mut second)
                .await
                .is_err()
        } else {
            false
        };
        drop(release);
        let completed = if still_waited {
            second.await.unwrap().is_ok()
        } else {
            false
        };
        while files.pool.in_flight() != 0 {
            tokio::time::sleep(Duration::from_millis(1)).await;
        }
        let running = clients.status() == super::super::lifecycle::Status::Running;
        drop(files);
        std::fs::remove_dir_all(path).unwrap();
        assert!(
            initially_waited && still_waited && completed && running,
            "normal concurrent writers must wait, including after started caller cancellation"
        );
    }
    #[tokio::test]
    async fn cancelled_io_keeps_process_lease_until_worker_settles() {
        let path = std::env::temp_dir().join(format!(
            "soda-lease-{}",
            sodashitsu_domain::new_id().unwrap()
        ));
        let (files, _) = StateFiles::open(path.clone(), Clients::new())
            .await
            .unwrap();
        let pool = files.pool.clone();
        let (entered, started) = tokio::sync::oneshot::channel();
        let (release, blocked) = std::sync::mpsc::channel::<()>();
        let owned = files.clone();
        let task = tokio::spawn(async move {
            owned
                .work(false, move |ctx, _| {
                    let _ = entered.send(());
                    let _ = blocked.recv();
                    ctx.ensure_live().map_err(|_| Error::Persistence)?;
                    Ok(())
                })
                .await
        });
        tokio::time::timeout(Duration::from_secs(3), started)
            .await
            .unwrap()
            .unwrap();
        task.abort();
        let _ = task.await;
        drop(files);
        assert!(matches!(
            StateFiles::open(path.clone(), Clients::new()).await,
            Err(Error::StateInUse)
        ));
        drop(release);
        tokio::time::timeout(Duration::from_secs(3), async {
            while pool.in_flight() != 0 {
                tokio::time::sleep(Duration::from_millis(1)).await;
            }
        })
        .await
        .unwrap();
        let (replacement, _) = StateFiles::open(path.clone(), Clients::new())
            .await
            .unwrap();
        drop(replacement);
        std::fs::remove_dir_all(path).unwrap();
    }
}
