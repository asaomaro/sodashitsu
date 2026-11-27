use serde::Serialize;
use sodashitsu_agent_observation::{Agent, Kind, State};
use std::time::{Duration, Instant};
use uuid::Uuid;

// Same-directory fork timing from AgentForkRunner.ts in the fixed TypeScript source.
const DETECT_TIMEOUT: Duration = Duration::from_secs(30);
const READY_TIMEOUT: Duration = Duration::from_secs(120);
const NOTICE_TIMEOUT: Duration = Duration::from_secs(600);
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
    Agent { agent: Agent, input_ready: bool },
    Absent,
    Inconclusive,
}

pub(super) struct Progress {
    status: Status,
    kind: Kind,
    agent: Option<Uuid>,
    idle_since: Option<Instant>,
    deadline: Instant,
    ready_timeout: Duration,
    manual_input: Option<u64>,
    report_revision: Option<Uuid>,
}

impl Progress {
    pub(super) fn new(now: Instant, kind: Kind) -> Self {
        Self {
            status: Status::Detecting,
            kind,
            agent: None,
            idle_since: None,
            deadline: now + DETECT_TIMEOUT,
            ready_timeout: READY_TIMEOUT,
            manual_input: None,
            report_revision: None,
        }
    }

    pub(super) fn deadline(&self) -> Instant {
        self.deadline
    }

    pub(super) fn wait_for_notice(&mut self) {
        self.ready_timeout = NOTICE_TIMEOUT;
    }

    pub(super) fn abandon_notice(&mut self) {
        if self.ready_timeout == NOTICE_TIMEOUT && self.agent.is_some() {
            self.deadline -= NOTICE_TIMEOUT - READY_TIMEOUT;
        }
        self.ready_timeout = READY_TIMEOUT;
    }

    pub(super) fn agent_id(&self) -> Option<Uuid> {
        self.agent
    }

    pub(super) fn notice_target_can_be_confirmed(&self, manual_input: u64) -> bool {
        // The fork launch write itself requires an untouched terminal.
        self.agent.is_some() || manual_input == 0
    }

    pub(super) fn notice_sample(&mut self, manual_input: u64) {
        if self.manual_input != Some(manual_input) {
            self.manual_input = Some(manual_input);
            self.idle_since = None;
        }
    }

    pub(super) fn notice_report(&mut self, revision: Option<Uuid>) {
        if self.report_revision != revision {
            self.report_revision = revision;
            self.idle_since = None;
        }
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
        let (agent, input_ready) = match observation {
            Observation::Agent { agent, input_ready } => (agent, input_ready),
            Observation::Absent if self.agent.is_some() => return self.stop(Reason::AgentChanged),
            Observation::Absent | Observation::Inconclusive => {
                self.idle_since = None;
                return self.status;
            }
        };
        if agent.kind() != self.kind {
            return self.stop(Reason::WrongEngine);
        }
        match self.agent {
            Some(expected) if agent.id() != expected => return self.stop(Reason::AgentChanged),
            Some(_) => {}
            None => {
                self.agent = Some(agent.id());
                self.deadline = now + self.ready_timeout;
            }
        }
        self.status = match agent.state() {
            State::Idle if input_ready => {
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
        Observation::Agent {
            agent: Agent::new(Uuid::from_u128(id), kind, evidence).unwrap(),
            input_ready: true,
        }
    }

    #[test]
    fn codex_readiness_observes_codex_and_rejects_claude() {
        let now = Instant::now();
        let mut progress = Progress::new(now, Kind::Codex);
        let codex = || found(1, Kind::Codex, Evidence::ScreenIdle);
        assert_eq!(progress.observe(now, codex()), Status::Detected);
        assert_eq!(progress.observe(now + IDLE_SETTLE, codex()), Status::Ready);
        let mut progress = Progress::new(now, Kind::Codex);
        assert_eq!(
            progress.observe(now, found(1, Kind::Claude, Evidence::ScreenIdle)),
            Status::Failed {
                reason: Reason::WrongEngine
            }
        );
    }

    #[test]
    fn notice_report_generation_restarts_the_idle_dwell() {
        let now = Instant::now();
        let mut progress = Progress::new(now, Kind::Codex);
        progress.wait_for_notice();
        let idle = || found(1, Kind::Codex, Evidence::ScreenIdle);
        progress.notice_report(Some(Uuid::from_u128(2)));
        assert_eq!(progress.observe(now, idle()), Status::Detected);
        progress.notice_report(Some(Uuid::from_u128(3)));
        assert_eq!(
            progress.observe(now + IDLE_SETTLE, idle()),
            Status::Detected
        );
        progress.notice_report(None);
        assert_eq!(
            progress.observe(now + IDLE_SETTLE * 2, Observation::Inconclusive),
            Status::Detected
        );
        progress.notice_report(Some(Uuid::from_u128(3)));
        assert_eq!(
            progress.observe(now + IDLE_SETTLE * 3, idle()),
            Status::Detected
        );
        assert_eq!(
            progress.observe(now + IDLE_SETTLE * 4, idle()),
            Status::Ready
        );
    }

    #[test]
    fn fork_readiness_needs_the_same_idle_agent_twice_without_blocked_or_missing_evidence() {
        let start = Instant::now();
        let mut progress = Progress::new(start, Kind::Claude);
        let idle = || found(1, Kind::Claude, Evidence::ScreenIdle);
        assert_eq!(progress.status, Status::Detecting);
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
        let mut progress = Progress::new(start, Kind::Claude);
        let working = || found(1, Kind::Claude, Evidence::ScreenWorking);
        assert_eq!(progress.deadline(), start + DETECT_TIMEOUT);
        assert_eq!(
            progress.observe(progress.deadline(), working()),
            Status::Failed {
                reason: Reason::DetectionTimeout
            }
        );
        let mut progress = Progress::new(start, Kind::Claude);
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
            let mut progress = Progress::new(start, Kind::Claude);
            progress.observe(start, working());
            assert_eq!(
                progress.observe(start, observation),
                Status::Failed { reason: expected }
            );
        }
    }

    #[test]
    fn first_notice_has_a_fixed_post_detection_deadline_and_no_extension_after_cancellation() {
        let start = Instant::now();
        let detected = start + Duration::from_secs(4);
        let blocked = || found(1, Kind::Claude, Evidence::ScreenBlocked);
        let mut progress = Progress::new(start, Kind::Claude);
        progress.wait_for_notice();
        assert_eq!(progress.deadline(), start + DETECT_TIMEOUT);
        assert_eq!(progress.observe(detected, blocked()), Status::AwaitingInput);
        assert_eq!(progress.deadline(), detected + NOTICE_TIMEOUT);
        assert_eq!(
            progress.observe(detected + READY_TIMEOUT, blocked()),
            Status::AwaitingInput
        );
        assert_eq!(progress.deadline(), detected + NOTICE_TIMEOUT);
        progress.abandon_notice();
        assert_eq!(progress.deadline(), detected + READY_TIMEOUT);
        assert_eq!(
            progress.observe(detected + READY_TIMEOUT, blocked()),
            Status::Failed {
                reason: Reason::ReadinessTimeout
            }
        );
    }

    #[test]
    fn first_notice_starts_a_new_idle_dwell_after_manual_input() {
        let start = Instant::now();
        let mut progress = Progress::new(start, Kind::Claude);
        progress.wait_for_notice();
        let idle = || found(1, Kind::Claude, Evidence::ScreenIdle);
        progress.notice_sample(0);
        assert_eq!(progress.observe(start, idle()), Status::Detected);
        progress.notice_sample(8);
        let second = start + IDLE_SETTLE;
        assert_eq!(progress.observe(second, idle()), Status::Detected);
        progress.notice_sample(8);
        assert_eq!(
            progress.observe(second + IDLE_SETTLE, idle()),
            Status::Ready
        );
    }

    #[test]
    fn first_notice_requires_an_untouched_run_until_the_first_agent_is_identified() {
        let mut progress = Progress::new(Instant::now(), Kind::Claude);
        progress.wait_for_notice();
        assert!(progress.notice_target_can_be_confirmed(0));
        assert!(!progress.notice_target_can_be_confirmed(1));
    }

    #[test]
    fn first_notice_tracks_the_agent_while_waiting_for_an_editable_composer() {
        let start = Instant::now();
        let mut progress = Progress::new(start, Kind::Claude);
        progress.wait_for_notice();
        let uneditable = || Observation::Agent {
            agent: Agent::new(Uuid::from_u128(1), Kind::Claude, Evidence::ScreenIdle).unwrap(),
            input_ready: false,
        };
        assert_eq!(progress.observe(start, uneditable()), Status::Detected);
        assert_eq!(progress.agent_id(), Some(Uuid::from_u128(1)));
        let next = start + IDLE_SETTLE;
        assert_eq!(progress.observe(next, uneditable()), Status::Detected);
        let idle = || found(1, Kind::Claude, Evidence::ScreenIdle);
        assert_eq!(progress.observe(next, idle()), Status::Detected);
        assert_eq!(progress.observe(next + IDLE_SETTLE, idle()), Status::Ready);
    }
}
