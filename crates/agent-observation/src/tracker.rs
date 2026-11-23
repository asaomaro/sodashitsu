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
        if run != self.run || !sample.belongs_to(&self.probe) {
            self.invalidate();
            return Err(Error::Changed);
        }
        let lifetime = Duration::from_millis(limits::FRESH_MS);
        if captured > sample.captured_at()
            || sample.captured_at() > now
            || now.saturating_duration_since(captured) >= lifetime
        {
            self.invalidate();
            return Ok(Observation::missing(Status::Stale));
        }
        self.expire(now);
        let foreground = sample.foreground();
        let (kind, mut process) = match process::select(sample.into_processes()) {
            Selection::Unrecognized => {
                self.invalidate();
                return Ok(Observation::missing(Status::Unrecognized));
            }
            Selection::Ambiguous => {
                self.invalidate();
                return Ok(Observation::missing(Status::Unknown));
            }
            Selection::Selected(kind, process) => (kind, process),
        };
        let expires = captured + lifetime;
        let mut image = process.take_input_image().map(|image| (image, expires));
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
        self.current = Some(Current {
            process,
            image,
            foreground,
            id,
            kind,
            expires,
        });
        if let Some(timeline) = &mut self.graph {
            timeline.record(run, agent, captured);
        }
        Ok(Observation {
            status: Status::Observed,
            agent: Some(agent),
        })
    }
}

#[cfg(all(test, target_os = "linux"))]
mod tests;
