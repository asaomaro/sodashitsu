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

pub(in crate::runtime::panes) fn observation_error(error: agents::Failure) -> Error {
    match error {
        agents::Failure::Unauthorized => Error::Unauthorized,
        agents::Failure::NotFound => Error::NotFound,
        agents::Failure::Invalid => Error::InvalidInput,
        agents::Failure::Changed | agents::Failure::Cancelled => Error::Conflict,
        agents::Failure::Busy => Error::Busy,
        agents::Failure::Internal => Error::Internal,
    }
}

#[derive(Clone)]
pub(in crate::runtime::panes) struct CheckedPrompt {
    pub target: sodashitsu_protocol::agent_keys::Target,
    pub tab_id: uuid::Uuid,
    pub project_dir: String,
    pub name: sodashitsu_protocol::agent_names::AgentName,
    pub kind: sodashitsu_agent_observation::Kind,
    pub context: Arc<agents::Context>,
}
pub(in crate::runtime::panes) struct LocalPrompt {
    target: sodashitsu_protocol::agent_keys::Target,
    checked: Option<CheckedPrompt>,
    binding: super::super::BindingScope,
    grant: ConnectionGrant,
    proof: super::super::PinnedActor,
    actor_gate: Arc<crate::runtime::lifecycle::RunSendGate>,
    actor: super::super::PromptActor,
    manual_input: u64,
    text: Arc<str>,
    current: Arc<InputGate>,
    deadline: Instant,
    reply: oneshot::Sender<Result<sodashitsu_pty::PendingInput>>,
}
impl Hub {
    pub(in crate::runtime) async fn agent_prompt(
        &self,
        grant: ConnectionGrant,
        caller: CallerGrant,
        request: sodashitsu_protocol::agent_prompt::Request,
        gate: Arc<InputGate>,
        deadline: Instant,
    ) -> Result<(Option<usize>, Outcome)> {
        self.agent_prompt_inner(grant, caller, request, None, gate, deadline)
            .await
    }
    pub(in crate::runtime) async fn agent_prompt_checked(
        &self,
        grant: ConnectionGrant,
        caller: CallerGrant,
        checked: sodashitsu_protocol::agent_prompt::CheckedRequest,
        gate: Arc<InputGate>,
        deadline: Instant,
    ) -> Result<(Option<usize>, Outcome)> {
        let sodashitsu_protocol::agent_prompt::CheckedRequest {
            request,
            source,
            tab_id,
            project_dir,
            name,
        } = checked;
        self.agent_prompt_inner(
            grant,
            caller,
            request,
            Some((source, tab_id, project_dir, name)),
            gate,
            deadline,
        )
        .await
    }
    async fn agent_prompt_inner(
        &self,
        grant: ConnectionGrant,
        caller: CallerGrant,
        request: sodashitsu_protocol::agent_prompt::Request,
        checked: Option<(
            sodashitsu_protocol::session_tools::ReportRef,
            uuid::Uuid,
            String,
            sodashitsu_protocol::agent_names::AgentName,
        )>,
        gate: Arc<InputGate>,
        deadline: Instant,
    ) -> Result<(Option<usize>, Outcome)> {
        if !grant.is_normal_for(&self.clients) {
            return Err(Error::Unauthorized);
        }
        grant.check_session(&caller.session())?;
        let target = request.target;
        let observation = Observation::new(target.workspace_id, target.pane_id, target.run_id)
            .map_err(|_| Error::InvalidInput)?;
        let binding = self
            .agents
            .bind(caller.clone(), observation)
            .map_err(observation_error)?;
        let prechecked = if let Some((source, _, _, _)) = &checked {
            let scope = self
                .binding_scope(binding.clone())
                .await
                .map_err(observation_error)?;
            if scope
                .session_tools_source()
                .map_err(observation_error)?
                .as_ref()
                != Some(source)
            {
                return Err(Error::Conflict);
            }
            Some(scope)
        } else {
            None
        };
        let observed = loop {
            grant.check()?;
            if !gate.is_current() || Instant::now() >= deadline {
                return Ok((None, Outcome::Unwritten));
            }
            let held = self
                .agents
                .bind_held(caller.clone(), observation)
                .map_err(observation_error)?;
            let result = match self.agents.admit(held) {
                Ok(admission) => self.observe_agent(admission).await,
                Err(error) => Err(error),
            };
            match result {
                Err(agents::Failure::Busy) if Instant::now() + agents::RUN_INTERVAL < deadline => {
                    tokio::time::sleep(agents::RUN_INTERVAL).await
                }
                result => break result.map_err(observation_error)?,
            }
        };
        let actor = observed
            .agent()
            .filter(|actor| {
                actor.id() == target.agent_id
                    && matches!(
                        actor.kind(),
                        sodashitsu_agent_observation::Kind::Claude
                            | sodashitsu_agent_observation::Kind::Codex
                    )
            })
            .ok_or(Error::Conflict)?;
        let binding = match prechecked {
            Some(binding) => binding,
            None => self
                .binding_scope(binding)
                .await
                .map_err(observation_error)?,
        };
        let manual_input = binding.run().manual_input_generation();
        let (proof, actor_gate) = binding
            .notice_actor(actor.id(), actor.kind())
            .await
            .ok_or(Error::Conflict)?;
        let checked = if let Some((source, tab_id, project_dir, name)) = checked {
            if binding
                .session_tools_source()
                .map_err(observation_error)?
                .as_ref()
                != Some(&source)
                || !binding.matches_reported_actor(&proof)
            {
                return Err(Error::Conflict);
            }
            let checked = CheckedPrompt {
                target,
                tab_id,
                project_dir,
                name,
                kind: actor.kind(),
                context: self.agents.clone(),
            };
            binding
                .publish_prompt_checked(
                    &grant,
                    target.workspace_id,
                    target.pane_id,
                    tab_id,
                    &checked.project_dir,
                    || {
                        Ok(checked
                            .context
                            .names
                            .with_assigned(target, checked.kind, name, || ())
                            .is_some())
                    },
                )
                .map_err(observation_error)?
                .then_some(())
                .ok_or(Error::Conflict)?;
            Some(checked)
        } else {
            None
        };
        grant.check()?;
        if !gate.is_current() || Instant::now() >= deadline {
            return Ok((None, Outcome::Unwritten));
        }
        let (reply, received) = oneshot::channel();
        self.send
            .try_send(Job::AgentPrompt(LocalPrompt {
                target,
                checked,
                binding,
                grant,
                proof,
                actor_gate,
                actor: super::super::PromptActor {
                    id: actor.id(),
                    kind: actor.kind(),
                    context: self.agents.clone(),
                },
                manual_input,
                text: Arc::from(request.text),
                current: gate,
                deadline,
                reply,
            }))
            .map_err(queue_error)?;
        let pending = received.await.map_err(|_| Error::Closed)??;
        let expected = pending.expected_bytes();
        let outcome = match pending.wait().await {
            InputWrite::Written(n) if n == expected => Outcome::Written { bytes: n },
            InputWrite::Partial(n) | InputWrite::Written(n) if n > 0 && n < expected => {
                Outcome::Partial { bytes: n }
            }
            InputWrite::Unwritten | InputWrite::Written(0) => Outcome::Unwritten,
            _ => Outcome::Unknown,
        };
        Ok((Some(expected), outcome))
    }
}
impl State {
    pub(super) fn agent_prompt(&mut self, input: LocalPrompt) {
        let valid = input.grant.check().is_ok()
            && !input.reply.is_closed()
            && Instant::now() < input.deadline
            && input.current.is_current()
            && input.binding.check_run().is_ok();
        if !valid {
            let _ = input.reply.send(Err(Error::Conflict));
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
        let Some(owner) = slot.handle.as_ref() else {
            let _ = input.reply.send(Err(Error::Conflict));
            return;
        };
        slot.active_prompt = Some(Arc::downgrade(&input.current));
        let mut bytes = input.text.as_bytes().to_vec();
        bytes.push(b'\r');
        owner.input_tracked(super::owner::PromptInput {
            scope: super::owner::PromptAuthority::Local {
                binding: input.binding,
                checked: input.checked,
                grant: input.grant,
                actor_gate: input.actor_gate,
                proof: input.proof,
                agent_id: input.target.agent_id,
                manual_input: input.manual_input,
                deadline: input.deadline,
                text: input.text,
            },
            current: input.current,
            notice: slot.notices.waiting(),
            observed: Some(input.actor),
            bytes,
            deadline: input.deadline,
            verify: Box::pin(std::future::ready(Ok(()))),
            reply: input.reply,
        });
    }
}
