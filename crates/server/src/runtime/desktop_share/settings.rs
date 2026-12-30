//! B-local desktop sharing policy. Normal web preferences cannot grant this capability.
use crate::runtime::{
    Error, Result,
    lifecycle::{Clients, ConnectionGrant},
    storage::StateFiles,
};
use serde::{Deserialize, Serialize};
use sodashitsu_persist::{
    self as persist, Kind, Stage, TargetEffect,
    atomic::{CommitMode, PreparedWrite},
    file::{self, BoundedFile, Metadata, ParentDir, ReadPolicy},
    operation::{Context, Outcome},
};
use sodashitsu_protocol::desktop_view::{Policy, SetPolicy, SettingsSnapshot};
use std::{
    path::Path,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};
use tokio::sync::{mpsc, oneshot, watch};
use uuid::Uuid;
const FILE: &str = "desktop-share.json";
const MAX: usize = 8192;
const TIMEOUT: Duration = Duration::from_secs(5);

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Document {
    schema_version: u8,
    revision: Uuid,
    policy: Policy,
}
#[derive(Clone, PartialEq)]
struct Disk {
    document: Document,
    metadata: Metadata,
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
fn read(ctx: &Context, parent: &ParentDir<'_>) -> persist::Result<Option<Disk>> {
    parent.verify_current(ctx)?;
    let file = match BoundedFile::open_at(
        ctx,
        parent,
        Path::new(FILE),
        ReadPolicy {
            max_bytes: MAX,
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
    let value = sodashitsu_protocol::json::parse(
        &bytes,
        sodashitsu_protocol::json::Limits {
            input_bytes: MAX,
            output_bytes: MAX,
            max_depth: 6,
            max_nodes: 32,
        },
    )
    .map_err(|_| invalid())?;
    let document: Document = serde_json::from_value(value).map_err(|_| invalid())?;
    if document.schema_version != 1 || document.revision.is_nil() {
        return Err(invalid());
    }
    Ok(Some(Disk { document, metadata }))
}
fn snapshot(disk: &Option<Disk>) -> SettingsSnapshot {
    match disk {
        Some(d) => SettingsSnapshot {
            revision: Some(d.document.revision),
            policy: d.document.policy.clone(),
        },
        None => SettingsSnapshot {
            revision: None,
            policy: Policy::default(),
        },
    }
}
struct ChangeJob {
    grant: ConnectionGrant,
    change: SetPolicy,
    reply: oneshot::Sender<Result<SettingsSnapshot>>,
    _pending: PendingChange,
}
enum Job {
    Change(ChangeJob),
    Drain(oneshot::Sender<()>),
}
#[derive(Clone)]
pub(in crate::runtime) struct DesktopSettingsStore {
    send: mpsc::Sender<Job>,
    latest: watch::Sender<SettingsSnapshot>,
    source_generation: watch::Sender<(Uuid, bool)>,
    pending_changes: Arc<Mutex<usize>>,
    clients: Arc<Clients>,
    available: watch::Sender<bool>,
}
// Count accepted settings writes from admission through actual settlement.
// A pending rejected/stale request blocks new starts but cannot revoke an
// existing source. The worker changes the generation only at validated rename.
struct PendingChange {
    count: Arc<Mutex<usize>>,
    sender: watch::Sender<(Uuid, bool)>,
}
impl Drop for PendingChange {
    fn drop(&mut self) {
        let mut count = self.count.lock().unwrap_or_else(|p| p.into_inner());
        *count -= 1;
        if *count == 0 {
            self.sender.send_modify(|state| state.1 = false);
        }
    }
}
impl DesktopSettingsStore {
    pub async fn load(files: Arc<StateFiles>, clients: Arc<Clients>) -> Result<Self> {
        let pool = files.pool.clone();
        let source = files.clone();
        let op = pool
            .start(TIMEOUT, move |ctx| read(ctx, &parent(&source, ctx)?))
            .map_err(|_| Error::Persistence)?;
        let disk = match op.wait().await {
            Outcome::Finished(r) => r.map_err(|_| Error::InvalidState)?,
            Outcome::CommitInProgress(p) => p.wait().await.map_err(|_| Error::InvalidState)?,
            Outcome::Cancelled(m) | Outcome::TimedOut(m) => {
                m.settled().await;
                return Err(Error::Persistence);
            }
        };
        let mut initial_snapshot = snapshot(&disk);
        if let Ok(bytes) = std::fs::read(files.directory().join("desktop-cli-flags.json"))
            && let Ok(flags) = serde_json::from_slice::<serde_json::Value>(&bytes)
        {
            if flags.get("desktop").and_then(|v| v.as_bool()) == Some(true) {
                initial_snapshot.policy.enabled = true;
            }
            if flags.get("input").and_then(|v| v.as_bool()) == Some(true) {
                initial_snapshot.policy.allow_input = true;
            }
            if flags.get("clipboard").and_then(|v| v.as_bool()) == Some(true) {
                initial_snapshot.policy.allow_clipboard = true;
            }
        }
        let (latest, _) = watch::channel(initial_snapshot);
        let (source_generation, _) = watch::channel((Uuid::new_v4(), false));
        let source_retirement = source_generation.clone();
        let (send, mut recv) = mpsc::channel::<Job>(8);
        let published = latest.clone();
        let (available, _) = watch::channel(true);
        let worker_available = available.clone();
        tokio::spawn(async move {
            let mut disk = disk;
            while let Some(job) = recv.recv().await {
                let job = match job {
                    Job::Change(job) => job,
                    Job::Drain(reply) => {
                        let _ = reply.send(());
                        break;
                    }
                };
                let available_now = *worker_available.borrow();
                let result = if available_now {
                    Self::execute(
                        files.clone(),
                        &published,
                        &source_retirement,
                        &mut disk,
                        job.grant,
                        job.change,
                        &worker_available,
                    )
                    .await
                } else {
                    Err(Error::Unavailable)
                };
                drop(job._pending);
                let _ = job.reply.send(result);
            }
        });
        Ok(Self {
            send,
            latest,
            source_generation,
            pending_changes: Arc::new(Mutex::new(0)),
            clients,
            available,
        })
    }
    pub async fn shutdown(&self) -> Result<()> {
        let (reply, done) = oneshot::channel();
        self.send
            .send(Job::Drain(reply))
            .await
            .map_err(|_| Error::Closed)?;
        done.await.map_err(|_| Error::Closed)
    }
    pub fn get(&self, grant: &ConnectionGrant) -> Result<SettingsSnapshot> {
        self.check_kind(grant)?;
        grant.publish(|| self.while_available(|| Ok(self.latest.borrow().clone())))?
    }
    pub fn subscribe(&self, grant: &ConnectionGrant) -> Result<watch::Receiver<SettingsSnapshot>> {
        self.check_kind(grant)?;
        grant.publish(|| self.while_available(|| Ok(self.latest.subscribe())))?
    }
    /// Internal source admission observes the B-local policy even for an
    /// authenticated bridge actor. This does not expose a settings read API.
    pub(in crate::runtime) fn observe_current(&self) -> watch::Receiver<SettingsSnapshot> {
        self.latest.subscribe()
    }
    pub(in crate::runtime) fn observe_availability(&self) -> watch::Receiver<bool> {
        self.available.subscribe()
    }
    pub(in crate::runtime) fn observe_source_generation(&self) -> watch::Receiver<(Uuid, bool)> {
        self.source_generation.subscribe()
    }
    fn check_kind(&self, grant: &ConnectionGrant) -> Result<()> {
        if !grant.is_normal_for(&self.clients) {
            return Err(Error::Unauthorized);
        }
        Ok(())
    }

    fn while_available<T>(&self, effect: impl FnOnce() -> Result<T>) -> Result<T> {
        let available = self.available.borrow();
        if !*available {
            return Err(Error::Unavailable);
        }
        effect()
    }
    pub fn change(
        &self,
        grant: ConnectionGrant,
        change: SetPolicy,
        accepted_local: bool,
    ) -> Result<oneshot::Receiver<Result<SettingsSnapshot>>> {
        // Only the actual accepted loopback websocket (never a bridge actor)
        // may supply this immutable admission fact; grant remains live through commit.
        if !accepted_local || !grant.normal_session() {
            return Err(Error::Unauthorized);
        }
        self.check_kind(&grant)?;
        grant.check()?;
        if change.expected_revision.is_some_and(|v| v.is_nil()) {
            return Err(Error::InvalidState);
        }
        let (reply, receive) = oneshot::channel();
        // Admission and pending-source publication share the actual grant
        // boundary; only the worker owns this marker after queue acceptance.
        grant.clone().publish(|| {
            self.while_available(|| {
                {
                    let mut count = self.pending_changes.lock().map_err(|_| Error::Internal)?;
                    *count = count.checked_add(1).ok_or(Error::Busy)?;
                    self.source_generation.send_modify(|state| state.1 = true);
                }
                let pending = PendingChange {
                    count: self.pending_changes.clone(),
                    sender: self.source_generation.clone(),
                };
                self.send
                    .try_send(Job::Change(ChangeJob {
                        grant,
                        change,
                        reply,
                        _pending: pending,
                    }))
                    .map_err(|e| match e {
                        mpsc::error::TrySendError::Full(_) => Error::Busy,
                        mpsc::error::TrySendError::Closed(_) => Error::Closed,
                    })
            })
        })??;
        Ok(receive)
    }
    async fn execute(
        files: Arc<StateFiles>,
        latest: &watch::Sender<SettingsSnapshot>,
        source_retirement: &watch::Sender<(Uuid, bool)>,
        disk: &mut Option<Disk>,
        grant: ConnectionGrant,
        change: SetPolicy,
        available: &watch::Sender<bool>,
    ) -> Result<SettingsSnapshot> {
        grant.check()?;
        if snapshot(disk).revision != change.expected_revision {
            return Err(Error::Conflict);
        }
        let policy = change.policy;
        let unchanged = disk.as_ref().is_some_and(|d| d.document.policy == policy);
        // Admission already blocked new starts. Preserve the current source
        // until the final real disk/CAS check and current-grant publication.
        let document = Document {
            schema_version: 1,
            revision: Uuid::new_v4(),
            policy,
        };
        let bytes = serde_json::to_vec(&document).map_err(|_| Error::Internal)?;
        if bytes.len() > MAX
            || sodashitsu_protocol::json::parse(
                &bytes,
                sodashitsu_protocol::json::Limits {
                    input_bytes: MAX,
                    output_bytes: MAX,
                    max_depth: 6,
                    max_nodes: 32,
                },
            )
            .is_err()
        {
            return Err(Error::InvalidState);
        }
        let expected = disk.clone();
        let recovery_expected = expected.clone();
        let recovery_document = document.clone();
        let recovery_files = files.clone();
        let output = Arc::new(Mutex::new(None));
        let result = output.clone();
        // Distinguish an observed backing-file failure/mismatch from an
        // ordinary stale client revision or revoked grant.
        let disk_changed = Arc::new(AtomicBool::new(false));
        let observed_change = disk_changed.clone();
        let grant_revoked = Arc::new(AtomicBool::new(false));
        let revoked = grant_revoked.clone();
        let publish = latest.clone();
        let retire_source = source_retirement.clone();
        let pool = files.pool.clone();
        let op = pool
            .start(TIMEOUT, move |ctx| {
                let value = (|| {
                    let parent = parent(&files, ctx).map_err(|error| {
                        observed_change.store(true, Ordering::Release);
                        error
                    })?;
                    let current = read(ctx, &parent).map_err(|error| {
                        observed_change.store(true, Ordering::Release);
                        error
                    })?;
                    if current != expected {
                        observed_change.store(true, Ordering::Release);
                        return Err(condition());
                    }
                    if unchanged {
                        grant.publish(|| ()).map_err(|_| {
                            revoked.store(true, Ordering::Release);
                            condition()
                        })?;
                        return Ok(expected);
                    }
                    let write = PreparedWrite::prepare(ctx, &parent, Path::new(FILE), &bytes)?;
                    write.commit_with_publication(
                        ctx,
                        None,
                        if expected.is_none() {
                            CommitMode::CreateOnly
                        } else {
                            CommitMode::Replace
                        },
                        || {
                            files.checked_parent(ctx).map_err(|_| {
                                observed_change.store(true, Ordering::Release);
                                condition()
                            })?;
                            let current = read(ctx, &parent).map_err(|error| {
                                observed_change.store(true, Ordering::Release);
                                error
                            })?;
                            if current != expected {
                                observed_change.store(true, Ordering::Release);
                                return Err(condition());
                            }
                            Ok(())
                        },
                        |rename| {
                            grant
                                .publish(|| {
                                    let generation = Uuid::new_v4();
                                    retire_source.send_replace((generation, true));
                                    rename()
                                })
                                .map_err(|_| {
                                    revoked.store(true, Ordering::Release);
                                    condition()
                                })?
                        },
                    )?;
                    let saved = read(ctx, &parent)?.ok_or_else(condition)?;
                    if saved.document != document {
                        return Err(condition());
                    }
                    publish.send_replace(snapshot(&Some(saved.clone())));
                    Ok(Some(saved))
                })();
                *result.lock().unwrap_or_else(|p| p.into_inner()) = Some(value);
                Ok(())
            })
            .map_err(|_| Error::Busy)?;
        let monitor = op.cancellation();
        match op.wait().await {
            Outcome::Finished(_) => (),
            Outcome::CommitInProgress(p) => {
                let _ = p.wait().await;
            }
            Outcome::Cancelled(_) | Outcome::TimedOut(_) => (),
        }
        let settled = monitor.settled().await;
        let actual = output.lock().unwrap_or_else(|p| p.into_inner()).take();
        if let Some(Ok(saved)) = actual.as_ref() {
            *disk = saved.clone();
            if settled.cancel_cause.is_none()
                && !settled.cleanup_incomplete
                && settled.effect != TargetEffect::Unknown
            {
                return Ok(snapshot(disk));
            }
        }
        let changed_on_disk = disk_changed.load(Ordering::Acquire);
        if settled.effect == TargetEffect::None && !changed_on_disk {
            if grant_revoked.load(Ordering::Acquire) {
                return Err(Error::Unauthorized);
            }
            return match actual {
                Some(Err(e)) if e.kind == Kind::ConditionChanged => Err(Error::Conflict),
                _ => Err(Error::Persistence),
            };
        }
        // After a detected mismatch, or an uncertain rename, use the same
        // bounded, settled secure readback. Never rewrite or repair the file.
        let pool = recovery_files.pool.clone();
        let readback = match pool.start(TIMEOUT, move |ctx| {
            read(ctx, &parent(&recovery_files, ctx)?)
        }) {
            Ok(op) => match op.wait().await {
                Outcome::Finished(r) => r.ok(),
                Outcome::CommitInProgress(p) => p.wait().await.ok(),
                Outcome::Cancelled(m) | Outcome::TimedOut(m) => {
                    m.settled().await;
                    None
                }
            },
            Err(_) => None,
        };
        if settled.effect == TargetEffect::None && changed_on_disk {
            return match readback {
                Some(current) => {
                    *disk = current;
                    let verified = snapshot(disk);
                    if *latest.borrow() != verified {
                        latest.send_replace(verified);
                    }
                    Err(Error::Conflict)
                }
                None => {
                    available.send_replace(false);
                    Err(Error::Persistence)
                }
            };
        }
        match readback {
            Some(actual) if actual == recovery_expected => {
                *disk = actual;
            }
            Some(Some(actual)) if actual.document == recovery_document => {
                *disk = Some(actual);
                let verified = snapshot(disk);
                if *latest.borrow() != verified {
                    latest.send_replace(verified);
                }
            }
            _ => {
                available.send_replace(false);
            }
        }
        Err(Error::Persistence)
    }
}
