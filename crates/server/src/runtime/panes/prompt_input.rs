//! A-local authority and admission for one current agent prompt.
use super::{Handle, Job, Result, Slot, State, owner::PromptInput};
use crate::runtime::{
    Error,
    caller::CallerGrant,
    lifecycle::Clients,
    machines::scope::Pin,
    panes::{BindingRun, Hub, queue_error},
};
use sodashitsu_agent_observation::{Evidence, Kind, Request};
use sodashitsu_protocol::agent_report::{Engine, SessionId, State as Report, WaitingGeneration};
use sodashitsu_pty::{InputGate, PendingInput};
use sodashitsu_tasks::operator::Location;
use std::{
    future::Future,
    sync::Arc,
    time::{Duration, Instant},
};
use tokio::{sync::oneshot, time::timeout_at};
use uuid::Uuid;

const READ_TIME: Duration = Duration::from_secs(2);
const WRITE_TIME: Duration = Duration::from_millis(2250);

#[cfg(test)]
type BeforePtyWrite = Box<dyn FnOnce() + Send>;

pub(in crate::runtime) struct PromptScope {
    location: Location,
    engine: Engine,
    caller: CallerGrant,
    pin: Pin,
    deadline: Instant,
    #[cfg(test)]
    before_pty_write: std::sync::Mutex<Option<BeforePtyWrite>>,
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
            #[cfg(test)]
            before_pty_write: std::sync::Mutex::new(None),
        }))
    }

    pub(in crate::runtime) fn check(&self) -> Result<()> {
        self.pin.check_held(&self.caller)
    }

    pub(in crate::runtime) fn with_current<T>(&self, write: impl FnOnce() -> T) -> Option<T> {
        if Instant::now() >= self.deadline {
            return None;
        }
        self.pin.with_held_connection(&self.caller, || {
            #[cfg(test)]
            {
                let before = self.before_pty_write.lock().ok()?.take();
                if let Some(before) = before {
                    before();
                }
            }
            Some(write())
        })
    }

    #[cfg(test)]
    pub(in crate::runtime) fn before_pty_write_for_test(&self, before: BeforePtyWrite) {
        *self.before_pty_write.lock().unwrap() = Some(before);
    }

    pub(in crate::runtime) fn eligible(&self) -> bool {
        Instant::now() < self.deadline && self.check().is_ok()
    }

    pub(in crate::runtime) async fn observe_idle(&self, hub: &Hub) -> Option<PromptActor> {
        if !self.eligible() {
            return None;
        }
        let kind = match self.engine {
            Engine::Claude => Kind::Claude,
            Engine::Codex => Kind::Codex,
        };
        let request = Request::new(
            self.location.workspace.as_uuid(),
            self.location.pane.as_uuid(),
            self.location.run.as_uuid(),
        )
        .ok()?;
        let context = hub.agent_context();
        let target = context.bind_held(self.caller.clone(), request).ok()?;
        let admission = context.admit(target).ok()?;
        let agent = hub.observe_agent(admission).await.ok()?.agent()?;
        (agent.kind() == kind && agent.evidence() == Evidence::ScreenIdle && self.eligible()).then(
            || PromptActor {
                id: agent.id(),
                kind,
                context,
            },
        )
    }

    fn belongs_to(&self, clients: &Arc<Clients>) -> bool {
        self.caller.belongs_to(clients)
    }
}

pub(in crate::runtime) struct PromptAgent {
    pub session: Option<SessionId>,
    pub waiting: Option<WaitingGeneration>,
    pub candidate: Option<WaitingGeneration>,
    pub run: BindingRun,
}

pub(in crate::runtime) struct PromptActor {
    pub id: Uuid,
    pub kind: Kind,
    pub context: Arc<crate::runtime::agents::Context>,
}

pub(in crate::runtime) struct PromptReadiness {
    pub generation: WaitingGeneration,
    pub observed: Option<PromptActor>,
}

pub(in crate::runtime::panes) struct Read {
    scope: Arc<PromptScope>,
    deadline: Instant,
    reply: oneshot::Sender<Result<PromptAgent>>,
}

pub(in crate::runtime::panes) struct Write {
    scope: Arc<PromptScope>,
    session: SessionId,
    readiness: PromptReadiness,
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
        readiness: PromptReadiness,
        bytes: Vec<u8>,
        verify: impl Future<Output = Result<()>> + Send + 'static,
    ) -> Result<PendingInput> {
        let deadline = (Instant::now() + WRITE_TIME).min(scope.deadline);
        let (reply, receive) = oneshot::channel();
        self.send
            .try_send(Job::PromptWrite(Write {
                scope,
                session,
                readiness,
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
        let slot = self.operator_location_slot(scope.location)?;
        if slot.prompt_session_changed {
            return Err(Error::Conflict);
        }
        Ok(slot)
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
                candidate: slot.report.input_waiting_candidate(),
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
                observed: job.readiness.observed,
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

    fn prompt_admission(&mut self, job: &Write) -> Result<(&Handle, Instant, Arc<InputGate>)> {
        let slot = self.prompt_slot(&job.scope)?;
        if !matches!(slot.report.parent(), Report::Reported { engine, session, .. }
            if *engine == job.scope.engine && session == &job.session)
        {
            return Err(Error::Conflict);
        }
        let (generation, expires) = match &job.readiness.observed {
            Some(_) => (
                slot.report
                    .input_waiting_candidate()
                    .ok_or(Error::Conflict)?,
                job.deadline,
            ),
            None => slot
                .report
                .input_waiting(Instant::now())
                .ok_or(Error::Conflict)?,
        };
        if generation != job.readiness.generation || job.reply.is_closed() {
            return Err(Error::Conflict);
        }
        slot.revoke_prompt();
        let current = Arc::new(InputGate::default());
        slot.active_prompt = Some(Arc::downgrade(&current));
        slot.report.clear_input_waiting();
        let handle = slot.handle.as_ref().ok_or(Error::Conflict)?;
        Ok((handle, job.deadline.min(expires), current))
    }
}
