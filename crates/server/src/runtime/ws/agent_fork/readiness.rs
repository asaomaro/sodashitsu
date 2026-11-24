//! Observe a fork after the initiating operation confirmed its PTY write.
mod progress;

use super::{ForkChild, Shared, notice};
use crate::{
    auth::Secret,
    runtime::{
        agents::{self, Failure, ForkReader},
        panes::BindingRun,
    },
};
use progress::{Observation, Progress, Reason, Status};
use serde::Serialize;
use sodashitsu_agent_observation::{Request, Status as SampleStatus};
use sodashitsu_protocol::pane_invocation::parse_id;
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
    notice: notice::Plan,
    finished: Option<Instant>,
}

#[derive(Clone, Copy)]
pub(in crate::runtime::ws) struct StatusRequest {
    operation_id: Uuid,
    child: Request,
}

impl StatusRequest {
    pub(in crate::runtime::ws) fn parse(value: serde_json::Value) -> agents::Result<Self> {
        let serde_json::Value::Object(mut fields) = value else {
            return Err(Failure::Invalid);
        };
        let operation_id = fields
            .remove("operation_id")
            .and_then(|raw| raw.as_str().and_then(parse_id))
            .ok_or(Failure::Invalid)?;
        let child = Request::parse_value(serde_json::Value::Object(fields))
            .map_err(|_| Failure::Invalid)?;
        Ok(Self {
            operation_id,
            child,
        })
    }
}

#[derive(Serialize)]
pub(in crate::runtime::ws) struct Response {
    operation_id: Uuid,
    child: Request,
    #[serde(flatten)]
    status: Status,
}

#[derive(Serialize)]
pub(in crate::runtime::ws) struct NoticeResponse {
    operation_id: Uuid,
    child: Request,
    #[serde(flatten)]
    status: notice::Status,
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
        notice: notice::Plan,
    ) {
        let Ok(request) = Request::new(child.workspace_id, child.pane_id, child.run_id) else {
            return;
        };
        let child = Child {
            request,
            run: child.run.clone(),
        };
        let started = Instant::now();
        if self.insert(operation_id, child.clone(), notice, started) {
            let registry = self.clone();
            tokio::spawn(async move {
                registry
                    .monitor(shared, secret, operation_id, child, started)
                    .await;
            });
        }
    }

    fn insert(&self, operation: Uuid, child: Child, notice: notice::Plan, now: Instant) -> bool {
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
        let notice = if finished.is_some() && matches!(notice, notice::Plan::Waiting(_)) {
            notice::Plan::Skipped(notice::Reason::Capacity)
        } else {
            notice
        };
        entries.insert(
            operation,
            Entry {
                child,
                status,
                notice,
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

    #[cfg(test)]
    pub(in crate::runtime) fn check_limits_for_test(fork_child: &ForkChild) {
        let child = Child {
            request: Request::new(
                fork_child.workspace_id,
                fork_child.pane_id,
                fork_child.run_id,
            )
            .unwrap(),
            run: fork_child.run.clone(),
        };
        let registry = Self::default();
        let now = Instant::now();
        for id in 1..=MAX_ACTIVE {
            assert!(registry.insert(
                Uuid::from_u128(id as u128),
                child.clone(),
                notice::Plan::Off,
                now
            ));
        }
        let excess = Uuid::from_u128(MAX_ACTIVE as u128 + 1);
        assert!(!registry.insert(
            excess,
            child.clone(),
            notice::Plan::Waiting(Arc::from("notice")),
            now
        ));
        let notice = registry
            .lookup_notice(StatusRequest {
                operation_id: excess,
                child: child.request,
            })
            .unwrap();
        assert_eq!(serde_json::to_value(notice).unwrap()["reason"], "capacity");
        let (limited, _) = registry
            .lookup(StatusRequest {
                operation_id: excess,
                child: child.request,
            })
            .unwrap();
        assert_eq!(
            limited.status,
            Status::Failed {
                reason: Reason::Capacity
            }
        );
        for id in MAX_ACTIVE + 2..=MAX_ENTRIES + 2 {
            assert!(!registry.insert(
                Uuid::from_u128(id as u128),
                child.clone(),
                notice::Plan::Off,
                now
            ));
        }
        assert_eq!(registry.entries.lock().unwrap().len(), MAX_ENTRIES);
        registry.update(Uuid::from_u128(1), now, Status::Ready);
        assert!(registry.insert(Uuid::from_u128(1000), child, notice::Plan::Off, now));
        let mut entries = registry.entries.lock().unwrap();
        expire(&mut entries, now + RETENTION);
        assert_eq!(entries.len(), MAX_ACTIVE);
        assert!(entries.values().all(|entry| entry.finished.is_none()));
    }

    pub(in crate::runtime::ws) fn lookup(
        &self,
        request: StatusRequest,
    ) -> agents::Result<(Response, Option<BindingRun>)> {
        let (status, run) = {
            let mut entries = self.entries.lock().map_err(|_| Failure::Internal)?;
            expire(&mut entries, Instant::now());
            let entry = entries
                .get(&request.operation_id)
                .filter(|entry| entry.child.request == request.child)
                .ok_or(Failure::NotFound)?;
            (entry.status, entry.child.run.clone())
        };
        let (status, run) = if run.is_current() {
            (status, Some(run))
        } else {
            (
                Status::Failed {
                    reason: Reason::ChildChanged,
                },
                None,
            )
        };
        Ok((
            Response {
                operation_id: request.operation_id,
                child: request.child,
                status,
            },
            run,
        ))
    }

    pub(in crate::runtime::ws) fn lookup_notice(
        &self,
        request: StatusRequest,
    ) -> agents::Result<NoticeResponse> {
        let mut entries = self.entries.lock().map_err(|_| Failure::Internal)?;
        expire(&mut entries, Instant::now());
        let entry = entries
            .get(&request.operation_id)
            .filter(|entry| entry.child.request == request.child)
            .ok_or(Failure::NotFound)?;
        Ok(NoticeResponse {
            operation_id: request.operation_id,
            child: request.child,
            status: entry.notice.status(),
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
        let reader = match shared.agents.fork_reader(&secret, child.request) {
            Ok(reader) => reader,
            Err(error) => {
                let reason = if error == Failure::Cancelled {
                    Reason::ServerStopping
                } else {
                    Reason::AuthenticationLost
                };
                self.update(operation, Instant::now(), Status::Failed { reason });
                return;
            }
        };
        drop(secret);
        loop {
            let observed = tokio::select! {
                biased;
                _ = child.run.ended() => Err(Reason::ChildChanged),
                _ = shutdown.changed() => Err(Reason::ServerStopping),
                _ = tokio::time::sleep_until(progress.deadline().into()) => Ok(Observation::Inconclusive),
                sample = async {
                    tokio::time::sleep_until(next_sample.into()).await;
                    observe(&shared, &reader, &child).await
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
    reader: &ForkReader,
    child: &Child,
) -> Result<Observation, Reason> {
    let request = child.request;
    let sample = async {
        let target = shared.agents.bind_fork_read(reader)?;
        shared
            .panes
            .observe_agent(shared.agents.admit(target)?)
            .await
    }
    .await;
    let sample = match sample {
        Ok(sample) => sample,
        Err(Failure::Unauthorized) => return Err(Reason::AuthenticationLost),
        Err(Failure::Changed | Failure::NotFound) if !child.run.is_current() => {
            return Err(Reason::ChildChanged);
        }
        Err(Failure::Cancelled) => return Err(Reason::ServerStopping),
        Err(_) => return Ok(Observation::Inconclusive),
    };
    if !agents::now().is_ok_and(|now| sample.fresh_at(now)) || sample.request() != request {
        return Ok(Observation::Inconclusive);
    }
    if let Some(agent) = sample.agent() {
        return Ok(Observation::Agent(agent));
    }
    no_agent_observation(sample.status(), child.run.is_current())
}

fn no_agent_observation(status: SampleStatus, current_run: bool) -> Result<Observation, Reason> {
    match status {
        SampleStatus::NotRunning | SampleStatus::Stale if !current_run => Err(Reason::ChildChanged),
        SampleStatus::Unrecognized => Ok(Observation::Absent),
        _ => Ok(Observation::Inconclusive),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fork_readiness_rechecks_an_inconclusive_sample_on_the_same_live_run() {
        for status in [SampleStatus::Stale, SampleStatus::NotRunning] {
            assert!(matches!(
                no_agent_observation(status, true),
                Ok(Observation::Inconclusive)
            ));
            assert!(matches!(
                no_agent_observation(status, false),
                Err(Reason::ChildChanged)
            ));
        }
        assert!(matches!(
            no_agent_observation(SampleStatus::Unrecognized, true),
            Ok(Observation::Absent)
        ));
    }
}
