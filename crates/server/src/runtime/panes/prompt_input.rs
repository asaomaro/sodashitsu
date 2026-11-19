//! A-local authority and admission for one current agent prompt.
use super::{Handle, Job, Result, Slot, State, owner::PromptInput};
use crate::runtime::{
    Error,
    caller::CallerGrant,
    lifecycle::Clients,
    machines::scope::Pin,
    panes::{BindingRun, Hub, queue_error},
};
use sodashitsu_protocol::agent_report::{Engine, SessionId, State as Report, WaitingGeneration};
use sodashitsu_pty::PendingInput;
use sodashitsu_tasks::operator::Location;
use std::{
    future::Future,
    sync::{Arc, atomic::AtomicBool},
    time::{Duration, Instant},
};
use tokio::{sync::oneshot, time::timeout_at};

const READ_TIME: Duration = Duration::from_secs(2);
const WRITE_TIME: Duration = Duration::from_millis(750);

pub(in crate::runtime) struct PromptScope {
    location: Location,
    engine: Engine,
    caller: CallerGrant,
    pin: Pin,
    deadline: Instant,
}

impl PromptScope {
    pub(in crate::runtime) fn new(
        location: Location,
        engine: Engine,
        caller: CallerGrant,
        pin: Pin,
        deadline: Instant,
    ) -> Option<Arc<Self>> {
        if caller.session().is_bridge() {
            return None;
        }
        Some(Arc::new(Self {
            location,
            engine,
            caller,
            pin,
            deadline,
        }))
    }

    pub(in crate::runtime) fn check(&self) -> Result<()> {
        self.pin.check_held(&self.caller)
    }

    pub(in crate::runtime) fn eligible(&self) -> bool {
        Instant::now() < self.deadline && self.check().is_ok()
    }

    fn belongs_to(&self, clients: &Arc<Clients>) -> bool {
        self.caller.belongs_to(clients)
    }
}

pub(in crate::runtime) struct PromptAgent {
    pub session: Option<SessionId>,
    pub waiting: Option<WaitingGeneration>,
    pub run: BindingRun,
}

pub(in crate::runtime::panes) struct Read {
    scope: Arc<PromptScope>,
    deadline: Instant,
    reply: oneshot::Sender<Result<PromptAgent>>,
}

pub(in crate::runtime::panes) struct Write {
    scope: Arc<PromptScope>,
    session: SessionId,
    generation: WaitingGeneration,
    bytes: Vec<u8>,
    verify: std::pin::Pin<Box<dyn Future<Output = Result<()>> + Send>>,
    deadline: Instant,
    reply: oneshot::Sender<Result<PendingInput>>,
}

impl Hub {
    pub(in crate::runtime) async fn prompt_agent(
        &self,
        scope: Arc<PromptScope>,
    ) -> Result<PromptAgent> {
        // The same authenticated read is used to retire files after input admission expires.
        let deadline = Instant::now() + READ_TIME;
        let (reply, receive) = oneshot::channel();
        self.send
            .try_send(Job::PromptRead(Read {
                scope,
                deadline,
                reply,
            }))
            .map_err(queue_error)?;
        timeout_at(deadline.into(), receive)
            .await
            .map_err(|_| Error::Busy)?
            .map_err(|_| Error::Closed)?
    }

    pub(in crate::runtime) async fn submit_prompt(
        &self,
        scope: Arc<PromptScope>,
        session: SessionId,
        generation: WaitingGeneration,
        bytes: Vec<u8>,
        verify: impl Future<Output = Result<()>> + Send + 'static,
    ) -> Result<PendingInput> {
        let deadline = (Instant::now() + WRITE_TIME).min(scope.deadline);
        let (reply, receive) = oneshot::channel();
        self.send
            .try_send(Job::PromptWrite(Write {
                scope,
                session,
                generation,
                bytes,
                verify: Box::pin(verify),
                deadline,
                reply,
            }))
            .map_err(queue_error)?;
        timeout_at(deadline.into(), receive)
            .await
            .map_err(|_| Error::OutcomeUnknown)?
            .map_err(|_| Error::OutcomeUnknown)?
    }
}

impl State {
    fn prompt_slot(&mut self, scope: &PromptScope) -> Result<&mut Slot> {
        if !scope.belongs_to(&self.clients) {
            return Err(Error::Unauthorized);
        }
        scope.check()?;
        let location = scope.location;
        let document = self.current()?;
        let exists = document
            .snapshot()
            .workspaces
            .iter()
            .find(|workspace| workspace.id == location.workspace.as_uuid())
            .and_then(|workspace| {
                workspace
                    .tabs
                    .iter()
                    .find(|tab| tab.id == location.tab.as_uuid())
            })
            .is_some_and(|tab| {
                tab.panes
                    .iter()
                    .any(|pane| pane.id == location.pane.as_uuid())
            });
        if !exists {
            return Err(Error::NotFound);
        }
        self.slots
            .get_mut(&location.pane.as_uuid())
            .filter(|slot| slot.active_run(location.run.as_uuid()) && !slot.prompt_session_changed)
            .ok_or(Error::Conflict)
    }

    pub(super) fn prompt_read(&mut self, job: Read) {
        if job.reply.is_closed() || Instant::now() >= job.deadline {
            return;
        }
        let result = self.prompt_slot(&job.scope).and_then(|slot| {
            let session = match slot.report.parent() {
                Report::Unreported => None,
                Report::Reported {
                    engine, session, ..
                } if *engine == job.scope.engine => Some(session.clone()),
                _ => return Err(Error::Conflict),
            };
            let run = slot.handle.as_ref().ok_or(Error::Conflict)?.binding_run();
            Ok(PromptAgent {
                session,
                waiting: slot.report.input_waiting_at(Instant::now()),
                run,
            })
        });
        let _ = job.reply.send(result);
    }

    pub(super) fn prompt_write(&mut self, job: Write) {
        if job.reply.is_closed() || Instant::now() >= job.deadline {
            return;
        }
        match self.prompt_admission(&job) {
            Ok((handle, deadline, current)) => handle.input_tracked(PromptInput {
                scope: job.scope,
                current,
                bytes: job.bytes,
                verify: job.verify,
                deadline,
                reply: job.reply,
            }),
            Err(error) => {
                let _ = job.reply.send(Err(error));
            }
        }
    }

    fn prompt_admission(&mut self, job: &Write) -> Result<(&Handle, Instant, Arc<AtomicBool>)> {
        let slot = self.prompt_slot(&job.scope)?;
        if !matches!(slot.report.parent(), Report::Reported { engine, session, .. }
            if *engine == job.scope.engine && session == &job.session)
        {
            return Err(Error::Conflict);
        }
        let Some((generation, expires)) = slot.report.input_waiting(Instant::now()) else {
            return Err(Error::Conflict);
        };
        if generation != job.generation || job.reply.is_closed() {
            return Err(Error::Conflict);
        }
        slot.revoke_prompt();
        let current = Arc::new(AtomicBool::new(true));
        slot.active_prompt = Some(Arc::downgrade(&current));
        slot.report.clear_input_waiting();
        let handle = slot.handle.as_ref().ok_or(Error::Conflict)?;
        Ok((handle, job.deadline.min(expires), current))
    }
}
