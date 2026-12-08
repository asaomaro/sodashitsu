//! Current local observations and one decision state for each configured delivery link.
use super::graph_history::{Failure, History, Outcome};
use super::owner::ApprovalSource;
use crate::runtime::{agents::GraphObservation, lifecycle::RunSendGate};
use sodashitsu_agent_observation::{Evidence, Kind, State, limits};
use sodashitsu_domain::graph_links::{
    self, Endpoint,
    supervision::Group,
    trigger::{
        Actor, Candidate, Cause, Decision, Event, LinkIdentity, Reason, Source, Target,
        TargetState, Trigger, TriggerLink, WAIT_LIMIT,
    },
};
use sodashitsu_pty::{InputGate, InputWrite};
use std::{
    collections::{BTreeMap, HashSet},
    sync::{Arc, Weak},
    time::{Duration, Instant},
};
use uuid::Uuid;

mod authority;
pub(super) mod mixed_authority;
pub(super) mod remote_delegate;
pub(super) mod remote_lane;
pub(super) mod remote_pair;
mod supervision;
pub(in crate::runtime) use authority::{GraphEndpoint, GraphWrite, SupervisionWrite};

pub(super) const LIMIT_EVENT_CAPACITY: usize = 64;

#[derive(Clone)]
pub(in crate::runtime) struct LimitEvent {
    pub(in crate::runtime) link_id: Uuid,
    pub(in crate::runtime) limit: u16,
    pub(in crate::runtime) skip_connection: Option<Uuid>,
    pub(in crate::runtime) current: Arc<RunSendGate>,
}

const FRESHNESS: Duration = Duration::from_millis(limits::FRESH_MS);
const ASSUMED_BUSY: Duration = Duration::from_secs(5);
const APPROVAL_REPLY_TIME: Duration = Duration::from_secs(60);

#[derive(Default)]
pub(super) struct GraphDelivery {
    observed: BTreeMap<Endpoint, GraphObservation>,
    rules: BTreeMap<Uuid, RuleState>,
    edited_limits: BTreeMap<Uuid, LimitEvent>,
    by_endpoint: BTreeMap<Endpoint, Vec<Uuid>>,
    busy: BTreeMap<Endpoint, AssumedBusy>,
    unavailable: HashSet<Endpoint>,
    supervision: supervision::Supervision,
    deadline: Option<Instant>,
    pub(super) history: History,
}

struct RuleState {
    link: LinkIdentity,
    trigger: Trigger,
    ready: Option<QueuedDelivery>,
    waiting: Option<QueuedDelivery>,
    waits_when_busy: bool,
    gate: Arc<RunSendGate>,
    approval_reply: Option<ApprovalReplyState>,
}

#[derive(Clone)]
pub(super) struct ApprovalOffer {
    pub id: Uuid,
    pub scope: Arc<GraphWrite>,
    pub source: ApprovalSource,
    pub source_kind: Kind,
    pub recipient_kind: Kind,
}

pub(super) struct DeliveredApproval {
    pub offer: ApprovalOffer,
    pub expires: Instant,
    attempt: Option<Weak<InputGate>>,
}

impl DeliveredApproval {
    pub(super) fn has_attempt(&self, gate: &Arc<InputGate>) -> bool {
        self.attempt
            .as_ref()
            .and_then(Weak::upgrade)
            .is_some_and(|current| Arc::ptr_eq(&current, gate) && current.is_current())
    }
}

enum ApprovalReplyState {
    Local(DeliveredApproval),
    Remote(RemoteDeliveredApproval),
}
pub(super) struct LocalRemoteRecipient {
    pub original: crate::runtime::panes::PinnedActor,
    pub kind: Kind,
    pub relay: Option<
        tokio::sync::oneshot::Sender<super::hub::remote_approval_recipients::RemoteDecision>,
    >,
}
pub(super) struct RemoteDeliveredApproval {
    pub id: Uuid,
    pub candidate: Candidate,
    pub origin: Arc<remote_pair::RemoteApprovalOrigin>,
    pub live: Arc<RunSendGate>,
    pub expires: Instant,
    pub phase: RemoteApprovalPhase,
    pub local_recipient: Option<LocalRemoteRecipient>,
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum RemoteApprovalPhase {
    Activating,
    Active,
    Admitted,
}
impl Drop for RemoteDeliveredApproval {
    fn drop(&mut self) {
        self.live.close();
    }
}
impl ApprovalReplyState {
    fn expires(&self) -> Instant {
        match self {
            Self::Local(s) => s.expires,
            Self::Remote(s) => s.expires,
        }
    }
    fn id(&self) -> Uuid {
        match self {
            Self::Local(s) => s.offer.id,
            Self::Remote(s) => s.id,
        }
    }
    fn candidate(&self) -> Candidate {
        match self {
            Self::Local(s) => s.offer.scope.candidate(),
            Self::Remote(s) => s.candidate,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
struct QueuedDelivery {
    candidate: Candidate,
    until: Instant,
}

struct AssumedBusy {
    actor: Actor,
    started: Instant,
    until: Option<Instant>,
}

pub(super) struct Intent {
    pub candidate: Candidate,
    pub from_kind: Kind,
    pub to_kind: Kind,
    pub gate: Arc<RunSendGate>,
}

pub(super) struct SupervisionIntent {
    pub pane: Endpoint,
    pub actor: Actor,
    pub kind: Kind,
    pub group: Group,
    pub gate: Arc<RunSendGate>,
}

impl GraphDelivery {
    #[cfg(test)]
    pub(super) fn reconcile(
        &mut self,
        previous: Option<&graph_links::Document>,
        current: Option<&graph_links::Document>,
        terminals: &HashSet<Uuid>,
        now: Instant,
    ) {
        let active = terminals.iter().copied().map(Endpoint::Local).collect();
        self.reconcile_endpoints(previous, current, &active, now);
    }

    pub(super) fn reconcile_endpoints(
        &mut self,
        previous: Option<&graph_links::Document>,
        current: Option<&graph_links::Document>,
        active: &HashSet<Endpoint>,
        now: Instant,
    ) {
        let Some(current) = current else {
            self.history.invalidate_events();
            self.supervision.revoke();
            for event in self.edited_limits.values() {
                event.current.close();
            }
            for rule in self.rules.values() {
                rule.gate.close();
                if rule.ready.is_some() || rule.waiting.is_some() {
                    self.history
                        .record(rule.link.id, Outcome::skipped(Reason::Cancelled));
                }
            }
            *self = Self {
                history: std::mem::take(&mut self.history),
                ..Self::default()
            };
            return;
        };
        let local: HashSet<_> = active
            .iter()
            .filter_map(|endpoint| match endpoint {
                Endpoint::Local(id) => Some(*id),
                Endpoint::Remote { .. } => None,
            })
            .collect();
        let previous = previous.map(|doc| doc.settings_view(&local));
        let current = current.settings_view(&local);
        self.history.reconcile(current.link_ids());
        self.supervision
            .reconcile(current.supervision_groups(), now);
        let previous: BTreeMap<_, _> = previous
            .as_ref()
            .into_iter()
            .flat_map(graph_links::View::triggers)
            .map(|link| (link.identity().id, link))
            .collect();
        self.reconcile_edited_limits(&previous, &current);
        let mut rules = BTreeMap::new();
        let mut by_endpoint = BTreeMap::<Endpoint, Vec<Uuid>>::new();
        for link in current.triggers().filter(|link| link.delivery_configured()) {
            let identity = link.identity();
            let settings = link.settings(link.used_slots());
            let mut runtime = match self.rules.remove(&identity.id) {
                Some(existing)
                    if previous
                        .get(&identity.id)
                        .is_some_and(|previous| link.same_configuration(previous)) =>
                {
                    existing
                }
                previous => {
                    if let Some(previous) = previous {
                        previous.gate.close();
                        if previous.ready.is_some() || previous.waiting.is_some() {
                            self.history
                                .record(identity.id, Outcome::skipped(Reason::PolicyChanged));
                        }
                    }
                    RuleState {
                        link: identity,
                        trigger: Trigger::new(
                            settings,
                            now,
                            self.observed
                                .get(&identity.from)
                                .filter(|sample| fresh(sample, now))
                                .map(source),
                            self.observed
                                .get(&identity.to)
                                .filter(|sample| fresh(sample, now))
                                .and_then(|sample| {
                                    target(sample, self.busy.contains_key(&identity.to))
                                }),
                        ),
                        ready: None,
                        waiting: None,
                        waits_when_busy: link.waits_for_busy_destination(),
                        gate: Arc::default(),
                        approval_reply: None,
                    }
                }
            };
            let configured = runtime.trigger.configure(settings, now);
            if let Ok(decision) = configured {
                runtime.decide(decision, now, &mut self.history);
            }
            if !link.enables_delivery() && runtime.ready.take().is_some() {
                self.history
                    .record(identity.id, Outcome::skipped(Reason::LimitReached));
            }
            by_endpoint
                .entry(identity.from)
                .or_default()
                .push(identity.id);
            by_endpoint
                .entry(identity.to)
                .or_default()
                .push(identity.id);
            rules.insert(identity.id, runtime);
        }
        for retired in self.rules.values() {
            retired.gate.close();
            if retired.ready.is_some() || retired.waiting.is_some() {
                self.history
                    .record(retired.link.id, Outcome::skipped(Reason::PolicyChanged));
            }
        }
        self.rules = rules;
        self.by_endpoint = by_endpoint;
        self.unavailable.retain(|endpoint| {
            self.by_endpoint.contains_key(endpoint)
                || self.supervision.groups.contains_key(endpoint)
        });
        let newly_unavailable: Vec<_> = self
            .by_endpoint
            .keys()
            .copied()
            .filter(|endpoint| {
                matches!(endpoint, Endpoint::Remote { .. })
                    && !active.contains(endpoint)
                    && !self.unavailable.contains(endpoint)
            })
            .collect();
        for endpoint in newly_unavailable {
            self.remote_unavailable(endpoint, now);
        }
        self.observed.retain(|pane, _| {
            self.by_endpoint.contains_key(pane) || self.supervision.groups.contains_key(pane)
        });
        self.busy.retain(|pane, _| {
            self.by_endpoint.contains_key(pane) || self.supervision.groups.contains_key(pane)
        });
        self.update_deadline();
        self.advance(now);
    }

    fn reconcile_edited_limits(
        &mut self,
        previous: &BTreeMap<Uuid, TriggerLink<'_>>,
        current: &graph_links::View<'_>,
    ) {
        if self.edited_limits.is_empty() {
            return;
        }
        let current: BTreeMap<_, _> = current
            .triggers()
            .filter(TriggerLink::stopped_at_limit)
            .map(|link| (link.identity().id, link))
            .collect();
        self.edited_limits.retain(|id, event| {
            let unchanged = previous
                .get(id)
                .zip(current.get(id))
                .is_some_and(|(before, after)| {
                    if event.skip_connection.is_some() {
                        after.same_link_configuration(before)
                    } else {
                        after.same_configuration(before)
                    }
                });
            if !unchanged {
                event.current.close();
            }
            unchanged
        });
    }

    pub(super) fn register_edited_limit(
        &mut self,
        link_id: Uuid,
        limit: u16,
        skip_connection: Option<Uuid>,
    ) -> LimitEvent {
        let event = LimitEvent {
            link_id,
            limit,
            skip_connection,
            current: Arc::default(),
        };
        if let Some(previous) = self.edited_limits.insert(link_id, event.clone()) {
            previous.current.close();
        }
        event
    }

    pub(super) fn register_approval_reply(
        &mut self,
        intent: &Intent,
        offer: ApprovalOffer,
        now: Instant,
    ) {
        let Some(rule) = self
            .rules
            .get_mut(&intent.candidate.link.id)
            .filter(|rule| Arc::ptr_eq(&rule.gate, &intent.gate))
        else {
            return;
        };
        if !offer
            .scope
            .selection(GraphEndpoint::Source)
            .is_some_and(|source| source.owner_revision() == offer.source.revision)
            || offer.scope.with_current(|| ()).is_none()
            || offer.source.stamp.with_current(|| ()).is_none()
        {
            return;
        }
        rule.approval_reply = Some(ApprovalReplyState::Local(DeliveredApproval {
            offer,
            expires: now + APPROVAL_REPLY_TIME,
            attempt: None,
        }));
        self.update_deadline();
    }

    pub(super) fn approval_key_count(
        &self,
        id: Uuid,
        recipient: sodashitsu_protocol::pane_invocation::Target,
        now: Instant,
    ) -> usize {
        self.rules
            .values()
            .filter_map(|rule| rule.approval_reply.as_ref())
            .filter(|approval| {
                let candidate = approval.candidate();
                approval.id() == id
                    && now < approval.expires()
                    && candidate.link.to.local() == Some(recipient.pane_id)
                    && candidate.target.run_id == recipient.run_id
            })
            .count()
    }
    pub(super) fn has_approval_key(
        &self,
        id: Uuid,
        recipient: sodashitsu_protocol::pane_invocation::Target,
        now: Instant,
    ) -> bool {
        self.approval_key_count(id, recipient, now) != 0
    }

    pub(super) fn approval_reply(
        &self,
        id: Uuid,
        recipient: sodashitsu_protocol::pane_invocation::Target,
        now: Instant,
    ) -> Option<&DeliveredApproval> {
        let mut matching = self.rules.values().filter_map(|rule| {
            let approval = rule.approval_reply.as_ref()?;
            let candidate = approval.candidate();
            (approval.id() == id
                && now < approval.expires()
                && candidate.link.to.local() == Some(recipient.pane_id)
                && candidate.target.run_id == recipient.run_id)
                .then_some(approval)
        });
        let first = matching.next()?;
        if matching.next().is_some() {
            return None;
        }
        match first {
            ApprovalReplyState::Local(value) => Some(value),
            ApprovalReplyState::Remote(_) => None,
        }
    }

    pub(super) fn stop_remote_approvals(&mut self) {
        for rule in self.rules.values_mut() {
            if matches!(
                rule.approval_reply.as_ref(),
                Some(ApprovalReplyState::Remote(_))
            ) {
                rule.approval_reply = None;
            }
        }
        self.update_deadline();
    }
    pub(super) fn register_remote_approval(
        &mut self,
        intent: &Intent,
        id: Uuid,
        origin: Arc<remote_pair::RemoteApprovalOrigin>,
        live: Arc<RunSendGate>,
        local_recipient: Option<LocalRemoteRecipient>,
        now: Instant,
    ) -> bool {
        if id.is_nil()
            || now >= origin.expires
            || !self.approval_source_current(intent.candidate, now)
        {
            return false;
        }
        let Some(rule) = self
            .rules
            .get_mut(&intent.candidate.link.id)
            .filter(|rule| Arc::ptr_eq(&rule.gate, &intent.gate))
        else {
            return false;
        };
        if live.lock_open().is_none() {
            return false;
        }
        rule.approval_reply = Some(ApprovalReplyState::Remote(RemoteDeliveredApproval {
            id,
            candidate: intent.candidate,
            expires: origin.expires,
            origin,
            live,
            phase: RemoteApprovalPhase::Activating,
            local_recipient,
        }));
        self.update_deadline();
        true
    }
    pub(super) fn remote_approval_origin(
        &self,
        link: Uuid,
        id: Uuid,
        live: &Arc<RunSendGate>,
        now: Instant,
    ) -> Option<(Candidate, Arc<remote_pair::RemoteApprovalOrigin>)> {
        let ApprovalReplyState::Remote(offer) = self.rules.get(&link)?.approval_reply.as_ref()?
        else {
            return None;
        };
        if offer.id != id
            || !Arc::ptr_eq(&offer.live, live)
            || now >= offer.expires
            || live.lock_open().is_none()
        {
            return None;
        }
        Some((offer.candidate, offer.origin.clone()))
    }
    pub(super) fn local_remote_approval(
        &self,
        id: Uuid,
        target: sodashitsu_protocol::pane_invocation::Target,
        now: Instant,
    ) -> Option<(
        Uuid,
        Arc<RunSendGate>,
        crate::runtime::panes::PinnedActor,
        Kind,
        Instant,
    )> {
        let mut matches = self.rules.iter().filter_map(|(&link, rule)| {
            let ApprovalReplyState::Remote(offer) = rule.approval_reply.as_ref()? else {
                return None;
            };
            let local = offer.local_recipient.as_ref()?;
            (offer.id == id
                && offer.candidate.link.to.local() == Some(target.pane_id)
                && offer.candidate.target.run_id == target.run_id
                && now < offer.expires
                && offer.phase == RemoteApprovalPhase::Active
                && local.relay.is_some())
            .then(|| {
                (
                    link,
                    offer.live.clone(),
                    local.original.clone(),
                    local.kind,
                    offer.expires,
                )
            })
        });
        let first = matches.next()?;
        if matches.next().is_some() {
            None
        } else {
            Some(first)
        }
    }
    pub(super) fn admit_local_remote_approval(
        &mut self,
        link: Uuid,
        id: Uuid,
        live: &Arc<RunSendGate>,
        now: Instant,
    ) -> Option<tokio::sync::oneshot::Sender<super::hub::remote_approval_recipients::RemoteDecision>>
    {
        let _origin = self.admit_remote_approval(link, id, live, now)?;
        let ApprovalReplyState::Remote(offer) =
            self.rules.get_mut(&link)?.approval_reply.as_mut()?
        else {
            return None;
        };
        offer.local_recipient.as_mut()?.relay.take()
    }
    pub(super) fn activate_remote_approval(
        &mut self,
        link: Uuid,
        id: Uuid,
        live: &Arc<RunSendGate>,
        now: Instant,
    ) -> bool {
        let Some(ApprovalReplyState::Remote(offer)) = self
            .rules
            .get_mut(&link)
            .and_then(|rule| rule.approval_reply.as_mut())
        else {
            return false;
        };
        if offer.id != id
            || !Arc::ptr_eq(&offer.live, live)
            || now >= offer.expires
            || offer.phase != RemoteApprovalPhase::Activating
            || live.lock_open().is_none()
        {
            return false;
        }
        offer.phase = RemoteApprovalPhase::Active;
        true
    }
    pub(super) fn admit_remote_approval(
        &mut self,
        link: Uuid,
        id: Uuid,
        live: &Arc<RunSendGate>,
        now: Instant,
    ) -> Option<Arc<remote_pair::RemoteApprovalOrigin>> {
        let candidate = match self.rules.get(&link)?.approval_reply.as_ref()? {
            ApprovalReplyState::Remote(offer) => offer.candidate,
            _ => return None,
        };
        if !self.approval_source_current(candidate, now) {
            return None;
        }
        let ApprovalReplyState::Remote(offer) =
            self.rules.get_mut(&link)?.approval_reply.as_mut()?
        else {
            return None;
        };
        if offer.id != id
            || !Arc::ptr_eq(&offer.live, live)
            || now >= offer.expires
            || offer.phase != RemoteApprovalPhase::Active
            || live.lock_open().is_none()
        {
            return None;
        }
        offer.phase = RemoteApprovalPhase::Admitted;
        Some(offer.origin.clone())
    }
    pub(super) fn retire_remote_approval(&mut self, link: Uuid, id: Uuid, live: &Arc<RunSendGate>) {
        let Some(rule) = self.rules.get_mut(&link) else {
            return;
        };
        if matches!(rule.approval_reply.as_ref(), Some(ApprovalReplyState::Remote(offer)) if offer.id == id && Arc::ptr_eq(&offer.live, live))
        {
            rule.approval_reply = None;
            self.update_deadline();
        }
    }

    pub(super) fn consume_approval_reply(&mut self, link: Uuid) {
        if let Some(rule) = self.rules.get_mut(&link) {
            rule.approval_reply = None;
            self.update_deadline();
        }
    }

    pub(super) fn reserve_approval_attempt(
        &mut self,
        link: Uuid,
        request: Uuid,
        gate: &Arc<InputGate>,
    ) -> crate::runtime::Result<()> {
        use crate::runtime::Error;
        let approval = self
            .rules
            .get_mut(&link)
            .and_then(|rule| match rule.approval_reply.as_mut() {
                Some(ApprovalReplyState::Local(value)) => Some(value),
                _ => None,
            })
            .filter(|approval| approval.offer.id == request)
            .ok_or(Error::NotFound)?;
        if approval
            .attempt
            .as_ref()
            .and_then(Weak::upgrade)
            .is_some_and(|current| current.is_current())
        {
            return Err(Error::Busy);
        }
        approval.attempt = Some(Arc::downgrade(gate));
        Ok(())
    }
    #[cfg(test)]
    pub(super) fn approval_id_for_test(&self, link: Uuid) -> Option<Uuid> {
        Some(self.rules.get(&link)?.approval_reply.as_ref()?.id())
    }

    /// Apply a settled sample only while its original membership is current.
    pub(super) fn observe_settled(
        &mut self,
        owners: &HashSet<Uuid>,
        target: &crate::runtime::agents::Target,
        observation: Option<GraphObservation>,
        now: Instant,
    ) -> bool {
        let pane = target.request().pane_id();
        if !owners.contains(&pane) || target.check().is_err() {
            return false;
        }
        self.observe(pane, observation, now);
        true
    }

    pub(super) fn observe(
        &mut self,
        pane: Uuid,
        observation: Option<GraphObservation>,
        now: Instant,
    ) {
        self.observe_endpoint(Endpoint::Local(pane), observation, now);
    }
    pub(super) fn observe_endpoint(
        &mut self,
        pane: Endpoint,
        observation: Option<GraphObservation>,
        now: Instant,
    ) {
        self.advance(now);
        let supervised = self.supervision.groups.contains_key(&pane);
        if !self.by_endpoint.contains_key(&pane) && !supervised {
            return;
        }
        if let Some(observation) = observation.filter(|sample| fresh(sample, now)) {
            if self
                .observed
                .get(&pane)
                .is_some_and(|current| current.state.captured_at >= observation.state.captured_at)
            {
                return;
            }
            if self.busy.get(&pane).is_some_and(|busy| {
                busy.until.is_some()
                    && (busy.actor != actor(&observation)
                        || matches!(
                            observation.state.evidence.state(),
                            State::Working | State::Blocked
                        ))
            }) {
                self.busy.remove(&pane);
            }
            self.observed.insert(pane, observation);
            if self.unavailable.remove(&pane) {
                self.remote_baseline(pane, now);
            }
            self.feed(pane, Some(observation), now);
        } else if self.observed.remove(&pane).is_some() {
            self.feed(pane, None, now);
        }
        self.update_deadline();
    }

    pub(super) fn deadline(&self) -> Option<tokio::time::Instant> {
        self.deadline.map(Into::into)
    }

    pub(super) fn observation_owners(&self) -> HashSet<Uuid> {
        self.by_endpoint
            .keys()
            .filter_map(|endpoint| match endpoint {
                Endpoint::Local(id) => Some(*id),
                Endpoint::Remote { .. } => None,
            })
            .chain(
                self.supervision
                    .groups
                    .keys()
                    .filter_map(|endpoint| endpoint.local()),
            )
            .collect()
    }

    pub(super) fn samples_pane(&self, pane: Uuid) -> bool {
        self.by_endpoint.contains_key(&Endpoint::Local(pane))
            || self
                .supervision
                .groups
                .get(&Endpoint::Local(pane))
                .is_some_and(supervision::State::needs_observation)
    }

    pub(super) fn supervision_deadline(&self, now: Instant) -> Option<tokio::time::Instant> {
        self.supervision
            .groups
            .iter()
            .filter_map(|(&pane, state)| {
                let due = state.due.filter(|due| *due > now)?;
                (state.needs_observation() && self.ready_supervisor(pane, now).is_some())
                    .then_some(due.into())
            })
            .min()
    }

    fn ready_supervisor(&self, pane: Endpoint, now: Instant) -> Option<&GraphObservation> {
        self.observed.get(&pane).filter(|sample| {
            !self.busy.contains_key(&pane)
                && fresh(sample, now)
                && sample.state.evidence == Evidence::ScreenIdle
                && matches!(sample.kind, Kind::Claude | Kind::Codex)
        })
    }

    pub(super) fn take_supervision(&mut self, now: Instant) -> Option<SupervisionIntent> {
        self.advance(now);
        let (pane, observed) = self.supervision.groups.iter().find_map(|(&pane, state)| {
            if !state.needs_observation() || state.due.is_none_or(|due| due > now) {
                return None;
            }
            self.ready_supervisor(pane, now)
                .map(|sample| (pane, *sample))
        })?;
        let state = self.supervision.groups.get_mut(&pane)?;
        state.due = None;
        let intent = SupervisionIntent {
            pane,
            actor: actor(&observed),
            kind: observed.kind,
            group: state.group.clone(),
            gate: state.gate.clone(),
        };
        self.mark_busy(pane, intent.actor, now);
        Some(intent)
    }

    pub(super) fn supervised_kind(&self, pane: Endpoint, run: Uuid, now: Instant) -> Option<Kind> {
        self.observed
            .get(&pane)
            .filter(|sample| sample.state.run_id == run && fresh(sample, now))
            .map(|sample| sample.kind)
    }

    pub(super) fn settle_supervision(
        &mut self,
        intent: SupervisionIntent,
        receipt: Option<InputWrite>,
        text: &str,
        now: Instant,
    ) {
        let unwritten = matches!(
            receipt,
            None | Some(InputWrite::Unwritten | InputWrite::Written(0))
        );
        if let Some(state) = self.supervision.groups.get_mut(&intent.pane) {
            if let Some(receipt) = receipt {
                for (pane, link) in intent.group.members() {
                    if state.group.members().get(pane) != Some(link) {
                        continue;
                    }
                    let outcome = match receipt {
                        InputWrite::Unwritten | InputWrite::Written(0) => {
                            Outcome::failed(Failure::Unwritten)
                        }
                        InputWrite::Partial(_) => Outcome::failed(Failure::Partial),
                        InputWrite::Unknown => Outcome::failed(Failure::WriteUnknown),
                        InputWrite::Written(_) => Outcome::sent(text.to_owned()),
                    };
                    self.history.record(*link, outcome);
                }
            }
            if unwritten
                && state.due.is_none()
                && state
                    .group
                    .members()
                    .keys()
                    .eq(intent.group.members().keys())
            {
                state.due = Some(now + supervision::DEBOUNCE);
            }
        }
        if unwritten
            && self
                .busy
                .get(&intent.pane)
                .is_some_and(|busy| busy.actor == intent.actor)
        {
            let pane = intent.pane;
            self.busy.remove(&pane);
            self.feed(pane, self.observed.get(&pane).copied(), now);
        } else {
            self.settle_target(intent.pane, intent.actor, true, now);
        }
        self.update_deadline();
    }

    /// A's latest known blocked round must still match at reservation and
    /// again after persistence. This is a read of the existing observation,
    /// not a lease on the remote source's screen.
    pub(super) fn approval_source_current(&self, candidate: Candidate, now: Instant) -> bool {
        if !matches!(candidate.cause, Cause::Approval(_)) {
            return false;
        }
        let sample = self
            .observed
            .get(&candidate.link.from)
            .filter(|sample| fresh(sample, now));
        source_changed(candidate, sample).is_none()
    }

    pub(super) fn take_ready(&mut self, now: Instant) -> Option<Intent> {
        self.advance(now);
        let intent = self.rules.values_mut().find_map(|rule| {
            let ready = rule.ready?;
            let candidate = ready.candidate;
            let from = self.observed.get(&candidate.link.from);
            let to = self.observed.get(&candidate.link.to);
            let destination =
                to.and_then(|sample| target(sample, self.busy.contains_key(&candidate.link.to)));
            let reason = if now >= ready.until {
                Some(Reason::BusyTimeout)
            } else if let Some(reason) = source_changed(candidate, from) {
                Some(reason)
            } else {
                match destination {
                    None => Some(Reason::TargetAbsent),
                    Some(target) if target.actor != candidate.target => Some(Reason::TargetChanged),
                    _ => None,
                }
            };
            if let Some(reason) = reason {
                rule.ready = None;
                self.history.record(rule.link.id, Outcome::skipped(reason));
                return None;
            }
            if destination.is_none_or(|target| target.state != TargetState::Idle) {
                return None;
            }
            rule.ready = None;
            Some(Intent {
                candidate,
                from_kind: from?.kind,
                to_kind: to?.kind,
                gate: rule.gate.clone(),
            })
        })?;
        let pane = intent.candidate.link.to;
        self.mark_busy(pane, intent.candidate.target, now);
        Some(intent)
    }

    fn mark_busy(&mut self, pane: Endpoint, actor: Actor, now: Instant) {
        self.busy.insert(
            pane,
            AssumedBusy {
                actor,
                started: now,
                until: None,
            },
        );
        self.feed(pane, self.observed.get(&pane).copied(), now);
        self.update_deadline();
    }

    pub(super) fn settle(&mut self, candidate: Candidate, may_have_written: bool, now: Instant) {
        self.settle_target(candidate.link.to, candidate.target, may_have_written, now);
    }

    fn settle_target(
        &mut self,
        pane: Endpoint,
        actor: Actor,
        may_have_written: bool,
        now: Instant,
    ) {
        if let Some(busy) = self.busy.get_mut(&pane)
            && busy.actor == actor
        {
            let base = if may_have_written { now } else { busy.started };
            busy.until = Some(base + ASSUMED_BUSY);
            self.update_deadline();
            self.advance(now);
        }
    }

    pub(super) fn advance(&mut self, now: Instant) {
        if self.deadline.is_none_or(|deadline| now < deadline) {
            return;
        }
        let expired: Vec<_> = self
            .observed
            .iter()
            .filter(|(_, sample)| !fresh(sample, now))
            .map(|(pane, _)| *pane)
            .collect();
        for pane in expired {
            if matches!(pane, Endpoint::Remote { .. }) {
                self.remote_unavailable(pane, now);
            } else {
                self.observed.remove(&pane);
                self.feed(pane, None, now);
            }
        }
        let cooled: Vec<_> = self
            .busy
            .iter()
            .filter_map(|(pane, busy)| busy.until.filter(|until| now >= *until).map(|_| *pane))
            .collect();
        for pane in cooled {
            self.busy.remove(&pane);
            self.feed(pane, self.observed.get(&pane).copied(), now);
        }
        for runtime in self.rules.values_mut() {
            if runtime
                .approval_reply
                .as_ref()
                .is_some_and(|reply| now >= reply.expires())
            {
                runtime.approval_reply = None;
            }
            if runtime.ready.is_some_and(|ready| now >= ready.until) {
                runtime.ready = None;
                self.history
                    .record(runtime.link.id, Outcome::skipped(Reason::BusyTimeout));
            }
            let decision = runtime.trigger.observe(Event::Tick, now);
            runtime.decide(decision, now, &mut self.history);
        }
        self.update_deadline();
    }

    /// Invalidate in-flight authority and candidates touching a relocated pane,
    /// retaining trigger history and delivered-turn deduplication.
    pub(super) fn relocate(&mut self, pane: Uuid, now: Instant) {
        self.supervision.relocate(pane, now);
        let pane = Endpoint::Local(pane);
        self.observed.remove(&pane);
        self.busy.remove(&pane);
        if let Some(links) = self.by_endpoint.get(&pane) {
            for id in links {
                if let Some(rule) = self.rules.get_mut(id) {
                    rule.gate.close();
                    rule.gate = Arc::default();
                    rule.approval_reply = None;
                    rule.ready = None;
                    rule.waiting = None;
                    let event = if rule.link.from == pane {
                        Event::Source(None)
                    } else {
                        Event::Target(None)
                    };
                    let _ = rule.trigger.observe(event, now);
                }
            }
        }
        self.update_deadline();
    }

    pub(super) fn remote_unavailable(&mut self, pane: Endpoint, now: Instant) {
        if !self.unavailable.insert(pane) {
            return;
        }
        self.observed.remove(&pane);
        self.busy.remove(&pane);
        if let Some(links) = self.by_endpoint.get(&pane) {
            for id in links {
                if let Some(rule) = self.rules.get_mut(id) {
                    rule.gate.close();
                    rule.gate = Arc::default();
                    rule.approval_reply = None;
                    let ready = rule.ready.is_some();
                    let decision = rule.trigger.machine_unavailable();
                    if ready && decision.is_none() {
                        self.history
                            .record(*id, Outcome::skipped(Reason::MachineUnavailable));
                    }
                    rule.ready = None;
                    rule.waiting = None;
                    rule.decide(decision, now, &mut self.history);
                }
            }
        }
        self.update_deadline();
    }

    fn remote_baseline(&mut self, pane: Endpoint, now: Instant) {
        let Some(links) = self.by_endpoint.get(&pane) else {
            return;
        };
        for id in links {
            let Some(rule) = self.rules.get_mut(id) else {
                continue;
            };
            if self.unavailable.contains(&rule.link.from)
                || self.unavailable.contains(&rule.link.to)
            {
                continue;
            }
            let from = self
                .observed
                .get(&rule.link.from)
                .filter(|sample| fresh(sample, now))
                .map(source);
            let to = self
                .observed
                .get(&rule.link.to)
                .filter(|sample| fresh(sample, now))
                .and_then(|sample| target(sample, self.busy.contains_key(&rule.link.to)));
            let _ = rule.trigger.observe(Event::Source(from), now);
            let _ = rule.trigger.observe(Event::Target(to), now);
        }
    }

    fn feed(&mut self, pane: Endpoint, sample: Option<GraphObservation>, now: Instant) {
        let Some(links) = self.by_endpoint.get(&pane) else {
            return;
        };
        for link in links {
            let Some(runtime) = self.rules.get_mut(link) else {
                continue;
            };
            if self.unavailable.contains(&runtime.link.from)
                || self.unavailable.contains(&runtime.link.to)
            {
                continue;
            }
            // A sampler can miss a turn while the reply obtains fresh pins.
            if let Some(sample) = &sample
                && runtime.approval_reply.as_ref().is_some_and(|reply| {
                    let candidate = reply.candidate();
                    if candidate.link.from == pane {
                        source_changed(candidate, Some(sample)).is_some()
                    } else {
                        actor(sample) != candidate.target
                    }
                })
            {
                runtime.approval_reply = None;
            }
            let event = if runtime.link.from == pane {
                let state = sample.as_ref().map(source);
                if let Some(ready) = runtime.ready
                    && let Some(reason) = source_changed(ready.candidate, sample.as_ref())
                {
                    runtime.ready = None;
                    self.history.record(*link, Outcome::skipped(reason));
                }
                Event::Source(state)
            } else {
                let state = sample
                    .as_ref()
                    .and_then(|sample| target(sample, self.busy.contains_key(&pane)));
                if let Some(ready) = runtime.ready
                    && !state.is_some_and(|value| {
                        value.actor == ready.candidate.target
                            && (value.state == TargetState::Idle || runtime.waits_when_busy)
                    })
                {
                    runtime.ready = None;
                    let reason = match state {
                        None => Reason::TargetAbsent,
                        Some(value) if value.actor != ready.candidate.target => {
                            Reason::TargetChanged
                        }
                        Some(value) if value.state == TargetState::Blocked => Reason::TargetBlocked,
                        _ => Reason::TargetBusy,
                    };
                    self.history.record(*link, Outcome::skipped(reason));
                }
                Event::Target(state)
            };
            let decision = runtime.trigger.observe(event, now);
            runtime.decide(decision, now, &mut self.history);
        }
    }

    fn update_deadline(&mut self) {
        self.deadline = self
            .observed
            .values()
            .map(|sample| sample.state.captured_at + FRESHNESS)
            .chain(
                self.rules
                    .values()
                    .filter_map(|rule| rule.trigger.waiting_deadline()),
            )
            .chain(
                self.rules
                    .values()
                    .filter_map(|rule| rule.trigger.approval_deadline()),
            )
            .chain(self.busy.values().filter_map(|busy| busy.until))
            .chain(
                self.rules
                    .values()
                    .filter_map(|rule| rule.ready.map(|ready| ready.until)),
            )
            .chain(
                self.rules
                    .values()
                    .filter_map(|rule| rule.approval_reply.as_ref().map(|reply| reply.expires())),
            )
            .min();
    }
}

impl RuleState {
    fn decide(&mut self, decision: Option<Decision>, now: Instant, history: &mut History) {
        match decision {
            Some(Decision::Prepare(candidate)) => {
                let until = self
                    .waiting
                    .take()
                    .filter(|previous| previous.candidate == candidate)
                    .map_or(now + WAIT_LIMIT, |previous| previous.until);
                self.ready = (now < until).then_some(QueuedDelivery { candidate, until });
                if self.ready.is_none() {
                    history.record(self.link.id, Outcome::skipped(Reason::BusyTimeout));
                }
            }
            Some(Decision::Waiting(candidate)) => {
                self.waiting = self
                    .trigger
                    .waiting_deadline()
                    .map(|until| QueuedDelivery { candidate, until });
                self.ready = None;
                history.record(self.link.id, Outcome::Waiting);
            }
            Some(Decision::Skipped(reason)) => {
                self.waiting = None;
                self.ready = None;
                history.record(self.link.id, Outcome::skipped(reason));
            }
            None => {}
        }
    }
}

fn fresh(observation: &GraphObservation, now: Instant) -> bool {
    now.checked_duration_since(observation.state.captured_at)
        .is_some_and(|age| age < FRESHNESS)
}

fn actor(observation: &GraphObservation) -> Actor {
    Actor {
        run_id: observation.state.run_id,
        agent_id: observation.state.agent_id,
    }
}

fn source(observation: &GraphObservation) -> Source {
    Source {
        actor: actor(observation),
        completed: observation.state.completed,
        approval: observation.state.approval_round,
    }
}

fn source_changed(candidate: Candidate, sample: Option<&GraphObservation>) -> Option<Reason> {
    let Some(current) = sample.filter(|sample| actor(sample) == candidate.source) else {
        return Some(Reason::SourceChanged);
    };
    match candidate.cause {
        Cause::Completed(completed) => {
            (current.state.completed != completed).then_some(Reason::SourceChanged)
        }
        Cause::Approval(round) => (current.state.evidence != Evidence::ScreenBlocked
            || current.state.approval_round != Some(round))
        .then_some(Reason::ApprovalResolved),
    }
}

fn target(observation: &GraphObservation, busy: bool) -> Option<Target> {
    if !matches!(observation.kind, Kind::Claude | Kind::Codex) {
        return None;
    }
    let mut state = match observation.state.evidence.state() {
        State::Unknown => TargetState::Unknown,
        State::Working => TargetState::Working,
        State::Idle => TargetState::Idle,
        State::Blocked => TargetState::Blocked,
    };
    if busy {
        state = TargetState::Working;
    }
    Some(Target {
        actor: actor(observation),
        state,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use sodashitsu_agent_observation::{Evidence, GraphState};

    fn id(value: u128) -> Uuid {
        Uuid::from_u128(value)
    }

    fn sample(agent: u128, at: Instant, evidence: Evidence, completed: u64) -> GraphObservation {
        GraphObservation {
            state: GraphState {
                run_id: id(100 + agent),
                agent_id: id(agent),
                evidence,
                completed,
                approval_round: None,
                captured_at: at,
            },
            kind: Kind::Codex,
        }
    }

    fn document() -> (graph_links::Document, HashSet<Uuid>, Uuid) {
        document_with_rule(json!({
            "kind": "trigger", "on": "done", "prompt": "continue",
            "output_lines": null, "when_busy": "wait",
        }))
    }

    fn document_with_rule(rule: serde_json::Value) -> (graph_links::Document, HashSet<Uuid>, Uuid) {
        let terminals: HashSet<_> = [id(1), id(2)].into();
        let patch = serde_json::from_value(json!({
            "base_revision": 0,
            "operations": [{
                "op": "add", "from": id(1), "to": id(2), "limit": 5,
                "rule": rule,
            }]
        }))
        .unwrap();
        let (document, _) = graph_links::Document::default()
            .apply(patch, &terminals)
            .unwrap();
        let link = document
            .view(&terminals)
            .triggers()
            .next()
            .unwrap()
            .identity()
            .id;
        (document, terminals, link)
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn stale_settled_sample_cannot_clear_new_membership_observation() {
        use crate::runtime::{http::AgentHttpFixture, panes::Operation};
        use sodashitsu_protocol::local_tui::{
            ArrangementScreen, DisplayedRun, TabManagementFocus, TransferDestination,
            TransferReply, TransferRequest, TransferResult,
        };
        let f = AgentHttpFixture::new().await;
        let shared = &f.server.shared;
        let secret = f.secret();
        let lease = shared
            .clients
            .register(&shared.auth, secret.clone())
            .unwrap();
        let grant = lease.grant(&shared.auth).unwrap();
        let created = shared
            .panes
            .call(
                secret.clone(),
                Operation::Edit(sodashitsu_domain::Edit::AddWorkspace {
                    cwd: f.root.to_str().unwrap().into(),
                    shell: "/bin/cat".into(),
                }),
            )
            .await
            .unwrap();
        let destination: Uuid = serde_json::from_value(created["workspace_id"].clone()).unwrap();
        let peer: Uuid = serde_json::from_value(created["pane_id"].clone()).unwrap();
        let document = shared.panes.source().current().unwrap();
        let ws = document
            .snapshot()
            .workspaces
            .iter()
            .find(|w| w.id == f.workspace)
            .unwrap();
        let tab = &ws.tabs[0];
        let old_request = sodashitsu_agent_observation::Request::new(ws.id, f.pane, f.run).unwrap();
        let old_target = shared
            .agents
            .bind(shared.agents.caller(secret.clone()).unwrap(), old_request)
            .unwrap();
        let screen = ArrangementScreen {
            workspace_id: ws.id,
            tab_id: tab.id,
            selected_pane_id: f.pane,
            layout_digest: sodashitsu_domain::terminal_layout_digest(
                &tab.layout,
                tab.zoomed_pane_id,
                [f.pane],
            )
            .unwrap(),
            visible_runs: vec![DisplayedRun {
                pane_id: f.pane,
                run_id: f.run,
            }],
            input: Some(DisplayedRun {
                pane_id: f.pane,
                run_id: f.run,
            }),
            saved_focus: document
                .snapshot()
                .focus
                .as_ref()
                .map(|focus| TabManagementFocus {
                    workspace_id: focus.workspace_id,
                    tab_id: focus.tab_id,
                    pane_id: focus.pane_id,
                }),
        };
        let call = async |request| {
            shared
                .panes
                .call(
                    secret.clone(),
                    Operation::TransferTerminalPane(request, grant.clone()),
                )
                .await
                .unwrap()
        };
        let begun: TransferReply =
            serde_json::from_value(call(TransferRequest::Begin { screen }).await).unwrap();
        let TransferReply::Ok {
            result: TransferResult::Begun {
                source, targets, ..
            },
        } = begun
        else {
            panic!("{begun:?}")
        };
        let choice = targets
            .iter()
            .find(|t| t.workspace_id == destination)
            .unwrap()
            .choices
            .iter()
            .find(|c| matches!(c.destination, TransferDestination::NewTab { .. }))
            .unwrap();
        let prepared: TransferReply = serde_json::from_value(
            call(TransferRequest::Prepare {
                source,
                destination: choice.destination.clone(),
                choice_digest: choice.digest,
            })
            .await,
        )
        .unwrap();
        let TransferReply::Ok {
            result: TransferResult::Prepared { plan },
        } = prepared
        else {
            panic!("{prepared:?}")
        };
        let applied: TransferReply =
            serde_json::from_value(call(TransferRequest::Apply { plan }).await).unwrap();
        assert!(
            matches!(
                applied,
                TransferReply::Ok {
                    result: TransferResult::Applied { .. }
                }
            ),
            "{applied:?}"
        );
        let new_request =
            sodashitsu_agent_observation::Request::new(destination, f.pane, f.run).unwrap();
        let new_target = shared
            .agents
            .bind(shared.agents.caller(secret.clone()).unwrap(), new_request)
            .unwrap();
        assert!(old_target.check().is_err());
        assert!(new_target.check().is_ok());
        let terminals = HashSet::from([f.pane, peer]);
        let patch = serde_json::from_value(json!({"base_revision":0,"operations":[{"op":"add", "from":f.pane, "to":peer, "limit":5,
            "rule":{"kind":"trigger","on":"done","prompt":"continue","output_lines":null,"when_busy":"wait"}}]})).unwrap();
        let (document, _) = graph_links::Document::default()
            .apply(patch, &terminals)
            .unwrap();
        let now = Instant::now();
        let mut delivery = GraphDelivery::default();
        delivery.reconcile(None, Some(&document), &terminals, now);
        let owners = HashSet::from([f.pane]);
        let observation = sample(1001, now, Evidence::ScreenIdle, 4);
        assert!(delivery.observe_settled(&owners, &new_target, Some(observation), now));
        assert_eq!(
            delivery
                .observed
                .get(&Endpoint::Local(f.pane))
                .unwrap()
                .state
                .agent_id,
            id(1001)
        );
        assert!(!delivery.observe_settled(&owners, &old_target, None, now));
        assert_eq!(
            delivery
                .observed
                .get(&Endpoint::Local(f.pane))
                .unwrap()
                .state
                .agent_id,
            id(1001)
        );
        drop(lease);
        f.finish().await;
    }

    #[test]
    fn relocating_endpoint_cancels_waiting_and_preserves_completed_baseline() {
        let now = Instant::now();
        let at = |ms| now + Duration::from_millis(ms);
        let (document, terminals, link) = document();
        let mut graph = GraphDelivery::default();
        graph.reconcile(None, Some(&document), &terminals, now);
        graph.observe(
            id(2),
            Some(sample(22, at(0), Evidence::ScreenWorking, 0)),
            at(0),
        );
        graph.observe(
            id(1),
            Some(sample(11, at(0), Evidence::ScreenIdle, 0)),
            at(0),
        );
        graph.observe(
            id(1),
            Some(sample(11, at(1), Evidence::ScreenIdle, 1)),
            at(1),
        );
        assert!(graph.rules[&link].waiting.is_some());
        let old_gate = graph.rules[&link].gate.clone();
        graph.relocate(id(1), at(2));
        assert!(old_gate.while_open(|| ()).is_none());
        assert!(graph.rules[&link].gate.while_open(|| ()).is_some());
        assert!(graph.rules[&link].waiting.is_none());
        assert!(graph.rules[&link].trigger.waiting_deadline().is_none());
        graph.observe(
            id(1),
            Some(sample(11, at(3), Evidence::ScreenIdle, 1)),
            at(3),
        );
        graph.observe(
            id(2),
            Some(sample(22, at(4), Evidence::ScreenIdle, 0)),
            at(4),
        );
        assert!(graph.take_ready(at(4)).is_none());
        graph.observe(
            id(1),
            Some(sample(11, at(5), Evidence::ScreenIdle, 2)),
            at(5),
        );
        assert!(graph.take_ready(at(5)).is_some());
    }

    #[test]
    fn supervision_observes_only_pending_destinations_and_never_rearms_a_restored_group() {
        let start = Instant::now();
        let (first, second, supervisor) = (id(1), id(2), id(3));
        let terminals = HashSet::from([first, second, supervisor]);
        let supervise = |from| {
            json!({
                "op":"add","from":from,"to":supervisor,"limit":5,"rule":{"kind":"supervise"},
            })
        };
        let change = |doc: &graph_links::Document, revision, operations: Vec<_>| {
            doc.apply(
                serde_json::from_value(json!({"base_revision":revision,"operations":operations}))
                    .unwrap(),
                &terminals,
            )
            .unwrap()
            .0
        };
        let empty = graph_links::Document::default();
        let initial = change(&empty, 0, vec![supervise(first)]);
        let mut graph = GraphDelivery::default();
        graph.reconcile(None, Some(&initial), &terminals, start);
        assert_eq!(graph.observation_owners(), HashSet::from([supervisor]));
        assert!(!graph.samples_pane(supervisor));
        assert!(
            graph.supervision.groups[&Endpoint::Local(supervisor)]
                .due
                .is_none()
        );

        let added = change(&initial, 1, vec![supervise(second)]);
        let at = start + Duration::from_millis(500);
        graph.reconcile(Some(&initial), Some(&added), &terminals, at);
        let due = at + supervision::DEBOUNCE;
        let gate = graph.supervision.groups[&Endpoint::Local(supervisor)]
            .gate
            .clone();
        assert_eq!(
            graph.supervision.groups[&Endpoint::Local(supervisor)].due,
            Some(due)
        );
        assert!(graph.samples_pane(supervisor));
        assert!(!graph.samples_pane(first) && !graph.samples_pane(second));
        graph.observe(
            supervisor,
            Some(sample(40, at, Evidence::ScreenWorking, 0)),
            at,
        );
        graph.observe(
            supervisor,
            Some(sample(41, due, Evidence::ScreenIdle, 0)),
            due,
        );
        assert_eq!(
            graph.observed[&Endpoint::Local(supervisor)].state.agent_id,
            id(41)
        );
        assert_eq!(
            graph.supervision.groups[&Endpoint::Local(supervisor)].due,
            Some(due)
        );

        let paused = change(&added, 2, vec![json!({"op":"pause_all","paused":true})]);
        graph.reconcile(Some(&added), Some(&paused), &terminals, due);
        assert!(gate.lock_open().is_none());
        assert!(!graph.samples_pane(supervisor));
        assert_eq!(
            graph.supervision.groups[&Endpoint::Local(supervisor)].due,
            Some(due)
        );
        let resumed = change(&paused, 3, vec![json!({"op":"pause_all","paused":false})]);
        graph.reconcile(Some(&paused), Some(&resumed), &terminals, due);
        assert!(graph.samples_pane(supervisor));
        assert_eq!(
            graph.supervision.groups[&Endpoint::Local(supervisor)].due,
            Some(due)
        );
        let gate = graph.supervision.groups[&Endpoint::Local(supervisor)]
            .gate
            .clone();

        let link = resumed.view(&terminals).supervision_groups()[&Endpoint::Local(supervisor)]
            .members()[&Endpoint::Local(first)];
        let replacement = change(
            &resumed,
            4,
            vec![json!({"op":"remove","id":link}), supervise(first)],
        );
        graph.reconcile(Some(&resumed), Some(&replacement), &terminals, due);
        assert!(gate.lock_open().is_none());
        assert_eq!(
            graph.supervision.groups[&Endpoint::Local(supervisor)].due,
            Some(due)
        );
        let gate = graph.supervision.groups[&Endpoint::Local(supervisor)]
            .gate
            .clone();

        graph.reconcile(
            Some(&replacement),
            Some(&replacement),
            &HashSet::from([supervisor]),
            due,
        );
        assert!(gate.lock_open().is_none());
        assert!(!graph.samples_pane(supervisor));
        assert!(graph.observation_owners().is_empty());

        graph.reconcile(Some(&replacement), None, &terminals, due);
        graph.reconcile(None, Some(&replacement), &terminals, due);
        assert!(!graph.samples_pane(supervisor));
        assert!(graph.observed.is_empty());
    }

    #[test]
    fn supervision_selects_later_ready_groups_and_retries_only_known_zero() {
        let start = Instant::now();
        let due = start + supervision::DEBOUNCE;
        let terminals: HashSet<_> = (1..=8).map(id).collect();
        let empty = graph_links::Document::default();
        let ops: Vec<_> = [(1, 3), (2, 4), (5, 6), (7, 8)]
            .into_iter()
            .map(|(from, to)| {
                json!({
                    "op":"add","from":id(from),"to":id(to),"limit":10,"rule":{"kind":"supervise"},
                })
            })
            .collect();
        let (document, _) = empty
            .apply(
                serde_json::from_value(json!({"base_revision":0,"operations":ops})).unwrap(),
                &terminals,
            )
            .unwrap();
        let paused_link = document.view(&terminals).supervision_groups()[&Endpoint::Local(id(4))]
            .members()[&Endpoint::Local(id(2))];
        let (document, _) = document.apply(serde_json::from_value(json!({
            "base_revision":1,"operations":[{"op":"pause_link","id":paused_link,"paused":true}],
        })).unwrap(), &terminals).unwrap();
        let mut graph = GraphDelivery::default();
        graph.reconcile(None, Some(&empty), &terminals, start);
        graph.reconcile(Some(&empty), Some(&document), &terminals, start);
        for (number, evidence) in [
            (3, Evidence::ScreenWorking),
            (4, Evidence::ScreenIdle),
            (6, Evidence::ScreenIdle),
            (8, Evidence::ScreenIdle),
        ] {
            graph.observe(id(number), Some(sample(number, start, evidence, 0)), start);
        }
        assert_eq!(graph.supervision_deadline(start), Some(due.into()));
        assert!(
            graph
                .take_supervision(due - Duration::from_millis(1))
                .is_none()
        );
        let first = graph.take_supervision(due).unwrap();
        assert_eq!(first.pane, Endpoint::Local(id(6)));
        graph.settle_supervision(first, Some(InputWrite::Unwritten), "", due);
        assert_eq!(
            graph.supervision.groups[&Endpoint::Local(id(6))].due,
            Some(due + supervision::DEBOUNCE)
        );

        let second = graph.take_supervision(due).unwrap();
        assert_eq!(second.pane, Endpoint::Local(id(8)));
        graph.settle_supervision(second, Some(InputWrite::Unknown), "", due);
        assert!(
            graph.supervision.groups[&Endpoint::Local(id(8))]
                .due
                .is_none()
        );
        assert!(graph.take_supervision(due).is_none());
        assert_eq!(
            graph
                .take_supervision(due + supervision::DEBOUNCE)
                .unwrap()
                .pane,
            Endpoint::Local(id(6))
        );
        assert!(!graph.samples_pane(id(8)));
    }

    #[test]
    fn remote_supervision_keeps_offline_group_and_retries_only_proven_unwritten() {
        let now = Instant::now();
        let due = now + supervision::DEBOUNCE;
        let supervisor = Endpoint::Remote {
            machine_id: id(70),
            pane_id: id(71),
        };
        let member = Endpoint::Remote {
            machine_id: id(70),
            pane_id: id(72),
        };
        let terminals = HashSet::from([id(1)]);
        let live = HashSet::from([supervisor, member]);
        let patch = |rev, operations| {
            serde_json::from_value(json!({"base_revision":rev,"operations":operations})).unwrap()
        };
        let (nodes, _) = graph_links::Document::default()
            .apply_for_graph(
                patch(
                    0,
                    vec![
                        json!({"op":"add_node","key":supervisor,"x":0,"y":0}),
                        json!({"op":"add_node","key":member,"x":0,"y":0}),
                    ],
                ),
                &terminals,
                &terminals,
                &live,
            )
            .unwrap();
        let (one, _) = nodes.apply_for_graph(patch(1, vec![
            json!({"op":"add","from":id(1),"to":supervisor,"limit":10,"rule":{"kind":"supervise"}})]), &terminals, &terminals, &live).unwrap();
        let (two, _) = one.apply_for_graph(patch(2, vec![
            json!({"op":"add","from":member,"to":supervisor,"limit":10,"rule":{"kind":"supervise"}})]), &terminals, &terminals, &live).unwrap();
        let local_active = HashSet::from([Endpoint::Local(id(1))]);
        let mut graph = GraphDelivery::default();
        graph.reconcile_endpoints(None, Some(&one), &local_active, now);
        assert!(graph.supervision.groups[&supervisor].due.is_none());
        graph.reconcile_endpoints(Some(&one), Some(&two), &local_active, now);
        assert_eq!(graph.supervision.groups[&supervisor].due, Some(due));
        assert!(graph.take_supervision(due).is_none());
        graph.observe_endpoint(
            supervisor,
            Some(sample(9, due, Evidence::ScreenIdle, 0)),
            due,
        );
        let intent = graph.take_supervision(due).unwrap();
        assert_eq!(intent.pane, supervisor);
        assert_eq!(intent.group.members().len(), 2);
        graph.settle_supervision(intent, Some(InputWrite::Unknown), "", due);
        graph.remote_unavailable(supervisor, due);
        graph.reconcile_endpoints(Some(&two), Some(&two), &local_active, due);
        graph.observe_endpoint(
            supervisor,
            Some(sample(
                10,
                due + Duration::from_millis(1),
                Evidence::ScreenIdle,
                0,
            )),
            due + Duration::from_millis(1),
        );
        assert!(graph.supervision.groups[&supervisor].due.is_none());
        assert!(
            graph
                .take_supervision(due + supervision::DEBOUNCE)
                .is_none()
        );
    }

    #[test]
    fn graph_approval_deadline_and_ready_state_follow_the_current_round() {
        for rule in [
            json!({ "kind": "approval", "mode": "notify", "output_lines": 2 }),
            json!({
                "kind": "trigger", "on": "blocked", "prompt": "review",
                "output_lines": null, "when_busy": "wait",
            }),
        ] {
            let (document, terminals, link) = document_with_rule(rule);
            let start = Instant::now();
            let at = |ms| start + Duration::from_millis(ms);
            let mut graph = GraphDelivery::default();
            graph.reconcile(None, Some(&document), &terminals, start);
            graph.observe(
                id(2),
                Some(sample(22, start, Evidence::ScreenIdle, 0)),
                start,
            );
            let observe_source = |graph: &mut GraphDelivery, ms, round: Option<u64>| {
                let evidence = if round.is_some() {
                    Evidence::ScreenBlocked
                } else {
                    Evidence::ScreenIdle
                };
                let mut observation = sample(11, at(ms), evidence, 0);
                observation.state.approval_round = round;
                graph.observe(id(1), Some(observation), at(ms));
            };
            observe_source(&mut graph, 0, Some(1_u64));
            assert!(graph.take_ready(at(1000)).is_none());
            assert!(graph.history.outcomes(link).is_empty());

            observe_source(&mut graph, 1010, None);
            observe_source(&mut graph, 1011, Some(2));
            assert_eq!(graph.deadline(), Some(at(2011).into()));
            assert!(graph.take_ready(at(2010)).is_none());
            graph.advance(at(2011));
            assert_eq!(
                graph.rules[&link].ready.unwrap().candidate.cause,
                Cause::Approval(2)
            );
            observe_source(&mut graph, 2012, None);
            assert!(graph.take_ready(at(2012)).is_none());
            assert_eq!(
                graph.history.outcomes(link),
                [&Outcome::skipped(Reason::ApprovalResolved)]
            );

            observe_source(&mut graph, 2013, Some(3));
            let intent = graph.take_ready(at(3013)).unwrap();
            assert_eq!(intent.candidate.cause, Cause::Approval(3));
            observe_source(&mut graph, 3014, Some(3));
            assert!(graph.take_ready(at(4014)).is_none());
        }
    }

    #[test]
    fn baseline_and_duplicate_completion_do_not_prepare_another_send() {
        let (document, terminals, link) = document();
        let start = Instant::now();
        let at = |ms| start + Duration::from_millis(ms);
        let mut graph = GraphDelivery::default();
        graph.reconcile(None, Some(&document), &terminals, start);
        graph.observe(
            id(2),
            Some(sample(22, start, Evidence::ScreenIdle, 0)),
            start,
        );
        graph.observe(
            id(1),
            Some(sample(11, start, Evidence::ScreenIdle, 3)),
            start,
        );
        assert_eq!(graph.rules[&link].ready, None);
        graph.observe(
            id(1),
            Some(sample(11, at(1), Evidence::ScreenIdle, 4)),
            at(1),
        );
        let ready = graph.rules.get_mut(&link).unwrap().ready.take().unwrap();
        assert_eq!(ready.candidate.cause, Cause::Completed(4));
        assert_eq!(ready.candidate.target.agent_id, id(22));
        graph.observe(
            id(1),
            Some(sample(11, at(1), Evidence::ScreenIdle, 4)),
            at(2),
        );
        graph.observe(
            id(1),
            Some(sample(11, at(3), Evidence::ScreenIdle, 4)),
            at(3),
        );
        assert_eq!(graph.rules[&link].ready, None);

        graph.observe(
            id(1),
            Some(sample(12, at(4), Evidence::ScreenIdle, 20)),
            at(4),
        );
        assert_eq!(graph.rules[&link].ready, None);
        graph.observe(
            id(1),
            Some(sample(12, at(5), Evidence::ScreenIdle, 21)),
            at(5),
        );
        assert_eq!(
            graph.rules[&link].ready.unwrap().candidate.cause,
            Cause::Completed(21)
        );
        graph.advance(at(5000));
        assert_eq!(graph.rules[&link].ready, None);
    }

    #[test]
    fn graph_history_records_waiter_cancellation_once_on_uncertain_settings() {
        let (document, terminals, link) = document();
        let start = Instant::now();
        let completed = start + Duration::from_millis(1);
        let mut graph = GraphDelivery::default();
        graph.reconcile(None, Some(&document), &terminals, start);
        graph.observe(
            id(2),
            Some(sample(22, start, Evidence::ScreenWorking, 0)),
            start,
        );
        graph.observe(
            id(1),
            Some(sample(11, start, Evidence::ScreenIdle, 3)),
            start,
        );
        graph.observe(
            id(1),
            Some(sample(11, completed, Evidence::ScreenIdle, 4)),
            completed,
        );
        assert_eq!(graph.history.outcomes(link), [&Outcome::Waiting]);
        graph.reconcile(Some(&document), None, &terminals, completed);
        graph.reconcile(None, None, &terminals, completed);
        graph.reconcile(None, Some(&document), &terminals, completed);
        assert_eq!(
            graph.history.outcomes(link),
            [&Outcome::Waiting, &Outcome::skipped(Reason::Cancelled)]
        );
        assert!(graph.take_ready(completed).is_none());
    }

    #[test]
    fn waiting_delivery_is_for_the_same_actor_and_reenable_takes_a_new_baseline() {
        let (document, terminals, link) = document();
        let start = Instant::now();
        let at = |ms| start + Duration::from_millis(ms);
        let mut graph = GraphDelivery::default();
        graph.reconcile(None, Some(&document), &terminals, start);
        graph.observe(
            id(2),
            Some(sample(22, start, Evidence::ScreenWorking, 0)),
            start,
        );
        graph.observe(
            id(1),
            Some(sample(11, start, Evidence::ScreenIdle, 0)),
            start,
        );
        graph.observe(
            id(1),
            Some(sample(11, at(1), Evidence::ScreenIdle, 1)),
            at(1),
        );
        assert!(graph.rules[&link].trigger.waiting_deadline().is_some());
        graph.observe(
            id(1),
            Some(sample(11, at(2), Evidence::ScreenIdle, 2)),
            at(2),
        );
        graph.observe(
            id(2),
            Some(sample(22, at(3), Evidence::ScreenIdle, 0)),
            at(3),
        );
        assert_eq!(
            graph.rules[&link].ready.unwrap().candidate.cause,
            Cause::Completed(2)
        );

        graph.observe(id(2), None, at(4));
        assert_eq!(graph.rules[&link].ready, None);
        graph.observe(
            id(2),
            Some(sample(23, at(4), Evidence::ScreenWorking, 0)),
            at(4),
        );
        graph.observe(
            id(1),
            Some(sample(11, at(4), Evidence::ScreenIdle, 3)),
            at(4),
        );
        assert!(graph.rules[&link].trigger.waiting_deadline().is_some());
        graph.observe(id(1), None, at(4));
        assert!(graph.rules[&link].trigger.waiting_deadline().is_none());
        graph.observe(
            id(2),
            Some(sample(23, at(5), Evidence::ScreenIdle, 0)),
            at(5),
        );
        assert_eq!(graph.rules[&link].ready, None);

        graph.reconcile(Some(&document), None, &terminals, at(5));
        assert!(graph.deadline().is_none());
        graph.reconcile(None, Some(&document), &terminals, at(5));
        graph.observe(
            id(2),
            Some(sample(22, at(5), Evidence::ScreenIdle, 0)),
            at(5),
        );
        graph.observe(
            id(1),
            Some(sample(11, at(5), Evidence::ScreenIdle, 9)),
            at(5),
        );
        assert_eq!(graph.rules[&link].ready, None);
    }

    #[test]
    fn two_waiting_links_take_turns_on_the_same_idle_destination() {
        let terminals = [id(1), id(2), id(3)].into();
        let add = |from| {
            json!({
                "op": "add", "from": from, "to": id(3), "limit": 1,
                "rule": {
                    "kind": "trigger", "on": "done", "prompt": "continue",
                    "output_lines": null, "when_busy": "wait",
                }
            })
        };
        let patch = serde_json::from_value(json!({
            "base_revision": 0, "operations": [add(id(1)), add(id(2))],
        }))
        .unwrap();
        let (document, _) = graph_links::Document::default()
            .apply(patch, &terminals)
            .unwrap();
        let start = Instant::now();
        let at = |ms| start + Duration::from_millis(ms);
        let mut graph = GraphDelivery::default();
        graph.reconcile(None, Some(&document), &terminals, start);
        graph.observe(
            id(3),
            Some(sample(33, start, Evidence::ScreenWorking, 0)),
            start,
        );
        for (pane, agent) in [(id(1), 11), (id(2), 22)] {
            graph.observe(
                pane,
                Some(sample(agent, start, Evidence::ScreenIdle, 0)),
                start,
            );
            graph.observe(
                pane,
                Some(sample(agent, at(1), Evidence::ScreenIdle, 1)),
                at(1),
            );
        }
        graph.observe(
            id(3),
            Some(sample(33, at(2), Evidence::ScreenIdle, 0)),
            at(2),
        );
        let first = graph.take_ready(at(2)).unwrap().candidate;
        let (charged, _, _) = document
            .reserve_delivery(
                first.link,
                graph_links::trigger::DeliveryKind::Completion,
                &terminals,
            )
            .unwrap();
        graph.reconcile(Some(&document), Some(&charged), &terminals, at(3));
        assert!(graph.take_ready(at(3)).is_none());
        let waiting = graph.rules.values().find_map(|rule| rule.ready).unwrap();
        assert_ne!(waiting.candidate.link.from, first.link.from);
        assert_eq!(waiting.until, at(1) + WAIT_LIMIT);

        graph.settle(first, true, at(4));
        graph.observe(
            id(3),
            Some(sample(33, at(5), Evidence::ScreenWorking, 0)),
            at(5),
        );
        assert!(graph.take_ready(at(5)).is_none());
        graph.observe(
            id(3),
            Some(sample(33, at(6), Evidence::ScreenIdle, 1)),
            at(6),
        );
        let second = graph.take_ready(at(6)).unwrap().candidate;
        assert_eq!(second, waiting.candidate);
        assert!(graph.take_ready(at(7)).is_none());
    }
    #[test]
    fn unavailable_remote_cancels_wait_and_reconnect_establishes_fresh_baseline() {
        let now = Instant::now();
        let at = |ms| now + Duration::from_millis(ms);
        let local = id(1);
        let machine = id(90);
        let remote = Endpoint::Remote {
            machine_id: machine,
            pane_id: id(2),
        };
        let terminals = HashSet::from([local]);
        let live = HashSet::from([remote]);
        let patch = serde_json::from_value(json!({"base_revision":0,"operations":[
            {"op":"add_node","key":{"machine_id":machine,"pane_id":id(2)},"x":500.0,"y":500.0},
            {"op":"add","from":local,"to":{"machine_id":machine,"pane_id":id(2)},"limit":5,"rule":{"kind":"trigger","on":"done","prompt":"continue","output_lines":null,"when_busy":"wait"}}
        ]})).unwrap();
        let (document, _) = graph_links::Document::default()
            .apply_for_graph(patch, &terminals, &terminals, &live)
            .unwrap();
        let link = document
            .settings_view(&terminals)
            .triggers()
            .next()
            .unwrap()
            .identity()
            .id;
        let mut graph = GraphDelivery::default();
        graph.reconcile(None, Some(&document), &terminals, now);
        graph.observe(
            local,
            Some(sample(11, at(0), Evidence::ScreenIdle, 0)),
            at(0),
        );
        graph.observe(
            local,
            Some(sample(11, at(1), Evidence::ScreenIdle, 1)),
            at(1),
        );
        graph.observe_endpoint(
            remote,
            Some(sample(22, at(2), Evidence::ScreenWorking, 0)),
            at(2),
        );
        assert!(graph.take_ready(at(2)).is_none());
        graph.observe(
            local,
            Some(sample(11, at(3), Evidence::ScreenIdle, 2)),
            at(3),
        );
        assert!(graph.rules[&link].waiting.is_some());
        let old = graph.rules[&link].gate.clone();
        graph.remote_unavailable(remote, at(4));
        assert!(old.while_open(|| ()).is_none());
        assert!(graph.rules[&link].waiting.is_none());
        graph.observe(
            local,
            Some(sample(11, at(5), Evidence::ScreenIdle, 3)),
            at(5),
        );
        graph.observe_endpoint(
            remote,
            Some(sample(22, at(6), Evidence::ScreenIdle, 0)),
            at(6),
        );
        assert!(graph.take_ready(at(6)).is_none());
        graph.observe(
            local,
            Some(sample(11, at(7), Evidence::ScreenIdle, 4)),
            at(7),
        );
        let intent = graph.take_ready(at(7)).unwrap();
        graph.settle(intent.candidate, false, at(8));
        let expiry_gate = graph.rules[&link].gate.clone();
        graph.advance(at(6000));
        assert!(expiry_gate.while_open(|| ()).is_none());
        graph.observe(
            local,
            Some(sample(11, at(6001), Evidence::ScreenIdle, 5)),
            at(6001),
        );
        graph.observe_endpoint(
            remote,
            Some(sample(22, at(6002), Evidence::ScreenIdle, 0)),
            at(6002),
        );
        assert!(graph.take_ready(at(6002)).is_none());
        graph.observe(
            local,
            Some(sample(11, at(6003), Evidence::ScreenIdle, 6)),
            at(6003),
        );
        assert!(graph.take_ready(at(6003)).is_some());
    }

    #[test]
    fn remote_blocked_trigger_uses_actual_approval_round_not_proxy() {
        let now = Instant::now();
        let at = |ms| now + Duration::from_millis(ms);
        let local = id(1);
        let machine = id(90);
        let remote = Endpoint::Remote {
            machine_id: machine,
            pane_id: id(2),
        };
        let terminals = HashSet::from([local]);
        let live = HashSet::from([remote]);
        let patch = serde_json::from_value(json!({"base_revision":0,"operations":[
            {"op":"add_node","key":{"machine_id":machine,"pane_id":id(2)},"x":500.0,"y":500.0},
            {"op":"add","from":{"machine_id":machine,"pane_id":id(2)},"to":local,"limit":5,"rule":{"kind":"trigger","on":"blocked","prompt":"continue","output_lines":null,"when_busy":"wait"}}
        ]})).unwrap();
        let (document, _) = graph_links::Document::default()
            .apply_for_graph(patch, &terminals, &terminals, &live)
            .unwrap();
        let mut graph = GraphDelivery::default();
        graph.reconcile(None, Some(&document), &terminals, now);
        graph.observe(
            local,
            Some(sample(11, at(0), Evidence::ScreenIdle, 0)),
            at(0),
        );
        graph.observe_endpoint(
            remote,
            Some(sample(22, at(0), Evidence::ScreenWorking, 0)),
            at(0),
        );
        let mut blocked = sample(22, at(10), Evidence::ScreenBlocked, 0);
        blocked.state.approval_round = Some(1);
        graph.observe_endpoint(remote, Some(blocked), at(10));
        graph.advance(at(1010));
        let intent = graph.take_ready(at(1010)).expect("confirmed blocked round");
        assert_eq!(intent.candidate.cause, Cause::Approval(1));
        assert_eq!(
            sodashitsu_domain::graph_links::trigger::DeliveryKind::for_candidate(intent.candidate),
            Some(sodashitsu_domain::graph_links::trigger::DeliveryKind::ApprovalTrigger)
        );
    }

    #[test]
    fn remote_approval_notice_requires_the_same_current_blocked_round() {
        let now = Instant::now();
        let at = |ms| now + Duration::from_millis(ms);
        let local = id(1);
        let machine = id(90);
        let remote = Endpoint::Remote {
            machine_id: machine,
            pane_id: id(2),
        };
        let terminals = HashSet::from([local]);
        let live = HashSet::from([remote]);
        let patch = serde_json::from_value(json!({"base_revision":0,"operations":[
            {"op":"add_node","key":{"machine_id":machine,"pane_id":id(2)},"x":500.0,"y":500.0},
            {"op":"add","from":{"machine_id":machine,"pane_id":id(2)},"to":local,"limit":5,"rule":{"kind":"approval","mode":"notify","output_lines":2}}
        ]})).unwrap();
        let (document, _) = graph_links::Document::default()
            .apply_for_graph(patch, &terminals, &terminals, &live)
            .unwrap();
        let mut graph = GraphDelivery::default();
        graph.reconcile(None, Some(&document), &terminals, now);
        graph.observe(
            local,
            Some(sample(11, at(0), Evidence::ScreenIdle, 0)),
            at(0),
        );
        graph.observe_endpoint(
            remote,
            Some(sample(22, at(0), Evidence::ScreenWorking, 0)),
            at(0),
        );
        let mut blocked = sample(22, at(10), Evidence::ScreenBlocked, 0);
        blocked.state.approval_round = Some(1);
        graph.observe_endpoint(remote, Some(blocked), at(10));
        graph.advance(at(1010));
        let intent = graph.take_ready(at(1010)).expect("confirmed blocked round");
        assert_eq!(intent.candidate.cause, Cause::Approval(1));
        assert_eq!(
            sodashitsu_domain::graph_links::trigger::DeliveryKind::for_candidate(intent.candidate),
            Some(sodashitsu_domain::graph_links::trigger::DeliveryKind::ApprovalNotice)
        );
        assert!(graph.approval_source_current(intent.candidate, at(1010)));
        let mut next = sample(22, at(1011), Evidence::ScreenBlocked, 0);
        next.state.approval_round = Some(2);
        graph.observe_endpoint(remote, Some(next), at(1011));
        assert!(!graph.approval_source_current(intent.candidate, at(1011)));
        graph.observe_endpoint(
            remote,
            Some(sample(22, at(1012), Evidence::ScreenIdle, 0)),
            at(1012),
        );
        assert!(!graph.approval_source_current(intent.candidate, at(1012)));
    }

    #[test]
    fn raced_source_sample_retries_then_delivers_completion_once() {
        use crate::runtime::machines::graph_observer::{SampleOrder, sample_order};
        let now = Instant::now();
        let at = |ms| now + Duration::from_millis(ms);
        let local = id(1);
        let machine = id(90);
        let remote = Endpoint::Remote {
            machine_id: machine,
            pane_id: id(2),
        };
        let terminals = HashSet::from([local]);
        let live = HashSet::from([remote]);
        let patch = serde_json::from_value(json!({"base_revision":0,"operations":[
            {"op":"add_node","key":{"machine_id":machine,"pane_id":id(2)},"x":500.0,"y":500.0},
            {"op":"add","from":{"machine_id":machine,"pane_id":id(2)},"to":local,"limit":5,"rule":{"kind":"trigger","on":"done","prompt":"continue","output_lines":null,"when_busy":"wait"}}
        ]})).unwrap();
        let (document, _) = graph_links::Document::default()
            .apply_for_graph(patch, &terminals, &terminals, &live)
            .unwrap();
        let mut graph = GraphDelivery::default();
        graph.reconcile(None, Some(&document), &terminals, now);
        graph.observe(
            local,
            Some(sample(11, at(0), Evidence::ScreenIdle, 0)),
            at(0),
        );
        graph.observe_endpoint(
            remote,
            Some(sample(22, at(0), Evidence::ScreenIdle, 0)),
            at(0),
        );
        // B advanced after draining events but before taking the sample. Retry
        // without feeding None, which would reset the prior completion baseline.
        assert_eq!(sample_order(2, 1, None).unwrap(), SampleOrder::Retry);
        assert!(graph.take_ready(at(1)).is_none());
        // The retry consumes Changed(2), then a fresh Sample(2).
        assert_eq!(sample_order(2, 2, Some(2)).unwrap(), SampleOrder::Ready);
        graph.observe_endpoint(
            remote,
            Some(sample(22, at(2), Evidence::ScreenIdle, 1)),
            at(2),
        );
        let intent = graph.take_ready(at(2)).expect("one actual completion");
        graph.settle(intent.candidate, true, at(3));
        graph.observe_endpoint(
            remote,
            Some(sample(22, at(4), Evidence::ScreenIdle, 1)),
            at(4),
        );
        assert!(graph.take_ready(at(4)).is_none());
        assert!(sample_order(1, 2, Some(2)).is_err());
    }
    #[tokio::test]
    async fn remote_approval_activation_is_one_shot_and_old_retire_cannot_remove_new_offer() {
        use crate::runtime::{
            lifecycle::Clients,
            machines::{graph_proof::RemoteProof, link, scope::Epoch},
        };
        use sodashitsu_protocol::{
            agent_kind::AgentKind,
            graph_agent::{Evidence as RemoteEvidence, Run, Sample},
        };
        use std::sync::Mutex;
        let now = Instant::now();
        let (doc, terminals, link_id) =
            document_with_rule(json!({"kind":"approval","mode":"delegate","output_lines":2}));
        let mut graph = GraphDelivery::default();
        graph.reconcile(None, Some(&doc), &terminals, now);
        let machine = id(50);
        let from = Endpoint::Remote {
            machine_id: machine,
            pane_id: id(51),
        };
        let to = Endpoint::Remote {
            machine_id: machine,
            pane_id: id(52),
        };
        let mut blocked = sample(11, now, Evidence::ScreenBlocked, 0);
        blocked.state.approval_round = Some(7);
        graph.observed.insert(from, blocked);
        let candidate = Candidate {
            link: LinkIdentity {
                id: link_id,
                from,
                to,
            },
            source: actor(&blocked),
            target: actor(&sample(12, now, Evidence::ScreenIdle, 0)),
            cause: Cause::Approval(7),
            action: sodashitsu_domain::graph_links::trigger::Action::ApprovalDelegation,
        };
        let gate = graph.rules[&link_id].gate.clone();
        let intent = Intent {
            candidate,
            from_kind: Kind::Codex,
            to_kind: Kind::Codex,
            gate: gate.clone(),
        };
        let (link, _owner, _peer) = link::test_pair_link();
        let epoch = Epoch::new(machine).unwrap();
        let lane = Arc::new(Mutex::new(true));
        let make = |pane, actor: sodashitsu_domain::graph_links::trigger::Actor| {
            let sample = Sample {
                run: Run {
                    workspace_id: id(61),
                    tab_id: id(62),
                    pane_id: pane,
                    run_id: actor.run_id,
                    agent_id: actor.agent_id,
                },
                evidence: RemoteEvidence::Blocked,
                kind: AgentKind::Codex,
                completed: 0,
                approval_round: Some(7),
                age_ms: 0,
                display: None,
            };
            RemoteProof::from_sample(
                epoch.clone(),
                link.clone(),
                lane.clone(),
                Arc::new(Mutex::new(true)),
                Arc::new(tokio::sync::Semaphore::new(1)),
                &sample,
                now,
                now,
            )
            .unwrap()
        };
        let old = Arc::new(RunSendGate::default());
        let origin = Arc::new(remote_pair::RemoteApprovalOrigin {
            endpoints: remote_pair::ApprovalEndpoints::Pair {
                from: make(id(51), candidate.source),
                to: make(id(52), candidate.target),
            },
            rule: gate.clone(),
            live: old.clone(),
            clients: Clients::new(),
            expires: now + Duration::from_secs(60),
        });
        let first = id(91);
        assert!(graph.register_remote_approval(
            &intent,
            first,
            origin.clone(),
            old.clone(),
            None,
            now
        ));
        assert!(
            graph
                .admit_remote_approval(link_id, first, &old, now)
                .is_none()
        );
        assert!(graph.activate_remote_approval(link_id, first, &old, now));
        assert!(
            graph
                .admit_remote_approval(link_id, first, &old, now)
                .is_some()
        );
        assert!(
            graph
                .admit_remote_approval(link_id, first, &old, now)
                .is_none()
        );
        let new = Arc::new(RunSendGate::default());
        let second = id(92);
        let next_origin = Arc::new(remote_pair::RemoteApprovalOrigin {
            endpoints: match &origin.endpoints {
                remote_pair::ApprovalEndpoints::Pair { from, to } => {
                    remote_pair::ApprovalEndpoints::Pair {
                        from: from.clone(),
                        to: to.clone(),
                    }
                }
                _ => unreachable!(),
            },
            rule: gate,
            live: new.clone(),
            clients: Clients::new(),
            expires: origin.expires,
        });
        assert!(graph.register_remote_approval(
            &intent,
            second,
            next_origin,
            new.clone(),
            None,
            now
        ));
        assert!(old.lock_open().is_none());
        graph.retire_remote_approval(link_id, first, &old);
        assert!(
            graph
                .remote_approval_origin(link_id, second, &new, now)
                .is_some()
        );
        graph.retire_remote_approval(link_id, second, &new);
        assert!(new.lock_open().is_none());
    }
}
