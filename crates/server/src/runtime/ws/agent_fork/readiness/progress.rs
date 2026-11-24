use serde::Serialize;
use sodashitsu_agent_observation::{Agent, Kind, State};
use std::time::{Duration, Instant};
use uuid::Uuid;

// Same-directory fork timing from AgentForkRunner.ts in the fixed TypeScript source.
const DETECT_TIMEOUT: Duration = Duration::from_secs(30);
const READY_TIMEOUT: Duration = Duration::from_secs(120);
const IDLE_SETTLE: Duration = Duration::from_millis(800);

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
#[serde(tag = "status", rename_all = "snake_case")]
pub(super) enum Status {
    Detecting,
    Detected,
    AwaitingInput,
    Ready,
    Failed { reason: Reason },
}

impl Status {
    pub(super) fn terminal(self) -> bool {
        matches!(self, Self::Ready | Self::Failed { .. })
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum Reason {
    DetectionTimeout,
    ReadinessTimeout,
    AgentChanged,
    WrongEngine,
    ChildChanged,
    AuthenticationLost,
    Capacity,
    ServerStopping,
}

pub(super) enum Observation {
    Agent(Agent),
    Absent,
    Inconclusive,
}

pub(super) struct Progress {
    status: Status,
    agent: Option<Uuid>,
    idle_since: Option<Instant>,
    deadline: Instant,
}

impl Progress {
    pub(super) fn new(now: Instant) -> Self {
        Self {
            status: Status::Detecting,
            agent: None,
            idle_since: None,
            deadline: now + DETECT_TIMEOUT,
        }
    }

    pub(super) fn status(&self) -> Status {
        self.status
    }

    pub(super) fn deadline(&self) -> Instant {
        self.deadline
    }

    pub(super) fn observe(&mut self, now: Instant, observation: Observation) -> Status {
        if self.status.terminal() {
            return self.status;
        }
        if now >= self.deadline {
            let reason = if self.agent.is_some() {
                Reason::ReadinessTimeout
            } else {
                Reason::DetectionTimeout
            };
            return self.stop(reason);
        }
        let agent = match observation {
            Observation::Agent(agent) => agent,
            Observation::Absent if self.agent.is_some() => return self.stop(Reason::AgentChanged),
            Observation::Absent | Observation::Inconclusive => {
                self.idle_since = None;
                return self.status;
            }
        };
        if agent.kind() != Kind::Claude {
            return self.stop(Reason::WrongEngine);
        }
        match self.agent {
            Some(expected) if agent.id() != expected => return self.stop(Reason::AgentChanged),
            Some(_) => {}
            None => {
                self.agent = Some(agent.id());
                self.deadline = now + READY_TIMEOUT;
            }
        }
        self.status = match agent.state() {
            State::Idle => {
                let since = *self.idle_since.get_or_insert(now);
                if now.saturating_duration_since(since) >= IDLE_SETTLE {
                    Status::Ready
                } else {
                    Status::Detected
                }
            }
            state => {
                self.idle_since = None;
                if state == State::Blocked {
                    Status::AwaitingInput
                } else {
                    Status::Detected
                }
            }
        };
        self.status
    }

    fn stop(&mut self, reason: Reason) -> Status {
        self.status = Status::Failed { reason };
        self.status
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sodashitsu_agent_observation::Evidence;

    fn found(id: u128, kind: Kind, evidence: Evidence) -> Observation {
        Observation::Agent(Agent::new(Uuid::from_u128(id), kind, evidence).unwrap())
    }

    #[test]
    fn fork_readiness_needs_the_same_idle_agent_twice_without_blocked_or_missing_evidence() {
        let start = Instant::now();
        let mut progress = Progress::new(start);
        let idle = || found(1, Kind::Claude, Evidence::ScreenIdle);
        assert_eq!(progress.status(), Status::Detecting);
        assert_eq!(progress.observe(start, idle()), Status::Detected);
        assert_eq!(
            progress.observe(
                start + Duration::from_millis(500),
                found(1, Kind::Claude, Evidence::ScreenBlocked)
            ),
            Status::AwaitingInput
        );
        let next = start + Duration::from_secs(2);
        assert_eq!(progress.observe(next, idle()), Status::Detected);
        let next = next + Duration::from_secs(1);
        assert_eq!(
            progress.observe(next, Observation::Inconclusive),
            Status::Detected
        );
        assert_eq!(progress.observe(next, idle()), Status::Detected);
        assert_eq!(
            progress.observe(next + IDLE_SETTLE - Duration::from_millis(1), idle()),
            Status::Detected
        );
        assert_eq!(progress.observe(next + IDLE_SETTLE, idle()), Status::Ready);
        assert_eq!(
            progress.observe(next + IDLE_SETTLE, Observation::Absent),
            Status::Ready
        );
    }

    #[test]
    fn fork_readiness_distinguishes_mismatch_disappearance_and_both_deadlines() {
        let start = Instant::now();
        let mut progress = Progress::new(start);
        let working = || found(1, Kind::Claude, Evidence::ScreenWorking);
        assert_eq!(progress.deadline(), start + DETECT_TIMEOUT);
        assert_eq!(
            progress.observe(progress.deadline(), working()),
            Status::Failed {
                reason: Reason::DetectionTimeout
            }
        );
        let mut progress = Progress::new(start);
        assert_eq!(progress.observe(start, working()), Status::Detected);
        assert_eq!(progress.deadline(), start + READY_TIMEOUT);
        assert_eq!(
            progress.observe(progress.deadline(), Observation::Inconclusive),
            Status::Failed {
                reason: Reason::ReadinessTimeout
            }
        );
        for (expected, observation) in [
            (Reason::AgentChanged, Observation::Absent),
            (
                Reason::AgentChanged,
                found(2, Kind::Claude, Evidence::ScreenIdle),
            ),
            (
                Reason::WrongEngine,
                found(1, Kind::Codex, Evidence::ScreenIdle),
            ),
        ] {
            let mut progress = Progress::new(start);
            progress.observe(start, working());
            assert_eq!(
                progress.observe(start, observation),
                Status::Failed { reason: expected }
            );
        }
    }
}
