use crate::{
    Agent, Error, Evidence, Kind, Result, Screen, Status, detect, limits,
    process::{self, Selection},
};
use sodashitsu_pty::{ForegroundStamp, ObservationProbe, ObservationSample, ProcessObservation};
use std::time::{Duration, Instant};
use uuid::Uuid;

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
        })
    }
    pub fn run_id(&self) -> Uuid {
        self.run
    }
    pub fn invalidate(&mut self) {
        self.current.take();
    }
    pub fn next_deadline(&self) -> Option<Instant> {
        self.current.as_ref().map(|c| c.expires)
    }
    /// Pure expiry, with no process IO or periodic polling.
    pub fn expire(&mut self, now: Instant) -> bool {
        if self.current.as_ref().is_some_and(|c| now >= c.expires) {
            self.invalidate();
            true
        } else {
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
        let (kind, process) = match process::select(sample.into_processes()) {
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
        let id = match &self.current {
            Some(current)
                if current.foreground == foreground
                    && current.kind == kind
                    && current.process.same_process(&process) =>
            {
                current.id
            }
            _ => Uuid::new_v4(),
        };
        let evidence = screen.map_or(Evidence::None, |screen| detect(kind, screen));
        let agent = Agent::new(id, kind, evidence)?;
        self.current = Some(Current {
            process,
            foreground,
            id,
            kind,
            expires: captured + lifetime,
        });
        Ok(Observation {
            status: Status::Observed,
            agent: Some(agent),
        })
    }
}

#[cfg(all(test, target_os = "linux"))]
mod tests;
