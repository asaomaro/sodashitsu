//! An owned, bounded service for the local conversation's work binding.
mod document;
pub(super) mod memory;
mod storage;
mod transaction;
pub(super) use transaction::Project;

use super::{
    Error, Result, agents,
    caller::CallerGrant,
    lifecycle::{Clients, ConnectionGrant},
    panes::{BindingScope, Hub, Source},
    storage::StateFiles,
};
use sodashitsu_persist::{Kind, TargetEffect, operation::Outcome};
use sodashitsu_protocol::{
    work_binding::{
        Action, Intent, NormalAction, NormalRequest, NormalScope, Request, Scope, Status,
    },
    work_memory,
};
use std::{
    collections::HashMap,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};
use tokio::sync::{Mutex, OwnedSemaphorePermit, Semaphore, oneshot};
use uuid::Uuid;

const CAPACITY: u32 = 4;
const DEADLINE: Duration = Duration::from_secs(5);
const CONTEXT_TTL: Duration = Duration::from_secs(300);

#[derive(Clone)]
struct PreparedContext {
    owner: CallerGrant,
    connection: Option<ConnectionGrant>,
    scope: NormalScope,
    proof: BindingScope,
    intent: Intent,
    project: Option<Project>,
    expires: Instant,
}

impl PreparedContext {
    fn current(&self, now: Instant) -> bool {
        self.expires > now
            && self.owner.owner_current()
            && self
                .connection
                .as_ref()
                .is_none_or(ConnectionGrant::owner_current)
    }
}

pub(super) struct Broker {
    panes: Arc<Hub>,
    source: Source,
    agents: Arc<agents::Context>,
    files: Arc<StateFiles>,
    clients: Arc<Clients>,
    slots: Arc<Semaphore>,
    writer: Mutex<()>,
    contexts: std::sync::Mutex<HashMap<Uuid, PreparedContext>>,
    #[cfg(test)]
    before_commit: std::sync::Mutex<Option<TestGate>>,
    #[cfg(test)]
    before_publication: std::sync::Mutex<Option<TestGate>>,
    #[cfg(test)]
    after_commit: std::sync::Mutex<Option<TestGate>>,
}

#[cfg(test)]
struct TestGate {
    entered: oneshot::Sender<()>,
    release: std::sync::mpsc::Receiver<()>,
}

struct Job {
    broker: Arc<Broker>,
    caller: CallerGrant,
    proof: BindingScope,
    connection: Option<ConnectionGrant>,
    prepared_project: Option<Project>,
    normal: Option<NormalAction>,
    scope: Scope,
    command: Command,
    deadline: Instant,
    disconnected: Arc<AtomicBool>,
}

enum Command {
    Binding(Action),
    Prepare(Intent),
    Memory {
        revision: Uuid,
        action: work_memory::Action,
    },
}

impl Command {
    fn writes(&self) -> bool {
        matches!(
            self,
            Self::Binding(Action::Set { .. } | Action::Clear { .. })
                | Self::Memory {
                    action: work_memory::Action::Write { .. },
                    ..
                }
        )
    }
}

enum Output {
    Binding(Status),
    Memory(work_memory::Reply),
    Prepared {
        status: Status,
        context_id: Uuid,
        project: Option<Project>,
        expires: Instant,
    },
    Normal(String),
}

struct CancelOnDrop(Arc<AtomicBool>);
impl Drop for CancelOnDrop {
    fn drop(&mut self) {
        self.0.store(true, Ordering::Release);
    }
}

fn scope_error(reason: agents::Failure) -> Error {
    match reason {
        agents::Failure::Unauthorized => Error::Unauthorized,
        agents::Failure::NotFound => Error::NotFound,
        agents::Failure::Invalid => Error::InvalidInput,
        agents::Failure::Changed => Error::Conflict,
        agents::Failure::Busy => Error::Busy,
        agents::Failure::Cancelled => Error::Unavailable,
        agents::Failure::Internal => Error::Internal,
    }
}

impl Broker {
    pub(super) fn new(panes: Arc<Hub>, files: Arc<StateFiles>, clients: Arc<Clients>) -> Arc<Self> {
        Arc::new(Self {
            source: panes.source(),
            agents: panes.agent_context(),
            panes,
            files,
            clients,
            slots: Arc::new(Semaphore::new(CAPACITY as usize)),
            writer: Mutex::new(()),
            contexts: std::sync::Mutex::new(HashMap::new()),
            #[cfg(test)]
            before_commit: std::sync::Mutex::new(None),
            #[cfg(test)]
            before_publication: std::sync::Mutex::new(None),
            #[cfg(test)]
            after_commit: std::sync::Mutex::new(None),
        })
    }

    #[cfg(test)]
    pub(in crate::runtime) fn pause_publication_for_test(
        &self,
    ) -> (oneshot::Receiver<()>, std::sync::mpsc::Sender<()>) {
        let (entered, wait) = oneshot::channel();
        let (resume, release) = std::sync::mpsc::channel();
        assert!(
            self.before_publication
                .lock()
                .unwrap()
                .replace(TestGate { entered, release })
                .is_none()
        );
        (wait, resume)
    }

    #[cfg(test)]
    pub(in crate::runtime) fn pause_commit_for_test(
        &self,
        after: bool,
    ) -> (oneshot::Receiver<()>, std::sync::mpsc::Sender<()>) {
        let control = if after {
            &self.after_commit
        } else {
            &self.before_commit
        };
        let (entered, wait) = oneshot::channel();
        let (resume, release) = std::sync::mpsc::channel();
        assert!(
            control
                .lock()
                .unwrap()
                .replace(TestGate { entered, release })
                .is_none()
        );
        (wait, resume)
    }

    #[cfg(test)]
    fn pause(&self, control: &std::sync::Mutex<Option<TestGate>>) {
        let gate = control.lock().unwrap().take();
        if let Some(gate) = gate {
            let _ = gate.entered.send(());
            let _ = gate.release.recv_timeout(Duration::from_secs(8));
        }
    }

    pub(super) async fn drain(&self) -> Result<()> {
        self.contexts.lock().map_err(|_| Error::Internal)?.clear();
        let _all = self
            .slots
            .acquire_many(CAPACITY)
            .await
            .map_err(|_| Error::ShutdownIncomplete)?;
        Ok(())
    }

    fn insert_context(&self, context: PreparedContext) -> Result<Uuid> {
        let mut contexts = self.contexts.lock().map_err(|_| Error::Internal)?;
        let now = Instant::now();
        contexts.retain(|_, value| value.current(now));
        if self.clients.status() != super::lifecycle::Status::Running {
            return Err(Error::Closed);
        }
        let owner = context.owner.owner();
        if contexts.len() >= 128
            || contexts
                .values()
                .filter(|value| value.owner.owner() == owner)
                .count()
                >= 16
        {
            return Err(Error::Busy);
        }
        let id = sodashitsu_domain::new_id().map_err(|_| Error::Internal)?;
        if contexts.contains_key(&id) {
            return Err(Error::Internal);
        }
        contexts.insert(id, context);
        Ok(id)
    }

    fn get_context(
        &self,
        id: Uuid,
        caller: &CallerGrant,
        scope: NormalScope,
        intent: Intent,
        consume: bool,
    ) -> Result<PreparedContext> {
        let mut contexts = self.contexts.lock().map_err(|_| Error::Internal)?;
        let now = Instant::now();
        contexts.retain(|_, value| value.current(now));
        let context = contexts
            .get(&id)
            .filter(|value| value.owner.owner() == caller.owner())
            .ok_or(Error::NotFound)?
            .clone();
        if context.scope != scope || context.intent != intent {
            return Err(Error::Conflict);
        }
        if consume {
            contexts.remove(&id);
        }
        Ok(context)
    }

    #[cfg(test)]
    pub(in crate::runtime) fn in_flight_for_test(&self) -> usize {
        CAPACITY as usize - self.slots.available_permits()
    }

    #[cfg(test)]
    pub(in crate::runtime) fn expire_context_for_test(&self, id: Uuid) {
        if let Some(context) = self.contexts.lock().unwrap().get_mut(&id) {
            context.expires = Instant::now();
        }
    }

    #[cfg(test)]
    pub(in crate::runtime) fn context_expiry_for_test(&self, id: Uuid) -> Option<Instant> {
        self.contexts
            .lock()
            .unwrap()
            .get(&id)
            .map(|context| context.expires)
    }

    #[cfg(test)]
    pub(super) async fn execute(
        self: &Arc<Self>,
        caller: CallerGrant,
        request: Request,
    ) -> Result<Status> {
        match self
            .submit(caller, request.scope, Command::Binding(request.action))
            .await?
        {
            Output::Binding(value) => Ok(value),
            _ => Err(Error::Internal),
        }
    }

    #[cfg(test)]
    pub(super) async fn execute_memory(
        self: &Arc<Self>,
        caller: CallerGrant,
        scope: Scope,
        revision: Uuid,
        action: work_memory::Action,
    ) -> Result<work_memory::Reply> {
        match self
            .submit(caller, scope, Command::Memory { revision, action })
            .await?
        {
            Output::Memory(value) => Ok(value),
            _ => Err(Error::Internal),
        }
    }

    pub(super) async fn execute_normal(
        self: &Arc<Self>,
        caller: CallerGrant,
        request: NormalRequest,
    ) -> Result<String> {
        let action = request.action;
        let output = match action {
            NormalAction::Read => {
                self.submit_normal(
                    caller,
                    request.scope,
                    Command::Binding(Action::Read),
                    Some(action),
                )
                .await?
            }
            NormalAction::Prepare(intent) => {
                self.submit_normal(
                    caller,
                    request.scope,
                    Command::Prepare(intent),
                    Some(action),
                )
                .await?
            }
            NormalAction::Set {
                context_id,
                target_workspace_id,
                expected_revision,
            } => {
                self.submit_prepared(
                    caller,
                    request.scope,
                    context_id,
                    Intent::Set {
                        target_workspace_id,
                        expected_revision,
                    },
                    Command::Binding(Action::Set {
                        target_workspace_id,
                        expected_revision,
                    }),
                    true,
                    Some(action),
                )
                .await?
            }
            NormalAction::Clear {
                context_id,
                expected_revision,
            } => {
                self.submit_prepared(
                    caller,
                    request.scope,
                    context_id,
                    Intent::Clear { expected_revision },
                    Command::Binding(Action::Clear { expected_revision }),
                    true,
                    Some(action),
                )
                .await?
            }
            NormalAction::Check {
                context_id,
                expected_revision,
            } => {
                self.submit_prepared(
                    caller,
                    request.scope,
                    context_id,
                    Intent::Memory { expected_revision },
                    Command::Binding(Action::Read),
                    false,
                    Some(action),
                )
                .await?
            }
        };
        match output {
            Output::Normal(value) => Ok(value),
            _ => Err(Error::Internal),
        }
    }

    pub(super) async fn execute_normal_memory(
        self: &Arc<Self>,
        caller: CallerGrant,
        request: work_memory::NormalRequest,
    ) -> Result<String> {
        let scope = request.scope;
        let context_id = request.context_id;
        let revision = request.binding_revision;
        let output = self
            .submit_prepared(
                caller,
                scope,
                context_id,
                Intent::Memory {
                    expected_revision: revision,
                },
                Command::Memory {
                    revision,
                    action: request.action,
                },
                false,
                None,
            )
            .await?;
        let Output::Memory(reply) = output else {
            return Err(Error::Internal);
        };
        let (action, mut fields) = reply.to_fields().map_err(|_| Error::Internal)?;
        fields.insert("version".into(), serde_json::json!(1));
        fields.insert("action".into(), serde_json::json!(action));
        fields.insert(
            "workspace_id".into(),
            serde_json::json!(scope.scope.workspace_id),
        );
        fields.insert("pane_id".into(), serde_json::json!(scope.scope.pane_id));
        fields.insert("run_id".into(), serde_json::json!(scope.scope.run_id));
        fields.insert(
            "connection_id".into(),
            serde_json::json!(scope.connection_id),
        );
        fields.insert("context_id".into(), serde_json::json!(context_id));
        fields.insert("binding_revision".into(), serde_json::json!(revision));
        let encoded = serde_json::to_string(&fields).map_err(|_| Error::Internal)?;
        if encoded.len() > work_memory::HTTP_BYTES {
            return Err(Error::ResourceLimit);
        }
        Ok(encoded)
    }

    #[cfg(test)]
    async fn submit(
        self: &Arc<Self>,
        caller: CallerGrant,
        scope: Scope,
        command: Command,
    ) -> Result<Output> {
        let (job, slot) = self.admit(caller, scope, command, None).await?;
        let _cancel = CancelOnDrop(job.disconnected.clone());
        let (reply, receive) = oneshot::channel();
        tokio::spawn(run(job, slot, reply));
        receive.await.map_err(|_| Error::Unavailable)?
    }

    async fn submit_prepared(
        self: &Arc<Self>,
        caller: CallerGrant,
        scope: NormalScope,
        context_id: Uuid,
        intent: Intent,
        command: Command,
        consume: bool,
        normal: Option<NormalAction>,
    ) -> Result<Output> {
        if !caller.belongs_to(&self.clients) || caller.session().is_bridge() {
            return Err(Error::Unauthorized);
        }
        caller.check()?;
        let slot = self
            .slots
            .clone()
            .try_acquire_owned()
            .map_err(|_| Error::Busy)?;
        let context = self.get_context(context_id, &caller, scope, intent, consume)?;
        if let Some(connection) = &context.connection {
            caller
                .check_connection(connection)
                .map_err(|_| Error::NotFound)?;
        }
        let job = Job {
            broker: self.clone(),
            caller,
            proof: context.proof,
            connection: context.connection,
            prepared_project: context.project,
            normal,
            scope: scope.scope,
            command,
            deadline: Instant::now() + DEADLINE,
            disconnected: Arc::new(AtomicBool::new(false)),
        };
        let _cancel = CancelOnDrop(job.disconnected.clone());
        let (reply, receive) = oneshot::channel();
        tokio::spawn(run(job, slot, reply));
        receive.await.map_err(|_| Error::Unavailable)?
    }

    async fn submit_normal(
        self: &Arc<Self>,
        caller: CallerGrant,
        scope: NormalScope,
        command: Command,
        normal: Option<NormalAction>,
    ) -> Result<Output> {
        let connection = match scope.connection_id {
            Some(id) => Some(caller.connection(id).map_err(|_| Error::NotFound)?),
            None => None,
        };
        let (mut job, slot) = self.admit(caller, scope.scope, command, connection).await?;
        job.normal = normal;
        let _cancel = CancelOnDrop(job.disconnected.clone());
        let (reply, receive) = oneshot::channel();
        tokio::spawn(run(job, slot, reply));
        receive.await.map_err(|_| Error::Unavailable)?
    }

    async fn admit(
        self: &Arc<Self>,
        caller: CallerGrant,
        scope: Scope,
        command: Command,
        connection: Option<ConnectionGrant>,
    ) -> Result<(Job, OwnedSemaphorePermit)> {
        let deadline = Instant::now() + DEADLINE;
        if !caller.belongs_to(&self.clients) || caller.session().is_bridge() {
            return Err(Error::Unauthorized);
        }
        caller.check()?;
        let slot = self
            .slots
            .clone()
            .try_acquire_owned()
            .map_err(|_| Error::Busy)?;
        let source = sodashitsu_agent_observation::Request::new(
            scope.workspace_id,
            scope.pane_id,
            scope.run_id,
        )
        .map_err(|_| Error::InvalidInput)?;
        let target = self
            .agents
            .bind(caller.clone(), source)
            .map_err(scope_error)?;
        let proof = self
            .panes
            .binding_scope(target)
            .await
            .map_err(scope_error)?;
        let job = Job {
            broker: self.clone(),
            caller,
            proof,
            connection,
            prepared_project: None,
            normal: None,
            scope,
            command,
            deadline,
            disconnected: Arc::new(AtomicBool::new(false)),
        };
        Ok((job, slot))
    }
}

async fn run(job: Job, _slot: OwnedSemaphorePermit, mut reply: oneshot::Sender<Result<Output>>) {
    let mut shutdown = job.broker.clients.subscribe();
    let external = tokio::time::Instant::from_std(job.deadline);
    let broker = job.broker.clone();
    let _writer = if matches!(job.command, Command::Binding(Action::Read)) {
        None
    } else {
        let locked = tokio::select! { biased;
            _ = reply.closed() => return,
            _ = shutdown.changed() => Err(Error::Closed),
            result = tokio::time::timeout_at(external, broker.writer.lock()) => result.map_err(|_| Error::Unavailable),
        };
        match locked {
            Ok(guard) => Some(guard),
            Err(error) => {
                let _ = reply.send(Err(error));
                return;
            }
        }
    };
    if let Err(error) = job.check_trigger() {
        let _ = reply.send(Err(error));
        return;
    }
    let remaining = job.deadline.saturating_duration_since(Instant::now());
    let is_write = job.command.writes();
    let job = Arc::new(job);
    let transaction = job.clone();
    let operation = match broker
        .files
        .pool
        .start(remaining, move |context| transaction.perform(context))
    {
        Ok(operation) => operation,
        Err(error) => {
            let _ = reply.send(Err(match error.kind {
                Kind::PoolFull => Error::Busy,
                Kind::InvalidTimeout => Error::Unavailable,
                _ => Error::Persistence,
            }));
            return;
        }
    };
    let cancellation = operation.cancellation();
    let outcome = {
        let wait = operation.wait();
        tokio::pin!(wait);
        tokio::select! { biased;
            _ = reply.closed() => { cancellation.cancel(); wait.await },
            _ = shutdown.changed() => { cancellation.cancel(); wait.await },
            result = &mut wait => result,
        }
    };
    let result = match outcome {
        Outcome::TimedOut(_) | Outcome::Cancelled(_) => {
            let error = if job.caller.check().is_err() {
                Error::Unauthorized
            } else {
                Error::Unavailable
            };
            let _ = reply.send(Err(error));
            cancellation.settled().await;
            return;
        }
        Outcome::CommitInProgress(pending) => {
            let error = if job.caller.check().is_err() {
                Error::Unauthorized
            } else {
                Error::OutcomeUnknown
            };
            let _ = reply.send(Err(error));
            let _ = pending.wait().await;
            cancellation.settled().await;
            return;
        }
        Outcome::Finished(result) => result,
    };
    let actual = cancellation.settled().await;
    let result = match result {
        Ok(Ok(completion)) => job.check_reply(completion).map_err(|error| {
            if error != Error::Unauthorized && actual.effect != TargetEffect::None {
                Error::OutcomeUnknown
            } else {
                error
            }
        }),
        Ok(Err(error)) if error != Error::Unauthorized && actual.effect != TargetEffect::None => {
            Err(Error::OutcomeUnknown)
        }
        Ok(Err(error)) => Err(error),
        Err(_) if is_write && actual.effect != TargetEffect::None => Err(Error::OutcomeUnknown),
        Err(_) => Err(Error::Persistence),
    };
    let result = job.caller.check().and(result);
    let _ = reply.send(result);
}
