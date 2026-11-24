use crate::{
    Agent, Error, Evidence, Kind, Result, Screen, Status, detect, limits,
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
#[cfg(target_os = "linux")]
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
    pub fn observation(&self) -> Observation {
        self.observation
    }

    #[cfg(target_os = "linux")]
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
        })
    }
    pub fn run_id(&self) -> Uuid {
        self.run
    }
    pub fn invalidate(&mut self) {
        self.current.take();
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
