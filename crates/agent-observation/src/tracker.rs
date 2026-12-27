use crate::{
    Agent, DisplayJudgment, Error, Evidence, Kind, Result, Screen, State, Status, detect, limits,
    process::{self, Selection},
};
use sodashitsu_pty::{
    ForegroundStamp, ObservationProbe, ObservationSample, ProcessImage, ProcessObservation,
};
use std::time::{Duration, Instant};
use uuid::Uuid;

mod timeline;
pub use timeline::GraphState;
use timeline::Timeline;

/// Display-only state derived from accepted observations. It conveys no authority.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DisplayState {
    pub agent: Agent,
    pub since_ms: u64,
    pub completion_seq: u64,
    pub seen_seq: u64,
    pub captured_at: Instant,
}

/// herdr `AGENT_PENDING_IDLE_CAP` (700ms) and `AGENT_PENDING_IDLE_CONFIRMATIONS` (3).
const PENDING_IDLE_CAP: Duration = Duration::from_millis(700);
const PENDING_IDLE_CONFIRMATIONS: u8 = 3;

struct DisplayTimeline {
    timeline: Timeline,
    state: DisplayState,
    first_observed: Instant,
    startup_grace: bool,
    pending_idle: Option<(Instant, u8)>,
    herdr_mode: bool,
}

impl DisplayTimeline {
    fn new(agent: Agent, captured: Instant, observed_at: u64) -> Self {
        Self {
            timeline: Timeline::default(),
            state: DisplayState {
                agent: Agent::new(agent.id(), agent.kind(), Evidence::None).expect("valid agent"),
                since_ms: observed_at,
                completion_seq: 0,
                seen_seq: 0,
                captured_at: captured,
            },
            first_observed: captured,
            startup_grace: true,
            pending_idle: None,
            herdr_mode: false,
        }
    }

    fn record(&mut self, run: Uuid, agent: Agent, captured: Instant, observed_at: u64) {
        self.timeline.record(run, agent, captured);
        if let Some(snapshot) = self.timeline.snapshot(captured) {
            let next = Agent::new(agent.id(), agent.kind(), snapshot.evidence)
                .expect("valid agent")
                .with_name(agent.name());
            if self.state.agent.state() != next.state() {
                self.state.since_ms = observed_at;
            }
            self.state.agent = next;
            self.state.completion_seq = snapshot.completed.min(limits::SAFE_INTEGER);
            self.state.captured_at = captured;
        }
    }

    /// Canonical herdr display transition (`da6bcd5` `src/pane/agent_detection.rs`):
    /// `Skip` preserves current state, 3s startup grace suppresses spurious completion
    /// notifications (`completion_seq`) without masking live `working`/`idle`/`blocked`
    /// glyphs into `unknown`, `working -> plain idle` is held for 3 confirmations or 700ms
    /// before committing, and gaps never reset `first_observed`, `completion_seq`, or `seen_seq`.
    fn record_judgment(
        &mut self,
        _run: Uuid,
        agent: Agent,
        judgment: DisplayJudgment,
        captured: Instant,
        observed_at: u64,
    ) {
        self.herdr_mode = true;
        let prev_evidence = self.state.agent.evidence();
        let in_grace = captured.saturating_duration_since(self.first_observed) < Duration::from_secs(3);
        self.startup_grace = in_grace;
        let next_evidence = match judgment {
            DisplayJudgment::Skip => prev_evidence,
            DisplayJudgment::State {
                state,
                visible_idle,
                visible_blocker,
                ..
            } => {
                let candidate = match state {
                    State::Idle => Evidence::ScreenIdle,
                    State::Working => Evidence::ScreenWorking,
                    State::Blocked => Evidence::ScreenBlocked,
                    State::Unknown => Evidence::None,
                };
                if prev_evidence == Evidence::ScreenWorking
                    && candidate == Evidence::ScreenIdle
                    && !visible_idle
                    && !visible_blocker
                    && !in_grace
                {
                    match self.pending_idle {
                        None => {
                            self.pending_idle = Some((captured, 0));
                            Evidence::ScreenWorking
                        }
                        Some((started, count)) => {
                            let next_count = count.saturating_add(1);
                            if captured.saturating_duration_since(started) >= PENDING_IDLE_CAP
                                || next_count >= PENDING_IDLE_CONFIRMATIONS
                            {
                                self.pending_idle = None;
                                Evidence::ScreenIdle
                            } else {
                                self.pending_idle = Some((started, next_count));
                                Evidence::ScreenWorking
                            }
                        }
                    }
                } else {
                    self.pending_idle = None;
                    candidate
                }
            }
        };
        if !in_grace && prev_evidence == Evidence::ScreenWorking && next_evidence == Evidence::ScreenIdle {
            self.state.completion_seq = self
                .state
                .completion_seq
                .saturating_add(1)
                .min(limits::SAFE_INTEGER);
        }
        let next = Agent::new(agent.id(), agent.kind(), next_evidence)
            .expect("valid agent")
            .with_name(agent.name());
        if self.state.agent.state() != next.state() {
            self.state.since_ms = observed_at;
        }
        self.state.agent = next;
        self.state.captured_at = captured;
    }
}

/// Safe summary only. No grant, terminal text, process IDs or model-readiness claim.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Observation {
    status: Status,
    agent: Option<Agent>,
}
impl Observation {
    pub fn status(&self) -> Status {
        self.status
    }
    pub fn agent(&self) -> Option<Agent> {
        self.agent
    }
    fn missing(status: Status) -> Self {
        Self {
            status,
            agent: None,
        }
    }
}
struct Current {
    process: ProcessObservation,
    image: Option<(ProcessImage, Instant)>,
    foreground: ForegroundStamp,
    id: Uuid,
    kind: Kind,
    expires: Instant,
}

/// Continuity for one bounded readiness operation, separate from the
/// short-lived public observation ID and the input authorization cache.
#[derive(Default)]
pub struct ReadinessIdentity(Option<Current>);

/// Candidate produced from a physical observation. The caller may drop it
/// without mutating the tracker's current process or graph state.
pub struct PreparedObservation {
    observation: Observation,
    process: Option<Current>,
    fresh_image: bool,
}

impl PreparedObservation {
    pub fn matches_process(&self, process: &sodashitsu_pty::ProcessObservation) -> bool {
        self.process
            .as_ref()
            .is_some_and(|current| current.process.same_process(process))
    }

    pub fn observation(&self) -> Observation {
        self.observation
    }

    pub fn associate_readiness(
        &mut self,
        identity: &mut ReadinessIdentity,
    ) -> Result<Option<Agent>> {
        let (Some(selected), Some(observed)) = (&mut self.process, self.observation.agent()) else {
            return Ok(None);
        };
        selected.id = identity
            .0
            .as_ref()
            .filter(|prior| {
                prior.foreground == selected.foreground
                    && prior.kind == selected.kind
                    && prior.process.same_process(&selected.process)
            })
            .map_or_else(Uuid::new_v4, |prior| prior.id);
        selected.image = None;
        let agent = Agent::new(selected.id, selected.kind, observed.evidence())?;
        // Retire any preceding physical candidate outside the publication guard.
        std::mem::swap(&mut identity.0, &mut self.process);
        Ok(Some(agent))
    }

    /// A freshly acquired image for this candidate, excluding inherited pins.
    pub fn fresh_input_proof(&self) -> Option<(ForegroundStamp, ProcessImage, Instant)> {
        if !self.fresh_image {
            return None;
        }
        let process = self.process.as_ref()?;
        let (image, expires) = process.image.as_ref()?;
        Some((process.foreground, image.clone(), *expires))
    }

    fn missing(status: Status) -> Self {
        Self {
            observation: Observation::missing(status),
            process: None,
            fresh_image: false,
        }
    }
}

/// One run, one selected process pin. Construct with the actual run and its owned probe.
pub struct Tracker {
    run: Uuid,
    probe: ObservationProbe,
    current: Option<Current>,
    graph: Option<Box<Timeline>>,
    display: Option<DisplayTimeline>,
}
impl Tracker {
    pub fn new(run: Uuid, probe: ObservationProbe) -> Result<Self> {
        if run.is_nil() {
            return Err(Error::Invalid);
        }
        Ok(Self {
            run,
            probe,
            current: None,
            graph: None,
            display: None,
        })
    }
    pub fn run_id(&self) -> Uuid {
        self.run
    }
    pub fn invalidate(&mut self) {
        self.current.take();
        self.display = None;
        if let Some(timeline) = &mut self.graph {
            timeline.clear();
        }
    }

    /// Revoke input/graph authority without discarding the display timeline.
    /// Used when a transient non-display read or cancelled poll should not
    /// reset the sidebar status glyph back to unknown.
    pub fn clear_authority(&mut self) {
        if let Some(current) = &mut self.current {
            current.image = None;
        }
        if let Some(timeline) = &mut self.graph {
            timeline.clear();
        }
    }

    /// Enable tracking of transitions on observations already owned by this run.
    /// This allocates only the history, and never requests a sample.
    pub fn track_graph(&mut self, enabled: bool) {
        if enabled {
            self.graph
                .get_or_insert_with(|| Box::new(Timeline::starting_after(Instant::now())));
        } else {
            self.graph = None;
        }
    }

    /// Enable immediately before a new capture, when the owner has no earlier
    /// capture in flight. The original capture time and input deadlines stay intact.
    pub fn track_graph_for_new_capture(&mut self) {
        self.graph.get_or_insert_with(Box::default);
    }

    /// A failed graph-only capture breaks transition continuity without altering
    /// the ordinary process identity or input authorization.
    pub fn interrupt_graph(&mut self) {
        if let Some(timeline) = &mut self.graph {
            timeline.interrupt();
        }
    }

    pub fn graph_state(&self, now: Instant) -> Option<GraphState> {
        let snapshot = self.graph.as_ref()?.snapshot(now)?;
        let current = self.current.as_ref()?;
        (current.id == snapshot.agent_id && now < current.expires).then_some(snapshot)
    }

    /// Record only a validated ordinary or graph read, never an input proof.
    pub fn adopt_display(&mut self, agent: Agent, captured: Instant, observed_at: u64) {
        if observed_at == 0
            || observed_at > limits::SAFE_INTEGER - limits::FRESH_MS
            || !self
                .current
                .as_ref()
                .is_some_and(|current| current.id == agent.id())
        {
            return;
        }
        if self
            .display
            .as_ref()
            .is_none_or(|display| display.state.agent.id() != agent.id())
        {
            self.display = Some(DisplayTimeline::new(agent, captured, observed_at));
        } else if self
            .display
            .as_ref()
            .is_some_and(|display| captured <= display.state.captured_at)
        {
            return;
        }
        self.display.as_mut().expect("display initialized").record(
            self.run,
            agent,
            captured,
            observed_at,
        );
    }

    /// Record a validated display observation using herdr's canonical manifest judgment.
    pub fn adopt_display_judgment(
        &mut self,
        agent: Agent,
        judgment: DisplayJudgment,
        captured: Instant,
        observed_at: u64,
    ) {
        if observed_at == 0
            || observed_at > limits::SAFE_INTEGER - limits::FRESH_MS
            || !self
                .current
                .as_ref()
                .is_some_and(|current| current.id == agent.id())
        {
            return;
        }
        if self
            .display
            .as_ref()
            .is_none_or(|display| display.state.agent.id() != agent.id())
        {
            self.display = Some(DisplayTimeline::new(agent, captured, observed_at));
        } else if self
            .display
            .as_ref()
            .is_some_and(|display| captured <= display.state.captured_at)
        {
            return;
        }
        self.display
            .as_mut()
            .expect("display initialized")
            .record_judgment(self.run, agent, judgment, captured, observed_at);
    }

    pub fn display_state(&self, now: Instant) -> Option<DisplayState> {
        let display = self.display.as_ref()?;
        let current = self.current.as_ref()?;
        let timeline_ok = display.herdr_mode || display.timeline.snapshot(now).is_some();
        (current.id == display.state.agent.id() && now < current.expires && timeline_ok)
            .then_some(display.state)
    }

    /// True while inside herdr's `working -> plain idle` hold window (`pending_idle`).
    /// Never enabled for `startup_grace` (herdr only uses fast recheck for `pending_idle`).
    pub fn needs_fast_recheck(&self, _now: Instant) -> bool {
        self.display
            .as_ref()
            .is_some_and(|display| display.pending_idle.is_some())
    }

    pub fn mark_display_seen(&mut self, instance: Uuid, sequence: u64, now: Instant) -> bool {
        let Some(state) = self.display_state(now) else {
            return false;
        };
        if state.agent.id() != instance || sequence > state.completion_seq {
            return false;
        }
        if let Some(display) = &mut self.display {
            display.state.seen_seq = display.state.seen_seq.max(sequence);
        }
        true
    }
    pub fn next_deadline(&self) -> Option<Instant> {
        self.current.as_ref().map(|c| {
            c.image
                .as_ref()
                .map_or(c.expires, |(_, expires)| c.expires.min(*expires))
        })
    }
    /// A current agent id can authorize only the observed process and its foreground.
    pub fn actor_of(
        &self,
        id: Uuid,
        kind: Kind,
        now: Instant,
    ) -> Option<(ForegroundStamp, ProcessImage, Instant)> {
        let current = self.current.as_ref()?;
        if current.id == id && current.kind == kind && now < current.expires {
            let (image, expires) = current.image.as_ref()?;
            (now < *expires).then(|| (current.foreground, image.clone(), *expires))
        } else {
            None
        }
    }

    /// Pure expiry, with no process IO or periodic polling.
    pub fn expire(&mut self, now: Instant) -> bool {
        if let Some(timeline) = &mut self.graph {
            timeline.expire(now);
        }
        if self.current.as_ref().is_some_and(|c| now >= c.expires) {
            self.invalidate();
            true
        } else {
            if let Some(current) = &mut self.current
                && current
                    .image
                    .as_ref()
                    .is_some_and(|(_, expires)| now >= *expires)
            {
                current.image = None;
            }
            false
        }
    }
    /// Caller must still check actual auth, run activity, screen revision and foreground before
    /// publishing. A Screen can only be correlated with its actual owner by the runtime.
    pub fn observe(
        &mut self,
        run: Uuid,
        sample: ObservationSample,
        screen: Option<&Screen>,
        captured: Instant,
        now: Instant,
    ) -> Result<Observation> {
        let mut prepared = match self.prepare(run, sample, screen, captured, now) {
            Ok(prepared) => prepared,
            Err(error) => {
                self.invalidate();
                return Err(error);
            }
        };
        let observation = prepared.observation();
        self.adopt_process(&mut prepared);
        if let Some(agent) = observation.agent() {
            self.adopt_graph(agent, captured);
        }
        Ok(observation)
    }

    /// Compute process evidence without publishing before final owner validation.
    pub fn prepare(
        &mut self,
        run: Uuid,
        sample: ObservationSample,
        screen: Option<&Screen>,
        captured: Instant,
        now: Instant,
    ) -> Result<PreparedObservation> {
        if run != self.run || !sample.belongs_to(&self.probe) {
            return Err(Error::Changed);
        }
        let lifetime = Duration::from_millis(limits::FRESH_MS);
        if captured > sample.captured_at()
            || sample.captured_at() > now
            || now.saturating_duration_since(captured) >= lifetime
        {
            return Ok(PreparedObservation::missing(Status::Stale));
        }
        self.expire(now);
        let foreground = sample.foreground();
        let (kind, mut process) = match process::select(sample.into_processes()) {
            Selection::Unrecognized => {
                return Ok(PreparedObservation::missing(Status::Unrecognized));
            }
            Selection::Ambiguous => {
                return Ok(PreparedObservation::missing(Status::Unknown));
            }
            Selection::Selected(kind, process) => (kind, process),
        };
        let expires = captured + lifetime;
        let mut image = process.take_input_image().map(|image| (image, expires));
        let fresh_image = image.is_some();
        let id = match &self.current {
            Some(current)
                if current.foreground == foreground
                    && current.kind == kind
                    && current.process.same_process(&process) =>
            {
                image = image.or_else(|| current.image.clone());
                current.id
            }
            _ => Uuid::new_v4(),
        };
        let evidence = screen.map_or(Evidence::None, |screen| detect(kind, screen));
        let agent = Agent::new(id, kind, evidence)?;
        Ok(PreparedObservation {
            observation: Observation {
                status: Status::Observed,
                agent: Some(agent),
            },
            process: Some(Current {
                process,
                image,
                foreground,
                id,
                kind,
                expires,
            }),
            fresh_image,
        })
    }

    /// Swap in the validated process. The candidate takes ownership of the old
    /// process so its resources can be dropped outside the publication guard.
    pub fn adopt_process(&mut self, prepared: &mut PreparedObservation) {
        std::mem::swap(&mut self.current, &mut prepared.process);
        if self.current.is_none()
            && let Some(timeline) = &mut self.graph
        {
            timeline.clear();
        }
    }

    /// Commit an accepted observation from the current owner and process.
    pub fn adopt_graph(&mut self, agent: Agent, captured: Instant) {
        if self
            .current
            .as_ref()
            .is_some_and(|current| current.id == agent.id())
            && let Some(timeline) = &mut self.graph
        {
            timeline.record(self.run, agent, captured);
        }
    }
}

#[cfg(all(test, target_os = "linux"))]
mod tests;

#[cfg(test)]
mod display_tests {
    use super::*;

    #[test]
    fn display_preserves_since_and_counts_only_confirmed_transition() {
        let start = Instant::now();
        let run = Uuid::new_v4();
        let id = Uuid::new_v4();
        let agent = |evidence| Agent::new(id, Kind::Codex, evidence).unwrap();
        let mut display = DisplayTimeline::new(agent(Evidence::ScreenWorking), start, 100);
        display.record(run, agent(Evidence::ScreenWorking), start, 100);
        assert_eq!(display.state.agent.state(), crate::State::Unknown);
        display.record(
            run,
            agent(Evidence::ScreenWorking),
            start + Duration::from_secs(3),
            103,
        );
        assert_eq!(display.state.since_ms, 103);
        display.record(
            run,
            agent(Evidence::ScreenWorking),
            start + Duration::from_secs(4),
            104,
        );
        assert_eq!(display.state.since_ms, 103);
        display.record(
            run,
            agent(Evidence::ScreenIdle),
            start + Duration::from_secs(4) + Duration::from_millis(1),
            99,
        );
        assert_eq!(
            (display.state.since_ms, display.state.completion_seq),
            (99, 1)
        );
        display.record(
            run,
            agent(Evidence::ScreenIdle),
            start + Duration::from_secs(4) + Duration::from_millis(2),
            105,
        );
        assert_eq!(
            (display.state.since_ms, display.state.completion_seq),
            (99, 1)
        );
        // A gap breaks continuity, but does not synthesize another completion.
        display.record(
            run,
            agent(Evidence::ScreenWorking),
            start + Duration::from_secs(10),
            110,
        );
        display.record(
            run,
            agent(Evidence::ScreenIdle),
            start + Duration::from_secs(13),
            113,
        );
        assert_eq!(display.state.completion_seq, 1);
    }

    #[test]
    fn herdr_display_judgment_transitions_grace_working_hysteresis_and_skip() {
        let run = Uuid::from_u128(1);
        let id = Uuid::from_u128(2);
        let start = Instant::now();
        let agent = Agent::new(id, Kind::Codex, Evidence::None).unwrap();
        let mut display = DisplayTimeline::new(agent, start, 1000);

        let idle_plain = DisplayJudgment::State {
            state: State::Idle,
            visible_idle: false,
            visible_working: false,
            visible_blocker: false,
        };
        let working = DisplayJudgment::State {
            state: State::Working,
            visible_idle: false,
            visible_working: true,
            visible_blocker: false,
        };

        // During 3s startup grace, live states render immediately (never masked to Unknown),
        // while spurious completion notifications (`completion_seq`) are suppressed.
        display.record_judgment(run, agent, working, start, 1000);
        assert_eq!(display.state.agent.state(), State::Working);
        display.record_judgment(run, agent, idle_plain, start + Duration::from_secs(2), 3000);
        assert_eq!(display.state.agent.state(), State::Idle);
        assert_eq!(display.state.completion_seq, 0);

        let t3 = start + Duration::from_secs(3);
        display.record_judgment(run, agent, idle_plain, t3, 4000);
        assert_eq!(display.state.agent.state(), State::Idle);

        let t4 = t3 + Duration::from_millis(500);
        display.record_judgment(run, agent, working, t4, 4500);
        assert_eq!(display.state.agent.state(), State::Working);

        display.record_judgment(run, agent, idle_plain, t4 + Duration::from_millis(100), 4600);
        assert_eq!(display.state.agent.state(), State::Working);
        display.record_judgment(run, agent, idle_plain, t4 + Duration::from_millis(200), 4700);
        assert_eq!(display.state.agent.state(), State::Working);
        display.record_judgment(run, agent, idle_plain, t4 + Duration::from_millis(300), 4800);
        assert_eq!(display.state.agent.state(), State::Working);
        display.record_judgment(run, agent, idle_plain, t4 + Duration::from_millis(400), 4900);
        assert_eq!(display.state.agent.state(), State::Idle);
        assert_eq!(display.state.completion_seq, 1);

        display.record_judgment(
            run,
            agent,
            DisplayJudgment::Skip,
            t4 + Duration::from_millis(500),
            5000,
        );
        assert_eq!(display.state.agent.state(), State::Idle);
    }
}
