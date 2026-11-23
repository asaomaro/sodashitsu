//! Deliver one named-key sequence through the current terminal owner.
use super::super::{Hub, queue_error};
use super::{Job, Result, State, owner::AgentKeyInput};
use crate::runtime::{Error, agents, caller::CallerGrant, lifecycle::ConnectionGrant};
use sodashitsu_agent_observation::Request as Observation;
use sodashitsu_protocol::agent_keys::{Outcome, Request};
use sodashitsu_pty::{InputGate, InputWrite};
use std::{sync::Arc, time::Instant};
use tokio::sync::oneshot;

impl Hub {
    pub(in crate::runtime) async fn agent_send_keys(
        &self,
        grant: ConnectionGrant,
        caller: CallerGrant,
        request: Request,
        gate: Arc<InputGate>,
        deadline: Instant,
    ) -> Result<Outcome> {
        if !grant.is_normal_for(&self.clients) {
            return Err(Error::Unauthorized);
        }
        grant.check_session(&caller.session())?;
        let target = request.target;
        let observed = Observation::new(target.workspace_id, target.pane_id, target.run_id)
            .map_err(|_| Error::InvalidInput)?;
        let binding = self
            .agents
            .bind(caller.clone(), observed)
            .map_err(observation_error)?;
        // A caller's preceding status read can occupy this run's observation interval.
        let observed = loop {
            grant.check()?;
            if !gate.is_current() || Instant::now() >= deadline {
                return Ok(Outcome::Unwritten);
            }
            let held = self
                .agents
                .bind_held(caller.clone(), observed)
                .map_err(observation_error)?;
            let result = match self.agents.admit(held) {
                Ok(admission) => self.observe_agent(admission).await,
                Err(error) => Err(error),
            };
            match result {
                Err(agents::Failure::Busy) if Instant::now() + agents::RUN_INTERVAL < deadline => {
                    tokio::time::sleep(agents::RUN_INTERVAL).await;
                }
                result => break result.map_err(observation_error)?,
            }
        };
        let actor = observed
            .agent()
            .filter(|actor| actor.id() == target.agent_id)
            .ok_or(Error::Conflict)?;
        let binding = self
            .binding_scope(binding)
            .await
            .map_err(observation_error)?;
        grant.check()?;
        if !gate.is_current() || Instant::now() >= deadline {
            return Ok(Outcome::Unwritten);
        }
        let (reply, received) = oneshot::channel();
        let size = request.keys.bytes(false).len();
        self.send
            .try_send(Job::AgentKeys(AgentKeyInput {
                target,
                binding,
                grant,
                kind: actor.kind(),
                context: self.agents.clone(),
                keys: request.keys,
                current: gate,
                deadline,
                reply,
            }))
            .map_err(queue_error)?;
        let pending = received.await.map_err(|_| Error::Closed)??;
        Ok(match pending.wait().await {
            InputWrite::Written(bytes) if bytes == size => Outcome::Written { bytes },
            InputWrite::Partial(bytes) | InputWrite::Written(bytes)
                if bytes > 0 && bytes < size =>
            {
                Outcome::Partial { bytes }
            }
            InputWrite::Unwritten | InputWrite::Written(0) => Outcome::Unwritten,
            _ => Outcome::Unknown,
        })
    }
}

impl State {
    pub(super) fn agent_keys(&mut self, input: AgentKeyInput) {
        let admit = || {
            input.grant.check()?;
            if input.reply.is_closed()
                || Instant::now() >= input.deadline
                || !input.current.is_current()
            {
                return Err(Error::Conflict);
            }
            input.binding.check_run().map_err(observation_error)?;
            Ok(())
        };
        if let Err(error) = admit() {
            let _ = input.reply.send(Err(error));
            return;
        }
        let Some(slot) = self
            .slots
            .get_mut(&input.target.pane_id)
            .filter(|slot| slot.active_run(input.target.run_id))
        else {
            let _ = input.reply.send(Err(Error::Conflict));
            return;
        };
        if slot
            .active_prompt
            .as_ref()
            .and_then(std::sync::Weak::upgrade)
            .is_some_and(|gate| gate.is_current())
        {
            let _ = input.reply.send(Err(Error::Busy));
            return;
        }
        let Some(owner) = &slot.handle else {
            let _ = input.reply.send(Err(Error::Conflict));
            return;
        };
        slot.active_prompt = Some(Arc::downgrade(&input.current));
        owner.agent_keys(input);
    }
}

pub(super) fn observation_error(error: agents::Failure) -> Error {
    match error {
        agents::Failure::Unauthorized => Error::Unauthorized,
        agents::Failure::NotFound => Error::NotFound,
        agents::Failure::Invalid => Error::InvalidInput,
        agents::Failure::Changed | agents::Failure::Cancelled => Error::Conflict,
        agents::Failure::Busy => Error::Busy,
        agents::Failure::Internal => Error::Internal,
    }
}
