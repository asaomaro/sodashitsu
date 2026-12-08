//! Admit a local recipient's single response to the approval that was delivered to it.
use super::{Error, Job, State, Status};
use crate::runtime::{
    agents,
    pane_invocation::Authenticated,
    panes::{
        GraphEndpoint, GraphWrite, Hub,
        graph_delivery::ApprovalOffer,
        owner::{ApprovalInput, ApprovalRecipient, PinnedActor},
    },
};
use sodashitsu_agent_observation::{Evidence, Kind};
use sodashitsu_protocol::pane_invocation::{
    Failure, Operation,
    approval_reply::{Outcome, Request},
};
use sodashitsu_pty::{InputGate, InputWrite, PendingInput};
use std::{
    sync::Arc,
    time::{Duration, Instant},
};
use tokio::sync::oneshot;

const RECEIPT_GRACE: Duration = Duration::from_millis(150);

type Result<T> = std::result::Result<T, Failure>;
type InputResult = crate::runtime::Result<PendingInput>;
pub(in crate::runtime::panes) type PreparedReply = Result<(Authenticated, Staged)>;
pub(in crate::runtime::panes) type AdmittedReply = Result<oneshot::Receiver<InputResult>>;

pub(in crate::runtime::panes) struct Staged {
    offer: ApprovalOffer,
    scope: Arc<GraphWrite>,
    recipient: ApprovalRecipient,
}

pub(in crate::runtime::panes) struct Admission {
    staged: Staged,
    recipient: PinnedActor,
    gate: Arc<InputGate>,
}

impl Hub {
    pub(in crate::runtime) async fn reply_to_local_approval(
        &self,
        authenticated: Authenticated,
        gate: Arc<InputGate>,
    ) -> Result<Outcome> {
        let (authenticated, staged) = self
            .queue_invocation(authenticated, |request, reply, permit| {
                Job::PrepareApprovalReply(request, gate.clone(), reply, permit)
            })?
            .await
            .map_err(|_| Failure::Unavailable)??;
        let scope = &staged.scope;
        tokio::try_join!(
            self.observe_reply_actor(
                scope,
                GraphEndpoint::Source,
                staged.offer.source_kind,
                &gate
            ),
            self.observe_reply_actor(
                scope,
                GraphEndpoint::Destination,
                staged.offer.recipient_kind,
                &gate
            ),
        )?;
        let recipient = staged
            .recipient
            .pin(scope.clone(), staged.offer.recipient_kind)
            .await
            .map_err(failure)?;
        let admission = Admission {
            staged,
            recipient,
            gate,
        };
        let pending = self
            .queue_invocation(authenticated, |request, reply, permit| {
                Job::AdmitApprovalReply(request, admission, reply, permit)
            })?
            .await
            .map_err(|_| Failure::OutcomeUnknown)??;
        let physical = pending
            .await
            .map_err(|_| Failure::OutcomeUnknown)?
            .map_err(failure)?;
        Ok(match physical.wait().await {
            InputWrite::Written(1) => Outcome::Written,
            InputWrite::Unwritten | InputWrite::Written(0) => Outcome::Unwritten,
            _ => Outcome::Unknown,
        })
    }

    async fn observe_reply_actor(
        &self,
        scope: &Arc<GraphWrite>,
        endpoint: GraphEndpoint,
        kind: Kind,
        gate: &InputGate,
    ) -> Result<()> {
        loop {
            if !gate.is_current() || Instant::now() >= scope.deadline() {
                return Err(Failure::Conflict);
            }
            let target = self
                .agents
                .bind_graph_input(scope.clone(), endpoint)
                .map_err(observation_failure)?;
            let result = match self.agents.admit(target) {
                Ok(admission) => self.observe_agent(admission).await,
                Err(error) => Err(error),
            };
            match result {
                Err(agents::Failure::Busy)
                    if Instant::now() + agents::RUN_INTERVAL < scope.deadline() =>
                {
                    tokio::time::sleep(agents::RUN_INTERVAL).await;
                }
                other => {
                    let reply = other.map_err(observation_failure)?;
                    let current = reply.agent().is_some_and(|actor| {
                        actor.id() == scope.actor(endpoint).agent_id
                            && actor.kind() == kind
                            && (endpoint != GraphEndpoint::Source
                                || actor.evidence() == Evidence::ScreenBlocked)
                    });
                    return current.then_some(()).ok_or(Failure::Conflict);
                }
            }
        }
    }
}

impl State {
    fn approval_request(&mut self, authenticated: &Authenticated) -> Result<Request> {
        if authenticated.expired() || self.clients.status() != Status::Running {
            return Err(Failure::Unavailable);
        }
        let request = authenticated.request();
        let Operation::ApprovalReply(approval) = request.operation else {
            return Err(Failure::InvalidRequest);
        };
        self.invocation_slot(request)?;
        Ok(approval)
    }

    pub(super) fn prepare_approval_reply(
        &mut self,
        authenticated: Authenticated,
        gate: &Arc<InputGate>,
    ) -> PreparedReply {
        let request = self.approval_request(&authenticated)?;
        if !gate.is_current() {
            return Err(Failure::Conflict);
        }
        let now = Instant::now();
        let target = authenticated.request().target;
        let current = self
            .graph_delivery
            .approval_reply(request.id(), target, now)
            .ok_or(Failure::NotFound)?;
        let deadline = authenticated
            .deadline()
            .into_std()
            .checked_sub(RECEIPT_GRACE)
            .ok_or(Failure::Unavailable)?
            .min(current.expires);
        let scope = current
            .offer
            .scope
            .for_approval_reply(deadline)
            .ok_or(Failure::Conflict)?;
        if scope.with_current(|| ()).is_none() {
            return Err(Failure::Conflict);
        }
        let recipient = self
            .slots
            .get(&target.pane_id)
            .and_then(|slot| slot.handle.as_ref())
            .map(|handle| handle.approval_recipient())
            .ok_or(Failure::Conflict)?;
        let staged = Staged {
            offer: current.offer.clone(),
            scope,
            recipient,
        };
        self.graph_delivery
            .reserve_approval_attempt(staged.scope.candidate().link.id, request.id(), gate)
            .map_err(failure)?;
        Ok((authenticated, staged))
    }

    pub(super) fn admit_approval_reply(
        &mut self,
        authenticated: &Authenticated,
        admission: Admission,
    ) -> AdmittedReply {
        let request = self.approval_request(authenticated)?;
        let Admission {
            staged,
            recipient,
            gate,
        } = admission;
        let current = self
            .graph_delivery
            .approval_reply(request.id(), authenticated.request().target, Instant::now())
            .filter(|current| Arc::ptr_eq(&current.offer.scope, &staged.offer.scope))
            .ok_or(Failure::NotFound)?;
        if !current.has_attempt(&gate)
            || !recipient.current()
            || staged.scope.with_current(|| ()).is_none()
        {
            return Err(Failure::Conflict);
        }
        let candidate = current.offer.scope.candidate();
        let slot = self
            .slots
            .get_mut(&candidate.link.from.local().ok_or(Failure::Conflict)?)
            .filter(|slot| slot.active_run(candidate.source.run_id))
            .ok_or(Failure::Conflict)?;
        if slot
            .active_prompt
            .as_ref()
            .and_then(std::sync::Weak::upgrade)
            .is_some_and(|input| input.is_current())
        {
            return Err(Failure::Busy);
        }
        let owner = slot.handle.as_ref().ok_or(Failure::Conflict)?;
        let (reply, received) = oneshot::channel();
        owner
            .approval_reply(ApprovalInput {
                scope: staged.scope,
                authority: staged.offer.source,
                source_kind: staged.offer.source_kind,
                recipient,
                context: self.agents.clone(),
                byte: request.decision().byte(),
                current: gate.clone(),
                reply,
            })
            .map_err(failure)?;
        slot.active_prompt = Some(Arc::downgrade(&gate));
        self.graph_delivery
            .consume_approval_reply(candidate.link.id);
        Ok(received)
    }
}

fn observation_failure(error: agents::Failure) -> Failure {
    match error {
        agents::Failure::Unauthorized => Failure::Unauthorized,
        agents::Failure::Invalid => Failure::InvalidRequest,
        agents::Failure::Busy => Failure::Busy,
        agents::Failure::Changed | agents::Failure::Cancelled | agents::Failure::NotFound => {
            Failure::Conflict
        }
        agents::Failure::Internal => Failure::Unavailable,
    }
}

fn failure(error: Error) -> Failure {
    match error {
        Error::Unauthorized => Failure::Unauthorized,
        Error::InvalidInput => Failure::InvalidRequest,
        Error::Busy => Failure::Busy,
        Error::Conflict | Error::NotFound | Error::Closed => Failure::Conflict,
        Error::OutcomeUnknown => Failure::OutcomeUnknown,
        _ => Failure::Unavailable,
    }
}
