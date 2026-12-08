//! B's current run proof for exactly one graph-agent input.
use super::super::{
    BindingScope, GraphSelection, Hub, PinnedActor, PromptActor,
    owner::{ApprovalSourceScope, PromptAuthority, PromptInput},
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

/// Evidence of the exact process that accepted an entire notice. This value
/// must never be created from a later observation, nor used to extend a pin.
#[derive(Clone)]
pub(in crate::runtime) struct DeliveredRecipientProof {
    pub run: sodashitsu_protocol::graph_agent::Run,
    pub image: sodashitsu_pty::ProcessImage,
    pub kind: sodashitsu_agent_observation::Kind,
    pub binding: BindingScope,
    pub selection: GraphSelection,
    pub grant: ConnectionGrant,
    pub actor: WeakActor,
    pub lane: Arc<Mutex<bool>>,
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

    /// Observe the owner that received the original notice; never substitute
    /// a later owner or an unverified process bearing the same agent id.
    pub(in crate::runtime) async fn fresh_recipient_for_reply(
        &self,
        original: &DeliveredRecipientProof,
        deadline: Instant,
    ) -> Result<(PinnedActor, sodashitsu_agent_observation::Kind)> {
        loop {
            if Instant::now() >= deadline
                || !original.actor.current()
                || !original.selection.current()
            {
                return Err(Error::Conflict);
            }
            let attempt = async {
                let (target, proof) = self
                    .agents
                    .bind_graph_delivery_proof(
                        original.selection.clone(),
                        original.run.agent_id,
                        Some(original.kind),
                        None,
                        deadline,
                    )
                    .map_err(super::agent_keys::observation_error)?;
                let observed = self.graph_observe_for_remote(target, deadline).await?;
                let agent = observed
                    .agent()
                    .filter(|agent| {
                        agent.id() == original.run.agent_id && agent.kind() == original.kind
                    })
                    .ok_or(Error::Conflict)?;
                let (kind, mut pinned, _gate, _) = original
                    .binding
                    .run()
                    .graph_delivery_take(proof, original.run.agent_id)
                    .await
                    .ok_or(Error::Busy)?;
                if kind != agent.kind()
                    || !pinned.image.same_image(&original.image)
                    || !pinned.current()
                {
                    return Err(Error::Conflict);
                }
                let confirmed = self
                    .agents
                    .confirm_images([pinned.image.clone(), pinned.image.clone()], deadline)
                    .await
                    .ok_or(Error::Conflict)?;
                pinned.expires = pinned
                    .expires
                    .min(confirmed + sodashitsu_pty::INPUT_PROOF_FRESHNESS);
                if Instant::now() >= pinned.expires {
                    return Err(Error::Conflict);
                }
                Ok((pinned, kind))
            }
            .await;
            match attempt {
                Err(Error::Busy)
                    if Instant::now() + crate::runtime::agents::RUN_INTERVAL < deadline =>
                {
                    tokio::time::sleep(crate::runtime::agents::RUN_INTERVAL).await
                }
                result => return result,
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
        self.graph_remote_input_with_recipient(grant, actor, _lease, lane, run, text, deadline)
            .await
            .0
    }

    pub(in crate::runtime) async fn graph_remote_input_with_recipient(
        &self,
        grant: ConnectionGrant,
        actor: WeakActor,
        _lease: Arc<ClientLease>,
        lane: Arc<Mutex<bool>>,
        run: Run,
        text: String,
        deadline: Instant,
    ) -> (InputWrite, Option<DeliveredRecipientProof>) {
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
            let receipt = DeliveredRecipientProof {
                run,
                image: authority.pinned.image.clone(),
                kind: observed_actor.kind(),
                binding: authority
                    .binding
                    .retain_graph_selection()
                    .map_err(super::agent_keys::observation_error)?,
                selection: authority.selection.clone(),
                grant: authority.grant.clone(),
                actor: authority.actor.clone(),
                lane: authority.lane.clone(),
            };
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
                Ok(Err(_)) => return Ok((0, InputWrite::Unwritten, None)),
                Err(_) => return Ok((0, InputWrite::Unknown, None)),
            };
            let expected = pending.expected_bytes();
            let result = pending.wait().await;
            Ok::<_, Error>((expected, result, Some(receipt)))
        }
        .await;
        match prepare {
            Ok((expected, InputWrite::Written(n), receipt)) if n == expected && expected > 0 => {
                (InputWrite::Written(n), receipt)
            }
            Ok((_, InputWrite::Unwritten | InputWrite::Written(0), _)) | Err(_) => {
                (InputWrite::Unwritten, None)
            }
            Ok((_, InputWrite::Partial(n), _)) => (InputWrite::Partial(n), None),
            _ => (InputWrite::Unknown, None),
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

/// Original blocked-screen evidence; it never renews the original actor pin.
#[derive(Clone)]
pub(in crate::runtime) struct PreparedApprovalSource {
    pub stamp: sodashitsu_pty::OutputStamp,
    pub revision: u64,
    pub image: sodashitsu_pty::ProcessImage,
    pub kind: sodashitsu_agent_observation::Kind,
    pub manual_input: u64,
    pub round: u64,
}
impl PreparedApprovalSource {
    /// This comparison is not authorization. The caller must obtain the fresh
    /// pin from the original selection and hold its gates across the PTY poll.
    pub fn matches_fresh(
        &self,
        fresh: &PinnedActor,
        kind: sodashitsu_agent_observation::Kind,
        revision: u64,
        manual_input: u64,
        round: u64,
    ) -> bool {
        kind == self.kind
            && revision == self.revision
            && manual_input == self.manual_input
            && round == self.round
            && Instant::now() < fresh.expires
            && fresh.current()
            && self.image.same_image(&fresh.image)
            && self.stamp.with_current(|| ()).is_some()
    }
}
pub(in crate::runtime) struct RemoteTailMaterial {
    pub lines: Vec<String>,
    pub pinned: PinnedActor,
    pub output: Option<sodashitsu_pty::OutputStamp>,
    pub prepared: Option<PreparedApprovalSource>,
}

pub(in crate::runtime::panes) struct TailAdmission {
    pub run: Run,
    pub scope: Arc<RemoteSourceAuthority>,
    pub lines: usize,
    pub prepare_approval: bool,
    pub kind: sodashitsu_agent_observation::Kind,
    pub proof: Arc<crate::runtime::panes::GraphDeliveryProof>,
    pub reply: oneshot::Sender<Result<oneshot::Receiver<Result<RemoteTailMaterial>>>>,
}
pub(in crate::runtime::panes) struct RemoteKeyAdmission {
    pub scope: ApprovalSourceScope,
    pub prepared: PreparedApprovalSource,
    pub fresh: PinnedActor,
    pub decision: sodashitsu_protocol::pane_invocation::approval_reply::Decision,
    pub input_gate: Arc<InputGate>,
    pub reply: oneshot::Sender<Result<oneshot::Receiver<Result<sodashitsu_pty::PendingInput>>>>,
}
impl Hub {
    /// The stream worker owns this future after admission, including receipt.
    pub(in crate::runtime) async fn graph_remote_approval_key(
        &self,
        scope: Arc<RemoteSourceAuthority>,
        prepared: PreparedApprovalSource,
        fresh: PinnedActor,
        decision: sodashitsu_protocol::pane_invocation::approval_reply::Decision,
        input_gate: Arc<InputGate>,
    ) -> InputWrite {
        self.approval_source_key(
            ApprovalSourceScope::Remote(scope),
            prepared,
            fresh,
            decision,
            input_gate,
        )
        .await
    }
    pub(in crate::runtime::panes) async fn approval_source_key(
        &self,
        scope: ApprovalSourceScope,
        prepared: PreparedApprovalSource,
        fresh: PinnedActor,
        decision: sodashitsu_protocol::pane_invocation::approval_reply::Decision,
        input_gate: Arc<InputGate>,
    ) -> InputWrite {
        let (reply, receive) = oneshot::channel();
        let admission = RemoteKeyAdmission {
            scope,
            prepared,
            fresh,
            decision,
            input_gate,
            reply,
        };
        if self
            .send
            .try_send(Job::GraphRemoteApprovalKey(admission))
            .is_err()
        {
            return InputWrite::Unwritten;
        }
        let pending = match receive.await {
            Ok(Ok(wait)) => wait,
            Ok(Err(_)) => return InputWrite::Unwritten,
            Err(_) => return InputWrite::Unknown,
        };
        let pending = match pending.await {
            Ok(Ok(pending)) => pending,
            Ok(Err(_)) => return InputWrite::Unwritten,
            Err(_) => return InputWrite::Unknown,
        };
        if pending.expected_bytes() != 1 {
            return InputWrite::Unknown;
        }
        match pending.wait().await {
            InputWrite::Written(1) => InputWrite::Written(1),
            InputWrite::Unwritten | InputWrite::Written(0) => InputWrite::Unwritten,
            _ => InputWrite::Unknown,
        }
    }
}
impl State {
    pub(super) fn graph_remote_approval_key(&mut self, input: RemoteKeyAdmission) {
        let result = (|| {
            if input.reply.is_closed()
                || !input.input_gate.is_current()
                || input.scope.with_current(|| ()).is_none()
            {
                return Err(Error::Conflict);
            }
            let request = input.scope.request().ok_or(Error::Conflict)?;
            let slot = self
                .slots
                .get_mut(&request.pane_id())
                .filter(|slot| slot.active_run(request.run_id()))
                .ok_or(Error::Conflict)?;
            if slot
                .active_prompt
                .as_ref()
                .and_then(std::sync::Weak::upgrade)
                .is_some_and(|gate| gate.is_current())
            {
                return Err(Error::Busy);
            }
            let owner = slot.handle.as_ref().ok_or(Error::Conflict)?;
            let (reply, wait) = oneshot::channel();
            owner.remote_approval_reply(super::super::owner::RemoteApprovalInput {
                scope: input.scope,
                authority: input.prepared,
                source: input.fresh,
                context: self.agents.clone(),
                byte: input.decision.byte(),
                current: input.input_gate.clone(),
                reply,
            })?;
            slot.active_prompt = Some(Arc::downgrade(&input.input_gate));
            Ok(wait)
        })();
        let _ = input.reply.send(result);
    }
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
        prepare_approval: bool,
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
                    prepare_approval,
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

    pub(in crate::runtime::panes) async fn mixed_approval_source_fresh(
        &self,
        scope: &Arc<super::super::graph_delivery::remote_pair::RemoteApprovalWrite>,
        prepared: &PreparedApprovalSource,
        deadline: Instant,
    ) -> Result<PinnedActor> {
        let mixed = scope
            .mixed_scope()
            .filter(|scope| scope.local_is_source())
            .ok_or(Error::Conflict)?;
        let selection = mixed
            .local
            .graph_selection()
            .ok_or(Error::Conflict)?
            .clone();
        let cause = mixed.local_cause.ok_or(Error::Conflict)?;
        if cause != sodashitsu_domain::graph_links::trigger::Cause::Approval(prepared.round) {
            return Err(Error::Conflict);
        }
        let (target, proof) = self
            .agents
            .bind_graph_delivery_proof(
                selection,
                mixed.local_actor.agent_id,
                Some(prepared.kind),
                Some(cause),
                deadline,
            )
            .map_err(super::agent_keys::observation_error)?;
        let observed = self
            .graph_observe_for_remote(target.clone(), deadline)
            .await?;
        let actor = observed
            .agent()
            .filter(|actor| {
                actor.id() == mixed.local_actor.agent_id
                    && actor.kind() == prepared.kind
                    && actor.evidence() == sodashitsu_agent_observation::Evidence::ScreenBlocked
            })
            .ok_or(Error::Conflict)?;
        let binding = self
            .graph_delivery_binding_scope(target)
            .await
            .map_err(super::agent_keys::observation_error)?;
        let (kind, fresh, _gate, revision) = binding
            .run()
            .graph_delivery_take(proof, mixed.local_actor.agent_id)
            .await
            .ok_or(Error::Busy)?;
        if kind != actor.kind()
            || !prepared.matches_fresh(
                &fresh,
                kind,
                revision,
                binding.run().manual_input_generation(),
                prepared.round,
            )
            || scope.with_current(|| ()).is_none()
        {
            return Err(Error::Conflict);
        }
        Ok(fresh)
    }

    pub(in crate::runtime::panes) async fn mixed_approval_recipient_fresh(
        &self,
        scope: &Arc<super::super::graph_delivery::remote_pair::RemoteApprovalWrite>,
        original: &PinnedActor,
        kind: sodashitsu_agent_observation::Kind,
        deadline: Instant,
    ) -> Result<PinnedActor> {
        let mixed = scope
            .mixed_scope()
            .filter(|scope| !scope.local_is_source())
            .ok_or(Error::Conflict)?;
        let selection = mixed
            .local
            .graph_selection()
            .ok_or(Error::Conflict)?
            .clone();
        let (target, proof) = self
            .agents
            .bind_graph_delivery_proof(
                selection,
                mixed.local_actor.agent_id,
                Some(kind),
                None,
                deadline,
            )
            .map_err(super::agent_keys::observation_error)?;
        let observed = self
            .graph_observe_for_remote(target.clone(), deadline)
            .await?;
        let actor = observed
            .agent()
            .filter(|actor| actor.id() == mixed.local_actor.agent_id && actor.kind() == kind)
            .ok_or(Error::Conflict)?;
        let binding = self
            .graph_delivery_binding_scope(target)
            .await
            .map_err(super::agent_keys::observation_error)?;
        let (actual_kind, mut fresh, _gate, _) = binding
            .run()
            .graph_delivery_take(proof, mixed.local_actor.agent_id)
            .await
            .ok_or(Error::Busy)?;
        if actual_kind != actor.kind()
            || !fresh.image.same_image(&original.image)
            || !fresh.current()
            || scope.with_current(|| ()).is_none()
        {
            return Err(Error::Conflict);
        }
        let confirmed = self
            .agents
            .confirm_images([fresh.image.clone(), fresh.image.clone()], deadline)
            .await
            .ok_or(Error::Conflict)?;
        fresh.expires = fresh
            .expires
            .min(confirmed + sodashitsu_pty::INPUT_PROOF_FRESHNESS);
        if Instant::now() >= fresh.expires {
            return Err(Error::Conflict);
        }
        Ok(fresh)
    }

    /// A decision gets a fresh pin on the original selection; the old Tail
    /// deadline is not extended and its evidence cannot be silently replaced.
    pub(in crate::runtime) async fn graph_remote_approval_source_fresh(
        &self,
        original: &Arc<RemoteSourceAuthority>,
        prepared: &PreparedApprovalSource,
        deadline: Instant,
    ) -> Result<(Arc<RemoteSourceAuthority>, PinnedActor)> {
        use sodashitsu_domain::graph_links::trigger::Cause;
        let sodashitsu_protocol::graph_agent::Cause::Blocked(round) = original.cause else {
            return Err(Error::Conflict);
        };
        if round != prepared.round
            || deadline <= Instant::now()
            || !original.actor.current()
            || !original.selection.current()
        {
            return Err(Error::Conflict);
        }
        let scope = Arc::new(RemoteSourceAuthority {
            _lease: original._lease.clone(),
            binding: original.binding.clone(),
            grant: original.grant.clone(),
            actor: original.actor.clone(),
            selection: original.selection.clone(),
            agent_id: original.agent_id,
            cause: original.cause,
            lane: original.lane.clone(),
            deadline,
        });
        let (target, proof) = self
            .agents
            .bind_graph_delivery_proof(
                scope.selection.clone(),
                scope.agent_id,
                Some(prepared.kind),
                Some(Cause::Approval(round)),
                deadline,
            )
            .map_err(super::agent_keys::observation_error)?;
        let observed = self.graph_observe_for_remote(target, deadline).await?;
        let observed = observed
            .agent()
            .filter(|agent| {
                agent.id() == scope.agent_id
                    && agent.kind() == prepared.kind
                    && agent.evidence() == sodashitsu_agent_observation::Evidence::ScreenBlocked
            })
            .ok_or(Error::Conflict)?;
        let (kind, fresh, _gate, revision) = scope
            .binding
            .run()
            .graph_delivery_take(proof, scope.agent_id)
            .await
            .ok_or(Error::Busy)?;
        if kind != observed.kind()
            || !prepared.matches_fresh(
                &fresh,
                kind,
                revision,
                scope.binding.run().manual_input_generation(),
                round,
            )
            || scope.with_current(|| ()).is_none()
        {
            return Err(Error::Conflict);
        }
        Ok((scope, fresh))
    }

    async fn graph_remote_tail_once(
        &self,
        grant: ConnectionGrant,
        actor: WeakActor,
        _lease: Arc<ClientLease>,
        lane: Arc<Mutex<bool>>,
        run: Run,
        cause: sodashitsu_protocol::graph_agent::Cause,
        prepare_approval: bool,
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
                prepare_approval,
                kind: observed_actor.kind(),
                proof,
                reply,
            }))
            .map_err(|_| Error::Busy)?;
        let pending = receive.await.map_err(|_| Error::Closed)??;
        let lines = pending.await.map_err(|_| Error::Closed)??;
        let scope = if prepare_approval && lines.prepared.is_some() {
            Arc::new(RemoteSourceAuthority {
                _lease: scope._lease.clone(),
                binding: scope
                    .binding
                    .retain_graph_selection()
                    .map_err(super::agent_keys::observation_error)?,
                grant: scope.grant.clone(),
                actor: scope.actor.clone(),
                selection: scope.selection.clone(),
                agent_id: scope.agent_id,
                cause: scope.cause,
                lane: scope.lane.clone(),
                deadline: scope.deadline,
            })
        } else {
            scope
        };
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
                .request_remote_graph_tail(
                    input.scope,
                    input.prepare_approval,
                    input.lines,
                    input.kind,
                    input.proof,
                )
        })();
        let _ = input.reply.send(result);
    }
}
