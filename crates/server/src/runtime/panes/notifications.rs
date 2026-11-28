//! The pane Hub attests to a live notification before its decision is stored.
use super::{BindingScope, ConnectionGrant, Hub, Job, Source, owner::BindingRun};
use crate::{
    auth::Secret,
    runtime::{Error, agents, bridge::realm::WeakActor, lifecycle::RunSendGate},
};
use sodashitsu_agent_observation::Request;
use sodashitsu_protocol::notifications::{Kind, Notice, Target, live::LiveNotice};
use std::{
    collections::HashMap,
    sync::{
        Arc, Mutex, Weak,
        atomic::{AtomicBool, Ordering},
    },
    time::Instant,
};
use tokio::sync::{oneshot, watch};
use uuid::Uuid;

pub(in crate::runtime) struct CompletionScope {
    pub(super) due: Instant,
    pub(super) occurred_at: u64,
    pub(super) deadline: Instant,
    pub(super) started: AtomicBool,
    settled: AtomicBool,
    retired: AtomicBool,
    retirement_changes: Mutex<Option<WorkspaceChanges>>,
    gate: RunSendGate,
    run: BindingRun,
    manual_input: u64,
    probe: sodashitsu_pty::ObservationProbe,
    origin: Arc<crate::runtime::pane_invocation::ReportOrigin>,
    ready: Mutex<Option<sodashitsu_pty::ProcessImage>>,
}

struct FocusGuard<A, B>(A, B);
impl<A, B> Drop for FocusGuard<A, B> {
    fn drop(&mut self) {}
}

impl CompletionScope {
    pub(in crate::runtime) fn deadline(&self) -> Instant {
        self.deadline
    }
    pub(super) fn is_ready(&self) -> bool {
        self.settled.load(Ordering::Acquire)
    }
    pub(super) fn settle(&self, verified: Instant) -> bool {
        self.with_current(|| {
            if Instant::now()
                .checked_duration_since(verified)
                .is_none_or(|age| age >= sodashitsu_pty::INPUT_PROOF_FRESHNESS)
            {
                return false;
            }
            if !self.ready.lock().is_ok_and(|ready| ready.is_some()) {
                return false;
            }
            self.settled.store(true, Ordering::Release);
            true
        })
        .unwrap_or(false)
    }
    pub(super) fn image_for_confirmation(&self) -> Option<sodashitsu_pty::ProcessImage> {
        self.with_current(|| self.ready.lock().ok()?.clone())
            .flatten()
    }
    pub(super) fn new(
        run: BindingRun,
        probe: sodashitsu_pty::ObservationProbe,
        origin: Arc<crate::runtime::pane_invocation::ReportOrigin>,
        occurred_at: u64,
    ) -> Arc<Self> {
        let now = Instant::now();
        let manual_input = run.manual_input_generation();
        Arc::new(Self {
            due: now + std::time::Duration::from_millis(450),
            occurred_at,
            deadline: now + std::time::Duration::from_millis(1500),
            started: AtomicBool::new(false),
            settled: AtomicBool::new(false),
            retired: AtomicBool::new(false),
            retirement_changes: Mutex::new(None),
            gate: RunSendGate::default(),
            run,
            manual_input,
            probe,
            origin,
            ready: Mutex::new(None),
        })
    }
    fn attach_changes(&self, changes: WorkspaceChanges) {
        if let Ok(mut current) = self.retirement_changes.lock() {
            *current = Some(changes);
        }
    }

    fn retire(&self) {
        if !self.retired.swap(true, Ordering::AcqRel)
            && let Ok(changes) = self.retirement_changes.lock()
            && let Some(changes) = changes.as_ref()
        {
            changes.advance();
        }
    }

    pub(super) fn cancel(&self) {
        self.gate.close();
    }
    pub(in crate::runtime) fn with_current<T>(&self, f: impl FnOnce() -> T) -> Option<T> {
        let _run = self.run.lock_current()?;
        let _gate = self.gate.lock_open()?;
        self.run
            .with_manual_input_generation(self.manual_input, || {
                (Instant::now() < self.deadline && self.origin.is_foreground(&self.probe)).then(f)
            })
            .flatten()
    }
    /// The caller holds the run and notice gates until the focus commit completes.
    pub(in crate::runtime) fn lock_focus(&self, verified: Instant) -> Option<impl Drop + '_> {
        let gate = self.gate.lock_open()?;
        let manual = self.run.lock_manual_input_generation(self.manual_input)?;
        let fresh = Instant::now().checked_duration_since(verified)?
            < sodashitsu_pty::INPUT_PROOF_FRESHNESS;
        (fresh && self.origin.foreground_status(&self.probe).ok() == Some(true))
            .then_some(FocusGuard(gate, manual))
    }

    /// The caller holds the run gate; manual input and publication are ordered.
    pub(super) fn image(&self) -> Option<sodashitsu_pty::ProcessImage> {
        self.ready.lock().ok()?.clone()
    }

    pub(in crate::runtime) fn publish_verified<T>(
        &self,
        verified: Instant,
        effect: impl FnOnce() -> T,
    ) -> agents::Result<T> {
        self.publish(|| {
            if Instant::now()
                .checked_duration_since(verified)
                .is_none_or(|age| age >= sodashitsu_pty::INPUT_PROOF_FRESHNESS)
            {
                Err(agents::Failure::Cancelled)
            } else {
                Ok(effect())
            }
        })?
    }

    pub(in crate::runtime) fn publish<T>(&self, effect: impl FnOnce() -> T) -> agents::Result<T> {
        let _gate = self.gate.lock_open().ok_or(agents::Failure::Changed)?;
        if self.retired.load(Ordering::Acquire) {
            return Err(agents::Failure::Changed);
        }
        let result = self
            .run
            .with_manual_input_generation(self.manual_input, || {
                match self.origin.foreground_status(&self.probe) {
                    Ok(true) => Ok(effect()),
                    Ok(false) => Err(agents::Failure::Changed),
                    Err(_) => Err(agents::Failure::Cancelled),
                }
            })
            .unwrap_or(Err(agents::Failure::Changed));
        if matches!(result, Err(agents::Failure::Changed)) {
            self.retire();
        }
        result
    }

    pub(in crate::runtime) fn accept_image(&self, image: sodashitsu_pty::ProcessImage) -> bool {
        if !self.origin.matches_image(&image)
            || !self.origin.is_foreground(&self.probe)
            || Instant::now() >= self.deadline
        {
            return false;
        }
        self.ready
            .lock()
            .map(|mut ready| {
                *ready = Some(image);
            })
            .is_ok()
    }
}

// One accepted turn per physical pane run. The proof is retained for the
// one-shot PTY confirmation; report acceptance itself never depends on it.
pub(super) struct CompletionCandidate<P> {
    session: sodashitsu_protocol::agent_report::SessionId,
    turn: sodashitsu_protocol::agent_report::TurnId,
    proof: P,
    pub(super) stopped: bool,
}

impl<P> CompletionCandidate<P> {
    pub(super) fn proof(&self) -> &P {
        &self.proof
    }
    pub(super) fn accepted(
        slot: &mut Option<Self>,
        session: &sodashitsu_protocol::agent_report::SessionId,
        turn: &sodashitsu_protocol::agent_report::TurnId,
        activity: sodashitsu_protocol::agent_report::CodexTurnActivity,
        proof: Option<P>,
        same_process: impl Fn(&P, &P) -> bool,
    ) {
        use sodashitsu_protocol::agent_report::CodexTurnActivity;
        match activity {
            CodexTurnActivity::Submitted => {
                *slot = proof.map(|proof| Self {
                    session: session.clone(),
                    turn: turn.clone(),
                    proof,
                    stopped: false,
                });
            }
            CodexTurnActivity::Stopped => {
                if let Some(candidate) = slot.as_mut()
                    && candidate.session == *session
                    && candidate.turn == *turn
                    && proof
                        .as_ref()
                        .is_some_and(|proof| same_process(&candidate.proof, proof))
                {
                    candidate.stopped = true;
                } else {
                    *slot = None;
                }
            }
            CodexTurnActivity::Continued => {
                if slot.as_ref().is_some_and(|candidate| {
                    candidate.session == *session && candidate.turn == *turn
                }) {
                    *slot = None;
                }
            }
        }
    }
}

#[cfg(test)]
mod completion_candidate_tests {
    use super::CompletionCandidate;
    use sodashitsu_protocol::agent_report::{CodexTurnActivity as Activity, SessionId, TurnId};

    #[test]
    fn accepted_turn_requires_matching_proof_and_continuation_cancels_without_proof() {
        let session = SessionId::parse("session").unwrap();
        let turn = TurnId::parse("turn").unwrap();
        let other = TurnId::parse("other").unwrap();
        let mut candidate = None;
        let apply =
            |slot: &mut Option<CompletionCandidate<u32>>, turn: &TurnId, activity, proof| {
                CompletionCandidate::accepted(slot, &session, turn, activity, proof, |a, b| a == b)
            };
        apply(&mut candidate, &turn, Activity::Submitted, None);
        apply(&mut candidate, &turn, Activity::Stopped, Some(1));
        assert!(candidate.is_none());
        apply(&mut candidate, &turn, Activity::Submitted, Some(1));
        apply(&mut candidate, &turn, Activity::Stopped, Some(2));
        assert!(candidate.is_none());
        apply(&mut candidate, &turn, Activity::Submitted, Some(1));
        apply(&mut candidate, &other, Activity::Continued, None);
        assert!(candidate.is_some());
        apply(&mut candidate, &turn, Activity::Stopped, Some(1));
        assert!(candidate.as_ref().unwrap().stopped);
        apply(&mut candidate, &turn, Activity::Continued, None);
        assert!(candidate.is_none());
    }
}

const _: () =
    assert!(sodashitsu_protocol::notifications::live::MAX_NOTICES == sodashitsu_domain::MAX_PANES);

#[derive(Clone)]
pub(super) struct WaitingNotice(Arc<Waiting>);

struct Waiting {
    notice: Notice,
    live: Arc<RunSendGate>,
    retired: AtomicBool,
    proof: Option<Arc<CompletionScope>>,
    changes: WorkspaceChanges,
    summary_actor: Mutex<Option<(Uuid, Uuid)>>,
}

impl WaitingNotice {
    fn new(changes: WorkspaceChanges) -> Option<Self> {
        Some(Self(Arc::new(Waiting {
            notice: Notice {
                notice_id: sodashitsu_domain::new_id().ok()?,
                kind: Kind::Waiting,
                occurred_at: agents::now().ok().filter(|at| *at <= (1u64 << 53) - 1),
            },
            live: Arc::default(),
            retired: AtomicBool::new(false),
            proof: None,
            changes,
            summary_actor: Mutex::new(None),
        })))
    }

    fn completed(changes: WorkspaceChanges, proof: Arc<CompletionScope>, at: u64) -> Option<Self> {
        Some(Self(Arc::new(Waiting {
            notice: Notice {
                notice_id: sodashitsu_domain::new_id().ok()?,
                kind: Kind::Completed,
                occurred_at: Some(at),
            },
            live: Arc::default(),
            retired: AtomicBool::new(false),
            proof: Some(proof),
            changes,
            summary_actor: Mutex::new(None),
        })))
    }

    pub(super) fn proof(&self) -> Option<Arc<CompletionScope>> {
        self.0.proof.clone()
    }

    pub(super) fn current(&self) -> Option<Notice> {
        if self
            .0
            .proof
            .as_ref()
            .is_some_and(|proof| proof.retired.load(Ordering::Acquire))
        {
            return None;
        }
        self.0.live.while_open(|| self.0.notice)
    }

    pub(super) fn live_gate(&self) -> Arc<RunSendGate> {
        self.0.live.clone()
    }

    pub(super) fn retire(&self) {
        if !self.0.retired.swap(true, Ordering::AcqRel) {
            self.0.live.close();
            self.0.changes.advance();
        }
    }
}

#[derive(Clone, Default)]
pub(super) struct NoticeChanges(Arc<Mutex<HashMap<Uuid, Weak<watch::Sender<Arc<RunSendGate>>>>>>);

impl NoticeChanges {
    pub(super) fn workspace(&self, id: Uuid) -> WorkspaceChanges {
        let mut workspaces = self.0.lock().unwrap_or_else(|error| error.into_inner());
        if let Some(scope) = workspaces.get(&id).and_then(Weak::upgrade) {
            return WorkspaceChanges(scope);
        }
        workspaces.retain(|_, scope| scope.strong_count() != 0);
        let scope = Arc::new(watch::channel(Arc::default()).0);
        workspaces.insert(id, Arc::downgrade(&scope));
        WorkspaceChanges(scope)
    }
}

#[derive(Clone)]
pub(in crate::runtime) struct WorkspaceChanges(Arc<watch::Sender<Arc<RunSendGate>>>);

impl WorkspaceChanges {
    pub(in crate::runtime) fn subscribe(&self) -> watch::Receiver<Arc<RunSendGate>> {
        self.0.subscribe()
    }

    pub(super) fn current(&self) -> Arc<RunSendGate> {
        self.0.borrow().clone()
    }

    fn advance(&self) {
        self.0.send_modify(|generation| {
            generation.close();
            *generation = Arc::default();
        });
    }
}

pub(super) struct NoticeState {
    waiting: Option<WaitingNotice>,
    empty: Option<Arc<RunSendGate>>,
    remote_empty: Option<Arc<RunSendGate>>,
    changes: WorkspaceChanges,
}

impl NoticeState {
    pub(super) fn new(changes: WorkspaceChanges) -> Self {
        Self {
            waiting: None,
            empty: None,
            remote_empty: None,
            changes,
        }
    }

    pub(super) fn begin_waiting(&mut self) {
        if self
            .waiting
            .as_ref()
            .and_then(WaitingNotice::current)
            .is_some()
        {
            return;
        }
        self.retire_waiting();
        if let Some(waiting) = WaitingNotice::new(self.changes.clone()) {
            if let Some(empty) = self.remote_empty.take() {
                empty.close();
            }
            if let Some(empty) = self.empty.take() {
                empty.close();
            }
            self.waiting = Some(waiting);
            self.changes.advance();
        }
    }

    pub(super) fn begin_completed(&mut self, proof: Arc<CompletionScope>, at: u64) {
        self.retire_waiting();
        proof.attach_changes(self.changes.clone());
        if let Some(notice) = WaitingNotice::completed(self.changes.clone(), proof, at) {
            if let Some(empty) = self.empty.take() {
                empty.close();
            }
            self.waiting = Some(notice);
            self.changes.advance();
        }
    }

    pub(super) fn retire_completed(&mut self) {
        if self
            .waiting
            .as_ref()
            .is_some_and(|notice| notice.0.proof.is_some())
        {
            self.retire_waiting();
        }
    }

    pub(super) fn retire_waiting(&mut self) {
        if let Some(waiting) = self.waiting.take() {
            waiting.retire();
        }
    }

    pub(super) fn waiting(&self) -> Option<WaitingNotice> {
        self.waiting.clone()
    }

    pub(super) fn observe_waiting_projection(&mut self) -> (Option<Notice>, Weak<RunSendGate>) {
        if let Some(waiting) = &self.waiting
            && waiting.0.proof.is_none()
            && let Some(notice) = waiting.current()
        {
            return (Some(notice), Arc::downgrade(&waiting.0.live));
        }
        (
            None,
            Arc::downgrade(self.remote_empty.get_or_insert_with(Arc::default)),
        )
    }

    pub(super) fn observe(&mut self) -> (Option<Notice>, Weak<RunSendGate>) {
        if let Some(waiting) = &self.waiting
            && let Some(notice) = waiting.current()
        {
            return (Some(notice), Arc::downgrade(&waiting.0.live));
        }
        (
            None,
            Arc::downgrade(self.empty.get_or_insert_with(Arc::default)),
        )
    }
}

pub(in crate::runtime) struct ObservedNotice {
    pub notice: Option<Notice>,
    pub generation: Weak<RunSendGate>,
    pub completion: Option<Arc<CompletionScope>>,
    pub(super) owner: Option<WaitingNotice>,
    pub verified_at: Option<Instant>,
    pub admission: Arc<RunSendGate>,
    pub scope: BindingScope,
    pub connection: ConnectionGrant,
    pub actor: Option<WeakActor>,
    pub deadline: Instant,
}

#[derive(Clone, Debug, Hash, PartialEq, Eq)]
pub(in crate::runtime) struct NoticeSummaryKey {
    pub workspace_id: Uuid,
    pub pane_id: Uuid,
    pub run_id: Uuid,
    pub notice_id: Uuid,
    pub workspace_epoch: u64,
    pub report_revision: Uuid,
    pub agent_id: Uuid,
    pub settings_revision: Option<Uuid>,
}

/// Job ownership deliberately contains neither a socket grant nor its session.
#[derive(Clone)]
pub(in crate::runtime) struct NoticeSummaryAuthority {
    key: NoticeSummaryKey,
    notice: Notice,
    scope: Arc<BindingScope>,
    generation: Weak<RunSendGate>,
    completion: Option<Arc<CompletionScope>>,
    actor: super::PinnedActor,
    broker: Arc<crate::runtime::notifications::Broker>,
    settings: crate::runtime::agent_summary::settings::SummarySettingsStore,
}

impl NoticeSummaryAuthority {
    pub(in crate::runtime) async fn new(
        observed: &ObservedNotice,
        target: Target,
        agent_id: Uuid,
        kind: sodashitsu_agent_observation::Kind,
        broker: Arc<crate::runtime::notifications::Broker>,
        settings: crate::runtime::agent_summary::settings::SummarySettingsStore,
        settings_revision: Option<Uuid>,
        context: &crate::runtime::agents::Context,
    ) -> agents::Result<(Self, Instant)> {
        let notice = observed.notice.ok_or(agents::Failure::Changed)?;
        match observed.scope.check_report()? {
            sodashitsu_protocol::agent_report::State::Reported {
                engine: sodashitsu_protocol::agent_report::ReportedEngine::Core(engine),
                ..
            } if sodashitsu_agent_observation::Kind::from(*engine) == kind => {}
            _ => return Err(agents::Failure::Changed),
        }
        let (actor, _) = observed
            .scope
            .notice_actor(agent_id, kind)
            .await
            .ok_or(agents::Failure::Changed)?;
        if !observed.scope.matches_reported_actor(&actor) {
            return Err(agents::Failure::Changed);
        }
        let verified = context
            .confirm_image(actor.image.clone(), observed.deadline)
            .await
            .ok_or(agents::Failure::Changed)?;
        if Instant::now()
            .checked_duration_since(verified)
            .is_none_or(|age| age >= sodashitsu_pty::INPUT_PROOF_FRESHNESS)
        {
            return Err(agents::Failure::Cancelled);
        }
        let owner = observed.owner.as_ref().ok_or(agents::Failure::Changed)?;
        let revision = observed.scope.report_revision();
        let key = NoticeSummaryKey {
            workspace_id: target.workspace_id,
            pane_id: target.pane_id,
            run_id: target.run_id,
            notice_id: notice.notice_id,
            workspace_epoch: observed.scope.workspace_epoch(),
            report_revision: revision,
            agent_id,
            settings_revision,
        };
        let mut value = Self {
            key,
            notice,
            scope: Arc::new(observed.scope.detach_notice_job()),
            generation: observed.generation.clone(),
            completion: observed.completion.clone(),
            actor,
            broker,
            settings,
        };
        // T4 must use this notice-bound UUID and freshly verify the same image
        // before admitting any real input; tracker IDs alone expire.
        let stable_id = value.publish_request(observed, verified, || {
            let mut pin = owner
                .0
                .summary_actor
                .lock()
                .map_err(|_| agents::Failure::Internal)?;
            match *pin {
                Some((id, old_revision)) if old_revision == revision => Ok(id),
                Some(_) => Err(agents::Failure::Changed),
                None => {
                    *pin = Some((agent_id, revision));
                    Ok(agent_id)
                }
            }
        })??;
        value.key.agent_id = stable_id;
        Ok((value, verified))
    }
    pub(in crate::runtime) fn image(&self) -> sodashitsu_pty::ProcessImage {
        self.actor.image.clone()
    }
    pub(in crate::runtime) fn publish_verified<T>(
        &self,
        verified: Instant,
        effect: impl FnOnce() -> T,
    ) -> agents::Result<T> {
        self.publish(|| {
            if Instant::now()
                .checked_duration_since(verified)
                .is_none_or(|age| age >= sodashitsu_pty::INPUT_PROOF_FRESHNESS)
            {
                return Err(agents::Failure::Cancelled);
            }
            Ok(effect())
        })?
    }
    pub(in crate::runtime) fn publish_request<T>(
        &self,
        observed: &ObservedNotice,
        physical_at: Instant,
        effect: impl FnOnce() -> T,
    ) -> agents::Result<T> {
        if observed.notice != Some(self.notice)
            || observed.scope.report_revision() != self.key.report_revision
            || observed.scope.workspace_epoch() != self.key.workspace_epoch
            || !Weak::ptr_eq(&observed.generation, &self.generation)
            || match (&observed.completion, &self.completion) {
                (Some(a), Some(b)) => !Arc::ptr_eq(a, b),
                (None, None) => false,
                _ => true,
            }
        {
            return Err(agents::Failure::Changed);
        }
        self.scope
            .publish_report(&observed.connection, observed.actor.as_ref(), || {
                self.publish_inner(|| {
                    if Instant::now() >= observed.deadline
                        || Instant::now()
                            .checked_duration_since(physical_at)
                            .is_none_or(|age| age >= sodashitsu_pty::INPUT_PROOF_FRESHNESS)
                        || observed.completion.is_some()
                            && observed.verified_at.is_none_or(|at| {
                                Instant::now()
                                    .checked_duration_since(at)
                                    .is_none_or(|age| age >= sodashitsu_pty::INPUT_PROOF_FRESHNESS)
                            })
                    {
                        return Err(agents::Failure::Cancelled);
                    }
                    Ok(effect())
                })?
            })
    }
    pub(in crate::runtime) fn key(&self) -> &NoticeSummaryKey {
        &self.key
    }
    pub(in crate::runtime) fn scope(&self) -> &Arc<BindingScope> {
        &self.scope
    }
    pub(in crate::runtime) fn notice(&self) -> Notice {
        self.notice
    }
    pub(in crate::runtime) fn agent_id(&self) -> Uuid {
        self.key.agent_id
    }

    pub(in crate::runtime) fn publish<T>(&self, effect: impl FnOnce() -> T) -> agents::Result<T> {
        self.scope.publish_notice_job(|| self.publish_inner(effect))
    }
    fn publish_inner<T>(&self, effect: impl FnOnce() -> T) -> agents::Result<T> {
        let generation = self.generation.upgrade().ok_or(agents::Failure::Changed)?;
        generation
            .while_open(|| {
                if !self.scope.matches_reported_actor(&self.actor) {
                    return Err(agents::Failure::Changed);
                }
                let live = LiveNotice {
                    target: Target {
                        workspace_id: self.key.workspace_id,
                        pane_id: self.key.pane_id,
                        run_id: self.key.run_id,
                    },
                    notice: self.notice,
                };
                let send = || {
                    self.broker.publish_open(live, || {
                        self.settings
                            .publish_revision(self.key.settings_revision, effect)
                            .map_err(agents::runtime)
                    })?
                };
                match &self.completion {
                    Some(proof) => proof.publish(send)?,
                    None => send(),
                }
            })
            .ok_or(agents::Failure::Changed)?
    }

    pub(in crate::runtime) async fn ended(&self) {
        let generation = self.generation.upgrade();
        let mut decisions = self.broker.subscribe();
        tokio::select! {
            _ = self.scope.report_ended() => {},
            _ = self.scope.notice_workspace_ended() => {},
            _ = async { if let Some(gate) = generation { gate.ended().await } } => {},
            _ = async { if let Some(revision) = self.key.settings_revision { self.settings.revision_ended(revision).await } else { std::future::pending::<()>().await } } => {},
            _ = async { loop { if self.publish(|| ()).is_err() { break; } if decisions.changed().await.is_err() { break; } } } => {},
        }
    }
}

impl ObservedNotice {
    pub(in crate::runtime) fn publish<T>(&self, effect: impl FnOnce() -> T) -> agents::Result<T> {
        let generation = self.generation.upgrade().ok_or(agents::Failure::Changed)?;
        self.scope
            .publish_run(&self.connection, self.actor.as_ref(), || {
                let _admission = self
                    .admission
                    .lock_open()
                    .ok_or(agents::Failure::Cancelled)?;
                if Instant::now() >= self.deadline {
                    return Err(agents::Failure::Cancelled);
                }
                generation
                    .while_open(|| match &self.completion {
                        Some(proof) => proof.publish_verified(
                            self.verified_at.ok_or(agents::Failure::Cancelled)?,
                            effect,
                        ),
                        None => Ok(effect()),
                    })
                    .ok_or(agents::Failure::Changed)?
            })
    }
}

pub(in crate::runtime) struct NotificationRequest {
    pub target: Target,
    pub connection: ConnectionGrant,
    pub session: Secret,
    pub actor: Option<WeakActor>,
    pub expected: Option<Uuid>,
    pub deadline: Instant,
    pub admission: Arc<RunSendGate>,
}

pub(super) struct Lookup {
    pub(super) target: Target,
    pub(super) scope: BindingScope,
    pub(super) connection: ConnectionGrant,
    pub(super) actor: Option<WeakActor>,
    pub(super) expected: Option<Uuid>,
    pub(super) deadline: Instant,
    pub(super) admission: Arc<RunSendGate>,
    pub(super) reply: oneshot::Sender<agents::Result<ObservedNotice>>,
}

pub(super) struct LiveLookup {
    pub(super) workspace: Uuid,
    pub(super) require_workspace: bool,
    pub(super) connection: ConnectionGrant,
    pub(super) admission: Arc<RunSendGate>,
    pub(super) deadline: Instant,
    pub(super) reply: oneshot::Sender<agents::Result<ObservedLiveNotices>>,
}

pub(in crate::runtime) struct ObservedLiveNotices {
    pub rows: Vec<LiveNotice>,
    pub(super) runs: Vec<BindingRun>,
    pub(super) notices: Vec<WaitingNotice>,
    pub(super) document: Arc<sodashitsu_domain::SessionDocument>,
    pub(super) revision: u64,
    pub(super) changes: Arc<RunSendGate>,
    pub(super) source: Source,
    pub(super) connection: ConnectionGrant,
    pub(super) admission: Arc<RunSendGate>,
    pub(super) deadline: Instant,
}

impl ObservedLiveNotices {
    pub(in crate::runtime) fn deadline(&self) -> Instant {
        self.deadline
    }

    #[cfg(test)]
    pub(in crate::runtime) fn connection_id(&self) -> Uuid {
        self.connection.id()
    }

    pub(in crate::runtime) fn publish<T>(
        &self,
        actor: Option<&WeakActor>,
        effect: impl FnOnce() -> T,
    ) -> agents::Result<T> {
        self.source
            .with_version(&self.document, self.revision, || {
                self.connection
                    .publish_with_attachment(actor, || {
                        let _admitted = self
                            .admission
                            .lock_open()
                            .ok_or(agents::Failure::Cancelled)?;
                        let _runs = self
                            .runs
                            .iter()
                            .map(BindingRun::lock_current)
                            .collect::<Option<Vec<_>>>()
                            .ok_or(agents::Failure::Changed)?;
                        let _notices = self
                            .notices
                            .iter()
                            .map(|notice| notice.0.live.lock_open())
                            .collect::<Option<Vec<_>>>()
                            .ok_or(agents::Failure::Changed)?;
                        let _changes = self.changes.lock_open().ok_or(agents::Failure::Changed)?;
                        if Instant::now() >= self.deadline {
                            return Err(agents::Failure::Cancelled);
                        }
                        Ok(effect())
                    })
                    .map_err(agents::runtime)?
            })
            .map_err(agents::runtime)?
    }
}

impl Hub {
    pub(in crate::runtime) fn notice_changes(&self, workspace: Uuid) -> WorkspaceChanges {
        self.notice_changes.workspace(workspace)
    }

    pub(in crate::runtime) fn live_notices(
        &self,
        workspace: Uuid,
        require_workspace: bool,
        connection: ConnectionGrant,
        admission: Arc<RunSendGate>,
        deadline: Instant,
    ) -> agents::Result<oneshot::Receiver<agents::Result<ObservedLiveNotices>>> {
        if !connection.belongs_to(&self.clients) {
            return Err(agents::Failure::Unauthorized);
        }
        connection.check().map_err(agents::runtime)?;
        let (reply, receive) = oneshot::channel();
        self.send
            .try_send(Job::LiveNotices(LiveLookup {
                workspace,
                require_workspace,
                connection,
                admission,
                deadline,
                reply,
            }))
            .map_err(super::queue_error)
            .map_err(agents::runtime)?;
        Ok(receive)
    }

    pub(in crate::runtime) async fn notification(
        &self,
        request: NotificationRequest,
    ) -> agents::Result<ObservedNotice> {
        let NotificationRequest {
            target,
            connection,
            session,
            actor,
            expected,
            deadline,
            admission,
        } = request;
        let qualified = match &actor {
            Some(actor) => {
                connection.belongs_to(&self.clients)
                    && actor.owns_terminal_session(&session)
                    && actor.current()
            }
            None => connection.is_normal_for(&self.clients),
        };
        if !qualified {
            return Err(agents::Failure::Unauthorized);
        }
        if Instant::now() >= deadline {
            return Err(agents::Failure::Cancelled);
        }
        connection
            .check_session(&session)
            .map_err(agents::runtime)?;
        let location = Request::new(target.workspace_id, target.pane_id, target.run_id)
            .map_err(|_| agents::Failure::Invalid)?;
        let caller = self.agents.caller(session)?;
        let target_scope = self.agents.bind(caller, location)?;
        let scope = if actor.is_some() {
            // The bridge actor and its exact terminal session were qualified above.
            match self
                .read_report_job(target_scope, super::ReportKind::WorkBinding)
                .await?
            {
                super::ReportSnapshot::WorkBinding(scope) => scope,
                _ => return Err(agents::Failure::Internal),
            }
        } else {
            self.binding_scope(target_scope).await?
        };
        let (reply, receive) = oneshot::channel();
        self.send
            .try_send(Job::Notification(Lookup {
                target,
                scope,
                connection,
                actor,
                expected,
                deadline,
                admission,
                reply,
            }))
            .map_err(super::queue_error)
            .map_err(agents::runtime)?;
        let mut observed = receive
            .await
            .map_err(|_| agents::runtime(Error::Closed))??;
        if let Some(proof) = &observed.completion {
            let image = proof.image().ok_or(agents::Failure::Cancelled)?;
            match self.agents.completion_image_status(image, deadline).await? {
                Some(at) => observed.verified_at = Some(at),
                None => {
                    if let Some(owner) = &observed.owner {
                        owner.retire();
                    }
                    return Err(agents::Failure::Changed);
                }
            }
        }
        Ok(observed)
    }
}

#[cfg(test)]
mod waiting_occurrence_tests {
    use super::*;

    #[test]
    fn repeated_waiting_report_preserves_first_id_and_occurrence() {
        let changes = NoticeChanges::default().workspace(Uuid::from_u128(1));
        let mut state = NoticeState::new(changes);
        state.begin_waiting();
        let first = state.waiting().unwrap().current().unwrap();
        assert!(first.occurred_at.is_some());
        state.begin_waiting();
        assert_eq!(state.waiting().unwrap().current(), Some(first));
        state.retire_waiting();
        state.begin_waiting();
        assert_ne!(
            state.waiting().unwrap().current().unwrap().notice_id,
            first.notice_id
        );
    }
}
