//! Observe a fork after the initiating operation confirmed its PTY write.
mod progress;

use super::{ForkChild, ForkNameAttempt, Shared, notice};
use crate::{
    auth::Secret,
    runtime::{
        agents::{self, Failure, ForkReader},
        lifecycle::ConnectionGrant,
        panes::{BindingRun, BindingScope, PromptActor},
    },
};
use progress::{Observation, Progress, Reason, Status};
use serde::Serialize;
use sodashitsu_agent_observation::{Kind, Request, State, Status as SampleStatus};
use sodashitsu_protocol::pane_invocation::parse_id;
use sodashitsu_pty::InputWrite;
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
    kind: Kind,
}

struct Entry {
    child: Child,
    status: Status,
    notice: notice::Plan,
    finished: Option<Instant>,
}

impl Entry {
    fn finish_when_settled(&mut self, now: Instant) {
        if self.status.terminal()
            && !matches!(
                self.notice,
                notice::Plan::Waiting(_) | notice::Plan::Sending
            )
        {
            self.finished = Some(now);
        }
    }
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
    #[allow(clippy::too_many_arguments)]
    pub(super) fn record(
        self: &Arc<Self>,
        shared: Arc<Shared>,
        secret: Secret,
        actor: Option<crate::runtime::bridge::realm::Actor>,
        operation_id: Uuid,
        child: &ForkChild,
        kind: Kind,
        notice: notice::Plan,
        notice_grant: Option<ConnectionGrant>,
        source_session: Option<(sodashitsu_protocol::agent_report::ReportedEngine, Uuid)>,
        name_attempt: Option<ForkNameAttempt>,
    ) {
        let Ok(request) = Request::new(child.workspace_id, child.pane_id, child.run_id) else {
            return;
        };
        let child = Child {
            request,
            run: child.run.clone(),
            kind,
        };
        let started = Instant::now();
        if self.insert(operation_id, child.clone(), notice, started) {
            let registry = self.clone();
            tokio::spawn(async move {
                registry
                    .monitor(
                        shared,
                        secret,
                        actor,
                        operation_id,
                        child,
                        started,
                        notice_grant,
                        source_session,
                        name_attempt,
                    )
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
            entry.finish_when_settled(now);
        }
    }

    fn begin_notice(&self, operation: Uuid) -> Option<Arc<str>> {
        let mut entries = self.entries.lock().ok()?;
        let entry = entries.get_mut(&operation)?;
        if let notice::Plan::Waiting(text) = &entry.notice {
            let text = text.clone();
            entry.notice = notice::Plan::Sending;
            Some(text)
        } else {
            None
        }
    }

    fn finish_notice(&self, operation: Uuid, outcome: notice::Plan) {
        if let Ok(mut entries) = self.entries.lock()
            && let Some(entry) = entries.get_mut(&operation)
            && matches!(
                entry.notice,
                notice::Plan::Waiting(_) | notice::Plan::Sending
            )
        {
            entry.notice = outcome;
            entry.finish_when_settled(Instant::now());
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
            kind: Kind::Claude,
        };
        Self::check_notice_lifetime_for_test(&child);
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

    #[cfg(test)]
    fn check_notice_lifetime_for_test(child: &Child) {
        let registry = Self::default();
        let now = Instant::now();
        for (number, status, outcome) in [
            (100, "partial", notice::Plan::Partial),
            (101, "outcome_unknown", notice::Plan::OutcomeUnknown),
        ] {
            let operation_id = Uuid::from_u128(number);
            assert!(registry.insert(
                operation_id,
                child.clone(),
                notice::Plan::Waiting(Arc::from("one notice")),
                now
            ));
            let query = StatusRequest {
                operation_id,
                child: child.request,
            };
            registry.update(operation_id, now, Status::Ready);
            assert!(
                registry.entries.lock().unwrap()[&operation_id]
                    .finished
                    .is_none()
            );
            assert_eq!(
                registry.begin_notice(operation_id).as_deref(),
                Some("one notice")
            );
            assert!(registry.begin_notice(operation_id).is_none());
            registry.finish_notice(operation_id, outcome);
            registry.finish_notice(operation_id, notice::Plan::Sent);
            assert!(
                registry.entries.lock().unwrap()[&operation_id]
                    .finished
                    .is_some()
            );
            let encoded = serde_json::to_value(registry.lookup_notice(query).unwrap()).unwrap();
            assert_eq!(encoded["status"], status);
            assert!(encoded.get("text").is_none());
            let wrong = StatusRequest {
                operation_id,
                child: Request::new(
                    child.request.workspace_id(),
                    child.request.pane_id(),
                    Uuid::from_u128(number + 100),
                )
                .unwrap(),
            };
            assert!(matches!(
                registry.lookup_notice(wrong),
                Err(Failure::NotFound)
            ));
        }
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

    #[allow(clippy::too_many_arguments)]
    async fn monitor(
        &self,
        shared: Arc<Shared>,
        secret: Secret,
        actor: Option<crate::runtime::bridge::realm::Actor>,
        operation: Uuid,
        child: Child,
        started: Instant,
        mut notice_grant: Option<ConnectionGrant>,
        source_session: Option<(sodashitsu_protocol::agent_report::ReportedEngine, Uuid)>,
        name_attempt: Option<ForkNameAttempt>,
    ) {
        let mut progress = Progress::new(started, child.kind);
        if notice_grant.is_some() {
            progress.wait_for_notice();
        }
        let mut next_sample = started;
        let mut shutdown = shared.clients.subscribe();
        let attachment = actor
            .as_ref()
            .map(crate::runtime::bridge::realm::Actor::downgrade);
        let reader = if notice_grant.is_some() {
            shared
                .agents
                .fork_input_reader(&secret, child.request, actor.as_ref())
        } else {
            shared
                .agents
                .fork_reader(&secret, child.request, actor.as_ref())
        };
        let mut reader = match reader {
            Ok(reader) => reader,
            Err(error) => {
                let reason = if error == Failure::Cancelled {
                    Reason::ServerStopping
                } else {
                    Reason::AuthenticationLost
                };
                self.update(operation, Instant::now(), Status::Failed { reason });
                self.finish_notice(operation, notice::Plan::Skipped(notice_reason(reason)));
                return;
            }
        };
        drop(actor);
        drop(secret);
        loop {
            if notice_grant.as_ref().is_some_and(|grant| {
                grant
                    .publish_with_attachment(attachment.as_ref(), || ())
                    .is_err()
            }) {
                self.finish_notice(
                    operation,
                    notice::Plan::Skipped(notice::Reason::AuthorityLost),
                );
                notice_grant = None;
                reader.release_input();
                progress.abandon_notice();
            }
            let (observed, manual_input, report) = tokio::select! {
                biased;
                _ = child.run.ended() => (Err(Reason::ChildChanged), None, None),
                _ = shutdown.changed() => (Err(Reason::ServerStopping), None, None),
                _ = tokio::time::sleep_until(progress.deadline().into()) => (Ok(Observation::Inconclusive), None, None),
                sample = async {
                    tokio::time::sleep_until(next_sample.into()).await;
                    let generation = notice_grant.as_ref().map(|_| child.run.manual_input_generation());
                    let mut sample = observe(&shared, &reader, &child, notice_grant.is_some()).await;
                    let report = if notice_grant.is_some() {
                        if let (Some((engine, session)), Ok(Observation::Agent { agent, input_ready })) = (source_session, &mut sample) {
                            let scope = fork_report(&shared, &reader, agent.id(), engine, session).await;
                            *input_ready &= scope.is_some();
                            scope
                        } else { None }
                    } else { None };
                    (sample, generation, report)
                } => sample,
            };
            let now = Instant::now();
            if source_session.is_some() && notice_grant.is_some() {
                progress.notice_report(report.as_ref().map(BindingScope::report_revision));
            }
            if manual_input.is_some()
                && !progress.notice_target_can_be_confirmed(child.run.manual_input_generation())
            {
                self.finish_notice(
                    operation,
                    notice::Plan::Skipped(notice::Reason::AgentChanged),
                );
                notice_grant = None;
                reader.release_input();
                progress.abandon_notice();
            } else if let Some(manual_input) = manual_input {
                progress.notice_sample(manual_input);
            }
            let status = match observed {
                Ok(observation) => progress.observe(now, observation),
                Err(reason) => Status::Failed { reason },
            };
            self.update(operation, now, status);
            match status {
                Status::Failed { reason } => {
                    self.finish_notice(operation, notice::Plan::Skipped(notice_reason(reason)));
                    return;
                }
                Status::Ready => {
                    // Observe through the ordinary owner path; readiness IDs are
                    // not names or input authority. The existing monitor owns
                    // the reservation until this bounded attempt settles.
                    if let Some(attempt) = &name_attempt {
                        let until = (Instant::now() + Duration::from_secs(4))
                            .min(attempt.deadline)
                            .min(progress.deadline());
                        let _ = shared
                            .panes
                            .observe_graph_name(
                                attempt.caller.clone(),
                                attempt.target,
                                attempt.operation_id,
                                until,
                            )
                            .await;
                    }
                    if let Some(grant) = notice_grant
                        && let Some(agent_id) = progress.agent_id()
                        && let Some(manual_input) = manual_input
                        && let Some(text) = self.begin_notice(operation)
                    {
                        let actor = PromptActor {
                            id: agent_id,
                            kind: child.kind,
                            context: shared.agents.clone(),
                        };
                        let receipt = if let Some(proof) = reader.take_input(agent_id) {
                            child
                                .run
                                .fork_notice_with_report(
                                    grant.clone(),
                                    attachment.clone(),
                                    actor,
                                    proof,
                                    manual_input,
                                    text,
                                    progress.deadline(),
                                    report,
                                )
                                .await
                        } else {
                            InputWrite::Unwritten
                        };
                        self.finish_notice(
                            operation,
                            notice_outcome(receipt, &grant, attachment.as_ref(), &child.run),
                        );
                    }
                    return;
                }
                _ => {}
            }
            next_sample = now + SAMPLE_INTERVAL;
        }
    }
}

fn notice_reason(reason: Reason) -> notice::Reason {
    match reason {
        Reason::DetectionTimeout => notice::Reason::DetectionTimeout,
        Reason::ReadinessTimeout => notice::Reason::ReadinessTimeout,
        Reason::AgentChanged => notice::Reason::AgentChanged,
        Reason::WrongEngine => notice::Reason::WrongEngine,
        Reason::ChildChanged => notice::Reason::ChildChanged,
        Reason::AuthenticationLost => notice::Reason::AuthorityLost,
        Reason::Capacity => notice::Reason::Capacity,
        Reason::ServerStopping => notice::Reason::ServerStopping,
    }
}

fn notice_outcome(
    receipt: InputWrite,
    grant: &ConnectionGrant,
    attachment: Option<&crate::runtime::bridge::realm::WeakActor>,
    run: &BindingRun,
) -> notice::Plan {
    match receipt {
        InputWrite::Written(bytes) if bytes > 0 => notice::Plan::Sent,
        InputWrite::Partial(_) => notice::Plan::Partial,
        InputWrite::Unknown => notice::Plan::OutcomeUnknown,
        InputWrite::Written(_) | InputWrite::Unwritten => notice::Plan::Skipped(
            if grant.publish_with_attachment(attachment, || ()).is_err() {
                notice::Reason::AuthorityLost
            } else if !run.is_current() {
                notice::Reason::ChildChanged
            } else {
                notice::Reason::NotWritten
            },
        ),
    }
}

fn expire(entries: &mut BTreeMap<Uuid, Entry>, now: Instant) {
    entries.retain(|_, entry| {
        entry
            .finished
            .is_none_or(|finished| now.saturating_duration_since(finished) < RETENTION)
    });
}

async fn fork_report(
    shared: &Shared,
    reader: &ForkReader,
    agent: Uuid,
    expected: sodashitsu_protocol::agent_report::ReportedEngine,
    session_target: Uuid,
) -> Option<BindingScope> {
    let actor = reader.input_actor(agent)?;
    let target = shared.agents.bind_fork_read(reader).ok()?;
    let scope = shared.panes.fork_binding_scope(target).await.ok()?;
    let (engine, session) = super::reported_session(scope.check_report().ok()?).ok()?;
    if !fork_report_matches(expected, session_target, engine, session)
        || !scope.matches_reported_actor(&actor)
    {
        return None;
    }
    Some(scope)
}

fn fork_report_matches(
    expected: sodashitsu_protocol::agent_report::ReportedEngine,
    target: Uuid,
    actual: sodashitsu_protocol::agent_report::ReportedEngine,
    session: Uuid,
) -> bool {
    use sodashitsu_protocol::agent_report::{Engine, ReportedEngine};
    expected == actual
        && match expected {
            ReportedEngine::Core(Engine::Codex) => session != target,
            ReportedEngine::Muse | ReportedEngine::Copilot => session == target,
            _ => false,
        }
}

async fn observe(
    shared: &Shared,
    reader: &ForkReader,
    child: &Child,
    for_notice: bool,
) -> Result<Observation, Reason> {
    let request = child.request;
    // A display watch can occupy the same observation slot on a fixed cadence.
    // Retry only an explicit Busy once with a fresh target and admission. The
    // caller's select continues to bound both attempts by run and deadline.
    let mut retried = false;
    let sample = loop {
        let result = async {
            let target = shared.agents.bind_fork_read(reader)?;
            shared
                .panes
                .observe_agent(shared.agents.admit(target)?)
                .await
        }
        .await;
        if matches!(result, Err(Failure::Busy)) && !retried {
            retried = true;
            tokio::time::sleep(agents::RUN_INTERVAL).await;
            continue;
        }
        break result;
    };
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
        let input_ready =
            !for_notice || agent.state() != State::Idle || reader.has_input(agent.id());
        return Ok(Observation::Agent { agent, input_ready });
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
    fn muse_notice_requires_exact_new_session_and_codex_still_requires_a_new_one() {
        use sodashitsu_protocol::agent_report::{Engine, ReportedEngine};
        let new = Uuid::from_u128(2);
        let old = Uuid::from_u128(1);
        assert!(fork_report_matches(
            ReportedEngine::Muse,
            new,
            ReportedEngine::Muse,
            new
        ));
        assert!(!fork_report_matches(
            ReportedEngine::Muse,
            new,
            ReportedEngine::Muse,
            old
        ));
        assert!(!fork_report_matches(
            ReportedEngine::Muse,
            new,
            ReportedEngine::Core(Engine::Codex),
            new
        ));
        assert!(fork_report_matches(
            ReportedEngine::Copilot,
            new,
            ReportedEngine::Copilot,
            new
        ));
        assert!(!fork_report_matches(
            ReportedEngine::Copilot,
            new,
            ReportedEngine::Copilot,
            old
        ));
        assert!(!fork_report_matches(
            ReportedEngine::Copilot,
            new,
            ReportedEngine::Muse,
            new
        ));
        assert!(fork_report_matches(
            ReportedEngine::Core(Engine::Codex),
            old,
            ReportedEngine::Core(Engine::Codex),
            new
        ));
        assert!(!fork_report_matches(
            ReportedEngine::Core(Engine::Codex),
            old,
            ReportedEngine::Core(Engine::Codex),
            old
        ));
    }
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
