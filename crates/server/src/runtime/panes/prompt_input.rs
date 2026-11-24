//! A-local authority and admission for one current agent prompt.
use super::{Handle, Job, Result, Slot, State, owner::PromptInput};
use crate::runtime::{
    Error, agents,
    caller::CallerGrant,
    lifecycle::Clients,
    machines::scope::Pin,
    panes::{BindingRun, Hub, queue_error},
    schedules::CommittedAgent,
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

#[path = "prompt_input/scheduled.rs"]
mod scheduled;
#[cfg(test)]
pub(in crate::runtime) use scheduled::Fixture as ScheduledPaneFixture;
pub(in crate::runtime) use scheduled::ScheduledTarget;

const READ_TIME: Duration = Duration::from_secs(2);
pub(in crate::runtime::panes) const WRITE_TIME: Duration = Duration::from_millis(2250);

#[cfg(test)]
type BeforePtyWrite = Box<dyn FnOnce() + Send>;

pub(in crate::runtime) struct PromptScope {
    location: Location,
    engine: Engine,
    authority: Authority,
    deadline: Instant,
    #[cfg(test)]
    before_pty_write: std::sync::Mutex<Option<BeforePtyWrite>>,
}

enum Authority {
    Machine { caller: CallerGrant, pin: Pin },
    Scheduled(scheduled::Authority),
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
            authority: Authority::Machine { caller, pin },
            deadline,
            #[cfg(test)]
            before_pty_write: std::sync::Mutex::new(None),
        }))
    }

    pub(in crate::runtime) fn scheduled(
        target: ScheduledTarget,
        stored: CommittedAgent,
        deadline: Instant,
    ) -> Result<Arc<Self>> {
        let location = target.location;
        let engine = target.engine;
        Ok(Arc::new(Self {
            location,
            engine,
            authority: Authority::Scheduled(scheduled::Authority::new(target, stored)?),
            deadline,
            #[cfg(test)]
            before_pty_write: std::sync::Mutex::new(None),
        }))
    }

    pub(in crate::runtime) fn check(&self) -> Result<()> {
        match &self.authority {
            Authority::Machine { caller, pin } => pin.check_held(caller),
            Authority::Scheduled(authority) => authority.check(),
        }
    }

    pub(in crate::runtime) fn with_current<T>(&self, write: impl FnOnce() -> T) -> Option<T> {
        if Instant::now() >= self.deadline {
            return None;
        }
        let write = || {
            #[cfg(test)]
            if let Some(before) = self.before_pty_write.lock().ok()?.take() {
                before();
            }
            (Instant::now() < self.deadline).then(write)
        };
        match &self.authority {
            Authority::Machine { caller, pin } => pin.with_held_connection(caller, write),
            Authority::Scheduled(authority) => authority.with_current(write),
        }
    }

    pub(in crate::runtime::panes) fn scheduled_text(&self) -> Option<&str> {
        match &self.authority {
            Authority::Scheduled(authority) => Some(authority.text()),
            Authority::Machine { .. } => None,
        }
    }

    pub(super) fn scheduled_session(&self) -> Option<&SessionId> {
        match &self.authority {
            Authority::Scheduled(authority) => Some(authority.session()),
            Authority::Machine { .. } => None,
        }
    }

    pub(in crate::runtime) fn allows_scheduled_observation(
        &self,
        clients: &Arc<Clients>,
        request: Request,
        epoch: u64,
    ) -> bool {
        Instant::now() < self.deadline
            && matches!(&self.authority, Authority::Scheduled(value)
                if value.allows_observation(clients, request, epoch))
    }

    fn claim_input(&self) -> bool {
        match &self.authority {
            Authority::Machine { .. } => true,
            Authority::Scheduled(authority) => authority.claim(),
        }
    }

    pub(in crate::runtime) fn revoke_scheduled(&self) {
        if let Authority::Scheduled(authority) = &self.authority {
            authority.revoke();
        }
    }

    pub(in crate::runtime) async fn scheduled_ended(&self) {
        if let Authority::Scheduled(authority) = &self.authority {
            authority.ended().await;
        }
    }

    #[cfg(test)]
    pub(in crate::runtime) fn before_pty_write_for_test(&self, before: BeforePtyWrite) {
        *self.before_pty_write.lock().unwrap() = Some(before);
    }

    pub(in crate::runtime) fn eligible(&self) -> bool {
        Instant::now() < self.deadline && self.check().is_ok()
    }

    pub(in crate::runtime) async fn observe_idle(
        self: &Arc<Self>,
        hub: &Hub,
    ) -> Option<PromptActor> {
        self.observe_idle_result(hub).await.ok().flatten()
    }

    pub(in crate::runtime) async fn observe_idle_result(
        self: &Arc<Self>,
        hub: &Hub,
    ) -> agents::Result<Option<PromptActor>> {
        if !self.eligible() {
            return Err(agents::Failure::Changed);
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
        .map_err(|_| agents::Failure::Internal)?;
        let context = hub.agent_context();
        let target = match &self.authority {
            Authority::Machine { caller, .. } => context.bind_held(caller.clone(), request),
            Authority::Scheduled(_) => context.bind_scheduled(self.clone(), request),
        }?;
        let admission = context.admit(target)?;
        let observation = hub.observe_agent(admission).await?;
        Ok(observation.agent().and_then(|agent| {
            (agent.kind() == kind && agent.evidence() == Evidence::ScreenIdle && self.eligible())
                .then(|| PromptActor {
                    id: agent.id(),
                    kind,
                    context,
                })
        }))
    }

    fn belongs_to(&self, clients: &Arc<Clients>) -> bool {
        match &self.authority {
            Authority::Machine { caller, .. } => caller.belongs_to(clients),
            Authority::Scheduled(authority) => authority.belongs_to(clients),
        }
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
        if let Some(expected) = scope.scheduled_session() {
            if !matches!(slot.report.parent(), Report::Reported { engine, session, .. }
                if *engine == scope.engine.into() && session == expected)
            {
                return Err(Error::Conflict);
            }
        } else if slot.prompt_session_changed {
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
                } if *engine == job.scope.engine.into() => Some(session.clone()),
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
            Ok((handle, deadline, current, notice)) => handle.input_tracked(PromptInput {
                scope: super::owner::PromptAuthority::Operator(job.scope),
                current,
                notice,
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

    fn prompt_admission(
        &mut self,
        job: &Write,
    ) -> Result<(
        &Handle,
        Instant,
        Arc<InputGate>,
        Option<crate::runtime::panes::notifications::WaitingNotice>,
    )> {
        let slot = self.prompt_slot(&job.scope)?;
        if job.scope.scheduled_session().is_some() && job.readiness.observed.is_none() {
            return Err(Error::Conflict);
        }
        if !matches!(slot.report.parent(), Report::Reported { engine, session, .. }
            if *engine == job.scope.engine.into() && session == &job.session)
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
        if generation != job.readiness.generation
            || job.reply.is_closed()
            || !job.scope.claim_input()
        {
            return Err(Error::Conflict);
        }
        slot.revoke_prompt();
        let current = Arc::new(InputGate::default());
        slot.active_prompt = Some(Arc::downgrade(&current));
        slot.report.clear_input_waiting();
        let handle = slot.handle.as_ref().ok_or(Error::Conflict)?;
        Ok((
            handle,
            job.deadline.min(expires),
            current,
            slot.notices.waiting(),
        ))
    }
}
