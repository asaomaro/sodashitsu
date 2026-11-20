//! Strict native Preferences. Accepted writes and actual settlement belong to this worker.
use super::{Broker, Error, Id, Result};
use crate::runtime::{
    lifecycle::{ConnectionGrant, Status},
    storage::StateFiles,
};
use serde::Serialize;
use sodashitsu_persist::{
    self as persist, Kind, Stage, TargetEffect,
    atomic::{CommitMode, PreparedWrite},
    file::{self, BoundedFile, Metadata, ParentDir, ReadPolicy},
    operation::{Context, Outcome, Settlement},
};
use std::{
    path::Path,
    sync::{Arc, Mutex, Weak},
    time::Duration,
};
use tokio::sync::{mpsc, watch};
const FILE: &str = "preferences.json";
const MAX_BYTES: usize = 8192;
const TIMEOUT: Duration = Duration::from_secs(5);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub(in crate::runtime) struct Document {
    schema_version: u8,
    pub version: Id,
    pub script_html_enabled: bool,
}
impl Document {
    fn parse(bytes: &[u8]) -> persist::Result<Self> {
        let value = sodashitsu_protocol::json::parse(
            bytes,
            sodashitsu_protocol::json::Limits {
                input_bytes: MAX_BYTES,
                output_bytes: MAX_BYTES,
                max_depth: 4,
                max_nodes: 16,
            },
        )
        .map_err(|_| invalid())?;
        let object = value.as_object().ok_or_else(invalid)?;
        if object.len() != 3 || value["schema_version"].as_u64() != Some(1) {
            return Err(invalid());
        }
        Ok(Self {
            schema_version: 1,
            version: Id::parse(value["version"].as_str().ok_or_else(invalid)?)
                .map_err(|_| invalid())?,
            script_html_enabled: value["script_html_enabled"].as_bool().ok_or_else(invalid)?,
        })
    }
}
#[derive(Clone, PartialEq, Eq)]
struct Disk {
    document: Document,
    metadata: Metadata,
}
#[derive(Clone)]
pub(in crate::runtime) struct Loaded {
    pub document: Document,
    disk: Option<Disk>,
    known: bool,
}
fn invalid() -> persist::Error {
    persist::Error::new(Kind::ConditionChanged, Stage::Read)
}
fn condition() -> persist::Error {
    persist::Error::new(Kind::ConditionChanged, Stage::Commit)
}
fn parent<'a>(files: &StateFiles, ctx: &'a Context) -> persist::Result<ParentDir<'a>> {
    files
        .checked_parent(ctx)
        .map_err(|_| persist::Error::new(Kind::ParentChanged, Stage::Open))
}
fn read_disk(ctx: &Context, parent: &ParentDir<'_>) -> persist::Result<Option<Disk>> {
    parent.verify_current(ctx)?;
    let file = match BoundedFile::open_at(
        ctx,
        parent,
        Path::new(FILE),
        ReadPolicy {
            max_bytes: MAX_BYTES,
            expected_uid: Some(file::current_uid()?),
            forbidden_mode: 0o077,
        },
    ) {
        Ok(file) => file,
        Err(error) if error.kind == Kind::Io(std::io::ErrorKind::NotFound) => {
            parent.verify_current(ctx)?;
            return Ok(None);
        }
        Err(error) => return Err(error),
    };
    let metadata = file.metadata();
    let bytes = file.read_stable(ctx)?;
    parent.verify_current(ctx)?;
    if file::metadata(ctx, &parent.path().join(FILE))? != metadata {
        return Err(condition());
    }
    #[cfg(target_os = "linux")]
    {
        use std::os::unix::fs::MetadataExt;
        let current = std::fs::symlink_metadata(parent.path().join(FILE))
            .map_err(|e| persist::Error::from_io(e, Stage::Stat))?;
        if current.nlink() != 1
            || current.dev() != metadata.identity.device
            || current.ino() != metadata.identity.inode
        {
            return Err(condition());
        }
    }
    ctx.ensure_live()?;
    Ok(Some(Disk {
        document: Document::parse(&bytes)?,
        metadata,
    }))
}
pub(in crate::runtime) async fn load(files: Arc<StateFiles>) -> Result<Loaded> {
    let pool = files.pool.clone();
    let operation = pool
        .start(TIMEOUT, move |ctx| read_disk(ctx, &parent(&files, ctx)?))
        .map_err(|_| Error::Persistence)?;
    let disk = match operation.wait().await {
        Outcome::Finished(value) => value.map_err(|_| Error::InvalidState)?,
        Outcome::CommitInProgress(pending) => {
            pending.wait().await.map_err(|_| Error::InvalidState)?
        }
        Outcome::Cancelled(monitor) | Outcome::TimedOut(monitor) => {
            monitor.settled().await;
            return Err(Error::Persistence);
        }
    };
    let document = match &disk {
        Some(disk) => disk.document,
        None => Document {
            schema_version: 1,
            version: Id::new().map_err(|_| Error::Internal)?,
            script_html_enabled: false,
        },
    };
    Ok(Loaded {
        document,
        disk,
        known: true,
    })
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::runtime) struct Change {
    pub version: Id,
    pub script_html_enabled: bool,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::runtime) struct Report {
    pub document: Document,
    pub changed: bool,
    pub effect: TargetEffect,
    pub cleanup_incomplete: bool,
    pub error: Option<Error>,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::runtime) enum Progress {
    Queued,
    Running,
    Uncertain,
    Finished(Report),
}
#[derive(Clone)]
pub(in crate::runtime) struct Ticket {
    progress: watch::Receiver<Progress>,
    completed: Arc<Mutex<Option<std::time::Instant>>>,
}
impl Ticket {
    pub fn completed_at(&self) -> Option<std::time::Instant> {
        *self.completed.lock().unwrap_or_else(|p| p.into_inner())
    }

    pub fn current(&self) -> Progress {
        let current = *self.progress.borrow();
        if self.progress.has_changed().is_err() && !matches!(current, Progress::Finished(_)) {
            Progress::Uncertain
        } else {
            current
        }
    }
    #[cfg(test)]
    pub async fn wait(&mut self) -> Progress {
        loop {
            let current = self.current();
            if matches!(current, Progress::Finished(_) | Progress::Uncertain) {
                return current;
            }
            if self.progress.changed().await.is_err() {
                return self.current();
            }
        }
    }
}
struct Job {
    completed: Arc<Mutex<Option<std::time::Instant>>>,
    change: Change,
    grant: ConnectionGrant,
    progress: watch::Sender<Progress>,
}
#[cfg(test)]
#[derive(Clone, Copy, PartialEq, Eq)]
enum Phase {
    BeforeRead,
    AfterPrepare,
    InCommit,
    AfterCommit,
}
#[cfg(test)]
struct Pause {
    phase: Phase,
    panic_after: bool,
    entered: tokio::sync::oneshot::Sender<()>,
    release: std::sync::mpsc::Receiver<()>,
}
#[cfg(test)]
fn paused(hooks: &Mutex<Option<Pause>>, phase: Phase) {
    let gate = {
        let mut hooks = hooks.lock().unwrap();
        if hooks.as_ref().is_some_and(|gate| gate.phase == phase) {
            hooks.take()
        } else {
            None
        }
    };
    if let Some(gate) = gate {
        let _ = gate.entered.send(());
        let _ = gate.release.recv();
        if gate.panic_after {
            panic!("private Preferences IO test panic");
        }
    }
}
type Actual = Arc<Mutex<Option<persist::Result<Option<Disk>>>>>;
struct ActualGuard(Actual);
impl Drop for ActualGuard {
    fn drop(&mut self) {
        if std::thread::panicking() {
            *self.0.lock().unwrap_or_else(|p| p.into_inner()) = Some(Err(persist::Error::new(
                Kind::WorkerPanic,
                Stage::Operation,
            )));
        }
    }
}
pub(in crate::runtime) struct Preferences {
    send: mpsc::Sender<Job>,
    #[cfg(test)]
    hooks: Arc<Mutex<Option<Pause>>>,
    join: tokio::sync::Mutex<Option<tokio::task::JoinHandle<()>>>,
}
impl Preferences {
    fn start(
        broker: Weak<Broker>,
        files: Arc<StateFiles>,
        clients: Arc<crate::runtime::lifecycle::Clients>,
    ) -> Self {
        let (send, mut receive) = mpsc::channel::<Job>(8);
        let mut status = clients.subscribe();
        #[cfg(test)]
        let hooks = Arc::new(Mutex::new(None));
        #[cfg(test)]
        let worker_hooks = hooks.clone();
        let join = tokio::spawn(async move {
            struct Guard(Option<Arc<crate::runtime::lifecycle::Clients>>);
            impl Drop for Guard {
                fn drop(&mut self) {
                    if let Some(clients) = self.0.take() {
                        clients.fault();
                    }
                }
            }
            let mut guard = Guard(Some(clients));
            let mut status_open = true;
            loop {
                if *status.borrow() != Status::Running {
                    receive.close();
                }
                let job = tokio::select! {biased;
                    changed=status.changed(),if status_open=>{if changed.is_err(){status_open=false;receive.close();}continue;},
                    job=receive.recv()=>match job {Some(job)=>job,None=>break},
                };
                job.progress.send_replace(Progress::Running);
                let Some(broker) = broker.upgrade() else {
                    return;
                };
                let result = Self::execute(
                    &broker,
                    files.clone(),
                    &job,
                    #[cfg(test)]
                    worker_hooks.clone(),
                )
                .await;
                *job.completed.lock().unwrap_or_else(|p| p.into_inner()) =
                    Some(std::time::Instant::now());
                job.progress.send_replace(Progress::Finished(result));
            }
            guard.0.take();
        });
        Self {
            send,
            #[cfg(test)]
            hooks,
            join: tokio::sync::Mutex::new(Some(join)),
        }
    }
    pub fn submit(&self, grant: ConnectionGrant, change: Change) -> Result<Ticket> {
        grant.check()?;
        let (progress, receive) = watch::channel(Progress::Queued);
        let completed = Arc::new(Mutex::new(None));
        self.send
            .try_send(Job {
                completed: completed.clone(),
                change,
                grant,
                progress,
            })
            .map_err(|error| match error {
                mpsc::error::TrySendError::Full(_) => Error::Busy,
                mpsc::error::TrySendError::Closed(_) => Error::Closed,
            })?;
        Ok(Ticket {
            progress: receive,
            completed,
        })
    }
    pub async fn wait_stopped(&self) -> Result<()> {
        let mut join = self.join.lock().await;
        let result = join.as_mut().ok_or(Error::Closed)?.await;
        join.take();
        result.map_err(|_| Error::ShutdownIncomplete)
    }
    async fn execute(
        broker: &Arc<Broker>,
        files: Arc<StateFiles>,
        job: &Job,
        #[cfg(test)] hooks: Arc<Mutex<Option<Pause>>>,
    ) -> Report {
        let before = match broker
            .state
            .lock()
            .ok()
            .and_then(|state| state.preferences.clone())
        {
            Some(before) => before,
            None => {
                return Report {
                    document: Document {
                        schema_version: 1,
                        version: job.change.version,
                        script_html_enabled: false,
                    },
                    changed: false,
                    effect: TargetEffect::None,
                    cleanup_incomplete: false,
                    error: Some(Error::Unavailable),
                };
            }
        };
        let mut report = Report {
            document: before.document,
            changed: false,
            effect: TargetEffect::None,
            cleanup_incomplete: false,
            error: None,
        };
        if let Err(error) = job.grant.check() {
            report.error = Some(error);
            return report;
        }
        if before.document.version != job.change.version || !before.known {
            report.error = Some(Error::Conflict);
            return report;
        }
        let changed = before.document.script_html_enabled != job.change.script_html_enabled;
        let next = if changed {
            match Id::new() {
                Ok(version) => Document {
                    schema_version: 1,
                    version,
                    script_html_enabled: job.change.script_html_enabled,
                },
                Err(_) => {
                    report.error = Some(Error::Internal);
                    return report;
                }
            }
        } else {
            before.document
        };
        let expected = match broker.source.current() {
            Ok(value) => value,
            Err(error) => {
                report.error = Some(error);
                return report;
            }
        };
        let owned = broker.clone();
        let grant = job.grant.clone();
        let pool = files.pool.clone();
        // waitの取消/期限で結果channelが失われても実結果をここに保管する。
        let actual = Arc::new(Mutex::new(None));
        let completed = actual.clone();
        let operation = pool.start(TIMEOUT, move |ctx| {
            let _actual_owner = ActualGuard(completed.clone());
            let result = (|| {
                #[cfg(test)]
                paused(&hooks, Phase::BeforeRead);
                let parent = parent(&files, ctx)?;
                if read_disk(ctx, &parent)? != before.disk {
                    return Err(condition());
                }
                let check = || {
                    owned
                        .source
                        .with_current(&expected, || {
                            grant.check().map_err(|_| condition())?;
                            #[cfg(test)]
                            paused(&hooks, Phase::InCommit);
                            files.checked_parent(ctx).map_err(|_| condition())?;
                            if read_disk(ctx, &parent)? != before.disk {
                                return Err(condition());
                            }
                            Ok(())
                        })
                        .map_err(|_| condition())?
                };
                if changed {
                    let bytes = serde_json::to_vec(&next).map_err(|_| invalid())?;
                    let write = PreparedWrite::prepare(ctx, &parent, Path::new(FILE), &bytes)?;
                    #[cfg(test)]
                    paused(&hooks, Phase::AfterPrepare);
                    write.commit_with_check(
                        ctx,
                        None,
                        if before.disk.is_none() {
                            CommitMode::CreateOnly
                        } else {
                            CommitMode::Replace
                        },
                        check,
                    )?;
                    #[cfg(test)]
                    paused(&hooks, Phase::AfterCommit);
                    let disk = read_disk(ctx, &parent)?.ok_or_else(condition)?;
                    if disk.document != next {
                        return Err(condition());
                    }
                    Ok(Some(disk))
                } else {
                    check()?;
                    Ok(before.disk)
                }
            })();
            *completed.lock().unwrap_or_else(|p| p.into_inner()) = Some(result);
            Ok(())
        });
        let operation = match operation {
            Ok(operation) => operation,
            Err(_) => {
                report.error = Some(Error::Busy);
                return report;
            }
        };
        let monitor = operation.cancellation();
        let boundary_error = match operation.wait().await {
            Outcome::Finished(result) => result.err(),
            Outcome::CommitInProgress(pending) => {
                job.progress.send_replace(Progress::Uncertain);
                pending.wait().await.err()
            }
            Outcome::Cancelled(_) | Outcome::TimedOut(_) => {
                job.progress.send_replace(Progress::Uncertain);
                None
            }
        };
        let settled: Settlement = monitor.settled().await;
        report.effect = settled.effect;
        report.cleanup_incomplete = settled.cleanup_incomplete;
        let result = actual.lock().unwrap_or_else(|p| p.into_inner()).take();
        // TimedOut/Cancelledはresult channelを返さない。IO自身の保管が真実である。
        let boundary_error = boundary_error.or_else(|| match &result {
            Some(Err(error)) if matches!(error.kind, Kind::WorkerPanic | Kind::WorkerLost) => {
                Some(*error)
            }
            None => Some(persist::Error::new(Kind::WorkerLost, Stage::Operation)),
            _ => None,
        });
        report.error = match &result {
            Some(Ok(_)) => None,
            Some(Err(error)) => {
                report.cleanup_incomplete |= error.cleanup_incomplete;
                Some(if error.kind == Kind::ConditionChanged {
                    Error::Conflict
                } else {
                    Error::Persistence
                })
            }
            None => Some(Error::Persistence),
        };
        if (settled.cancel_cause.is_some() || settled.cleanup_incomplete) && report.error.is_none()
        {
            report.error = Some(Error::Persistence);
        }
        if boundary_error.is_some() {
            report.error = Some(Error::Persistence);
        }
        if boundary_error
            .is_some_and(|error| matches!(error.kind, Kind::WorkerPanic | Kind::WorkerLost))
        {
            broker.clients.fault();
        }
        if settled.effect == TargetEffect::Replaced {
            report.document = next;
            report.changed = true;
            let disk = match result {
                Some(Ok(Some(disk))) => Some(disk),
                _ => None,
            };
            let loaded = Loaded {
                document: next,
                known: disk.is_some(),
                disk,
            };
            let known = loaded.known;
            if broker.publish_preferences(loaded).is_err() {
                report.error = Some(Error::Internal);
                broker.clients.fault();
            }
            if !known {
                broker.clients.fault();
            }
        }
        if report.cleanup_incomplete || report.effect == TargetEffect::Unknown {
            broker.clients.fault();
        }
        report
    }
}
impl Broker {
    pub(in crate::runtime) fn start_preferences(
        self: &Arc<Self>,
        files: Arc<StateFiles>,
        loaded: Loaded,
    ) -> Result<()> {
        if self.preferences.get().is_some() {
            return Err(Error::Conflict);
        }
        self.publish_preferences(loaded)?;
        self.preferences
            .set(Preferences::start(
                Arc::downgrade(self),
                files,
                self.clients.clone(),
            ))
            .map_err(|_| Error::Conflict)
    }
    fn publish_preferences(&self, loaded: Loaded) -> Result<()> {
        let events = {
            let mut state = self.state.lock().map_err(|_| Error::Internal)?;
            let now = self.now().map_err(|_| Error::Internal)?;
            let closed = state
                .model
                .set_script_policy(loaded.document.script_html_enabled, now)
                .map_err(|_| Error::Internal)?;
            #[cfg(target_os = "linux")]
            if !loaded.document.script_html_enabled {
                for run in state.pane_authors.values_mut() {
                    run.events.revoke_scripts();
                }
            }
            let events = state.removed(closed);
            state.preferences = Some(loaded);
            events
        };
        self.announce(events, true);
        Ok(())
    }
    pub(in crate::runtime) fn read_preferences(&self, grant: &ConnectionGrant) -> Result<Document> {
        grant.check()?;
        let state = self.state.lock().map_err(|_| Error::Internal)?;
        state
            .preferences
            .as_ref()
            .map(|loaded| loaded.document)
            .ok_or(Error::Unavailable)
    }
    pub(in crate::runtime) fn change_preferences(
        &self,
        grant: ConnectionGrant,
        change: Change,
    ) -> Result<Ticket> {
        self.preferences
            .get()
            .ok_or(Error::Unavailable)?
            .submit(grant, change)
    }
}

#[cfg(all(test, target_os = "linux"))]
pub(in crate::runtime::displays) mod tests;
