#[cfg(target_os = "linux")]
#[path = "agent_start.rs"]
pub(super) mod agent_start;
#[cfg(target_os = "linux")]
#[path = "approval_reply.rs"]
pub(super) mod approval_reply;
#[cfg(target_os = "linux")]
#[path = "current_split.rs"]
mod current_split;
#[cfg(target_os = "linux")]
#[path = "custom_commands.rs"]
mod custom_commands;
#[cfg(target_os = "linux")]
#[path = "custom_commands_popup.rs"]
mod custom_commands_popup;
#[cfg(target_os = "linux")]
#[path = "fork_child.rs"]
pub(super) mod fork_child;
#[cfg(target_os = "linux")]
#[path = "graph_lineage.rs"]
mod graph_lineage;
#[cfg(target_os = "linux")]
#[path = "graph_remote_input.rs"]
pub(in crate::runtime) mod graph_remote_input;
#[cfg(target_os = "linux")]
#[path = "graph_remote_peers.rs"]
mod graph_remote_peers;
#[path = "pane_arrangement.rs"]
mod pane_arrangement;
#[path = "pane_management.rs"]
mod pane_management;
#[path = "pane_transfer.rs"]
mod pane_transfer;
#[cfg(target_os = "linux")]
#[path = "remote_approval_recipients.rs"]
pub(in crate::runtime) mod remote_approval_recipients;
#[path = "tab_management.rs"]
mod tab_management;
#[path = "terminal_launch.rs"]
mod terminal_launch;
#[path = "topology.rs"]
mod topology;
#[path = "workspace_management.rs"]
mod workspace_management;
#[path = "workspace_organization.rs"]
mod workspace_organization;
#[cfg(target_os = "linux")]
#[path = "worktree_management.rs"]
mod worktree_management;
#[cfg(target_os = "linux")]
use super::notifications::{NoticeChanges, NoticeState, ObservedNotice, WorkspaceChanges};
use super::{
    AuthenticatedJob, Job, Operation, Source,
    owner::{self, Handle},
    snapshot::{self, ExitInfo, PaneInfo, TextSnapshot},
    valid_path,
};
#[cfg(target_os = "linux")]
use super::{
    GraphRevision, GraphSettingsRequest,
    graph_delivery::{GraphDelivery, LIMIT_EVENT_CAPACITY, LimitEvent},
    graph_history::RunEvent,
    graph_sampling::{self, GraphSampling},
    graph_worktrees::{Origin, Target, Worktrees},
};
use crate::runtime::lifecycle::ConnectionGrant;
#[cfg(target_os = "linux")]
use crate::runtime::lifecycle::RunSendGate;
use crate::{
    auth::AuthService,
    runtime::{
        Error, Result,
        lifecycle::{Clients, Status},
        storage::StateFiles,
    },
};
use serde_json::{Value, json};
use sodashitsu_domain::{Focus, Pane, SessionDocument, Workspace};
#[cfg(target_os = "linux")]
use sodashitsu_domain::{graph_layout, graph_links};
use sodashitsu_protocol::pane_invocation::{CAPABILITY_ENV, PANE_ENV, RUN_ENV, SOCKET_ENV};
#[cfg(target_os = "linux")]
use sodashitsu_protocol::{
    agent_report,
    pane_invocation::{self, CAPABILITY_BYTES, Capability, Failure, Reply},
};
use sodashitsu_pty::{ExitReport, Geometry, SpawnSpec};
use sodashitsu_terminal::{LiveSession, render::RenderBudget};
#[cfg(target_os = "linux")]
use std::collections::HashSet;
use std::{
    collections::BTreeMap,
    ffi::OsString,
    sync::Arc,
    time::{Instant, SystemTime, UNIX_EPOCH},
};
use tokio::sync::{Semaphore, mpsc};
use uuid::Uuid;

struct PaneRun {
    id: Uuid,
    #[cfg(target_os = "linux")]
    capability: Option<Capability>,
}

// Retry only Busy before an observation is admitted. Keep the original
// completion deadline and avoid scheduling an already-due busy loop.
#[cfg(target_os = "linux")]
fn retry_completion_admission(
    started: &std::sync::atomic::AtomicBool,
    retry_at: &mut Option<Instant>,
    now: Instant,
    deadline: Instant,
) {
    *retry_at = Some((now + std::time::Duration::from_millis(100)).min(deadline));
    started.store(false, std::sync::atomic::Ordering::Release);
}

#[cfg(target_os = "linux")]
enum CompletionFlight {
    BeforeCaptureBusy,
    Confirmed(Option<Instant>),
}

#[cfg(target_os = "linux")]
struct AutoTicket {
    request: sodashitsu_agent_observation::Request,
    revision: Uuid,
    workspace_epoch: u64,
    engine: agent_report::Engine,
    session: agent_report::SessionId,
    due: tokio::time::Instant,
}

#[cfg(target_os = "linux")]
struct ClaudeCompletionCandidate<P> {
    session: agent_report::SessionId,
    prompt: Uuid,
    origin: P,
}

#[cfg(all(test, target_os = "linux"))]
mod auto_candidate_tests {
    use super::*;
    #[test]
    fn only_confirmed_completion_consumes_matching_submit() {
        let session =
            agent_report::SessionId::parse("11111111-1111-4111-8111-111111111111").unwrap();
        let prompt = Uuid::from_u128(10);
        let mut pending = Some(ClaudeCompletionCandidate {
            session: session.clone(),
            prompt,
            origin: 4u8,
        });
        assert!(
            ClaudeCompletionCandidate::matched(
                &pending,
                &session,
                Uuid::from_u128(11),
                Some(&4),
                |a, b| a == b
            )
            .is_none()
        );
        assert!(
            ClaudeCompletionCandidate::matched(&pending, &session, prompt, Some(&5), |a, b| a == b)
                .is_none()
        );
        assert_eq!(
            ClaudeCompletionCandidate::matched(&pending, &session, prompt, Some(&4), |a, b| a == b),
            Some(4)
        );
        // A non-idle observation does not consume the candidate; a later Stop can retry.
        assert_eq!(
            ClaudeCompletionCandidate::matched(&pending, &session, prompt, Some(&4), |a, b| a == b),
            Some(4)
        );
        pending.take(); // successful, current completion has settled
        assert!(
            ClaudeCompletionCandidate::matched(&pending, &session, prompt, Some(&4), |a, b| a == b)
                .is_none()
        );
    }
}

#[cfg(target_os = "linux")]
impl<P: Clone> ClaudeCompletionCandidate<P> {
    fn matched(
        slot: &Option<Self>,
        session: &agent_report::SessionId,
        prompt: Uuid,
        proof: Option<&P>,
        same: impl FnOnce(&P, &P) -> bool,
    ) -> Option<P> {
        slot.as_ref()
            .filter(|candidate| {
                candidate.session == *session
                    && candidate.prompt == prompt
                    && proof.is_some_and(|p| same(&candidate.origin, p))
            })
            .map(|candidate| candidate.origin.clone())
    }
}

#[cfg(target_os = "linux")]
struct DisplayInterest {
    panes: Vec<sodashitsu_protocol::agent_display::Pane>,
    grant: ConnectionGrant,
    caller: crate::runtime::caller::CallerGrant,
    scope: std::sync::Weak<()>,
}
#[cfg(target_os = "linux")]
struct DisplayPending {
    pane: Uuid,
    target: crate::runtime::agents::Target,
    grant: ConnectionGrant,
    scope: std::sync::Weak<()>,
    receive: tokio::sync::oneshot::Receiver<
        crate::runtime::agents::Result<sodashitsu_agent_observation::Reply>,
    >,
}

#[cfg(target_os = "linux")]
struct ReservedProjectInvocation {
    run: Uuid,
    capability: Capability,
    readiness:
        tokio::sync::watch::Receiver<crate::runtime::operator_requests::project_read::Readiness>,
}

#[cfg(target_os = "linux")]
struct ReportGeneration {
    gate: Arc<RunSendGate>,
    revision: Uuid,
    cursor: sodashitsu_agent_usage::cursor::Accumulator,
    cursor_gate: Arc<RunSendGate>,
}

#[cfg(target_os = "linux")]
impl Default for ReportGeneration {
    fn default() -> Self {
        Self {
            gate: Arc::default(),
            revision: Uuid::new_v4(),
            cursor: Default::default(),
            cursor_gate: Arc::default(),
        }
    }
}

#[cfg(target_os = "linux")]
struct PendingQuota {
    report: sodashitsu_protocol::agent_usage_report::Report,
    origin: Arc<super::super::pane_invocation::ReportOrigin>,
    run: Uuid,
    next: tokio::time::Instant,
    retry: u8,
}
#[cfg(target_os = "linux")]
fn quota_session_matches(raw: &str, expected: Uuid) -> bool {
    // SessionId preserves case and may hold non-UUID provider IDs. Accept only
    // the standard hyphenated UUID form, comparing UUID values symmetrically.
    raw.len() == 36
        && Uuid::parse_str(raw)
            .is_ok_and(|parsed| parsed == expected && raw.eq_ignore_ascii_case(&parsed.to_string()))
}
#[cfg(all(test, target_os = "linux"))]
#[test]
fn quota_session_requires_standard_uuid_with_case_insensitive_identity() {
    let id = Uuid::parse_str("abcdefab-cdef-4abc-8def-abcdefabcdef").unwrap();
    assert!(quota_session_matches(
        "abcdefab-cdef-4abc-8def-abcdefabcdef",
        id
    ));
    assert!(quota_session_matches(
        "ABCDEFAB-CDEF-4ABC-8DEF-ABCDEFABCDEF",
        id
    ));
    assert!(!quota_session_matches(
        "abcdefabcdef4abc8defabcdefabcdef",
        id
    ));
    assert!(!quota_session_matches("not-a-uuid", id));
}

#[cfg(target_os = "linux")]
enum QuotaVerdict {
    Accept,
    Hold,
    Reject,
}

struct Slot {
    #[cfg(target_os = "linux")]
    agents: Arc<super::super::agents::Context>,
    stop_pending: bool,
    #[cfg(target_os = "linux")]
    operator_hold: Option<std::sync::Weak<crate::runtime::operator_requests::OperatorLaunch>>,
    #[cfg(target_os = "linux")]
    project_invocation: Option<ReservedProjectInvocation>,
    pane: Pane,
    run_id: Option<Uuid>,
    render_sequence: u64,
    handle: Option<Handle>,
    #[cfg(target_os = "linux")]
    capability: Option<Capability>,
    #[cfg(target_os = "linux")]
    report: agent_report::Reports,
    #[cfg(target_os = "linux")]
    report_origin: Option<Arc<super::super::pane_invocation::ReportOrigin>>,
    #[cfg(target_os = "linux")]
    resume_consumed: Vec<Arc<super::super::pane_invocation::ReportOrigin>>,
    #[cfg(target_os = "linux")]
    resume_full: bool,
    #[cfg(target_os = "linux")]
    resume_image: Option<sodashitsu_pty::ProcessImage>,
    #[cfg(target_os = "linux")]
    agy_hook_image: Option<(agent_report::ReportedEngine, sodashitsu_pty::ProcessImage)>,
    #[cfg(target_os = "linux")]
    pending_quota: Option<PendingQuota>,
    #[cfg(target_os = "linux")]
    completion_start: Option<Arc<super::super::pane_invocation::ReportOrigin>>,
    #[cfg(target_os = "linux")]
    completion_candidate: Option<
        super::notifications::CompletionCandidate<Arc<super::super::pane_invocation::ReportOrigin>>,
    >,
    #[cfg(target_os = "linux")]
    completion_check: Option<Arc<super::CompletionScope>>,
    #[cfg(target_os = "linux")]
    completion_retry_at: Option<Instant>,
    #[cfg(target_os = "linux")]
    auto_pending: Option<AutoTicket>,
    #[cfg(target_os = "linux")]
    claude_completion:
        Option<ClaudeCompletionCandidate<Arc<super::super::pane_invocation::ReportOrigin>>>,
    #[cfg(target_os = "linux")]
    lineage_parent: Option<pane_invocation::Target>,
    #[cfg(target_os = "linux")]
    notices: NoticeState,
    #[cfg(target_os = "linux")]
    report_generation: Option<ReportGeneration>,
    #[cfg(target_os = "linux")]
    prompt_session_changed: bool,
    #[cfg(target_os = "linux")]
    active_prompt: Option<std::sync::Weak<sodashitsu_pty::InputGate>>,
    terminal: Option<LiveSession>,
    exit: Option<ExitReport>,
    error: Option<&'static str>,
}
impl Slot {
    fn new(
        pane: Pane,
        #[cfg(target_os = "linux")] notices: WorkspaceChanges,
        #[cfg(target_os = "linux")] agents: Arc<super::super::agents::Context>,
    ) -> Self {
        Self {
            #[cfg(target_os = "linux")]
            agents,
            stop_pending: false,
            #[cfg(target_os = "linux")]
            operator_hold: None,
            #[cfg(target_os = "linux")]
            project_invocation: None,
            pane,
            run_id: None,
            render_sequence: 0,
            handle: None,
            #[cfg(target_os = "linux")]
            capability: None,
            #[cfg(target_os = "linux")]
            report: agent_report::Reports::default(),
            #[cfg(target_os = "linux")]
            report_origin: None,
            #[cfg(target_os = "linux")]
            resume_consumed: Vec::new(),
            #[cfg(target_os = "linux")]
            resume_full: false,
            #[cfg(target_os = "linux")]
            resume_image: None,
            #[cfg(target_os = "linux")]
            agy_hook_image: None,
            #[cfg(target_os = "linux")]
            pending_quota: None,
            #[cfg(target_os = "linux")]
            completion_start: None,
            #[cfg(target_os = "linux")]
            completion_candidate: None,
            #[cfg(target_os = "linux")]
            completion_check: None,
            #[cfg(target_os = "linux")]
            completion_retry_at: None,
            #[cfg(target_os = "linux")]
            auto_pending: None,
            #[cfg(target_os = "linux")]
            claude_completion: None,
            #[cfg(target_os = "linux")]
            lineage_parent: None,
            #[cfg(target_os = "linux")]
            notices: NoticeState::new(notices),
            #[cfg(target_os = "linux")]
            report_generation: None,
            #[cfg(target_os = "linux")]
            prompt_session_changed: false,
            #[cfg(target_os = "linux")]
            active_prompt: None,
            terminal: None,
            exit: None,
            error: None,
        }
    }

    fn install(&mut self, run: PaneRun, handle: Handle) {
        #[cfg(target_os = "linux")]
        handle.bind_graph_run(self.pane.id, run.id);
        #[cfg(target_os = "linux")]
        if let Some(previous) = self.run_id {
            drop(self.agents.names.remove_pane_run(self.pane.id, previous));
        }
        self.run_id = Some(run.id);
        self.handle = Some(handle);
        #[cfg(target_os = "linux")]
        {
            self.resume_consumed.clear();
            self.resume_full = false;
            self.capability = run.capability;
            self.project_invocation = None;
            self.lineage_parent = None;
            self.clear_report();
        }
    }

    #[cfg(target_os = "linux")]
    fn consume_resume(&mut self, origin: Arc<super::super::pane_invocation::ReportOrigin>) -> bool {
        if self.resume_full
            || self
                .resume_consumed
                .iter()
                .any(|old| old.same_birth(&origin))
        {
            return false;
        }
        self.resume_consumed.retain(|old| !old.exited());
        if self.resume_consumed.len() >= 64 {
            self.resume_full = true;
            return false;
        }
        self.resume_consumed.push(origin);
        true
    }

    // Called only after an owner observation has completed, before taking
    // source/publication guards. Failed or inconclusive checks never attach.
    #[cfg(target_os = "linux")]
    fn poll_resume(&mut self) {
        let retired = self.resume_image.is_some()
            && self.report_origin.as_ref().is_some_and(|origin| {
                self.handle.as_ref().is_some_and(|handle| {
                    matches!(
                        origin.report_foreground_status(&handle.directory_probe()),
                        Ok(false)
                    )
                })
            });
        if retired {
            self.clear_report();
        }
        let Some(handle) = self.handle.as_ref() else {
            return;
        };
        let Some(candidate) = handle.take_resume_candidate() else {
            return;
        };
        if !self.active_run(candidate.run)
            || candidate.epoch != handle.resume_epoch()
            || Instant::now() >= candidate.expires
        {
            return;
        }
        let probe = handle.directory_probe();
        if let Some((kind, old)) = &self.agy_hook_image {
            let changed = match &candidate.evidence {
                super::super::agents::ResumeEvidence::Other => true,
                super::super::agents::ResumeEvidence::Provider { session, image, .. } => {
                    !matches!(
                        (kind, session),
                        (
                            agent_report::ReportedEngine::Agy,
                            sodashitsu_agent_observation::ResumeSession::Agy(_)
                        ) | (
                            agent_report::ReportedEngine::Grok,
                            sodashitsu_agent_observation::ResumeSession::Grok(_)
                        ) | (
                            agent_report::ReportedEngine::Cursor,
                            sodashitsu_agent_observation::ResumeSession::Cursor(_)
                        )
                    ) || !old.same_image(image)
                }
            };
            if changed {
                self.clear_report();
            } else {
                return;
            }
        }
        let (session, image, origin) = match candidate.evidence {
            super::super::agents::ResumeEvidence::Other => {
                if self.resume_image.is_some() {
                    self.clear_report();
                }
                return;
            }
            super::super::agents::ResumeEvidence::Provider {
                session,
                image,
                origin,
                ..
            } => (session, image, origin),
        };
        if !origin.report_is_foreground(&probe) {
            return;
        }
        if self
            .resume_image
            .as_ref()
            .is_some_and(|old| !old.same_image(&image))
        {
            self.clear_report();
        }
        if self.resume_image.is_some()
            && self
                .report_origin
                .as_ref()
                .is_some_and(|old| old.same_birth(&origin))
        {
            let changed = match (self.report.parent(), &session) {
                (
                    agent_report::State::Reported {
                        engine: agent_report::ReportedEngine::Muse,
                        session,
                        ..
                    },
                    sodashitsu_agent_observation::ResumeSession::Muse(Some(next)),
                ) => session.as_str() != next.as_str(),
                (
                    agent_report::State::Reported {
                        engine: agent_report::ReportedEngine::Copilot,
                        session,
                        ..
                    },
                    sodashitsu_agent_observation::ResumeSession::Copilot(Some(next)),
                ) => session.as_str() != next.as_str(),
                (
                    agent_report::State::Reported {
                        engine: agent_report::ReportedEngine::Agy,
                        session,
                        ..
                    },
                    sodashitsu_agent_observation::ResumeSession::Agy(Some(next)),
                ) => session.as_str() != next.as_str(),
                (
                    agent_report::State::Reported {
                        engine: agent_report::ReportedEngine::Grok,
                        session,
                        ..
                    },
                    sodashitsu_agent_observation::ResumeSession::Grok(Some(next)),
                ) => session.as_str() != next.as_str(),
                (
                    agent_report::State::Reported {
                        engine: agent_report::ReportedEngine::Cursor,
                        session,
                        ..
                    },
                    sodashitsu_agent_observation::ResumeSession::Cursor(Some(next)),
                ) => session.as_str() != next.as_str(),
                _ => true,
            };
            if changed {
                self.clear_report();
            }
            return;
        }
        if matches!(
            &session,
            sodashitsu_agent_observation::ResumeSession::Agy(None)
                | sodashitsu_agent_observation::ResumeSession::Muse(None)
                | sodashitsu_agent_observation::ResumeSession::Copilot(None)
                | sodashitsu_agent_observation::ResumeSession::Grok(None)
                | sodashitsu_agent_observation::ResumeSession::Cursor(None)
        ) {
            return;
        }
        if !matches!(self.report.parent(), agent_report::State::Unreported)
            || !self.consume_resume(origin.clone())
        {
            return;
        }
        self.revoke_report();
        match session {
            sodashitsu_agent_observation::ResumeSession::Agy(Some(session)) => {
                self.report.apply_agy_resume(session);
            }
            sodashitsu_agent_observation::ResumeSession::Grok(Some(session)) => {
                self.report.apply_grok_resume(session);
            }
            sodashitsu_agent_observation::ResumeSession::Cursor(Some(session)) => {
                self.report.apply_cursor_resume(session);
            }
            sodashitsu_agent_observation::ResumeSession::Muse(Some(session)) => {
                self.report.apply_at(
                    agent_report::Event::MuseStart {
                        session,
                        source: agent_report::Source::Resume,
                    },
                    None,
                );
            }
            sodashitsu_agent_observation::ResumeSession::Copilot(Some(session)) => {
                self.report.apply_copilot_resume(session);
            }
            _ => unreachable!(),
        }
        self.report_origin = Some(origin);
        self.resume_image = Some(image);
    }

    fn active_run(&self, run: Uuid) -> bool {
        self.run_id == Some(run)
            && !self.stop_pending
            && self.handle.as_ref().is_some_and(Handle::accepts_invocation)
    }

    #[cfg(not(target_os = "linux"))]
    pub(super) fn operator_pending(&self) -> bool {
        false
    }

    #[cfg(target_os = "linux")]
    fn quota_verdict(
        &self,
        run: Uuid,
        report: &sodashitsu_protocol::agent_usage_report::Report,
        origin: &super::super::pane_invocation::ReportOrigin,
    ) -> QuotaVerdict {
        if !self.active_run(run) {
            return QuotaVerdict::Reject;
        }
        let Some(handle) = &self.handle else {
            return QuotaVerdict::Reject;
        };
        match origin.foreground_status(&handle.directory_probe()) {
            Ok(false) => return QuotaVerdict::Reject,
            Err(_) => return QuotaVerdict::Hold,
            Ok(true) => {}
        }
        match self.report.parent() {
            agent_report::State::Reported {
                engine: agent_report::ReportedEngine::Core(agent_report::Engine::Claude),
                session,
                ..
            } if quota_session_matches(session.as_str(), report.session_id) => {
                let Some(current) = &self.report_origin else {
                    return QuotaVerdict::Hold;
                };
                if !origin.same_process(current) {
                    return QuotaVerdict::Reject;
                }
                match current.foreground_status(&handle.directory_probe()) {
                    Ok(true) => QuotaVerdict::Accept,
                    Ok(false) => QuotaVerdict::Reject,
                    Err(_) => QuotaVerdict::Hold,
                }
            }
            _ => QuotaVerdict::Hold,
        }
    }
    #[cfg(target_os = "linux")]
    fn quota_tick(&mut self, now: tokio::time::Instant) {
        let Some(mut pending) = self.pending_quota.take() else {
            return;
        };
        if pending.next > now {
            self.pending_quota = Some(pending);
            return;
        }
        match self.quota_verdict(pending.run, &pending.report, &pending.origin) {
            QuotaVerdict::Accept => self.agents.quota.note(self.pane.id, &pending.report),
            QuotaVerdict::Hold if pending.retry < 2 => {
                pending.retry += 1;
                pending.next =
                    now + std::time::Duration::from_secs(if pending.retry == 1 { 3 } else { 8 });
                self.pending_quota = Some(pending);
            }
            QuotaVerdict::Hold | QuotaVerdict::Reject => {}
        }
    }

    #[cfg(target_os = "linux")]
    fn revoke_prompt(&mut self) {
        if let Some(pending) = self
            .active_prompt
            .take()
            .and_then(|pending| pending.upgrade())
        {
            pending.revoke();
        }
    }

    #[cfg(target_os = "linux")]
    fn revoke_report(&mut self) {
        if let Some(handle) = &self.handle {
            handle.invalidate_resume_candidate();
        }
        self.resume_image = None;
        self.agy_hook_image = None;
        self.auto_pending = None;
        self.claude_completion = None;
        self.report_origin = None;
        self.completion_start = None;
        self.completion_candidate = None;
        self.cancel_completion();
        if let Some(generation) = self.report_generation.take() {
            generation.gate.close();
            generation.cursor_gate.close();
        }
    }

    #[cfg(target_os = "linux")]
    fn cancel_completion(&mut self) {
        self.completion_retry_at = None;
        self.notices.retire_completed();
        if let Some(scope) = self.completion_check.take() {
            scope.cancel();
        }
    }

    #[cfg(target_os = "linux")]
    fn clear_report(&mut self) {
        self.revoke_prompt();
        self.revoke_report();
        self.pending_quota = None;
        self.agents.quota.retire_pane(self.pane.id);
        self.prompt_session_changed = false;
        self.report = agent_report::Reports::default();
        self.notices.retire_waiting();
    }

    async fn retire(&mut self) -> Result<()> {
        #[cfg(target_os = "linux")]
        {
            if let Some(run) = self.run_id {
                drop(self.agents.names.remove_pane_run(self.pane.id, run));
            }
            self.capability.take();
            self.lineage_parent = None;
            self.clear_report();
        }
        let Some(handle) = self.handle.as_mut() else {
            return Ok(());
        };
        let final_pane = match handle.finish().await {
            Ok(final_pane) => final_pane,
            Err(error) => {
                self.error = Some("cleanup_incomplete");
                return Err(error);
            }
        };
        self.render_sequence = final_pane.render_sequence;
        self.handle.take();
        self.stop_pending = false;
        self.terminal = final_pane.terminal;
        self.exit = Some(final_pane.exit);
        self.error = final_pane.error;
        if !final_pane.owner_joined {
            return Err(Error::ShutdownIncomplete);
        }
        Ok(())
    }
    async fn refresh(&mut self) -> Result<()> {
        if self.handle.as_ref().is_some_and(Handle::finished) {
            self.retire().await?;
        }
        Ok(())
    }
    async fn info(&mut self, with_text: bool) -> Result<Value> {
        self.refresh().await?;
        let terminal = if !with_text {
            None
        } else if let Some(handle) = &self.handle {
            match handle.info().await {
                Ok(snapshot) => Some(snapshot),
                Err(Error::Closed) => {
                    if handle.observing() {
                        return Err(Error::Busy);
                    }
                    self.retire().await?;
                    self.terminal.as_ref().map(TextSnapshot::read).transpose()?
                }
                Err(error) => return Err(error),
            }
        } else {
            self.terminal.as_ref().map(TextSnapshot::read).transpose()?
        };
        let info = PaneInfo {
            pane_id: self.pane.id,
            run_id: self.run_id,
            status: if self.handle.is_some() {
                "running"
            } else if self.error.is_some() {
                "failed"
            } else if self.exit.is_some() {
                "exited"
            } else {
                "not_running"
            },
            pid: self.handle.as_ref().map(Handle::pid),
            exit: self.exit.as_ref().map(ExitInfo::from),
            terminal,
            error: self.error,
        };
        let value = serde_json::to_value(info).map_err(|_| Error::Internal)?;
        if serde_json::to_vec(&value)
            .map_err(|_| Error::Internal)?
            .len()
            > 2 * 1024 * 1024
        {
            return Err(Error::ObservationLimit);
        }
        Ok(value)
    }
}
pub(super) struct State {
    stops: tokio::task::JoinSet<()>,
    #[cfg(target_os = "linux")]
    pub(super) auto_shared: Arc<std::sync::OnceLock<std::sync::Weak<crate::runtime::Shared>>>,
    #[cfg(target_os = "linux")]
    completion_flights: tokio::task::JoinSet<(
        Uuid,
        Arc<super::CompletionScope>,
        CompletionFlight,
        (Uuid, u64),
    )>,
    source: Source,
    files: Arc<StateFiles>,
    auth: AuthService,
    clients: Arc<Clients>,
    pub(super) agents: Arc<crate::runtime::agents::Context>,
    slots: BTreeMap<Uuid, Slot>,
    pane_exits: tokio::task::JoinSet<(Uuid, Uuid)>,
    #[cfg(target_os = "linux")]
    graph_links: Option<graph_links::Document>,
    #[cfg(target_os = "linux")]
    pub(super) graph_revision: tokio::sync::watch::Sender<GraphRevision>,
    #[cfg(target_os = "linux")]
    graph_worktrees: Worktrees,
    launch_defaults: terminal_launch::LaunchDefaults,
    theme_launch: bool,
    #[cfg(target_os = "linux")]
    command_spawn: Option<custom_commands::CommandSpawn>,
    #[cfg(target_os = "linux")]
    command_panes: BTreeMap<Uuid, custom_commands::TransientPane>,
    #[cfg(target_os = "linux")]
    command_exits: tokio::task::JoinSet<(Uuid, Uuid)>,
    #[cfg(target_os = "linux")]
    command_popups: BTreeMap<Uuid, custom_commands_popup::Popup>,
    #[cfg(target_os = "linux")]
    popup_used: BTreeMap<Uuid, std::collections::BTreeSet<Uuid>>,
    #[cfg(target_os = "linux")]
    popup_exits: tokio::task::JoinSet<(Uuid, Uuid, Uuid, Uuid)>,
    #[cfg(target_os = "linux")]
    popup_connections: tokio::task::JoinSet<Uuid>,
    #[cfg(target_os = "linux")]
    pub(super) popup_notices: tokio::sync::broadcast::Sender<(Uuid, serde_json::Value)>,
    #[cfg(target_os = "linux")]
    graph_owners: HashSet<Uuid>,
    #[cfg(target_os = "linux")]
    graph_remote_demands: BTreeMap<Uuid, HashSet<Uuid>>,
    #[cfg(target_os = "linux")]
    graph_remote_samples: BTreeMap<
        Uuid,
        (
            u64,
            crate::runtime::agents::Target,
            Option<crate::runtime::agents::GraphObservation>,
        ),
    >,
    #[cfg(target_os = "linux")]
    graph_remote_sequence: u64,
    #[cfg(target_os = "linux")]
    graph_remote_peers: BTreeMap<Uuid, graph_remote_peers::Peer>,
    #[cfg(target_os = "linux")]
    graph_remote_tasks: tokio::task::JoinSet<()>,
    #[cfg(target_os = "linux")]
    graph_remote_tail_lock: Arc<tokio::sync::Semaphore>,
    #[cfg(target_os = "linux")]
    graph_remote_proofs:
        BTreeMap<graph_links::Endpoint, crate::runtime::machines::graph_proof::RemoteProof>,
    #[cfg(target_os = "linux")]
    graph_remote_values: BTreeMap<graph_links::Endpoint, sodashitsu_protocol::graph_agent::Sample>,
    #[cfg(target_os = "linux")]
    pub(super) graph_remote_events:
        tokio::sync::broadcast::Sender<(u64, Uuid, Option<(Uuid, Uuid)>)>,
    #[cfg(target_os = "linux")]
    pub(super) graph_remote_hard: tokio::sync::watch::Sender<Uuid>,
    #[cfg(target_os = "linux")]
    graph_sampling: GraphSampling,
    #[cfg(target_os = "linux")]
    display_interests: BTreeMap<Uuid, DisplayInterest>,
    #[cfg(target_os = "linux")]
    display_pending: Option<DisplayPending>,
    #[cfg(target_os = "linux")]
    display_last: Option<Uuid>,
    #[cfg(target_os = "linux")]
    display_due: Option<tokio::time::Instant>,
    #[cfg(target_os = "linux")]
    graph_delivery: GraphDelivery,
    #[cfg(target_os = "linux")]
    remote_approval_recipients: remote_approval_recipients::Recipients,
    #[cfg(target_os = "linux")]
    pending_local_approval: Option<(remote_approval_recipients::RecipientKey, Arc<RunSendGate>)>,
    #[cfg(target_os = "linux")]
    graph_flight: Option<graph_jobs::ActiveFlight>,
    #[cfg(target_os = "linux")]
    pub(super) graph_limits: tokio::sync::broadcast::Sender<LimitEvent>,
    #[cfg(target_os = "linux")]
    pub(super) operator_publications: Arc<std::sync::Mutex<usize>>,
    #[cfg(target_os = "linux")]
    graph_job_route: Option<mpsc::WeakSender<Job>>,
    #[cfg(target_os = "linux")]
    summary_ids: Vec<(
        crate::runtime::agent_summary::record::Key,
        std::sync::Weak<RunSendGate>,
    )>,
    #[cfg(target_os = "linux")]
    pub(super) notice_changes: NoticeChanges,
    #[cfg(target_os = "linux")]
    preview: super::preview::Registry,
    #[cfg(target_os = "linux")]
    pane_socket: Option<String>,
    #[cfg(all(test, target_os = "linux"))]
    pub(super) invocation_lookups: Arc<std::sync::atomic::AtomicUsize>,
    spawns: Arc<Semaphore>,
    #[cfg(target_os = "linux")]
    operator_spawns: Arc<Semaphore>,
    render_budget: RenderBudget,
    guard: Guard,
}
pub(super) struct Publication {
    pub saved: crate::runtime::storage::DomainSave,
    pub published: bool,
}
struct Guard {
    clients: Arc<Clients>,
    complete: bool,
}
impl Drop for Guard {
    fn drop(&mut self) {
        if !self.complete {
            self.clients.fault();
        }
    }
}
fn terminal_ids(tab: &sodashitsu_domain::Tab) -> impl Iterator<Item = Uuid> + '_ {
    tab.panes
        .iter()
        .filter(|pane| pane.content.terminal().is_some())
        .map(|pane| pane.id)
}

fn terminal_tab_digest(tab: &sodashitsu_domain::Tab) -> Result<[u8; 32]> {
    sodashitsu_domain::terminal_layout_digest(&tab.layout, tab.zoomed_pane_id, terminal_ids(tab))
        .map_err(|_| Error::Internal)
}

impl State {
    #[cfg(not(target_os = "linux"))]
    pub(super) fn plan_close_pane(
        &self,
        document: &sodashitsu_domain::SessionDocument,
        pane: Uuid,
    ) -> Result<sodashitsu_domain::Change> {
        Self::plan_edit(
            document,
            sodashitsu_domain::Edit::ClosePane { pane_id: pane },
        )
    }

    #[cfg(target_os = "linux")]
    async fn ensure_graph_links(
        &mut self,
        live: &mut mpsc::Receiver<AuthenticatedJob>,
    ) -> Result<()> {
        let fork_readback = self.fork_origin_readback_needed();
        if self.graph_links.is_none() || fork_readback {
            let files = self.files.clone();
            let document = self
                .graph_io(live, files.load_graph_links())
                .await?
                .unwrap_or_default();
            if fork_readback
                && self
                    .graph_links
                    .as_ref()
                    .is_some_and(|previous| previous.same_settings_except_fork_origins(&document))
            {
                self.publish_fork_origin_document(document);
            } else {
                self.publish_graph_links(Some(document));
            }
        }
        Ok(())
    }

    #[cfg(target_os = "linux")]
    fn fork_origin_readback_needed(&self) -> bool {
        self.graph_links.is_some()
            && *self.graph_revision.borrow() == GraphRevision::ReadbackRequired
    }

    #[cfg(target_os = "linux")]
    async fn local_graph_settings(
        &mut self,
        grant: ConnectionGrant,
        request: GraphSettingsRequest,
        live: &mut mpsc::Receiver<AuthenticatedJob>,
    ) -> Result<Value> {
        if !grant.is_normal_for(&self.clients) {
            return Err(Error::Unauthorized);
        }
        grant.check()?;
        self.ensure_graph_links(live).await?;
        let current = self.current()?;
        if matches!(request, GraphSettingsRequest::Screen) {
            let terminals = graph_tabs(&current).flat_map(terminal_ids).collect();
            let saved = self.graph_links.as_ref().ok_or(Error::Internal)?;
            let origins = serde_json::to_value(saved.fork_origins(&terminals))
                .map_err(|_| Error::Internal)?;
            let result = json!({
                "revision": saved.revision(),
                "paused": saved.paused(),
                "panes": self.graph_observation(&current).screen_panes(),
                "links": saved.screen_links(&terminals),
                "origins": origins["origins"],
            });
            let bytes = serde_json::to_vec(&result).map_err(|_| Error::Internal)?;
            if bytes.len() + 32 > sodashitsu_protocol::graph::MAX_BYTES {
                return Err(Error::Internal);
            }
            sodashitsu_protocol::graph::GraphScreen::decode(&bytes).ok_or(Error::Internal)?;
            grant.check()?;
            return Ok(result);
        }
        match request {
            GraphSettingsRequest::Arrangement { deadline } => {
                return self
                    .local_graph_arrangement(&current, grant, deadline, live)
                    .await;
            }
            GraphSettingsRequest::Move { request, deadline } => {
                return self
                    .local_graph_move(&current, grant, request, deadline, live)
                    .await;
            }
            _ => {}
        }
        if matches!(request, GraphSettingsRequest::Layout) {
            grant.check()?;
            let saved = self.graph_links.as_ref().ok_or(Error::Internal)?;
            return serde_json::to_value(saved.layout(&graph_node_ids(&current)))
                .map_err(|_| Error::Internal);
        }
        let terminals = graph_tabs(&current).flat_map(terminal_ids).collect();
        if matches!(request, GraphSettingsRequest::ForkOrigins) {
            grant.check()?;
            let saved = self.graph_links.as_ref().ok_or(Error::Internal)?;
            return serde_json::to_value(saved.fork_origins(&terminals))
                .map_err(|_| Error::Internal);
        }
        if let GraphSettingsRequest::Update { patch, deadline } = request {
            let required = patch.catalog_requirements();
            let catalog = if required.is_empty() {
                None
            } else {
                let shared = self
                    .auto_shared
                    .get()
                    .and_then(std::sync::Weak::upgrade)
                    .ok_or(Error::Unavailable)?;
                let manager = shared
                    .machines
                    .get()
                    .ok_or(Error::Unavailable)?
                    .manager
                    .clone();
                let machines = required
                    .iter()
                    .filter_map(|endpoint| match endpoint {
                        graph_links::Endpoint::Remote { machine_id, .. } => Some(*machine_id),
                        graph_links::Endpoint::Local(_) => None,
                    })
                    .collect();
                let snapshot = self
                    .graph_io(
                        live,
                        crate::runtime::machines::graph_catalog::snapshot_for(
                            manager,
                            Some(machines),
                        ),
                    )
                    .await?;
                if !Arc::ptr_eq(&current, &self.current()?) {
                    return Err(Error::Conflict);
                }
                Some(snapshot)
            };
            let live_remote = catalog
                .as_ref()
                .map_or_else(HashSet::new, |catalog| catalog.live());
            let catalog_guards = catalog
                .as_ref()
                .map(|catalog| catalog.guards_for(&required).ok_or(Error::Conflict))
                .transpose()?;
            let topology = if patch.moves_nodes() {
                self.graph_topology(&current, deadline, live).await?
            } else {
                Vec::new()
            };
            let saved = self.graph_links.as_ref().ok_or(Error::Internal)?;
            let (candidate, bytes) = saved
                .apply_for_graph_with_frame_guard(
                    patch,
                    &terminals,
                    &graph_node_ids(&current),
                    &live_remote,
                    &topology,
                )
                .map_err(graph_movement_error)?;
            let pending = self
                .graph_flight
                .as_ref()
                .and_then(graph_jobs::ActiveFlight::reservation);
            let active = self.mixed_active_endpoints();
            let lowered = candidate.lowered_limits_from_endpoints(saved, &active, pending);
            if !topology.is_empty() {
                self.require_graph_topology(&current, &topology, deadline, live)
                    .await?;
            }
            // The Hub retains the same topology and revision through this check.
            // An accepted save continues even if its response can no longer be sent.
            if let Some(guards) = catalog_guards {
                self.save_graph_settings_catalog(candidate, bytes, &grant, deadline, guards, live)
                    .await?;
            } else {
                self.save_graph_settings(candidate, bytes, &grant, deadline, live)
                    .await?;
            }
            self.publish_lowered_graph_limits(lowered, grant.id());
        }
        grant.check()?;
        let saved = self.graph_links.as_ref().ok_or(Error::Internal)?;
        let mut value =
            serde_json::to_value(saved.settings_view(&terminals)).map_err(|_| Error::Internal)?;
        if !saved.remote_nodes().is_empty() {
            value.as_object_mut().ok_or(Error::Internal)?.insert(
                "remote_nodes".into(),
                serde_json::to_value(saved.remote_nodes()).map_err(|_| Error::Internal)?,
            );
        }
        Ok(value)
    }

    #[cfg(target_os = "linux")]
    async fn local_graph_arrangement(
        &mut self,
        current: &SessionDocument,
        grant: ConnectionGrant,
        deadline: std::time::Instant,
        live: &mut mpsc::Receiver<AuthenticatedJob>,
    ) -> Result<Value> {
        grant.check()?;
        check_graph_deadline(deadline)?;
        let topology = self.graph_topology(current, deadline, live).await?;
        let saved = self.graph_links.as_ref().ok_or(Error::Internal)?;
        let (topology, candidate) = if let Some(existing) = saved.arrangement_input(&topology) {
            let (topology, points) = self
                .graph_compute(live, move || {
                    let points = graph_layout::fill_positions(&topology, &existing);
                    (topology, points)
                })
                .await?;
            grant.check()?;
            check_graph_deadline(deadline)?;
            let saved = self.graph_links.as_ref().ok_or(Error::Internal)?;
            let candidate = saved
                .apply_arrangement(&topology, points)
                .map_err(graph_settings_error)?;
            (topology, candidate)
        } else {
            (topology, None)
        };
        let response_document = candidate
            .as_ref()
            .map(|(document, _)| document)
            .or(self.graph_links.as_ref())
            .ok_or(Error::Internal)?;
        let response = self.graph_arrangement_response(current, &topology, response_document)?;
        if let Some((candidate, bytes)) = candidate {
            self.require_graph_topology(current, &topology, deadline, live)
                .await?;
            self.save_graph_settings(candidate, bytes, &grant, deadline, live)
                .await?;
        }
        grant.check()?;
        Ok(response)
    }

    #[cfg(target_os = "linux")]
    async fn local_graph_move(
        &mut self,
        current: &SessionDocument,
        grant: ConnectionGrant,
        request: graph_links::MoveRequest,
        deadline: std::time::Instant,
        live: &mut mpsc::Receiver<AuthenticatedJob>,
    ) -> Result<Value> {
        grant.check()?;
        check_graph_deadline(deadline)?;
        let topology = self.graph_topology(current, deadline, live).await?;
        let nodes = graph_node_ids(current);
        let terminals = graph_tabs(current).flat_map(terminal_ids).collect();
        let saved = self.graph_links.as_ref().ok_or(Error::Internal)?.clone();
        let computed = self
            .graph_compute(live, move || {
                saved
                    .apply_moves(request, &terminals, &nodes, &topology)
                    .map(|(candidate, bytes)| (topology, candidate, bytes))
            })
            .await?;
        grant.check()?;
        check_graph_deadline(deadline)?;
        let (topology, candidate, bytes) = computed.map_err(graph_movement_error)?;
        let response = self.graph_arrangement_response(current, &topology, &candidate)?;
        self.require_graph_topology(current, &topology, deadline, live)
            .await?;
        self.save_graph_settings(candidate, bytes, &grant, deadline, live)
            .await?;
        grant.check()?;
        Ok(response)
    }

    #[cfg(target_os = "linux")]
    fn worktree_targets(&self, current: &SessionDocument) -> Vec<Target> {
        current
            .snapshot()
            .workspaces
            .iter()
            .map(|workspace| {
                if let Some(project) = &workspace.project_dir {
                    return Target {
                        origin: Origin {
                            workspace: workspace.id,
                            terminal: None,
                            cwd_hint: None,
                            opened: project.into(),
                        },
                        terminal: None,
                    };
                }
                let pane = workspace.tabs.first().and_then(|tab| {
                    let mut layout = &tab.layout;
                    while let sodashitsu_domain::Layout::Split { first, .. } = layout {
                        layout = first;
                    }
                    let sodashitsu_domain::Layout::Pane { pane_id } = layout else {
                        return None;
                    };
                    tab.panes.iter().find(|pane| pane.id == *pane_id)
                });
                let opened = pane
                    .and_then(|pane| pane.content.terminal().map(|(cwd, _)| cwd))
                    .unwrap_or(&workspace.cwd);
                let live = pane.and_then(|pane| {
                    let slot = self.slots.get(&pane.id)?;
                    let run = slot.run_id.filter(|&run| slot.active_run(run))?;
                    Some((pane.id, run, slot))
                });
                Target {
                    origin: Origin {
                        workspace: workspace.id,
                        terminal: live.map(|(pane, run, _)| (pane, run)),
                        cwd_hint: live
                            .and_then(|(_, _, slot)| slot.handle.as_ref()?.directory_hint()),
                        opened: opened.into(),
                    },
                    terminal: live
                        .and_then(|(_, _, slot)| slot.handle.as_ref().map(Handle::directory_probe)),
                }
            })
            .collect()
    }

    #[cfg(target_os = "linux")]
    async fn graph_topology(
        &mut self,
        current: &SessionDocument,
        deadline: std::time::Instant,
        live: &mut mpsc::Receiver<AuthenticatedJob>,
    ) -> Result<Vec<graph_layout::Top>> {
        let mut targets = self.worktree_targets(current);
        if let Some(read) = self.graph_worktrees.start(&targets, deadline) {
            let readings = self.graph_io(live, async { Ok(read.await) }).await?;
            targets = self.worktree_targets(current);
            self.graph_worktrees.adopt(readings, &targets);
        }
        self.recheck_graph_topology(current, targets, deadline, false, live)
            .await
    }

    #[cfg(target_os = "linux")]
    async fn recheck_graph_topology(
        &mut self,
        current: &SessionDocument,
        mut targets: Vec<Target>,
        deadline: std::time::Instant,
        require_current_locations: bool,
        live: &mut mpsc::Receiver<AuthenticatedJob>,
    ) -> Result<Vec<graph_layout::Top>> {
        if let Some(recheck) = self.graph_worktrees.recheck(&targets, deadline) {
            let locations = self.graph_io(live, async { Ok(recheck.await) }).await?;
            targets = self.worktree_targets(current);
            let (changed, verified) = self.graph_worktrees.observe_locations(locations, &targets);
            if changed || (require_current_locations && !verified) {
                return Err(Error::Unavailable);
            }
        }
        Ok(self.graph_worktrees.topology(current, &targets))
    }

    #[cfg(target_os = "linux")]
    async fn require_graph_topology(
        &mut self,
        current: &SessionDocument,
        prepared: &[graph_layout::Top],
        deadline: std::time::Instant,
        live: &mut mpsc::Receiver<AuthenticatedJob>,
    ) -> Result<()> {
        let targets = self.worktree_targets(current);
        let verified = self
            .recheck_graph_topology(current, targets, deadline, true, live)
            .await?;
        if verified != prepared {
            return Err(Error::Unavailable);
        }
        Ok(())
    }

    #[cfg(target_os = "linux")]
    fn graph_arrangement_response(
        &self,
        current: &SessionDocument,
        topology: &[graph_layout::Top],
        document: &graph_links::Document,
    ) -> Result<Value> {
        let response = serde_json::to_value(super::graph::ArrangementObservation {
            observation: self.graph_observation(current),
            placement: document.arrangement(topology),
        })
        .map_err(|_| Error::Internal)?;
        const ENVELOPE_BYTES: usize = 32;
        let budget = crate::runtime::ws::STATE_BYTES - ENVELOPE_BYTES;
        #[cfg(test)]
        let budget = self.files.graph_arrangement_budget().unwrap_or(budget);
        if serde_json::to_vec(&response)
            .map_err(|_| Error::Internal)?
            .len()
            > budget
        {
            return Err(Error::Unavailable);
        }
        Ok(response)
    }

    #[cfg(target_os = "linux")]
    async fn graph_compute<T: Send + 'static>(
        &mut self,
        live: &mut mpsc::Receiver<AuthenticatedJob>,
        work: impl FnOnce() -> T + Send + 'static,
    ) -> Result<T> {
        #[cfg(test)]
        let files = self.files.clone();
        let worker = tokio::task::spawn_blocking(move || {
            #[cfg(test)]
            files.before_graph_arrangement_compute();
            work()
        });
        self.graph_io(live, async { worker.await.map_err(|_| Error::Internal) })
            .await
    }

    #[cfg(target_os = "linux")]
    fn graph_observation<'a>(&self, current: &'a SessionDocument) -> super::graph::Observation<'a> {
        let mut observation = super::graph::observe(current, |pane| {
            let slot = self.slots.get(&pane)?;
            let run = slot.run_id.filter(|run| slot.active_run(*run))?;
            let mut result = super::graph::Run::from_report(run, &slot.report);
            if matches!(result.agent, Some("agy" | "muse"))
                && !slot.report_origin.as_ref().is_some_and(|origin| {
                    slot.handle
                        .as_ref()
                        .is_some_and(|handle| origin.is_foreground(&handle.directory_probe()))
                })
            {
                result.agent = None;
                result.subagents = None;
            }
            if let Some(row) = self.agents.names.active_run(pane, run)
                && current.snapshot().workspaces.iter().any(|w| {
                    w.id == row.target.workspace_id
                        && w.tabs.iter().any(|t| t.panes.iter().any(|p| p.id == pane))
                })
            {
                let remaining = row
                    .expires
                    .saturating_duration_since(Instant::now())
                    .as_millis()
                    .min(5000) as u16;
                if remaining > 0 {
                    use sodashitsu_protocol::graph::NamedAgent;
                    result.named_agent = Some(NamedAgent {
                        id: row.target.agent_id,
                        kind: row.kind,
                        name: row.name,
                        expires_at: row.expires_at,
                        fresh_for_ms: remaining,
                    });
                }
            }
            Some(result)
        });
        observation.exclude_panes(&self.command_panes.keys().copied().collect());
        observation
    }

    #[cfg(target_os = "linux")]
    async fn save_graph_settings(
        &mut self,
        candidate: graph_links::Document,
        bytes: Vec<u8>,
        grant: &ConnectionGrant,
        deadline: std::time::Instant,
        live: &mut mpsc::Receiver<AuthenticatedJob>,
    ) -> Result<()> {
        grant.publish(|| check_graph_deadline(deadline))??;
        self.persist_graph_settings(candidate, bytes, None, None, live)
            .await
    }

    #[cfg(target_os = "linux")]
    async fn save_graph_settings_catalog(
        &mut self,
        candidate: graph_links::Document,
        bytes: Vec<u8>,
        grant: &ConnectionGrant,
        deadline: std::time::Instant,
        guards: crate::runtime::machines::graph_catalog::CatalogGuards,
        live: &mut mpsc::Receiver<AuthenticatedJob>,
    ) -> Result<()> {
        grant.publish(|| check_graph_deadline(deadline))??;
        if guards.with_current(|| ()).is_none() {
            return Err(Error::Conflict);
        }
        let files = self.files.clone();
        match self
            .graph_io(
                live,
                files.save_graph_links(bytes, None, None, Some(guards)),
            )
            .await
        {
            Ok(()) => {
                self.publish_graph_links(Some(candidate));
                Ok(())
            }
            Err(error) => {
                if error == Error::OutcomeUnknown {
                    self.publish_graph_links(None);
                }
                Err(error)
            }
        }
    }

    #[cfg(target_os = "linux")]
    async fn persist_graph_settings(
        &mut self,
        candidate: graph_links::Document,
        bytes: Vec<u8>,
        lineage_runs: Option<[Arc<RunSendGate>; 2]>,
        admission: Option<(crate::runtime::caller::CallerGrant, Instant)>,
        live: &mut mpsc::Receiver<AuthenticatedJob>,
    ) -> Result<()> {
        let files = self.files.clone();
        match self
            .graph_io(
                live,
                files.save_graph_links(bytes, lineage_runs, admission, None),
            )
            .await
        {
            Ok(()) => {
                self.publish_graph_links(Some(candidate));
                Ok(())
            }
            Err(error) => {
                if error == Error::OutcomeUnknown {
                    self.publish_graph_links(None);
                }
                Err(error)
            }
        }
    }

    #[cfg(target_os = "linux")]
    async fn persist_fork_origin(
        &mut self,
        candidate: graph_links::Document,
        bytes: Vec<u8>,
        runs: [Arc<RunSendGate>; 2],
        live: &mut mpsc::Receiver<AuthenticatedJob>,
    ) -> Result<()> {
        let files = self.files.clone();
        match self
            .graph_io(live, files.save_graph_links(bytes, Some(runs), None, None))
            .await
        {
            Ok(()) => {
                self.publish_fork_origin_document(candidate);
                Ok(())
            }
            Err(error) => {
                if error == Error::OutcomeUnknown {
                    // Both possible durable documents carry the same operative rules.
                    self.publish_graph_revision(GraphRevision::ReadbackRequired);
                }
                Err(error)
            }
        }
    }

    #[cfg(target_os = "linux")]
    async fn local_graph_history(
        &mut self,
        grant: ConnectionGrant,
        link_id: Option<Uuid>,
        limit: usize,
        live: &mut mpsc::Receiver<AuthenticatedJob>,
    ) -> Result<Vec<Arc<super::graph_history::Run>>> {
        if !grant.is_normal_for(&self.clients) {
            return Err(Error::Unauthorized);
        }
        grant.check()?;
        self.current()?;
        self.ensure_graph_links(live).await?;
        grant.check()?;
        let runs = self.graph_delivery.history.snapshot(link_id, limit);
        grant.check()?;
        Ok(runs)
    }

    #[cfg(target_os = "linux")]
    pub(super) fn graph_result_publisher(&self) -> tokio::sync::broadcast::Sender<RunEvent> {
        self.graph_delivery.history.publisher()
    }

    #[cfg(target_os = "linux")]
    fn publish_graph_links(&mut self, document: Option<graph_links::Document>) {
        let revision = document
            .as_ref()
            .map_or(GraphRevision::ReadbackRequired, |saved| {
                GraphRevision::Current {
                    revision: saved.revision(),
                }
            });
        let previous = std::mem::replace(&mut self.graph_links, document);
        self.reconcile_graph_delivery(previous.as_ref());
        self.publish_graph_revision(revision);
    }

    #[cfg(target_os = "linux")]
    fn publish_fork_origin_document(&mut self, document: graph_links::Document) {
        let revision = document.revision();
        self.graph_links = Some(document);
        self.publish_graph_revision(GraphRevision::Current { revision });
    }

    #[cfg(target_os = "linux")]
    fn publish_graph_revision(&self, revision: GraphRevision) {
        self.graph_revision.send_if_modified(|current| {
            if *current == revision {
                return false;
            }
            *current = revision;
            true
        });
    }

    #[cfg(target_os = "linux")]
    fn refresh_graph_owners(&mut self) {
        let mut current = self.graph_delivery.observation_owners();
        current.extend(self.graph_remote_demands.values().flatten().copied());
        for pane in current.symmetric_difference(&self.graph_owners) {
            if let Some(handle) = self.slots.get(pane).and_then(|slot| slot.handle.as_ref()) {
                handle.watch_graph(current.contains(pane));
            }
        }
        self.graph_owners = current;
        self.refresh_graph_sampling();
    }

    #[cfg(target_os = "linux")]
    fn refresh_graph_sampling(&mut self) {
        self.graph_sampling
            .replace(self.graph_owners.iter().copied().filter(|id| {
                (self.graph_delivery.samples_pane(*id)
                    || self
                        .graph_remote_demands
                        .values()
                        .any(|panes| panes.contains(id)))
                    && self
                        .slots
                        .get(id)
                        .is_some_and(|slot| slot.run_id.is_some_and(|run| slot.active_run(run)))
            }));
    }

    #[cfg(target_os = "linux")]
    fn reconcile_graph_delivery(&mut self, previous: Option<&graph_links::Document>) {
        let mut active: HashSet<_> = self
            .slots
            .keys()
            .copied()
            .map(graph_links::Endpoint::Local)
            .collect();
        active.extend(
            self.graph_remote_proofs
                .iter()
                .filter_map(|(endpoint, proof)| proof.with_current(|| ()).map(|_| *endpoint)),
        );
        self.graph_delivery.reconcile_endpoints(
            previous.or(self.graph_links.as_ref()),
            self.graph_links.as_ref(),
            &active,
            std::time::Instant::now(),
        );
        self.refresh_graph_owners();
        self.sync_graph_remote_peers();
    }

    #[cfg(target_os = "linux")]
    fn sync_graph_remote_peers(&mut self) {
        while self.graph_remote_tasks.try_join_next().is_some() {}
        let mut desired: BTreeMap<Uuid, std::collections::BTreeSet<Uuid>> = BTreeMap::new();
        if let Some(graph) = &self.graph_links {
            for node in graph.remote_nodes() {
                if let graph_links::Endpoint::Remote {
                    machine_id,
                    pane_id,
                } = node.key
                {
                    desired.entry(machine_id).or_default().insert(pane_id);
                }
            }
        }
        let retired: Vec<_> = self
            .graph_remote_peers
            .iter()
            .filter(|(machine, peer)| desired.get(machine) != Some(&peer.panes))
            .map(|(machine, _)| *machine)
            .collect();
        for machine in retired {
            if let Some(peer) = self.graph_remote_peers.remove(&machine) {
                for pane in &peer.panes {
                    let endpoint = graph_links::Endpoint::Remote {
                        machine_id: machine,
                        pane_id: *pane,
                    };
                    let removed = self.graph_remote_proofs.remove(&endpoint).is_some();
                    self.graph_remote_values.remove(&endpoint);
                    if removed {
                        self.graph_remote_hard.send_replace(Uuid::new_v4());
                    }
                    self.graph_delivery
                        .remote_unavailable(endpoint, std::time::Instant::now());
                }
            }
        }
        self.graph_remote_proofs
            .retain(|endpoint, _| match endpoint {
                graph_links::Endpoint::Remote {
                    machine_id,
                    pane_id,
                } => desired
                    .get(machine_id)
                    .is_some_and(|panes| panes.contains(pane_id)),
                graph_links::Endpoint::Local(_) => false,
            });
        self.graph_remote_values
            .retain(|endpoint, _| self.graph_remote_proofs.contains_key(endpoint));
        let Some(shared) = self.auto_shared.get().and_then(std::sync::Weak::upgrade) else {
            return;
        };
        let Some(machines) = shared.machines.get() else {
            return;
        };
        let Some(send) = self.graph_job_route.clone() else {
            return;
        };
        for (machine, panes) in desired {
            if self.graph_remote_peers.contains_key(&machine) {
                continue;
            }
            let Ok(worker) = sodashitsu_domain::new_id() else {
                continue;
            };
            self.graph_remote_peers.insert(
                machine,
                graph_remote_peers::start(
                    &mut self.graph_remote_tasks,
                    machines.manager.clone(),
                    machine,
                    worker,
                    panes,
                    self.graph_remote_tail_lock.clone(),
                    self.graph_remote_hard.clone(),
                    send.clone(),
                ),
            );
        }
    }

    #[cfg(target_os = "linux")]
    fn remote_graph_update(
        &mut self,
        machine: Uuid,
        worker: Uuid,
        pane: Uuid,
        sample: Option<(
            sodashitsu_protocol::graph_agent::Sample,
            crate::runtime::machines::graph_proof::RemoteProof,
        )>,
    ) {
        use sodashitsu_agent_observation::{Evidence, GraphState};
        let Some(peer) = self.graph_remote_peers.get(&machine) else {
            return;
        };
        if peer.worker != worker || !peer.panes.contains(&pane) {
            return;
        }
        let endpoint = graph_links::Endpoint::Remote {
            machine_id: machine,
            pane_id: pane,
        };
        let now = std::time::Instant::now();
        match sample {
            Some((sample, proof))
                if sample.run.pane_id == pane && proof.with_current(|| ()).is_some() =>
            {
                let newly_available = !self.graph_remote_proofs.contains_key(&endpoint);
                let Some(captured_at) =
                    proof
                        .expires()
                        .checked_sub(std::time::Duration::from_millis(
                            sodashitsu_agent_observation::limits::FRESH_MS,
                        ))
                else {
                    return;
                };
                let hard = self.graph_remote_values.get(&endpoint).is_some_and(|old| {
                    old.run.run_id != sample.run.run_id
                        || old.run.agent_id != sample.run.agent_id
                        || old.run.workspace_id != sample.run.workspace_id
                        || old.run.tab_id != sample.run.tab_id
                }) || self
                    .graph_remote_proofs
                    .get(&endpoint)
                    .is_some_and(|old| old.identity() != proof.identity());
                self.graph_remote_proofs.insert(endpoint, proof);
                self.graph_remote_values.insert(endpoint, sample.clone());
                if hard {
                    self.graph_remote_hard.send_replace(Uuid::new_v4());
                }
                if newly_available {
                    self.reconcile_graph_delivery(None);
                }
                let evidence = match sample.evidence {
                    sodashitsu_protocol::graph_agent::Evidence::Idle => Evidence::ScreenIdle,
                    sodashitsu_protocol::graph_agent::Evidence::Working => Evidence::ScreenWorking,
                    sodashitsu_protocol::graph_agent::Evidence::Blocked => Evidence::ScreenBlocked,
                    sodashitsu_protocol::graph_agent::Evidence::Unknown => Evidence::None,
                };
                self.graph_delivery.observe_endpoint(
                    endpoint,
                    Some(crate::runtime::agents::GraphObservation {
                        state: GraphState {
                            run_id: sample.run.run_id,
                            agent_id: sample.run.agent_id,
                            evidence,
                            completed: sample.completed,
                            approval_round: sample.approval_round,
                            captured_at,
                        },
                        kind: sample.kind,
                    }),
                    now,
                );
                self.kick_graph_delivery();
            }
            _ => {
                self.graph_remote_values.remove(&endpoint);
                if self.graph_remote_proofs.remove(&endpoint).is_some() {
                    self.graph_remote_hard.send_replace(Uuid::new_v4());
                    self.graph_delivery.remote_unavailable(endpoint, now);
                    self.reconcile_graph_delivery(None);
                }
            }
        }
    }

    #[cfg(target_os = "linux")]
    fn remote_graph_unavailable(&mut self, machine: Uuid, worker: Uuid) {
        let Some(peer) = self.graph_remote_peers.get(&machine) else {
            return;
        };
        if peer.worker != worker {
            return;
        }
        let panes: Vec<_> = peer.panes.iter().copied().collect();
        for pane in panes {
            self.remote_graph_update(machine, worker, pane, None);
        }
    }

    #[cfg(target_os = "linux")]
    fn transfer_cutover(
        &mut self,
        pane: Uuid,
        old_workspace: Uuid,
        new_workspace: Uuid,
        notice_id: Uuid,
    ) {
        let changes = self.notice_changes.workspace(new_workspace);
        if let Some(slot) = self.slots.get_mut(&pane) {
            slot.revoke_prompt();
            let active = slot.run_id.is_some_and(|run| slot.active_run(run));
            if slot.completion_check.as_ref().is_some_and(|scope| {
                scope.started.load(std::sync::atomic::Ordering::Acquire) && !scope.is_ready()
            }) {
                if let Some(scope) = slot.completion_check.take() {
                    scope.cancel();
                }
            }
            slot.notices.transfer(changes, notice_id, active);
        }
        if old_workspace != new_workspace {
            self.graph_sampling.remove(pane);
            self.graph_delivery
                .relocate(pane, std::time::Instant::now());
        }
    }

    #[cfg(target_os = "linux")]
    fn graph_observed(&mut self, result: graph_sampling::Settled) {
        let pane = result.target.request().pane_id();
        if result.target.check().is_ok() {
            if let Some(slot) = self
                .slots
                .get_mut(&pane)
                .filter(|slot| slot.active_run(result.target.request().run_id()))
            {
                slot.poll_resume();
            }
        }
        if self
            .graph_remote_demands
            .values()
            .any(|panes| panes.contains(&pane))
            && result.target.check().is_ok()
        {
            if let Some(sequence) = self.graph_remote_sequence.checked_add(1) {
                let changed =
                    self.graph_remote_samples
                        .get(&pane)
                        .is_none_or(|(_, _, previous)| match (previous, result.observation) {
                            (Some(old), Some(new)) => {
                                old.state.run_id != new.state.run_id
                                    || old.state.agent_id != new.state.agent_id
                                    || old.state.completed != new.state.completed
                                    || old.state.approval_round != new.state.approval_round
                                    || old.state.evidence != new.state.evidence
                                    || old.kind != new.kind
                            }
                            (None, None) => false,
                            _ => true,
                        });
                let sequence = if changed {
                    self.graph_remote_sequence = sequence;
                    sequence
                } else {
                    self.graph_remote_sequence
                };
                self.graph_remote_samples
                    .insert(pane, (sequence, result.target.clone(), result.observation));
                if changed {
                    let identity = result
                        .observation
                        .map(|value| (value.state.run_id, value.state.agent_id));
                    let _ = self.graph_remote_events.send((sequence, pane, identity));
                }
            } else {
                self.graph_remote_samples.clear();
            }
        }
        if !self.graph_delivery.observe_settled(
            &self.graph_owners,
            &result.target,
            result.observation,
            std::time::Instant::now(),
        ) {
            return;
        }
        self.kick_graph_delivery();
    }

    #[cfg(target_os = "linux")]
    fn forget_graph_run(&mut self, pane: Uuid) {
        if self.graph_remote_samples.remove(&pane).is_some() {
            if let Some(sequence) = self.graph_remote_sequence.checked_add(1) {
                self.graph_remote_sequence = sequence;
                let _ = self.graph_remote_events.send((sequence, pane, None));
            }
        }
        self.graph_sampling.remove(pane);
        self.graph_delivery
            .observe(pane, None, std::time::Instant::now());
    }

    #[cfg(target_os = "linux")]
    fn graph_sample(&mut self) {
        use crate::runtime::agents::{Job, ObservationReply};
        use sodashitsu_agent_observation::Request;

        let Some(pane) = self.graph_sampling.attempt(tokio::time::Instant::now()) else {
            return;
        };
        let Some((run, owner)) = self.slots.get(&pane).and_then(|slot| {
            let run = slot.run_id.filter(|run| slot.active_run(*run))?;
            Some((run, slot.handle.as_ref()?))
        }) else {
            self.forget_graph_run(pane);
            return;
        };
        let Ok(document) = self.current() else {
            return;
        };
        let Ok(workspace) = Self::workspace_for_pane(&document, pane) else {
            self.forget_graph_run(pane);
            return;
        };
        let Ok(request) = Request::new(workspace, pane, run) else {
            return;
        };
        let Some(selection) = owner.graph_selection(request) else {
            self.forget_graph_run(pane);
            return;
        };
        let Ok(admission) = self
            .agents
            .bind_graph_observation(selection)
            .and_then(|target| self.agents.admit(target))
        else {
            return;
        };
        let reply = self.graph_sampling.start(admission.target().clone());
        owner.observe_agent(Job {
            admission,
            reply: ObservationReply::Graph(reply),
        });
    }

    #[cfg(target_os = "linux")]
    fn display_sample(&mut self) {
        use crate::runtime::agents::{Job, ObservationReply};
        self.display_interests.retain(|_, interest| {
            interest.scope.upgrade().is_some()
                && interest.grant.check().is_ok()
                && interest.caller.check().is_ok()
        });
        self.display_due = Some(tokio::time::Instant::now() + crate::runtime::agents::RUN_INTERVAL);
        if self.display_pending.as_ref().is_some_and(|pending| {
            pending.scope.upgrade().is_none()
                || pending.grant.check().is_err()
                || self.graph_sampling.contains(pending.pane)
        }) {
            self.display_pending = None;
        }
        if self.display_pending.is_some() {
            return;
        }
        let Ok(document) = self.current() else {
            return;
        };
        let slots = &self.slots;
        self.display_interests.retain(|_, interest| {
            interest.panes.retain(|pane| {
                Self::workspace_for_pane(&document, pane.pane_id).ok() == Some(pane.workspace_id)
                    && slots
                        .get(&pane.pane_id)
                        .is_some_and(|slot| slot.active_run(pane.run_id))
            });
            !interest.panes.is_empty()
        });
        let mut candidates = BTreeMap::new();
        for interest in self.display_interests.values() {
            for pane in &interest.panes {
                let current = Self::workspace_for_pane(&document, pane.pane_id).ok()
                    == Some(pane.workspace_id)
                    && self
                        .slots
                        .get(&pane.pane_id)
                        .is_some_and(|slot| slot.active_run(pane.run_id));
                if current && !self.graph_sampling.contains(pane.pane_id) {
                    candidates.entry(pane.pane_id).or_insert((
                        *pane,
                        interest.caller.clone(),
                        interest.grant.clone(),
                        interest.scope.clone(),
                    ));
                }
            }
        }
        if candidates.len() == 1 {
            self.display_due =
                Some(tokio::time::Instant::now() + crate::runtime::agents::RUN_INTERVAL * 2);
        } else if candidates.len() > 16 {
            // Keep one round-robin pass within FRESH_MS (5000 ms) while staying under
            // STARTS_PER_SECOND (8/s -> >= 125 ms) so >= 20 idle panes do not flap
            // between "absent" and "unknown".
            self.display_due =
                Some(tokio::time::Instant::now() + std::time::Duration::from_millis(135));
        }
        let selected = self
            .display_last
            .and_then(|last| {
                candidates
                    .range((std::ops::Bound::Excluded(last), std::ops::Bound::Unbounded))
                    .next()
            })
            .or_else(|| candidates.first_key_value());
        let Some((pane_id, (pane, caller, grant, scope))) = selected else {
            return;
        };
        self.display_last = Some(*pane_id);
        if Self::workspace_for_pane(&document, pane.pane_id).ok() != Some(pane.workspace_id) {
            return;
        }
        let Some(slot) = self.slots.get(&pane.pane_id) else {
            return;
        };
        if !slot.active_run(pane.run_id) {
            return;
        }
        let Some(owner) = slot.handle.as_ref() else {
            return;
        };
        let Ok(request) = sodashitsu_agent_observation::Request::new(
            pane.workspace_id,
            pane.pane_id,
            pane.run_id,
        ) else {
            return;
        };
        let Ok(target) =
            self.agents
                .bind_display(caller.clone(), request, grant.clone(), scope.clone())
        else {
            return;
        };
        let Ok(admission) = self.agents.admit(target.clone()) else {
            return;
        };
        let (reply, receive) = tokio::sync::oneshot::channel();
        self.display_pending = Some(DisplayPending {
            pane: pane.pane_id,
            target,
            grant: grant.clone(),
            scope: scope.clone(),
            receive,
        });
        owner.observe_agent(Job {
            admission,
            reply: ObservationReply::Display(reply, scope.clone(), grant.clone()),
        });
    }

    #[cfg(target_os = "linux")]
    fn completion_deadline(&self) -> Option<tokio::time::Instant> {
        self.slots
            .values()
            .filter_map(|slot| slot.completion_check.as_ref().map(|scope| (slot, scope)))
            .filter_map(|(slot, scope)| {
                if scope.is_ready() {
                    None
                } else if scope.started.load(std::sync::atomic::Ordering::Acquire) {
                    Some(scope.deadline.into())
                } else {
                    Some(slot.completion_retry_at.unwrap_or(scope.due).into())
                }
            })
            .min()
    }

    #[cfg(target_os = "linux")]
    fn auto_deadline(&self) -> Option<tokio::time::Instant> {
        self.slots
            .values()
            .filter_map(|slot| slot.auto_pending.as_ref().map(|job| job.due))
            .min()
    }

    #[cfg(target_os = "linux")]
    fn auto_tick(&mut self) {
        let Some(shared) = self.auto_shared.get().and_then(std::sync::Weak::upgrade) else {
            for slot in self.slots.values_mut() {
                slot.auto_pending = None;
            }
            return;
        };
        let now = tokio::time::Instant::now();
        for slot in self.slots.values_mut() {
            if !slot
                .auto_pending
                .as_ref()
                .is_some_and(|ticket| ticket.due <= now)
            {
                continue;
            }
            let Some(mut ticket) = slot.auto_pending.take() else {
                continue;
            };
            if !slot.active_run(ticket.request.run_id())
                || slot
                    .report_generation
                    .as_ref()
                    .is_none_or(|g| g.revision != ticket.revision)
            {
                continue;
            }
            let Ok(snapshot) = shared.summary_settings.auto_snapshot() else {
                continue;
            };
            let (Some(revision), Some(saved)) = (snapshot.revision, snapshot.settings) else {
                continue;
            };
            if !saved.auto_update {
                continue;
            }
            let target = match self.agents.bind_auto_summary(ticket.request) {
                Ok(target) => target,
                Err(crate::runtime::agents::Failure::Busy) => {
                    ticket.due = now + std::time::Duration::from_secs(1);
                    slot.auto_pending = Some(ticket);
                    continue;
                }
                Err(_) => continue,
            };
            if target.workspace_epoch() != ticket.workspace_epoch {
                continue;
            }
            let Some(handle) = slot.handle.as_ref() else {
                continue;
            };
            let Some(generation) = slot.report_generation.as_ref() else {
                continue;
            };
            let scope = super::BindingScope::new(
                target,
                handle.binding_run(),
                Arc::downgrade(&generation.gate),
                generation.revision,
                slot.report.parent().clone(),
                slot.report_origin
                    .clone()
                    .map(|origin| (origin, handle.directory_probe())),
                handle.directory_probe(),
            );
            match shared.agent_summaries.start_auto(
                shared.clone(),
                scope,
                (ticket.engine, ticket.session.clone()),
                revision,
                saved,
            ) {
                Ok(_job) => {}
                Err(Error::Busy) => {
                    ticket.due = now + std::time::Duration::from_secs(1);
                    slot.auto_pending = Some(ticket);
                }
                Err(_) => {}
            }
        }
    }

    #[cfg(target_os = "linux")]
    fn completion_tick(&mut self) {
        use std::sync::atomic::Ordering;
        let now = std::time::Instant::now();
        let panes: Vec<_> = self
            .slots
            .iter()
            .filter_map(|(pane, slot)| {
                let scope = slot.completion_check.as_ref()?;
                (!scope.is_ready()
                    && (now >= scope.deadline
                        || (!scope.started.load(Ordering::Acquire)
                            && now >= slot.completion_retry_at.unwrap_or(scope.due))))
                .then_some(*pane)
            })
            .collect();
        for pane in panes {
            let Some(slot) = self.slots.get_mut(&pane) else {
                continue;
            };
            let Some(scope) = slot.completion_check.clone() else {
                continue;
            };
            if now >= scope.deadline {
                slot.cancel_completion();
                continue;
            }
            if scope.started.swap(true, Ordering::AcqRel) {
                continue;
            }
            let Some(run) = slot.run_id.filter(|run| slot.active_run(*run)) else {
                slot.cancel_completion();
                continue;
            };
            let Ok(document) = self.current() else {
                continue;
            };
            let Ok(workspace) = Self::workspace_for_pane(&document, pane) else {
                continue;
            };
            let Ok((_, workspace_epoch)) = self.source.workspace_version(workspace) else {
                continue;
            };
            let Ok(request) = sodashitsu_agent_observation::Request::new(workspace, pane, run)
            else {
                continue;
            };
            let admission = match self
                .agents
                .bind_completion(scope.clone(), request)
                .and_then(|target| self.agents.admit(target))
            {
                Ok(admission) => admission,
                Err(crate::runtime::agents::Failure::Busy) => {
                    if let Some(slot) = self.slots.get_mut(&pane) {
                        retry_completion_admission(
                            &scope.started,
                            &mut slot.completion_retry_at,
                            now,
                            scope.deadline,
                        );
                    }
                    continue;
                }
                Err(_) => continue,
            };
            if let Some(slot) = self.slots.get_mut(&pane) {
                slot.completion_retry_at = None;
            }
            let Some(owner) = self.slots.get(&pane).and_then(|slot| slot.handle.as_ref()) else {
                continue;
            };
            let (reply, receive) = tokio::sync::oneshot::channel();
            owner.observe_agent(crate::runtime::agents::Job {
                admission,
                reply: crate::runtime::agents::ObservationReply::Completion(reply),
            });
            let agents = self.agents.clone();
            self.completion_flights.spawn(async move {
                let observed = match receive.await {
                    Ok(crate::runtime::agents::CompletionObservation::BeforeCaptureBusy) => {
                        return (
                            pane,
                            scope,
                            CompletionFlight::BeforeCaptureBusy,
                            (workspace, workspace_epoch),
                        );
                    }
                    Ok(crate::runtime::agents::CompletionObservation::Result(result)) => {
                        result.is_ok()
                    }
                    Err(_) => false,
                };
                let confirmed = if observed {
                    match scope.image_for_confirmation() {
                        Some(image) => {
                            agents
                                .confirm_completion_image(image, scope.deadline())
                                .await
                        }
                        None => None,
                    }
                } else {
                    None
                };
                #[cfg(all(test, target_os = "linux"))]
                if confirmed.is_some() {
                    agents.before_completion_adoption_for_test().await;
                }
                (
                    pane,
                    scope,
                    CompletionFlight::Confirmed(confirmed),
                    (workspace, workspace_epoch),
                )
            });
        }
    }

    #[cfg(target_os = "linux")]
    fn completion_settled(
        &mut self,
        pane: Uuid,
        scope: Arc<super::CompletionScope>,
        result: CompletionFlight,
        observed_workspace: (Uuid, u64),
    ) {
        let workspace = self
            .current()
            .ok()
            .and_then(|doc| Self::workspace_for_pane(&doc, pane).ok())
            .and_then(|id| {
                self.source
                    .workspace_version(id)
                    .ok()
                    .map(|(_, epoch)| (id, epoch))
            });
        let auto_enabled = self
            .auto_shared
            .get()
            .and_then(std::sync::Weak::upgrade)
            .and_then(|shared| shared.summary_settings.auto_snapshot().ok())
            .and_then(|snapshot| snapshot.settings)
            .is_some_and(|settings| settings.auto_update);
        let Some(slot) = self.slots.get_mut(&pane) else {
            return;
        };
        if !slot
            .completion_check
            .as_ref()
            .is_some_and(|current| Arc::ptr_eq(current, &scope))
        {
            return;
        }
        let verified = match result {
            CompletionFlight::BeforeCaptureBusy => {
                let now = Instant::now();
                if now < scope.deadline && scope.with_current(|| ()).is_some() {
                    retry_completion_admission(
                        &scope.started,
                        &mut slot.completion_retry_at,
                        now,
                        scope.deadline,
                    );
                } else {
                    slot.cancel_completion();
                }
                return;
            }
            CompletionFlight::Confirmed(verified) => verified,
        };
        if !verified.is_some_and(|at| scope.settle(at)) {
            slot.cancel_completion();
            return;
        }
        if scope.kind() == sodashitsu_agent_observation::Kind::Claude {
            slot.claude_completion.take();
        }
        if matches!(
            scope.kind(),
            sodashitsu_agent_observation::Kind::Codex | sodashitsu_agent_observation::Kind::Claude
        ) && scope
            .with_current(|| {
                slot.notices
                    .begin_completed(scope.clone(), scope.occurred_at)
            })
            .is_none()
        {
            slot.cancel_completion();
        }
        if !auto_enabled {
            return;
        }
        let Some((workspace, workspace_epoch)) = workspace else {
            return;
        };
        if (workspace, workspace_epoch) != observed_workspace {
            return;
        }
        let Some(run) = slot.run_id.filter(|run| slot.active_run(*run)) else {
            return;
        };
        let Ok(request) = sodashitsu_agent_observation::Request::new(workspace, pane, run) else {
            return;
        };
        let agent_report::State::Reported {
            engine: agent_report::ReportedEngine::Core(engine),
            session,
            ..
        } = slot.report.parent()
        else {
            return;
        };
        let engine = *engine;
        let session = session.clone();
        let revision = slot
            .report_generation
            .get_or_insert_with(ReportGeneration::default)
            .revision;
        let ticket = AutoTicket {
            request,
            revision,
            workspace_epoch,
            engine,
            session,
            due: tokio::time::Instant::now() + std::time::Duration::from_secs(1),
        };
        let _ = scope.with_current(|| {
            slot.auto_pending = Some(ticket);
        });
    }

    #[cfg(target_os = "linux")]
    async fn graph_io<T>(
        &mut self,
        live: &mut mpsc::Receiver<AuthenticatedJob>,
        operation: impl Future<Output = Result<T>>,
    ) -> Result<T> {
        tokio::pin!(operation);
        loop {
            tokio::select! {
                biased;
                result = &mut operation => return result,
                Some(terminal) = live.recv() => Box::pin(self.authenticated_job(terminal)).await,
            }
        }
    }

    pub fn new(
        source: Source,
        files: Arc<StateFiles>,
        auth: AuthService,
        clients: Arc<Clients>,
    ) -> Result<Self> {
        let agents = crate::runtime::agents::Context::new(
            auth.clone(),
            clients.clone(),
            source.clone(),
            files.clone(),
        )
        .map_err(|_| Error::Internal)?;
        let mut slots = BTreeMap::new();
        #[cfg(target_os = "linux")]
        let notice_changes = NoticeChanges::default();
        for workspace in &source.current()?.snapshot().workspaces {
            for tab in &workspace.tabs {
                for pane in &tab.panes {
                    if pane.content.terminal().is_some() {
                        let slot = Slot::new(
                            pane.clone(),
                            #[cfg(target_os = "linux")]
                            notice_changes.workspace(workspace.id),
                            #[cfg(target_os = "linux")]
                            agents.clone(),
                        );
                        slots.insert(pane.id, slot);
                    }
                }
            }
        }
        Ok(Self {
            stops: tokio::task::JoinSet::new(),
            #[cfg(target_os = "linux")]
            auto_shared: Arc::new(std::sync::OnceLock::new()),
            #[cfg(target_os = "linux")]
            completion_flights: tokio::task::JoinSet::new(),
            source,
            files,
            auth,
            clients: clients.clone(),
            agents,
            slots,
            pane_exits: tokio::task::JoinSet::new(),
            #[cfg(target_os = "linux")]
            graph_links: None,
            #[cfg(target_os = "linux")]
            graph_revision: tokio::sync::watch::channel(GraphRevision::Unread).0,
            #[cfg(target_os = "linux")]
            graph_worktrees: Worktrees::new(),
            launch_defaults: terminal_launch::LaunchDefaults::capture(),
            theme_launch: false,
            #[cfg(target_os = "linux")]
            command_spawn: None,
            #[cfg(target_os = "linux")]
            command_panes: BTreeMap::new(),
            #[cfg(target_os = "linux")]
            command_exits: tokio::task::JoinSet::new(),
            #[cfg(target_os = "linux")]
            command_popups: BTreeMap::new(),
            #[cfg(target_os = "linux")]
            popup_used: BTreeMap::new(),
            #[cfg(target_os = "linux")]
            popup_exits: tokio::task::JoinSet::new(),
            #[cfg(target_os = "linux")]
            popup_connections: tokio::task::JoinSet::new(),
            #[cfg(target_os = "linux")]
            popup_notices: tokio::sync::broadcast::channel(128).0,
            #[cfg(target_os = "linux")]
            graph_owners: HashSet::new(),
            #[cfg(target_os = "linux")]
            graph_remote_demands: BTreeMap::new(),
            #[cfg(target_os = "linux")]
            graph_remote_samples: BTreeMap::new(),
            #[cfg(target_os = "linux")]
            graph_remote_sequence: 1,
            #[cfg(target_os = "linux")]
            graph_remote_peers: BTreeMap::new(),
            #[cfg(target_os = "linux")]
            graph_remote_tasks: tokio::task::JoinSet::new(),
            #[cfg(target_os = "linux")]
            graph_remote_tail_lock: Arc::new(tokio::sync::Semaphore::new(1)),
            #[cfg(target_os = "linux")]
            graph_remote_proofs: BTreeMap::new(),
            #[cfg(target_os = "linux")]
            graph_remote_values: BTreeMap::new(),
            #[cfg(target_os = "linux")]
            graph_remote_events: tokio::sync::broadcast::channel(128).0,
            #[cfg(target_os = "linux")]
            graph_remote_hard: tokio::sync::watch::channel(Uuid::new_v4()).0,
            #[cfg(target_os = "linux")]
            graph_sampling: GraphSampling::default(),
            #[cfg(target_os = "linux")]
            display_interests: BTreeMap::new(),
            #[cfg(target_os = "linux")]
            display_pending: None,
            #[cfg(target_os = "linux")]
            display_last: None,
            #[cfg(target_os = "linux")]
            display_due: None,
            #[cfg(target_os = "linux")]
            graph_delivery: GraphDelivery::default(),
            #[cfg(target_os = "linux")]
            remote_approval_recipients: remote_approval_recipients::Recipients::default(),
            #[cfg(target_os = "linux")]
            pending_local_approval: None,
            #[cfg(target_os = "linux")]
            graph_flight: None,
            #[cfg(target_os = "linux")]
            graph_limits: tokio::sync::broadcast::channel(LIMIT_EVENT_CAPACITY).0,
            #[cfg(target_os = "linux")]
            operator_publications: Arc::default(),
            #[cfg(target_os = "linux")]
            graph_job_route: None,
            #[cfg(target_os = "linux")]
            summary_ids: Vec::new(),
            #[cfg(target_os = "linux")]
            notice_changes,
            #[cfg(target_os = "linux")]
            preview: super::preview::Registry::new(0),
            #[cfg(target_os = "linux")]
            pane_socket: None,
            #[cfg(all(test, target_os = "linux"))]
            invocation_lookups: Arc::default(),
            spawns: Arc::new(Semaphore::new(2)),
            #[cfg(target_os = "linux")]
            operator_spawns: Arc::new(Semaphore::new(2)),
            render_budget: RenderBudget::default(),
            guard: Guard {
                clients,
                complete: false,
            },
        })
    }

    fn fresh_slot(&self, pane: Pane, _workspace: Uuid) -> Slot {
        Slot::new(
            pane,
            #[cfg(target_os = "linux")]
            self.notice_changes.workspace(_workspace),
            #[cfg(target_os = "linux")]
            self.agents.clone(),
        )
    }

    fn workspace_for_pane(document: &SessionDocument, pane_id: Uuid) -> Result<Uuid> {
        document
            .snapshot()
            .workspaces
            .iter()
            .find(|workspace| {
                workspace
                    .tabs
                    .iter()
                    .flat_map(|tab| &tab.panes)
                    .any(|pane| pane.id == pane_id)
            })
            .map(|workspace| workspace.id)
            .ok_or(Error::InvalidState)
    }
    #[cfg(target_os = "linux")]
    pub(super) fn with_pane_socket(mut self, name: Option<String>) -> Self {
        self.pane_socket = name;
        self
    }

    #[cfg(target_os = "linux")]
    pub(super) fn with_management_port(mut self, port: u16) -> Self {
        self.preview = super::preview::Registry::new(port);
        self
    }

    fn prepare_run(&self) -> Result<PaneRun> {
        let id = sodashitsu_domain::new_id().map_err(|_| Error::Internal)?;
        #[cfg(target_os = "linux")]
        let capability = if self.pane_socket.is_some() {
            let mut bytes = [0; CAPABILITY_BYTES];
            getrandom::fill(&mut bytes).map_err(|_| Error::Internal)?;
            Some(Capability::new(bytes))
        } else {
            None
        };
        Ok(PaneRun {
            id,
            #[cfg(target_os = "linux")]
            capability,
        })
    }

    fn run_environment(
        &self,
        base: impl IntoIterator<Item = (OsString, OsString)>,
        _pane: Uuid,
        _run: &PaneRun,
    ) -> BTreeMap<OsString, OsString> {
        let mut environment = base
            .into_iter()
            .filter(|(key, _)| {
                !matches!(
                    key.to_str(),
                    Some(
                        "SODA_TOKEN"
                            | "SODA_SESSION"
                            | SOCKET_ENV
                            | PANE_ENV
                            | RUN_ENV
                            | CAPABILITY_ENV
                    )
                )
            })
            .collect::<BTreeMap<_, _>>();
        #[cfg(target_os = "linux")]
        if let (Some(socket), Some(capability)) = (&self.pane_socket, &_run.capability) {
            environment.extend([
                (SOCKET_ENV.into(), socket.into()),
                (PANE_ENV.into(), _pane.to_string().into()),
                (RUN_ENV.into(), _run.id.to_string().into()),
                (CAPABILITY_ENV.into(), capability.encode().into()),
            ]);
        }
        environment
    }
    fn current(&self) -> Result<Arc<SessionDocument>> {
        self.source.current()
    }
    async fn publish(
        &self,
        expected: Arc<SessionDocument>,
        document: SessionDocument,
    ) -> Result<Publication> {
        Self::publish_domain(
            &self.source,
            &self.files,
            &self.clients,
            expected,
            document,
            false,
            || {},
            #[cfg(target_os = "linux")]
            None,
            #[cfg(target_os = "linux")]
            None,
        )
        .await
    }

    async fn publish_domain(
        source: &Source,
        files: &StateFiles,
        clients: &Clients,
        expected: Arc<SessionDocument>,
        document: SessionDocument,
        operator_launch: bool,
        cutover: impl FnOnce(),
        #[cfg(target_os = "linux")] focus_gates: Option<(
            [Arc<RunSendGate>; 2],
            Option<(Arc<super::CompletionScope>, Instant)>,
            ConnectionGrant,
        )>,
        #[cfg(target_os = "linux")] graph_admission: Option<(
            crate::runtime::caller::CallerGrant,
            Instant,
        )>,
    ) -> Result<Publication> {
        let document = Arc::new(document);
        source.prepare_publish(&expected)?;
        #[cfg(target_os = "linux")]
        let guarded = match focus_gates {
            Some((gates, completion, connection)) => Some(
                files
                    .save_waiting_focus(
                        expected.clone(),
                        document.clone(),
                        gates,
                        completion,
                        connection,
                    )
                    .await?,
            ),
            None => None,
        };
        #[cfg(not(target_os = "linux"))]
        let guarded = None;
        let mut saved = if let Some(saved) = guarded {
            saved
        } else if operator_launch {
            #[cfg(target_os = "linux")]
            {
                if let Some((caller, deadline)) = graph_admission {
                    files
                        .save_graph_operator_domain(
                            expected.clone(),
                            document.clone(),
                            caller,
                            deadline,
                        )
                        .await?
                } else {
                    files
                        .save_operator_domain(expected.clone(), document.clone())
                        .await?
                }
            }
            #[cfg(not(target_os = "linux"))]
            {
                files
                    .save_operator_domain(expected.clone(), document.clone())
                    .await?
            }
        } else {
            files
                .save_domain(expected.clone(), document.clone())
                .await?
        };
        #[cfg(test)]
        files.before_domain_publish().await;
        if saved.effect != sodashitsu_persist::TargetEffect::Replaced {
            if !saved.unchanged_verified {
                clients.fault();
            }
            saved.result = Err(saved.result.err().unwrap_or(Error::Persistence));
            return Ok(Publication {
                saved,
                published: false,
            });
        }
        cutover();
        if let Err(error) = source.publish(&expected, document, clients) {
            // Storage has changed, so the old authority can no longer serve requests.
            clients.fault();
            saved.result = Err(error);
            return Ok(Publication {
                saved,
                published: false,
            });
        }
        // A completed replacement remains public even when temporary cleanup failed.
        if saved.result.is_err() {
            clients.fault();
        }
        Ok(Publication {
            saved,
            published: true,
        })
    }
    fn pane_count(&self) -> Result<usize> {
        Ok(self
            .current()?
            .snapshot()
            .workspaces
            .iter()
            .flat_map(|w| &w.tabs)
            .map(|t| t.panes.len())
            .sum())
    }
    fn interactive_spawn(&self, pane: &Pane, run: &PaneRun) -> Result<SpawnSpec> {
        let (cwd, shell) = pane.content.terminal().ok_or(Error::InvalidInput)?;
        Ok(SpawnSpec {
            program: shell.into(),
            args: vec![],
            cwd: cwd.into(),
            env: self.run_environment(
                std::env::vars_os().chain([("TERM".into(), "xterm-256color".into())]),
                pane.id,
                run,
            ),
            geometry: Geometry::default(),
        })
    }
    async fn launch(&self, pane: &Pane, run: &PaneRun) -> Result<Handle> {
        let mut spec = self.interactive_spawn(pane, run)?;
        #[cfg(target_os = "linux")]
        let command = self
            .command_spawn
            .as_ref()
            .filter(|command| command.pane == pane.id);
        #[cfg(target_os = "linux")]
        if let Some(command) = command {
            spec.program = "/bin/sh".into();
            spec.args = vec!["-c".into(), command.definition.command.clone().into()];
            spec.env.extend(command.environment.clone());
            spec.geometry = command.geometry;
        }
        let theme = {
            #[cfg(target_os = "linux")]
            let enabled = self.theme_launch;
            #[cfg(not(target_os = "linux"))]
            let enabled = false;
            enabled.then(|| {
                owner::ThemeBinding::new(
                    self.clients.clone(),
                    self.auth.clone(),
                    self.source.clone(),
                    pane.id,
                    run.id,
                )
            })
        };
        #[cfg(target_os = "linux")]
        if let Some(command) = command {
            let mut prepared =
                owner::prepare_start(self.spawns.clone(), self.render_budget.clone()).await?;
            if let Some(theme) = theme {
                prepared = prepared.with_theme(theme)?;
            }
            let command = command.clone();
            return prepared
                .activate_checked(spec, self.files.clone(), None, move || {
                    if !command.grant.normal_session()
                        || command
                            .source
                            .as_ref()
                            .is_some_and(|source| !source.is_current())
                    {
                        return Err(Error::Unauthorized);
                    }
                    command
                        .service
                        .resolve(command.revision, &command.definition.id)?;
                    Ok(())
                })
                .await;
        }
        let history_replay = std::fs::read_to_string(
            self.files
                .directory()
                .join("pane-history")
                .join(format!("{}.txt", pane.id)),
        )
        .ok()
        .filter(|s| !s.trim().is_empty());
        owner::start(
            spec,
            self.files.clone(),
            self.spawns.clone(),
            self.render_budget.clone(),
            theme,
            history_replay,
        )
        .await
    }
    fn plan_workspace(
        &self,
        expected: &SessionDocument,
        cwd: String,
        shell: String,
        label: Option<&str>,
    ) -> Result<(SessionDocument, Pane, Uuid, Uuid)> {
        let mut workspace = Workspace::single(cwd, shell).map_err(|_| Error::Internal)?;
        workspace.label = label
            .filter(|s| !s.trim().is_empty())
            .map(str::to_owned)
            .unwrap_or_else(|| sodashitsu_domain::default_workspace_label(&workspace.cwd));
        if workspace.tabs[0].label.is_empty() {
            workspace.tabs[0].label = "1".to_owned();
        }
        let pane = workspace.tabs[0].panes[0].clone();
        let tab_id = workspace.tabs[0].id;
        let workspace_id = workspace.id;
        let mut candidate = expected.snapshot().clone();
        candidate.saved_ms = now()?;
        candidate.focus = Some(Focus {
            workspace_id,
            tab_id,
            pane_id: pane.id,
        });
        candidate.workspaces.push(workspace);
        let mut candidate = SessionDocument::new(candidate).map_err(|_| Error::InvalidInput)?;
        candidate
            .set_desktop_bindings(expected.desktop_bindings().to_vec())
            .map_err(|_| Error::InvalidInput)?;
        Ok((candidate, pane, workspace_id, tab_id))
    }
    async fn create_workspace(&mut self, cwd: String, shell: String) -> Result<Focus> {
        if !valid_path(&cwd) || !valid_path(&shell) {
            return Err(Error::InvalidInput);
        }
        if self.pane_count()? >= sodashitsu_domain::MAX_PANES {
            return Err(Error::Busy);
        }
        let expected = self.current()?;
        let (candidate, pane, workspace_id, tab_id) =
            self.plan_workspace(&expected, cwd, shell, None)?;
        let run = self.prepare_run()?;
        let mut handle = self.launch(&pane, &run).await?;
        let publication = match self.publish(expected, candidate).await {
            Ok(report) if report.published => report,
            report => {
                handle.stop();
                let _ = handle.finish().await;
                return Err(match report {
                    Err(error) => error,
                    Ok(report) => report.saved.result.err().unwrap_or(Error::Persistence),
                });
            }
        };
        let pane_id = pane.id;
        let run_id = run.id;
        let mut slot = self.fresh_slot(pane, workspace_id);
        slot.install(run, handle);
        self.slots.insert(pane_id, slot);
        self.watch_pane_exit(pane_id, run_id);
        publication.saved.result?;
        Ok(Focus {
            workspace_id,
            tab_id,
            pane_id,
        })
    }
    async fn start_terminal(&mut self, id: Uuid) -> Result<()> {
        {
            let slot = self.slots.get_mut(&id).ok_or(Error::NotFound)?;
            #[cfg(target_os = "linux")]
            if slot.operator_pending() {
                return Err(Error::Busy);
            }
            slot.refresh().await?;
            if slot.handle.is_some() {
                return Err(Error::Conflict);
            }
        }
        let pane = self.slots.get(&id).ok_or(Error::NotFound)?.pane.clone();
        let run = self.prepare_run()?;
        let handle = self.launch(&pane, &run).await?;
        #[cfg(target_os = "linux")]
        if self.graph_owners.contains(&id) {
            handle.watch_graph(true);
        }
        let run_id = run.id;
        let slot = self.slots.get_mut(&id).ok_or(Error::Internal)?;
        slot.install(run, handle);
        slot.terminal = None;
        slot.exit = None;
        slot.error = None;
        self.watch_pane_exit(id, run_id);
        #[cfg(target_os = "linux")]
        if self.graph_owners.contains(&id) {
            self.forget_graph_run(id);
            if self.graph_delivery.samples_pane(id) {
                self.graph_sampling.insert(id);
            }
        }
        Ok(())
    }
    pub(super) fn watch_pane_exit(&mut self, pane: Uuid, run: Uuid) {
        let Some(mut completion) = self
            .slots
            .get(&pane)
            .filter(|slot| slot.run_id == Some(run))
            .and_then(|slot| slot.handle.as_ref())
            .map(Handle::completion)
        else {
            return;
        };
        self.pane_exits.spawn(async move {
            let _ = completion.wait_for(Option::is_some).await;
            (pane, run)
        });
    }
    async fn pane_exited(&mut self, pane: Uuid, run: Uuid) {
        #[cfg(target_os = "linux")]
        if self.command_panes.contains_key(&pane) {
            return;
        }
        let exited = self
            .slots
            .get(&pane)
            .filter(|slot| slot.run_id == Some(run))
            .and_then(|slot| slot.handle.as_ref())
            .and_then(|handle| handle.completion().borrow().clone());
        if !matches!(
            exited,
            Some(Ok(report)) if report.cause == sodashitsu_pty::Cause::Exited
        ) {
            return;
        }
        let Ok(document) = self.current() else {
            return;
        };
        if let Ok(change) = Self::plan_edit(
            &document,
            sodashitsu_domain::Edit::ClosePane { pane_id: pane },
        ) && self
            .apply_change_report(document, change)
            .await
            .result
            .is_err()
        {
            self.clients.fault();
        }
    }
    #[cfg(target_os = "linux")]
    async fn initial_terminal_tab(&mut self, cwd: String, shell: String) -> Result<Value> {
        let document = self.current()?;
        let snapshot = document.snapshot();
        let Some(first) = snapshot.workspaces.first() else {
            let focus = self.create_workspace(cwd, shell).await?;
            return Ok(json!({"tab_id":focus.tab_id}));
        };
        let (workspace, tab_id) = match &snapshot.focus {
            Some(focus) => {
                let workspace = snapshot
                    .workspaces
                    .iter()
                    .find(|workspace| workspace.id == focus.workspace_id)
                    .ok_or(Error::InvalidState)?;
                (workspace, focus.tab_id)
            }
            None => (first, first.active_tab_id),
        };
        let tab = workspace
            .tabs
            .iter()
            .find(|tab| tab.id == tab_id)
            .ok_or(Error::InvalidState)?;
        for pane in &tab.panes {
            if tab.zoomed_pane_id.is_none_or(|zoom| zoom == pane.id)
                && self
                    .slots
                    .get(&pane.id)
                    .is_some_and(|slot| slot.run_id.is_none())
            {
                match self.start_terminal(pane.id).await {
                    Ok(()) | Err(Error::SpawnFailed) => (),
                    Err(error) => return Err(error),
                }
            }
        }
        Ok(json!({"tab_id":tab_id}))
    }
    #[cfg(target_os = "linux")]
    async fn edit_displayed_terminal_tab(
        &mut self,
        focus: sodashitsu_protocol::local_tui::TabFocus,
        grant: super::super::lifecycle::ConnectionGrant,
        action: super::TerminalTabEdit,
        confirmed: Option<super::ObservedNotice>,
    ) -> Result<Value> {
        use super::TerminalTabEdit;
        use sodashitsu_domain::Edit;

        grant.check()?;
        let expected: BTreeMap<_, _> = focus
            .runs
            .iter()
            .map(|run| (run.pane_id, run.run_id))
            .collect();
        if expected.len() != focus.runs.len()
            || expected.len() > sodashitsu_domain::MAX_PANES
            || ((!matches!(action, TerminalTabEdit::Focus) || !expected.is_empty())
                && !expected.contains_key(&focus.pane_id))
        {
            return Err(Error::InvalidInput);
        }
        if focus.waiting_notice_id.is_some_and(|id| {
            id.is_nil()
                || !matches!(action, TerminalTabEdit::Focus)
                || !expected.contains_key(&focus.pane_id)
        }) {
            return Err(Error::InvalidInput);
        }
        let document = self.current()?;
        let workspace = document
            .snapshot()
            .workspaces
            .iter()
            .find(|workspace| workspace.id == focus.workspace_id)
            .ok_or(Error::Conflict)?;
        let tab = workspace
            .tabs
            .iter()
            .find(|tab| tab.id == focus.tab_id)
            .ok_or(Error::Conflict)?;
        if expected.is_empty() && focus.pane_id != tab.zoomed_pane_id.unwrap_or(tab.focused_pane_id)
        {
            return Err(Error::Conflict);
        }
        if terminal_tab_digest(tab)? != focus.layout_digest {
            return Err(Error::Conflict);
        }
        let mut observed = BTreeMap::new();
        for pane in
            terminal_ids(tab).filter(|pane| tab.zoomed_pane_id.is_none_or(|zoom| zoom == *pane))
        {
            let slot = self.slots.get_mut(&pane).ok_or(Error::Internal)?;
            slot.refresh().await?;
            if let Some(run) = slot.run_id.filter(|&run| slot.active_run(run)) {
                observed.insert(pane, run);
            }
        }
        if observed != expected {
            return Err(Error::Conflict);
        }
        let focus_gates = if let Some(notice_id) = focus.waiting_notice_id {
            let slot = self.slots.get(&focus.pane_id).ok_or(Error::Conflict)?;
            let waiting = slot
                .notices
                .waiting()
                .filter(|waiting| {
                    waiting
                        .current()
                        .is_some_and(|notice| notice.notice_id == notice_id)
                })
                .ok_or(Error::Conflict)?;
            let run = slot.handle.as_ref().ok_or(Error::Conflict)?.binding_run();
            let confirmed = confirmed.ok_or(Error::Conflict)?;
            if confirmed.notice != waiting.current() {
                return Err(Error::Conflict);
            }
            let completion = match (waiting.proof(), confirmed.completion) {
                (Some(current), Some(checked)) if Arc::ptr_eq(&current, &checked) => {
                    Some((current, confirmed.verified_at.ok_or(Error::Conflict)?))
                }
                (None, None) => None,
                _ => return Err(Error::Conflict),
            };
            Some((
                [run.send_gate, waiting.live_gate()],
                completion,
                grant.clone(),
            ))
        } else {
            None
        };
        let edit = match action {
            TerminalTabEdit::Focus => Edit::FocusPane {
                pane_id: focus.pane_id,
            },
            TerminalTabEdit::ToggleZoom => Edit::ZoomPane {
                pane_id: focus.pane_id,
                enabled: tab.zoomed_pane_id != Some(focus.pane_id),
            },
            TerminalTabEdit::Split(direction) => {
                let (cwd, shell) = tab
                    .panes
                    .iter()
                    .find(|pane| pane.id == focus.pane_id)
                    .and_then(|pane| pane.content.terminal())
                    .ok_or(Error::Conflict)?;
                Edit::SplitPane {
                    pane_id: focus.pane_id,
                    direction,
                    ratio: 0.5,
                    cwd: workspace.project_dir.as_deref().unwrap_or(cwd).to_owned(),
                    shell: shell.to_owned(),
                }
            }
        };
        grant.check()?;
        if let Some(gates) = focus_gates {
            let change = Self::plan_edit(&document, edit)?;
            let outcome = serde_json::to_value(change.outcome).map_err(|_| Error::Internal)?;
            let publication = Self::publish_domain(
                &self.source,
                &self.files,
                &self.clients,
                document,
                change.document,
                false,
                || {},
                Some(gates),
                None,
            )
            .await?;
            publication.saved.result?;
            grant.check()?;
            return Ok(outcome);
        }
        let result = self.edit(edit).await?;
        if matches!(action, TerminalTabEdit::Split(_)) {
            let pane = result
                .get("pane_id")
                .and_then(Value::as_str)
                .and_then(|id| id.parse().ok())
                .ok_or(Error::Internal)?;
            let response = self.split_terminal_result(focus.workspace_id, focus.tab_id, pane)?;
            grant.check()?;
            Ok(response)
        } else {
            Ok(result)
        }
    }

    #[cfg(target_os = "linux")]
    fn split_terminal_result(&self, workspace: Uuid, tab: Uuid, pane: Uuid) -> Result<Value> {
        use sodashitsu_protocol::local_tui::{DisplayedRun, TabSplit};

        let document = self.current()?;
        let tab = document
            .snapshot()
            .workspaces
            .iter()
            .find(|item| item.id == workspace)
            .and_then(|workspace| workspace.tabs.iter().find(|item| item.id == tab))
            .ok_or(Error::Internal)?;
        let slot = self.slots.get(&pane).ok_or(Error::Internal)?;
        let run = slot
            .run_id
            .filter(|&run| slot.active_run(run))
            .ok_or(Error::Conflict)?;
        serde_json::to_value(TabSplit {
            layout_digest: terminal_tab_digest(tab)?,
            selected: DisplayedRun {
                pane_id: pane,
                run_id: run,
            },
        })
        .map_err(|_| Error::Internal)
    }
    async fn execute(&mut self, operation: Operation) -> Result<Value> {
        match operation {
            Operation::Edit(edit) => {
                #[cfg(target_os = "linux")]
                if let sodashitsu_domain::Edit::ClosePane { pane_id } = &edit {
                    let document = self.current()?;
                    let change = self.plan_close_pane(&document, *pane_id)?;
                    return self.apply_change(document, change).await;
                }
                self.edit(edit).await
            }
            Operation::TerminalLaunch(request, grant) => self.terminal_launch(request, grant).await,
            Operation::WorkspaceOrganization(..)
            | Operation::WorkspaceOrganizationItems(..)
            | Operation::WorkspaceOrganizationItem(..) => Err(Error::Internal),
            #[cfg(target_os = "linux")]
            Operation::WorktreeManagement(..) => Err(Error::Internal),
            Operation::App(job) => {
                #[cfg(test)]
                job.before_select().await;
                let (expected, revision) = self.source.current_with_revision()?;
                #[cfg(target_os = "linux")]
                let worker = if let Some(workspace_id) = job.create_workspace() {
                    self.app_worker(&expected, workspace_id).await.map(Some)
                } else {
                    Ok(None)
                };
                #[cfg(not(target_os = "linux"))]
                let worker: Result<Option<(String, String)>> = if job.create_workspace().is_some() {
                    Err(Error::Unavailable)
                } else {
                    Ok(None)
                };
                let report = match worker
                    .and_then(|worker| job.select(&expected, revision, now()?, worker))
                {
                    Ok(change) => self.apply_change_report(expected, change).await,
                    Err(error) => super::AppReport {
                        result: Err(error),
                        effect: sodashitsu_persist::TargetEffect::None,
                        cleanup_incomplete: false,
                        published: false,
                    },
                };
                job.complete(report)
            }
            Operation::Create { cwd, shell } => self
                .create_workspace(cwd, shell)
                .await
                .map(|focus| json!(focus)),
            Operation::CaptureTransferScreen(workspace, tab, selected, grant) => {
                self.capture_transfer_screen(workspace, tab, selected, grant)
                    .await
            }
            Operation::TransferTerminalPane(request, grant) => {
                self.transfer_terminal_pane(request, grant).await
            }
            Operation::ArrangeTerminalPane(request, grant) => {
                self.arrange_terminal_pane(request, grant).await
            }
            Operation::ManageTerminalPane(request, grant) => {
                self.manage_terminal_pane(request, grant).await
            }
            #[cfg(target_os = "linux")]
            Operation::RunCustomCommand(request, grant, service) => {
                self.run_custom_command(request, grant, service).await
            }
            #[cfg(target_os = "linux")]
            Operation::CloseCustomPopup(launch, grant) => {
                self.popup_close(&grant, launch).await?;
                Ok(json!({"closed":true}))
            }
            Operation::ManageTerminalWorkspace(request, grant) => {
                self.manage_terminal_workspace(request, grant).await
            }
            Operation::ManageWebWorkspaceClose(request, grant) => {
                self.manage_web_workspace_close(request, grant).await
            }
            Operation::ManageTerminalTab(request, grant) => {
                self.manage_terminal_tab(request, grant).await
            }
            #[cfg(target_os = "linux")]
            Operation::InitialTerminalTab { cwd, shell } => {
                self.initial_terminal_tab(cwd, shell).await
            }
            #[cfg(target_os = "linux")]
            Operation::EditTerminalTab(action, focus, grant, confirmed) => {
                self.edit_displayed_terminal_tab(focus, grant, action, confirmed)
                    .await
            }
            Operation::Remove(id) => {
                let expected = self.current()?;
                let workspace = expected
                    .snapshot()
                    .workspaces
                    .iter()
                    .find(|workspace| workspace.id == id)
                    .ok_or(Error::NotFound)?;
                if topology::workspace_has_apps(workspace) {
                    return Err(Error::Conflict);
                }
                let ids: Vec<_> = workspace
                    .tabs
                    .iter()
                    .flat_map(|tab| {
                        tab.panes
                            .iter()
                            .filter(|pane| pane.content.terminal().is_some())
                            .map(|pane| pane.id)
                    })
                    .collect();
                for id in &ids {
                    if let Some(handle) = self.slots.get(id).and_then(|slot| slot.handle.as_ref()) {
                        handle.stop();
                    }
                }
                if ids.iter().any(|id| {
                    self.slots
                        .get(id)
                        .and_then(|slot| slot.handle.as_ref())
                        .is_some_and(Handle::observing)
                }) {
                    return Err(Error::Busy);
                }
                for id in &ids {
                    self.slots
                        .get_mut(id)
                        .ok_or(Error::Internal)?
                        .retire()
                        .await?;
                }
                let mut candidate = expected.snapshot().clone();
                candidate.saved_ms = now()?;
                candidate.workspaces.retain(|workspace| workspace.id != id);
                if candidate
                    .focus
                    .as_ref()
                    .is_some_and(|focus| focus.workspace_id == id)
                {
                    candidate.focus = None;
                }
                let mut document = SessionDocument::new(candidate).map_err(|_| Error::Internal)?;
                document
                    .set_desktop_bindings(expected.desktop_bindings().to_vec())
                    .map_err(|_| Error::Internal)?;
                let publication = self.publish(expected, document).await?;
                if publication.published {
                    for id in ids {
                        self.slots.remove(&id);
                    }
                    #[cfg(target_os = "linux")]
                    self.reconcile_graph_delivery(None);
                }
                publication.saved.result?;
                Ok(json!({"removed":true}))
            }
            Operation::Info(id) => {
                self.slots
                    .get_mut(&id)
                    .ok_or(Error::NotFound)?
                    .info(true)
                    .await
            }
            Operation::Status(id) => {
                self.slots
                    .get_mut(&id)
                    .ok_or(Error::NotFound)?
                    .info(false)
                    .await
            }
            Operation::ResourceRoots(grant, reply) => {
                if !grant.is_normal_for(&self.clients) {
                    return Err(Error::Unauthorized);
                }
                grant.check()?;
                #[cfg(target_os = "linux")]
                let roots = {
                    let document = self.current()?;
                    let mut roots = Vec::new();
                    for workspace in &document.snapshot().workspaces {
                        for tab in &workspace.tabs {
                            for pane in &tab.panes {
                                let Some(slot) = self.slots.get(&pane.id) else {
                                    continue;
                                };
                                let Some(run) = slot.run_id.filter(|run| slot.active_run(*run))
                                else {
                                    continue;
                                };
                                let Some(owner) = slot.handle.as_ref() else {
                                    continue;
                                };
                                roots.push(super::ResourceRoot {
                                    workspace: workspace.id,
                                    pane: pane.id,
                                    run,
                                    pid: owner.pid(),
                                    agent: owner.display_watch(),
                                    label: pane
                                        .label
                                        .as_deref()
                                        .unwrap_or("端末")
                                        .chars()
                                        .filter(|c| !c.is_control())
                                        .take(80)
                                        .collect(),
                                    probe: owner.directory_probe(),
                                    binding: owner.binding_run(),
                                });
                            }
                        }
                    }
                    roots
                };
                #[cfg(not(target_os = "linux"))]
                let roots = Vec::new();
                grant.check()?;
                let _ = reply.send(roots);
                Ok(json!({}))
            }
            #[cfg(target_os = "linux")]
            Operation::DisplaySubscribe(pane, grant, reply) => {
                if !grant.is_normal_for(&self.clients) {
                    return Err(Error::Unauthorized);
                }
                grant.check()?;
                let document = self.current()?;
                if Self::workspace_for_pane(&document, pane.pane_id)? != pane.workspace_id {
                    return Err(Error::Conflict);
                }
                let slot = self.slots.get(&pane.pane_id).ok_or(Error::NotFound)?;
                if !slot.active_run(pane.run_id) {
                    return Err(Error::Conflict);
                }
                let owner = slot.handle.as_ref().ok_or(Error::Conflict)?;
                let receiver = owner.display_watch();
                grant.check()?;
                let _ = reply.send((receiver, owner.binding_run()));
                Ok(json!({}))
            }
            #[cfg(target_os = "linux")]
            Operation::DisplaySeen(seen, grant) => {
                if !grant.is_normal_for(&self.clients) {
                    return Err(Error::Unauthorized);
                }
                grant.check()?;
                let document = self.current()?;
                if Self::workspace_for_pane(&document, seen.pane.pane_id)? != seen.pane.workspace_id
                {
                    return Err(Error::Conflict);
                }
                let slot = self.slots.get(&seen.pane.pane_id).ok_or(Error::NotFound)?;
                if !slot.active_run(seen.pane.run_id) {
                    return Err(Error::Conflict);
                }
                let owner = slot.handle.as_ref().ok_or(Error::Conflict)?;
                owner
                    .display_seen(
                        grant,
                        self.source.clone(),
                        seen.pane,
                        seen.instance_id,
                        seen.completion_seq,
                    )
                    .await?;
                Ok(json!({"seen":true}))
            }
            #[cfg(target_os = "linux")]
            Operation::DisplayInterest(panes, grant, caller, scope) => {
                if !grant.is_normal_for(&self.clients) {
                    return Err(Error::Unauthorized);
                }
                grant.check()?;
                let id = grant.id();
                if panes.is_empty() {
                    self.display_interests.remove(&id);
                } else {
                    self.display_interests.insert(
                        id,
                        DisplayInterest {
                            panes,
                            grant,
                            caller,
                            scope,
                        },
                    );
                }
                Ok(json!({}))
            }
            #[cfg(target_os = "linux")]
            Operation::GraphRead(grant) => {
                if !grant.is_normal_for(&self.clients) {
                    return Err(Error::Unauthorized);
                }
                grant.check()?;
                let document = self.current()?;
                let observation = self.graph_observation(&document);
                let graph = serde_json::to_value(observation).map_err(|_| Error::Internal)?;
                grant.check()?;
                Ok(graph)
            }
            Operation::ConfirmProjection(pane, run, grant) => {
                grant.check()?;
                let slot = self.slots.get_mut(&pane).ok_or(Error::NotFound)?;
                slot.refresh().await?;
                if !slot.active_run(run) {
                    return Err(Error::Conflict);
                }
                grant.check()?;
                self.current().map(|document| json!(document.as_ref()))
            }
            Operation::Start(id) => {
                self.start_terminal(id).await?;
                Ok(json!({"started":true}))
            }
            #[cfg(target_os = "linux")]
            Operation::UploadRun(pane, run, grant, reply) => {
                if !grant.is_normal_for(&self.clients) {
                    return Err(Error::Unauthorized);
                }
                grant.check()?;
                let slot = self.slots.get(&pane).ok_or(Error::NotFound)?;
                let owner = slot
                    .handle
                    .as_ref()
                    .filter(|_| slot.active_run(run))
                    .ok_or(Error::Conflict)?;
                reply.send(owner.binding_run()).map_err(|_| Error::Closed)?;
                Ok(json!({ "current": true }))
            }
            Operation::Observe(id, run, grant, reply) => {
                grant.check()?;
                #[cfg(target_os = "linux")]
                if self.popup_matches(&grant, id, run) {
                    let observed = self.popup_observe(&grant, id, run).await;
                    let _ = reply.send(observed);
                    return Ok(json!({"subscribed":true}));
                }
                let theme_binding = grant.normal_session().then(|| {
                    owner::ThemeBinding::new(
                        self.clients.clone(),
                        self.auth.clone(),
                        self.source.clone(),
                        id,
                        run,
                    )
                });
                let slot = self.slots.get_mut(&id).ok_or(Error::NotFound)?;
                slot.refresh().await?;
                if slot.run_id != Some(run) {
                    return Err(Error::Conflict);
                }
                let mut observed = None;
                if let Some(handle) = &slot.handle {
                    if let Some(binding) = theme_binding {
                        handle.bind_theme(binding).map_err(|error| match error {
                            Error::Closed if handle.observing() => Error::Busy,
                            error => error,
                        })?;
                    }
                    match handle.observe().await {
                        Err(Error::Closed) => {
                            if handle.observing() {
                                return Err(Error::Busy);
                            }
                            slot.retire().await?;
                        }
                        value => observed = Some(value),
                    }
                }
                let observed = match observed {
                    Some(value) => value,
                    None => {
                        if let Some(terminal) = &slot.terminal {
                            let mut publisher = super::render::Publisher::resume(
                                self.render_budget.clone(),
                                slot.render_sequence,
                            );
                            let receiver = publisher.observe(terminal)?;
                            publisher.publish(terminal, true, slot.exit.as_ref(), slot.error);
                            slot.render_sequence = publisher.sequence();
                            Ok(receiver)
                        } else {
                            Err(Error::Conflict)
                        }
                    }
                };
                let _ = reply.send(observed);
                Ok(json!({"subscribed":true}))
            }
            // Stops are dispatched with their own retained completion waiter.
            Operation::Stop(..) => Err(Error::Internal),
            #[cfg(target_os = "linux")]
            Operation::DesktopStop(..) => Err(Error::Internal),
            Operation::Input(id, run, grant, bytes) => {
                grant.check()?;
                #[cfg(target_os = "linux")]
                if self.popup_matches(&grant, id, run) {
                    let accepted = self.popup_input(grant, id, run, bytes).await?;
                    return Ok(json!({"accepted_bytes":accepted}));
                }
                if self.slots.get(&id).ok_or(Error::NotFound)?.run_id != Some(run) {
                    return Err(Error::Conflict);
                }
                let slot = self.slots.get_mut(&id).ok_or(Error::NotFound)?;
                slot.refresh().await?;
                let handle = slot.handle.as_ref().ok_or(Error::Conflict)?;
                let activity_connection = grant.id();
                let accepted = handle.input(grant, bytes).await?;
                self.clients.themes.activity(activity_connection);
                #[cfg(target_os = "linux")]
                {
                    slot.revoke_prompt();
                    slot.report.clear_input_waiting();
                    slot.notices.retire_waiting();
                    slot.completion_candidate = None;
                    slot.cancel_completion();
                }
                Ok(json!({"accepted_bytes":accepted}))
            }
            Operation::Resize(id, run, grant, geometry) => {
                grant.check()?;
                let tab = self
                    .current()?
                    .snapshot()
                    .workspaces
                    .iter()
                    .flat_map(|workspace| &workspace.tabs)
                    .find(|tab| tab.panes.iter().any(|pane| pane.id == id))
                    .map(|tab| tab.id)
                    .ok_or(Error::Conflict)?;
                if self.slots.get(&id).ok_or(Error::NotFound)?.run_id != Some(run) {
                    return Err(Error::Conflict);
                }
                let slot = self.slots.get_mut(&id).ok_or(Error::NotFound)?;
                slot.refresh().await?;
                let handle = slot.handle.as_ref().ok_or(Error::Conflict)?;
                let ticket = self.clients.themes.ticket(grant.id(), id, run, tab);
                let resized = handle.resize(grant.clone(), geometry).await?;
                if resized
                    && grant.check().is_ok()
                    && let Some(ticket) = ticket
                {
                    self.clients.themes.resized(ticket);
                }
                Ok(json!({"resized":resized,"deferred":!resized}))
            }
            Operation::Grid(id, run, grant, lease, action) => {
                if !grant.normal_session() || lease.is_nil() {
                    return Err(Error::Unauthorized);
                }
                if !self
                    .current()?
                    .snapshot()
                    .workspaces
                    .iter()
                    .flat_map(|w| &w.tabs)
                    .any(|t| t.panes.iter().any(|p| p.id == id))
                {
                    return Err(Error::Conflict);
                }
                let slot = self.slots.get_mut(&id).ok_or(Error::NotFound)?;
                if slot.run_id != Some(run) {
                    return Err(Error::Conflict);
                }
                slot.refresh().await?;
                let handle = slot.handle.as_ref().ok_or(Error::Conflict)?;
                let (status, generation) = handle.grid(grant, lease, action).await?;
                Ok(json!({"status":status,"generation":generation.to_string()}))
            }
        }
    }
    async fn job(&mut self, job: Job, _live: &mut mpsc::Receiver<AuthenticatedJob>) {
        match job {
            Job::AutoStartTerminal(id, reply) => {
                let already_running = self
                    .slots
                    .get(&id)
                    .is_some_and(|slot| slot.handle.is_some());
                let result = if already_running {
                    Ok(())
                } else {
                    self.start_terminal(id).await
                };
                #[cfg(target_os = "linux")]
                if !already_running
                    && result.is_ok()
                    && crate::runtime::web_extras::auto_resume_enabled(self.files.directory())
                    && let Some(cmd) = crate::runtime::web_extras::resume_command_for_pane(
                        self.files.directory(),
                        id,
                    )
                    && let Some(handle) = self.slots.get(&id).and_then(|s| s.handle.as_ref())
                {
                    handle.send_auto_resume(format!("{cmd}\r").into_bytes());
                }
                let _ = reply.send(result);
            }
            Job::EnsureNotEmpty(cwd, shell, reply) => {
                let empty = self
                    .current()
                    .map(|d| d.snapshot().workspaces.is_empty())
                    .unwrap_or(false);
                let result = if empty {
                    self.create_workspace(cwd, shell).await.map(|_| ())
                } else {
                    Ok(())
                };
                let _ = reply.send(result);
            }
            Job::SendPaneInput(id, bytes, reply) => {
                let result =
                    if let Some(handle) = self.slots.get(&id).and_then(|s| s.handle.as_ref()) {
                        handle.send_input_now(bytes)
                    } else {
                        Err(Error::NotFound)
                    };
                let _ = reply.send(result);
            }
            Job::SnapshotPaneText(id, reply) => {
                let result = if let Some(slot) = self.slots.get(&id) {
                    if let Some(handle) = &slot.handle {
                        handle.info().await.map(|snap| snap.plain_text())
                    } else if let Some(term) = &slot.terminal {
                        TextSnapshot::read(term).map(|snap| snap.plain_text())
                    } else {
                        Ok(String::new())
                    }
                } else {
                    Err(Error::NotFound)
                };
                let _ = reply.send(result);
            }
            Job::FlushPaneHistories(reply) => {
                let history_dir = self.files.directory().join("pane-history");
                let _ = std::fs::create_dir_all(&history_dir);
                let mut saved = 0usize;
                for (id, slot) in &self.slots {
                    let text = if let Some(handle) = &slot.handle {
                        handle.info().await.ok().map(|snap| snap.plain_text())
                    } else if let Some(term) = &slot.terminal {
                        TextSnapshot::read(term).ok().map(|snap| snap.plain_text())
                    } else {
                        None
                    };
                    if let Some(text) = text
                        && !text.trim().is_empty()
                    {
                        let path = history_dir.join(format!("{id}.txt"));
                        if std::fs::write(&path, text.as_bytes()).is_ok() {
                            saved += 1;
                        }
                    }
                }
                // Live cwd tracking -> auto-update workspace label when still using auto-generated name
                #[cfg(target_os = "linux")]
                if let Ok(doc) = self.current() {
                    let mut renames: Vec<(Uuid, String)> = Vec::new();
                    for ws in &doc.snapshot().workspaces {
                        let first_pane = ws.tabs.iter().flat_map(|t| t.panes.iter()).next();
                        let Some(pane) = first_pane else { continue };
                        let Some(handle) = self.slots.get(&pane.id).and_then(|s| s.handle.as_ref())
                        else {
                            continue;
                        };
                        let deadline = Instant::now() + std::time::Duration::from_millis(50);
                        let Ok(live_cwd) = handle.directory_probe().working_directory(deadline)
                        else {
                            continue;
                        };
                        let live_cwd_str = live_cwd.to_string_lossy();
                        let base_name = live_cwd.file_name().and_then(|s| s.to_str()).unwrap_or("");
                        let new_label = sodashitsu_domain::default_workspace_label(&live_cwd_str);
                        let cur = ws.label.trim();
                        let looks_auto = cur.is_empty()
                            || (!base_name.is_empty()
                                && (cur == base_name
                                    || cur.starts_with(&format!("{base_name} ("))));
                        if looks_auto && cur != new_label {
                            renames.push((ws.id, new_label));
                        }
                    }
                    for (workspace_id, label) in renames {
                        let _ = self
                            .edit(sodashitsu_domain::Edit::RenameWorkspace {
                                workspace_id,
                                label,
                            })
                            .await;
                    }
                }
                let _ = reply.send(saved);
            }
            Job::ApplyEdit(edit, reply) => {
                let res = {
                    #[cfg(target_os = "linux")]
                    if let sodashitsu_domain::Edit::ClosePane { pane_id } = &edit {
                        match self
                            .current()
                            .and_then(|doc| self.plan_close_pane(&doc, *pane_id).map(|c| (doc, c)))
                        {
                            Ok((doc, change)) => self.apply_change(doc, change).await,
                            Err(e) => Err(e),
                        }
                    } else {
                        self.edit(edit).await
                    }
                    #[cfg(not(target_os = "linux"))]
                    self.edit(edit).await
                };
                let _ = reply.send(res);
            }
            #[cfg(target_os = "linux")]
            Job::DesktopSelection(device, reply) => {
                if !reply.is_closed() {
                    let _ = reply.send(self.desktop_selection(device).await);
                }
            }
            #[cfg(target_os = "linux")]
            Job::DesktopPrompt(prompt) => self.desktop_prompt(prompt),
            #[cfg(target_os = "linux")]
            Job::PrepareRemoteApprovalReply(authenticated, reply, _permit) => {
                if !reply.is_closed() {
                    let _ = reply.send(self.prepare_remote_approval_reply(authenticated));
                }
            }
            #[cfg(target_os = "linux")]
            Job::AdmitRemoteApprovalReply(
                authenticated,
                route,
                fresh,
                kind,
                gate,
                reply,
                _permit,
            ) => {
                if !reply.is_closed() {
                    let _ = reply.send(self.admit_remote_approval_reply(
                        &authenticated,
                        route,
                        fresh,
                        kind,
                        &gate,
                    ));
                }
            }
            #[cfg(target_os = "linux")]
            Job::PrepareApprovalReply(authenticated, gate, reply, _permit) => {
                if !reply.is_closed() {
                    let _ = reply.send(self.prepare_approval_reply(authenticated, &gate));
                }
            }
            #[cfg(target_os = "linux")]
            Job::AdmitApprovalReply(authenticated, admission, reply, _permit) => {
                if !reply.is_closed() {
                    let _ = reply.send(self.admit_approval_reply(&authenticated, admission));
                }
            }
            #[cfg(target_os = "linux")]
            Job::RemoteDelegateAction {
                link,
                id,
                live,
                action,
                reply,
            } => {
                let _ = reply.send(self.remote_delegate_action(link, id, &live, action));
            }
            #[cfg(target_os = "linux")]
            Job::StageRemoteApproval { key, row, reply } => {
                let active = self
                    .slots
                    .get(&key.pane)
                    .is_some_and(|slot| slot.active_run(key.run));
                let local_pending = self
                    .pending_local_approval
                    .as_ref()
                    .is_some_and(|(pending, _)| *pending == key);
                let local_delivered = self.graph_delivery.has_approval_key(
                    key.offer,
                    sodashitsu_protocol::pane_invocation::Target {
                        pane_id: key.pane,
                        run_id: key.run,
                    },
                    std::time::Instant::now(),
                );
                let result =
                    if self.clients.status() != Status::Running || !active || reply.is_closed() {
                        Err(Error::Conflict)
                    } else {
                        self.remote_approval_recipients.stage(
                            key,
                            row,
                            local_pending || local_delivered,
                        )
                    };
                let _ = reply.send(result);
            }
            #[cfg(target_os = "linux")]
            Job::DeliveredRemoteApproval {
                key,
                stream,
                gate,
                proof,
                reply,
            } => {
                let result = if self.clients.status() != Status::Running || reply.is_closed() {
                    Err(Error::Conflict)
                } else {
                    self.remote_approval_recipients
                        .delivered(key, stream, &gate, proof)
                };
                let _ = reply.send(result);
            }
            #[cfg(target_os = "linux")]
            Job::CommitRemoteApproval {
                key,
                stream,
                gate,
                fresh,
                kind,
                deadline,
                relay,
                reply,
            } => {
                let result = if self.clients.status() != Status::Running || reply.is_closed() {
                    Err(Error::Conflict)
                } else {
                    self.remote_approval_recipients
                        .commit(key, stream, &gate, &fresh, kind, deadline, relay)
                };
                let _ = reply.send(result);
            }
            #[cfg(target_os = "linux")]
            Job::RetireRemoteApproval {
                key,
                stream,
                gate,
                reply,
            } => {
                let _ = reply.send(self.remote_approval_recipients.retire(key, stream, &gate));
            }
            #[cfg(all(test, target_os = "linux"))]
            Job::RemoteApprovalContainsForTest(key, reply) => {
                let _ = reply.send(self.remote_approval_recipients.contains(key));
            }
            #[cfg(target_os = "linux")]
            Job::GraphRemoteProjection { grant, reply } => {
                let result = grant.publish(|| {
                    let now = std::time::Instant::now();
                    let mut values = Vec::new();
                    for (endpoint, sample) in &self.graph_remote_values {
                        let graph_links::Endpoint::Remote {
                            machine_id,
                            pane_id,
                        } = *endpoint
                        else {
                            continue;
                        };
                        let Some(proof) = self.graph_remote_proofs.get(endpoint) else {
                            continue;
                        };
                        if proof.with_current(|| ()).is_none() {
                            continue;
                        }
                        let Some(remaining) = proof.expires().checked_duration_since(now) else {
                            continue;
                        };
                        let remaining_ms =
                            u64::try_from(remaining.as_millis()).unwrap_or(0).min(5000);
                        if remaining_ms == 0 {
                            continue;
                        }
                        values.push(crate::runtime::machines::graph_catalog::Projection {
                            machine_id,
                            workspace_id: sample.run.workspace_id,
                            tab_id: sample.run.tab_id,
                            pane_id,
                            identity: proof.identity(),
                            agent: crate::runtime::machines::graph_catalog::AgentProjection {
                                run_id: sample.run.run_id,
                                id: sample.run.agent_id,
                                kind: sample.kind,
                                state: sample.evidence,
                                completed: sample.completed,
                                remaining_ms,
                                display: sample.display.clone(),
                            },
                        });
                    }
                    values
                });
                let _ = reply.send(result);
            }
            #[cfg(target_os = "linux")]
            Job::GraphRemoteApprovalKey(input) => self.graph_remote_approval_key(input),
            #[cfg(target_os = "linux")]
            Job::GraphRemoteRefresh => self.sync_graph_remote_peers(),
            #[cfg(target_os = "linux")]
            Job::GraphRemoteObserved {
                machine,
                worker,
                pane,
                sample,
            } => self.remote_graph_update(machine, worker, pane, sample),
            #[cfg(target_os = "linux")]
            Job::GraphRemoteUnavailable { machine, worker } => {
                self.remote_graph_unavailable(machine, worker)
            }
            #[cfg(target_os = "linux")]
            Job::GraphRemoteInput(input) => self.graph_remote_input(input),
            #[cfg(target_os = "linux")]
            Job::GraphRemoteTail(input) => self.graph_remote_tail(input),
            #[cfg(target_os = "linux")]
            Job::GraphRemoteDemand {
                lane,
                panes,
                grant,
                actor,
                reply,
            } => {
                let result = grant
                    .publish_with_attachment(Some(&actor), || {
                        if lane.is_nil()
                            || panes.len() > sodashitsu_protocol::graph_agent::MAX_PANES
                            || panes.iter().any(Uuid::is_nil)
                        {
                            return Err(Error::InvalidInput);
                        }
                        self.graph_remote_demands
                            .insert(lane, panes.into_iter().collect());
                        self.refresh_graph_owners();
                        Ok(self.graph_remote_sequence)
                    })
                    .and_then(|result| result);
                let _ = reply.send(result);
            }
            #[cfg(target_os = "linux")]
            Job::GraphRemoteRelease(lane) => {
                self.graph_remote_demands.remove(&lane);
                self.graph_remote_samples.retain(|pane, _| {
                    self.graph_remote_demands
                        .values()
                        .any(|panes| panes.contains(pane))
                });
                self.refresh_graph_owners();
            }
            #[cfg(target_os = "linux")]
            Job::GraphRemoteSample {
                lane,
                pane,
                grant,
                actor,
                reply,
            } => {
                let result = if !self
                    .graph_remote_demands
                    .get(&lane)
                    .is_some_and(|panes| panes.contains(&pane))
                {
                    Err(Error::Unauthorized)
                } else if let Some((sequence, target, Some(sample))) =
                    self.graph_remote_samples.get(&pane)
                {
                    target
                        .with_current(|| {
                            grant
                                .publish_with_attachment(Some(&actor), || {
                                    let display = self
                                        .slots
                                        .get(&pane)
                                        .and_then(|slot| slot.handle.as_ref())
                                        .and_then(|owner| {
                                            owner.graph_display_for(sample.state, sample.kind)
                                        });
                                    Some((*sequence, target.clone(), *sample, display))
                                })
                                .map_err(crate::runtime::agents::runtime)
                        })
                        .map_err(agent_keys::observation_error)
                } else {
                    grant.publish_with_attachment(Some(&actor), || None)
                };
                let _ = reply.send(result);
            }
            #[cfg(target_os = "linux")]
            Job::GraphRemoteSelect {
                grant,
                actor,
                run,
                reply,
            } => {
                // Keep Source before the connection guard, as in BindingScope::publish_run.
                let result = self
                    .source
                    .with_current_document(|document| {
                        grant.publish_with_attachment(Some(&actor), || {
                            let found = document.snapshot().workspaces.iter().any(|workspace| {
                                workspace.id == run.workspace_id
                                    && workspace.tabs.iter().any(|tab| {
                                        tab.id == run.tab_id
                                            && tab.panes.iter().any(|pane| {
                                                pane.id == run.pane_id
                                                    && pane.content.terminal().is_some()
                                            })
                                    })
                            });
                            if !found {
                                return Err(Error::NotFound);
                            }
                            let slot = self.slots.get(&run.pane_id).ok_or(Error::NotFound)?;
                            if !slot.active_run(run.run_id) {
                                return Err(Error::Conflict);
                            }
                            let request = sodashitsu_agent_observation::Request::new(
                                run.workspace_id,
                                run.pane_id,
                                run.run_id,
                            )
                            .map_err(|_| Error::InvalidInput)?;
                            slot.handle
                                .as_ref()
                                .and_then(|owner| owner.graph_selection(request))
                                .ok_or(Error::Conflict)
                        })
                    })
                    .and_then(|result| result)
                    .and_then(|result| result);
                let _ = reply.send(result);
            }
            #[cfg(target_os = "linux")]
            Job::GraphOrdered { routing, reply } => {
                if let Err(mut routing) = reply.send(routing) {
                    let admitted = routing.release(Some(_live), 4);
                    self.drain_graph_publication(_live, admitted).await;
                }
            }
            #[cfg(target_os = "linux")]
            Job::ForkChild(mut job) => {
                if !job.reply.is_closed() {
                    let result = self.create_fork_child(job.source, _live).await;
                    let _ = job.reply.send(result);
                }
                let admitted = job.routing.release(Some(_live), 4);
                self.drain_graph_publication(_live, admitted).await;
            }
            #[cfg(target_os = "linux")]
            Job::AnnotateFork {
                source,
                child,
                mut routing,
            } => {
                let _ = self.commit_fork_origin(source, child, _live).await;
                let admitted = routing.release(Some(_live), 4);
                self.drain_graph_publication(_live, admitted).await;
            }
            #[cfg(target_os = "linux")]
            Job::DiscardForkChild {
                pane,
                run,
                mut routing,
                reply,
            } => {
                let result = self.discard_empty_fork_child(pane, run, _live).await;
                let _ = reply.send(result);
                let admitted = routing.release(Some(_live), 4);
                self.drain_graph_publication(_live, admitted).await;
            }
            #[cfg(all(test, target_os = "linux"))]
            Job::GraphOwnerForTest(pane, reply) => {
                let probe = self
                    .slots
                    .get(&pane)
                    .and_then(|slot| Some(slot.handle.as_ref()?.graph_for_test(slot.run_id?)));
                let _ = reply.send(probe);
            }
            #[cfg(all(test, target_os = "linux"))]
            Job::GraphApprovalForTest(link, reply) => {
                let _ = reply.send(self.graph_delivery.approval_id_for_test(link));
            }
            #[cfg(all(test, target_os = "linux"))]
            Job::GraphResultForTest(link, reply) => {
                self.graph_delivery
                    .history
                    .record(link, super::graph_history::Outcome::Waiting);
                let _ = reply.send(());
            }
            #[cfg(target_os = "linux")]
            Job::GraphSettings {
                grant,
                request,
                mut routing,
                reply,
            } => {
                let result = self.local_graph_settings(grant, request, _live).await;
                // Cheap graph reads and stale edits can keep several reservations
                // pending. Give the already admitted live queue a bounded turn.
                let admitted = routing.release(Some(_live), 4);
                let _ = reply.send(result);
                self.drain_graph_publication(_live, admitted).await;
            }
            #[cfg(target_os = "linux")]
            Job::GraphHistory {
                grant,
                link_id,
                limit,
                mut routing,
                reply,
            } => {
                if !reply.is_closed() {
                    let result = self.local_graph_history(grant, link_id, limit, _live).await;
                    let _ = reply.send(result);
                }
                let admitted = routing.release(Some(_live), 4);
                self.drain_graph_publication(_live, admitted).await;
            }
            #[cfg(all(test, target_os = "linux"))]
            Job::InternalStop(pane, reply) => {
                self.slots
                    .get(&pane)
                    .and_then(|slot| slot.handle.as_ref())
                    .unwrap()
                    .internal_stop_for_test(reply);
            }
            #[cfg(all(test, target_os = "linux"))]
            Job::AbortOwner(pane, reply) => {
                self.slots
                    .get(&pane)
                    .and_then(|slot| slot.handle.as_ref())
                    .unwrap()
                    .abort_for_test();
                let _ = reply.send(());
            }
            #[cfg(all(test, target_os = "linux"))]
            Job::ExitObserver(pane, reply) => {
                let _ = reply.send(
                    self.slots
                        .get(&pane)
                        .and_then(|slot| slot.handle.as_ref())
                        .map(Handle::exit_observer_for_test),
                );
            }
            #[cfg(target_os = "linux")]
            Job::PrepareHandoff(reply) => {
                let mut prepared = Vec::new();
                let mut paused = Vec::new();
                let mut err = None;
                let pane_ids: Vec<Uuid> = self.slots.keys().copied().collect();
                for pane_id in pane_ids {
                    let Some(slot) = self.slots.get_mut(&pane_id) else {
                        continue;
                    };
                    if slot.refresh().await.is_err() {
                        continue;
                    }
                    let Some(handle) = slot.handle.as_ref() else {
                        continue;
                    };
                    match handle.prepare_handoff().await {
                        Ok((fd, screen)) => {
                            paused.push(pane_id);
                            prepared.push((pane_id, fd, screen));
                        }
                        Err(e) => {
                            err = Some(e);
                            break;
                        }
                    }
                }
                if let Some(e) = err {
                    drop(prepared);
                    for pane_id in paused {
                        if let Some(handle) =
                            self.slots.get(&pane_id).and_then(|s| s.handle.as_ref())
                        {
                            handle.resume_handoff();
                        }
                    }
                    let _ = reply.send(Err(e));
                } else {
                    let _ = reply.send(Ok(prepared));
                }
            }
            #[cfg(target_os = "linux")]
            Job::ResumeHandoff(reply) => {
                for slot in self.slots.values() {
                    if let Some(handle) = slot.handle.as_ref() {
                        handle.resume_handoff();
                    }
                }
                let _ = reply.send(());
            }
            #[cfg(target_os = "linux")]
            Job::AdoptHandoff(panes, reply) => {
                let mut adopted = 0usize;
                let mut dropped = 0usize;
                for item in panes {
                    let can_adopt = self
                        .slots
                        .get(&item.pane_id)
                        .is_some_and(|slot| slot.handle.is_none());
                    if !can_adopt {
                        drop(item.fd);
                        if let Ok(raw) = i32::try_from(item.pid)
                            && raw > 0
                        {
                            let _ = nix::sys::signal::kill(
                                nix::unistd::Pid::from_raw(raw),
                                nix::sys::signal::Signal::SIGHUP,
                            );
                        }
                        dropped += 1;
                        continue;
                    }
                    let run = match self.prepare_run() {
                        Ok(run) => run,
                        Err(_) => {
                            drop(item.fd);
                            dropped += 1;
                            continue;
                        }
                    };
                    let prepared =
                        match owner::prepare_start(self.spawns.clone(), self.render_budget.clone())
                            .await
                        {
                            Ok(p) => p,
                            Err(_) => {
                                drop(item.fd);
                                dropped += 1;
                                continue;
                            }
                        };
                    match prepared
                        .activate_adopted(item.fd, item.pid, item.screen, self.files.clone())
                        .await
                    {
                        Ok(handle) => {
                            let run_id = run.id;
                            if let Some(slot) = self.slots.get_mut(&item.pane_id) {
                                slot.install(run, handle);
                                slot.terminal = None;
                                slot.exit = None;
                                slot.error = None;
                                self.watch_pane_exit(item.pane_id, run_id);
                                adopted += 1;
                            } else {
                                dropped += 1;
                            }
                        }
                        Err(_) => {
                            if let Ok(raw) = i32::try_from(item.pid)
                                && raw > 0
                            {
                                let _ = nix::sys::signal::kill(
                                    nix::unistd::Pid::from_raw(raw),
                                    nix::sys::signal::Signal::SIGHUP,
                                );
                            }
                            dropped += 1;
                        }
                    }
                }
                let _ = reply.send(Ok((adopted, dropped)));
            }
            Job::Authenticated(job) => self.authenticated_job(job).await,
            Job::ExtensionTask(job) => self.extension_task(job).await,
            #[cfg(target_os = "linux")]
            Job::Operator(job) => self.operator_job(job, _live).await,
            Job::Agent(job) => self.agent_job(job).await,
            #[cfg(target_os = "linux")]
            Job::AgentKeys(job) => self.agent_keys(job),
            #[cfg(target_os = "linux")]
            Job::AgentPrompt(job) => self.agent_prompt(job),
            #[cfg(target_os = "linux")]
            Job::AgentStart(job) => self.agent_start(job),
            #[cfg(target_os = "linux")]
            Job::ReportRead(job) => self.report_read(job),
            #[cfg(target_os = "linux")]
            Job::SummaryIdWatch(key, reply) => {
                if !reply.is_closed() {
                    let _ = reply.send(self.watch_summary_id(key));
                }
            }
            #[cfg(target_os = "linux")]
            Job::SummarySpawn {
                mut command,
                dedicated,
                authority,
                waiting,
                deadline,
                reply,
            } => {
                let result = authority
                    .publish(|| {
                        if waiting.has_changed().is_err() || std::time::Instant::now() >= deadline {
                            return Err(Error::Closed);
                        }
                        if let Some(key) = dedicated.as_ref() {
                            self.check_summary_id(key)?;
                        }
                        let started = std::time::Instant::now();
                        if started >= deadline || waiting.has_changed().is_err() {
                            return Err(Error::Closed);
                        }
                        command
                            .spawn()
                            .map(|child| (child, started))
                            .map_err(|_| Error::SpawnFailed)
                    })
                    .and_then(|result| result);
                let _ = reply.send(result);
            }
            #[cfg(target_os = "linux")]
            Job::Notification(job) => self.notification_lookup(job),
            #[cfg(target_os = "linux")]
            Job::LiveNotices(job) => self.live_notice_lookup(job),
            #[cfg(all(test, target_os = "linux"))]
            Job::RetainedAgentReport(pane, reply) => {
                if let Some(slot) = self.slots.get(&pane) {
                    let _ =
                        reply.send((slot.report.parent().clone(), slot.report.children().count));
                }
            }
            #[cfg(all(test, target_os = "linux"))]
            Job::InputWaitingForTest(pane, now, reply) => {
                let _ = reply.send(
                    self.slots
                        .get(&pane)
                        .and_then(|slot| slot.report.input_waiting_at(now)),
                );
            }
            #[cfg(all(test, target_os = "linux"))]
            Job::CompletionCandidateForTest(pane, reply) => {
                let _ = reply.send(
                    self.slots
                        .get(&pane)
                        .and_then(|slot| slot.completion_candidate.as_ref())
                        .map(|candidate| candidate.stopped),
                );
            }
            #[cfg(all(test, target_os = "linux"))]
            Job::CompletionReadyForTest(pane, reply) => {
                let _ = reply.send(
                    self.slots
                        .get(&pane)
                        .and_then(|slot| slot.completion_check.as_ref())
                        .is_some_and(|scope| scope.is_ready()),
                );
            }
            #[cfg(target_os = "linux")]
            Job::PromptRead(job) => self.prompt_read(job),
            #[cfg(target_os = "linux")]
            Job::PromptWrite(job) => self.prompt_write(job),
            #[cfg(target_os = "linux")]
            Job::ScheduledPromptTarget(pane, reply) => {
                if !reply.is_closed() {
                    let _ = reply.send(self.scheduled_prompt_target(pane));
                }
            }
            #[cfg(target_os = "linux")]
            Job::CursorTicket(mut authenticated, reply, _permit) => {
                if !reply.is_closed()
                    && !authenticated.expired()
                    && self.clients.status() == Status::Running
                {
                    let result = (|| {
                        let request = authenticated.request();
                        let slot = self.invocation_slot(request)?;
                        let session_ok = match (&request.operation, slot.report.parent()) {
                            (
                                pane_invocation::Operation::CursorUsageReport(report),
                                agent_report::State::Reported {
                                    engine: agent_report::ReportedEngine::Cursor,
                                    session,
                                    ..
                                },
                            ) => session.as_str() == report.session.as_str(),
                            (
                                pane_invocation::Operation::CursorChildReport(report),
                                agent_report::State::Reported {
                                    engine: agent_report::ReportedEngine::Cursor,
                                    session,
                                    ..
                                },
                            ) => match report {
                                sodashitsu_protocol::cursor_child_report::Report::Observation {
                                    child,
                                    parent,
                                    ..
                                } => {
                                    child.as_str() != session.as_str()
                                        && parent
                                            .as_ref()
                                            .is_none_or(|p| p.as_str() == session.as_str())
                                }
                                sodashitsu_protocol::cursor_child_report::Report::Stop {
                                    parent,
                                    child,
                                    ..
                                } => {
                                    parent.as_str() == session.as_str()
                                        && child.as_str() != session.as_str()
                                }
                            },
                            (
                                pane_invocation::Operation::CursorUsageReport(_)
                                | pane_invocation::Operation::CursorChildReport(_),
                                _,
                            ) => false,
                            _ => return Err(Failure::InvalidRequest),
                        };
                        if !session_ok {
                            return Err(Failure::StalePane);
                        }
                        let origin = slot.report_origin.clone().ok_or(Failure::StalePane)?;
                        if !slot
                            .handle
                            .as_ref()
                            .is_some_and(|h| origin.report_is_foreground(&h.directory_probe()))
                        {
                            return Err(Failure::StalePane);
                        }
                        let revision = slot
                            .report_generation
                            .get_or_insert_with(ReportGeneration::default)
                            .revision;
                        Ok(super::super::pane_invocation::CursorTicket { revision, origin })
                    })();
                    let result = result.map(|ticket| {
                        authenticated.set_cursor_ticket(ticket);
                        authenticated
                    });
                    let _ = reply.send(result);
                }
            }
            #[cfg(target_os = "linux")]
            Job::InvocationProbe(authenticated, reply, _permit) => {
                if !reply.is_closed()
                    && !authenticated.expired()
                    && self.clients.status() == Status::Running
                {
                    let result = self
                        .invocation_slot(authenticated.request())
                        .map(|slot| slot.handle.as_ref().map(|h| h.directory_probe()));
                    let _ = reply.send(result.map(|probe| (authenticated, probe)));
                }
            }
            #[cfg(target_os = "linux")]
            Job::CurrentInvocation(mut authenticated, reply, _permit) => {
                if !reply.is_closed()
                    && !authenticated.expired()
                    && self.clients.status() == Status::Running
                {
                    let deadline = authenticated.deadline();
                    let cursor_ticket = authenticated.take_cursor_ticket();
                    let report_origin = authenticated.report_origin();
                    let completion_origin = authenticated.completion_origin();
                    let request = authenticated.into_request();
                    let quota_report = matches!(
                        &request.operation,
                        pane_invocation::Operation::AgentUsageReport(_)
                            | pane_invocation::Operation::CursorUsageReport(_)
                            | pane_invocation::Operation::CursorChildReport(_)
                    );
                    let result =
                        if matches!(request.operation, pane_invocation::Operation::Split { .. }) {
                            match self.split_current(request, deadline).await {
                                Ok(child) => Reply::Split(child),
                                Err(error) => Reply::Rejected(error),
                            }
                        } else {
                            self.invoke(request, report_origin, completion_origin, cursor_ticket)
                        };
                    let lineage = match result {
                        Reply::ReportAccepted(_) if quota_report => None,
                        Reply::ReportAccepted(child) => {
                            self.take_ready_lineage(child).map(|parent| (child, parent))
                        }
                        _ => None,
                    };
                    let lineage = lineage.map(|(child, parent)| {
                        let routing = operator_jobs::PublicationRouting::activate(
                            &self.operator_publications,
                        );
                        (child, parent, routing)
                    });
                    let _ = reply.send(result);
                    if let Some((child, parent, mut routing)) = lineage {
                        let _ = self.commit_lineage(child, parent, _live).await;
                        let admitted = routing.release(Some(_live), 4);
                        self.drain_graph_publication(_live, admitted).await;
                    }
                }
            }
            #[cfg(target_os = "linux")]
            Job::PreviewInvocation(authenticated, reply, _permit) => {
                if !reply.is_closed()
                    && !authenticated.expired()
                    && self.clients.status() == Status::Running
                {
                    let _ = reply.send(self.preview_invocation(authenticated));
                }
            }
            #[cfg(target_os = "linux")]
            Job::PreviewOpenInvocation(authenticated, live, reply, _permit) => {
                if !reply.is_closed()
                    && !authenticated.expired()
                    && self.clients.status() == Status::Running
                {
                    let _ = reply.send(self.preview_open_invocation(authenticated, live));
                }
            }
            #[cfg(target_os = "linux")]
            Job::PreviewWs(request, reply) => {
                if !reply.is_closed() {
                    let _ = reply.send(self.preview_ws_command(request));
                }
            }
            #[cfg(target_os = "linux")]
            Job::ManagedPreviewViewer(id, owner, reply) => {
                if !reply.is_closed() {
                    self.retain_preview_viewers();
                    let _ = reply.send(self.preview.managed_viewer(id, owner));
                }
            }
            #[cfg(target_os = "linux")]
            Job::ManagedRemotePreviewViewer(request, reply) => {
                if !reply.is_closed() {
                    self.retain_preview_viewers();
                    let _ = reply.send(self.preview.managed_remote_viewer(request));
                }
            }
            #[cfg(target_os = "linux")]
            Job::PreviewHelper(request, reply) => {
                if !reply.is_closed() {
                    self.retain_preview_viewers();
                    let _ = reply.send(self.preview.apply_helper(request));
                }
            }
            #[cfg(target_os = "linux")]
            Job::PreviewPreparation(request, reply) => {
                if !reply.is_closed() {
                    let result = self.preview_preparation_command(request);
                    let _ = reply.send(result);
                }
            }
            #[cfg(target_os = "linux")]
            Job::PreviewOffer(request, reply) => {
                if !reply.is_closed() {
                    self.retain_preview_viewers();
                    let _ = reply.send(self.preview.apply_offer(request));
                }
            }
            #[cfg(target_os = "linux")]
            Job::PreviewTransfer(request, reply) => {
                if !reply.is_closed() {
                    self.retain_preview_viewers();
                    let _ = reply.send(self.preview.authorize_transfer(request));
                }
            }
            #[cfg(target_os = "linux")]
            Job::SessionToolsProof(authenticated, reply, _permit) => {
                if !reply.is_closed()
                    && !authenticated.expired()
                    && self.clients.status() == Status::Running
                {
                    let _ = reply.send(self.session_tools_proof(authenticated.into_request()));
                }
            }
            #[cfg(target_os = "linux")]
            Job::ProjectInvocation(authenticated, reply, _permit) => {
                if !reply.is_closed()
                    && !authenticated.expired()
                    && self.clients.status() == Status::Running
                {
                    let _ = reply.send(self.project_invocation(authenticated.into_request()));
                }
            }
            #[cfg(target_os = "linux")]
            Job::DisplayAuthor(authenticated, reply, _permit) => {
                if !reply.is_closed()
                    && !authenticated.expired()
                    && self.clients.status() == Status::Running
                {
                    let _ = reply.send(self.display_author(authenticated.into_request()));
                }
            }
            #[cfg(target_os = "linux")]
            Job::QuestionAuthor(authenticated, reply, _permit) => {
                if !reply.is_closed()
                    && !authenticated.expired()
                    && self.clients.status() == Status::Running
                {
                    let _ = reply.send(self.question_author(authenticated.into_request()));
                }
            }
        }
    }
    #[cfg(target_os = "linux")]
    fn invoke(
        &mut self,
        request: pane_invocation::Request,
        report_origin: Option<Arc<super::super::pane_invocation::ReportOrigin>>,
        completion_origin: Option<Arc<super::super::pane_invocation::ReportOrigin>>,
        cursor_ticket: Option<super::super::pane_invocation::CursorTicket>,
    ) -> Reply {
        let pending_summary = match &request.operation {
            pane_invocation::Operation::AgentReport(agent_report::Event::Start {
                engine,
                session,
                ..
            }) => self.summary_ids.iter().find_map(|(candidate, gate)| {
                (candidate.engine == *engine && candidate.session == *session)
                    .then(|| gate.upgrade())
                    .flatten()
            }),
            _ => None,
        };
        #[cfg(target_os = "linux")]
        let state_dir_for_report = self.files.directory().to_path_buf();
        let slot = match self.invocation_slot(&request) {
            Ok(slot) => slot,
            Err(error) => return Reply::Rejected(error),
        };
        match request.operation {
            pane_invocation::Operation::Status => Reply::Running(request.target),
            pane_invocation::Operation::ApprovalReply(_)
            | pane_invocation::Operation::AgentSessionNotes
            | pane_invocation::Operation::AgentSessionTodos
            | pane_invocation::Operation::ProjectRead
            | pane_invocation::Operation::ProjectList
            | pane_invocation::Operation::ProjectSearch
            | pane_invocation::Operation::ProjectEditRead
            | pane_invocation::Operation::ProjectEditSave
            | pane_invocation::Operation::ProjectEditStatus
            | pane_invocation::Operation::ProjectExecStart
            | pane_invocation::Operation::ProjectExecStatus
            | pane_invocation::Operation::ProjectExecCancel
            | pane_invocation::Operation::ProjectGitHistory
            | pane_invocation::Operation::ProjectGitCommitDiff
            | pane_invocation::Operation::ProjectGitStatus
            | pane_invocation::Operation::ProjectGitWorktreeDiff
            | pane_invocation::Operation::ProjectSkill
            | pane_invocation::Operation::ProjectMemoryObserve
            | pane_invocation::Operation::ProjectMemoryWrite => {
                Reply::Rejected(Failure::InvalidRequest)
            }
            pane_invocation::Operation::CursorUsageReport(report) => {
                let (Some(ticket), Some(origin)) = (cursor_ticket, report_origin) else {
                    return Reply::Rejected(Failure::StalePane);
                };
                let valid = matches!(slot.report.parent(), agent_report::State::Reported { engine: agent_report::ReportedEngine::Cursor, session, .. } if session.as_str() == report.session.as_str())
                    && slot.report_origin.as_ref().is_some_and(|current| {
                        current.same_process(&ticket.origin) && current.same_process(&origin)
                    })
                    && slot.handle.as_ref().is_some_and(|handle| {
                        origin.report_is_foreground(&handle.directory_probe())
                    })
                    && slot
                        .report_generation
                        .as_ref()
                        .is_some_and(|generation| generation.revision == ticket.revision);
                if !valid {
                    return Reply::Rejected(Failure::StalePane);
                }
                let now = std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .ok()
                    .and_then(|d| i64::try_from(d.as_millis()).ok());
                let Some(now) = now else {
                    return Reply::Rejected(Failure::Unavailable);
                };
                let generation = slot.report_generation.as_mut().expect("validated");
                if generation.cursor.apply(&report, now)
                    == sodashitsu_agent_usage::cursor::Apply::Invalidated
                {
                    generation.cursor_gate.close();
                }
                Reply::ReportAccepted(request.target)
            }
            pane_invocation::Operation::CursorChildReport(report) => {
                let (Some(ticket), Some(origin)) = (cursor_ticket, report_origin) else {
                    return Reply::Rejected(Failure::StalePane);
                };
                let session_ok = match slot.report.parent() {
                    agent_report::State::Reported {
                        engine: agent_report::ReportedEngine::Cursor,
                        session,
                        ..
                    } => match &report {
                        sodashitsu_protocol::cursor_child_report::Report::Observation {
                            child,
                            parent,
                            ..
                        } => {
                            child.as_str() != session.as_str()
                                && parent
                                    .as_ref()
                                    .is_none_or(|p| p.as_str() == session.as_str())
                        }
                        sodashitsu_protocol::cursor_child_report::Report::Stop {
                            parent,
                            child,
                            ..
                        } => {
                            parent.as_str() == session.as_str()
                                && child.as_str() != session.as_str()
                        }
                    },
                    _ => false,
                };
                let valid = session_ok
                    && slot.report_origin.as_ref().is_some_and(|current| {
                        current.same_process(&ticket.origin) && current.same_process(&origin)
                    })
                    && slot.handle.as_ref().is_some_and(|handle| {
                        origin.report_is_foreground(&handle.directory_probe())
                    })
                    && slot
                        .report_generation
                        .as_ref()
                        .is_some_and(|generation| generation.revision == ticket.revision);
                if !valid {
                    return Reply::Rejected(Failure::StalePane);
                }
                slot.agents.cursor_children.offer(ticket.revision, report);
                Reply::ReportAccepted(request.target)
            }
            pane_invocation::Operation::AgentUsageReport(report) => {
                let Some(origin) = report_origin else {
                    return Reply::Rejected(Failure::StalePane);
                };
                // Every new report supersedes the previous held report for this pane.
                slot.pending_quota = None;
                match slot.quota_verdict(request.target.run_id, &report, &origin) {
                    QuotaVerdict::Accept => {
                        slot.agents.quota.note(slot.pane.id, &report);
                        Reply::ReportAccepted(request.target)
                    }
                    QuotaVerdict::Hold => {
                        slot.pending_quota = Some(PendingQuota {
                            report,
                            origin,
                            run: request.target.run_id,
                            next: tokio::time::Instant::now() + std::time::Duration::from_secs(1),
                            retry: 0,
                        });
                        Reply::ReportAccepted(request.target)
                    }
                    QuotaVerdict::Reject => Reply::Rejected(Failure::StalePane),
                }
            }
            pane_invocation::Operation::AgentReport(event) => {
                // A new provider's start must be tied to its actual foreground
                // process before it can retire or replace any current report.
                let root_provider = match &event {
                    agent_report::Event::AgyStart { .. } => Some(agent_report::ReportedEngine::Agy),
                    agent_report::Event::GrokStart { .. } => {
                        Some(agent_report::ReportedEngine::Grok)
                    }
                    agent_report::Event::CursorStart { .. } => {
                        Some(agent_report::ReportedEngine::Cursor)
                    }
                    _ => None,
                };
                let provider_origin = if matches!(
                    &event,
                    agent_report::Event::AgyStart { .. }
                        | agent_report::Event::MuseStart { .. }
                        | agent_report::Event::GrokStart { .. }
                        | agent_report::Event::CursorStart { .. }
                ) {
                    let Some(origin) = report_origin.as_ref().filter(|origin| {
                        slot.handle.as_ref().is_some_and(|handle| {
                            origin.report_is_foreground(&handle.directory_probe())
                        })
                    }) else {
                        return Reply::Rejected(Failure::StalePane);
                    };
                    Some(origin.clone())
                } else {
                    None
                };
                if matches!(
                    &event,
                    agent_report::Event::MuseStart { .. }
                        | agent_report::Event::AgyStart { .. }
                        | agent_report::Event::GrokStart { .. }
                        | agent_report::Event::CursorStart { .. }
                ) {
                    if let Some(handle) = &slot.handle {
                        handle.invalidate_resume_candidate();
                    }
                    if let Some(origin) = provider_origin.as_ref() {
                        slot.consume_resume(origin.clone());
                    }
                }
                // Copilot reports remain accepted without a captured origin.
                // Only a verified foreground origin can authorize fork.
                let copilot_start = matches!(&event, agent_report::Event::CopilotStart { .. });
                let copilot_origin = copilot_start
                    .then(|| {
                        report_origin
                            .as_ref()
                            .filter(|origin| {
                                slot.handle.as_ref().is_some_and(|handle| {
                                    origin.is_foreground(&handle.directory_probe())
                                })
                            })
                            .cloned()
                    })
                    .flatten();
                if let Some(origin) = copilot_origin.as_ref() {
                    if let Some(handle) = &slot.handle {
                        handle.invalidate_resume_candidate();
                    }
                    slot.consume_resume(origin.clone());
                }
                let copilot_process_changed = copilot_start
                    && match (&slot.report_origin, &copilot_origin) {
                        (Some(previous), Some(current)) => !previous.same_process(current),
                        (None, None) => false,
                        _ => true,
                    };
                let provider_process_changed = provider_origin.as_ref().is_some_and(|origin| {
                    slot.report_origin
                        .as_ref()
                        .is_some_and(|previous| !origin.same_process(previous))
                });
                if let Some(gate) = pending_summary {
                    gate.close();
                }
                let changes_parent = slot.report.changes_parent(&event)
                    || provider_process_changed
                    || copilot_process_changed;
                let is_start = matches!(event, agent_report::Event::Start { .. });
                let turn = match &event {
                    agent_report::Event::CodexTurn {
                        session,
                        turn,
                        activity,
                    } => Some((session.clone(), turn.clone(), *activity)),
                    _ => None,
                };
                let claude_turn = match &event {
                    agent_report::Event::ClaudeTurn {
                        session,
                        prompt,
                        activity,
                    } => Some((session.clone(), *prompt, *activity)),
                    _ => None,
                };
                let sees_waiting = matches!(
                    event,
                    agent_report::Event::InputActivity {
                        engine: agent_report::Engine::Claude,
                        state: agent_report::InputActivity::Waiting,
                        ..
                    }
                );
                let clears_waiting = changes_parent
                    || matches!(
                        event,
                        agent_report::Event::Start { .. }
                            | agent_report::Event::InputActivity {
                                state: agent_report::InputActivity::Resumed,
                                ..
                            }
                            | agent_report::Event::ClaudeTurn {
                                activity: agent_report::ClaudeTurnActivity::Submitted,
                                ..
                            }
                    );
                let replaces_session = changes_parent
                    && !matches!(slot.report.parent(), agent_report::State::Unreported);
                if changes_parent {
                    slot.agents.quota.retire_pane(slot.pane.id);
                    let pending_matches_new = match (&slot.pending_quota, &event) {
                        (
                            Some(pending),
                            agent_report::Event::Start {
                                engine: agent_report::Engine::Claude,
                                session,
                                ..
                            },
                        ) => quota_session_matches(session.as_str(), pending.report.session_id),
                        _ => false,
                    };
                    if !pending_matches_new {
                        slot.pending_quota = None;
                    }
                    slot.revoke_report();
                }
                let revokes_prompt = changes_parent
                    || matches!(
                        event,
                        agent_report::Event::Start { .. }
                            | agent_report::Event::InputActivity { .. }
                            | agent_report::Event::CodexTurn {
                                activity: agent_report::CodexTurnActivity::Submitted
                                    | agent_report::CodexTurnActivity::Continued,
                                ..
                            }
                            | agent_report::Event::ClaudeTurn {
                                activity: agent_report::ClaudeTurnActivity::Submitted,
                                ..
                            }
                    );
                let received_at_ms = if matches!(
                    &event,
                    agent_report::Event::Subagent {
                        event: sodashitsu_protocol::subagent_report::Event::Start { .. },
                        ..
                    }
                ) {
                    crate::runtime::agents::now().ok().filter(|time| {
                        *time <= sodashitsu_protocol::subagent_report::MAX_TIMESTAMP_MS
                    })
                } else {
                    None
                };
                if slot.report.apply_at(event, received_at_ms) {
                    #[cfg(target_os = "linux")]
                    match slot.report.parent() {
                        agent_report::State::Reported {
                            engine, session, ..
                        } => {
                            crate::runtime::web_extras::record_pane_agent_session(
                                &state_dir_for_report,
                                slot.pane.id,
                                engine.as_str(),
                                session.as_str(),
                            );
                        }
                        agent_report::State::Ended => {
                            crate::runtime::web_extras::clear_pane_agent_session(
                                &state_dir_for_report,
                                slot.pane.id,
                            );
                        }
                        agent_report::State::Unreported => {}
                    }
                    if clears_waiting {
                        slot.completion_candidate = None;
                        slot.claude_completion = None;
                        slot.auto_pending = None;
                        slot.cancel_completion();
                    }
                    if let Some((session, prompt, activity)) = claude_turn {
                        let proof = report_origin
                            .as_ref()
                            .filter(|origin| {
                                slot.handle.as_ref().is_some_and(|handle| {
                                    let probe = handle.directory_probe();
                                    origin.is_foreground(&probe)
                                        && slot.report_origin.as_ref().is_some_and(|start| {
                                            start.is_foreground(&probe)
                                                && origin.same_process(start)
                                        })
                                })
                            })
                            .cloned();
                        match activity {
                            agent_report::ClaudeTurnActivity::Submitted => {
                                slot.claude_completion =
                                    proof.map(|origin| ClaudeCompletionCandidate {
                                        session,
                                        prompt,
                                        origin,
                                    });
                            }
                            agent_report::ClaudeTurnActivity::Stopped => {
                                let checking =
                                    slot.completion_check.as_ref().is_some_and(|scope| {
                                        scope.kind() == sodashitsu_agent_observation::Kind::Claude
                                            && std::time::Instant::now() < scope.deadline()
                                    });
                                if let Some(origin) = ClaudeCompletionCandidate::matched(
                                    &slot.claude_completion,
                                    &session,
                                    prompt,
                                    proof.as_ref(),
                                    |a, b| a.same_process(b),
                                ) {
                                    if !checking
                                        && let Some(handle) = slot.handle.as_ref()
                                        && let Ok(occurred_at) = crate::runtime::agents::now()
                                    {
                                        slot.completion_retry_at = None;
                                        slot.completion_check = Some(super::CompletionScope::new(
                                            handle.binding_run(),
                                            handle.directory_probe(),
                                            origin,
                                            occurred_at,
                                            sodashitsu_agent_observation::Kind::Claude,
                                        ));
                                    }
                                }
                            }
                        }
                    }
                    if let Some((session, turn, activity)) = turn {
                        if matches!(
                            activity,
                            agent_report::CodexTurnActivity::Submitted
                                | agent_report::CodexTurnActivity::Continued
                        ) {
                            slot.auto_pending = None;
                            slot.cancel_completion();
                        }
                        let proof = report_origin
                            .as_ref()
                            .filter(|origin| {
                                slot.handle.as_ref().is_some_and(|handle| {
                                    let probe = handle.directory_probe();
                                    origin.is_foreground(&probe)
                                        && slot.completion_start.as_ref().is_some_and(|start| {
                                            start.is_foreground(&probe)
                                                && origin.same_process(start)
                                        })
                                })
                            })
                            .or_else(|| {
                                completion_origin.as_ref().filter(|origin| {
                                    slot.handle.as_ref().is_some_and(|handle| {
                                        let probe = handle.directory_probe();
                                        origin.is_foreground(&probe)
                                            && slot.completion_start.as_ref().is_some_and(|start| {
                                                start.is_foreground(&probe)
                                                    && origin.same_process(start)
                                            })
                                    })
                                })
                            })
                            .cloned();
                        super::notifications::CompletionCandidate::accepted(
                            &mut slot.completion_candidate,
                            &session,
                            &turn,
                            activity,
                            proof,
                            |a, b| a.same_process(b),
                        );
                        if activity == agent_report::CodexTurnActivity::Stopped
                            && let Some(candidate) = slot
                                .completion_candidate
                                .as_ref()
                                .filter(|candidate| candidate.stopped)
                            && let Some(handle) = slot.handle.as_ref()
                            && let Ok(occurred_at) = crate::runtime::agents::now()
                        {
                            slot.completion_retry_at = None;
                            slot.completion_check = Some(super::CompletionScope::new(
                                handle.binding_run(),
                                handle.directory_probe(),
                                candidate.proof().clone(),
                                occurred_at,
                                sodashitsu_agent_observation::Kind::Codex,
                            ));
                        }
                    }
                    if is_start {
                        let origin = report_origin.filter(|origin| {
                            slot.handle.as_ref().is_some_and(|handle| {
                                origin.is_foreground(&handle.directory_probe())
                            })
                        });
                        if let Some(origin) = &origin {
                            if slot
                                .report_origin
                                .as_ref()
                                .is_some_and(|previous| !origin.same_process(previous))
                            {
                                // No borrowed proof can authorize a replacement process.
                                slot.agents.quota.retire_pane(slot.pane.id);
                                slot.revoke_report();
                            }
                            slot.report_origin = Some(origin.clone());
                        }
                        slot.completion_start = origin.or_else(|| {
                            completion_origin.filter(|origin| {
                                slot.handle.as_ref().is_some_and(|handle| {
                                    origin.is_foreground(&handle.directory_probe())
                                })
                            })
                        });
                    }
                    if let Some(origin) = provider_origin {
                        slot.agy_hook_image = root_provider.and_then(|kind| {
                            slot.handle
                                .as_ref()
                                .and_then(|handle| {
                                    origin.report_root_image(&handle.directory_probe())
                                })
                                .map(|image| (kind, image))
                        });
                        slot.resume_image = None; // The accepted hook supersedes argv-derived evidence.
                        // These providers have no Codex completion or turn authority.
                        slot.report_origin = Some(origin);
                    }
                    if copilot_start {
                        if copilot_origin.is_some() {
                            slot.resume_image = None;
                        }
                        slot.report_origin = copilot_origin;
                    }
                    slot.prompt_session_changed |= replaces_session;
                    if clears_waiting {
                        slot.notices.retire_waiting();
                    }
                    if sees_waiting {
                        slot.cancel_completion();
                        slot.notices.begin_waiting();
                    }
                    if revokes_prompt {
                        slot.revoke_prompt();
                    }
                    Reply::ReportAccepted(request.target)
                } else {
                    Reply::Rejected(Failure::StalePane)
                }
            }
            pane_invocation::Operation::Ask
            | pane_invocation::Operation::Split { .. }
            | pane_invocation::Operation::Display(_)
            | pane_invocation::Operation::Preview(_)
            | pane_invocation::Operation::PreviewOpen(_) => {
                Reply::Rejected(Failure::InvalidRequest)
            }
        }
    }

    #[cfg(target_os = "linux")]
    fn notification_lookup(&mut self, job: super::notifications::Lookup) {
        use crate::runtime::agents::Failure;
        let result = job
            .scope
            .publish_run(&job.connection, job.actor.as_ref(), || {
                let _admission = job.admission.lock_open().ok_or(Failure::Cancelled)?;
                if job.reply.is_closed() || std::time::Instant::now() >= job.deadline {
                    return Err(Failure::Cancelled);
                }
                let slot = self
                    .slots
                    .get_mut(&job.target.pane_id)
                    .filter(|slot| slot.active_run(job.target.run_id))
                    .ok_or(Failure::Changed)?;
                let (notice, generation) = slot.notices.observe();
                let owner = if notice.is_some() {
                    slot.notices
                        .waiting()
                        .filter(|owner| owner.current() == notice)
                } else {
                    None
                };
                let completion = owner.as_ref().and_then(|owner| owner.proof());
                if let Some(proof) = &completion {
                    if let Err(error) = proof.publish(|| ()) {
                        if error == Failure::Changed {
                            slot.notices.retire_completed();
                        }
                        return Err(error);
                    }
                }
                if job
                    .expected
                    .is_some_and(|id| notice.is_none_or(|current| current.notice_id != id))
                {
                    return Err(Failure::NotFound);
                }
                Ok((notice, generation, completion, owner))
            });
        let _ =
            job.reply.send(
                result.map(|(notice, generation, completion, owner)| ObservedNotice {
                    notice,
                    generation,
                    completion,
                    owner,
                    verified_at: None,
                    admission: job.admission,
                    scope: job.scope,
                    connection: job.connection,
                    actor: job.actor,
                    deadline: job.deadline,
                }),
            );
    }

    #[cfg(target_os = "linux")]
    fn live_notice_lookup(&mut self, job: super::notifications::LiveLookup) {
        use crate::runtime::agents::{Failure, runtime};
        use sodashitsu_protocol::notifications::{Target, live::LiveNotice};

        let result = (|| {
            if job.reply.is_closed() || std::time::Instant::now() >= job.deadline {
                return Err(Failure::Cancelled);
            }
            job.connection.check().map_err(runtime)?;
            let _admitted = job.admission.lock_open().ok_or(Failure::Cancelled)?;
            let (document, revision) = self.source.current_with_revision().map_err(runtime)?;
            let workspace = document
                .snapshot()
                .workspaces
                .iter()
                .find(|workspace| Some(workspace.id) == job.workspace);
            if job.require_workspace && workspace.is_none() {
                return Err(Failure::NotFound);
            }
            let mut rows = Vec::new();
            let mut runs = Vec::new();
            let mut notices = Vec::new();
            for (workspace_id, pane) in document
                .snapshot()
                .workspaces
                .iter()
                .filter(|workspace| job.workspace.is_none() || Some(workspace.id) == job.workspace)
                .flat_map(|workspace| {
                    workspace
                        .tabs
                        .iter()
                        .flat_map(move |tab| tab.panes.iter().map(move |pane| (workspace.id, pane)))
                })
            {
                let Some(slot) = self.slots.get_mut(&pane.id) else {
                    continue;
                };
                let Some((run_id, run)) = slot
                    .run_id
                    .filter(|run| slot.active_run(*run))
                    .zip(slot.handle.as_ref())
                else {
                    continue;
                };
                let Some(waiting) = slot.notices.waiting() else {
                    continue;
                };
                let Some(notice) = waiting.current() else {
                    continue;
                };
                if let Some(proof) = waiting.proof() {
                    match proof.publish(|| ()) {
                        Ok(()) => {}
                        Err(Failure::Changed) => {
                            slot.notices.retire_completed();
                            continue;
                        }
                        // Inconclusive evidence retains the row; action paths
                        // independently require a fresh physical proof.
                        Err(_) => {}
                    }
                }
                rows.push(LiveNotice {
                    target: Target {
                        workspace_id,
                        pane_id: pane.id,
                        run_id,
                    },
                    notice,
                });
                runs.push(run.binding_run());
                notices.push(waiting);
            }
            Ok(super::ObservedLiveNotices {
                rows,
                runs,
                notices,
                document,
                revision,
                changes: match job.workspace {
                    Some(id) => self.notice_changes.workspace(id).current(),
                    None => self.notice_changes.global().current(),
                },
                source: self.source.clone(),
                connection: job.connection.clone(),
                admission: job.admission.clone(),
                deadline: job.deadline,
            })
        })();
        let _ = job.reply.send(result);
    }

    #[cfg(target_os = "linux")]
    fn preview_ws_command(&mut self, request: super::WsPreview) -> super::preview::WsResult {
        use super::preview::{Action, ViewerOwner};
        use crate::runtime::agents;
        let owner = if matches!(request.command, Action::Viewer(_)) {
            self.retain_preview_viewers();
            Some(ViewerOwner::new(&request))
        } else {
            None
        };
        request
            .scope
            .publish_run(&request.connection, request.attachment.as_ref(), || {
                let _admitted = request
                    .admission
                    .lock_open()
                    .ok_or(agents::Failure::Cancelled)?;
                if std::time::Instant::now() >= request.deadline {
                    return Err(agents::Failure::Cancelled);
                }
                Ok(match request.command {
                    Action::Candidate(command) => self.preview_command(request.target, command),
                    Action::Viewer(viewer) => self.preview.apply_viewer(
                        request.connection.id(),
                        owner.ok_or(agents::Failure::Internal)?,
                        viewer,
                    ),
                })
            })
    }

    #[cfg(target_os = "linux")]
    fn watch_summary_id(
        &mut self,
        key: crate::runtime::agent_summary::record::Key,
    ) -> Result<Arc<RunSendGate>> {
        self.check_summary_id(&key)?;
        self.summary_ids
            .retain(|(_, gate)| gate.strong_count() != 0);
        if self.summary_ids.iter().any(|(pending, _)| *pending == key) {
            return Err(Error::Busy);
        }
        let gate = Arc::new(RunSendGate::default());
        self.summary_ids.push((key, Arc::downgrade(&gate)));
        Ok(gate)
    }

    #[cfg(target_os = "linux")]
    fn check_summary_id(&self, key: &crate::runtime::agent_summary::record::Key) -> Result<()> {
        if self.slots.values().any(|slot| {
            slot.run_id.is_some_and(|run| slot.active_run(run))
                && matches!(slot.report.parent(), agent_report::State::Reported {
                    engine: agent_report::ReportedEngine::Core(engine), session, ..
                } if *engine == key.engine && *session == key.session)
        }) {
            Err(Error::InvalidInput)
        } else {
            Ok(())
        }
    }

    #[cfg(target_os = "linux")]
    fn preview_preparation_command(
        &mut self,
        request: super::PreviewPreparationJob,
    ) -> super::PreviewPreparationResult {
        use crate::runtime::agents;
        use sodashitsu_protocol::web_preview::preparations::Request;
        if let Request::Prepare(prepare) = request.request
            && self
                .slots
                .get(&prepare.target.pane_id)
                .is_some_and(|slot| !slot.active_run(prepare.target.run_id))
        {
            let document = self.current().map_err(agents::runtime)?;
            let belongs_to_workspace = document
                .snapshot()
                .workspaces
                .iter()
                .find(|workspace| workspace.id == prepare.target.workspace_id)
                .into_iter()
                .flat_map(|workspace| &workspace.tabs)
                .flat_map(|tab| &tab.panes)
                .any(|pane| pane.id == prepare.target.pane_id && pane.content.terminal().is_some());
            return Err(if belongs_to_workspace {
                agents::Failure::Changed
            } else {
                agents::Failure::NotFound
            });
        }
        self.retain_preview_viewers();
        self.preview.apply_preparation(request)
    }

    #[cfg(target_os = "linux")]
    fn retain_preview_viewers(&mut self) {
        // Viewer reclamation consults other connections outside the caller's
        // mutation guards. The Hub below still admits the current call under them.
        let slots = &self.slots;
        self.preview.retain_viewers(|target| {
            slots
                .get(&target.pane_id)
                .is_some_and(|slot| slot.active_run(target.run_id))
        });
    }

    #[cfg(target_os = "linux")]
    fn preview_invocation(
        &mut self,
        authenticated: crate::runtime::pane_invocation::Authenticated,
    ) -> std::result::Result<super::PendingPreview, Failure> {
        let deadline = authenticated.deadline();
        let request = authenticated.into_request();
        let (run, target) = self.preview_invocation_target(&request)?;
        let pane_invocation::Operation::Preview(command) = request.operation else {
            return Err(Failure::InvalidRequest);
        };
        if matches!(command, sodashitsu_protocol::web_preview::Command::Viewers) {
            self.retain_preview_viewers();
        }
        let clients = self.clients.clone();
        let result = clients
            .while_running(|| {
                // Keep the same lock order as scheduled prompt admission.
                let Some(_current) = run.lock_current() else {
                    return Some(Err(Failure::StalePane));
                };
                if tokio::time::Instant::now() >= deadline {
                    return Some(Err(Failure::Unavailable));
                }
                Some(Ok(self.preview_command(target, command)))
            })
            .ok_or(Failure::Unavailable)??;
        Ok(super::PendingPreview { run, result })
    }

    #[cfg(target_os = "linux")]
    fn preview_open_invocation(
        &mut self,
        authenticated: crate::runtime::pane_invocation::Authenticated,
        live: std::sync::Arc<crate::runtime::lifecycle::RunSendGate>,
    ) -> super::PaneOpenResult {
        let deadline = authenticated.deadline().into_std();
        let request = authenticated.into_request();
        let (_, target) = self.preview_invocation_target(&request)?;
        let pane_invocation::Operation::PreviewOpen(open) = request.operation else {
            return Err(Failure::InvalidRequest);
        };
        self.retain_preview_viewers();
        // The viewer scope locks the current run when reserving the request.
        Ok(self.preview.prepare_pane_open(target, open, live, deadline))
    }

    #[cfg(target_os = "linux")]
    fn preview_invocation_target(
        &mut self,
        request: &pane_invocation::Request,
    ) -> std::result::Result<(super::BindingRun, sodashitsu_protocol::web_preview::Target), Failure>
    {
        let pane = request.target;
        let run = self
            .invocation_slot(request)?
            .handle
            .as_ref()
            .ok_or(Failure::StalePane)?
            .binding_run();
        let document = self.current().map_err(|_| Failure::Unavailable)?;
        let workspace_id = document
            .snapshot()
            .workspaces
            .iter()
            .find_map(|workspace| {
                workspace
                    .tabs
                    .iter()
                    .any(|tab| tab.panes.iter().any(|entry| entry.id == pane.pane_id))
                    .then_some(workspace.id)
            })
            .ok_or(Failure::StalePane)?;
        Ok((
            run,
            sodashitsu_protocol::web_preview::Target {
                workspace_id,
                pane_id: pane.pane_id,
                run_id: pane.run_id,
            },
        ))
    }

    #[cfg(target_os = "linux")]
    fn preview_command(
        &mut self,
        target: sodashitsu_protocol::web_preview::Target,
        command: sodashitsu_protocol::web_preview::Command,
    ) -> std::result::Result<
        sodashitsu_protocol::web_preview::Reply,
        sodashitsu_protocol::web_preview::Failure,
    > {
        let slots = &self.slots;
        self.preview.retain_current(|target| {
            slots
                .get(&target.pane_id)
                .is_some_and(|slot| slot.active_run(target.run_id))
        });
        self.preview.apply(target, command)
    }

    #[cfg(target_os = "linux")]
    fn invocation_slot(
        &mut self,
        request: &pane_invocation::Request,
    ) -> std::result::Result<&mut Slot, Failure> {
        #[cfg(test)]
        self.invocation_lookups
            .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let target = request.target;
        let slot = self
            .slots
            .get_mut(&target.pane_id)
            .filter(|slot| slot.active_run(target.run_id))
            .ok_or(Failure::StalePane)?;
        let capability = slot.capability.as_ref().ok_or(Failure::StalePane)?;
        check_invocation_capability(capability, &request.capability)?;
        Ok(slot)
    }

    #[cfg(target_os = "linux")]
    fn session_tools_proof(
        &mut self,
        request: pane_invocation::Request,
    ) -> std::result::Result<super::SessionToolsProof, Failure> {
        use sodashitsu_protocol::agent_report::State;
        let target = request.target;
        let document = self.source.current().map_err(|_| Failure::Unavailable)?;
        let workspace = document
            .snapshot()
            .workspaces
            .iter()
            .find(|workspace| {
                workspace
                    .tabs
                    .iter()
                    .any(|tab| tab.panes.iter().any(|pane| pane.id == target.pane_id))
            })
            .map(|workspace| workspace.id)
            .ok_or(Failure::StalePane)?;
        let (_, epoch) = self
            .source
            .workspace_version(workspace)
            .map_err(|_| Failure::StalePane)?;
        let source = self.source.clone();
        let slot = self.invocation_slot(&request)?;
        let run = slot
            .handle
            .as_ref()
            .ok_or(Failure::StalePane)?
            .binding_run();
        let (engine, session) = match slot.report.parent() {
            State::Reported {
                engine, session, ..
            } => (*engine, session.clone()),
            _ => return Err(Failure::NotFound),
        };
        let provider_origin = if matches!(
            engine,
            agent_report::ReportedEngine::Agy
                | agent_report::ReportedEngine::Muse
                | agent_report::ReportedEngine::Grok
                | agent_report::ReportedEngine::Cursor
        ) {
            let origin = slot.report_origin.clone().ok_or(Failure::StalePane)?;
            let probe = slot
                .handle
                .as_ref()
                .ok_or(Failure::StalePane)?
                .directory_probe();
            if !origin.report_is_foreground(&probe) {
                return Err(Failure::StalePane);
            }
            Some((origin, probe))
        } else {
            None
        };
        let generation = slot
            .report_generation
            .get_or_insert_with(ReportGeneration::default);
        let report = sodashitsu_protocol::session_tools::ReportRef {
            kind: engine.as_str().to_owned(),
            session_id: session.as_str().to_owned(),
            report_revision: generation.revision,
        };
        let proof = super::SessionToolsProof {
            target,
            report,
            source,
            workspace,
            epoch,
            run,
            generation: Arc::downgrade(&generation.gate),
            provider_origin,
        };
        proof.publish(|| ()).ok_or(Failure::StalePane)?;
        Ok(proof)
    }

    #[cfg(target_os = "linux")]
    fn project_invocation(
        &self,
        request: pane_invocation::Request,
    ) -> std::result::Result<super::ProjectInvocation, Failure> {
        if !request.operation.is_operator_project() {
            return Err(Failure::InvalidRequest);
        }
        let target = request.target;
        let slot = self.slots.get(&target.pane_id).ok_or(Failure::StalePane)?;
        let reserved = slot
            .project_invocation
            .as_ref()
            .filter(|invocation| invocation.run == target.run_id)
            .ok_or(Failure::StalePane)?;
        let current = if slot.run_id.is_some() {
            slot.active_run(target.run_id)
        } else {
            !slot.stop_pending && slot.operator_pending()
        };
        if !current {
            return Err(Failure::StalePane);
        }
        check_invocation_capability(&reserved.capability, &request.capability)?;
        Ok((target, reserved.readiness.clone()))
    }

    #[cfg(target_os = "linux")]
    fn display_author(
        &mut self,
        request: pane_invocation::Request,
    ) -> std::result::Result<super::DisplayAuthor, Failure> {
        if !matches!(request.operation, pane_invocation::Operation::Display(_)) {
            return Err(Failure::InvalidRequest);
        }
        let run = self
            .invocation_slot(&request)?
            .handle
            .as_ref()
            .ok_or(Failure::StalePane)?
            .binding_run();
        super::DisplayAuthor::new(request.target, run)
    }

    #[cfg(target_os = "linux")]
    fn question_author(
        &mut self,
        request: pane_invocation::Request,
    ) -> std::result::Result<super::QuestionAuthor, Failure> {
        use super::{QuestionAuthor, QuestionOrigin, question::display_label};
        if !matches!(request.operation, pane_invocation::Operation::Ask) {
            return Err(Failure::InvalidRequest);
        }
        let target = request.target;
        let run = self
            .invocation_slot(&request)?
            .handle
            .as_ref()
            .ok_or(Failure::StalePane)?
            .binding_run();
        let document = self.current().map_err(|_| Failure::Unavailable)?;
        let origin = document
            .snapshot()
            .workspaces
            .iter()
            .find_map(|workspace| {
                workspace.tabs.iter().find_map(|tab| {
                    tab.panes
                        .iter()
                        .find(|pane| pane.id == target.pane_id)
                        .map(|pane| QuestionOrigin {
                            workspace_id: workspace.id,
                            tab_id: tab.id,
                            pane_id: pane.id,
                            run_id: target.run_id,
                            workspace_label: display_label(&workspace.label),
                            tab_label: display_label(&tab.label),
                            pane_label: pane.label.as_deref().map(display_label),
                        })
                })
            })
            .ok_or(Failure::StalePane)?;
        Ok(QuestionAuthor::new(self.agents.clone(), run, origin))
    }
    #[cfg(target_os = "linux")]
    fn report_read(&mut self, job: super::ReportRead) {
        use super::{BindingScope, ReportKind, ReportSnapshot};
        use crate::runtime::agents::Failure;

        let overdue = || job.reply.is_closed() || tokio::time::Instant::now() >= job.deadline;
        if overdue() || self.clients.status() != Status::Running {
            return;
        }
        if job.target.check().is_ok() {
            let request = job.target.request();
            if let Some(slot) = self
                .slots
                .get_mut(&request.pane_id())
                .filter(|slot| slot.active_run(request.run_id()))
            {
                slot.poll_resume();
            }
        }
        let result = job.target.with_current(|| {
            if overdue() {
                return Err(Failure::Cancelled);
            }
            let request = job.target.request();
            let slot = self
                .slots
                .get_mut(&request.pane_id())
                .filter(|slot| slot.active_run(request.run_id()))
                .ok_or(Failure::Changed)?;
            // Retire the observed provider generation on positive foreground-loss
            // evidence so the next source watch can wait on an unreported pane.
            // An inconclusive process probe does not erase a valid report.
            if matches!(
                slot.report.parent(),
                agent_report::State::Reported {
                    engine: agent_report::ReportedEngine::Agy
                        | agent_report::ReportedEngine::Muse
                        | agent_report::ReportedEngine::Grok
                        | agent_report::ReportedEngine::Cursor,
                    ..
                }
            ) && slot.report_origin.as_ref().is_none_or(|origin| {
                slot.handle.as_ref().is_none_or(|handle| {
                    matches!(
                        origin.report_foreground_status(&handle.directory_probe()),
                        Ok(false)
                    )
                })
            }) {
                slot.clear_report();
            }
            Ok(match job.kind {
                ReportKind::Parent => {
                    let requires_origin = matches!(
                        slot.report.parent(),
                        sodashitsu_protocol::agent_report::State::Reported {
                            engine: sodashitsu_protocol::agent_report::ReportedEngine::Agy
                                | sodashitsu_protocol::agent_report::ReportedEngine::Muse
                                | sodashitsu_protocol::agent_report::ReportedEngine::Grok
                                | sodashitsu_protocol::agent_report::ReportedEngine::Cursor,
                            ..
                        }
                    );
                    let foreground = !requires_origin
                        || slot.report_origin.as_ref().is_some_and(|origin| {
                            slot.handle.as_ref().is_some_and(|handle| {
                                origin.report_is_foreground(&handle.directory_probe())
                            })
                        });
                    ReportSnapshot::Parent(if requires_origin && !foreground {
                        sodashitsu_protocol::agent_report::State::Unreported
                    } else {
                        slot.report.parent().clone()
                    })
                }
                ReportKind::Subagents => {
                    let revision = if matches!(
                        slot.report.parent(),
                        sodashitsu_protocol::agent_report::State::Reported {
                            engine: sodashitsu_protocol::agent_report::ReportedEngine::Core(
                                sodashitsu_protocol::agent_report::Engine::Claude
                            ),
                            ..
                        }
                    ) {
                        Some(
                            slot.report_generation
                                .get_or_insert_with(ReportGeneration::default)
                                .revision,
                        )
                    } else {
                        None
                    };
                    ReportSnapshot::Subagents(slot.report.children(), revision)
                }
                kind @ (ReportKind::WorkBinding
                | ReportKind::Usage
                | ReportKind::Child { .. }
                | ReportKind::ChildUsage { .. }) => {
                    let running = match &kind {
                        ReportKind::Child {
                            id,
                            revision,
                            require_active,
                        }
                        | ReportKind::ChildUsage {
                            id,
                            revision,
                            require_active,
                            ..
                        } => {
                            let generation =
                                slot.report_generation.as_ref().ok_or(Failure::Changed)?;
                            if generation.revision != *revision
                                || !matches!(
                                    slot.report.parent(),
                                    sodashitsu_protocol::agent_report::State::Reported {
                                        engine:
                                            sodashitsu_protocol::agent_report::ReportedEngine::Core(
                                                sodashitsu_protocol::agent_report::Engine::Claude
                                            ),
                                        ..
                                    }
                                )
                            {
                                return Err(Failure::Changed);
                            }
                            let running = slot.report.child_is_active(id);
                            if *require_active && !running {
                                return Err(Failure::NotFound);
                            }
                            running
                        }
                        _ => false,
                    };
                    let handle = slot.handle.as_ref().ok_or(Failure::Changed)?;
                    let run = handle.binding_run();
                    let origin = slot
                        .report_origin
                        .clone()
                        .map(|origin| (origin, handle.directory_probe()));
                    let generation = slot
                        .report_generation
                        .get_or_insert_with(ReportGeneration::default);
                    let mut scope = BindingScope::new(
                        job.target.clone(),
                        run,
                        Arc::downgrade(&generation.gate),
                        generation.revision,
                        slot.report.parent().clone(),
                        origin,
                        handle.directory_probe(),
                    );
                    if matches!(&kind, ReportKind::Usage)
                        && matches!(
                            slot.report.parent(),
                            agent_report::State::Reported {
                                engine: agent_report::ReportedEngine::Cursor,
                                ..
                            }
                        )
                    {
                        scope = scope.with_cursor_usage(
                            generation.cursor.snapshot(),
                            &generation.cursor_gate,
                        );
                    }
                    if let ReportKind::ChildUsage { id, started_at, .. } = &kind {
                        let current = slot.report.child_started_at(id);
                        let actual = current.flatten();
                        if started_at.is_some() && current.is_some() && actual != *started_at {
                            return Err(Failure::Changed);
                        }
                        let established = started_at.or(actual);
                        let proof =
                            established.map(|at| slot.report.child_usage_proof(id, at, running));
                        ReportSnapshot::ChildUsage(scope, established, running, proof)
                    } else if matches!(kind, ReportKind::Child { .. }) {
                        ReportSnapshot::Child(scope, running)
                    } else {
                        ReportSnapshot::WorkBinding(scope)
                    }
                }
            })
        });
        let _ = job.reply.send(result);
    }
    async fn authenticated_job(&mut self, job: super::AuthenticatedJob) {
        #[cfg(target_os = "linux")]
        if matches!(&job.operation, Operation::DesktopStop(..)) {
            self.stop_job(job);
            return;
        }
        if matches!(&job.operation, Operation::Stop(..)) {
            self.stop_job(job);
            return;
        }
        if let Operation::App(app) = &job.operation
            && (self.clients.status() != Status::Running
                || !self.auth.verify_session(Some(&job.secret)))
        {
            let error = if self.clients.status() == Status::Running {
                Error::Unauthorized
            } else {
                Error::Closed
            };
            let result = app.reject(error);
            let _ = job.reply.send(result);
            return;
        }
        #[cfg(target_os = "linux")]
        let operation = match job.operation {
            Operation::WorktreeManagement(request, grant, broker) => {
                let result = if self.clients.status() == Status::Running
                    && self.auth.verify_normal_session(&job.secret)
                {
                    self.manage_worktree(request, job.secret, grant, broker)
                        .await
                } else {
                    Err(Error::Unauthorized)
                };
                let _ = job.reply.send(result);
                return;
            }
            Operation::WorkspaceOrganizationItems(grant) => {
                let result = if self.clients.status() == Status::Running
                    && !job.secret.is_bridge()
                    && self.auth.verify_session(Some(&job.secret))
                {
                    self.read_organization_items(job.secret, grant).await
                } else {
                    Err(Error::Unauthorized)
                };
                let _ = job.reply.send(result);
                return;
            }
            Operation::WorkspaceOrganizationItem(request, grant) => {
                let result = if self.clients.status() == Status::Running
                    && !job.secret.is_bridge()
                    && self.auth.verify_session(Some(&job.secret))
                {
                    self.organize_workspace_granted(request, job.secret, grant)
                        .await
                } else {
                    Err(Error::Unauthorized)
                };
                let _ = job.reply.send(result);
                return;
            }
            Operation::WorkspaceOrganization(request) => {
                let result = if self.clients.status() == Status::Running
                    && !job.secret.is_bridge()
                    && self.auth.verify_session(Some(&job.secret))
                {
                    self.organize_workspace(request, job.secret).await
                } else {
                    Err(Error::Unauthorized)
                };
                let _ = job.reply.send(result);
                return;
            }
            operation => operation,
        };
        #[cfg(not(target_os = "linux"))]
        let operation = match job.operation {
            Operation::WorkspaceOrganizationItems(grant) => {
                let result = if self.clients.status() == Status::Running
                    && !job.secret.is_bridge()
                    && self.auth.verify_session(Some(&job.secret))
                {
                    self.read_organization_items(job.secret, grant).await
                } else {
                    Err(Error::Unauthorized)
                };
                let _ = job.reply.send(result);
                return;
            }
            Operation::WorkspaceOrganizationItem(request, grant) => {
                let result = if self.clients.status() == Status::Running
                    && !job.secret.is_bridge()
                    && self.auth.verify_session(Some(&job.secret))
                {
                    self.organize_workspace_granted(request, job.secret, grant)
                        .await
                } else {
                    Err(Error::Unauthorized)
                };
                let _ = job.reply.send(result);
                return;
            }
            Operation::WorkspaceOrganization(request) => {
                let result = if self.clients.status() == Status::Running
                    && !job.secret.is_bridge()
                    && self.auth.verify_session(Some(&job.secret))
                {
                    self.organize_workspace(request, job.secret).await
                } else {
                    Err(Error::Unauthorized)
                };
                let _ = job.reply.send(result);
                return;
            }
            operation => operation,
        };
        let result = if self.clients.status() == Status::Fault {
            Err(Error::Persistence)
        } else if self.auth.verify_session(Some(&job.secret)) {
            self.execute(operation).await
        } else {
            Err(Error::Unauthorized)
        };
        if matches!(result, Err(Error::ShutdownIncomplete)) {
            self.clients.fault();
        }
        let _ = job.reply.send(result);
    }
}
#[cfg(target_os = "linux")]
fn graph_tabs(document: &SessionDocument) -> impl Iterator<Item = &sodashitsu_domain::Tab> {
    document
        .snapshot()
        .workspaces
        .iter()
        .flat_map(|workspace| &workspace.tabs)
}

#[cfg(target_os = "linux")]
fn graph_node_ids(document: &SessionDocument) -> HashSet<Uuid> {
    graph_tabs(document)
        .flat_map(|tab| tab.panes.iter().map(|pane| pane.id))
        .collect()
}

#[cfg(target_os = "linux")]
fn graph_movement_error(error: graph_links::MovementError) -> Error {
    match error {
        graph_links::MovementError::Settings(error) => graph_settings_error(error),
        graph_links::MovementError::FrameOverlap => Error::FrameOverlap,
    }
}

#[cfg(target_os = "linux")]
fn check_graph_deadline(deadline: std::time::Instant) -> Result<()> {
    if std::time::Instant::now() < deadline {
        Ok(())
    } else {
        Err(Error::Unavailable)
    }
}

#[cfg(target_os = "linux")]
fn graph_settings_error(error: graph_links::Error) -> Error {
    match error {
        graph_links::Error::Conflict => Error::Conflict,
        graph_links::Error::MissingLink => Error::NotFound,
        graph_links::Error::Invalid | graph_links::Error::Limit => Error::InvalidInput,
        graph_links::Error::Entropy => Error::Internal,
    }
}

fn now() -> Result<u64> {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|_| Error::Internal)?
        .as_millis()
        .try_into()
        .map_err(|_| Error::Internal)
}
async fn wait_for_graph_sample(deadline: Option<tokio::time::Instant>) {
    match deadline {
        Some(deadline) => tokio::time::sleep_until(deadline).await,
        None => std::future::pending().await,
    }
}

pub(super) async fn run(
    mut state: State,
    mut receive: mpsc::Receiver<Job>,
    mut live: mpsc::Receiver<AuthenticatedJob>,
) -> Result<()> {
    let mut status = state.clients.subscribe();
    #[cfg(target_os = "linux")]
    if state.clients.status() == Status::Running {
        // The regular terminal service remains available if this document is unreadable.
        let files = state.files.clone();
        if let Ok(Some(document)) = state.graph_io(&mut live, files.load_graph_links()).await {
            state.publish_graph_links(Some(document));
        }
    }
    while state.clients.status() == Status::Running {
        #[cfg(target_os = "linux")]
        let display_deadline =
            if !state.display_interests.is_empty() || state.display_pending.is_some() {
                Some(state.display_due.unwrap_or_else(tokio::time::Instant::now))
            } else {
                None
            };
        #[cfg(not(target_os = "linux"))]
        let display_deadline = None;
        #[cfg(target_os = "linux")]
        let completion_deadline = state.completion_deadline();
        #[cfg(target_os = "linux")]
        let auto_deadline = state.auto_deadline();
        #[cfg(target_os = "linux")]
        let quota_deadline = state
            .slots
            .values()
            .filter_map(|slot| slot.pending_quota.as_ref().map(|p| p.next))
            .min();
        #[cfg(not(target_os = "linux"))]
        let quota_deadline: Option<tokio::time::Instant> = None;
        #[cfg(not(target_os = "linux"))]
        let completion_deadline: Option<tokio::time::Instant> = None;
        #[cfg(not(target_os = "linux"))]
        let auto_deadline: Option<tokio::time::Instant> = None;
        #[cfg(target_os = "linux")]
        let display_result = async {
            match &mut state.display_pending {
                Some(pending) => {
                    let _ = (&mut pending.receive).await;
                }
                None => std::future::pending().await,
            }
        };
        #[cfg(not(target_os = "linux"))]
        let display_result = std::future::pending::<()>();
        #[cfg(target_os = "linux")]
        let graph_deadline = if state.graph_flight.is_none() {
            state.graph_sampling.deadline(tokio::time::Instant::now())
        } else {
            None
        };
        #[cfg(not(target_os = "linux"))]
        let graph_deadline = None;
        #[cfg(target_os = "linux")]
        let delivery_deadline = state
            .graph_delivery
            .deadline()
            .into_iter()
            .chain(
                state
                    .graph_delivery
                    .supervision_deadline(std::time::Instant::now()),
            )
            .min();
        #[cfg(not(target_os = "linux"))]
        let delivery_deadline = None;
        #[cfg(target_os = "linux")]
        let graph_result = state.graph_sampling.completed();
        #[cfg(not(target_os = "linux"))]
        let graph_result = std::future::pending::<()>();
        #[cfg(target_os = "linux")]
        let flight = graph_jobs::completed(&mut state.graph_flight);
        #[cfg(not(target_os = "linux"))]
        let flight = std::future::pending::<()>();
        #[cfg(target_os = "linux")]
        let has_popup_connections = !state.popup_connections.is_empty();
        #[cfg(not(target_os = "linux"))]
        let has_popup_connections = false;
        #[cfg(target_os = "linux")]
        let popup_connection = state.popup_connections.join_next();
        #[cfg(not(target_os = "linux"))]
        let popup_connection = std::future::pending::<()>();
        #[cfg(target_os = "linux")]
        let has_popup_exits = !state.popup_exits.is_empty();
        #[cfg(not(target_os = "linux"))]
        let has_popup_exits = false;
        #[cfg(target_os = "linux")]
        let popup_exit = state.popup_exits.join_next();
        #[cfg(not(target_os = "linux"))]
        let popup_exit = std::future::pending::<()>();
        #[cfg(target_os = "linux")]
        let has_command_exits = !state.command_exits.is_empty();
        #[cfg(not(target_os = "linux"))]
        let has_command_exits = false;
        #[cfg(target_os = "linux")]
        let command_exit = state.command_exits.join_next();
        #[cfg(not(target_os = "linux"))]
        let command_exit = std::future::pending::<()>();
        #[cfg(target_os = "linux")]
        let has_completion_flights = !state.completion_flights.is_empty();
        #[cfg(not(target_os = "linux"))]
        let has_completion_flights = false;
        #[cfg(target_os = "linux")]
        let completion_result = state.completion_flights.join_next();
        #[cfg(not(target_os = "linux"))]
        let completion_result = std::future::pending::<()>();
        #[cfg(target_os = "linux")]
        let has_graph_remote_tasks = !state.graph_remote_tasks.is_empty();
        #[cfg(not(target_os = "linux"))]
        let has_graph_remote_tasks = false;
        #[cfg(target_os = "linux")]
        let graph_remote_task = state.graph_remote_tasks.join_next();
        #[cfg(not(target_os = "linux"))]
        let graph_remote_task = std::future::pending::<()>();
        tokio::select! {
            biased;
            _ = status.changed() => {}
            result = graph_remote_task, if has_graph_remote_tasks => { let _ = result; }
            _ = display_result => {
                #[cfg(target_os = "linux")]
                {
                    if let Some(pending) = state.display_pending.as_ref().filter(|pending| {
                        pending.scope.upgrade().is_some() && pending.grant.check().is_ok() && pending.target.check().is_ok()
                    }) {
                        let request = pending.target.request();
                        if let Some(slot) = state.slots.get_mut(&request.pane_id()).filter(|slot| slot.active_run(request.run_id())) { slot.poll_resume(); }
                    }
                    state.display_pending = None;
                }
            }
            _ = wait_for_graph_sample(display_deadline), if display_deadline.is_some() => {
                #[cfg(target_os = "linux")]
                { state.display_sample(); }
            }
            result = state.stops.join_next(), if !state.stops.is_empty() => {
                if matches!(result, Some(Err(_))) {
                    state.clients.fault();
                }
            }
            result = state.pane_exits.join_next(), if !state.pane_exits.is_empty() => {
                match result {
                    Some(Ok((pane, run))) => state.pane_exited(pane, run).await,
                    Some(Err(_)) => state.clients.fault(),
                    None => {}
                }
            }
            result = popup_connection, if has_popup_connections => {
                #[cfg(target_os = "linux")]
                match result { Some(Ok(connection)) => { if state.popup_owner_left(connection).await.is_err() { state.clients.fault(); } }, Some(Err(_)) => state.clients.fault(), None => {} }
                #[cfg(not(target_os = "linux"))]
                let _ = result;
            }
            result = popup_exit, if has_popup_exits => {
                #[cfg(target_os = "linux")]
                match result { Some(Ok((connection,launch,pane,run))) => { if state.popup_exited(connection,launch,pane,run).await.is_err() { state.clients.fault(); } }, Some(Err(_)) => state.clients.fault(), None => {} }
                #[cfg(not(target_os = "linux"))]
                let _ = result;
            }
            result = command_exit, if has_command_exits => {
                #[cfg(target_os = "linux")]
                match result { Some(Ok((pane,run))) => state.command_exited(pane,run).await, Some(Err(_)) => state.clients.fault(), None => {} }
                #[cfg(not(target_os = "linux"))]
                let _ = result;
            }
            result = completion_result, if has_completion_flights => {
                #[cfg(target_os = "linux")]
                match result {
                    Some(Ok((pane, scope, observed, workspace))) => state.completion_settled(pane, scope, observed, workspace),
                    Some(Err(_)) => state.clients.fault(),
                    None => {},
                }
                #[cfg(not(target_os = "linux"))]
                let _ = result;
            }
            result = graph_result => {
                #[cfg(target_os = "linux")]
                state.graph_observed(result);
                #[cfg(not(target_os = "linux"))]
                let _ = result;
            }
            progress = flight => {
                #[cfg(target_os = "linux")]
                state.progress_graph_delivery(progress, &mut live).await;
                #[cfg(not(target_os = "linux"))]
                let _ = progress;
            }
            _ = wait_for_graph_sample(delivery_deadline), if delivery_deadline.is_some() => {
                #[cfg(target_os = "linux")]
                {
                    state.graph_delivery.advance(std::time::Instant::now());
                    state.kick_graph_delivery();
                }
            }
            _ = wait_for_graph_sample(graph_deadline), if graph_deadline.is_some() => {
                #[cfg(target_os = "linux")]
                state.graph_sample();
            }
            _ = wait_for_graph_sample(quota_deadline), if quota_deadline.is_some() => {
                #[cfg(target_os = "linux")]
                {
                    for slot in state.slots.values_mut() {
                        slot.quota_tick(tokio::time::Instant::now());
                    }
                }
            }
            _ = wait_for_graph_sample(completion_deadline), if completion_deadline.is_some() => {
                #[cfg(target_os = "linux")]
                state.completion_tick();
            }
            _ = wait_for_graph_sample(auto_deadline), if auto_deadline.is_some() => {
                #[cfg(target_os = "linux")]
                state.auto_tick();
            }
            job = receive.recv() => {
                let Some(job) = job else { break; };
                state.job(job, &mut live).await;
            }
            Some(job) = live.recv() => state.authenticated_job(job).await,
        }
    }
    // Revoke staged/active recipient entry points before closing the Hub queue
    // or joining any worker; a worker observing Stopping plus a closed queue
    // may treat the missing cleanup ACK as a synchronously retired map entry.
    #[cfg(target_os = "linux")]
    {
        state.graph_delivery.stop_remote_approvals();
        state.remote_approval_recipients.shutdown();
        if let Some(flight) = state.graph_flight.take() {
            flight.revoke_for_shutdown();
            // Own the pending result until it resolves. Dropping the completed
            // progress then releases any queued worker handle; a local tracked
            // input continues to its own receipt before this task finishes.
            state.graph_remote_tasks.spawn(async move {
                let mut flight = Some(flight);
                let _ = graph_jobs::completed(&mut flight).await;
            });
        }
        if let Some((_, gate)) = state.pending_local_approval.take() {
            gate.close();
        }
    }
    receive.close();
    live.close();
    while let Some(job) = receive.recv().await {
        state.job(job, &mut live).await;
    }
    while let Some(job) = live.recv().await {
        state.authenticated_job(job).await;
    }
    #[cfg(target_os = "linux")]
    {
        state.graph_remote_peers.clear();
        while state.graph_remote_tasks.join_next().await.is_some() {}
    }
    for slot in state.slots.values() {
        if let Some(handle) = &slot.handle {
            handle.stop();
        }
    }
    let mut complete = true;
    #[cfg(target_os = "linux")]
    if state.popup_shutdown().await.is_err() {
        complete = false;
    }
    for slot in state.slots.values_mut() {
        if slot.retire().await.is_err() {
            complete = false;
        }
    }
    while let Some(result) = state.stops.join_next().await {
        if result.is_err() {
            complete = false;
        }
    }
    state.guard.complete = complete;
    if complete {
        Ok(())
    } else {
        Err(Error::ShutdownIncomplete)
    }
}

#[cfg(all(test, target_os = "linux"))]
#[path = "app_tests.rs"]
mod app_tests;

#[cfg(target_os = "linux")]
#[path = "desktop_conversation.rs"]
pub(super) mod desktop_conversation;
#[cfg(target_os = "linux")]
#[path = "operator_jobs.rs"]
pub(super) mod operator_jobs;

#[cfg(target_os = "linux")]
#[path = "agent_keys.rs"]
pub(super) mod agent_keys;
#[cfg(target_os = "linux")]
#[path = "graph_jobs.rs"]
pub(super) mod graph_jobs;

#[path = "task_jobs.rs"]
mod task_jobs;

#[path = "agent_jobs.rs"]
mod agent_jobs;

#[path = "stop_jobs.rs"]
mod stop_jobs;

#[cfg(target_os = "linux")]
#[path = "prompt_input.rs"]
pub(super) mod prompt_input;

#[cfg(target_os = "linux")]
fn check_invocation_capability(
    expected: &Capability,
    supplied: &Capability,
) -> std::result::Result<(), Failure> {
    use subtle::ConstantTimeEq;

    if !bool::from(expected.bytes().ct_eq(supplied.bytes())) {
        return Err(Failure::Unauthorized);
    }
    Ok(())
}

#[cfg(all(test, target_os = "linux"))]
mod revision_state_tests;
