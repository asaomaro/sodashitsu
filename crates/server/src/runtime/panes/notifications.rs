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
    pub(super) deadline: Instant,
    pub(super) started: AtomicBool,
    settled: AtomicBool,
    gate: RunSendGate,
    run: BindingRun,
    probe: sodashitsu_pty::ObservationProbe,
    origin: Arc<crate::runtime::pane_invocation::ReportOrigin>,
    ready: Mutex<Option<sodashitsu_pty::ProcessImage>>,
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
    ) -> Arc<Self> {
        let now = Instant::now();
        Arc::new(Self {
            due: now + std::time::Duration::from_millis(450),
            deadline: now + std::time::Duration::from_millis(1500),
            started: AtomicBool::new(false),
            settled: AtomicBool::new(false),
            gate: RunSendGate::default(),
            run,
            probe,
            origin,
            ready: Mutex::new(None),
        })
    }
    pub(super) fn cancel(&self) {
        self.gate.close();
    }
    pub(in crate::runtime) fn with_current<T>(&self, f: impl FnOnce() -> T) -> Option<T> {
        let _gate = self.gate.lock_open()?;
        let _run = self.run.lock_current()?;
        (Instant::now() < self.deadline && self.origin.is_foreground(&self.probe)).then(f)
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
    changes: WorkspaceChanges,
}

impl WaitingNotice {
    fn new(changes: WorkspaceChanges) -> Option<Self> {
        Some(Self(Arc::new(Waiting {
            notice: Notice {
                notice_id: sodashitsu_domain::new_id().ok()?,
                kind: Kind::Waiting,
            },
            live: Arc::default(),
            retired: AtomicBool::new(false),
            changes,
        })))
    }

    pub(super) fn current(&self) -> Option<Notice> {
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
    changes: WorkspaceChanges,
}

impl NoticeState {
    pub(super) fn new(changes: WorkspaceChanges) -> Self {
        Self {
            waiting: None,
            empty: None,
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
        if let Some(waiting) = WaitingNotice::new(self.changes.clone()) {
            if let Some(empty) = self.empty.take() {
                empty.close();
            }
            self.waiting = Some(waiting);
            self.changes.advance();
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
    pub scope: BindingScope,
    pub connection: ConnectionGrant,
    pub actor: Option<WeakActor>,
    pub deadline: Instant,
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
        receive.await.map_err(|_| agents::runtime(Error::Closed))?
    }
}
