//! Actual-session project files. Scope/document UUIDs are not bearer authority.
mod inspection;
mod owner;
pub(in crate::runtime) use inspection::InspectionBinding;
mod records;
mod scope;
mod write;
use super::{
    caller::CallerGrant,
    lifecycle::{Clients, Status},
    panes::Source,
    storage::StateFiles,
};
use crate::auth::{AuthService, Secret, Verifier};
use core::{
    Expiry, Id, ListReply, ListRequest, ReadReply, ReadRequest, ScopeReply, ScopeRequest,
    SearchReply, SearchRequest, StatusRequest, WriteStatus, limits,
};
use records::{Document, Records, Scope};
use scope::{Binding, Bound};
use sodashitsu_extension_host::controller::runtime::Clock;
use sodashitsu_workspace_files as core;
use std::{
    sync::{Arc, Mutex, OnceLock},
    time::{Duration, Instant},
};
use tokio::sync::{mpsc, oneshot};
pub(in crate::runtime) use write::settled_write_status;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Failure {
    Unauthorized,
    NotFound,
    Invalid,
    Stale,
    Busy,
    Timeout,
    Cancelled,
    Changed,
    Unsupported,
    Io,
    Internal,
}
type Result<T> = std::result::Result<T, Failure>;
pub(in crate::runtime) fn runtime(error: super::Error) -> Failure {
    use super::Error;
    match error {
        Error::Unauthorized => Failure::Unauthorized,
        Error::NotFound => Failure::NotFound,
        Error::Conflict | Error::Busy => Failure::Busy,
        Error::Closed | Error::Unavailable => Failure::Cancelled,
        Error::InvalidInput | Error::InvalidConfig | Error::InvalidState => Failure::Invalid,
        _ => Failure::Internal,
    }
}
pub(in crate::runtime) fn core_error(error: core::Error) -> Failure {
    match error {
        core::Error::Invalid | core::Error::Limit => Failure::Invalid,
        core::Error::Unsupported => Failure::Unsupported,
        core::Error::Changed => Failure::Changed,
        core::Error::Stale => Failure::Stale,
        core::Error::NotFound => Failure::NotFound,
        core::Error::Busy => Failure::Busy,
        core::Error::Cancelled => Failure::Cancelled,
        core::Error::TimedOut => Failure::Timeout,
        core::Error::Io => Failure::Io,
        core::Error::Internal => Failure::Internal,
    }
}
pub(super) struct Broker {
    auth: AuthService,
    source: Source,
    clients: Arc<Clients>,
    files: Arc<StateFiles>,
    clock: Arc<dyn Clock>,
    records: Mutex<Records>,
    send: mpsc::Sender<Job>,
    queue: Arc<tokio::sync::Semaphore>,
    owner: OnceLock<owner::Owner>,
    #[cfg(all(test, target_os = "linux"))]
    gate: Mutex<Option<Arc<tests::Gate>>>,
    #[cfg(all(test, target_os = "linux"))]
    before_current: Mutex<Option<Arc<tests::Gate>>>,
    #[cfg(all(test, target_os = "linux"))]
    after_current: Mutex<Option<Arc<tests::Gate>>>,
}
#[derive(Clone)]
enum Input {
    Scope(ScopeRequest),
    List(ListRequest),
    Read(ReadRequest),
    Search(SearchRequest),
    Save {
        document: Id,
        ticket: core::ReadTicket,
        text: core::Text,
    },
}
enum Produced {
    Scope(core::ProjectSpec),
    List(ListReply),
    Read(core::ReadData),
    Search(SearchReply),
    Saved(core::Version),
}
enum Reply {
    Scope(ScopeReply),
    List(ListReply),
    Read(ReadReply),
    Search(SearchReply),
}
struct Job {
    id: Id,
    caller: CallerGrant,
    bound: Bound,
    input: Input,
    deadline: Instant,
    expires: u64,
    expires_utc: Expiry,
    reply: oneshot::Sender<Result<Reply>>,
    queue: Option<tokio::sync::OwnedSemaphorePermit>,
}
impl Broker {
    pub fn new(
        auth: AuthService,
        source: Source,
        clients: Arc<Clients>,
        files: Arc<StateFiles>,
        clock: Arc<dyn Clock>,
    ) -> Result<Arc<Self>> {
        let (send, receive) = mpsc::channel(limits::IO_QUEUE);
        let broker = Arc::new(Self {
            auth,
            source,
            clients,
            files,
            clock,
            records: Mutex::new(Records::default()),
            send,
            queue: Arc::new(tokio::sync::Semaphore::new(limits::IO_QUEUE)),
            owner: OnceLock::new(),
            #[cfg(all(test, target_os = "linux"))]
            gate: Mutex::new(None),
            #[cfg(all(test, target_os = "linux"))]
            before_current: Mutex::new(None),
            #[cfg(all(test, target_os = "linux"))]
            after_current: Mutex::new(None),
        });
        broker
            .owner
            .set(owner::Owner::start(&broker, receive)?)
            .map_err(|_| Failure::Internal)?;
        Ok(broker)
    }
    pub fn caller(&self, secret: Secret) -> Result<CallerGrant> {
        CallerGrant::new(self.auth.clone(), self.clients.clone(), secret).map_err(runtime)
    }
    fn now(&self) -> u64 {
        self.clock.monotonic_ms()
    }
    fn check(&self, caller: &CallerGrant) -> Result<()> {
        if self.clients.status() != Status::Running {
            return Err(Failure::Cancelled);
        }
        caller.check().map_err(runtime)?;
        // A valid grant from a different native runtime is not this service's caller.
        if !self.auth.verify_session(Some(&caller.session())) {
            return Err(Failure::Unauthorized);
        }
        Ok(())
    }
    fn prune(&self) -> Result<()> {
        let retired = self
            .records
            .lock()
            .map_err(|_| Failure::Internal)?
            .prune(self.now());
        drop(retired);
        Ok(())
    }
    async fn submit(self: &Arc<Self>, caller: CallerGrant, input: Input) -> Result<Reply> {
        self.check(&caller)?;
        self.prune()?;
        let bound = match &input {
            Input::Save { .. } => return Err(Failure::Invalid),
            Input::Scope(request) => {
                Bound::Project(self.binding(&caller, request.workspace_id().as_uuid())?)
            }
            Input::List(request) => Bound::Scope(self.scope_target(&caller, *request.scope_id())?),
            Input::Read(request) => Bound::Scope(self.scope_target(&caller, *request.scope_id())?),
            Input::Search(request) => {
                Bound::Scope(self.scope_target(&caller, *request.scope_id())?)
            }
        };
        let id = Id::parse(
            &sodashitsu_domain::new_id()
                .map_err(|_| Failure::Internal)?
                .to_string(),
        )
        .map_err(core_error)?;
        let expires = self
            .now()
            .checked_add(limits::TTL_MS)
            .ok_or(Failure::Internal)?;
        let expires_utc = Expiry::new(
            self.clock
                .utc_ms()
                .checked_add(limits::TTL_MS)
                .ok_or(Failure::Internal)?,
        )
        .map_err(core_error)?;
        let deadline = Instant::now()
            .checked_add(Duration::from_millis(limits::READ_TIMEOUT_MS))
            .ok_or(Failure::Internal)?;
        let queue = self
            .queue
            .clone()
            .try_acquire_owned()
            .map_err(|_| Failure::Busy)?;
        let (reply, receive) = oneshot::channel();
        let permit = self
            .send
            .clone()
            .try_reserve_owned()
            .map_err(|_| Failure::Busy)?;
        self.with_binding(&caller, bound.binding(), |records| {
            if records.closed {
                return Err(Failure::Cancelled);
            }
            Ok(())
        })?;
        permit.send(Job {
            id,
            caller,
            bound,
            input,
            deadline,
            expires,
            expires_utc,
            reply,
            queue: Some(queue),
        });
        // Only this observer expires. The owner still joins the actual worker.
        tokio::time::timeout_at(tokio::time::Instant::from_std(deadline), receive)
            .await
            .map_err(|_| Failure::Timeout)?
            .map_err(|_| Failure::Internal)?
    }
    pub async fn scope(
        self: &Arc<Self>,
        caller: CallerGrant,
        request: ScopeRequest,
    ) -> Result<ScopeReply> {
        match self.submit(caller, Input::Scope(request)).await? {
            Reply::Scope(value) => Ok(value),
            _ => Err(Failure::Internal),
        }
    }
    pub async fn list(
        self: &Arc<Self>,
        caller: CallerGrant,
        request: ListRequest,
    ) -> Result<ListReply> {
        match self.submit(caller, Input::List(request)).await? {
            Reply::List(value) => Ok(value),
            _ => Err(Failure::Internal),
        }
    }
    pub async fn read(
        self: &Arc<Self>,
        caller: CallerGrant,
        request: ReadRequest,
    ) -> Result<ReadReply> {
        match self.submit(caller, Input::Read(request)).await? {
            Reply::Read(value) => Ok(value),
            _ => Err(Failure::Internal),
        }
    }
    pub async fn search(
        self: &Arc<Self>,
        caller: CallerGrant,
        request: SearchRequest,
    ) -> Result<SearchReply> {
        match self.submit(caller, Input::Search(request)).await? {
            Reply::Search(value) => Ok(value),
            _ => Err(Failure::Internal),
        }
    }
    pub fn status(&self, caller: &CallerGrant, request: StatusRequest) -> Result<WriteStatus> {
        self.check(caller)?;
        self.prune()?;
        let records = self.records.lock().map_err(|_| Failure::Internal)?;
        let record = records
            .documents
            .get(&request.document_id().as_uuid())
            .filter(|d| d.scope.owner == caller.owner())
            .ok_or(Failure::NotFound)?;
        record.status()
    }
    fn finish(&self, job: &Job, produced: Produced) -> Result<Reply> {
        if Instant::now() >= job.deadline {
            return Err(Failure::Timeout);
        }
        if job.reply.is_closed() {
            return Err(Failure::Cancelled);
        }
        match (produced, &job.bound) {
            (Produced::Scope(project), Bound::Project(binding)) => {
                let scope = Arc::new(Scope {
                    id: job.id,
                    owner: job.caller.owner(),
                    binding: binding.clone(),
                    project,
                    expires: job.expires,
                    expires_utc: job.expires_utc,
                });
                let chosen = self.with_binding(&job.caller, binding, |records| {
                    if let Some(existing) = records.scopes.values().find(|s| {
                        s.owner == scope.owner
                            && s.binding == scope.binding
                            && s.project.identity() == scope.project.identity()
                            && s.expires > self.now()
                    }) {
                        return Ok(existing.clone());
                    }
                    if records.scopes.len() >= limits::SCOPES
                        || records
                            .scopes
                            .values()
                            .filter(|s| s.owner == scope.owner)
                            .count()
                            >= limits::SCOPES_PER_SESSION
                    {
                        return Err(Failure::Busy);
                    }
                    records.scopes.insert(scope.id.as_uuid(), scope.clone());
                    Ok(scope.clone())
                })?;
                Ok(Reply::Scope(chosen.reply()?))
            }
            (Produced::Read(data), Bound::Scope(scope)) => {
                let expires = job.expires.min(scope.expires);
                let expires_utc = Expiry::new(
                    job.expires_utc
                        .milliseconds()
                        .min(scope.expires_utc.milliseconds()),
                )
                .map_err(core_error)?;
                let reply = ReadReply::new(
                    job.id,
                    data.ticket.path().clone(),
                    data.text,
                    data.ticket.version().clone(),
                    data.ticket.writable(),
                    expires_utc,
                )
                .map_err(core_error)?;
                let mut record = Some(Document::new(job.id, scope.clone(), data.ticket, expires));
                let result = self.with_target(&job.caller, scope, |records| {
                    if records.documents.len() >= limits::DOCUMENTS
                        || records
                            .documents
                            .values()
                            .filter(|d| d.scope.owner == scope.owner)
                            .count()
                            >= limits::DOCUMENTS_PER_SESSION
                    {
                        return Err(Failure::Busy);
                    }
                    records
                        .documents
                        .insert(job.id.as_uuid(), record.take().ok_or(Failure::Internal)?);
                    Ok(())
                });
                drop(record);
                result?;
                Ok(Reply::Read(reply))
            }
            (Produced::List(value), Bound::Scope(scope)) => {
                self.with_target(&job.caller, scope, |_| Ok(()))?;
                Ok(Reply::List(value))
            }
            (Produced::Search(value), Bound::Scope(scope)) => {
                self.with_target(&job.caller, scope, |_| Ok(()))?;
                Ok(Reply::Search(value))
            }
            _ => Err(Failure::Internal),
        }
    }
    pub async fn shutdown(&self) -> Result<()> {
        self.owner.get().ok_or(Failure::Internal)?.shutdown().await
    }
}
impl Job {
    fn perform(
        input: &Input,
        bound: &Bound,
        context: &sodashitsu_persist::operation::Context,
        cutoff: Instant,
        broker: &Broker,
        caller: &CallerGrant,
        deadline: Instant,
    ) -> core::Result<Produced> {
        match (input, bound) {
            (Input::Scope(_), Bound::Project(binding)) => {
                core::project(context, std::path::Path::new(&binding.project)).map(Produced::Scope)
            }
            (Input::List(input), Bound::Scope(scope)) => {
                core::list(context, &scope.project, input.path(), cutoff).map(Produced::List)
            }
            (Input::Read(input), Bound::Scope(scope)) => {
                core::read(context, &scope.project, input.path()).map(Produced::Read)
            }
            (Input::Search(input), Bound::Scope(scope)) => core::search(
                context,
                &scope.project,
                input.path(),
                input.query(),
                *input.mode(),
                *input.case_sensitive(),
                cutoff,
            )
            .map(Produced::Search),
            (
                Input::Save {
                    document,
                    ticket,
                    text,
                },
                Bound::Scope(scope),
            ) => core::save(context, ticket, text, || {
                broker.commit_current(context, caller, *document, scope, deadline)
            })
            .map(Produced::Saved),
            _ => Err(core::Error::Invalid),
        }
    }
}
#[cfg(all(test, target_os = "linux"))]
mod tests;
