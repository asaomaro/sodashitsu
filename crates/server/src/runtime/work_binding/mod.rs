//! An owned, bounded service for the local conversation's work binding.
mod document;
pub(super) mod memory;
mod storage;
mod transaction;
pub(super) use transaction::Project;

use super::{
    Error, Result, agents,
    caller::CallerGrant,
    lifecycle::Clients,
    panes::{BindingScope, Hub, Source},
    storage::StateFiles,
};
use sodashitsu_persist::{Kind, TargetEffect, operation::Outcome};
use sodashitsu_protocol::{
    work_binding::{Action, Request, Scope, Status},
    work_memory,
};
use std::{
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

pub(super) struct Broker {
    panes: Arc<Hub>,
    source: Source,
    agents: Arc<agents::Context>,
    files: Arc<StateFiles>,
    clients: Arc<Clients>,
    slots: Arc<Semaphore>,
    writer: Mutex<()>,
    #[cfg(test)]
    before_commit: std::sync::Mutex<Option<TestGate>>,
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
    scope: Scope,
    command: Command,
    deadline: Instant,
    disconnected: Arc<AtomicBool>,
}

enum Command {
    Binding(Action),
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
            #[cfg(test)]
            before_commit: std::sync::Mutex::new(None),
            #[cfg(test)]
            after_commit: std::sync::Mutex::new(None),
        })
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
        let _all = self
            .slots
            .acquire_many(CAPACITY)
            .await
            .map_err(|_| Error::ShutdownIncomplete)?;
        Ok(())
    }

    #[cfg(test)]
    pub(in crate::runtime) fn in_flight_for_test(&self) -> usize {
        CAPACITY as usize - self.slots.available_permits()
    }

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

    async fn submit(
        self: &Arc<Self>,
        caller: CallerGrant,
        scope: Scope,
        command: Command,
    ) -> Result<Output> {
        let (job, slot) = self.admit(caller, scope, command).await?;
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
