//! Observe a fork after the initiating operation confirmed its PTY write.
mod progress;

use super::{ForkChild, Shared};
use crate::{
    auth::Secret,
    runtime::{
        agents::{self, Failure},
        caller::CallerGrant,
        panes::BindingRun,
    },
};
use progress::{Observation, Progress, Reason, Status};
use sodashitsu_agent_observation::{Request, Status as SampleStatus};
use std::{
    collections::BTreeMap,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};
use uuid::Uuid;

const MAX_ACTIVE: usize = 4;
const MAX_ENTRIES: usize = 64;
const RETENTION: Duration = Duration::from_secs(5 * 60);
const SAMPLE_INTERVAL: Duration = Duration::from_secs(1);

#[derive(Clone)]
struct Child {
    request: Request,
    run: BindingRun,
}

struct Entry {
    child: Child,
    status: Status,
    finished: Option<Instant>,
}

#[derive(Default)]
pub(in crate::runtime) struct Registry {
    entries: Mutex<BTreeMap<Uuid, Entry>>,
}

impl Registry {
    pub(super) fn record(
        self: &Arc<Self>,
        shared: Arc<Shared>,
        secret: Secret,
        operation_id: Uuid,
        child: &ForkChild,
    ) {
        let Ok(request) = Request::new(child.workspace_id, child.pane_id, child.run_id) else {
            return;
        };
        let child = Child {
            request,
            run: child.run.clone(),
        };
        let started = Instant::now();
        if self.insert(operation_id, child.clone(), started) {
            let registry = self.clone();
            tokio::spawn(async move {
                registry
                    .monitor(shared, secret, operation_id, child, started)
                    .await;
            });
        }
    }

    fn insert(&self, operation: Uuid, child: Child, now: Instant) -> bool {
        let Ok(mut entries) = self.entries.lock() else {
            return false;
        };
        expire(&mut entries, now);
        if entries.contains_key(&operation) {
            return false;
        }
        if entries.len() == MAX_ENTRIES {
            let Some(oldest) = entries
                .iter()
                .filter_map(|(id, entry)| entry.finished.map(|finished| (*id, finished)))
                .min_by_key(|(_, finished)| *finished)
                .map(|(id, _)| id)
            else {
                return false;
            };
            entries.remove(&oldest);
        }
        let active = entries
            .values()
            .filter(|entry| entry.finished.is_none())
            .count();
        let (status, finished) = if active < MAX_ACTIVE {
            (Status::Detecting, None)
        } else {
            (
                Status::Failed {
                    reason: Reason::Capacity,
                },
                Some(now),
            )
        };
        entries.insert(
            operation,
            Entry {
                child,
                status,
                finished,
            },
        );
        finished.is_none()
    }

    fn update(&self, operation: Uuid, now: Instant, status: Status) {
        if let Ok(mut entries) = self.entries.lock()
            && let Some(entry) = entries.get_mut(&operation)
            && entry.finished.is_none()
        {
            entry.status = status;
            entry.finished = status.terminal().then_some(now);
        }
    }

    #[cfg(test)]
    pub(in crate::runtime) fn contains_child(&self, operation: Uuid, request: Request) -> bool {
        self.entries.lock().is_ok_and(|entries| {
            entries
                .get(&operation)
                .is_some_and(|entry| entry.child.request == request && entry.child.run.is_current())
        })
    }

    async fn monitor(
        &self,
        shared: Arc<Shared>,
        secret: Secret,
        operation: Uuid,
        child: Child,
        started: Instant,
    ) {
        let mut progress = Progress::new(started);
        let mut next_sample = started;
        let mut shutdown = shared.clients.subscribe();
        let Ok(caller) = shared.agents.caller(secret) else {
            self.update(
                operation,
                Instant::now(),
                Status::Failed {
                    reason: Reason::AuthenticationLost,
                },
            );
            return;
        };
        loop {
            let observed = tokio::select! {
                biased;
                _ = child.run.ended() => Err(Reason::ChildChanged),
                _ = shutdown.changed() => Err(Reason::ServerStopping),
                _ = tokio::time::sleep_until(progress.deadline().into()) => Ok(Observation::Inconclusive),
                sample = async {
                    tokio::time::sleep_until(next_sample.into()).await;
                    observe(&shared, &caller, child.request).await
                } => sample,
            };
            let now = Instant::now();
            let status = match observed {
                Ok(observation) => progress.observe(now, observation),
                Err(reason) => Status::Failed { reason },
            };
            self.update(operation, now, status);
            if status.terminal() {
                return;
            }
            next_sample = now + SAMPLE_INTERVAL;
        }
    }
}

fn expire(entries: &mut BTreeMap<Uuid, Entry>, now: Instant) {
    entries.retain(|_, entry| {
        entry
            .finished
            .is_none_or(|finished| now.saturating_duration_since(finished) < RETENTION)
    });
}

async fn observe(
    shared: &Shared,
    caller: &CallerGrant,
    request: Request,
) -> Result<Observation, Reason> {
    let sample = async {
        let target = shared.agents.bind(caller.clone(), request)?;
        shared
            .panes
            .observe_agent(shared.agents.admit(target)?)
            .await
    }
    .await;
    let sample = match sample {
        Ok(sample) => sample,
        Err(Failure::Unauthorized) => return Err(Reason::AuthenticationLost),
        Err(Failure::Changed | Failure::NotFound) => return Err(Reason::ChildChanged),
        Err(Failure::Cancelled) => return Err(Reason::ServerStopping),
        Err(_) => return Ok(Observation::Inconclusive),
    };
    if !agents::now().is_ok_and(|now| sample.fresh_at(now)) || sample.request() != request {
        return Ok(Observation::Inconclusive);
    }
    if let Some(agent) = sample.agent() {
        return Ok(Observation::Agent(agent));
    }
    match sample.status() {
        SampleStatus::NotRunning | SampleStatus::Stale => Err(Reason::ChildChanged),
        SampleStatus::Unrecognized => Ok(Observation::Absent),
        _ => Ok(Observation::Inconclusive),
    }
}
