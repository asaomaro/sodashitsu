//! Native CDP device registry. Only hashes are durable; mutations own their IO.
use crate::runtime::{
    Error, Result,
    lifecycle::{ClientLease, ConnectionGrant},
    storage::StateFiles,
};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use sodashitsu_persist::{
    self as persist, Kind, Stage, TargetEffect,
    atomic::{CommitMode, PreparedWrite},
    file::{self, BoundedFile, Metadata, ParentDir, ReadPolicy},
    operation::{Context, Outcome},
};
use std::{
    collections::BTreeSet,
    path::Path,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, SystemTime, UNIX_EPOCH},
};
use subtle::ConstantTimeEq;
use tokio::sync::{mpsc, oneshot, watch};
use uuid::Uuid;
const FILE: &str = "cdp-devices.json";
const MAX: usize = 128 * 1024;
const TIMEOUT: Duration = Duration::from_secs(5);
#[derive(Clone, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
struct Record {
    id: Uuid,
    title: String,
    secret_hash: String,
    created_ms: u64,
}
#[derive(Clone, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
struct Document {
    schema_version: u8,
    devices: Vec<Record>,
}
#[derive(Clone, PartialEq)]
struct Disk {
    doc: Document,
    metadata: Metadata,
}
#[derive(Clone)]
pub(in crate::runtime) struct Device {
    pub id: Uuid,
    pub title: String,
}
struct State {
    disk: Option<Disk>,
    devices: Vec<Record>,
    revoking: BTreeSet<Uuid>,
}
fn bad() -> persist::Error {
    persist::Error::new(Kind::ConditionChanged, Stage::Read)
}
fn parent<'a>(files: &StateFiles, ctx: &'a Context) -> persist::Result<ParentDir<'a>> {
    files.checked_parent(ctx).map_err(|_| bad())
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
        return Err(bad());
    }
    #[cfg(target_os = "linux")]
    {
        use std::os::unix::fs::MetadataExt;
        let actual = std::fs::symlink_metadata(parent.path().join(FILE))
            .map_err(|e| persist::Error::from_io(e, Stage::Stat))?;
        if actual.nlink() != 1
            || actual.dev() != metadata.identity.device
            || actual.ino() != metadata.identity.inode
        {
            return Err(bad());
        }
    }
    let value = sodashitsu_protocol::json::parse(
        &bytes,
        sodashitsu_protocol::json::Limits {
            input_bytes: MAX,
            output_bytes: MAX,
            max_depth: 8,
            max_nodes: 512,
        },
    )
    .map_err(|_| bad())?;
    let doc: Document = serde_json::from_value(value).map_err(|_| bad())?;
    let mut ids = BTreeSet::new();
    if doc.schema_version != 1
        || doc.devices.len() > 64
        || doc.devices.iter().any(|d| {
            d.id.is_nil()
                || !ids.insert(d.id)
                || d.title.encode_utf16().count() > 256
                || !valid_hex(&d.secret_hash)
        })
    {
        return Err(bad());
    }
    Ok(Some(Disk { doc, metadata }))
}
fn valid_hex(s: &str) -> bool {
    s.len() == 64
        && s.bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}
fn to_hex(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut s = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        s.push(HEX[(b >> 4) as usize] as char);
        s.push(HEX[(b & 15) as usize] as char)
    }
    s
}
fn hash(secret: &str) -> String {
    to_hex(&Sha256::digest(secret.as_bytes()))
}
fn secret() -> Result<String> {
    let mut bytes = [0u8; 32];
    getrandom::fill(&mut bytes).map_err(|_| Error::Internal)?;
    Ok(to_hex(&bytes))
}
pub(in crate::runtime) enum Operation {
    Register { title: String },
    Forget { id: Uuid },
}
enum Accepted {
    Register {
        title: String,
        source: Arc<Mutex<bool>>,
    },
    Forget {
        record: Record,
    },
}
pub(in crate::runtime) enum Reply {
    Registered { device: Device, secret: String },
    Forgotten,
}
struct Job {
    op: Accepted,
    grant: ConnectionGrant,
    _lease: Arc<ClientLease>,
    reply: oneshot::Sender<Result<Reply>>,
}
enum Request {
    Job(Job),
    Drain(oneshot::Sender<()>),
}
#[derive(Clone)]
pub(in crate::runtime) struct Store {
    tx: mpsc::Sender<Request>,
    state: Arc<Mutex<State>>,
    available: watch::Sender<bool>,
}
impl Store {
    pub async fn load(files: Arc<StateFiles>) -> Result<Self> {
        let read_files = files.clone();
        let op = files
            .pool
            .start(TIMEOUT, move |ctx| read(ctx, &parent(&read_files, ctx)?))
            .map_err(|_| Error::Persistence)?;
        let disk = match op.wait().await {
            Outcome::Finished(r) => r.map_err(|_| Error::InvalidState)?,
            Outcome::CommitInProgress(p) => p.wait().await.map_err(|_| Error::InvalidState)?,
            Outcome::Cancelled(m) | Outcome::TimedOut(m) => {
                m.settled().await;
                return Err(Error::Persistence);
            }
        };
        let devices = disk
            .as_ref()
            .map(|d| d.doc.devices.clone())
            .unwrap_or_default();
        let state = Arc::new(Mutex::new(State {
            disk,
            devices,
            revoking: BTreeSet::new(),
        }));
        let (available, _) = watch::channel(true);
        let (tx, mut rx) = mpsc::channel::<Request>(8);
        let worker_state = state.clone();
        let worker_available = available.clone();
        tokio::spawn(async move {
            while let Some(request) = rx.recv().await {
                match request {
                    Request::Drain(reply) => {
                        let _ = reply.send(());
                        break;
                    }
                    Request::Job(job) => {
                        let forget = matches!(&job.op, Accepted::Forget { .. });
                        let result = Self::execute(
                            files.clone(),
                            &worker_state,
                            &worker_available,
                            job.grant,
                            job.op,
                        )
                        .await;
                        if forget && result.is_err() {
                            worker_available.send_replace(false);
                        }
                        let _ = job.reply.send(result);
                        drop(job._lease);
                    }
                }
            }
        });
        Ok(Self {
            tx,
            state,
            available,
        })
    }
    pub fn available(&self) -> bool {
        *self.available.borrow()
    }
    pub fn observe_available(&self) -> watch::Receiver<bool> {
        self.available.subscribe()
    }
    pub fn list(&self) -> Result<Vec<Device>> {
        if !*self.available.borrow() {
            return Err(Error::Unavailable);
        }
        let state = self.state.lock().map_err(|_| Error::Internal)?;
        Ok(state
            .devices
            .iter()
            .map(|v| Device {
                id: v.id,
                title: v.title.clone(),
            })
            .collect())
    }
    pub fn verify(&self, id: Uuid, secret: &str) -> Result<Option<Device>> {
        if !*self.available.borrow() {
            return Err(Error::Unavailable);
        }
        if !valid_hex(secret) {
            return Ok(None);
        }
        let digest = hash(secret);
        let state = self.state.lock().map_err(|_| Error::Internal)?;
        let record = state
            .devices
            .iter()
            .find(|r| r.id == id && bool::from(r.secret_hash.as_bytes().ct_eq(digest.as_bytes())));
        if record.is_some() && state.revoking.contains(&id) {
            return Err(Error::Busy);
        }
        Ok(record.map(|r| Device {
            id: r.id,
            title: r.title.clone(),
        }))
    }
    /// Caller holds the actual viewer/actor admission gate for this call.
    pub fn submit_admitted(
        &self,
        op: Operation,
        grant: ConnectionGrant,
        lease: Arc<ClientLease>,
        source: Option<Arc<Mutex<bool>>>,
    ) -> Result<oneshot::Receiver<Result<Reply>>> {
        if !*self.available.borrow() {
            return Err(Error::Unavailable);
        }
        let (reply, rx) = oneshot::channel();
        {
            let mut state = self.state.lock().map_err(|_| Error::Internal)?;
            let (op, revoking) = match op {
                Operation::Register { title } => (
                    Accepted::Register {
                        title,
                        source: source.ok_or(Error::InvalidInput)?,
                    },
                    None,
                ),
                Operation::Forget { id } => {
                    if state.revoking.contains(&id) {
                        return Err(Error::Busy);
                    }
                    let record = state
                        .devices
                        .iter()
                        .find(|record| record.id == id)
                        .cloned()
                        .ok_or(Error::NotFound)?;
                    state.revoking.insert(id);
                    (Accepted::Forget { record }, Some(id))
                }
            };
            if self
                .tx
                .try_send(Request::Job(Job {
                    op,
                    grant,
                    _lease: lease,
                    reply,
                }))
                .is_err()
            {
                if let Some(id) = revoking {
                    state.revoking.remove(&id);
                }
                return Err(Error::Busy);
            }
            Ok::<(), Error>(())
        }?;
        Ok(rx)
    }
    pub async fn shutdown(&self) -> Result<()> {
        let (reply, rx) = oneshot::channel();
        self.tx
            .send(Request::Drain(reply))
            .await
            .map_err(|_| Error::Closed)?;
        rx.await.map_err(|_| Error::Closed)
    }
    async fn execute(
        files: Arc<StateFiles>,
        state: &Arc<Mutex<State>>,
        available: &watch::Sender<bool>,
        grant: ConnectionGrant,
        op: Accepted,
    ) -> Result<Reply> {
        if !*available.borrow() {
            return Err(Error::Unavailable);
        }
        let (expected, mut records) = {
            let s = state.lock().map_err(|_| Error::Internal)?;
            (s.disk.clone(), s.devices.clone())
        };
        let (reply, source, forgotten) = match op {
            Accepted::Register { title, source } => {
                grant.check()?;
                if records.len() >= 64 || title.encode_utf16().count() > 256 {
                    return Err(Error::ResourceLimit);
                }
                let secret = secret()?;
                let id = Uuid::new_v4();
                let created_ms = SystemTime::now()
                    .duration_since(UNIX_EPOCH)
                    .map_err(|_| Error::Internal)?
                    .as_millis()
                    .try_into()
                    .map_err(|_| Error::Internal)?;
                records.push(Record {
                    id,
                    title: title.clone(),
                    secret_hash: hash(&secret),
                    created_ms,
                });
                (
                    Reply::Registered {
                        device: Device { id, title },
                        secret,
                    },
                    Some(source),
                    None,
                )
            }
            Accepted::Forget { record } => {
                if !records.iter().any(|current| current == &record) {
                    return Err(Error::Conflict);
                }
                records.retain(|r| r.id != record.id);
                (Reply::Forgotten, None, Some(record.id))
            }
        };
        let doc = Document {
            schema_version: 1,
            devices: records.clone(),
        };
        let bytes = serde_json::to_vec(&doc).map_err(|_| Error::Internal)?;
        if bytes.len() > MAX {
            return Err(Error::ResourceLimit);
        }
        let result = Arc::new(Mutex::new(None));
        let output = result.clone();
        let disk_expected = expected.clone();
        let disk_fault = Arc::new(AtomicBool::new(false));
        let observed = disk_fault.clone();
        let pool = files.pool.clone();
        let op = pool
            .start(TIMEOUT, move |ctx| {
                let value = (|| {
                    let parent = parent(&files, ctx).map_err(|e| {
                        observed.store(true, Ordering::Release);
                        e
                    })?;
                    if read(ctx, &parent).map_err(|e| {
                        observed.store(true, Ordering::Release);
                        e
                    })? != disk_expected
                    {
                        observed.store(true, Ordering::Release);
                        return Err(bad());
                    }
                    let prepared = PreparedWrite::prepare(ctx, &parent, Path::new(FILE), &bytes)?;
                    prepared.commit_with_publication(
                        ctx,
                        None,
                        if disk_expected.is_none() {
                            CommitMode::CreateOnly
                        } else {
                            CommitMode::Replace
                        },
                        || {
                            files.checked_parent(ctx).map_err(|_| {
                                observed.store(true, Ordering::Release);
                                bad()
                            })?;
                            if read(ctx, &parent).map_err(|e| {
                                observed.store(true, Ordering::Release);
                                e
                            })? != disk_expected
                            {
                                observed.store(true, Ordering::Release);
                                return Err(bad());
                            }
                            Ok(())
                        },
                        |rename| match source {
                            None => rename(),
                            Some(source) => grant
                                .publish(|| {
                                    let live = source.lock().map_err(|_| bad())?;
                                    if !*live {
                                        return Err(bad());
                                    }
                                    rename()
                                })
                                .map_err(|_| bad())?,
                        },
                    )?;
                    let saved = read(ctx, &parent)?.ok_or_else(bad)?;
                    if saved.doc != doc {
                        return Err(bad());
                    }
                    Ok(saved)
                })();
                *output.lock().unwrap_or_else(|e| e.into_inner()) = Some(value);
                Ok(())
            })
            .map_err(|_| Error::Busy)?;
        let monitor = op.cancellation();
        match op.wait().await {
            Outcome::Finished(_) => {}
            Outcome::CommitInProgress(p) => {
                let _ = p.wait().await;
            }
            Outcome::Cancelled(_) | Outcome::TimedOut(_) => {}
        }
        let settled = monitor.settled().await;
        let result = result.lock().unwrap_or_else(|e| e.into_inner()).take();
        if let Some(Ok(saved)) = result {
            if settled.effect != TargetEffect::Unknown
                && !settled.cleanup_incomplete
                && settled.cancel_cause.is_none()
            {
                let mut state = state.lock().map_err(|_| Error::Internal)?;
                state.disk = Some(saved);
                state.devices = records;
                if let Some(id) = forgotten {
                    state.revoking.remove(&id);
                }
                return Ok(reply);
            }
        }
        // A revoked source/authorization before any effect is not a file
        // fault. Real-file conflict or an uncertain commit fails closed.
        if settled.effect == TargetEffect::None && !disk_fault.load(Ordering::Acquire) {
            return Err(Error::Unauthorized);
        }
        available.send_replace(false);
        Err(Error::Persistence)
    }
}
