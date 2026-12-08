//! B's current run proof for exactly one graph-agent input.
use super::super::{
    BindingScope, GraphSelection, Hub, PinnedActor, PromptActor,
    owner::{PromptAuthority, PromptInput},
};
use super::{Job, State};
use crate::runtime::{
    bridge::realm::WeakActor,
    lifecycle::{ConnectionGrant, RunSendGate},
};
use std::{
    sync::{Arc, Mutex},
    time::Instant,
};
use uuid::Uuid;

pub(in crate::runtime::panes) struct RemoteInputAuthority {
    pub binding: BindingScope,
    pub grant: ConnectionGrant,
    pub actor: WeakActor,
    pub selection: GraphSelection,
    pub agent_id: Uuid,
    pub pinned: PinnedActor,
    pub revision: u64,
    pub manual_input: u64,
    pub lane: Arc<Mutex<bool>>,
    pub gate: Arc<RunSendGate>,
    pub deadline: Instant,
}
impl RemoteInputAuthority {
    pub fn with_current<T>(&self, write: impl FnOnce() -> T) -> Option<T> {
        self.binding
            .publish_run(&self.grant, Some(&self.actor), || {
                Ok(self
                    .gate
                    .while_open(|| {
                        let lane = self.lane.lock().ok()?;
                        let now = Instant::now();
                        if !*lane
                            || now >= self.deadline
                            || now >= self.pinned.expires
                            || self.binding.run().manual_input_generation() != self.manual_input
                            || !self.pinned.current()
                        {
                            return None;
                        }
                        let _observed = self.selection.lock_observed(self.agent_id, None, now)?;
                        Some(write())
                    })
                    .flatten())
            })
            .ok()
            .flatten()
    }
}

use crate::runtime::{Error, Result, lifecycle::ClientLease};
use sodashitsu_protocol::graph_agent::Run;
use sodashitsu_pty::{InputGate, InputWrite};
use tokio::sync::oneshot;

pub(in crate::runtime::panes) struct Admission {
    run: Run,
    authority: Arc<RemoteInputAuthority>,
    actor: PromptActor,
    text: Arc<str>,
    input_gate: Arc<InputGate>,
    deadline: Instant,
    reply: oneshot::Sender<Result<sodashitsu_pty::PendingInput>>,
}

impl Hub {
    async fn graph_observe_for_remote(
        &self,
        target: crate::runtime::agents::Target,
        deadline: Instant,
    ) -> Result<sodashitsu_agent_observation::Reply> {
        loop {
            if Instant::now() >= deadline {
                return Err(Error::Unavailable);
            }
            let result = match self.agents.admit(target.clone()) {
                Ok(admission) => self.observe_agent(admission).await,
                Err(error) => Err(error),
            };
            match result {
                Err(crate::runtime::agents::Failure::Busy)
                    if Instant::now() + crate::runtime::agents::RUN_INTERVAL < deadline =>
                {
                    tokio::time::sleep(crate::runtime::agents::RUN_INTERVAL).await
                }
                result => return result.map_err(super::agent_keys::observation_error),
            }
        }
    }

    /// This future is owned by a spawned worker through actual PTY settlement.
    pub(in crate::runtime) async fn graph_remote_input(
        &self,
        grant: ConnectionGrant,
        actor: WeakActor,
        _lease: Arc<ClientLease>,
        lane: Arc<Mutex<bool>>,
        run: Run,
        text: String,
        deadline: Instant,
    ) -> InputWrite {
        let prepare = async {
            let selection = self
                .graph_remote_selection(grant.clone(), actor.clone(), run)
                .await?;
            let (binding, manual_input, pinned, gate, revision, observed_actor) = loop {
                let attempt = async {
                    let (target, proof) = self
                        .agents
                        .bind_graph_delivery_proof(
                            selection.clone(),
                            run.agent_id,
                            None,
                            None,
                            deadline,
                        )
                        .map_err(super::agent_keys::observation_error)?;
                    let observed = self
                        .graph_observe_for_remote(target.clone(), deadline)
                        .await?;
                    let observed_actor = observed
                        .agent()
                        .filter(|a| a.id() == run.agent_id)
                        .ok_or(Error::Conflict)?;
                    let binding = self
                        .graph_delivery_binding_scope(target)
                        .await
                        .map_err(super::agent_keys::observation_error)?;
                    let manual_input = binding.run().manual_input_generation();
                    let (kind, pinned, gate, revision) = binding
                        .run()
                        .graph_delivery_take(proof, run.agent_id)
                        .await
                        .ok_or(Error::Busy)?;
                    if kind != observed_actor.kind() {
                        return Err(Error::Conflict);
                    }
                    Ok::<_, Error>((
                        binding,
                        manual_input,
                        pinned,
                        gate,
                        revision,
                        observed_actor,
                    ))
                }
                .await;
                match attempt {
                    Err(Error::Busy)
                        if Instant::now() + crate::runtime::agents::RUN_INTERVAL < deadline =>
                    {
                        tokio::time::sleep(crate::runtime::agents::RUN_INTERVAL).await
                    }
                    result => break result?,
                }
            };
            let authority = Arc::new(RemoteInputAuthority {
                binding,
                grant,
                actor,
                selection,
                agent_id: run.agent_id,
                pinned,
                revision,
                manual_input,
                lane,
                gate,
                deadline,
            });
            if authority.with_current(|| ()).is_none() {
                return Err(Error::Conflict);
            }
            let (reply, receive) = oneshot::channel();
            let prompt = Admission {
                run,
                authority,
                actor: PromptActor {
                    id: observed_actor.id(),
                    kind: observed_actor.kind(),
                    context: self.agents.clone(),
                },
                text: Arc::from(text),
                input_gate: Arc::new(InputGate::default()),
                deadline,
                reply,
            };
            self.send
                .try_send(Job::GraphRemoteInput(prompt))
                .map_err(|_| Error::Busy)?;
            let pending = match receive.await {
                Ok(Ok(pending)) => pending,
                Ok(Err(_)) => return Ok((0, InputWrite::Unwritten)),
                Err(_) => return Ok((0, InputWrite::Unknown)),
            };
            let expected = pending.expected_bytes();
            let result = pending.wait().await;
            Ok::<_, Error>((expected, result))
        }
        .await;
        match prepare {
            Ok((expected, InputWrite::Written(n))) if n == expected => InputWrite::Written(n),
            Ok((_, InputWrite::Unwritten | InputWrite::Written(0))) | Err(_) => {
                InputWrite::Unwritten
            }
            Ok((_, InputWrite::Partial(n))) => InputWrite::Partial(n),
            _ => InputWrite::Unknown,
        }
    }
}

impl State {
    pub(super) fn graph_remote_input(&mut self, input: Admission) {
        if input.reply.is_closed()
            || Instant::now() >= input.deadline
            || input.authority.with_current(|| ()).is_none()
        {
            let _ = input.reply.send(Err(Error::Conflict));
            return;
        }
        let Some(slot) = self
            .slots
            .get_mut(&input.run.pane_id)
            .filter(|slot| slot.active_run(input.run.run_id))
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
        slot.active_prompt = Some(Arc::downgrade(&input.input_gate));
        let mut bytes = input.text.as_bytes().to_vec();
        bytes.push(b'\r');
        owner.input_tracked(PromptInput {
            scope: PromptAuthority::RemoteGraph {
                scope: input.authority,
                text: input.text,
            },
            current: input.input_gate,
            notice: None,
            observed: Some(input.actor),
            bytes,
            verify: Box::pin(std::future::ready(Ok(()))),
            deadline: input.deadline,
            reply: input.reply,
        });
    }
}

pub(in crate::runtime) struct RemoteSourceAuthority {
    pub _lease: Arc<ClientLease>,
    pub binding: BindingScope,
    pub grant: ConnectionGrant,
    pub actor: WeakActor,
    pub selection: GraphSelection,
    pub agent_id: Uuid,
    pub cause: sodashitsu_protocol::graph_agent::Cause,
    pub lane: Arc<Mutex<bool>>,
    pub deadline: Instant,
}
impl RemoteSourceAuthority {
    pub fn with_current<T>(&self, read: impl FnOnce() -> T) -> Option<T> {
        use sodashitsu_domain::graph_links::trigger::Cause;
        self.binding
            .publish_run(&self.grant, Some(&self.actor), || {
                let lane = self
                    .lane
                    .lock()
                    .map_err(|_| crate::runtime::agents::Failure::Changed)?;
                let now = Instant::now();
                if !*lane || now >= self.deadline {
                    return Ok(None);
                }
                let cause = match self.cause {
                    sodashitsu_protocol::graph_agent::Cause::Completed(n) => Cause::Completed(n),
                    sodashitsu_protocol::graph_agent::Cause::Blocked(n) => Cause::Approval(n),
                };
                let Some(_observed) = self
                    .selection
                    .lock_observed(self.agent_id, Some(cause), now)
                else {
                    return Ok(None);
                };
                Ok(Some(read()))
            })
            .ok()
            .flatten()
    }
}

pub(in crate::runtime) struct RemoteTailMaterial {
    pub lines: Vec<String>,
    pub pinned: PinnedActor,
    pub output: Option<sodashitsu_pty::OutputStamp>,
}

pub(in crate::runtime::panes) struct TailAdmission {
    pub run: Run,
    pub scope: Arc<RemoteSourceAuthority>,
    pub lines: usize,
    pub kind: sodashitsu_agent_observation::Kind,
    pub proof: Arc<crate::runtime::panes::GraphDeliveryProof>,
    pub reply: oneshot::Sender<Result<oneshot::Receiver<Result<RemoteTailMaterial>>>>,
}
impl Hub {
    pub(in crate::runtime) async fn graph_remote_tail(
        &self,
        grant: ConnectionGrant,
        actor: WeakActor,
        _lease: Arc<ClientLease>,
        lane: Arc<Mutex<bool>>,
        run: Run,
        cause: sodashitsu_protocol::graph_agent::Cause,
        lines: u16,
        deadline: Instant,
    ) -> Result<(Arc<RemoteSourceAuthority>, RemoteTailMaterial)> {
        loop {
            let result = self
                .graph_remote_tail_once(
                    grant.clone(),
                    actor.clone(),
                    _lease.clone(),
                    lane.clone(),
                    run,
                    cause,
                    lines,
                    deadline,
                )
                .await;
            match result {
                Err(Error::Busy)
                    if Instant::now() + crate::runtime::agents::RUN_INTERVAL < deadline =>
                {
                    tokio::time::sleep(crate::runtime::agents::RUN_INTERVAL).await
                }
                result => return result,
            }
        }
    }

    async fn graph_remote_tail_once(
        &self,
        grant: ConnectionGrant,
        actor: WeakActor,
        _lease: Arc<ClientLease>,
        lane: Arc<Mutex<bool>>,
        run: Run,
        cause: sodashitsu_protocol::graph_agent::Cause,
        lines: u16,
        deadline: Instant,
    ) -> Result<(Arc<RemoteSourceAuthority>, RemoteTailMaterial)> {
        let selection = self
            .graph_remote_selection(grant.clone(), actor.clone(), run)
            .await?;
        let proof_cause = match cause {
            sodashitsu_protocol::graph_agent::Cause::Completed(n) => {
                sodashitsu_domain::graph_links::trigger::Cause::Completed(n)
            }
            sodashitsu_protocol::graph_agent::Cause::Blocked(n) => {
                sodashitsu_domain::graph_links::trigger::Cause::Approval(n)
            }
        };
        let (target, proof) = self
            .agents
            .bind_graph_delivery_proof(
                selection.clone(),
                run.agent_id,
                None,
                Some(proof_cause),
                deadline,
            )
            .map_err(super::agent_keys::observation_error)?;
        let observed = self
            .graph_observe_for_remote(target.clone(), deadline)
            .await?;
        let observed_actor = observed
            .agent()
            .filter(|a| a.id() == run.agent_id)
            .ok_or(Error::Conflict)?;
        let binding = self
            .graph_delivery_binding_scope(target)
            .await
            .map_err(super::agent_keys::observation_error)?;
        let scope = Arc::new(RemoteSourceAuthority {
            _lease: _lease.clone(),
            binding,
            grant,
            actor,
            selection,
            agent_id: run.agent_id,
            cause,
            lane,
            deadline,
        });
        if scope.with_current(|| ()).is_none() {
            return Err(Error::Conflict);
        }
        let (reply, receive) = oneshot::channel();
        self.send
            .try_send(Job::GraphRemoteTail(TailAdmission {
                run,
                scope: scope.clone(),
                lines: usize::from(lines),
                kind: observed_actor.kind(),
                proof,
                reply,
            }))
            .map_err(|_| Error::Busy)?;
        let pending = receive.await.map_err(|_| Error::Closed)??;
        let lines = pending.await.map_err(|_| Error::Closed)??;
        Ok((scope, lines))
    }
}
impl State {
    pub(super) fn graph_remote_tail(&mut self, input: TailAdmission) {
        let result = (|| {
            if input.reply.is_closed() || input.scope.with_current(|| ()).is_none() {
                return Err(Error::Conflict);
            }
            let slot = self
                .slots
                .get(&input.run.pane_id)
                .filter(|slot| slot.active_run(input.run.run_id))
                .ok_or(Error::Conflict)?;
            slot.handle
                .as_ref()
                .ok_or(Error::Conflict)?
                .request_remote_graph_tail(input.scope, input.lines, input.kind, input.proof)
        })();
        let _ = input.reply.send(result);
    }
}
