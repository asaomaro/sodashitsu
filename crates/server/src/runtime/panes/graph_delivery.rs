//! Current local observations and one decision state for each enabled completion link.
use crate::runtime::agents::GraphObservation;
use sodashitsu_agent_observation::{Kind, State, limits};
use sodashitsu_domain::graph_links::{
    self,
    trigger::{
        Actor, Candidate, Cause, Decision, Event, LinkIdentity, Source, Target, TargetState,
        Trigger,
    },
};
use std::{
    collections::{BTreeMap, HashSet},
    time::{Duration, Instant},
};
use uuid::Uuid;

mod authority;
pub(in crate::runtime) use authority::{GraphEndpoint, GraphWrite};

const FRESHNESS: Duration = Duration::from_millis(limits::FRESH_MS);

#[derive(Default)]
pub(super) struct GraphDelivery {
    observed: BTreeMap<Uuid, GraphObservation>,
    rules: BTreeMap<Uuid, RuleState>,
    by_endpoint: BTreeMap<Uuid, Vec<Uuid>>,
    deadline: Option<Instant>,
}

struct RuleState {
    link: LinkIdentity,
    trigger: Trigger,
    ready: Option<Candidate>,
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
            *self = Self::default();
            return;
        };
        let previous = previous.map(|doc| doc.view(terminals));
        let current = current.view(terminals);
        let previous: BTreeMap<_, _> = previous
            .as_ref()
            .into_iter()
            .flat_map(graph_links::View::triggers)
            .map(|link| (link.identity().id, link))
            .collect();
        let mut rules = BTreeMap::new();
        let mut by_endpoint = BTreeMap::<Uuid, Vec<Uuid>>::new();
        for link in current
            .triggers()
            .filter(|link| link.enables_completion_delivery())
        {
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
                _ => RuleState {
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
                            .and_then(target),
                    ),
                    ready: None,
                },
            };
            let configured = runtime.trigger.configure(settings, now);
            if let Ok(decision) = configured {
                runtime.decide(decision);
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
        self.rules = rules;
        self.by_endpoint = by_endpoint;
        self.observed
            .retain(|pane, _| self.by_endpoint.contains_key(pane));
        self.update_deadline();
        self.advance(now);
    }

    pub(super) fn observe(
        &mut self,
        pane: Uuid,
        observation: Option<GraphObservation>,
        now: Instant,
    ) {
        self.advance(now);
        if !self.by_endpoint.contains_key(&pane) {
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
        for runtime in self.rules.values_mut() {
            let decision = runtime.trigger.observe(Event::Tick, now);
            runtime.decide(decision);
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
            let event = if runtime.link.from == pane {
                let state = sample.as_ref().map(source);
                if runtime.ready.is_some_and(|ready| {
                    !state.is_some_and(|value| {
                        value.actor == ready.source
                            && ready.cause == Cause::Completed(value.completed)
                    })
                }) {
                    runtime.ready = None;
                }
                Event::Source(state)
            } else {
                let state = sample.as_ref().and_then(target);
                if runtime.ready.is_some_and(|ready| {
                    !state.is_some_and(|value| {
                        value.actor == ready.target && value.state == TargetState::Idle
                    })
                }) {
                    runtime.ready = None;
                }
                Event::Target(state)
            };
            let decision = runtime.trigger.observe(event, now);
            runtime.decide(decision);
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
            .min();
    }
}

impl RuleState {
    fn decide(&mut self, decision: Option<Decision>) {
        if let Some(decision) = decision {
            self.ready = match decision {
                Decision::Prepare(candidate) => Some(candidate),
                Decision::Waiting(_) | Decision::Skipped(_) => None,
            };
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

fn target(observation: &GraphObservation) -> Option<Target> {
    if !matches!(observation.kind, Kind::Claude | Kind::Codex) {
        return None;
    }
    let state = match observation.state.evidence.state() {
        State::Unknown => TargetState::Unknown,
        State::Working => TargetState::Working,
        State::Idle => TargetState::Idle,
        State::Blocked => TargetState::Blocked,
    };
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
        let terminals: HashSet<_> = [id(1), id(2)].into();
        let patch = serde_json::from_value(json!({
            "base_revision": 0,
            "operations": [{
                "op": "add", "from": id(1), "to": id(2), "limit": 5,
                "rule": {
                    "kind": "trigger", "on": "done", "prompt": "continue",
                    "output_lines": null, "when_busy": "wait",
                }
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
        assert_eq!(ready.cause, Cause::Completed(4));
        assert_eq!(ready.target.agent_id, id(22));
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
            graph.rules[&link].ready.unwrap().cause,
            Cause::Completed(21)
        );
        graph.advance(at(5000));
        assert_eq!(graph.rules[&link].ready, None);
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
        assert_eq!(graph.rules[&link].ready.unwrap().cause, Cause::Completed(2));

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
}
