//! Actual-session readonly inspection. Cached UUIDs never authorize a caller.
mod owner;
mod records;
pub(super) use super::files::Failure;
use super::{
    caller::CallerGrant,
    files::{self, InspectionBinding},
    lifecycle::{Clients, Status},
    panes::Source,
    storage::StateFiles,
};
use crate::auth::{AuthService, Secret, Verifier};
use records::{Record, Records};
use sodashitsu_extension_host::controller::runtime::Clock;
use sodashitsu_work_inspection::{self as core, Id, Kind, limits};
use std::{
    sync::{Arc, Mutex, OnceLock},
    time::{Duration, Instant},
};
use tokio::sync::{mpsc, oneshot};
type Result<T> = std::result::Result<T, Failure>;
pub(super) struct Broker {
    auth: AuthService,
    source: Source,
    clients: Arc<Clients>,
    files: Arc<StateFiles>,
    binding: Arc<files::Broker>,
    clock: Arc<dyn Clock>,
    sources: Arc<core::TrustedSources>,
    records: Mutex<Records>,
    send: mpsc::Sender<Job>,
    queue: Arc<tokio::sync::Semaphore>,
    owner: OnceLock<owner::Owner>,
    #[cfg(all(test, target_os = "linux"))]
    gate: Mutex<Option<Arc<tests::Gate>>>,
    #[cfg(all(test, target_os = "linux"))]
    after_io: Mutex<Option<Arc<tests::AfterIo>>>,
    #[cfg(all(test, target_os = "linux"))]
    before_final: Mutex<Option<oneshot::Sender<()>>>,
}
#[derive(Clone)]
enum Input {
    Inspect(Kind),
    Read {
        record: Arc<Record>,
        request: core::ReadRequest,
    },
}
enum Produced {
    Inspect(core::Catalogue),
    Read(core::ReadReply),
}
enum Reply {
    Inspect(core::InspectReply),
    Read(core::ReadReply),
}
struct Job {
    id: Id,
    caller: CallerGrant,
    binding: InspectionBinding,
    input: Input,
    deadline: Instant,
    expires: u64,
    expiry: core::Expiry,
    reply: oneshot::Sender<Result<Reply>>,
    queue: Option<tokio::sync::OwnedSemaphorePermit>,
}
impl Job {
    fn record(&self) -> Option<&Arc<Record>> {
        match &self.input {
            Input::Read { record, .. } => Some(record),
            _ => None,
        }
    }
    fn perform(
        input: Input,
        binding: InspectionBinding,
        sources: Arc<core::TrustedSources>,
        ctx: &sodashitsu_persist::operation::Context,
        cutoff: Instant,
    ) -> core::Result<Produced> {
        match input {
            Input::Inspect(kind) => {
                let project = sodashitsu_workspace_files::project(
                    ctx,
                    std::path::Path::new(binding.project()),
                )?;
                core::inspect(ctx, project, kind, &sources, cutoff).map(Produced::Inspect)
            }
            Input::Read { record, request } => {
                core::read(ctx, &record.catalogue, &request).map(Produced::Read)
            }
        }
    }
}
impl Broker {
    pub fn new(
        auth: AuthService,
        source: Source,
        clients: Arc<Clients>,
        files: Arc<StateFiles>,
        binding: Arc<files::Broker>,
        clock: Arc<dyn Clock>,
        sources: core::TrustedSources,
    ) -> Result<Arc<Self>> {
        let (send, receive) = mpsc::channel(limits::IO_QUEUE);
        let broker = Arc::new(Self {
            auth,
            source,
            clients,
            files,
            binding,
            clock,
            sources: Arc::new(sources),
            records: Mutex::new(Records::default()),
            send,
            queue: Arc::new(tokio::sync::Semaphore::new(limits::IO_QUEUE)),
            owner: OnceLock::new(),
            #[cfg(all(test, target_os = "linux"))]
            gate: Mutex::new(None),
            #[cfg(all(test, target_os = "linux"))]
            after_io: Mutex::new(None),
            #[cfg(all(test, target_os = "linux"))]
            before_final: Mutex::new(None),
        });
        broker
            .owner
            .set(owner::Owner::start(&broker, receive)?)
            .map_err(|_| Failure::Internal)?;
        Ok(broker)
    }
    pub fn caller(&self, secret: Secret) -> Result<CallerGrant> {
        let caller = CallerGrant::new(self.auth.clone(), self.clients.clone(), secret)
            .map_err(files::runtime)?;
        self.check(&caller)?;
        Ok(caller)
    }
    fn now(&self) -> u64 {
        self.clock.monotonic_ms()
    }
    fn check(&self, caller: &CallerGrant) -> Result<()> {
        if self.clients.status() != Status::Running
            || self.owner.get().is_some_and(|o| o.stopping())
        {
            return Err(Failure::Cancelled);
        }
        caller.check().map_err(files::runtime)?;
        if !self.auth.verify_session(Some(&caller.session())) {
            return Err(Failure::Unauthorized);
        }
        Ok(())
    }
    fn current<T>(
        &self,
        caller: &CallerGrant,
        binding: &InspectionBinding,
        record: Option<&Arc<Record>>,
        operation: impl FnOnce(&mut Records) -> Result<T>,
    ) -> Result<T> {
        self.current_with(caller, binding, record, || {}, operation)
    }
    fn current_with<T>(
        &self,
        caller: &CallerGrant,
        binding: &InspectionBinding,
        record: Option<&Arc<Record>>,
        before_lock: impl FnOnce(),
        operation: impl FnOnce(&mut Records) -> Result<T>,
    ) -> Result<T> {
        self.check(caller)?;
        self.binding.with_inspection(caller, binding, || {
            self.check(caller)?;
            before_lock();
            let mut records = self.records.lock().map_err(|_| Failure::Internal)?;
            if records.closed {
                return Err(Failure::Cancelled);
            }
            if let Some(record) = record
                && (record.owner != caller.owner()
                    || record.expires <= self.now()
                    || !records.current(record))
            {
                return Err(Failure::NotFound);
            }
            operation(&mut records)
        })
    }
    fn final_current<T>(
        &self,
        job: &Job,
        operation: impl FnOnce(&mut Records) -> Result<T>,
    ) -> Result<T> {
        self.current_with(
            &job.caller,
            &job.binding,
            job.record(),
            || {
                #[cfg(all(test, target_os = "linux"))]
                if let Some(sender) = self.before_final.lock().unwrap().take() {
                    let _ = sender.send(());
                }
            },
            |records| {
                self.publication_live(job)?;
                operation(records)
            },
        )
    }
    fn publication_live(&self, job: &Job) -> Result<()> {
        // Recheck after every lock wait, immediately before adoption/return.
        self.check(&job.caller)?;
        if Instant::now() >= job.deadline
            || (matches!(&job.input, Input::Inspect(_)) && job.expires <= self.now())
        {
            return Err(Failure::Timeout);
        }
        if job.reply.is_closed() {
            return Err(Failure::Cancelled);
        }
        Ok(())
    }
    fn prune(&self) -> Result<()> {
        // Never acquire Source/auth while holding the consumer records lock.
        let snapshots: Vec<_> = {
            let records = self.records.lock().map_err(|_| Failure::Internal)?;
            records
                .entries
                .iter()
                .map(|(id, e)| {
                    (
                        *id,
                        e.record.owner,
                        e.record.binding.workspace(),
                        e.record.binding.epoch(),
                        e.record.expires,
                    )
                })
                .collect()
        };
        let now = self.now();
        let mut invalid = vec![];
        for (id, owner, workspace, epoch, expires) in snapshots {
            let current = match self.source.workspace_version(workspace) {
                Ok((_, v)) => v == epoch,
                Err(super::Error::NotFound) => false,
                Err(e) => return Err(files::runtime(e)),
            };
            if expires <= now || !current || !self.auth.session_owner_current(&owner) {
                invalid.push(id);
            }
        }
        let mut retired = Vec::with_capacity(limits::CATALOGUES);
        {
            let mut records = self.records.lock().map_err(|_| Failure::Internal)?;
            for id in invalid {
                if let Some(e) = records.entries.get_mut(&id) {
                    e.current = false;
                }
            }
            records.collect(&mut retired)?;
        }
        drop(retired);
        Ok(())
    }
    async fn submit(
        self: &Arc<Self>,
        caller: CallerGrant,
        binding: InspectionBinding,
        input: Input,
    ) -> Result<Reply> {
        let deadline = Instant::now()
            .checked_add(Duration::from_millis(limits::TIMEOUT_MS))
            .ok_or(Failure::Internal)?;
        self.submit_until(caller, binding, input, deadline).await
    }
    async fn submit_until(
        self: &Arc<Self>,
        caller: CallerGrant,
        binding: InspectionBinding,
        input: Input,
        deadline: Instant,
    ) -> Result<Reply> {
        self.check(&caller)?;
        self.prune()?;
        let id = Id::parse(
            &sodashitsu_domain::new_id()
                .map_err(|_| Failure::Internal)?
                .to_string(),
        )
        .map_err(files::core_error)?;
        let expires = self
            .now()
            .checked_add(limits::TTL_MS)
            .ok_or(Failure::Internal)?;
        let expiry = core::Expiry::new(
            self.clock
                .utc_ms()
                .checked_add(limits::TTL_MS)
                .ok_or(Failure::Internal)?,
        )
        .map_err(|_| Failure::Internal)?;
        let queue = self
            .queue
            .clone()
            .try_acquire_owned()
            .map_err(|_| Failure::Busy)?;
        let permit = self
            .send
            .clone()
            .try_reserve_owned()
            .map_err(|_| Failure::Busy)?;
        let (reply, receive) = oneshot::channel();
        let mut job = Some(Job {
            id,
            caller: caller.clone(),
            binding: binding.clone(),
            input,
            deadline,
            expires,
            expiry,
            reply,
            queue: Some(queue),
        });
        let record = job.as_ref().and_then(Job::record).cloned();
        let result = self.current(&caller, &binding, record.as_ref(), |_| {
            permit.send(job.take().ok_or(Failure::Internal)?);
            Ok(())
        });
        drop(record);
        drop(job);
        result?;
        tokio::time::timeout_at(tokio::time::Instant::from_std(deadline), receive)
            .await
            .map_err(|_| Failure::Timeout)?
            .map_err(|_| Failure::Internal)?
    }
    pub async fn inspect(
        self: &Arc<Self>,
        caller: CallerGrant,
        request: core::InspectRequest,
    ) -> Result<core::InspectReply> {
        self.check(&caller)?;
        let binding = self
            .binding
            .inspection_binding(&caller, *request.workspace_id())?;
        match self
            .submit(caller, binding, Input::Inspect(*request.kind()))
            .await?
        {
            Reply::Inspect(r) => Ok(r),
            _ => Err(Failure::Internal),
        }
    }
    pub async fn read(
        self: &Arc<Self>,
        caller: CallerGrant,
        request: core::ReadRequest,
    ) -> Result<core::ReadReply> {
        self.check(&caller)?;
        self.prune()?;
        let record = {
            let records = self.records.lock().map_err(|_| Failure::Internal)?;
            records
                .entries
                .get(&request.catalogue_id().as_uuid())
                .filter(|e| e.current && e.record.owner == caller.owner())
                .map(|e| e.record.clone())
                .ok_or(Failure::NotFound)?
        };
        self.current(&caller, &record.binding, Some(&record), |_| Ok(()))?;
        match self
            .submit(
                caller,
                record.binding.clone(),
                Input::Read { record, request },
            )
            .await?
        {
            Reply::Read(r) => Ok(r),
            _ => Err(Failure::Internal),
        }
    }
    fn finish(&self, job: &Job, produced: Produced) -> Result<Reply> {
        self.publication_live(job)?;
        match produced {
            Produced::Inspect(catalogue) => {
                let Input::Inspect(kind) = job.input else {
                    return Err(Failure::Internal);
                };
                let bytes = catalogue
                    .logical_bytes()
                    .checked_add(job.binding.project().len() + 128)
                    .ok_or(Failure::Internal)?;
                if bytes > limits::CATALOGUE_BYTES + 4096 + 128 {
                    return Err(Failure::Internal);
                }
                let row = Arc::new(Record {
                    id: job.id,
                    owner: job.caller.owner(),
                    binding: job.binding.clone(),
                    kind,
                    expires: job.expires,
                    expiry: job.expiry,
                    catalogue,
                    bytes,
                });
                let workspace = Id::parse(&job.binding.workspace().to_string())
                    .map_err(|_| Failure::Internal)?;
                let reply = row
                    .catalogue
                    .reply(row.id, workspace, row.expiry)
                    .map_err(files::core_error)?;
                let mut retired = Vec::with_capacity(limits::CATALOGUES);
                let result =
                    self.final_current(job, |records| records.admit(row.clone(), &mut retired));
                drop(retired);
                result?;
                Ok(Reply::Inspect(reply))
            }
            Produced::Read(reply) => {
                self.final_current(job, |_| Ok(()))?;
                Ok(Reply::Read(reply))
            }
        }
    }
    fn next_expiry(&self) -> Result<Option<Instant>> {
        let expiry = self
            .records
            .lock()
            .map_err(|_| Failure::Internal)?
            .next_expiry();
        Ok(expiry.and_then(|ms| {
            Instant::now().checked_add(Duration::from_millis(ms.saturating_sub(self.now())))
        }))
    }
    fn abandon(&self) -> Result<()> {
        let entries = {
            let mut records = self.records.lock().map_err(|_| Failure::Internal)?;
            records.closed = true;
            records.bytes = 0;
            std::mem::take(&mut records.entries)
        };
        drop(entries);
        Ok(())
    }
    #[cfg(all(test, target_os = "linux"))]
    pub(super) fn pause_for_test(&self) -> (oneshot::Receiver<()>, std::sync::mpsc::Sender<()>) {
        let (gate, release) = tests::Gate::new();
        *self.gate.lock().unwrap() = Some(gate.clone());
        let (send, receive) = oneshot::channel();
        tokio::spawn(async move {
            gate.wait().await;
            let _ = send.send(());
        });
        (receive, release)
    }
    pub async fn shutdown(&self) -> Result<()> {
        self.owner.get().ok_or(Failure::Internal)?.shutdown().await
    }
}

#[cfg(all(test, target_os = "linux"))]
mod tests;
