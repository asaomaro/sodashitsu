//! Current local observations and one decision state for each configured delivery link.
use super::graph_history::{History, Outcome};
use super::owner::ApprovalSource;
use crate::runtime::{agents::GraphObservation, lifecycle::RunSendGate};
use sodashitsu_agent_observation::{Evidence, Kind, State, limits};
use sodashitsu_domain::graph_links::{
    self,
    trigger::{
        Actor, Candidate, Cause, Decision, Event, LinkIdentity, Reason, Source, Target,
        TargetState, Trigger, TriggerLink, WAIT_LIMIT,
    },
};
use sodashitsu_pty::InputGate;
use std::{
    collections::{BTreeMap, HashSet},
    sync::{Arc, Weak},
    time::{Duration, Instant},
};
use uuid::Uuid;

mod authority;
mod supervision;
pub(in crate::runtime) use authority::{GraphEndpoint, GraphWrite};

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
    observed: BTreeMap<Uuid, GraphObservation>,
    rules: BTreeMap<Uuid, RuleState>,
    edited_limits: BTreeMap<Uuid, LimitEvent>,
    by_endpoint: BTreeMap<Uuid, Vec<Uuid>>,
    busy: BTreeMap<Uuid, AssumedBusy>,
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
    approval_reply: Option<DeliveredApproval>,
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

impl GraphDelivery {
    pub(super) fn reconcile(
        &mut self,
        previous: Option<&graph_links::Document>,
        current: Option<&graph_links::Document>,
        terminals: &HashSet<Uuid>,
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
        let previous = previous.map(|doc| doc.view(terminals));
        let current = current.view(terminals);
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
        let mut by_endpoint = BTreeMap::<Uuid, Vec<Uuid>>::new();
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
        rule.approval_reply = Some(DeliveredApproval {
            offer,
            expires: now + APPROVAL_REPLY_TIME,
            attempt: None,
        });
        self.update_deadline();
    }

    pub(super) fn approval_reply(
        &self,
        id: Uuid,
        recipient: sodashitsu_protocol::pane_invocation::Target,
        now: Instant,
    ) -> Option<&DeliveredApproval> {
        self.rules.values().find_map(|rule| {
            let approval = rule.approval_reply.as_ref()?;
            let destination = approval.offer.scope.request(GraphEndpoint::Destination);
            (approval.offer.id == id
                && now < approval.expires
                && destination.pane_id() == recipient.pane_id
                && destination.run_id() == recipient.run_id)
                .then_some(approval)
        })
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
            .and_then(|rule| rule.approval_reply.as_mut())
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
        Some(self.rules.get(&link)?.approval_reply.as_ref()?.offer.id)
    }

    pub(super) fn observe(
        &mut self,
        pane: Uuid,
        observation: Option<GraphObservation>,
        now: Instant,
    ) {
        self.advance(now);
        if !self.by_endpoint.contains_key(&pane) && !self.supervision.groups.contains_key(&pane) {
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
            .chain(self.supervision.groups.keys())
            .copied()
            .collect()
    }

    pub(super) fn samples_pane(&self, pane: Uuid) -> bool {
        self.by_endpoint.contains_key(&pane)
            || self
                .supervision
                .groups
                .get(&pane)
                .is_some_and(supervision::State::needs_observation)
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
        self.busy.insert(
            pane,
            AssumedBusy {
                actor: intent.candidate.target,
                started: now,
                until: None,
            },
        );
        self.feed(pane, self.observed.get(&pane).copied(), now);
        self.update_deadline();
        Some(intent)
    }

    pub(super) fn settle(&mut self, candidate: Candidate, may_have_written: bool, now: Instant) {
        if let Some(busy) = self.busy.get_mut(&candidate.link.to)
            && busy.actor == candidate.target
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
            self.observed.remove(&pane);
            self.feed(pane, None, now);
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
                .is_some_and(|reply| now >= reply.expires)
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

    fn feed(&mut self, pane: Uuid, sample: Option<GraphObservation>, now: Instant) {
        let Some(links) = self.by_endpoint.get(&pane) else {
            return;
        };
        for link in links {
            let Some(runtime) = self.rules.get_mut(link) else {
                continue;
            };
            // A sampler can miss a turn while the reply obtains fresh pins.
            if let Some(sample) = &sample
                && runtime.approval_reply.as_ref().is_some_and(|reply| {
                    let candidate = reply.offer.scope.candidate();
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
                    .filter_map(|rule| rule.approval_reply.as_ref().map(|reply| reply.expires)),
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
        assert!(graph.supervision.groups[&supervisor].due.is_none());

        let added = change(&initial, 1, vec![supervise(second)]);
        let at = start + Duration::from_millis(500);
        graph.reconcile(Some(&initial), Some(&added), &terminals, at);
        let due = at + supervision::DEBOUNCE;
        let gate = graph.supervision.groups[&supervisor].gate.clone();
        assert_eq!(graph.supervision.groups[&supervisor].due, Some(due));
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
        assert_eq!(graph.observed[&supervisor].state.agent_id, id(41));
        assert_eq!(graph.supervision.groups[&supervisor].due, Some(due));

        let paused = change(&added, 2, vec![json!({"op":"pause_all","paused":true})]);
        graph.reconcile(Some(&added), Some(&paused), &terminals, due);
        assert!(gate.lock_open().is_none());
        assert!(!graph.samples_pane(supervisor));
        assert_eq!(graph.supervision.groups[&supervisor].due, Some(due));
        let resumed = change(&paused, 3, vec![json!({"op":"pause_all","paused":false})]);
        graph.reconcile(Some(&paused), Some(&resumed), &terminals, due);
        assert!(graph.samples_pane(supervisor));
        assert_eq!(graph.supervision.groups[&supervisor].due, Some(due));
        let gate = graph.supervision.groups[&supervisor].gate.clone();

        let link = resumed.view(&terminals).supervision_groups()[&supervisor].members()[&first];
        let replacement = change(
            &resumed,
            4,
            vec![json!({"op":"remove","id":link}), supervise(first)],
        );
        graph.reconcile(Some(&resumed), Some(&replacement), &terminals, due);
        assert!(gate.lock_open().is_none());
        assert_eq!(graph.supervision.groups[&supervisor].due, Some(due));
        let gate = graph.supervision.groups[&supervisor].gate.clone();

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
}
