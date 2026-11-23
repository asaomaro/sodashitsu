//! Derives transitions from accepted observations, without taking new samples.
use crate::{Agent, Evidence, limits};
use std::time::{Duration, Instant};
use uuid::Uuid;

const STARTUP_GRACE: Duration = Duration::from_secs(3);
const FRESHNESS: Duration = Duration::from_millis(limits::FRESH_MS);

/// Current observed state for a local relationship. It grants no input authority.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct GraphState {
    pub run_id: Uuid,
    pub agent_id: Uuid,
    pub evidence: Evidence,
    pub completed: u64,
    pub approval_round: Option<u64>,
    pub captured_at: Instant,
}

#[derive(Default)]
pub(super) struct Timeline {
    current: Option<Tracked>,
    last_capture: Option<Instant>,
}

struct Tracked {
    state: GraphState,
    first_observed: Option<Instant>,
    next_round: u64,
    approval: Approval,
}

enum Approval {
    /// No earlier confirmed ordinary state. A blocked observation is a baseline.
    Unnumbered,
    Cleared,
    Active(u64),
}

impl Timeline {
    pub(super) fn starting_after(at: Instant) -> Self {
        Self {
            current: None,
            last_capture: Some(at),
        }
    }

    pub(super) fn record(&mut self, run: Uuid, agent: Agent, at: Instant) {
        if self.last_capture.is_some_and(|previous| at <= previous) {
            return;
        }
        self.expire(at);
        self.last_capture = Some(at);
        let current = self
            .current
            .get_or_insert_with(|| Tracked::new(run, agent.id(), at));
        if current.state.run_id != run || current.state.agent_id != agent.id() {
            *current = Tracked::new(run, agent.id(), at);
        }
        current.observe(agent.evidence(), at);
    }

    pub(super) fn snapshot(&self, now: Instant) -> Option<GraphState> {
        let current = self.current.as_ref()?;
        current.first_observed?;
        let age = now.checked_duration_since(current.state.captured_at)?;
        (age < FRESHNESS).then_some(current.state)
    }

    pub(super) fn expire(&mut self, now: Instant) {
        if self.current.as_ref().is_some_and(|current| {
            now.saturating_duration_since(current.state.captured_at) >= FRESHNESS
        }) {
            self.interrupt();
        }
    }

    pub(super) fn interrupt(&mut self) {
        if let Some(current) = &mut self.current {
            // Keep number and time watermarks. A phase cannot span a gap.
            current.first_observed = None;
            current.state.evidence = Evidence::None;
            current.state.approval_round = None;
            current.approval = Approval::Unnumbered;
        }
    }

    pub(super) fn clear(&mut self) {
        self.current = None;
    }
}

impl Tracked {
    fn new(run_id: Uuid, agent_id: Uuid, at: Instant) -> Self {
        Self {
            state: GraphState {
                run_id,
                agent_id,
                evidence: Evidence::None,
                completed: 0,
                approval_round: None,
                captured_at: at,
            },
            first_observed: Some(at),
            next_round: 0,
            approval: Approval::Unnumbered,
        }
    }

    fn observe(&mut self, evidence: Evidence, at: Instant) {
        self.state.captured_at = at;
        let first = *self.first_observed.get_or_insert(at);
        if at.saturating_duration_since(first) < STARTUP_GRACE {
            return;
        }
        if self.state.evidence == Evidence::ScreenWorking && evidence == Evidence::ScreenIdle {
            self.state.completed = self.state.completed.saturating_add(1);
        }
        self.state.evidence = evidence;
        self.state.approval_round = match evidence {
            Evidence::ScreenIdle | Evidence::ScreenWorking => {
                self.approval = Approval::Cleared;
                None
            }
            Evidence::None => None,
            Evidence::ScreenBlocked => self.blocked(),
        };
    }

    fn blocked(&mut self) -> Option<u64> {
        match self.approval {
            Approval::Unnumbered => None,
            Approval::Active(round) => Some(round),
            Approval::Cleared => {
                let Some(round) = self.next_round.checked_add(1) else {
                    self.approval = Approval::Unnumbered;
                    return None;
                };
                self.next_round = round;
                self.approval = Approval::Active(round);
                Some(round)
            }
        }
    }
}

#[cfg(test)]
mod tests;
