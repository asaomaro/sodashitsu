//! Own complete agent snapshots and their real I/O through cancellation.
mod archive;
mod import;
mod install;
mod native;
use super::{
    Error, agents,
    bridge::realm::WeakActor,
    lifecycle::{Clients, ConnectionGrant, Status},
    panes::BindingScope,
    storage::StateFiles,
};
pub(super) use import::{FinishedUpload, PreparedUpload, UploadedPart};
pub(super) use install::ReadyInstall;
use sodashitsu_agent_usage::Sources;
use sodashitsu_persist::{
    Error as PersistError, Kind, Stage,
    operation::{CancelDecision, Context, OperationPool, Outcome},
};
pub(super) use sodashitsu_protocol::agent_transfer::{FINISH_TIME, READ_TIME, START_TIME};
use sodashitsu_protocol::{
    agent_report::State as Report,
    agent_transfer::{Manifest, Read, Start, TRANSFER_LIFETIME as LIFETIME},
};
#[cfg(unix)]
use std::os::unix::fs::FileExt;
#[cfg(windows)]
use std::os::windows::fs::FileExt;
#[cfg(test)]
use std::time::Duration;
use std::{
    collections::BTreeMap,
    fs::File,
    io::ErrorKind,
    sync::{Arc, Mutex},
};
use tokio::{
    sync::{OwnedSemaphorePermit, Semaphore},
    time::{self, Instant},
};
use uuid::Uuid;

const CAPACITY: u32 = 4;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Failure {
    Agent(agents::Failure),
    TimedOut,
    ResultUnknown,
    SyncUnknown,
    Unsupported,
    Transport,
}
impl From<agents::Failure> for Failure {
    fn from(e: agents::Failure) -> Self {
        Self::Agent(e)
    }
}
type Result<T> = std::result::Result<T, Failure>;

fn read_exact_at(file: &File, mut buf: &mut [u8], mut offset: u64) -> std::io::Result<()> {
    #[cfg(unix)]
    {
        file.read_exact_at(buf, offset)
    }
    #[cfg(windows)]
    {
        while !buf.is_empty() {
            let n = file.seek_read(buf, offset)?;
            if n == 0 {
                return Err(std::io::Error::new(
                    ErrorKind::UnexpectedEof,
                    "failed to fill whole buffer",
                ));
            }
            buf = &mut buf[n..];
            offset += n as u64;
        }
        Ok(())
    }
}

fn persist(error: PersistError) -> Failure {
    match error.effect {
        sodashitsu_persist::TargetEffect::Replaced => return Failure::SyncUnknown,
        sodashitsu_persist::TargetEffect::Unknown => return Failure::ResultUnknown,
        sodashitsu_persist::TargetEffect::None => {}
    }
    match error.kind {
        Kind::Cancelled | Kind::TimedOut => Failure::TimedOut,
        Kind::PoolFull => agents::Failure::Busy.into(),
        Kind::ParentChanged | Kind::IdentityChanged | Kind::ConditionChanged => {
            agents::Failure::Changed.into()
        }
        Kind::InvalidLimit | Kind::TooLarge | Kind::Io(ErrorKind::InvalidData) => {
            agents::Failure::Invalid.into()
        }
        _ => agents::Failure::Internal.into(),
    }
}

#[derive(Clone)]
pub(super) struct Owner {
    connection: ConnectionGrant,
    attachment: Option<WeakActor>,
}
impl Owner {
    pub(super) fn new(connection: ConnectionGrant, attachment: Option<WeakActor>) -> Self {
        Self {
            connection,
            attachment,
        }
    }

    pub(super) fn id(&self) -> Uuid {
        self.connection.id()
    }

    pub(super) fn connection(&self) -> &ConnectionGrant {
        &self.connection
    }

    pub(super) fn attachment(&self) -> Option<&WeakActor> {
        self.attachment.as_ref()
    }

    async fn attachment_ended(attachment: Option<&WeakActor>) {
        if let Some(attachment) = attachment {
            attachment.ended().await;
        } else {
            std::future::pending::<()>().await;
        }
    }

    pub(super) fn publish<T>(&self, effect: impl FnOnce() -> Result<T>) -> Result<T> {
        self.connection
            .publish_with_attachment(self.attachment(), effect)
            .map_err(agents::runtime)?
    }
}

struct Snapshot {
    file: File,
    manifest: Manifest,
    scope: Option<Arc<BindingScope>>,
    _slot: OwnedSemaphorePermit,
}

pub(super) struct Prepared {
    owner: Uuid,
    id: Uuid,
    snapshot: Arc<Snapshot>,
}
impl Prepared {
    pub(super) fn encode(&self, request: u32) -> Result<String> {
        self.snapshot
            .manifest
            .encode_start(request, self.id)
            .map_err(|_| agents::Failure::Internal.into())
    }
}

#[derive(Clone)]
struct Registered {
    owner: Uuid,
    expires: Instant,
    snapshot: Arc<Snapshot>,
}

pub(super) struct Part {
    id: Uuid,
    registered: Registered,
    total: u64,
    bytes: Vec<u8>,
}
impl Part {
    pub(super) fn encode(&self, request: u32, read: &Read) -> Result<String> {
        read.encode_reply(request, self.total, &self.bytes)
            .map_err(|_| agents::Failure::Internal.into())
    }
}

#[derive(Clone, Copy)]
pub(super) struct Expiry {
    id: Uuid,
    owner: Uuid,
    expires: Instant,
}

#[cfg(test)]
#[derive(Clone, Copy)]
pub(in crate::runtime) enum WireStage {
    Acceptance,
    Flush,
}

#[cfg(test)]
type WirePause = (
    tokio::sync::oneshot::Sender<()>,
    tokio::sync::oneshot::Receiver<()>,
);

#[derive(Clone, Copy)]
enum IoMode {
    Snapshot,
    Durable,
}

pub(super) struct Broker {
    clients: Arc<Clients>,
    files: Arc<StateFiles>,
    pool: OperationPool,
    slots: Arc<Semaphore>,
    native_writer: Arc<Semaphore>,
    transfers: Mutex<BTreeMap<Uuid, Registered>>,
    uploads: Mutex<BTreeMap<Uuid, import::Upload>>,
    #[cfg(test)]
    pause_upload_start: Mutex<Option<tests::Pause>>,
    #[cfg(all(test, target_env = "gnu"))]
    pause_upload_registration: Mutex<Option<tests::Pause>>,
    #[cfg(test)]
    pause_upload_part: Mutex<Option<tests::Pause>>,
    #[cfg(test)]
    pause_upload_finish: Mutex<Option<tests::Pause>>,
    #[cfg(test)]
    fail_upload_sync: std::sync::atomic::AtomicBool,
    #[cfg(test)]
    fail_upload_write: std::sync::atomic::AtomicBool,
    #[cfg(test)]
    observe_upload_peer: Mutex<Option<tokio::sync::oneshot::Sender<WeakActor>>>,
    #[cfg(test)]
    pause_upload_after_claim: Mutex<Option<tests::Pause>>,
    #[cfg(test)]
    pause_read: Mutex<Option<tests::Pause>>,
    #[cfg(test)]
    pause_wire: Mutex<[Option<WirePause>; 2]>,
    #[cfg(test)]
    lose_reply: std::sync::atomic::AtomicBool,
    #[cfg(test)]
    native_fixture: install::Fixture,
}

impl Broker {
    pub(super) fn new(files: Arc<StateFiles>, clients: Arc<Clients>) -> Arc<Self> {
        Arc::new(Self {
            clients,
            files,
            pool: OperationPool::with_limit(CAPACITY as usize)
                .expect("valid transfer I/O capacity"),
            slots: Arc::new(Semaphore::new(CAPACITY as usize)),
            native_writer: Arc::new(Semaphore::new(1)),
            transfers: Mutex::new(BTreeMap::new()),
            uploads: Mutex::new(BTreeMap::new()),
            #[cfg(test)]
            pause_upload_start: Mutex::new(None),
            #[cfg(all(test, target_env = "gnu"))]
            pause_upload_registration: Mutex::new(None),
            #[cfg(test)]
            pause_upload_part: Mutex::new(None),
            #[cfg(test)]
            pause_upload_finish: Mutex::new(None),
            #[cfg(test)]
            fail_upload_sync: false.into(),
            #[cfg(test)]
            fail_upload_write: false.into(),
            #[cfg(test)]
            observe_upload_peer: Mutex::new(None),
            #[cfg(test)]
            pause_upload_after_claim: Mutex::new(None),
            #[cfg(test)]
            pause_read: Mutex::new(None),
            #[cfg(test)]
            pause_wire: Mutex::new([None, None]),
            #[cfg(test)]
            lose_reply: false.into(),
            #[cfg(test)]
            native_fixture: Default::default(),
        })
    }

    #[cfg(test)]
    pub(in crate::runtime) fn fail_upload_sync_for_test(&self) {
        self.fail_upload_sync
            .store(true, std::sync::atomic::Ordering::Release);
    }

    #[cfg(test)]
    pub(in crate::runtime) fn pause_import_finish_for_test(
        &self,
    ) -> (
        tokio::sync::oneshot::Receiver<()>,
        tokio::sync::oneshot::Sender<()>,
    ) {
        let (pause, entered, release) = tests::pause();
        assert!(
            self.pause_upload_finish
                .lock()
                .unwrap()
                .replace(pause)
                .is_none()
        );
        (entered, release)
    }

    #[cfg(all(test, target_env = "gnu"))]
    pub(in crate::runtime) fn pause_import_part_for_test(
        &self,
    ) -> (
        tokio::sync::oneshot::Receiver<()>,
        tokio::sync::oneshot::Sender<()>,
    ) {
        let (pause, entered, release) = tests::pause();
        assert!(
            self.pause_upload_part
                .lock()
                .unwrap()
                .replace(pause)
                .is_none()
        );
        (entered, release)
    }

    #[cfg(test)]
    pub(in crate::runtime) fn observe_import_peer_for_test(
        &self,
    ) -> tokio::sync::oneshot::Receiver<WeakActor> {
        let (notify, observer) = tokio::sync::oneshot::channel();
        assert!(
            self.observe_upload_peer
                .lock()
                .unwrap()
                .replace(notify)
                .is_none()
        );
        observer
    }

    #[cfg(test)]
    pub(in crate::runtime) fn available_for_test(&self) -> usize {
        self.slots.available_permits()
    }

    #[cfg(test)]
    pub(in crate::runtime) fn pause_wire_for_test(
        &self,
        stage: WireStage,
    ) -> (
        tokio::sync::oneshot::Receiver<()>,
        tokio::sync::oneshot::Sender<()>,
    ) {
        let (entered, observed) = tokio::sync::oneshot::channel();
        let (proceed, release) = tokio::sync::oneshot::channel();
        assert!(
            self.pause_wire.lock().unwrap()[stage as usize]
                .replace((entered, release))
                .is_none()
        );
        (observed, proceed)
    }

    #[cfg(test)]
    pub(in crate::runtime) async fn before_wire_for_test(&self, stage: WireStage) {
        let pause = self.pause_wire.lock().unwrap()[stage as usize].take();
        if let Some((entered, release)) = pause {
            let _ = entered.send(());
            let _ = release.await;
        }
    }

    #[cfg(test)]
    pub(in crate::runtime) fn lose_reply_for_test(&self) {
        self.lose_reply
            .store(true, std::sync::atomic::Ordering::Release);
    }

    #[cfg(test)]
    pub(in crate::runtime) fn take_lost_reply_for_test(&self) -> bool {
        self.lose_reply
            .swap(false, std::sync::atomic::Ordering::AcqRel)
    }

    pub(super) async fn drain(&self) -> super::Result<()> {
        let existing = {
            let mut transfers = self.transfers.lock().map_err(|_| Error::Internal)?;
            std::mem::take(&mut *transfers)
        };
        drop(existing);
        let uploads = {
            let mut uploads = self.uploads.lock().map_err(|_| Error::Internal)?;
            std::mem::take(&mut *uploads)
        };
        drop(uploads);
        let _all = self
            .slots
            .acquire_many(CAPACITY)
            .await
            .map_err(|_| Error::ShutdownIncomplete)?;
        self.slots.close();
        Ok(())
    }

    fn current(&self, owner: &Owner) -> Result<()> {
        if !owner.connection.belongs_to(&self.clients) {
            return Err(agents::Failure::Unauthorized.into());
        }
        owner.publish(|| Ok(()))
    }

    fn reserve(&self, owner: &Owner) -> Result<OwnedSemaphorePermit> {
        self.current(owner)?;
        self.slots
            .clone()
            .try_acquire_owned()
            .map_err(|_| agents::Failure::Busy.into())
    }

    pub(super) async fn prepare(
        &self,
        owner: &Owner,
        scope: &Arc<BindingScope>,
        request: Start,
        sources: Arc<Sources>,
        deadline: Instant,
    ) -> Result<Prepared> {
        let Report::Reported {
            engine, session, ..
        } = scope.check_report()?
        else {
            return Err(agents::Failure::NotFound.into());
        };
        if *engine != request.engine.into() || session.as_str() != request.session_id.to_string() {
            return Err(agents::Failure::Changed.into());
        }
        self.create(owner, Some(scope.clone()), deadline, move |ctx, file| {
            sources.export(ctx, &request, file)
        })
        .await
    }

    async fn create(
        &self,
        owner: &Owner,
        scope: Option<Arc<BindingScope>>,
        deadline: Instant,
        capture: impl FnOnce(&Context, &mut File) -> sodashitsu_persist::Result<Option<Manifest>>
        + Send
        + 'static,
    ) -> Result<Prepared> {
        let slot = self.reserve(owner)?;
        let id = sodashitsu_domain::new_id().map_err(|_| agents::Failure::Internal)?;
        let files = self.files.clone();
        let report = scope.clone();
        let snapshot = self
            .snapshot_io(owner, scope.as_deref(), deadline, move |context| {
                let directory = files
                    .checked_parent(context)
                    .map_err(|_| PersistError::new(Kind::ParentChanged, Stage::Prepare))?;
                let mut file = directory.anonymous_file(context)?;
                let manifest = capture(context, &mut file)?;
                directory.verify_current(context)?;
                files
                    .checked_parent(context)
                    .map_err(|_| PersistError::new(Kind::ParentChanged, Stage::Prepare))?;
                Ok(manifest.map(|manifest| {
                    Arc::new(Snapshot {
                        file,
                        manifest,
                        scope: report,
                        _slot: slot,
                    })
                }))
            })
            .await?
            .ok_or(agents::Failure::NotFound)?;
        Ok(Prepared {
            owner: owner.id(),
            id,
            snapshot,
        })
    }

    /// The caller holds the current report, connection and attachment gate.
    /// It retains Prepared until after leaving that gate, including rollback.
    pub(super) fn register(
        &self,
        owner: Uuid,
        prepared: &Prepared,
        deadline: Instant,
        accept: impl FnOnce() -> Result<()>,
    ) -> Result<Expiry> {
        if prepared.owner != owner {
            return Err(agents::Failure::NotFound.into());
        }
        let mut transfers = self
            .transfers
            .lock()
            .map_err(|_| agents::Failure::Internal)?;
        if Instant::now() >= deadline {
            return Err(Failure::TimedOut);
        }
        let std::collections::btree_map::Entry::Vacant(entry) = transfers.entry(prepared.id) else {
            return Err(agents::Failure::Internal.into());
        };
        let expires = Instant::now() + LIFETIME;
        entry.insert(Registered {
            owner,
            expires,
            snapshot: prepared.snapshot.clone(),
        });
        if let Err(error) = accept() {
            transfers.remove(&prepared.id);
            return Err(error);
        }
        Ok(Expiry {
            id: prepared.id,
            owner,
            expires,
        })
    }

    pub(super) fn watch(self: &Arc<Self>, owner: &Owner, expiry: Expiry) {
        let Ok(mut closed) = owner.connection.cancellation() else {
            self.retire(expiry);
            return;
        };
        let broker = Arc::downgrade(self);
        let attachment = owner.attachment.clone();
        tokio::spawn(async move {
            tokio::select! {
                _ = time::sleep_until(expiry.expires) => {}
                _ = closed.changed() => {}
                _ = Owner::attachment_ended(attachment.as_ref()) => {}
            }
            if let Some(broker) = broker.upgrade() {
                broker.retire(expiry);
            }
        });
    }

    fn retire(&self, expiry: Expiry) {
        let removed = self.update(|transfers| {
            if transfers
                .get(&expiry.id)
                .is_some_and(|entry| entry.owner == expiry.owner && entry.expires == expiry.expires)
            {
                transfers.remove(&expiry.id)
            } else {
                None
            }
        });
        if removed.is_none() {
            self.clients.fault();
        }
        drop(removed);
    }

    pub(super) fn owner_left(&self, owner: Uuid) {
        self.remove_owner_uploads(owner);
        let removed = self.update(|transfers| {
            let ids: Vec<_> = transfers
                .iter()
                .filter_map(|(id, entry)| (entry.owner == owner).then_some(*id))
                .collect();
            ids.into_iter()
                .filter_map(|id| transfers.remove(&id))
                .collect::<Vec<_>>()
        });
        if removed.is_none() {
            self.clients.fault();
        }
        drop(removed);
    }

    fn update<T>(&self, apply: impl FnOnce(&mut BTreeMap<Uuid, Registered>) -> T) -> Option<T> {
        self.transfers
            .lock()
            .ok()
            .map(|mut transfers| apply(&mut transfers))
    }

    pub(super) async fn read(&self, owner: &Owner, read: &Read, deadline: Instant) -> Result<Part> {
        if !owner.connection.belongs_to(&self.clients) {
            return Err(agents::Failure::Unauthorized.into());
        }
        let registered = owner.publish(|| {
            self.update(|transfers| {
                transfers
                    .get(&read.id)
                    .filter(|entry| entry.owner == owner.id() && Instant::now() < entry.expires)
                    .cloned()
            })
            .ok_or(agents::Failure::Internal)?
            .ok_or(agents::Failure::NotFound.into())
        })?;
        let snapshot = registered.snapshot.clone();
        let scope = registered.snapshot.scope.as_deref();
        if let Some(scope) = scope {
            scope.check_report()?;
        }
        let (start, total) = if let Some(name) = &read.memory {
            let mut offset = snapshot.manifest.bytes;
            let row = snapshot
                .manifest
                .memories
                .iter()
                .find(|memory| {
                    if &memory.name == name {
                        true
                    } else {
                        offset += memory.bytes;
                        false
                    }
                })
                .ok_or(agents::Failure::NotFound)?;
            (offset, row.bytes)
        } else {
            (0, snapshot.manifest.bytes)
        };
        let count = read.length(total).ok_or(agents::Failure::Invalid)?;
        let offset = start + read.offset;
        #[cfg(test)]
        let pause = self.pause_read.lock().unwrap().take();
        let result = self
            .snapshot_io(
                owner,
                scope,
                deadline.min(registered.expires),
                move |context| {
                    #[cfg(test)]
                    if let Some(pause) = pause {
                        pause.block();
                    }
                    context.ensure_live()?;
                    let mut data = vec![0; count];
                    if !data.is_empty() {
                        read_exact_at(&snapshot.file, &mut data, offset)
                            .map_err(|e| PersistError::from_io(e, Stage::Read))?;
                    }
                    context.ensure_live()?;
                    Ok(data)
                },
            )
            .await;
        if Instant::now() >= registered.expires {
            return Err(agents::Failure::NotFound.into());
        }
        Ok(Part {
            id: read.id,
            registered,
            total,
            bytes: result?,
        })
    }

    /// The source report and connection must still authorize the ready reply.
    pub(super) fn publish_part(
        &self,
        owner: &Owner,
        part: &Part,
        deadline: Instant,
        accept: impl FnOnce() -> Result<()>,
    ) -> Result<()> {
        let publish = || {
            self.update(|transfers| {
                if transfers.get(&part.id).is_none_or(|entry| {
                    owner.id() != entry.owner
                        || !Arc::ptr_eq(&entry.snapshot, &part.registered.snapshot)
                        || Instant::now() >= entry.expires
                }) {
                    return Err(agents::Failure::NotFound.into());
                }
                if Instant::now() >= deadline {
                    return Err(Failure::TimedOut);
                }
                accept()
            })
            .ok_or(agents::Failure::Internal)?
        };
        if let Some(scope) = &part.registered.snapshot.scope {
            scope.publish_report(owner.connection(), owner.attachment(), || Ok(publish()))?
        } else {
            owner.publish(publish)
        }
    }

    async fn snapshot_io<T: Send + 'static>(
        &self,
        owner: &Owner,
        scope: Option<&BindingScope>,
        deadline: Instant,
        work: impl FnOnce(&Context) -> sodashitsu_persist::Result<T> + Send + 'static,
    ) -> Result<T> {
        self.wait_io(owner, scope, deadline, IoMode::Snapshot, work)
            .await
    }

    async fn wait_io<T: Send + 'static>(
        &self,
        owner: &Owner,
        scope: Option<&BindingScope>,
        deadline: Instant,
        mode: IoMode,
        work: impl FnOnce(&Context) -> sodashitsu_persist::Result<T> + Send + 'static,
    ) -> Result<T> {
        let now = Instant::now();
        if now >= deadline {
            return Err(Failure::TimedOut);
        }
        let mut stopped = self.clients.subscribe();
        let mut closed = owner.connection.cancellation().map_err(agents::runtime)?;
        let changed = async {
            if let Some(scope) = scope {
                scope.report_ended().await;
            } else {
                std::future::pending::<()>().await;
            }
        };
        let operation = self.pool.start(deadline - now, work).map_err(persist)?;
        let cancel = operation.cancellation();
        let wait = operation.wait();
        tokio::pin!(wait);
        let stop = tokio::select! {
            biased;
            _ = async { let _ = stopped.wait_for(|status| *status != Status::Running).await; } => agents::Failure::Unauthorized.into(),
            _ = async { let _ = closed.wait_for(|closed| *closed).await; } => agents::Failure::Unauthorized.into(),
            _ = Owner::attachment_ended(owner.attachment()) => agents::Failure::Unauthorized.into(),
            _ = changed => agents::Failure::Changed.into(),
            _ = time::sleep_until(deadline) => Failure::TimedOut,
            outcome = &mut wait => {
                return match outcome {
                    Outcome::Finished(result) => result.map_err(persist),
                    Outcome::TimedOut(_) | Outcome::Cancelled(_) => Err(Failure::TimedOut),
                    Outcome::CommitInProgress(_) if matches!(mode, IoMode::Durable) => {
                        Err(Failure::ResultUnknown)
                    }
                    Outcome::CommitInProgress(pending) => {
                        // Snapshot I/O cannot commit a public write.
                        let _ = pending.wait().await;
                        Err(agents::Failure::Internal.into())
                    }
                };
            },
        };
        // A timed-out caller may inspect an accepted write using the receipt.
        // The physical worker holds the file and permit through settlement.
        match cancel.cancel() {
            CancelDecision::CommitInProgress
                if matches!(mode, IoMode::Durable) && stop == Failure::TimedOut =>
            {
                Err(Failure::ResultUnknown)
            }
            CancelDecision::Finished
                if matches!(mode, IoMode::Durable) && stop == Failure::TimedOut =>
            {
                match wait.await {
                    Outcome::Finished(result) => result.map_err(persist),
                    Outcome::CommitInProgress(_) => Err(Failure::ResultUnknown),
                    _ => Err(stop),
                }
            }
            _ => Err(stop),
        }
    }
}

#[cfg(test)]
mod tests;
