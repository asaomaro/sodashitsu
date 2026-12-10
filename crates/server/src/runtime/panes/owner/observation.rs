use crate::runtime::agents::{self, Admission, Failure, Read, Target};
#[cfg(target_os = "linux")]
use crate::runtime::lifecycle::RunSendGate;
#[cfg(target_os = "linux")]
use sodashitsu_agent_observation::{
    Evidence, Kind, copilot_fork_composer, detect, editable_composer, muse_fork_composer,
};
use sodashitsu_agent_observation::{Reply, Screen, Status, Tracker};
use sodashitsu_persist::operation::Cancellation;
#[cfg(target_os = "linux")]
use sodashitsu_pty::ProcessImage;
use sodashitsu_pty::{ForegroundStamp, ObservationError, ObservationProbe};
use sodashitsu_terminal::LiveSession;
use std::{
    future::Future,
    pin::Pin,
    sync::{
        Arc,
        atomic::{AtomicU8, AtomicU64, Ordering},
    },
    time::Instant,
};
use tokio::sync::watch;
use uuid::Uuid;

type Waiting = Pin<Box<dyn Future<Output = agents::Result<Read>> + Send>>;

#[cfg(target_os = "linux")]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::runtime) enum DisplayValue {
    Unknown,
    Absent(Instant),
    Observed(sodashitsu_agent_observation::DisplayState, u64),
}

#[cfg(target_os = "linux")]
struct DisplaySignal(watch::Sender<DisplayValue>);
#[cfg(target_os = "linux")]
impl Default for DisplaySignal {
    fn default() -> Self {
        Self(watch::channel(DisplayValue::Unknown).0)
    }
}
#[cfg(target_os = "linux")]
impl DisplaySignal {
    fn set(&self, value: DisplayValue) {
        self.0.send_if_modified(|old| {
            let changed = *old != value;
            *old = value;
            changed
        });
    }
}
/// Stop and IO acceptance share one atomic boundary: after stop, no late worker can start.
#[derive(Default)]
pub(super) struct Activity {
    #[cfg(target_os = "linux")]
    display: DisplaySignal,
    flags: AtomicU8,
    revision: AtomicU64,
    #[cfg(target_os = "linux")]
    pub(super) manual_input: AtomicU64,
    #[cfg(target_os = "linux")]
    pub(super) manual_input_gate: std::sync::Mutex<()>,
    #[cfg(target_os = "linux")]
    graph: AtomicU64,
    #[cfg(target_os = "linux")]
    resume_epoch: AtomicU64,
    #[cfg(target_os = "linux")]
    resume: std::sync::Mutex<Option<ResumeCandidate>>,
    #[cfg(target_os = "linux")]
    graph_run: std::sync::OnceLock<(Uuid, Uuid)>,
    #[cfg(target_os = "linux")]
    graph_observed:
        std::sync::Mutex<Option<(GraphGeneration, sodashitsu_agent_observation::GraphState)>>,
    #[cfg(all(test, target_os = "linux"))]
    pub(super) omit_graph_receipt: std::sync::atomic::AtomicBool,
    #[cfg(all(test, target_os = "linux"))]
    pub(super) omit_fork_receipt: std::sync::atomic::AtomicBool,
    #[cfg(all(test, target_os = "linux"))]
    pub(super) fork_retirement_pause: std::sync::Mutex<Option<super::ForkRetirementPause>>,
    #[cfg(all(test, target_os = "linux"))]
    pub(super) graph_receipt_pause: std::sync::Mutex<Option<super::GraphReceiptPause>>,
}

#[cfg(target_os = "linux")]
pub(in crate::runtime::panes) struct ResumeCandidate {
    pub run: Uuid,
    pub epoch: u64,
    pub expires: Instant,
    pub evidence: agents::ResumeEvidence,
}

#[cfg(target_os = "linux")]
#[derive(Clone, Copy, Default, Eq, PartialEq)]
pub(super) struct GraphGeneration(u64);

#[cfg(target_os = "linux")]
impl GraphGeneration {
    pub(super) fn enabled(self) -> bool {
        self.0 != u64::MAX && self.0 & 1 != 0
    }
}

impl Activity {
    #[cfg(target_os = "linux")]
    pub(super) fn invalidate_resume(&self) {
        self.resume_epoch.fetch_add(1, Ordering::AcqRel);
        if let Ok(mut slot) = self.resume.lock() {
            *slot = None;
        }
    }
    #[cfg(target_os = "linux")]
    pub(super) fn take_resume(&self) -> Option<ResumeCandidate> {
        self.resume.lock().ok()?.take()
    }
    #[cfg(target_os = "linux")]
    pub(super) fn resume_epoch(&self) -> u64 {
        self.resume_epoch.load(Ordering::Acquire)
    }
    #[cfg(target_os = "linux")]
    pub(super) fn display_watch(&self) -> watch::Receiver<DisplayValue> {
        self.display.0.subscribe()
    }

    #[cfg(target_os = "linux")]
    fn display_observed_at(&self) -> Option<u64> {
        match *self.display.0.borrow() {
            DisplayValue::Observed(_, observed_at) => Some(observed_at),
            _ => None,
        }
    }
    pub(super) fn revision(&self) -> u64 {
        self.revision.load(Ordering::Acquire)
    }

    pub(super) fn stop(&self) {
        self.flags.fetch_or(1, Ordering::AcqRel);
    }

    pub(super) fn active(&self) -> bool {
        self.flags.load(Ordering::Acquire) & 2 != 0
    }

    #[cfg(target_os = "linux")]
    pub(super) fn bind_graph_run(&self, pane: Uuid, run: Uuid) {
        let previous = self.graph_run.set((pane, run));
        debug_assert!(previous.is_ok());
    }

    #[cfg(target_os = "linux")]
    pub(super) fn matches_graph_run(&self, request: sodashitsu_agent_observation::Request) -> bool {
        self.graph_run.get() == Some(&(request.pane_id(), request.run_id()))
    }

    #[cfg(target_os = "linux")]
    pub(super) fn watch_graph(&self, enabled: bool) {
        let _ = self
            .graph
            .try_update(Ordering::AcqRel, Ordering::Acquire, |current| {
                if current == u64::MAX || GraphGeneration(current).enabled() == enabled {
                    None
                } else {
                    Some(current + 1)
                }
            });
    }

    #[cfg(target_os = "linux")]
    pub(super) fn graph_generation(&self) -> GraphGeneration {
        if self.flags.load(Ordering::Acquire) & 1 != 0 {
            GraphGeneration(u64::MAX)
        } else {
            GraphGeneration(self.graph.load(Ordering::Acquire))
        }
    }

    #[cfg(target_os = "linux")]
    pub(super) fn graph_observed(
        &self,
        generation: GraphGeneration,
        agent: Uuid,
        cause: Option<sodashitsu_domain::graph_links::trigger::Cause>,
        now: Instant,
    ) -> Option<impl Drop + '_> {
        use sodashitsu_domain::graph_links::trigger::Cause;

        let observed = self.graph_observed.lock().ok()?;
        let (epoch, state) = observed.as_ref()?;
        let matches_cause = match cause {
            None => true,
            Some(Cause::Completed(completed)) => state.completed >= completed,
            Some(Cause::Approval(round)) => {
                state.approval_round == Some(round) && state.evidence == Evidence::ScreenBlocked
            }
        };
        let current = *epoch == generation
            && generation == self.graph_generation()
            && state.agent_id == agent
            && matches_cause
            && now
                .checked_duration_since(state.captured_at)
                .is_some_and(|age| {
                    age < std::time::Duration::from_millis(
                        sodashitsu_agent_observation::limits::FRESH_MS,
                    )
                });
        current.then_some(observed)
    }

    #[cfg(target_os = "linux")]
    pub(super) fn graph_exact(
        &self,
        generation: GraphGeneration,
        expected: sodashitsu_agent_observation::GraphState,
        now: Instant,
    ) -> Option<impl Drop + '_> {
        let observed = self.graph_observed.lock().ok()?;
        let (epoch, state) = observed.as_ref()?;
        let fresh = now
            .checked_duration_since(expected.captured_at)
            .is_some_and(|age| {
                age < std::time::Duration::from_millis(
                    sodashitsu_agent_observation::limits::FRESH_MS,
                )
            });
        (*epoch == generation
            && generation == self.graph_generation()
            && fresh
            && state.run_id == expected.run_id
            && state.agent_id == expected.agent_id
            && state.completed == expected.completed
            && state.approval_round == expected.approval_round
            && state.evidence == expected.evidence)
            .then_some(observed)
    }

    #[cfg(target_os = "linux")]
    fn set_graph_observed(
        &self,
        observation: Option<(GraphGeneration, sodashitsu_agent_observation::GraphState)>,
    ) {
        if let Ok(mut current) = self.graph_observed.lock() {
            *current = observation;
        }
    }

    #[cfg(all(test, target_os = "linux"))]
    pub(super) fn graph_for_test(&self) -> (u64, bool) {
        let generation = self.graph_generation();
        (generation.0, generation.enabled())
    }

    fn begin(self: &Arc<Self>) -> agents::Result<Active> {
        self.flags
            .compare_exchange(0, 2, Ordering::AcqRel, Ordering::Acquire)
            .map_err(|_| Failure::Cancelled)?;
        Ok(Active(self.clone()))
    }
}
struct Active(Arc<Activity>);
impl Drop for Active {
    fn drop(&mut self) {
        self.0.flags.fetch_and(!2, Ordering::AcqRel);
    }
}
enum Capture {
    Ready(Active, Option<Screen>, ForegroundStamp, Instant, u64),
    Unavailable(Status),
}
struct Pending {
    _active: Active,
    _ticket: agents::Ticket,
    waiting: Waiting,
    cancel: Cancellation,
    target: Target,
    reply: Option<agents::ObservationReply>,
    screen: Option<Screen>,
    #[cfg(target_os = "linux")]
    fork_input_ready: [bool; 2],
    #[cfg(target_os = "linux")]
    muse_fork_ready: bool,
    #[cfg(target_os = "linux")]
    copilot_fork_ready: bool,
    foreground: ForegroundStamp,
    revision: u64,
    #[cfg(target_os = "linux")]
    resume_epoch: u64,
    captured: Instant,
    observed_at: u64,
    deadline: Instant,
    #[cfg(target_os = "linux")]
    graph_generation: GraphGeneration,
}
/// Owned by the actual terminal task. At most one physical observation per run.
pub(super) struct Observation {
    activity: Arc<Activity>,
    probe: ObservationProbe,
    tracker: Option<Tracker>,
    run: Option<Uuid>,
    last_start: Option<Instant>,
    pending: Option<Pending>,
    #[cfg(target_os = "linux")]
    graph_generation: Option<GraphGeneration>,
    #[cfg(target_os = "linux")]
    graph_input: Option<DeliveryPin>,
    #[cfg(target_os = "linux")]
    key_actor: Option<(Uuid, Arc<RunSendGate>)>,
    #[cfg(target_os = "linux")]
    desktop_actor: Option<(Uuid, ProcessImage)>,
}
/// A one-attempt graph input-image capture. The owning terminal consumes it;
/// mixed/remote delivery authorities remain responsible for their own fences.
#[cfg(target_os = "linux")]
pub(in crate::runtime) struct GraphDeliveryProof {
    selection: super::GraphSelection,
    agent: Uuid,
    kind: Option<Kind>,
    cause: Option<sodashitsu_domain::graph_links::trigger::Cause>,
    deadline: Instant,
    value: std::sync::Mutex<GraphDeliveryProofState>,
}
#[cfg(target_os = "linux")]
enum GraphDeliveryProofState {
    Empty,
    Ready {
        kind: Kind,
        revision: u64,
        actor: PinnedActor,
    },
    Consumed,
}
#[cfg(target_os = "linux")]
impl GraphDeliveryProof {
    pub(in crate::runtime) fn new(
        selection: super::GraphSelection,
        agent: Uuid,
        kind: Option<Kind>,
        cause: Option<sodashitsu_domain::graph_links::trigger::Cause>,
        deadline: Instant,
    ) -> Self {
        Self {
            selection,
            agent,
            kind,
            cause,
            deadline,
            value: std::sync::Mutex::new(GraphDeliveryProofState::Empty),
        }
    }
    pub(in crate::runtime) fn selection(&self) -> &super::GraphSelection {
        &self.selection
    }
    pub(in crate::runtime) fn current(&self) -> bool {
        Instant::now() < self.deadline && self.selection.current()
    }
}

#[cfg(target_os = "linux")]
struct DeliveryPin {
    scope: std::sync::Weak<crate::runtime::panes::GraphWrite>,
    actor: PinnedActor,
    kind: Kind,
    endpoint: crate::runtime::panes::GraphEndpoint,
    revision: u64,
}
#[cfg(target_os = "linux")]
#[derive(Clone)]
pub(in crate::runtime) struct PinnedActor {
    probe: ObservationProbe,
    foreground: ForegroundStamp,
    pub image: ProcessImage,
    pub expires: Instant,
}
#[cfg(target_os = "linux")]
impl PinnedActor {
    pub(in crate::runtime) fn foreground(&self) -> ForegroundStamp {
        self.foreground
    }
    pub(in crate::runtime) fn current(&self) -> bool {
        self.probe
            .foreground()
            .is_ok_and(|current| current == self.foreground)
            && self.image.in_group(self.foreground)
    }
}
impl Observation {
    #[cfg(target_os = "linux")]
    pub(super) fn mark_display_seen(
        &mut self,
        instance: Uuid,
        sequence: u64,
    ) -> Option<DisplayValue> {
        let observed_at = self.activity.display_observed_at()?;
        let tracker = self.tracker.as_mut()?;
        let now = Instant::now();
        tracker
            .mark_display_seen(instance, sequence, now)
            .then(|| ())?;
        Some(DisplayValue::Observed(
            tracker.display_state(now)?,
            observed_at,
        ))
    }

    #[cfg(target_os = "linux")]
    pub(super) fn publish_display(&self, value: DisplayValue) {
        self.activity.display.set(value);
    }
    #[cfg(all(test, target_os = "linux"))]
    pub(super) fn take_graph_receipt_pause(&self) -> Option<super::GraphReceiptPause> {
        self.activity.graph_receipt_pause.lock().unwrap().take()
    }

    #[cfg(all(test, target_os = "linux"))]
    pub(super) fn omit_graph_receipt(&self) -> bool {
        self.activity
            .omit_graph_receipt
            .swap(false, Ordering::AcqRel)
    }

    pub(super) fn new(probe: ObservationProbe, activity: Arc<Activity>) -> Self {
        Self {
            activity,
            probe,
            tracker: None,
            run: None,
            last_start: None,
            pending: None,
            #[cfg(target_os = "linux")]
            graph_generation: None,
            #[cfg(target_os = "linux")]
            graph_input: None,
            #[cfg(target_os = "linux")]
            key_actor: None,
            #[cfg(target_os = "linux")]
            desktop_actor: None,
        }
    }
    pub(super) fn changed(&mut self) -> bool {
        let Some(next) = self.revision().checked_add(1) else {
            return false;
        };
        self.activity.revision.store(next, Ordering::Release);
        true
    }

    #[cfg(target_os = "linux")]
    pub(super) fn manual_input_gate(&self) -> &std::sync::Mutex<()> {
        &self.activity.manual_input_gate
    }

    #[cfg(target_os = "linux")]
    pub(super) fn mark_manual_input(&self) {
        self.activity
            .manual_input
            .store(self.revision().saturating_add(1), Ordering::Release);
    }

    pub(super) fn revision(&self) -> u64 {
        self.activity.revision()
    }
    #[cfg(target_os = "linux")]
    pub(super) fn is_graph_owner(&self, selection: &super::GraphSelection) -> bool {
        Arc::ptr_eq(&self.activity, &selection.activity)
    }

    /// Consume only on the selected owner, once, before tail/prompt admission.
    #[cfg(target_os = "linux")]
    pub(super) fn take_graph_delivery_proof(
        &self,
        proof: &GraphDeliveryProof,
    ) -> Option<(Kind, PinnedActor)> {
        if !self.is_graph_owner(&proof.selection) || !proof.current() {
            return None;
        }
        let old = {
            let _run = proof.selection.run().lock_current()?;
            let _observed =
                proof
                    .selection
                    .lock_observed(proof.agent, proof.cause, Instant::now())?;
            let mut value = proof.value.lock().ok()?;
            std::mem::replace(&mut *value, GraphDeliveryProofState::Consumed)
        };
        match old {
            GraphDeliveryProofState::Ready {
                kind,
                revision,
                actor,
            } if revision == self.revision()
                && Instant::now() < actor.expires
                && actor.current() =>
            {
                Some((kind, actor))
            }
            _ => None,
        }
    }

    #[cfg(target_os = "linux")]
    pub(super) fn idle_actor(
        &self,
        id: Uuid,
        kind: Kind,
        terminal: &LiveSession,
    ) -> Option<PinnedActor> {
        let actor = self.input_actor(id, kind)?;
        let screen = Screen::capture(terminal).ok()?;
        (detect(kind, &screen) == Evidence::ScreenIdle).then_some(actor)
    }

    #[cfg(target_os = "linux")]
    pub(super) fn input_actor(&self, id: Uuid, kind: Kind) -> Option<PinnedActor> {
        let (foreground, image, expires) =
            self.tracker.as_ref()?.actor_of(id, kind, Instant::now())?;
        (self.probe.foreground().ok()? == foreground).then(|| PinnedActor {
            probe: self.probe.clone(),
            foreground,
            image,
            expires,
        })
    }

    /// Keep a dedicated identity separate from the short-lived tracker ID.
    /// Both the initial capture and each subsequent proof require the current
    /// foreground observation to identify the exact native launch image.
    #[cfg(target_os = "linux")]
    pub(super) fn desktop_actor(
        &mut self,
        id: Uuid,
        kind: Kind,
        confirmed: &ProcessImage,
    ) -> Option<(Uuid, PinnedActor)> {
        let activity = self.activity.clone();
        let _manual = activity.manual_input_gate.lock().ok()?;
        let actor = self.input_actor(id, kind)?;
        let launched = self.probe.native_launch_image()?;
        if !launched.same_image(&actor.image)
            || !confirmed.same_image(&actor.image)
            || !actor.current()
        {
            return None;
        }
        if self.desktop_actor.is_none() {
            if activity.manual_input.load(Ordering::Acquire) != 0 {
                return None;
            }
            self.desktop_actor = Some((Uuid::new_v4(), launched));
        }
        let (desktop_id, image) = self.desktop_actor.as_ref()?;
        image
            .same_image(&actor.image)
            .then_some((*desktop_id, actor))
    }

    #[cfg(target_os = "linux")]
    pub(super) fn key_actor(
        &mut self,
        id: Uuid,
        kind: Kind,
    ) -> Option<(PinnedActor, Arc<RunSendGate>)> {
        let actor = self.input_actor(id, kind)?;
        Some((actor, self.key_actor_gate(id)))
    }

    /// Only after validating a dedicated owner-bound input proof for this id.
    #[cfg(target_os = "linux")]
    pub(super) fn key_actor_gate(&mut self, id: Uuid) -> Arc<RunSendGate> {
        self.retire_key_actor(Some(id));
        let (_, gate) = self
            .key_actor
            .get_or_insert_with(|| (id, Arc::new(RunSendGate::default())));
        Arc::clone(gate)
    }

    #[cfg(target_os = "linux")]
    fn retire_key_actor(&mut self, current: Option<Uuid>) {
        if self
            .key_actor
            .as_ref()
            .is_some_and(|(id, _)| Some(*id) != current)
            && let Some((_, gate)) = self.key_actor.take()
        {
            gate.close();
        }
    }

    #[cfg(target_os = "linux")]
    pub(super) fn graph_actor(
        &self,
        scope: &Arc<crate::runtime::panes::GraphWrite>,
        endpoint: crate::runtime::panes::GraphEndpoint,
        kind: Kind,
    ) -> Option<PinnedActor> {
        let pin = self.graph_input.as_ref()?;
        let current = pin.scope.upgrade()?;
        (Arc::ptr_eq(&current, scope)
            && pin.endpoint == endpoint
            && pin.kind == kind
            && pin.revision == self.revision()
            && Instant::now() < pin.actor.expires
            && pin.actor.current())
        .then(|| pin.actor.clone())
    }

    #[cfg(target_os = "linux")]
    pub(super) fn graph_idle_actor(
        &self,
        scope: &Arc<crate::runtime::panes::GraphWrite>,
        kind: Kind,
        terminal: &LiveSession,
    ) -> Option<PinnedActor> {
        let actor = self.graph_actor(
            scope,
            crate::runtime::panes::GraphEndpoint::Destination,
            kind,
        )?;
        let screen = Screen::capture(terminal).ok()?;
        (detect(kind, &screen) == Evidence::ScreenIdle).then_some(actor)
    }

    #[cfg(target_os = "linux")]
    fn sync_graph_generation(&mut self, generation: GraphGeneration) -> bool {
        if self.graph_generation == Some(generation) {
            return false;
        }
        self.retire_graph_generation();
        self.graph_generation = Some(generation);
        true
    }

    #[cfg(target_os = "linux")]
    fn retire_graph_generation(&mut self) {
        self.graph_input = None;
        self.activity.set_graph_observed(None);
        if let Some(tracker) = &mut self.tracker {
            tracker.track_graph(false);
        }
        self.graph_generation = None;
    }

    #[cfg(all(test, target_os = "linux"))]
    pub(super) fn graph_for_test(&self) -> Option<sodashitsu_agent_observation::GraphState> {
        let generation = self.activity.graph_generation();
        if self.graph_generation != Some(generation) || !generation.enabled() {
            return None;
        }
        let state = self.tracker.as_ref()?.graph_state(Instant::now())?;
        (generation == self.activity.graph_generation()).then_some(state)
    }

    #[cfg(target_os = "linux")]
    fn abandon_graph_observation(&mut self, scope_lost: bool) {
        if scope_lost {
            self.retire_graph_generation();
        } else {
            self.activity.set_graph_observed(None);
            if let Some(tracker) = &mut self.tracker {
                tracker.interrupt_graph();
            }
        }
    }

    fn clear(&mut self) {
        #[cfg(target_os = "linux")]
        {
            self.retire_key_actor(None);
            self.graph_input = None;
            if self.graph_generation.is_some_and(GraphGeneration::enabled) {
                self.activity.set_graph_observed(None);
            }
        }
        if let Some(tracker) = &mut self.tracker {
            tracker.invalidate();
        }
        #[cfg(target_os = "linux")]
        self.activity.display.set(DisplayValue::Unknown);
    }
    pub(super) fn accept(
        &mut self,
        job: agents::Job,
        terminal: &LiveSession,
        stop: &watch::Receiver<bool>,
    ) {
        if job.reply.is_closed() {
            job.reject(Failure::Cancelled);
            return;
        }
        let target = job.admission.target();
        let graph = target.is_graph_observation();
        let ordinary =
            !graph && !target.is_graph_input() && !target.is_fork_read() && !target.is_completion();
        #[cfg(target_os = "linux")]
        if let Some(selection) = target.graph_owner_selection()
            && !self.is_graph_owner(selection)
        {
            job.reject(Failure::Changed);
            return;
        }
        let result = self.begin(&job.admission, terminal, stop);
        let (active, screen, foreground, captured, observed_at) = match result {
            Ok(Capture::Ready(active, screen, foreground, captured, observed_at)) => {
                (active, screen, foreground, captured, observed_at)
            }
            Ok(Capture::Unavailable(status)) => {
                let target = job.admission.target();
                #[cfg(target_os = "linux")]
                if graph {
                    self.abandon_graph_observation(target.graph_scope_lost());
                }
                if ordinary {
                    self.clear();
                }
                let prepared = agents::reply(target.request(), status);
                let result = target.with_current(|| prepared);
                let _ = job.reply.send(result);
                return;
            }
            Err(error) => {
                if ordinary && error != Failure::Busy {
                    self.clear();
                }
                job.reject(error);
                return;
            }
        };
        let target = job.admission.target().clone();
        #[cfg(target_os = "linux")]
        let (fork_input_ready, muse_fork_ready, copilot_fork_ready) =
            if let Some(scope) = target.completion() {
                let flags = screen
                    .as_ref()
                    .map(|screen| {
                        [
                            scope.kind() == Kind::Claude && editable_composer(Kind::Claude, screen),
                            scope.kind() == Kind::Codex && editable_composer(Kind::Codex, screen),
                        ]
                    })
                    .unwrap_or([false; 2]);
                (flags, false, false)
            } else if target.is_fork_read() {
                Screen::capture_visible(terminal)
                    .ok()
                    .map(|screen| {
                        let input = target.fork_input_record().is_some();
                        (
                            [
                                input && editable_composer(Kind::Claude, &screen),
                                input && editable_composer(Kind::Codex, &screen),
                            ],
                            input && muse_fork_composer(&screen, false),
                            copilot_fork_composer(&screen, false),
                        )
                    })
                    .unwrap_or(([false; 2], false, false))
            } else {
                ([false; 2], false, false)
            };
        let mut deadline = captured + agents::IO_TIMEOUT;
        #[cfg(target_os = "linux")]
        if let Some(scope) = target.completion() {
            deadline = deadline.min(scope.deadline());
        }
        #[cfg(target_os = "linux")]
        let resume_epoch = self.activity.resume_epoch();
        match job.admission.start(self.probe.clone(), deadline) {
            Err(error) => {
                #[cfg(target_os = "linux")]
                if graph {
                    self.abandon_graph_observation(target.graph_scope_lost());
                }
                if ordinary {
                    self.clear();
                }
                let _ = job.reply.reject_before_capture(error);
            }
            Ok(work) => {
                let cancel = work.cancellation();
                let ticket = work.ticket();
                #[cfg(all(test, target_os = "linux"))]
                let adoption = target.clone();
                self.pending = Some(Pending {
                    _active: active,
                    _ticket: ticket,
                    waiting: Box::pin(async move {
                        let result = work.wait().await;
                        #[cfg(all(test, target_os = "linux"))]
                        adoption.before_adoption().await;
                        result
                    }),
                    cancel,
                    target,
                    reply: Some(job.reply),
                    screen,
                    #[cfg(target_os = "linux")]
                    fork_input_ready,
                    #[cfg(target_os = "linux")]
                    muse_fork_ready,
                    #[cfg(target_os = "linux")]
                    copilot_fork_ready,
                    foreground,
                    revision: self.revision(),
                    #[cfg(target_os = "linux")]
                    resume_epoch,
                    captured,
                    observed_at,
                    deadline,
                    #[cfg(target_os = "linux")]
                    graph_generation: self.graph_generation.unwrap_or_default(),
                });
            }
        }
    }
    fn begin(
        &mut self,
        admission: &Admission,
        terminal: &LiveSession,
        stop: &watch::Receiver<bool>,
    ) -> agents::Result<Capture> {
        admission.target().check()?;
        if *stop.borrow() {
            self.clear();
            return Err(Failure::Cancelled);
        }
        #[cfg(target_os = "linux")]
        let generation = self.activity.graph_generation();
        let now = Instant::now();
        if self.pending.is_some()
            || self
                .last_start
                .is_some_and(|last| now.duration_since(last) < agents::RUN_INTERVAL)
        {
            return Err(Failure::Busy);
        }
        let run = admission.target().request().run_id();
        if self.run.is_some_and(|current| current != run) {
            self.clear();
            return Err(Failure::Changed);
        }
        if self.tracker.is_none() && !admission.target().is_completion() {
            self.tracker =
                Some(Tracker::new(run, self.probe.clone()).map_err(|_| Failure::Internal)?);
            self.run = Some(run);
        }
        self.last_start = Some(now);
        let active = self.activity.begin()?;
        let foreground = match self.probe.foreground() {
            Ok(foreground) => foreground,
            Err(ObservationError::Closed) => return Err(Failure::Cancelled),
            Err(ObservationError::Unsupported) => {
                return Ok(Capture::Unavailable(Status::Unsupported));
            }
            Err(_) => return Ok(Capture::Unavailable(Status::Unknown)),
        };
        #[cfg(target_os = "linux")]
        {
            if !admission.target().is_completion()
                && self.sync_graph_generation(generation)
                && generation.enabled()
                && let Some(tracker) = &mut self.tracker
            {
                tracker.track_graph_for_new_capture();
            }
        }
        #[cfg(target_os = "linux")]
        let screen = if admission.target().completion().is_some() {
            Screen::capture_visible(terminal).ok()
        } else {
            Screen::capture_observation(terminal).ok()
        };
        #[cfg(not(target_os = "linux"))]
        let screen = Screen::capture_observation(terminal).ok();
        Ok(Capture::Ready(
            active,
            screen,
            foreground,
            now,
            agents::now()?,
        ))
    }
    pub(super) fn deadline(&self) -> Option<Instant> {
        #[cfg(target_os = "linux")]
        let graph_pin_deadline = self.graph_input.as_ref().map(|pin| pin.actor.expires);
        #[cfg(not(target_os = "linux"))]
        let graph_pin_deadline = None;
        [
            self.pending
                .as_ref()
                .and_then(|p| p.reply.as_ref().map(|_| p.deadline)),
            self.tracker.as_ref().and_then(Tracker::next_deadline),
            graph_pin_deadline,
        ]
        .into_iter()
        .flatten()
        .min()
    }
    pub(super) fn tick(&mut self, now: Instant, stopping: bool) {
        if stopping {
            self.activity.stop();
        }
        if let Some(tracker) = &mut self.tracker {
            if tracker.expire(now) {
                #[cfg(target_os = "linux")]
                self.activity.display.set(DisplayValue::Unknown);
            }
        }
        #[cfg(target_os = "linux")]
        if self.graph_input.as_ref().is_some_and(|pin| {
            stopping || now >= pin.actor.expires || pin.scope.strong_count() == 0
        }) {
            self.graph_input = None;
        }
        let invalidate = self.pending.as_ref().is_some_and(|p| {
            p.reply
                .as_ref()
                .is_some_and(|reply| stopping || reply.is_closed() || now >= p.deadline)
        });
        if invalidate {
            let target = &self.pending.as_ref().unwrap().target;
            let graph = target.is_graph_observation();
            let ordinary = !graph
                && !target.is_graph_input()
                && !target.is_fork_read()
                && !target.is_completion();
            #[cfg(target_os = "linux")]
            if graph {
                self.abandon_graph_observation(target.graph_scope_lost());
            }
            if ordinary {
                self.clear();
            }
            let pending = self.pending.as_mut().unwrap();
            pending.cancel.cancel();
            if let Some(reply) = pending.reply.take() {
                let value = if stopping {
                    Err(Failure::Cancelled)
                } else {
                    agents::reply(pending.target.request(), Status::Stale)
                };
                let result = pending.target.with_current(|| value);
                let _ = reply.send(result);
            }
        }
    }
    pub(super) async fn completed(&mut self) -> agents::Result<Read> {
        match &mut self.pending {
            Some(pending) => pending.waiting.as_mut().await,
            None => std::future::pending().await,
        }
    }
    pub(super) fn finish(
        &mut self,
        read: agents::Result<Read>,
        stop: &watch::Receiver<bool>,
        closing: bool,
    ) {
        let Some(mut pending) = self.pending.take() else {
            return;
        };
        #[cfg(target_os = "linux")]
        if pending.target.graph_scope_lost() {
            self.retire_graph_generation();
            return;
        }
        let graph = pending.target.is_graph_observation();
        let graph_input = pending.target.is_graph_input();
        let ordinary = !graph
            && !graph_input
            && !pending.target.is_fork_read()
            && !pending.target.is_completion();
        let Some(reply) = pending.reply.take() else {
            if ordinary {
                self.clear();
            }
            return;
        };
        let mut candidate = None;
        #[cfg(target_os = "linux")]
        let mut resume_evidence = None;
        let checked = (|| {
            pending.target.check()?;
            if closing || *stop.borrow() || reply.is_closed() {
                return Err(Failure::Cancelled);
            }
            if Instant::now() >= pending.deadline {
                return Ok((Status::Stale, None));
            }
            if self.revision() != pending.revision {
                return Ok((Status::Stale, None));
            }
            match self.probe.foreground() {
                Ok(current) if current != pending.foreground => return Ok((Status::Stale, None)),
                Ok(_) => {}
                Err(ObservationError::Closed) => return Err(Failure::Cancelled),
                Err(ObservationError::Unsupported) => return Ok((Status::Unsupported, None)),
                Err(_) => return Ok((Status::Unknown, None)),
            }
            match read? {
                Read::Snapshot(sample, evidence) => {
                    #[cfg(target_os = "linux")]
                    {
                        resume_evidence = evidence;
                    }
                    #[cfg(not(target_os = "linux"))]
                    let _ = evidence;
                    if sample.foreground() != pending.foreground {
                        return Ok((Status::Stale, None));
                    }
                    #[cfg(target_os = "linux")]
                    {
                        let generation = self.activity.graph_generation();
                        if !pending.target.is_completion() && pending.graph_generation != generation
                        {
                            // Leave the next scope disabled until its own capture starts.
                            // The already captured observation still serves its regular reply.
                            self.retire_graph_generation();
                        }
                    }
                    let mut isolated_tracker;
                    let tracker = if pending.target.is_completion() {
                        isolated_tracker =
                            Tracker::new(pending.target.request().run_id(), self.probe.clone())
                                .map_err(|_| Failure::Internal)?;
                        &mut isolated_tracker
                    } else {
                        self.tracker.as_mut().ok_or(Failure::Internal)?
                    };
                    let prepared = tracker
                        .prepare(
                            pending.target.request().run_id(),
                            sample,
                            pending.screen.as_ref(),
                            pending.captured,
                            Instant::now(),
                        )
                        .map_err(|_| Failure::Changed)?;
                    let value = prepared.observation();
                    #[cfg(target_os = "linux")]
                    if let Some((scope, endpoint)) = pending.target.graph_input_scope()
                        && (value
                            .agent()
                            .is_none_or(|agent| agent.id() != scope.actor(endpoint).agent_id)
                            || prepared.fresh_input_proof().is_none())
                    {
                        return Err(Failure::Changed);
                    }
                    #[cfg(target_os = "linux")]
                    if let Some(proof) = pending.target.graph_delivery_proof()
                        && (value.agent().is_none_or(|agent| {
                            agent.id() != proof.agent
                                || proof.kind.is_some_and(|kind| kind != agent.kind())
                        }) || prepared.fresh_input_proof().is_none())
                    {
                        return Err(Failure::Changed);
                    }
                    candidate = Some(prepared);
                    Ok((value.status(), value.agent()))
                }
                Read::Unknown => Ok((Status::Unknown, None)),
                Read::Stale => Ok((Status::Stale, None)),
                Read::Unsupported => Ok((Status::Unsupported, None)),
            }
        })();
        // Tracker may drop process pins. Do it outside Source's publication guard.
        if ordinary && !matches!(&checked, Ok((Status::Observed, _))) {
            self.clear();
        }
        let prepared = checked.and_then(|(status, agent)| {
            Reply::new(pending.target.request(), pending.observed_at, status, agent)
                .map_err(|_| Failure::Internal)
        });
        #[cfg(target_os = "linux")]
        let mut previous_pin = None;
        #[cfg(target_os = "linux")]
        let mut previous_fork_pin = None;
        #[cfg(target_os = "linux")]
        let mut retired_name = None;
        #[cfg(target_os = "linux")]
        let start_reservation = pending
            .target
            .names_observation()
            .then(|| {
                pending
                    .target
                    .names()
                    .start_candidate(pending.target.request())
            })
            .flatten();
        let result = pending.target.with_current(|| {
            if closing || *stop.borrow() || reply.is_closed() {
                return Err(Failure::Cancelled);
            }
            if Instant::now() >= pending.deadline {
                #[cfg(target_os = "linux")]
                if pending.target.names_observation() {
                    let (_, retired) = pending.target.names().observe(
                        pending.target.request(),
                        Status::Stale,
                        None,
                        None,
                        0,
                    );
                    retired_name = retired;
                }
                Reply::new(
                    pending.target.request(),
                    pending.observed_at,
                    Status::Stale,
                    None,
                )
                .map_err(|_| Failure::Internal)
            } else {
                let value = prepared?;
                #[cfg(target_os = "linux")]
                let value = if pending.target.names_observation()
                    && (!graph || pending.graph_generation == self.activity.graph_generation())
                {
                    let proof = candidate
                        .as_ref()
                        .and_then(|prepared| prepared.fresh_input_proof());
                    let (mut name, retired) = pending.target.names().observe(
                        pending.target.request(),
                        value.status(),
                        value.agent(),
                        proof,
                        value.expires_at(),
                    );
                    retired_name = retired;
                    if let Some(reservation) = start_reservation.as_ref()
                        && let Some(run) = &reservation.run
                        && let Some(agent) = value.agent()
                        && let Some((foreground, image, expires)) =
                            candidate.as_ref().and_then(|p| p.fresh_input_proof())
                    {
                        let accepted = reservation.grant.publish(|| {
                            let Some(_run) = run.lock_current() else {
                                return (None, None);
                            };
                            pending.target.names().bind_start(
                                reservation.operation_id,
                                pending.captured,
                                pending.target.request(),
                                agent,
                                foreground,
                                image,
                                expires,
                                value.expires_at(),
                            )
                        });
                        if let Some((Some(initial_name), old)) = accepted {
                            name = Some(initial_name);
                            if old.is_some() {
                                retired_name = old;
                            }
                        }
                    }
                    value.with_agent_name(name)
                } else {
                    value
                };
                #[cfg(target_os = "linux")]
                if !pending.target.is_completion()
                    && !pending.target.is_graph_input()
                    && pending.target.graph_delivery_proof().is_none()
                    && pending.graph_generation == self.activity.graph_generation()
                    && pending.resume_epoch == self.activity.resume_epoch()
                    && let Some(evidence) = resume_evidence.take()
                    && candidate.as_ref().is_some_and(|prepared| match &evidence {
                        agents::ResumeEvidence::Provider {
                            observed, session, ..
                        } => {
                            prepared.matches_process(observed)
                                && value.agent().is_some_and(|agent| {
                                    agent.kind() == match session {
                                        sodashitsu_agent_observation::ResumeSession::Grok(_) => {
                                            Kind::Grok
                                        }
                                        sodashitsu_agent_observation::ResumeSession::Cursor(_) => {
                                            Kind::Cursor
                                        }
                                        sodashitsu_agent_observation::ResumeSession::Agy(_) => {
                                            Kind::Agy
                                        }
                                        sodashitsu_agent_observation::ResumeSession::Muse(_) => {
                                            Kind::Muse
                                        }
                                        sodashitsu_agent_observation::ResumeSession::Copilot(_) => {
                                            Kind::Copilot
                                        }
                                    }
                                })
                        }
                        agents::ResumeEvidence::Other => {
                            matches!(value.status(), Status::Observed | Status::Unrecognized)
                        }
                    })
                    && let Ok(mut slot) = self.activity.resume.lock()
                {
                    *slot = Some(ResumeCandidate {
                        run: pending.target.request().run_id(),
                        epoch: pending.resume_epoch,
                        expires: pending.captured
                            + std::time::Duration::from_millis(
                                sodashitsu_agent_observation::limits::FRESH_MS,
                            ),
                        evidence,
                    });
                }
                #[cfg(target_os = "linux")]
                if let Some(scope) = pending.target.completion() {
                    if (match scope.kind() {
                        Kind::Claude => pending.fork_input_ready[0],
                        Kind::Codex => pending.fork_input_ready[1],
                        _ => false,
                    }) && value.agent().is_some_and(|agent| {
                        agent.kind() == scope.kind() && agent.evidence() == Evidence::ScreenIdle
                    }) && let Some((_, image, _)) = candidate
                        .as_ref()
                        .and_then(|prepared| prepared.fresh_input_proof())
                    {
                        scope.accept_image(image);
                    }
                    return Ok(value);
                }
                #[cfg(target_os = "linux")]
                if let Some(identity) = pending.target.fork_read_identity() {
                    let Some(candidate) = &mut candidate else {
                        return Ok(value);
                    };
                    let input = pending.target.fork_input_record();
                    let mut identity = identity.lock().map_err(|_| Failure::Internal)?;
                    let fresh = input.and_then(|_| candidate.fresh_input_proof());
                    let agent = candidate
                        .associate_readiness(&mut identity)
                        .map_err(|_| Failure::Internal)?
                        .map(|agent| {
                            if agent.kind() == Kind::Copilot
                                && agent.evidence() == Evidence::None
                                && pending.copilot_fork_ready
                            {
                                sodashitsu_agent_observation::Agent::new(
                                    agent.id(),
                                    agent.kind(),
                                    Evidence::ScreenIdle,
                                )
                                .map(|value| value.with_name(agent.name()))
                                .unwrap_or(agent)
                            } else {
                                agent
                            }
                        });
                    if let Some(input) = input {
                        let next = agent
                            .filter(|agent| {
                                agent.evidence() == Evidence::ScreenIdle
                                    && match agent.kind() {
                                        Kind::Claude => pending.fork_input_ready[0],
                                        Kind::Codex => pending.fork_input_ready[1],
                                        Kind::Muse => pending.muse_fork_ready,
                                        Kind::Copilot => pending.copilot_fork_ready,
                                        _ => false,
                                    }
                            })
                            .zip(fresh)
                            .map(|(agent, (foreground, image, expires))| {
                                (
                                    agent.id(),
                                    PinnedActor {
                                        probe: self.probe.clone(),
                                        foreground,
                                        image,
                                        expires,
                                    },
                                )
                            });
                        previous_fork_pin = std::mem::replace(
                            &mut *input.lock().map_err(|_| Failure::Internal)?,
                            next,
                        );
                    }
                    return Reply::new(
                        pending.target.request(),
                        pending.observed_at,
                        value.status(),
                        agent,
                    )
                    .map_err(|_| Failure::Internal);
                }
                #[cfg(target_os = "linux")]
                if let Some(proof) = pending.target.graph_delivery_proof() {
                    let agent = value.agent().ok_or(Failure::Changed)?;
                    let (foreground, image, expires) = candidate
                        .as_ref()
                        .and_then(|prepared| prepared.fresh_input_proof())
                        .ok_or(Failure::Changed)?;
                    let _run = proof
                        .selection
                        .run()
                        .lock_current()
                        .ok_or(Failure::Changed)?;
                    let _observed = proof
                        .selection
                        .lock_observed(proof.agent, proof.cause, Instant::now())
                        .ok_or(Failure::Changed)?;
                    if Instant::now() >= proof.deadline || self.revision() != pending.revision {
                        return Err(Failure::Changed);
                    }
                    let mut slot = proof.value.lock().map_err(|_| Failure::Internal)?;
                    if !matches!(*slot, GraphDeliveryProofState::Empty) {
                        return Err(Failure::Changed);
                    }
                    *slot = GraphDeliveryProofState::Ready {
                        kind: agent.kind(),
                        revision: pending.revision,
                        actor: PinnedActor {
                            probe: self.probe.clone(),
                            foreground,
                            image,
                            expires: expires.min(proof.deadline),
                        },
                    };
                    return Ok(value);
                }
                #[cfg(target_os = "linux")]
                let graph_current = pending.graph_generation == self.activity.graph_generation();
                #[cfg(not(target_os = "linux"))]
                let graph_current = false;
                #[cfg(target_os = "linux")]
                if let Some((scope, endpoint)) = pending.target.graph_input_scope() {
                    if let Some(agent) = value.agent()
                        && let Some((foreground, image, expires)) = candidate
                            .as_ref()
                            .and_then(|prepared| prepared.fresh_input_proof())
                    {
                        previous_pin = self.graph_input.replace(DeliveryPin {
                            scope: Arc::downgrade(scope),
                            actor: PinnedActor {
                                probe: self.probe.clone(),
                                foreground,
                                image,
                                expires,
                            },
                            kind: agent.kind(),
                            endpoint,
                            revision: pending.revision,
                        });
                    }
                    return Ok(value);
                }
                if (!graph || graph_current)
                    && let Some(prepared) = &mut candidate
                {
                    #[cfg(target_os = "linux")]
                    self.retire_key_actor(value.agent().map(|agent| agent.id()));
                    let Some(tracker) = &mut self.tracker else {
                        return Ok(value);
                    };
                    tracker.adopt_process(prepared);
                    if let Some(agent) = value.agent() {
                        tracker.adopt_display(agent, pending.captured, pending.observed_at);
                    }
                    #[cfg(target_os = "linux")]
                    if graph_current
                        && pending.graph_generation.enabled()
                        && !pending.target.is_graph_input()
                    {
                        if let Some(agent) = value.agent() {
                            tracker.adopt_graph(agent, pending.captured);
                        }
                        let current = tracker
                            .graph_state(Instant::now())
                            .map(|state| (pending.graph_generation, state));
                        self.activity.set_graph_observed(current);
                    }
                }
                Ok(value)
            }
        });
        // The scalar DTO is adopted under Source's current guard. Wake the receiver only
        // after releasing it, as required by Source's no-notification-under-lock contract.
        #[cfg(target_os = "linux")]
        drop(previous_fork_pin);
        #[cfg(target_os = "linux")]
        drop(retired_name);
        #[cfg(target_os = "linux")]
        let display_value = if ordinary || graph {
            if let Ok(value) = &result {
                match value.status() {
                    Status::Observed => self
                        .tracker
                        .as_ref()
                        .and_then(|tracker| tracker.display_state(Instant::now()))
                        .map(|state| DisplayValue::Observed(state, pending.observed_at)),
                    Status::Unrecognized | Status::NotRunning => {
                        Some(DisplayValue::Absent(pending.captured))
                    }
                    _ => Some(DisplayValue::Unknown),
                }
            } else {
                None
            }
        } else {
            None
        };
        let observed = matches!(&result, Ok(value) if value.status() == Status::Observed);
        #[cfg(target_os = "linux")]
        if !pending.target.is_completion()
            && pending.graph_generation != self.activity.graph_generation()
        {
            self.retire_graph_generation();
        }
        #[cfg(target_os = "linux")]
        let delivered = if graph {
            let observation = result.as_ref().ok().and_then(|value| {
                let agent = value.agent()?;
                let state = self.tracker.as_ref()?.graph_state(Instant::now())?;
                (state.agent_id == agent.id() && state.captured_at == pending.captured).then_some(
                    agents::GraphObservation {
                        state,
                        kind: agent.kind(),
                    },
                )
            });
            reply.send_graph(result, observation)
        } else {
            reply.send(result)
        };
        #[cfg(not(target_os = "linux"))]
        let delivered = reply.send(result);
        if !observed || !delivered {
            #[cfg(target_os = "linux")]
            if graph {
                self.abandon_graph_observation(pending.target.graph_scope_lost());
            }
            if ordinary {
                self.clear();
            }
        }
        #[cfg(target_os = "linux")]
        if delivered && let Some(value) = display_value {
            self.activity.display.set(value);
        }
    }
    pub(super) async fn drain(&mut self) {
        self.tick(Instant::now(), true);
        if self.pending.is_some() {
            let _ = self.completed().await;
            self.pending.take();
        }
        self.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn stop_arbitrates_both_acceptance_orders_and_keeps_active_ownership_until_release() {
        let activity = Arc::new(Activity::default());
        let accepted = activity.begin().unwrap();
        activity.stop();
        assert!(activity.active());
        drop(accepted);
        assert!(!activity.active());
        assert!(matches!(activity.begin(), Err(Failure::Cancelled)));
        let stopped_first = Arc::new(Activity::default());
        stopped_first.stop();
        assert!(matches!(stopped_first.begin(), Err(Failure::Cancelled)));
        assert!(!stopped_first.active());
    }
}
