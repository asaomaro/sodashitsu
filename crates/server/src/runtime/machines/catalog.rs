//! Checked current catalog, with accepted saves owned through publication.
use super::super::{
    Error, Result,
    caller::CallerGrant,
    lifecycle::{Clients, Status},
    storage::StateFiles,
};
use sodashitsu_machines::{Catalog, limits};
use sodashitsu_persist::{
    self as persist, Kind, Stage, TargetEffect,
    atomic::{CommitMode, PreparedWrite},
    file::{self, BoundedFile, Metadata, ParentDir, ReadPolicy},
    operation::{Context, Outcome},
};
use std::{
    path::Path,
    sync::{Arc, Mutex},
    time::Duration,
};
use tokio::sync::{Notify, Semaphore, watch};
use uuid::Uuid;
const FILE: &str = "machines.json";
const SAVES: usize = 8;
const TIMEOUT: Duration = Duration::from_secs(5);
#[derive(Clone, PartialEq, Eq)]
struct Disk {
    catalog: Catalog,
    metadata: Metadata,
}
struct Loaded {
    catalog: Catalog,
    disk: Option<Disk>,
    known: bool,
    stopping: bool,
}
fn error(kind: Kind, stage: Stage) -> persist::Error {
    persist::Error::new(kind, stage)
}
fn parent<'a>(files: &StateFiles, ctx: &'a Context) -> persist::Result<ParentDir<'a>> {
    files
        .checked_parent(ctx)
        .map_err(|_| error(Kind::ParentChanged, Stage::Open))
}
fn read(ctx: &Context, parent: &ParentDir<'_>) -> persist::Result<Option<Disk>> {
    parent.verify_current(ctx)?;
    let file = match BoundedFile::open_at(
        ctx,
        parent,
        Path::new(FILE),
        ReadPolicy {
            max_bytes: limits::CATALOG_BYTES,
            expected_uid: Some(file::current_uid()?),
            forbidden_mode: 0o077,
        },
    ) {
        Ok(file) => file,
        Err(e) if e.kind == Kind::Io(std::io::ErrorKind::NotFound) => {
            parent.verify_current(ctx)?;
            return Ok(None);
        }
        Err(e) => return Err(e),
    };
    let metadata = file.metadata();
    let bytes = file.read_stable(ctx)?;
    let catalog = Catalog::parse(&bytes).map_err(|_| error(Kind::IdentityChanged, Stage::Read))?;
    parent.verify_current(ctx)?;
    if file::metadata(ctx, &parent.path().join(FILE))? != metadata {
        return Err(error(Kind::IdentityChanged, Stage::Read));
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        let current = std::fs::symlink_metadata(parent.path().join(FILE))
            .map_err(|e| persist::Error::from_io(e, Stage::Stat))?;
        if current.nlink() != 1
            || current.dev() != metadata.identity.device
            || current.ino() != metadata.identity.inode
        {
            return Err(error(Kind::IdentityChanged, Stage::Read));
        }
    }
    ctx.ensure_live()?;
    Ok(Some(Disk { catalog, metadata }))
}
#[derive(Clone, Debug)]
pub(in crate::runtime) struct Report {
    pub catalog: Catalog,
    pub effect: TargetEffect,
    pub cleanup_incomplete: bool,
    pub error: Option<Error>,
    pub known: bool,
}
#[derive(Clone)]
pub(in crate::runtime) enum Progress {
    Pending,
    Finished(Report),
}
pub(in crate::runtime) struct Ticket(watch::Receiver<Progress>);
impl Ticket {
    pub async fn wait(&mut self) -> Result<Report> {
        loop {
            if let Progress::Finished(report) = self.0.borrow_and_update().clone() {
                return Ok(report);
            }
            self.0
                .changed()
                .await
                .map_err(|_| Error::ShutdownIncomplete)?;
        }
    }
}
/// Extra current intent/deadline/cancellation checks, never a substitute for grant.
pub(super) type Check = Arc<dyn Fn() -> Result<()> + Send + Sync>;
pub(in crate::runtime) struct Store {
    files: Arc<StateFiles>,
    clients: Arc<Clients>,
    loaded: Mutex<Loaded>,
    serial: tokio::sync::Mutex<()>,
    slots: Arc<Semaphore>,
    settled: Arc<Notify>,
    changed: watch::Sender<Uuid>,
    #[cfg(test)]
    hooks: Mutex<Option<Hook>>,
}
// The actual publication owner drops before its monitor/permit. The waiter is
// only an observer; dropping its watch receiver never cancels the accepted save.
struct Owner {
    store: Arc<Store>,
    _monitor: Monitor,
}
struct Monitor {
    permit: Option<tokio::sync::OwnedSemaphorePermit>,
    settled: Arc<Notify>,
}
impl Drop for Monitor {
    fn drop(&mut self) {
        self.permit.take();
        self.settled.notify_waiters();
    }
}
impl Store {
    pub async fn load(files: Arc<StateFiles>, clients: Arc<Clients>) -> Result<Arc<Self>> {
        let held = files.clone();
        let operation = files
            .pool
            .start(TIMEOUT, move |ctx| read(ctx, &parent(&held, ctx)?))
            .map_err(|_| Error::Busy)?;
        let monitor = operation.cancellation();
        let result = match operation.wait().await {
            Outcome::Finished(value) => value,
            Outcome::CommitInProgress(pending) => pending.wait().await,
            Outcome::Cancelled(_) | Outcome::TimedOut(_) => {
                monitor.settled().await;
                return Err(Error::Persistence);
            }
        };
        let settled = monitor.settled().await;
        if settled.cleanup_incomplete {
            return Err(Error::ShutdownIncomplete);
        }
        let disk = result.map_err(|_| Error::InvalidState)?;
        let catalog = match &disk {
            Some(disk) => disk.catalog.clone(),
            None => Catalog::new(
                sodashitsu_domain::new_id().map_err(|_| Error::Internal)?,
                vec![],
            )
            .map_err(|_| Error::Internal)?,
        };
        let (changed, _) = watch::channel(catalog.revision());
        Ok(Arc::new(Self {
            files,
            clients,
            loaded: Mutex::new(Loaded {
                catalog,
                disk,
                known: true,
                stopping: false,
            }),
            serial: tokio::sync::Mutex::new(()),
            slots: Arc::new(Semaphore::new(SAVES)),
            settled: Arc::new(Notify::new()),
            changed,
            #[cfg(test)]
            hooks: Mutex::new(None),
        }))
    }
    #[cfg(test)]
    pub(super) fn hold(
        &self,
        phase: Phase,
    ) -> (
        tokio::sync::oneshot::Receiver<()>,
        std::sync::mpsc::Sender<()>,
    ) {
        let (entered, wait) = tokio::sync::oneshot::channel();
        let (release, gate) = std::sync::mpsc::channel();
        assert!(
            self.hooks
                .lock()
                .unwrap()
                .replace(Hook {
                    phase,
                    entered,
                    release: gate
                })
                .is_none()
        );
        (wait, release)
    }
    pub fn check_known(&self) -> Result<()> {
        let loaded = self.loaded.lock().map_err(|_| Error::Internal)?;
        if !loaded.known {
            return Err(Error::OutcomeUnknown);
        }
        Ok(())
    }
    pub fn current(&self) -> Result<Catalog> {
        let loaded = self.loaded.lock().map_err(|_| Error::Internal)?;
        if !loaded.known {
            return Err(Error::OutcomeUnknown);
        }
        Ok(loaded.catalog.clone())
    }
    pub fn changed(&self) -> watch::Receiver<Uuid> {
        self.changed.subscribe()
    }
    pub fn in_flight(&self) -> usize {
        SAVES - self.slots.available_permits()
    }
    pub fn save(
        self: &Arc<Self>,
        grant: CallerGrant,
        expected: Uuid,
        next: Catalog,
        check: Check,
    ) -> Result<Ticket> {
        if !grant.belongs_to(&self.clients) {
            return Err(Error::Unauthorized);
        }
        grant.check()?;
        check()?;
        next.encode().map_err(|_| Error::InvalidInput)?;
        let loaded = self.loaded.lock().map_err(|_| Error::Internal)?;
        if !loaded.known {
            return Err(Error::OutcomeUnknown);
        }
        if loaded.stopping || self.clients.status() != Status::Running {
            return Err(Error::Closed);
        }
        if loaded.catalog.revision() != expected || next.revision() == expected {
            return Err(Error::Conflict);
        }
        let permit = self
            .slots
            .clone()
            .try_acquire_owned()
            .map_err(|_| Error::Busy)?;
        let owner = Owner {
            store: self.clone(),
            _monitor: Monitor {
                permit: Some(permit),
                settled: self.settled.clone(),
            },
        };
        let (progress, observer) = watch::channel(Progress::Pending);
        // Spawn under admission guard: drain closes the guard before waiting for
        // the actual monitor count, so no accepted task can appear after drain.
        tokio::spawn(async move {
            let owner = owner;
            let _serial = owner.store.serial.lock().await;
            let report = owner.store.execute(grant, expected, next, check).await;
            progress.send_replace(Progress::Finished(report));
        });
        drop(loaded);
        Ok(Ticket(observer))
    }
    pub async fn save_internal(
        self: &Arc<Self>,
        expected: Uuid,
        next: Catalog,
    ) -> Result<Catalog> {
        let _serial = self.serial.lock().await;
        let (before, disk, known, stopping) = {
            let loaded = self.loaded.lock().map_err(|_| Error::Internal)?;
            (
                loaded.catalog.clone(),
                loaded.disk.clone(),
                loaded.known,
                loaded.stopping,
            )
        };
        if !known {
            return Err(Error::OutcomeUnknown);
        }
        if stopping || self.clients.status() != Status::Running {
            return Err(Error::Closed);
        }
        if before.revision() != expected || next.revision() == expected {
            return Err(Error::Conflict);
        }
        let store = self.clone();
        let candidate = next.clone();
        let operation = self
            .files
            .pool
            .start(TIMEOUT, move |ctx| {
                let root = parent(&store.files, ctx)?;
                if read(ctx, &root)? != disk {
                    return Err(error(Kind::IdentityChanged, Stage::Read));
                }
                let bytes = candidate
                    .encode()
                    .map_err(|_| error(Kind::ConditionChanged, Stage::Prepare))?;
                let prepared = PreparedWrite::prepare(ctx, &root, Path::new(FILE), &bytes)?;
                prepared.commit_with_check(
                    ctx,
                    None,
                    if disk.is_none() {
                        CommitMode::CreateOnly
                    } else {
                        CommitMode::Replace
                    },
                    || Ok(()),
                )?;
                let updated = read(ctx, &root)?;
                Ok(updated)
            })
            .map_err(|_| Error::Busy)?;
        let updated = match operation.wait().await {
            Outcome::Finished(Ok(updated)) => updated,
            _ => return Err(Error::Persistence),
        };
        let mut loaded = self.loaded.lock().map_err(|_| Error::Internal)?;
        loaded.catalog = next.clone();
        loaded.disk = updated;
        loaded.known = true;
        self.changed.send_replace(next.revision());
        Ok(next)
    }
    pub async fn drain(&self) {
        self.loaded
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .stopping = true;
        loop {
            let settled = self.settled.notified();
            tokio::pin!(settled);
            settled.as_mut().enable();
            if self.in_flight() == 0 {
                return;
            }
            settled.await;
        }
    }
    async fn execute(
        self: &Arc<Self>,
        grant: CallerGrant,
        expected: Uuid,
        next: Catalog,
        check: Check,
    ) -> Report {
        let (before, disk, known, stopping) = {
            let loaded = self.loaded.lock().unwrap_or_else(|p| p.into_inner());
            (
                loaded.catalog.clone(),
                loaded.disk.clone(),
                loaded.known,
                loaded.stopping,
            )
        };
        let mut report = Report {
            catalog: before.clone(),
            effect: TargetEffect::None,
            cleanup_incomplete: false,
            error: None,
            known,
        };
        let admission = || {
            if !known {
                return Err(Error::OutcomeUnknown);
            }
            if stopping {
                return Err(Error::Closed);
            }
            if before.revision() != expected {
                return Err(Error::Conflict);
            }
            grant.check()?;
            check()
        };
        if let Err(e) = admission() {
            report.error = Some(e);
            return report;
        }
        let store = self.clone();
        let candidate = next.clone();
        let actual = Arc::new(Mutex::new(None));
        let completed = actual.clone();
        let operation = self.files.pool.start(TIMEOUT, move |ctx| {
            let mut intent_rejected = false;
            let result = (|| {
                #[cfg(test)]
                store.pause(Phase::BeforeRead);
                let root = parent(&store.files, ctx)?;
                if read(ctx, &root)? != disk {
                    return Err(error(Kind::IdentityChanged, Stage::Read));
                }
                let bytes = candidate
                    .encode()
                    .map_err(|_| error(Kind::ConditionChanged, Stage::Prepare))?;
                let prepared = PreparedWrite::prepare(ctx, &root, Path::new(FILE), &bytes)?;
                #[cfg(test)]
                store.pause(Phase::Prepared);
                prepared.commit_with_check(
                    ctx,
                    None,
                    if disk.is_none() {
                        CommitMode::CreateOnly
                    } else {
                        CommitMode::Replace
                    },
                    || {
                        if grant.check().and_then(|_| check()).is_err() {
                            intent_rejected = true;
                            return Err(error(Kind::ConditionChanged, Stage::Commit));
                        }
                        parent(&store.files, ctx)?;
                        if read(ctx, &root)? != disk {
                            return Err(error(Kind::IdentityChanged, Stage::Commit));
                        }
                        #[cfg(test)]
                        store.pause(Phase::Checked);
                        Ok(())
                    },
                )?;
                #[cfg(test)]
                store.pause(Phase::Committed);
                let saved =
                    read(ctx, &root)?.ok_or_else(|| error(Kind::IdentityChanged, Stage::Read))?;
                if saved.catalog != candidate {
                    return Err(error(Kind::IdentityChanged, Stage::Read));
                }
                Ok(saved)
            })();
            *completed.lock().unwrap_or_else(|p| p.into_inner()) = Some((result, intent_rejected));
            Ok(())
        });
        let operation = match operation {
            Ok(op) => op,
            Err(_) => {
                report.error = Some(Error::Busy);
                return report;
            }
        };
        let monitor = operation.cancellation();
        let boundary = match operation.wait().await {
            Outcome::Finished(result) => result.err(),
            Outcome::CommitInProgress(pending) => pending.wait().await.err(),
            Outcome::Cancelled(_) | Outcome::TimedOut(_) => None,
        };
        let settled = monitor.settled().await;
        report.effect = settled.effect;
        report.cleanup_incomplete = settled.cleanup_incomplete;
        let (actual, intent_rejected) =
            match actual.lock().unwrap_or_else(|p| p.into_inner()).take() {
                Some((result, rejected)) => (Some(result), rejected),
                None => (None, false),
            };
        report.error = match &actual {
            Some(Ok(_)) if boundary.is_none() => None,
            Some(Err(e))
                if intent_rejected && e.kind == Kind::ConditionChanged && boundary.is_none() =>
            {
                Some(Error::Conflict)
            }
            _ => Some(Error::Persistence),
        };
        if report.cleanup_incomplete {
            report.error = Some(Error::Persistence);
        }
        // A known rename is irreversible: publish even if caller/cancel changed
        // after it. A failed post-read still publishes the known catalog, sealed.
        if settled.effect == TargetEffect::Replaced {
            report.catalog = next.clone();
            let saved = match &actual {
                Some(Ok(disk)) => Some(disk.clone()),
                _ => None,
            };
            let mut loaded = self.loaded.lock().unwrap_or_else(|p| p.into_inner());
            loaded.catalog = next;
            loaded.disk = saved;
            loaded.known = loaded.disk.is_some();
        }
        let unsafe_state = report.cleanup_incomplete
            || settled.effect == TargetEffect::Unknown
            || boundary.is_some()
            || actual
                .as_ref()
                .is_none_or(|r| matches!(r, Err(_)) && !intent_rejected);
        let namespace_failed = matches!(&actual, Some(Err(e)) if e.kind == Kind::ParentChanged);
        let mut loaded = self.loaded.lock().unwrap_or_else(|p| p.into_inner());
        if unsafe_state {
            loaded.known = false;
        }
        report.known = loaded.known;
        let revision = loaded.catalog.revision();
        drop(loaded);
        self.changed.send_replace(revision);
        if namespace_failed {
            self.files.invalidate_namespace();
        }
        report
    }
}
#[cfg(test)]
#[derive(Clone, Copy, PartialEq, Eq)]
pub(in crate::runtime) enum Phase {
    BeforeRead,
    Prepared,
    Checked,
    Committed,
}
#[cfg(test)]
struct Hook {
    phase: Phase,
    entered: tokio::sync::oneshot::Sender<()>,
    release: std::sync::mpsc::Receiver<()>,
}
#[cfg(test)]
impl Store {
    fn pause(&self, phase: Phase) {
        let mut hooks = self.hooks.lock().unwrap();
        if !hooks.as_ref().is_some_and(|h| h.phase == phase) {
            return;
        }
        let hook = hooks.take().unwrap();
        drop(hooks);
        let _ = hook.entered.send(());
        hook.release.recv_timeout(Duration::from_secs(4)).unwrap();
    }
}
#[cfg(test)]
pub(super) mod tests;
