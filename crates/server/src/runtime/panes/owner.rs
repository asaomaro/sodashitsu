use super::super::lifecycle::ConnectionGrant;
#[cfg(target_os = "linux")]
use super::super::lifecycle::RunSendGate;
use super::{
    super::{Error, Result, storage::StateFiles},
    render::{Publisher, Receiver},
    snapshot::{TextSnapshot, complete},
};
#[cfg(target_os = "linux")]
use sodashitsu_agent_observation::{
    Evidence, Kind, Screen, copilot_fork_composer, detect, editable_composer, muse_fork_composer,
};
use sodashitsu_pty::{ExitObserver, ExitReport, Geometry, InputError, Limits, Pty, SpawnSpec};
#[cfg(target_os = "linux")]
use sodashitsu_pty::{InputGate, InputWrite};
use sodashitsu_terminal::{
    CellPixels, LiveConfig, LiveSession, QueryContext, ResponseRole, render::RenderBudget,
};
use std::{
    collections::VecDeque,
    sync::Arc,
    time::{Duration, Instant},
};
use tokio::{
    sync::{Semaphore, mpsc, oneshot, watch},
    task::JoinHandle,
};
#[cfg(target_os = "linux")]
mod agent_start;
pub(in crate::runtime) mod observation;
#[cfg(target_os = "linux")]
pub(in crate::runtime) use observation::{GraphDeliveryProof, PinnedActor};

pub(super) struct FinalPane {
    pub terminal: Option<LiveSession>,
    pub exit: ExitReport,
    pub error: Option<&'static str>,
    pub owner_joined: bool,
    pub render_sequence: u64,
}
enum Control {
    BindTheme(ThemeBinding),
    AutoResumeInput(Vec<u8>),
    #[cfg(all(test, target_os = "linux"))]
    InternalStop(oneshot::Sender<()>),
    #[cfg(all(test, target_os = "linux"))]
    GraphForTest(oneshot::Sender<Option<sodashitsu_agent_observation::GraphState>>),
    #[cfg(all(test, target_os = "linux"))]
    GraphicsForTest(oneshot::Sender<(Option<Instant>, Option<Instant>)>),
    #[cfg(all(test, target_os = "linux"))]
    PauseReadForTest(bool, oneshot::Sender<()>),
    Agent(crate::runtime::agents::Job),
    #[cfg(target_os = "linux")]
    DisplaySeen {
        grant: ConnectionGrant,
        source: super::Source,
        binding: BindingRun,
        pane: sodashitsu_protocol::agent_display::Pane,
        instance: uuid::Uuid,
        sequence: u64,
        reply: oneshot::Sender<Result<()>>,
    },
    #[cfg(target_os = "linux")]
    GraphDeliveryTake(
        Arc<crate::runtime::panes::GraphDeliveryProof>,
        uuid::Uuid,
        oneshot::Sender<Option<(Kind, PinnedActor, Arc<RunSendGate>, u64)>>,
    ),
    #[cfg(target_os = "linux")]
    NoticeActor(
        uuid::Uuid,
        Kind,
        oneshot::Sender<Option<(PinnedActor, Arc<RunSendGate>)>>,
    ),
    #[cfg(target_os = "linux")]
    DesktopActor(
        uuid::Uuid,
        Kind,
        sodashitsu_pty::ProcessImage,
        Instant,
        oneshot::Sender<Option<(uuid::Uuid, PinnedActor)>>,
    ),
    #[cfg(target_os = "linux")]
    DesktopCandidate(uuid::Uuid, Kind, oneshot::Sender<Option<PinnedActor>>),
    #[cfg(target_os = "linux")]
    GraphTail(GraphTail),
    #[cfg(target_os = "linux")]
    RemoteGraphTail(RemoteGraphTail),
    #[cfg(target_os = "linux")]
    MixedGraphTail(MixedGraphTail),
    #[cfg(target_os = "linux")]
    AgentKeys(AgentKeyInput),
    #[cfg(target_os = "linux")]
    ForkInput(super::hub::fork_child::ForkInput),
    #[cfg(target_os = "linux")]
    StartInput(agent_start::StartInput),
    #[cfg(target_os = "linux")]
    ApprovalPin(
        Arc<super::GraphWrite>,
        Kind,
        oneshot::Sender<Option<PinnedActor>>,
    ),
    #[cfg(target_os = "linux")]
    ApprovalReply(ApprovalInput),
    #[cfg(target_os = "linux")]
    RemoteApprovalReply(RemoteApprovalInput),
    Info(oneshot::Sender<Result<TextSnapshot>>),
    #[cfg(target_os = "linux")]
    PrepareHandoff(oneshot::Sender<Result<(sodashitsu_pty::HandoffFd, String)>>),
    #[cfg(target_os = "linux")]
    ResumeHandoff,
    Observe(oneshot::Sender<Result<Receiver>>),
    Input(ConnectionGrant, Vec<u8>, oneshot::Sender<Result<usize>>),
    #[cfg(target_os = "linux")]
    PromptInput(PromptInput),
    Resize(ConnectionGrant, Geometry, oneshot::Sender<Result<bool>>),
    #[cfg(target_os = "linux")]
    Grid(
        ConnectionGrant,
        uuid::Uuid,
        super::GridAction,
        oneshot::Sender<Result<(&'static str, u64)>>,
    ),
}
#[cfg(target_os = "linux")]
struct GraphTail {
    scope: Arc<super::GraphWrite>,
    lines: usize,
    kind: Kind,
    reply: oneshot::Sender<Result<GraphMaterial>>,
}

#[cfg(target_os = "linux")]
struct MixedGraphTail {
    proof: Arc<crate::runtime::panes::GraphDeliveryProof>,
    scope: Arc<super::graph_delivery::mixed_authority::MixedWrite>,
    prepare_approval: bool,
    lines: usize,
    kind: Kind,
    reply: oneshot::Sender<Result<super::hub::graph_remote_input::RemoteTailMaterial>>,
}

#[cfg(target_os = "linux")]
struct RemoteGraphTail {
    proof: Arc<crate::runtime::panes::GraphDeliveryProof>,
    scope: Arc<super::hub::graph_remote_input::RemoteSourceAuthority>,
    prepare_approval: bool,
    lines: usize,
    kind: Kind,
    reply: oneshot::Sender<Result<super::hub::graph_remote_input::RemoteTailMaterial>>,
}

#[cfg(target_os = "linux")]
pub(super) struct GraphMaterial {
    pub lines: Vec<String>,
    scope: Arc<super::GraphWrite>,
    source: observation::PinnedActor,
    output: Option<sodashitsu_pty::OutputStamp>,
    reply_revision: Option<u64>,
}

#[cfg(target_os = "linux")]
#[derive(Clone)]
pub(super) struct ApprovalSource {
    pub stamp: sodashitsu_pty::OutputStamp,
    pub revision: u64,
}

#[cfg(target_os = "linux")]
impl GraphMaterial {
    pub(super) fn approval_source(&self) -> Option<ApprovalSource> {
        Some(ApprovalSource {
            stamp: self.output.clone()?,
            revision: self.reply_revision?,
        })
    }
}

#[cfg(target_os = "linux")]
pub(super) struct ApprovalInput {
    pub scope: Arc<super::GraphWrite>,
    pub authority: ApprovalSource,
    pub source_kind: Kind,
    pub recipient: PinnedActor,
    pub context: Arc<crate::runtime::agents::Context>,
    pub byte: u8,
    pub current: Arc<InputGate>,
    pub reply: oneshot::Sender<Result<sodashitsu_pty::PendingInput>>,
}

#[cfg(target_os = "linux")]
pub(super) enum ApprovalSourceScope {
    Remote(Arc<super::hub::graph_remote_input::RemoteSourceAuthority>),
    Mixed(
        Arc<super::graph_delivery::remote_pair::RemoteApprovalWrite>,
        Arc<RunSendGate>,
    ),
}
#[cfg(target_os = "linux")]
impl ApprovalSourceScope {
    pub fn with_current<T>(&self, f: impl FnOnce() -> T) -> Option<T> {
        match self {
            Self::Remote(scope) => scope.with_current(f),
            Self::Mixed(scope, attempt) => attempt.while_open(|| scope.with_current(f)).flatten(),
        }
    }
    pub fn deadline(&self) -> Instant {
        match self {
            Self::Remote(scope) => scope.deadline,
            Self::Mixed(scope, _) => scope.deadline,
        }
    }
    pub fn manual_input(&self) -> Option<u64> {
        match self {
            Self::Remote(scope) => Some(scope.binding.run().manual_input_generation()),
            Self::Mixed(scope, _) => Some(
                scope
                    .mixed_scope()?
                    .local
                    .graph_selection()?
                    .run()
                    .manual_input_generation(),
            ),
        }
    }
    pub fn request(&self) -> Option<sodashitsu_agent_observation::Request> {
        match self {
            Self::Remote(scope) => Some(scope.selection.request()),
            Self::Mixed(scope, _) => Some(scope.mixed_scope()?.local.request()),
        }
    }
}
#[cfg(target_os = "linux")]
pub(super) struct RemoteApprovalInput {
    pub scope: ApprovalSourceScope,
    pub authority: super::hub::graph_remote_input::PreparedApprovalSource,
    pub source: PinnedActor,
    pub context: Arc<crate::runtime::agents::Context>,
    pub byte: u8,
    pub current: Arc<InputGate>,
    pub reply: oneshot::Sender<Result<sodashitsu_pty::PendingInput>>,
}

#[cfg(target_os = "linux")]
pub(super) struct ApprovalRecipient(mpsc::WeakSender<Control>);

#[cfg(target_os = "linux")]
impl ApprovalRecipient {
    pub(super) async fn pin(
        &self,
        scope: Arc<super::GraphWrite>,
        kind: Kind,
    ) -> Result<PinnedActor> {
        let (reply, received) = oneshot::channel();
        self.0
            .upgrade()
            .ok_or(Error::Conflict)?
            .try_send(Control::ApprovalPin(scope, kind, reply))
            .map_err(control_error)?;
        received
            .await
            .map_err(|_| Error::Closed)?
            .ok_or(Error::Conflict)
    }
}

#[cfg(target_os = "linux")]
#[derive(Clone)]
pub(super) enum PromptAuthority {
    Operator(Arc<super::PromptScope>),
    Local {
        checked: Option<super::hub::agent_keys::CheckedPrompt>,
        binding: super::BindingScope,
        grant: ConnectionGrant,
        actor_gate: Arc<RunSendGate>,
        proof: PinnedActor,
        agent_id: uuid::Uuid,
        manual_input: u64,
        deadline: Instant,
        text: Arc<str>,
    },
    Desktop {
        authority: Arc<super::hub::desktop_conversation::Authority>,
        proof: PinnedActor,
        text: Arc<str>,
    },
    Supervision {
        scope: Arc<super::graph_delivery::SupervisionWrite>,
        text: Arc<str>,
    },
    Graph {
        scope: Arc<super::GraphWrite>,
        text: Arc<str>,
        source: observation::PinnedActor,
        output: Option<sodashitsu_pty::OutputStamp>,
    },
    MixedGraph {
        proof: Arc<crate::runtime::panes::GraphDeliveryProof>,
        scope: Arc<super::graph_delivery::mixed_authority::MixedWrite>,
        text: Arc<str>,
        recipient_capture: Option<Arc<std::sync::OnceLock<PinnedActor>>>,
    },
    RemoteGraph {
        scope: Arc<super::hub::graph_remote_input::RemoteInputAuthority>,
        text: Arc<str>,
    },
    ForkNotice {
        grant: ConnectionGrant,
        attachment: Option<crate::runtime::bridge::realm::WeakActor>,
        run: BindingRun,
        text: Arc<str>,
        deadline: Instant,
        manual_input: u64,
        proof: PinnedActor,
        report: Option<super::BindingScope>,
    },
    Notification {
        authority: Arc<super::notifications::NotificationWrite>,
        text: Arc<str>,
    },
}

#[cfg(target_os = "linux")]
impl PromptAuthority {
    pub(super) fn graph(material: GraphMaterial, text: Arc<str>) -> Self {
        Self::Graph {
            scope: material.scope,
            text,
            source: material.source,
            output: material.output,
        }
    }

    fn verified_target(
        &self,
        observation: &observation::Observation,
        actor: Option<&super::PromptActor>,
    ) -> bool {
        match self {
            Self::Operator(_) => true,
            Self::Local {
                proof, agent_id, ..
            } => actor.is_some_and(|actor| actor.id == *agent_id) && proof.current(),
            Self::Desktop { proof, .. } => actor.is_some() && proof.current(),
            Self::Notification { authority, .. } => authority.actor(actor),
            Self::MixedGraph { scope, .. } => {
                actor.is_some_and(|actor| actor.id == scope.local_actor.agent_id)
                    && scope
                        .local
                        .graph_selection()
                        .is_some_and(|selection| observation.is_graph_owner(selection))
            }
            Self::RemoteGraph { scope, .. } => {
                actor.is_some_and(|actor| actor.id == scope.agent_id)
                    && observation.is_graph_owner(&scope.selection)
                    && scope.pinned.current()
            }
            Self::ForkNotice { report, .. } => actor.is_some_and(|actor| {
                use sodashitsu_protocol::agent_report::{Engine, ReportedEngine, State};
                match report {
                    None => actor.kind == Kind::Claude,
                    Some(report) => matches!(
                        (report.check_report(), actor.kind),
                        (
                            Ok(State::Reported {
                                engine: ReportedEngine::Core(Engine::Codex),
                                ..
                            }),
                            Kind::Codex
                        ) | (
                            Ok(State::Reported {
                                engine: ReportedEngine::Muse,
                                ..
                            }),
                            Kind::Muse
                        ) | (
                            Ok(State::Reported {
                                engine: ReportedEngine::Copilot,
                                ..
                            }),
                            Kind::Copilot
                        )
                    ),
                }
            }),
            Self::Supervision { scope, .. } => {
                actor.is_some_and(|actor| actor.id == scope.actor())
                    && scope
                        .selection()
                        .is_some_and(|selection| observation.is_graph_owner(selection))
            }
            Self::Graph { scope, source, .. } => {
                let destination = super::GraphEndpoint::Destination;
                scope
                    .selection(destination)
                    .is_some_and(|selection| observation.is_graph_owner(selection))
                    && actor.is_some_and(|actor| actor.id == scope.actor(destination).agent_id)
                    && source.current()
            }
        }
    }

    fn graph_source(&self) -> Option<&observation::PinnedActor> {
        match self {
            Self::Operator(_)
            | Self::Local { .. }
            | Self::Desktop { .. }
            | Self::Supervision { .. }
            | Self::ForkNotice { .. }
            | Self::Notification { .. }
            | Self::RemoteGraph { .. }
            | Self::MixedGraph { .. } => None,
            Self::Graph { source, .. } => Some(source),
        }
    }

    fn with_source_output<T>(&self, write: impl FnOnce() -> T) -> Option<T> {
        match self {
            Self::Graph {
                output: Some(output),
                ..
            } => output.with_current(write),
            _ => Some(write()),
        }
    }

    fn graph_scope(&self) -> Option<&Arc<super::GraphWrite>> {
        match self {
            Self::Operator(_)
            | Self::Local { .. }
            | Self::Desktop { .. }
            | Self::Supervision { .. }
            | Self::ForkNotice { .. }
            | Self::Notification { .. }
            | Self::RemoteGraph { .. }
            | Self::MixedGraph { .. } => None,
            Self::Graph { scope, .. } => Some(scope),
        }
    }

    fn protected_text(&self) -> Option<&str> {
        match self {
            Self::Operator(scope) => scope.scheduled_text(),
            Self::Graph { text, .. }
            | Self::Desktop { text, .. }
            | Self::Local { text, .. }
            | Self::Supervision { text, .. }
            | Self::ForkNotice { text, .. }
            | Self::Notification { text, .. }
            | Self::RemoteGraph { text, .. }
            | Self::MixedGraph { text, .. } => Some(text),
        }
    }

    fn check(&self) -> Result<()> {
        if let Self::Operator(scope) = self {
            return scope.check();
        }
        self.with_current(|| ()).ok_or(Error::Conflict)
    }

    fn with_current<T>(&self, write: impl FnOnce() -> T) -> Option<T> {
        match self {
            Self::Operator(scope) => scope.with_current(write),
            Self::Local {
                binding,
                checked,
                grant,
                actor_gate,
                proof,
                manual_input,
                deadline,
                ..
            } if checked.is_some() => {
                let checked = checked.as_ref()?;
                binding
                    .publish_prompt_checked(
                        grant,
                        checked.target.workspace_id,
                        checked.target.pane_id,
                        checked.tab_id,
                        &checked.project_dir,
                        || {
                            Ok(actor_gate
                                .while_open(|| {
                                    if binding.run().manual_input_generation() != *manual_input
                                        || Instant::now() >= *deadline
                                        || !binding.matches_reported_actor(proof)
                                    {
                                        return None;
                                    }
                                    checked.context.names.with_assigned(
                                        checked.target,
                                        checked.kind,
                                        checked.name,
                                        write,
                                    )
                                })
                                .flatten())
                        },
                    )
                    .ok()
                    .flatten()
            }
            Self::Local {
                binding,
                grant,
                actor_gate,
                proof,
                manual_input,
                deadline,
                ..
            } => binding
                .publish_run(grant, None, || {
                    Ok(actor_gate
                        .while_open(|| {
                            // write_ready holds InputGate; manual enqueue takes its own
                            // mutex before InputGate, so only read the generation here.
                            (binding.run().manual_input_generation() == *manual_input
                                && Instant::now() < *deadline
                                && proof.current())
                            .then(write)
                        })
                        .flatten())
                })
                .ok()
                .flatten(),
            Self::Desktop { authority, .. } => authority.with_current(write),
            Self::Notification { authority, .. } => authority.current().then(write),
            Self::RemoteGraph { scope, .. } => scope.with_current(write),
            Self::MixedGraph { scope, .. } => scope.write_if_current(write),
            Self::Graph { scope, .. } => scope.write_if_current(write),
            Self::Supervision { scope, .. } => scope.with_current(write),
            Self::ForkNotice {
                grant,
                attachment,
                run,
                deadline,
                manual_input,
                report,
                proof,
                ..
            } => {
                if let Some(report) = report {
                    report
                        .publish_report(grant, attachment.as_ref(), || {
                            Ok((Instant::now() < *deadline
                                && *manual_input == run.manual_input_generation()
                                && report.matches_reported_actor(proof))
                            .then(write))
                        })
                        .ok()
                        .flatten()
                } else {
                    grant
                        .publish_with_attachment(attachment.as_ref(), || {
                            run.while_current(|| {
                                (Instant::now() < *deadline
                                    && *manual_input == run.manual_input_generation())
                                .then(write)
                            })
                            .flatten()
                        })
                        .ok()
                        .flatten()
                }
            }
        }
    }

    #[cfg(test)]
    fn graph_prompt(&self) -> bool {
        matches!(
            self,
            Self::Graph { .. }
                | Self::MixedGraph { .. }
                | Self::RemoteGraph { .. }
                | Self::Supervision { .. }
                | Self::ForkNotice { .. }
        )
    }
}

#[cfg(target_os = "linux")]
pub(super) struct PromptInput {
    pub scope: PromptAuthority,
    pub current: Arc<InputGate>,
    pub notice: Option<super::notifications::WaitingNotice>,
    pub observed: Option<super::PromptActor>,
    pub bytes: Vec<u8>,
    pub deadline: Instant,
    pub verify: std::pin::Pin<Box<dyn std::future::Future<Output = Result<()>> + Send>>,
    pub reply: oneshot::Sender<Result<sodashitsu_pty::PendingInput>>,
}
#[cfg(target_os = "linux")]
impl PromptInput {
    fn reply_with(self, result: Result<sodashitsu_pty::PendingInput>) {
        let _ = self.reply.send(result);
    }
}

#[cfg(target_os = "linux")]
pub(super) struct AgentKeyInput {
    pub target: sodashitsu_protocol::agent_keys::Target,
    pub binding: super::BindingScope,
    pub grant: ConnectionGrant,
    pub kind: Kind,
    pub context: Arc<crate::runtime::agents::Context>,
    pub keys: sodashitsu_protocol::agent_keys::KeySequence,
    pub current: Arc<InputGate>,
    pub deadline: Instant,
    pub reply: oneshot::Sender<Result<sodashitsu_pty::PendingInput>>,
}

#[cfg(target_os = "linux")]
impl AgentKeyInput {
    fn reply_with(self, result: Result<sodashitsu_pty::PendingInput>) {
        let _ = self.reply.send(result);
    }
}

struct OwnerControls {
    receiver: mpsc::Receiver<Control>,
    finished: watch::Sender<Option<Result<ExitReport>>>,
    #[cfg(target_os = "linux")]
    send_gate: Arc<RunSendGate>,
}

impl OwnerControls {
    fn close(&mut self) {
        // Closing the inbox invalidates the run before the owner drains its
        // requests or waits for the child to be reaped.
        #[cfg(target_os = "linux")]
        self.send_gate.close();
        self.receiver.close();
    }

    async fn recv(&mut self) -> Option<Control> {
        self.receiver.recv().await
    }

    fn publish_exit(&mut self, result: &Result<FinalPane>) {
        self.close();
        self.finished.send_replace(Some(
            result
                .as_ref()
                .map(|pane| pane.exit.clone())
                .map_err(|error| *error),
        ));
    }
}

impl Drop for OwnerControls {
    fn drop(&mut self) {
        self.close();
    }
}

pub(super) struct Handle {
    #[cfg(target_os = "linux")]
    send_gate: Arc<RunSendGate>,
    #[cfg(target_os = "linux")]
    directory_probe: sodashitsu_pty::ObservationProbe,
    #[cfg(target_os = "linux")]
    directory_hint: sodashitsu_terminal::CwdReader,
    activity: Arc<observation::Activity>,
    completed: watch::Receiver<Option<Result<ExitReport>>>,
    pid: u32,
    send: mpsc::Sender<Control>,
    stop: watch::Sender<bool>,
    task: Option<JoinHandle<Result<FinalPane>>>,
    lease: Option<JoinHandle<Result<ExitReport>>>,
    observer: ExitObserver,
}
#[cfg(target_os = "linux")]
#[derive(Clone)]
pub(in crate::runtime) struct BindingRun {
    pub(in crate::runtime) send_gate: Arc<RunSendGate>,
    stop: watch::Receiver<bool>,
    completed: watch::Receiver<Option<Result<ExitReport>>>,
    control: mpsc::WeakSender<Control>,
    activity: Arc<observation::Activity>,
}
#[cfg(target_os = "linux")]
impl BindingRun {
    /// Resolve a fresh tracker identity to the stable dedicated identity and
    /// physical proof, inside the owner and the manual-input gate.
    pub(in crate::runtime) async fn desktop_actor(
        &self,
        tracker_id: uuid::Uuid,
        kind: Kind,
        context: &crate::runtime::agents::Context,
        deadline: Instant,
    ) -> Option<(uuid::Uuid, PinnedActor, Instant)> {
        let (reply, receive) = oneshot::channel();
        self.control
            .upgrade()?
            .try_send(Control::DesktopCandidate(tracker_id, kind, reply))
            .ok()?;
        let candidate = receive.await.ok().flatten()?;
        let deadline = deadline.min(candidate.expires);
        let verified_at = context
            .confirm_image(candidate.image.clone(), deadline)
            .await?;
        let (reply, receive) = oneshot::channel();
        self.control
            .upgrade()?
            .try_send(Control::DesktopActor(
                tracker_id,
                kind,
                candidate.image,
                verified_at,
                reply,
            ))
            .ok()?;
        receive
            .await
            .ok()
            .flatten()
            .map(|(id, actor)| (id, actor, verified_at))
    }

    #[cfg(target_os = "linux")]
    pub(super) async fn graph_delivery_take(
        &self,
        proof: Arc<crate::runtime::panes::GraphDeliveryProof>,
        agent: uuid::Uuid,
    ) -> Option<(Kind, PinnedActor, Arc<RunSendGate>, u64)> {
        let (reply, receive) = oneshot::channel();
        self.control
            .upgrade()?
            .try_send(Control::GraphDeliveryTake(proof, agent, reply))
            .ok()?;
        receive.await.ok().flatten()
    }
    pub(super) async fn notice_actor(
        &self,
        id: uuid::Uuid,
        kind: Kind,
    ) -> Option<(PinnedActor, Arc<RunSendGate>)> {
        let (reply, receive) = oneshot::channel();
        self.control
            .upgrade()?
            .try_send(Control::NoticeActor(id, kind, reply))
            .ok()?;
        receive.await.ok().flatten()
    }
    pub(super) fn manual_input(&self) -> bool {
        self.manual_input_generation() != 0
    }

    pub(in crate::runtime) fn manual_input_generation(&self) -> u64 {
        self.activity
            .manual_input
            .load(std::sync::atomic::Ordering::Acquire)
    }

    pub(in crate::runtime) fn lock_manual_input_generation(
        &self,
        generation: u64,
    ) -> Option<impl Drop + '_> {
        let guard = self.activity.manual_input_gate.lock().ok()?;
        (self.manual_input_generation() == generation).then_some(guard)
    }

    pub(in crate::runtime) fn with_manual_input_generation<T>(
        &self,
        generation: u64,
        effect: impl FnOnce() -> T,
    ) -> Option<T> {
        let _guard = self.activity.manual_input_gate.lock().ok()?;
        (self.manual_input_generation() == generation).then(effect)
    }

    #[cfg(test)]
    pub(super) fn take_fork_receipt_omission(&self) -> bool {
        self.activity
            .omit_fork_receipt
            .swap(false, std::sync::atomic::Ordering::AcqRel)
    }

    pub(super) fn fork_input(&self, input: super::hub::fork_child::ForkInput) -> Result<()> {
        self.control
            .upgrade()
            .ok_or(Error::Closed)?
            .try_send(Control::ForkInput(input))
            .map_err(control_error)
    }

    pub(super) fn notification_input(&self, input: PromptInput) -> Result<()> {
        self.control
            .upgrade()
            .ok_or(Error::Closed)?
            .try_send(Control::PromptInput(input))
            .map_err(control_error)
    }

    #[cfg(test)]
    pub(in crate::runtime) async fn fork_notice(
        &self,
        grant: ConnectionGrant,
        actor: super::PromptActor,
        proof: PinnedActor,
        manual_input: u64,
        text: Arc<str>,
        deadline: Instant,
    ) -> InputWrite {
        self.fork_notice_with_report(
            grant,
            None,
            actor,
            proof,
            manual_input,
            text,
            deadline,
            None,
        )
        .await
    }

    #[allow(clippy::too_many_arguments)]
    pub(in crate::runtime) async fn fork_notice_with_report(
        &self,
        grant: ConnectionGrant,
        attachment: Option<crate::runtime::bridge::realm::WeakActor>,
        actor: super::PromptActor,
        proof: PinnedActor,
        manual_input: u64,
        text: Arc<str>,
        deadline: Instant,
        report: Option<super::BindingScope>,
    ) -> InputWrite {
        let Some(control) = self.control.upgrade() else {
            return InputWrite::Unwritten;
        };
        let deadline = deadline.min(Instant::now() + super::hub::prompt_input::WRITE_TIME);
        if Instant::now() >= deadline
            || grant
                .publish_with_attachment(attachment.as_ref(), || ())
                .is_err()
            || !self.is_current()
            || manual_input != self.manual_input_generation()
        {
            return InputWrite::Unwritten;
        }
        let (reply, result) = oneshot::channel();
        let current = Arc::<InputGate>::default();
        let mut bytes = text.as_bytes().to_vec();
        bytes.extend_from_slice(PROMPT_ENTER);
        let input = PromptInput {
            scope: PromptAuthority::ForkNotice {
                grant,
                attachment,
                run: self.clone(),
                text,
                deadline,
                manual_input,
                proof,
                report,
            },
            current: current.clone(),
            notice: None,
            observed: Some(actor),
            bytes,
            deadline,
            verify: Box::pin(async { Ok(()) }),
            reply,
        };
        if control.try_send(Control::PromptInput(input)).is_err() {
            return InputWrite::Unwritten;
        }
        let completed = async {
            match result.await {
                Ok(Ok(pending)) => {
                    let expected = pending.expected_bytes();
                    match pending.wait().await {
                        InputWrite::Written(bytes) if bytes != expected => InputWrite::Unknown,
                        completed => completed,
                    }
                }
                Ok(Err(_)) => InputWrite::Unwritten,
                Err(_) => InputWrite::Unknown,
            }
        };
        // The PTY stops at deadline. Allow its tracked write to return the accepted prefix.
        const RECEIPT_GRACE: Duration = Duration::from_millis(250);
        match tokio::time::timeout_at((deadline + RECEIPT_GRACE).into(), completed).await {
            Ok(outcome) => outcome,
            Err(_) => {
                current.revoke();
                InputWrite::Unknown
            }
        }
    }
    pub(in crate::runtime) async fn ended(&self) {
        let mut stop = self.stop.clone();
        let mut completed = self.completed.clone();
        if !self.is_current() {
            return;
        }
        tokio::select! {
            _ = self.send_gate.ended() => {}
            _ = stop.wait_for(|stopping| *stopping) => {}
            _ = completed.wait_for(Option::is_some) => {}
        }
    }

    pub(in crate::runtime) fn is_current(&self) -> bool {
        self.while_current(|| ()).is_some()
    }

    pub(in crate::runtime) fn while_current<T>(&self, effect: impl FnOnce() -> T) -> Option<T> {
        let _guard = self.lock_current()?;
        Some(effect())
    }

    pub(in crate::runtime) fn lock_current(&self) -> Option<impl Drop + '_> {
        let guard = self.send_gate.lock_open()?;
        self.is_live().then_some(guard)
    }

    fn is_live(&self) -> bool {
        self.stop.has_changed().is_ok()
            && !*self.stop.borrow()
            && self.completed.has_changed().is_ok()
            && self.completed.borrow().is_none()
            && self
                .control
                .upgrade()
                .is_some_and(|sender| !sender.is_closed())
    }
}
/// Proof issued by the running owner of a selected local pane.
#[cfg(target_os = "linux")]
#[derive(Clone)]
pub(in crate::runtime) struct GraphSelection {
    request: sodashitsu_agent_observation::Request,
    run: BindingRun,
    activity: Arc<observation::Activity>,
    generation: observation::GraphGeneration,
}

#[cfg(target_os = "linux")]
impl GraphSelection {
    pub(in crate::runtime) fn request(&self) -> sodashitsu_agent_observation::Request {
        self.request
    }

    pub(in crate::runtime) fn current(&self) -> bool {
        self.run.is_current() && self.activity.graph_generation() == self.generation
    }

    pub(in crate::runtime) fn with_observation<T>(
        &self,
        expected: sodashitsu_agent_observation::GraphState,
        publish: impl FnOnce() -> T,
    ) -> Option<T> {
        let _run = self.run.lock_current()?;
        let _observation = self
            .activity
            .graph_exact(self.generation, expected, Instant::now())?;
        Some(publish())
    }

    pub(super) fn run(&self) -> &BindingRun {
        &self.run
    }

    pub(super) fn owner_revision(&self) -> u64 {
        self.activity.revision()
    }

    pub(in crate::runtime) fn lock_observed(
        &self,
        agent: uuid::Uuid,
        cause: Option<sodashitsu_domain::graph_links::trigger::Cause>,
        now: Instant,
    ) -> Option<impl Drop + '_> {
        self.activity
            .graph_observed(self.generation, agent, cause, now)
    }
}

#[cfg(all(test, target_os = "linux"))]
pub(super) struct GraphReceiptPause {
    ready: oneshot::Sender<()>,
    release: oneshot::Receiver<()>,
    revoke_before_write: bool,
}

#[cfg(all(test, target_os = "linux"))]
pub(super) type ForkRetirementPause = (oneshot::Sender<()>, oneshot::Receiver<()>);

#[cfg(all(test, target_os = "linux"))]
pub(in crate::runtime) struct GraphOwnerProbe {
    pub run: uuid::Uuid,
    activity: Arc<observation::Activity>,
    control: mpsc::WeakSender<Control>,
    probe: sodashitsu_pty::ObservationProbe,
}

#[cfg(all(test, target_os = "linux"))]
impl GraphOwnerProbe {
    pub fn output_sequence(&self) -> Option<u64> {
        self.probe.output_sequence().ok()
    }

    pub fn selection(&self) -> (u64, bool) {
        self.activity.graph_for_test()
    }

    pub fn omit_next_graph_receipt(&self) {
        self.activity
            .omit_graph_receipt
            .store(true, std::sync::atomic::Ordering::Release);
    }

    pub fn omit_next_fork_receipt(&self) {
        self.activity
            .omit_fork_receipt
            .store(true, std::sync::atomic::Ordering::Release);
    }

    pub fn pause_next_fork_retirement(&self) -> (oneshot::Receiver<()>, oneshot::Sender<()>) {
        let (entered, reached) = oneshot::channel();
        let (resume, release) = oneshot::channel();
        assert!(
            self.activity
                .fork_retirement_pause
                .lock()
                .unwrap()
                .replace((entered, release))
                .is_none()
        );
        (reached, resume)
    }

    pub async fn pause_read_for_test(&self, pause: bool) {
        let (reply, received) = oneshot::channel();
        self.control
            .upgrade()
            .unwrap()
            .send(Control::PauseReadForTest(pause, reply))
            .await
            .unwrap();
        received.await.unwrap();
    }

    pub fn pause_next_graph_receipt(
        &self,
        revoke_before_write: bool,
    ) -> (oneshot::Receiver<()>, oneshot::Sender<()>) {
        let (ready, entered) = oneshot::channel();
        let (resume, release) = oneshot::channel();
        let pause = GraphReceiptPause {
            ready,
            release,
            revoke_before_write,
        };
        assert!(
            self.activity
                .graph_receipt_pause
                .lock()
                .unwrap()
                .replace(pause)
                .is_none()
        );
        (entered, resume)
    }

    pub async fn state(&self) -> Option<sodashitsu_agent_observation::GraphState> {
        let (reply, receive) = oneshot::channel();
        self.control
            .upgrade()?
            .try_send(Control::GraphForTest(reply))
            .ok()?;
        tokio::time::timeout(Duration::from_secs(2), receive)
            .await
            .ok()?
            .ok()?
    }
}

impl Handle {
    #[cfg(target_os = "linux")]
    pub(super) fn take_resume_candidate(&self) -> Option<observation::ResumeCandidate> {
        self.activity.take_resume()
    }
    #[cfg(target_os = "linux")]
    pub(super) fn invalidate_resume_candidate(&self) {
        self.activity.invalidate_resume();
    }
    #[cfg(target_os = "linux")]
    pub(super) fn resume_epoch(&self) -> u64 {
        self.activity.resume_epoch()
    }
    #[cfg(all(test, target_os = "linux"))]
    pub(in crate::runtime::panes) fn internal_stop_for_test(&self, reply: oneshot::Sender<()>) {
        self.send
            .try_send(Control::InternalStop(reply))
            .unwrap_or_else(|_| panic!("private owner closed"));
    }
    #[cfg(all(test, target_os = "linux"))]
    pub(in crate::runtime::panes) fn abort_for_test(&self) {
        self.task.as_ref().unwrap().abort();
    }
    pub(super) fn observing(&self) -> bool {
        self.activity.active()
    }

    #[cfg(all(test, target_os = "linux"))]
    pub(super) fn graph_for_test(&self, run: uuid::Uuid) -> GraphOwnerProbe {
        GraphOwnerProbe {
            run,
            activity: self.activity.clone(),
            control: self.send.downgrade(),
            probe: self.directory_probe.clone(),
        }
    }

    #[cfg(target_os = "linux")]
    pub(super) fn watch_graph(&self, enabled: bool) {
        self.activity.watch_graph(enabled);
    }
    #[cfg(target_os = "linux")]
    pub(super) fn bind_graph_run(&self, pane: uuid::Uuid, run: uuid::Uuid) {
        self.activity.bind_graph_run(pane, run);
    }

    #[cfg(target_os = "linux")]
    pub(super) fn graph_selection(
        &self,
        request: sodashitsu_agent_observation::Request,
    ) -> Option<GraphSelection> {
        let generation = self.activity.graph_generation();
        (generation.enabled()
            && self.activity.matches_graph_run(request)
            && self.accepts_invocation())
        .then(|| GraphSelection {
            request,
            run: self.binding_run(),
            activity: self.activity.clone(),
            generation,
        })
    }

    pub(super) fn completion(&self) -> watch::Receiver<Option<Result<ExitReport>>> {
        self.completed.clone()
    }
    #[cfg(all(test, target_os = "linux"))]
    pub(in crate::runtime::panes) fn exit_observer_for_test(&self) -> ExitObserver {
        self.observer.clone()
    }
    pub(in crate::runtime::panes) fn observe_agent(&self, job: crate::runtime::agents::Job) {
        if let Err(error) = self.send.try_send(Control::Agent(job)) {
            let (job, reason) = match error {
                mpsc::error::TrySendError::Full(Control::Agent(job)) => {
                    (job, crate::runtime::agents::Failure::Busy)
                }
                mpsc::error::TrySendError::Closed(Control::Agent(job)) => {
                    (job, crate::runtime::agents::Failure::Cancelled)
                }
                _ => unreachable!(),
            };
            job.reject(reason);
        }
    }
    #[cfg(target_os = "linux")]
    pub(super) fn graph_display_for(
        &self,
        graph: sodashitsu_agent_observation::GraphState,
        kind: Kind,
    ) -> Option<sodashitsu_agent_observation::DisplayState> {
        let receiver = self.activity.display_watch();
        let value = *receiver.borrow();
        match value {
            observation::DisplayValue::Observed(display, _)
                if display.captured_at == graph.captured_at
                    && display.agent.id() == graph.agent_id
                    && display.agent.kind() == kind
                    && display.agent.evidence() == graph.evidence =>
            {
                Some(display)
            }
            _ => None,
        }
    }

    #[cfg(target_os = "linux")]
    pub(super) fn display_watch(&self) -> watch::Receiver<observation::DisplayValue> {
        self.activity.display_watch()
    }

    #[cfg(target_os = "linux")]
    pub(super) async fn display_seen(
        &self,
        grant: ConnectionGrant,
        source: super::Source,
        pane: sodashitsu_protocol::agent_display::Pane,
        instance: uuid::Uuid,
        sequence: u64,
    ) -> Result<()> {
        let (reply, received) = oneshot::channel();
        self.send
            .try_send(Control::DisplaySeen {
                grant,
                source,
                binding: self.binding_run(),
                pane,
                instance,
                sequence,
                reply,
            })
            .map_err(|_| Error::Busy)?;
        received.await.map_err(|_| Error::Closed)?
    }
    #[cfg(target_os = "linux")]
    pub(super) fn agent_keys(&self, input: AgentKeyInput) {
        if let Err(error) = self.send.try_send(Control::AgentKeys(input)) {
            let result = if matches!(error, mpsc::error::TrySendError::Full(_)) {
                Error::Busy
            } else {
                Error::Closed
            };
            if let Control::AgentKeys(input) = error.into_inner() {
                input.reply_with(Err(result));
            }
        }
    }
    pub fn pid(&self) -> u32 {
        self.pid
    }
    pub fn finished(&self) -> bool {
        self.completed.borrow().is_some() || self.task.as_ref().is_none_or(JoinHandle::is_finished)
    }
    #[cfg(target_os = "linux")]
    pub(super) fn accepts_invocation(&self) -> bool {
        !*self.stop.borrow() && !self.send.is_closed() && !self.finished()
    }
    #[cfg(target_os = "linux")]
    pub(super) fn binding_run(&self) -> BindingRun {
        BindingRun {
            send_gate: self.send_gate.clone(),
            stop: self.stop.subscribe(),
            completed: self.completed.clone(),
            control: self.send.downgrade(),
            activity: self.activity.clone(),
        }
    }
    #[cfg(target_os = "linux")]
    pub(super) fn directory_probe(&self) -> sodashitsu_pty::ObservationProbe {
        self.directory_probe.clone()
    }
    #[cfg(target_os = "linux")]
    pub(super) fn directory_hint(&self) -> Option<std::path::PathBuf> {
        self.directory_hint.get()?.local_path()
    }
    pub fn stop(&self) {
        #[cfg(target_os = "linux")]
        self.send_gate.close();
        self.activity.stop();
        self.stop.send_replace(true);
    }
    pub async fn info(&self) -> Result<TextSnapshot> {
        let (send, receive) = oneshot::channel();
        self.send
            .try_send(Control::Info(send))
            .map_err(control_error)?;
        receive.await.map_err(|_| Error::Closed)?
    }
    #[cfg(target_os = "linux")]
    pub(super) async fn prepare_handoff(&self) -> Result<(sodashitsu_pty::HandoffFd, String)> {
        let (send, receive) = oneshot::channel();
        self.send
            .try_send(Control::PrepareHandoff(send))
            .map_err(control_error)?;
        receive.await.map_err(|_| Error::Closed)?
    }
    #[cfg(target_os = "linux")]
    pub(super) fn resume_handoff(&self) {
        let _ = self.send.try_send(Control::ResumeHandoff);
    }
    pub(super) fn bind_theme(&self, theme: ThemeBinding) -> Result<()> {
        self.send
            .try_send(Control::BindTheme(theme))
            .map_err(control_error)
    }
    pub async fn observe(&self) -> Result<Receiver> {
        let (send, receive) = oneshot::channel();
        self.send
            .try_send(Control::Observe(send))
            .map_err(control_error)?;
        receive.await.map_err(|_| Error::Closed)?
    }
    #[cfg(target_os = "linux")]
    pub(super) fn request_graph_tail(
        &self,
        scope: Arc<super::GraphWrite>,
        lines: usize,
        kind: Kind,
    ) -> Result<oneshot::Receiver<Result<GraphMaterial>>> {
        let (reply, receive) = oneshot::channel();
        self.send
            .try_send(Control::GraphTail(GraphTail {
                scope,
                lines,
                kind,
                reply,
            }))
            .map_err(control_error)?;
        Ok(receive)
    }

    #[cfg(target_os = "linux")]
    pub(super) fn request_mixed_graph_tail(
        &self,
        scope: Arc<super::graph_delivery::mixed_authority::MixedWrite>,
        prepare_approval: bool,
        lines: usize,
        kind: Kind,
        proof: Arc<crate::runtime::panes::GraphDeliveryProof>,
    ) -> Result<oneshot::Receiver<Result<super::hub::graph_remote_input::RemoteTailMaterial>>> {
        let (reply, receive) = oneshot::channel();
        self.send
            .try_send(Control::MixedGraphTail(MixedGraphTail {
                proof,
                scope,
                lines,
                prepare_approval,
                kind,
                reply,
            }))
            .map_err(control_error)?;
        Ok(receive)
    }

    #[cfg(target_os = "linux")]
    pub(super) fn request_remote_graph_tail(
        &self,
        scope: Arc<super::hub::graph_remote_input::RemoteSourceAuthority>,
        prepare_approval: bool,
        lines: usize,
        kind: Kind,
        proof: Arc<crate::runtime::panes::GraphDeliveryProof>,
    ) -> Result<oneshot::Receiver<Result<super::hub::graph_remote_input::RemoteTailMaterial>>> {
        let (reply, receive) = oneshot::channel();
        self.send
            .try_send(Control::RemoteGraphTail(RemoteGraphTail {
                proof,
                scope,
                lines,
                prepare_approval,
                kind,
                reply,
            }))
            .map_err(control_error)?;
        Ok(receive)
    }

    pub async fn input(&self, grant: ConnectionGrant, bytes: Vec<u8>) -> Result<usize> {
        let (send, receive) = oneshot::channel();
        self.send
            .try_send(Control::Input(grant, bytes, send))
            .map_err(control_error)?;
        receive.await.map_err(|_| Error::Closed)?
    }

    pub(super) fn send_auto_resume(&self, bytes: Vec<u8>) {
        let send = self.send.clone();
        tokio::spawn(async move {
            tokio::time::sleep(std::time::Duration::from_millis(350)).await;
            let _ = send.try_send(Control::AutoResumeInput(bytes));
        });
    }

    pub(super) fn send_input_now(&self, bytes: Vec<u8>) -> Result<()> {
        self.send
            .try_send(Control::AutoResumeInput(bytes))
            .map_err(control_error)
    }

    #[cfg(target_os = "linux")]
    pub(super) fn approval_recipient(&self) -> ApprovalRecipient {
        ApprovalRecipient(self.send.downgrade())
    }

    #[cfg(target_os = "linux")]
    pub(super) fn approval_reply(&self, input: ApprovalInput) -> Result<()> {
        self.send
            .try_send(Control::ApprovalReply(input))
            .map_err(control_error)
    }

    #[cfg(target_os = "linux")]
    pub(super) fn remote_approval_reply(&self, input: RemoteApprovalInput) -> Result<()> {
        self.send
            .try_send(Control::RemoteApprovalReply(input))
            .map_err(control_error)
    }

    #[cfg(target_os = "linux")]
    pub(super) fn input_tracked(&self, input: PromptInput) {
        self.try_input_tracked(input);
    }

    #[cfg(target_os = "linux")]
    pub(super) fn try_input_tracked(&self, input: PromptInput) -> bool {
        if let Err(error) = self.send.try_send(Control::PromptInput(input)) {
            let reason = match &error {
                mpsc::error::TrySendError::Full(_) => Error::Busy,
                mpsc::error::TrySendError::Closed(_) => Error::Closed,
            };
            let Control::PromptInput(input) = error.into_inner() else {
                unreachable!("queued tracked input")
            };
            input.reply_with(Err(reason));
            return false;
        }
        true
    }
    pub async fn resize(&self, grant: ConnectionGrant, geometry: Geometry) -> Result<bool> {
        let (send, receive) = oneshot::channel();
        self.send
            .try_send(Control::Resize(grant, geometry, send))
            .map_err(control_error)?;
        receive.await.map_err(|_| Error::Closed)?
    }
    #[cfg(target_os = "linux")]
    pub(super) async fn grid(
        &self,
        grant: ConnectionGrant,
        id: uuid::Uuid,
        action: super::GridAction,
    ) -> Result<(&'static str, u64)> {
        let (send, receive) = oneshot::channel();
        self.send
            .try_send(Control::Grid(grant, id, action, send))
            .map_err(control_error)?;
        receive.await.map_err(|_| Error::Closed)?
    }
    pub async fn finish(&mut self) -> Result<FinalPane> {
        self.stop();
        let result = self.task.as_mut().ok_or(Error::Closed)?.await;
        self.task.take();
        // A lost owner is not proof that its child or IO were reaped.
        let report = self
            .observer
            .wait()
            .await
            .map_err(|_| Error::ShutdownIncomplete)?;
        if !report.leader_reaped {
            return Err(Error::ShutdownIncomplete);
        }
        let leased = self.lease.as_mut().ok_or(Error::ShutdownIncomplete)?.await;
        self.lease.take();
        let leased = leased.map_err(|_| Error::ShutdownIncomplete)??;
        if !complete(&report) || !complete(&leased) {
            return Err(Error::ShutdownIncomplete);
        }
        match result {
            Ok(Ok(final_pane)) => Ok(final_pane),
            _ => Ok(FinalPane {
                terminal: None,
                exit: report,
                error: Some("owner_lost"),
                owner_joined: false,
                render_sequence: 0,
            }),
        }
    }

    #[cfg(all(test, target_os = "linux"))]
    pub(super) fn take_fork_retirement_pause(&self) -> Option<ForkRetirementPause> {
        self.activity.fork_retirement_pause.lock().unwrap().take()
    }
}
impl Drop for Handle {
    fn drop(&mut self) {
        self.stop();
    }
}
fn input_error(error: InputError) -> Error {
    match error {
        InputError::Full => Error::Busy,
        InputError::TooLarge => Error::InvalidInput,
        InputError::Closed => Error::Conflict,
    }
}

fn control_error<T>(error: mpsc::error::TrySendError<T>) -> Error {
    match error {
        mpsc::error::TrySendError::Full(_) => Error::Busy,
        mpsc::error::TrySendError::Closed(_) => Error::Closed,
    }
}
struct Started {
    pty: Pty,
    observer: ExitObserver,
    lease: JoinHandle<Result<ExitReport>>,
}
/// Resource preparation is not activation and cannot create a child.
pub(super) struct ThemeBinding {
    clients: Arc<super::super::lifecycle::Clients>,
    auth: crate::auth::AuthService,
    source: super::Source,
    pane: uuid::Uuid,
    run: uuid::Uuid,
    registered: bool,
}
impl ThemeBinding {
    pub(super) fn new(
        clients: Arc<super::super::lifecycle::Clients>,
        auth: crate::auth::AuthService,
        source: super::Source,
        pane: uuid::Uuid,
        run: uuid::Uuid,
    ) -> Self {
        Self {
            clients,
            auth,
            source,
            pane,
            run,
            registered: false,
        }
    }
    fn register(&mut self) {
        if !self.registered {
            self.clients.themes.start_run(self.pane, self.run);
            self.registered = true;
        }
    }
    fn resolve(&self) -> QueryContext {
        let tab = self
            .source
            .current()
            .ok()
            .and_then(|document| {
                let mut pane_tabs = std::collections::BTreeMap::new();
                let mut selected = None;
                for tab in document
                    .snapshot()
                    .workspaces
                    .iter()
                    .flat_map(|workspace| &workspace.tabs)
                {
                    for pane in &tab.panes {
                        pane_tabs.insert(pane.id, tab.id);
                    }
                    if tab.panes.iter().any(|pane| pane.id == self.pane) {
                        selected = Some((
                            Some(tab.id),
                            tab.panes.iter().map(|pane| pane.id).collect::<Vec<_>>(),
                        ));
                    }
                }
                self.clients.themes.reconcile_tabs(&pane_tabs);
                selected
            })
            .unwrap_or_else(|| (None, vec![self.pane]));
        self.clients.themes.resolve(tab.0, &tab.1, |id| {
            self.clients.theme_connection_current(id, &self.auth)
        })
    }
}
impl Drop for ThemeBinding {
    fn drop(&mut self) {
        if self.registered {
            self.clients.themes.end_run(self.pane, self.run);
        }
    }
}
pub(super) struct PreparedStart {
    terminal: LiveSession,
    theme: Option<ThemeBinding>,
    permit: tokio::sync::OwnedSemaphorePermit,
    budget: RenderBudget,
    #[cfg(all(test, target_os = "linux"))]
    before_spawn: Option<Arc<task_tests::Gate>>,
}
pub(super) async fn prepare_start(
    slots: Arc<Semaphore>,
    budget: RenderBudget,
) -> Result<PreparedStart> {
    let terminal = LiveSession::new(
        LiveConfig::default(),
        QueryContext::default(),
        ResponseRole::Owner,
    )
    .map_err(|_| Error::Internal)?;
    let permit = slots.acquire_owned().await.map_err(|_| Error::Closed)?;
    Ok(PreparedStart {
        terminal,
        theme: None,
        permit,
        budget,
        #[cfg(all(test, target_os = "linux"))]
        before_spawn: None,
    })
}
pub(super) async fn start(
    spec: SpawnSpec,
    files: Arc<StateFiles>,
    slots: Arc<Semaphore>,
    budget: RenderBudget,
    theme: Option<ThemeBinding>,
    history_replay: Option<String>,
) -> Result<Handle> {
    let mut prepared = prepare_start(slots, budget).await?;
    if let Some(theme) = theme {
        prepared = prepared.with_theme(theme)?;
    }
    if let Some(replay) = history_replay {
        prepared = prepared.with_history_replay(&replay);
    }
    prepared.activate(spec, files, None).await
}
impl PreparedStart {
    pub(super) fn with_history_replay(mut self, text: &str) -> Self {
        let lines: Vec<&str> = text.lines().collect();
        let start = lines.len().saturating_sub(60);
        let body = lines[start..].join("\r\n");
        if !body.trim().is_empty() {
            let banner = format!("\x1b[2m{body}\r\n--- restored history ---\x1b[0m\r\n");
            let _ = self.terminal.feed(banner.as_bytes());
        }
        self
    }

    pub(super) fn with_theme(mut self, mut theme: ThemeBinding) -> Result<Self> {
        theme.register();
        self.terminal
            .update_context(theme.resolve())
            .map_err(|_| Error::Internal)?;
        self.theme = Some(theme);
        Ok(self)
    }
    /// Caller commits actual authority before this owned activation. The task
    /// launch value must travel into the real blocking syscall, never just its caller.
    pub(super) async fn activate(
        self,
        spec: SpawnSpec,
        files: Arc<StateFiles>,
        initial: Option<sodashitsu_tasks::InitialLaunch>,
    ) -> Result<Handle> {
        self.activate_checked(spec, files, initial, || Ok(())).await
    }

    pub(super) async fn activate_checked(
        self,
        spec: SpawnSpec,
        files: Arc<StateFiles>,
        initial: Option<sodashitsu_tasks::InitialLaunch>,
        verify: impl FnOnce() -> Result<()> + Send + 'static,
    ) -> Result<Handle> {
        self.activate_owned(spec, files, StartLocation::Configured(initial), verify)
            .await
    }

    /// Dedicated desktop launches require evidence captured before reaping starts.
    #[cfg(target_os = "linux")]
    pub(super) async fn activate_native_checked(
        self,
        spec: SpawnSpec,
        files: Arc<StateFiles>,
        initial: sodashitsu_tasks::InitialLaunch,
        verify: impl FnOnce() -> Result<()> + Send + 'static,
    ) -> Result<Handle> {
        self.activate_owned(spec, files, StartLocation::Native(initial), verify)
            .await
    }

    #[cfg(target_os = "linux")]
    pub(super) async fn activate_fork(
        self,
        spec: SpawnSpec,
        files: Arc<StateFiles>,
        source: super::ForkSource,
        verify: impl FnOnce() -> Result<()> + Send + 'static,
    ) -> Result<Handle> {
        self.activate_owned(spec, files, StartLocation::Fork(source), verify)
            .await
    }

    #[cfg(target_os = "linux")]
    pub(super) async fn activate_adopted(
        self,
        fd: std::os::fd::OwnedFd,
        pid: u32,
        screen: String,
        files: Arc<StateFiles>,
    ) -> Result<Handle> {
        let Self {
            mut terminal,
            theme,
            permit,
            budget,
            #[cfg(all(test, target_os = "linux"))]
                before_spawn: _,
        } = self;
        let limits = Limits {
            tracked_split_bytes: Some(
                sodashitsu_schedules::MAX_ACTION_BYTES
                    + PASTE_BEGIN.len()
                    + PASTE_END.len()
                    + PROMPT_ENTER.len(),
            ),
            ..Limits::default()
        };
        let pty = Pty::adopt(fd, pid, limits).map_err(|_| Error::SpawnFailed)?;
        if let Ok(geom) = pty.geometry()
            && geom.cols >= 2
            && geom.rows >= 1
        {
            let _ = terminal.resize(geom.cols as usize, geom.rows as usize);
        }
        drop(permit);
        if !screen.is_empty() {
            let _ = terminal.feed(screen.as_bytes());
        }
        let observer = pty.exit_observer();
        let mut independent = observer.clone();
        let guard = files;
        let lease = tokio::spawn(async move {
            let report = independent.wait().await.ok();
            retain_until_reaped(guard, report).await
        });
        let pid = pty.pid();
        let directory_probe = pty.observation_probe();
        let directory_hint = terminal.cwd_reader();
        let (send, receive) = mpsc::channel(32);
        let (stop, stopping) = watch::channel(false);
        let owned_observer = observer.clone();
        let activity = Arc::new(observation::Activity::default());
        let (finished, completed) = watch::channel(None);
        let send_gate = Arc::new(RunSendGate::default());
        let mut controls = OwnerControls {
            receiver: receive,
            finished,
            send_gate: send_gate.clone(),
        };
        let future = {
            let activity = activity.clone();
            async move {
                let result = run(
                    pty,
                    terminal,
                    owned_observer,
                    &mut controls,
                    stopping,
                    budget,
                    activity,
                    theme,
                )
                .await;
                controls.publish_exit(&result);
                result
            }
        };
        Ok(Handle {
            send_gate,
            directory_probe,
            directory_hint,
            activity,
            completed,
            pid,
            send,
            stop,
            task: Some(tokio::spawn(future)),
            lease: Some(lease),
            observer,
        })
    }

    async fn activate_owned(
        self,
        spec: SpawnSpec,
        files: Arc<StateFiles>,
        location: StartLocation,
        verify: impl FnOnce() -> Result<()> + Send + 'static,
    ) -> Result<Handle> {
        let Self {
            terminal,
            theme,
            permit,
            budget,
            #[cfg(all(test, target_os = "linux"))]
            before_spawn,
        } = self;
        let started = tokio::task::spawn_blocking(move || {
            #[cfg(all(test, target_os = "linux"))]
            if let Some(gate) = before_spawn {
                gate.block();
            }
            spawn_owned(spec, files, permit, location, verify)
        })
        .await
        .map_err(|_| Error::OutcomeUnknown)??;
        let pid = started.pty.pid();
        #[cfg(target_os = "linux")]
        let directory_probe = started.pty.observation_probe();
        #[cfg(target_os = "linux")]
        let directory_hint = terminal.cwd_reader();
        let (send, receive) = mpsc::channel(32);
        let (stop, stopping) = watch::channel(false);
        let observer = started.observer;
        let owned_observer = observer.clone();
        let activity = Arc::new(observation::Activity::default());
        let (finished, completed) = watch::channel(None);
        #[cfg(target_os = "linux")]
        let send_gate = Arc::new(RunSendGate::default());
        let mut controls = OwnerControls {
            receiver: receive,
            finished,
            #[cfg(target_os = "linux")]
            send_gate: send_gate.clone(),
        };
        let future = {
            let activity = activity.clone();
            async move {
                let result = run(
                    started.pty,
                    terminal,
                    owned_observer,
                    &mut controls,
                    stopping,
                    budget,
                    activity,
                    theme,
                )
                .await;
                controls.publish_exit(&result);
                result
            }
        };
        Ok(Handle {
            #[cfg(target_os = "linux")]
            send_gate,
            #[cfg(target_os = "linux")]
            directory_probe,
            #[cfg(target_os = "linux")]
            directory_hint,
            activity,
            completed,
            pid,
            send,
            stop,
            task: Some(tokio::spawn(future)),
            lease: Some(started.lease),
            observer,
        })
    }
}
enum StartLocation {
    Configured(Option<sodashitsu_tasks::InitialLaunch>),
    #[cfg(target_os = "linux")]
    Native(sodashitsu_tasks::InitialLaunch),
    #[cfg(target_os = "linux")]
    Fork(super::ForkSource),
}

fn spawn_owned(
    spec: SpawnSpec,
    files: Arc<StateFiles>,
    permit: tokio::sync::OwnedSemaphorePermit,
    location: StartLocation,
    verify: impl FnOnce() -> Result<()>,
) -> Result<Started> {
    guard_spawn(files, move |files| {
        spawn_inner(spec, files, permit, location, verify)
    })
}
fn guard_spawn(
    files: Arc<StateFiles>,
    spawn: impl FnOnce(Arc<StateFiles>) -> Result<Started>,
) -> Result<Started> {
    match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| spawn(files.clone()))) {
        Ok(result) => result,
        Err(_) => {
            // There is no trustworthy child outcome. Keep this namespace closed
            // until runtime teardown, including if a child was forked before panic.
            tokio::spawn(retain_until_reaped(files, None));
            Err(Error::OutcomeUnknown)
        }
    }
}
fn spawn_inner(
    mut spec: SpawnSpec,
    files: Arc<StateFiles>,
    permit: tokio::sync::OwnedSemaphorePermit,
    location: StartLocation,
    verify: impl FnOnce() -> Result<()>,
) -> Result<Started> {
    let _permit = permit;
    // Override every task-specific part from the checked opaque launch object.
    // Holding it in this closure also pins the directory through Command::spawn.
    let initial = match &location {
        StartLocation::Configured(initial) => initial.as_ref(),
        #[cfg(target_os = "linux")]
        StartLocation::Native(initial) => Some(initial),
        #[cfg(target_os = "linux")]
        StartLocation::Fork(_) => None,
    };
    if let Some(initial) = initial {
        #[cfg(target_os = "linux")]
        {
            initial.verify_before_spawn().map_err(|_| Error::Conflict)?;
            spec.program = initial.program().to_owned();
            spec.args = initial.args().to_vec();
            spec.cwd = initial.cwd().to_owned();
        }
        #[cfg(not(target_os = "linux"))]
        {
            let _ = initial;
            return Err(Error::Unsupported);
        }
    }
    #[cfg(target_os = "linux")]
    let agy_initial = initial.is_some_and(|initial| {
        initial.is_agent(sodashitsu_protocol::agent_kind::AgentKind::Agy)
            || initial.is_typed_resume(sodashitsu_protocol::agent_kind::AgentKind::Grok)
            || initial.is_typed_resume(sodashitsu_protocol::agent_kind::AgentKind::Cursor)
    });
    #[cfg(target_os = "linux")]
    let limits = Limits {
        tracked_split_bytes: Some(
            sodashitsu_schedules::MAX_ACTION_BYTES
                + PASTE_BEGIN.len()
                + PASTE_END.len()
                + PROMPT_ENTER.len(),
        ),
        ..Limits::default()
    };
    #[cfg(target_os = "linux")]
    let project = match &location {
        StartLocation::Fork(source) => Some(source.child_guard(files.directory())?),
        StartLocation::Configured(initial) => initial
            .as_ref()
            .and_then(|initial| initial.guarded_project())
            .map(|(path, device, inode, private_root)| {
                let mut directory =
                    sodashitsu_pty::ProjectDirectoryGuard::new(path, device, inode)?;
                if let Some(root) = private_root {
                    directory = directory.require_private_root(root)?;
                }
                Ok::<_, sodashitsu_pty::StartError>(directory)
            })
            .transpose()
            .map_err(|_| Error::Conflict)?,
        StartLocation::Native(initial) => initial
            .guarded_project()
            .map(|(path, device, inode, private_root)| {
                let mut directory =
                    sodashitsu_pty::ProjectDirectoryGuard::new(path, device, inode)?;
                if let Some(root) = private_root {
                    directory = directory.require_private_root(root)?;
                }
                Ok::<_, sodashitsu_pty::StartError>(directory)
            })
            .transpose()
            .map_err(|_| Error::Conflict)?,
    };
    #[cfg(target_os = "linux")]
    let pty = if let Some(project) = project {
        use sodashitsu_pty::StartError;
        let native = matches!(&location, StartLocation::Native(_));
        let verify = || verify().map_err(|_| StartError::PreflightRejected);
        (if native {
            Pty::spawn_native_project_checked(spec, limits, project, verify)
        } else {
            Pty::spawn_project_checked(spec, limits, project, verify)
        })
        .map_err(|error| match error {
            StartError::DirectoryChanged | StartError::PreflightRejected => Error::Conflict,
            _ => Error::SpawnFailed,
        })?
    } else {
        #[cfg(target_os = "linux")]
        if matches!(&location, StartLocation::Native(_)) {
            return Err(Error::Conflict);
        }
        verify()?;
        Pty::spawn(spec, limits).map_err(|_| Error::SpawnFailed)?
    };
    #[cfg(not(target_os = "linux"))]
    let pty = {
        verify()?;
        Pty::spawn(spec, Limits::default()).map_err(|_| Error::SpawnFailed)?
    };
    #[cfg(target_os = "linux")]
    if agy_initial {
        let _ = pty.observation_probe().resource_root_identity(
            std::time::Instant::now() + std::time::Duration::from_millis(200),
        );
    }
    drop(location);
    let observer = pty.exit_observer();
    let mut independent = observer.clone();
    // Create the independent lease owner before returning or exposing the new process.
    let guard = files;
    let lease = tokio::spawn(async move {
        let report = independent.wait().await.ok();
        retain_until_reaped(guard, report).await
    });
    Ok(Started {
        pty,
        observer,
        lease,
    })
}
async fn retain_until_reaped(
    guard: Arc<StateFiles>,
    report: Option<ExitReport>,
) -> Result<ExitReport> {
    let _guard = guard;
    match report {
        Some(report) if report.leader_reaped => Ok(report),
        // An unknown child outcome must keep the namespace closed until this runtime ends.
        _ => std::future::pending().await,
    }
}
fn geometry_context(geometry: Geometry) -> Result<QueryContext> {
    if (geometry.pixel_width == 0) != (geometry.pixel_height == 0) {
        return Err(Error::InvalidInput);
    }
    let cell_pixels = if geometry.pixel_width == 0 {
        None
    } else {
        Some(
            CellPixels::new(
                geometry.pixel_width / geometry.cols,
                geometry.pixel_height / geometry.rows,
            )
            .map_err(|_| Error::InvalidInput)?,
        )
    };
    Ok(QueryContext {
        cell_pixels,
        ..QueryContext::default()
    })
}
#[derive(Default)]
struct PromptVerification {
    #[cfg(target_os = "linux")]
    pending: Option<PromptInput>,
    #[cfg(target_os = "linux")]
    active: Option<std::sync::Weak<InputGate>>,
    #[cfg(target_os = "linux")]
    protected_actor: Option<(Kind, bool)>,
    #[cfg(target_os = "linux")]
    pending_screen: bool,
}

#[cfg(target_os = "linux")]
const PROMPT_SUBMIT_DELAY: Duration = Duration::from_secs(1);
#[cfg(target_os = "linux")]
const PASTE_BEGIN: &[u8] = b"\x1b[200~";
#[cfg(target_os = "linux")]
const PASTE_END: &[u8] = b"\x1b[201~";
#[cfg(target_os = "linux")]
const PROMPT_ENTER: &[u8] = b"\r";

impl PromptVerification {
    #[cfg(target_os = "linux")]
    fn start_fork_input(
        &mut self,
        input: super::hub::fork_child::ForkInput,
        pty: &Pty,
        responses_empty: bool,
    ) -> bool {
        let super::hub::fork_child::ForkInput {
            authority,
            sequence,
            command,
            reply,
        } = input;
        let current = Arc::new(InputGate::default());
        let result = (|| {
            if reply.is_closed()
                || authority.child_used()
                || pty.observation_probe().output_sequence() != Ok(sequence)
            {
                return Err(Error::Conflict);
            }
            if !responses_empty || self.pending.is_some() || pty.pending_write_chunks() != 0 {
                return Err(Error::Busy);
            }
            if !pty.guard_unwritten_output(&current) {
                return Err(Error::Conflict);
            }
            let proof = authority.clone();
            if !current.prepare_with(move || {
                let proof = proof.clone();
                async move { proof.prepare().await }
            }) {
                return Err(Error::Conflict);
            }
            pty.try_write_split_tracked_when(
                &command,
                b"",
                Duration::ZERO,
                authority.deadline(),
                current.clone(),
                move |step| {
                    authority
                        .with_current(|| step.perform())
                        .unwrap_or(Ok(None))
                },
            )
            .map_err(input_error)
        })();
        let queued = result.is_ok();
        if queued {
            self.active = Some(Arc::downgrade(&current));
            self.protected_actor = None;
            self.pending_screen = false;
        }
        let _ = reply.send(result);
        queued
    }

    #[cfg(target_os = "linux")]
    fn start_approval_reply(
        &mut self,
        input: ApprovalInput,
        pty: &Pty,
        terminal: &LiveSession,
        responses_empty: bool,
        observation: &observation::Observation,
    ) -> bool {
        let ApprovalInput {
            scope,
            authority,
            source_kind,
            recipient,
            context,
            byte,
            current,
            reply,
        } = input;
        let result = (|| {
            if reply.is_closed()
                || !current.is_current()
                || observation.revision() != authority.revision
                || terminal.next_deadline().is_some()
                || scope.with_current(|| ()).is_none()
            {
                return Err(Error::Conflict);
            }
            if !responses_empty || self.pending.is_some() || pty.pending_write_chunks() != 0 {
                return Err(Error::Busy);
            }
            let endpoint = super::GraphEndpoint::Source;
            let source = observation
                .graph_actor(&scope, endpoint, source_kind)
                .ok_or(Error::Conflict)?;
            let screen = Screen::capture_visible(terminal).map_err(|_| Error::Busy)?;
            if !sodashitsu_agent_observation::explicit_approval_choice(source_kind, &screen)
                || !pty.guard_same_output(&current, &authority.stamp)
            {
                return Err(Error::Conflict);
            }
            let deadline = scope.deadline().min(source.expires).min(recipient.expires);
            let source_image = source.image.clone();
            let recipient_image = recipient.image.clone();
            if !current.prepare_with(move || {
                let context = context.clone();
                let images = [source_image.clone(), recipient_image.clone()];
                async move { context.confirm_images(images, deadline).await }
            }) {
                return Err(Error::Conflict);
            }
            pty.try_write_split_tracked_when(
                &[byte],
                b"",
                Duration::ZERO,
                deadline,
                current.clone(),
                move |step| {
                    scope
                        .with_current(|| {
                            if source.current() && recipient.current() {
                                step.perform()
                            } else {
                                Ok(None)
                            }
                        })
                        .unwrap_or(Ok(None))
                },
            )
            .map_err(input_error)
        })();
        let queued = result.is_ok();
        if queued {
            self.active = Some(Arc::downgrade(&current));
            self.protected_actor = None;
            self.pending_screen = false;
        }
        let _ = reply.send(result);
        queued
    }

    #[cfg(target_os = "linux")]
    fn start_remote_approval_reply(
        &mut self,
        input: RemoteApprovalInput,
        pty: &Pty,
        terminal: &LiveSession,
        responses_empty: bool,
        observation: &observation::Observation,
    ) -> bool {
        let RemoteApprovalInput {
            scope,
            authority,
            source,
            context,
            byte,
            current,
            reply,
        } = input;
        let result = (|| {
            if reply.is_closed()
                || !current.is_current()
                || terminal.next_deadline().is_some()
                || observation.revision() != authority.revision
                || scope.with_current(|| ()).is_none()
                || !authority.matches_fresh(
                    &source,
                    authority.kind,
                    observation.revision(),
                    scope.manual_input().ok_or(Error::Conflict)?,
                    authority.round,
                )
            {
                return Err(Error::Conflict);
            }
            if !responses_empty || self.pending.is_some() || pty.pending_write_chunks() != 0 {
                return Err(Error::Busy);
            }
            let screen = Screen::capture_visible(terminal).map_err(|_| Error::Busy)?;
            if !sodashitsu_agent_observation::explicit_approval_choice(authority.kind, &screen)
                || !pty.guard_same_output(&current, &authority.stamp)
            {
                return Err(Error::Conflict);
            }
            let deadline = scope.deadline().min(source.expires);
            let source_image = source.image.clone();
            if !current.prepare_with(move || {
                let context = context.clone();
                let image = source_image.clone();
                async move {
                    context
                        .confirm_images([image.clone(), image], deadline)
                        .await
                }
            }) {
                return Err(Error::Conflict);
            }
            pty.try_write_split_tracked_when(
                &[byte],
                b"",
                Duration::ZERO,
                deadline,
                current.clone(),
                move |step| {
                    scope
                        .with_current(|| {
                            if !source.current()
                                || scope.manual_input() != Some(authority.manual_input)
                            {
                                return Ok(None);
                            }
                            // guard_same_output installed the epoch guard; the PTY
                            // writer already holds that lock around this callback.
                            step.perform()
                        })
                        .unwrap_or(Ok(None))
                },
            )
            .map_err(input_error)
        })();
        let queued = result.is_ok();
        if queued {
            self.active = Some(Arc::downgrade(&current));
            self.protected_actor = None;
            self.pending_screen = false;
        }
        let _ = reply.send(result);
        queued
    }

    #[cfg(target_os = "linux")]
    fn start_agent_keys(
        &mut self,
        input: AgentKeyInput,
        pty: &Pty,
        terminal: &LiveSession,
        responses_empty: bool,
        observation: &mut observation::Observation,
    ) -> bool {
        let AgentKeyInput {
            target,
            binding,
            grant,
            kind,
            context,
            keys,
            current,
            deadline,
            reply,
        } = input;
        let result = (|| {
            grant.check()?;
            if reply.is_closed() || Instant::now() >= deadline || !current.is_current() {
                return Err(Error::Conflict);
            }
            if !responses_empty || self.pending.is_some() || pty.pending_write_chunks() != 0 {
                return Err(Error::Busy);
            }
            let (actor, actor_gate) = observation
                .key_actor(target.agent_id, kind)
                .ok_or(Error::Conflict)?;
            let deadline = deadline.min(actor.expires);
            if !pty.guard_unwritten_output(&current) {
                return Err(Error::Conflict);
            }
            let bytes = keys.bytes(terminal.view().application_cursor_keys());
            let image = actor.image.clone();
            if !current.prepare_with(move || {
                let context = context.clone();
                let image = image.clone();
                async move { context.confirm_image(image, deadline).await }
            }) {
                return Err(Error::Conflict);
            }
            pty.try_write_split_tracked_when(
                bytes,
                b"",
                Duration::ZERO,
                deadline,
                current.clone(),
                move |step| {
                    binding
                        .publish_run(&grant, None, || {
                            Ok(actor_gate
                                .while_open(|| {
                                    if actor.current() {
                                        step.perform()
                                    } else {
                                        Ok(None)
                                    }
                                })
                                .unwrap_or(Ok(None)))
                        })
                        .unwrap_or(Ok(None))
                },
            )
            .map_err(input_error)
        })();
        let queued = result.is_ok();
        if queued {
            self.active = Some(Arc::downgrade(&current));
            self.protected_actor = None;
            self.pending_screen = false;
        }
        let _ = reply.send(result);
        queued
    }

    #[cfg(target_os = "linux")]
    fn start(&mut self, input: PromptInput) {
        if input.reply.is_closed() || Instant::now() >= input.deadline {
            input.reply_with(Err(Error::Conflict));
        } else if self.pending.is_some() {
            input.reply_with(Err(Error::Busy));
        } else {
            self.pending = Some(input);
        }
    }

    async fn completed(&mut self) -> Result<()> {
        #[cfg(target_os = "linux")]
        if let Some(input) = self.pending.as_mut() {
            return tokio::time::timeout_at(input.deadline.into(), &mut input.verify)
                .await
                .map_err(|_| Error::Conflict)?;
        }
        std::future::pending().await
    }

    fn reject(&mut self) {
        #[cfg(target_os = "linux")]
        {
            if let Some(input) = self.pending.take() {
                input.reply_with(Err(Error::Conflict));
            }
            if let Some(active) = self.active.take().and_then(|active| active.upgrade()) {
                active.revoke();
            }
            self.protected_actor = None;
            self.pending_screen = false;
        }
    }

    fn changing_screen(&self, resized: bool) {
        #[cfg(target_os = "linux")]
        if let Some(active) = self.active.as_ref().and_then(std::sync::Weak::upgrade) {
            if resized && self.protected_actor.is_some() {
                active.revoke();
            } else {
                active.revoke_unwritten_on_screen_change();
            }
        }
    }

    #[cfg(target_os = "linux")]
    fn received_output(&mut self) {
        self.pending_screen |= self.protected_actor.is_some();
    }

    #[cfg(target_os = "linux")]
    fn review_output(&mut self, pty: &Pty, terminal: &LiveSession) {
        if !self.pending_screen || !pty.output_consumed() || terminal.next_deadline().is_some() {
            return;
        }
        let (Some((kind, fork_composer)), Some(gate)) = (
            self.protected_actor,
            self.active.as_ref().and_then(std::sync::Weak::upgrade),
        ) else {
            self.pending_screen = false;
            return;
        };
        if !gate.is_current() {
            self.pending_screen = false;
            return;
        }
        if Screen::capture_visible(terminal).is_ok_and(|screen| {
            if fork_composer && kind == Kind::Muse {
                muse_fork_composer(&screen, true)
            } else if fork_composer && kind == Kind::Copilot {
                copilot_fork_composer(&screen, true)
            } else {
                editable_composer(kind, &screen)
            }
        }) {
            self.pending_screen = !pty.refresh_split_output(&gate);
        } else {
            gate.revoke();
            self.pending_screen = false;
        }
    }

    fn enqueue_manual(&self, pty: &Pty, bytes: &[u8]) -> std::result::Result<(), InputError> {
        #[cfg(target_os = "linux")]
        if let Some(active) = self.active.as_ref().and_then(std::sync::Weak::upgrade) {
            return pty.try_write_revoking(bytes, &active);
        }
        pty.try_write(bytes)
    }

    fn finish(
        &mut self,
        proof: Result<()>,
        pty: &Pty,
        terminal_responses_empty: bool,
        terminal: &LiveSession,
        observation: &observation::Observation,
        stop: &watch::Receiver<bool>,
    ) -> bool {
        #[cfg(target_os = "linux")]
        {
            let input = self.pending.take().expect("completed prompt verification");
            let protected = input.scope.protected_text();
            #[cfg(test)]
            let receipt_pause = input
                .scope
                .graph_prompt()
                .then(|| observation.take_graph_receipt_pause())
                .flatten();
            #[cfg(test)]
            if receipt_pause
                .as_ref()
                .is_some_and(|pause| pause.revoke_before_write)
            {
                input.current.revoke();
            }
            let result = proof.and_then(|()| {
                if let PromptAuthority::Notification { authority, .. } = &input.scope
                    && authority.reject_if_attempted()
                {
                    return Err(Error::Conflict);
                }
                if input.reply.is_closed()
                    || *stop.borrow()
                    || Instant::now() >= input.deadline
                    || !input.current.is_current()
                    || !input
                        .scope
                        .verified_target(observation, input.observed.as_ref())
                {
                    return Err(Error::Conflict);
                }
                let maximum = if protected.is_some() {
                    sodashitsu_schedules::MAX_ACTION_BYTES
                } else {
                    8192
                };
                let text = input
                    .bytes
                    .strip_suffix(PROMPT_ENTER)
                    .filter(|text| !text.is_empty() && text.len() <= maximum)
                    .ok_or(Error::InvalidInput)?;
                let bracketed = terminal.view().bracketed_paste();
                if let Some(expected) = protected
                    && (text != expected.as_bytes()
                        || (!bracketed && text.iter().any(|b| matches!(b, b'\r' | b'\n' | b'\t'))))
                {
                    return Err(Error::InvalidInput);
                }
                let body = if bracketed {
                    &[PASTE_BEGIN, text, PASTE_END].concat()[..]
                } else {
                    text
                };
                if !terminal_responses_empty || pty.pending_write_chunks() != 0 {
                    return Err(Error::Busy);
                }
                input.scope.check()?;
                let foreground = match &input.observed {
                    Some(actor) if terminal.next_deadline().is_none() => {
                        if protected.is_some()
                            && !Screen::capture_visible(terminal).is_ok_and(|screen| {
                                (editable_composer(actor.kind, &screen)
                                    || (actor.kind == Kind::Copilot
                                        && matches!(
                                            input.scope,
                                            PromptAuthority::ForkNotice { .. }
                                        )
                                        && copilot_fork_composer(&screen, false))
                                    || (actor.kind == Kind::Muse
                                        && matches!(
                                            input.scope,
                                            PromptAuthority::ForkNotice { .. }
                                        )
                                        && muse_fork_composer(&screen, false)))
                                    && (!matches!(
                                        input.scope,
                                        PromptAuthority::ForkNotice { .. }
                                            | PromptAuthority::Desktop { .. }
                                            | PromptAuthority::Local { .. }
                                    ) || (actor.kind == Kind::Copilot
                                        && matches!(
                                            input.scope,
                                            PromptAuthority::ForkNotice { .. }
                                        )
                                        && copilot_fork_composer(&screen, false))
                                        || detect(actor.kind, &screen) == Evidence::ScreenIdle)
                            })
                        {
                            return Err(Error::Conflict);
                        }
                        if matches!(
                            input.scope,
                            PromptAuthority::MixedGraph { .. }
                                | PromptAuthority::RemoteGraph { .. }
                        ) && !Screen::capture(terminal)
                            .is_ok_and(|screen| detect(actor.kind, &screen) == Evidence::ScreenIdle)
                        {
                            return Err(Error::Conflict);
                        }
                        let observed = match &input.scope {
                            PromptAuthority::ForkNotice { proof, .. }
                            | PromptAuthority::Desktop { proof, .. }
                            | PromptAuthority::Local { proof, .. } => {
                                proof.current().then(|| proof.clone())
                            }
                            PromptAuthority::MixedGraph { proof, .. } => observation
                                .take_graph_delivery_proof(proof)
                                .filter(|(kind, _)| *kind == actor.kind)
                                .map(|(_, pin)| pin),
                            PromptAuthority::RemoteGraph { scope, .. } => {
                                (scope.revision == observation.revision() && scope.pinned.current())
                                    .then(|| scope.pinned.clone())
                            }
                            _ => match input.scope.graph_scope() {
                                Some(scope) => {
                                    observation.graph_idle_actor(scope, actor.kind, terminal)
                                }
                                None => observation.idle_actor(actor.id, actor.kind, terminal),
                            },
                        }
                        .ok_or(Error::Conflict)?;
                        if let PromptAuthority::MixedGraph {
                            recipient_capture: Some(capture),
                            ..
                        } = &input.scope
                        {
                            if capture.set(observed.clone()).is_err() {
                                return Err(Error::Conflict);
                            }
                        }
                        let guarded = if protected.is_some() {
                            pty.guard_split_output(&input.current)
                        } else {
                            pty.guard_unwritten_output(&input.current)
                        };
                        if !guarded {
                            return Err(Error::Conflict);
                        }
                        let context = actor.context.clone();
                        let image = observed.image.clone();
                        let source = input.scope.graph_source().cloned();
                        #[cfg(test)]
                        let notification_pause = matches!(
                            input.scope,
                            PromptAuthority::Notification { .. }
                                | PromptAuthority::Local {
                                    checked: Some(_),
                                    ..
                                }
                        )
                        .then(|| observation.take_graph_receipt_pause())
                        .flatten()
                        .map(|pause| Arc::new(std::sync::Mutex::new(Some(pause))));
                        let expires = source
                            .as_ref()
                            .map_or(input.deadline.min(observed.expires), |source| {
                                input.deadline.min(observed.expires).min(source.expires)
                            });
                        if !input.current.prepare_with(move || {
                            let context = context.clone();
                            let image = image.clone();
                            let source = source.clone();
                            #[cfg(test)]
                            let pause = notification_pause
                                .as_ref()
                                .and_then(|pause| pause.lock().ok()?.take());
                            async move {
                                #[cfg(test)]
                                if let Some(pause) = pause {
                                    let _ = pause.ready.send(());
                                    let _ = pause.release.await;
                                }
                                let destination = context.confirm_image(image, expires);
                                let Some(source) = source else {
                                    return destination.await;
                                };
                                let origin = context.confirm_image(source.image, expires);
                                let (destination, origin) = tokio::join!(destination, origin);
                                Some(destination?.min(origin?))
                            }
                        }) {
                            return Err(Error::Conflict);
                        }
                        Some(observed)
                    }
                    Some(_) => return Err(Error::Conflict),
                    None => None,
                };
                let target_deadline = foreground
                    .as_ref()
                    .map_or(input.deadline, |actor| input.deadline.min(actor.expires));
                let deadline = input
                    .scope
                    .graph_source()
                    .map_or(target_deadline, |source| {
                        target_deadline.min(source.expires)
                    });
                let scope = input.scope.clone();
                let notice = input.notice.clone();
                let stopped = stop.clone();
                let admission = input.scope.clone();
                let enqueue = || {
                    pty.try_write_split_tracked_when(
                        body,
                        PROMPT_ENTER,
                        PROMPT_SUBMIT_DELAY,
                        deadline,
                        input.current.clone(),
                        move |step| {
                            let stopped = stopped.borrow();
                            if *stopped {
                                return Ok(None);
                            }
                            if let PromptAuthority::Notification { authority, .. } = &scope {
                                return if foreground
                                    .as_ref()
                                    .is_some_and(observation::PinnedActor::current)
                                {
                                    authority.write(step)
                                } else {
                                    Ok(None)
                                };
                            }
                            scope
                                .with_current(|| {
                                    if foreground
                                        .as_ref()
                                        .is_none_or(observation::PinnedActor::current)
                                        && scope
                                            .graph_source()
                                            .is_none_or(observation::PinnedActor::current)
                                    {
                                        scope
                                            .with_source_output(|| {
                                                let written = step.perform()?;
                                                if written.is_some_and(|bytes| bytes > 0)
                                                    && let Some(notice) = &notice
                                                {
                                                    notice.retire();
                                                }
                                                Ok(written)
                                            })
                                            .unwrap_or(Ok(None))
                                    } else {
                                        Ok(None)
                                    }
                                })
                                .unwrap_or(Ok(None))
                        },
                    )
                    .map_err(input_error)
                };
                match &admission {
                    PromptAuthority::Notification { authority, .. } => authority.admit(enqueue),
                    _ => enqueue(),
                }
            });
            let accepted = result.is_ok();
            if accepted {
                self.active = Some(Arc::downgrade(&input.current));
                self.protected_actor = if protected.is_some() {
                    input.observed.as_ref().map(|actor| {
                        (
                            actor.kind,
                            matches!(actor.kind, Kind::Muse | Kind::Copilot)
                                && matches!(input.scope, PromptAuthority::ForkNotice { .. }),
                        )
                    })
                } else {
                    None
                };
                self.pending_screen = false;
            }
            #[cfg(test)]
            if let Some(pause) = receipt_pause {
                tokio::spawn(async move {
                    let _ = pause.ready.send(());
                    let _ = pause.release.await;
                    input.reply_with(result);
                });
                return accepted;
            }
            #[cfg(test)]
            if accepted && input.scope.graph_prompt() && observation.omit_graph_receipt() {
                // Settle the physical write before dropping its confirmation to the Hub.
                let pending = result.unwrap();
                tokio::spawn(async move {
                    let _ = pending.wait().await;
                    drop(input);
                });
                return true;
            }
            input.reply_with(result);
            accepted
        }
        #[cfg(not(target_os = "linux"))]
        {
            let _ = (
                proof,
                pty,
                terminal_responses_empty,
                terminal,
                observation,
                stop,
            );
            false
        }
    }
}

#[cfg(target_os = "linux")]
fn read_mixed_graph_tail(
    request: &MixedGraphTail,
    observation: &observation::Observation,
    terminal: &LiveSession,
    pty: &Pty,
) -> Result<super::hub::graph_remote_input::RemoteTailMaterial> {
    let selection = request
        .scope
        .local
        .graph_selection()
        .ok_or(Error::Conflict)?;
    if request.reply.is_closed()
        || !observation.is_graph_owner(selection)
        || request.scope.with_current(|| ()).is_none()
    {
        return Err(Error::Conflict);
    }
    if !pty.output_consumed() || terminal.next_deadline().is_some() {
        return Err(Error::Busy);
    }
    if request.prepare_approval
        && !matches!(
            request.scope.local_cause,
            Some(sodashitsu_domain::graph_links::trigger::Cause::Approval(_))
        )
    {
        return Err(Error::Conflict);
    }
    let manual = selection.run().manual_input_generation();
    let (kind, source) = observation
        .take_graph_delivery_proof(&request.proof)
        .ok_or(Error::Busy)?;
    if kind != request.kind {
        return Err(Error::Conflict);
    }
    let mut explicit = false;
    let output = if matches!(
        request.scope.local_cause,
        Some(sodashitsu_domain::graph_links::trigger::Cause::Approval(_))
    ) {
        let output = pty.output_stamp().ok_or(Error::Busy)?;
        let screen = Screen::capture_visible(terminal).map_err(|_| Error::Busy)?;
        if detect(request.kind, &screen) != Evidence::ScreenBlocked {
            return Err(Error::Conflict);
        }
        explicit = request.prepare_approval
            && sodashitsu_agent_observation::explicit_approval_choice(request.kind, &screen);
        Some(output)
    } else {
        None
    };
    let lines = terminal
        .view()
        .active()
        .logical_tail(request.lines, 16 * 1024);
    if !source.current()
        || !pty.output_consumed()
        || output
            .as_ref()
            .is_some_and(|stamp| stamp.with_current(|| ()).is_none())
    {
        return Err(Error::Busy);
    }
    if request.prepare_approval && selection.run().manual_input_generation() != manual {
        return Err(Error::Conflict);
    }
    let prepared = if explicit {
        Some(super::hub::graph_remote_input::PreparedApprovalSource {
            stamp: output.clone().ok_or(Error::Conflict)?,
            revision: observation.revision(),
            image: source.image.clone(),
            kind: request.kind,
            manual_input: manual,
            round: match request.scope.local_cause {
                Some(sodashitsu_domain::graph_links::trigger::Cause::Approval(round)) => round,
                _ => return Err(Error::Conflict),
            },
        })
    } else {
        None
    };
    request
        .scope
        .with_current(|| super::hub::graph_remote_input::RemoteTailMaterial {
            lines,
            pinned: source,
            output,
            prepared,
        })
        .ok_or(Error::Conflict)
}

#[cfg(target_os = "linux")]
fn read_remote_graph_tail(
    request: &RemoteGraphTail,
    observation: &observation::Observation,
    terminal: &LiveSession,
    pty: &Pty,
) -> Result<super::hub::graph_remote_input::RemoteTailMaterial> {
    if request.reply.is_closed()
        || !observation.is_graph_owner(&request.scope.selection)
        || request.scope.with_current(|| ()).is_none()
    {
        return Err(Error::Conflict);
    }
    if !pty.output_consumed() || terminal.next_deadline().is_some() {
        return Err(Error::Busy);
    }
    if request.prepare_approval
        && !matches!(
            request.scope.cause,
            sodashitsu_protocol::graph_agent::Cause::Blocked(_)
        )
    {
        return Err(Error::Conflict);
    }
    let manual = request.scope.binding.run().manual_input_generation();
    let (kind, source) = observation
        .take_graph_delivery_proof(&request.proof)
        .ok_or(Error::Busy)?;
    if kind != request.kind {
        return Err(Error::Conflict);
    }
    let mut explicit = false;
    let output = if matches!(
        request.scope.cause,
        sodashitsu_protocol::graph_agent::Cause::Blocked(_)
    ) {
        let output = pty.output_stamp().ok_or(Error::Busy)?;
        let screen = Screen::capture_visible(terminal).map_err(|_| Error::Busy)?;
        if detect(request.kind, &screen) != Evidence::ScreenBlocked {
            return Err(Error::Conflict);
        }
        explicit = request.prepare_approval
            && sodashitsu_agent_observation::explicit_approval_choice(request.kind, &screen);
        Some(output)
    } else {
        None
    };
    let lines = terminal
        .view()
        .active()
        .logical_tail(request.lines, 16 * 1024);
    if !source.current()
        || !pty.output_consumed()
        || output
            .as_ref()
            .is_some_and(|stamp| stamp.with_current(|| ()).is_none())
    {
        return Err(Error::Busy);
    }
    if request.prepare_approval && request.scope.binding.run().manual_input_generation() != manual {
        return Err(Error::Conflict);
    }
    let prepared = if explicit {
        Some(super::hub::graph_remote_input::PreparedApprovalSource {
            stamp: output.clone().ok_or(Error::Conflict)?,
            revision: observation.revision(),
            image: source.image.clone(),
            kind: request.kind,
            manual_input: manual,
            round: match request.scope.cause {
                sodashitsu_protocol::graph_agent::Cause::Blocked(round) => round,
                _ => return Err(Error::Conflict),
            },
        })
    } else {
        None
    };
    request
        .scope
        .with_current(|| super::hub::graph_remote_input::RemoteTailMaterial {
            lines,
            pinned: source,
            output,
            prepared,
        })
        .ok_or(Error::Conflict)
}

#[cfg(target_os = "linux")]
fn read_graph_tail(
    request: &GraphTail,
    observation: &observation::Observation,
    terminal: &LiveSession,
    pty: &Pty,
) -> Result<GraphMaterial> {
    let scope = &request.scope;
    let endpoint = super::GraphEndpoint::Source;
    let selected = scope.selection(endpoint).ok_or(Error::Conflict)?;
    if request.reply.is_closed()
        || !observation.is_graph_owner(selected)
        || scope.with_current(|| ()).is_none()
    {
        return Err(Error::Conflict);
    }
    if !pty.output_consumed() || terminal.next_deadline().is_some() {
        return Err(Error::Busy);
    }
    let source = observation
        .graph_actor(scope, endpoint, request.kind)
        .ok_or(Error::Busy)?;
    let (output, reply_revision) = if scope.requires_approval() {
        let output = pty.output_stamp().ok_or(Error::Busy)?;
        let screen = Screen::capture_visible(terminal).map_err(|_| Error::Busy)?;
        if detect(request.kind, &screen) != Evidence::ScreenBlocked {
            return Err(Error::Conflict);
        }
        let reply_revision = (scope.allows_approval_reply()
            && sodashitsu_agent_observation::explicit_approval_choice(request.kind, &screen))
        .then(|| observation.revision());
        (Some(output), reply_revision)
    } else {
        (None, None)
    };
    let lines = terminal
        .view()
        .active()
        .logical_tail(request.lines, 16 * 1024);
    if !source.current()
        || !pty.output_consumed()
        || output
            .as_ref()
            .is_some_and(|stamp| stamp.with_current(|| ()).is_none())
    {
        return Err(Error::Busy);
    }
    scope
        .with_current(|| GraphMaterial {
            lines,
            scope: scope.clone(),
            source,
            output,
            reply_revision,
        })
        .ok_or(Error::Conflict)
}

fn validate_grid(terminal: &LiveSession, geometry: Geometry) -> Result<QueryContext> {
    if geometry.cols < 2 {
        return Err(Error::InvalidInput);
    }
    geometry.validate().map_err(|_| Error::InvalidInput)?;
    terminal
        .validate_resize(geometry.cols as usize, geometry.rows as usize)
        .map_err(|_| Error::InvalidInput)?;
    geometry_context(geometry)
}
fn apply_grid(
    pty: &mut Pty,
    terminal: &mut LiveSession,
    context: &mut QueryContext,
    prompt: &mut PromptVerification,
    publisher: &mut Publisher,
    geometry: Geometry,
) -> Result<()> {
    let next_geometry = validate_grid(terminal, geometry)?;
    let mut next = *context;
    next.cell_pixels = next_geometry.cell_pixels;
    prompt.changing_screen(true);
    pty.resize(geometry).map_err(|_| Error::Conflict)?;
    terminal
        .resize(geometry.cols as usize, geometry.rows as usize)
        .map_err(|_| Error::Internal)?;
    terminal.update_context(next).map_err(|_| Error::Internal)?;
    *context = next;
    publisher.dirty();
    Ok(())
}

#[cfg(target_os = "linux")]
struct GridLease {
    grant: ConnectionGrant,
    id: uuid::Uuid,
    cancel: watch::Receiver<bool>,
    invalidations: watch::Receiver<()>,
    expires: Instant,
    baseline: Geometry,
    applied: Geometry,
    ordinary: Option<(ConnectionGrant, Geometry)>,
}

#[cfg(target_os = "linux")]
async fn wait_grid_change(grid: &mut Option<GridLease>) {
    match grid {
        Some(lease) => {
            tokio::select! { _ = lease.cancel.changed() => {}, _ = lease.invalidations.changed() => {} }
        }
        None => std::future::pending().await,
    }
}
#[cfg(not(target_os = "linux"))]
async fn wait_grid_change(_: &mut ()) {
    std::future::pending().await
}

async fn run(
    mut pty: Pty,
    mut terminal: LiveSession,
    mut observer: ExitObserver,
    controls: &mut OwnerControls,
    mut stop: watch::Receiver<bool>,
    budget: RenderBudget,
    activity: Arc<observation::Activity>,
    mut theme: Option<ThemeBinding>,
) -> Result<FinalPane> {
    let mut theme_changes = theme
        .as_ref()
        .map(|binding| binding.clients.themes.changed());
    let mut source_changes = theme.as_ref().map(|binding| binding.source.changed());
    let mut context = theme
        .as_ref()
        .map_or_else(QueryContext::default, ThemeBinding::resolve);
    let mut observation = observation::Observation::new(pty.observation_probe(), activity);
    let mut publisher = Publisher::new(budget);
    let mut pending = VecDeque::<String>::new();
    // A proof in flight belongs only to this pane. Poll it alongside manual
    // input and terminal output, with no wait in the shared Pane Hub.
    let mut prompt = PromptVerification::default();
    let mut pending_bytes = 0usize;
    let mut pending_since = None;
    #[cfg(target_os = "linux")]
    let mut grid: Option<GridLease> = None;
    #[cfg(not(target_os = "linux"))]
    let mut grid = ();
    let mut closing = false;
    let mut error = None;
    #[cfg(all(test, target_os = "linux"))]
    let mut internal_stop: Option<oneshot::Sender<()>> = None;
    loop {
        if *stop.borrow_and_update() && !closing {
            closing = true;
            controls.close();
            pty.stop();
        }
        let now = Instant::now();
        if let Some(binding) = &theme {
            let mut next = binding.resolve();
            next.cell_pixels = context.cell_pixels;
            if next != context {
                if terminal.update_context(next).is_err() {
                    error = Some("terminal_resource_limit");
                    closing = true;
                    controls.close();
                    pty.stop();
                } else {
                    context = next;
                    publisher.dirty();
                }
            }
        }
        #[cfg(target_os = "linux")]
        if !closing
            && grid.as_ref().is_some_and(|lease| {
                now >= lease.expires || lease.grant.check().is_err() || *lease.cancel.borrow()
            })
        {
            let lease = grid.take().expect("grid lease checked");
            // Wake waiters even when the restored screen has not changed.
            if publisher.grid_changed().is_err() {
                error = Some("resize_incomplete");
                closing = true;
                controls.close();
                pty.stop();
            }
            let restore = lease
                .ordinary
                .filter(|(grant, _)| grant.check().is_ok())
                .map_or(lease.baseline, |(_, geometry)| geometry);
            if restore != lease.applied {
                if let Err(reason) = apply_grid(
                    &mut pty,
                    &mut terminal,
                    &mut context,
                    &mut prompt,
                    &mut publisher,
                    restore,
                ) {
                    let _ = reason;
                    error = Some("resize_incomplete");
                    closing = true;
                    controls.close();
                    pty.stop();
                } else if !observation.changed() {
                    closing = true;
                    controls.close();
                    pty.stop();
                }
            }
        }
        observation.tick(now, closing);
        terminal.expire_graphics(now);
        #[cfg(all(test, target_os = "linux"))]
        if let Some(reply) = internal_stop.take() {
            // Inject the pre-select internal-stop boundary. Delay the OS signal until
            // adoption so a fast kernel close cannot conceal a missing closing check.
            closing = true;
            controls.close();
            let _ = reply.send(());
        }
        if pending_since.is_some_and(|since| now.duration_since(since) >= Duration::from_secs(2))
            && !closing
        {
            error = Some("query_delivery_timeout");
            closing = true;
            controls.close();
            pty.stop();
        }
        if closing {
            prompt.reject();
        } else {
            if terminal
                .next_deadline()
                .is_some_and(|deadline| deadline <= now)
            {
                prompt.changing_screen(false);
            }
            if terminal
                .flush_expired(now)
                .inspect(|applied| {
                    if *applied {
                        publisher.dirty();
                        if !observation.changed() {
                            closing = true;
                            controls.close();
                            pty.stop();
                        }
                    }
                })
                .is_err()
            {
                error = Some("terminal_resource_limit");
                closing = true;
                controls.close();
                pty.stop();
            }
            for response in terminal.take_responses() {
                if pending.len() >= 1024 || response.len() > 65536 - pending_bytes {
                    error = Some("query_capacity");
                    closing = true;
                    controls.close();
                    pty.stop();
                    break;
                }
                pending_bytes += response.len();
                pending.push_back(response);
            }
            while let Some(response) = pending.front() {
                match pty.try_write(response.as_bytes()) {
                    Ok(()) => {
                        if !observation.changed() {
                            closing = true;
                            controls.close();
                            pty.stop();
                        }
                        pending_bytes -= response.len();
                        pending.pop_front();
                    }
                    Err(InputError::Full) => break,
                    Err(InputError::Closed) => {
                        pending.clear();
                        pending_bytes = 0;
                        break;
                    }
                    Err(_) => {
                        error = Some("query_delivery_failed");
                        closing = true;
                        controls.close();
                        pty.stop();
                        break;
                    }
                }
            }
            #[cfg(target_os = "linux")]
            prompt.review_output(&pty, &terminal);
            if pending.is_empty() {
                pending_since = None;
            } else if pending_since.is_none() {
                pending_since = Some(now);
            }
        }
        publisher.publish(&terminal, false, None, None);
        let deadline = if closing {
            now + Duration::from_secs(5)
        } else {
            let retry = (!pending.is_empty()).then_some(now + Duration::from_millis(1));
            [
                terminal.next_deadline(),
                terminal.graphics_deadline(),
                retry,
                publisher.deadline(),
                observation.deadline(),
                #[cfg(target_os = "linux")]
                grid.as_ref().map(|lease| lease.expires),
            ]
            .into_iter()
            .flatten()
            .min()
            .unwrap_or(now + Duration::from_secs(300))
        };
        tokio::select! {
            proof = prompt.completed(), if !closing => {
                if prompt.finish(proof, &pty, pending.is_empty(), &terminal, &observation, &stop) && !observation.changed() {
                    closing = true;
                    controls.close();
                    pty.stop();
                }
            },
            read=observation.completed()=>{observation.finish(read,&stop,closing);if closing {pty.stop();}},
            _=publisher.unobserved()=>{publisher.reap();},
            _=wait_grid_change(&mut grid), if !closing => {},
            changed=stop.changed(),if !closing=>{if changed.is_err()||*stop.borrow(){closing=true;controls.close();pty.stop();}},
            _=tokio::time::sleep_until(deadline.into()),if !closing=>{},
            _=async { match &mut theme_changes { Some(changes) => { let _ = changes.changed().await; }, None => std::future::pending().await } }, if !closing => {},
            _=async { match &mut source_changes { Some(changes) => { let _ = changes.changed().await; }, None => std::future::pending().await } }, if !closing => {},
            chunk=pty.read()=>{
                let Some(chunk)=chunk else {
                    prompt.reject();
                    controls.close();
                    let poisoned = terminal.is_poisoned();
                    if terminal.finish_input().is_err() && !poisoned && error.is_none() {
                        error=Some("terminal_resource_limit");
                    }
                    break;
                };
                publisher.dirty();
                if !observation.changed() { closing=true;controls.close();pty.stop(); }
                if let Some(binding) = &theme {
                    let mut next = binding.resolve();
                    next.cell_pixels = context.cell_pixels;
                    if next != context {
                        if terminal.update_context(next).is_err() { error=Some("terminal_resource_limit"); closing=true;controls.close();pty.stop(); }
                        else { context = next; }
                    }
                }
                if !terminal.is_poisoned() && terminal.feed(&chunk).is_err(){error=Some("terminal_resource_limit");closing=true;controls.close();pty.stop();}
                #[cfg(target_os = "linux")]
                prompt.received_output();
                if closing { terminal.take_responses(); }
            },
            request=controls.recv(),if !closing=>{
                match request {
                    Some(Control::BindTheme(mut binding)) => {
                        if theme.is_none() {
                            binding.register();
                            theme_changes = Some(binding.clients.themes.changed());
                            source_changes = Some(binding.source.changed());
                            theme = Some(binding);
                        }
                    }
                    #[cfg(all(test, target_os = "linux"))]
                    Some(Control::InternalStop(reply))=>{internal_stop=Some(reply);},
                    #[cfg(all(test, target_os = "linux"))]
                    Some(Control::GraphForTest(reply))=>{let _=reply.send(observation.graph_for_test());},
                    #[cfg(all(test, target_os = "linux"))]
                    Some(Control::GraphicsForTest(reply))=>{let _=reply.send((terminal.graphics_deadline(), terminal.next_deadline()));},
                    #[cfg(all(test, target_os = "linux"))]
                    Some(Control::PauseReadForTest(pause, reply))=>{
                        if pause { pty.pause(); } else { pty.resume(); }
                        let _ = reply.send(());
                    },
                    Some(Control::Agent(job))=>{observation.accept(job,&terminal,&stop);},
                    #[cfg(target_os = "linux")]
                    Some(Control::DisplaySeen { grant, source, binding, pane, instance, sequence, reply }) => {
                        if reply.is_closed() { continue; }
                        let result = source.with_current_document(|document| {
                            grant.publish(|| binding.while_current(|| {
                                if !document.snapshot().focus.as_ref().is_some_and(|focus| focus.workspace_id == pane.workspace_id && focus.pane_id == pane.pane_id) {
                                    return None;
                                }
                                observation.mark_display_seen(instance, sequence)
                            }).flatten()).ok().flatten()
                        }).ok().flatten();
                        let result = match result {
                            Some(value) => { observation.publish_display(value); Ok(()) },
                            None => Err(Error::Conflict),
                        };
                        let _ = reply.send(result);
                    },
                    #[cfg(target_os = "linux")]
                    Some(Control::MixedGraphTail(request)) => {
                        let result = read_mixed_graph_tail(&request, &observation, &terminal, &pty);
                        let _ = request.reply.send(result);
                    },
                    #[cfg(target_os = "linux")]
                    Some(Control::RemoteGraphTail(request)) => {
                        let result = read_remote_graph_tail(&request, &observation, &terminal, &pty);
                        let _ = request.reply.send(result);
                    },
                    #[cfg(target_os = "linux")]
                    Some(Control::GraphTail(request)) => {
                        let result = read_graph_tail(&request, &observation, &terminal, &pty);
                        let _ = request.reply.send(result);
                    },
                    #[cfg(target_os = "linux")]
                    Some(Control::AgentKeys(input)) => {
                        if prompt.start_agent_keys(input, &pty, &terminal, pending.is_empty(), &mut observation) && !observation.changed() {
                            closing = true;
                            controls.close();
                            pty.stop();
                        }
                    },
                    #[cfg(target_os = "linux")]
                    Some(Control::StartInput(input)) => {
                        if prompt.start_shell_input(input, &pty, &terminal, pending.is_empty()) && !observation.changed() {
                            closing = true;
                            controls.close();
                            pty.stop();
                        }
                    },
                    #[cfg(target_os = "linux")]
                    Some(Control::ForkInput(input)) => {
                        if prompt.start_fork_input(input, &pty, pending.is_empty()) && !observation.changed() {
                            closing = true;
                            controls.close();
                            pty.stop();
                        }
                    },
                    #[cfg(target_os = "linux")]
                    Some(Control::ApprovalPin(scope, kind, reply)) => {
                        let endpoint = super::GraphEndpoint::Destination;
                        let _ = reply.send(observation.graph_actor(&scope, endpoint, kind));
                    },
                    #[cfg(target_os = "linux")]
                    Some(Control::GraphDeliveryTake(proof, agent, reply)) => {
                        let result = observation.take_graph_delivery_proof(&proof).map(|(kind, pin)| {
                            let gate = observation.key_actor_gate(agent);
                            (kind, pin, gate, observation.revision())
                        });
                        let _ = reply.send(result);
                    },
                    #[cfg(target_os = "linux")]
                    Some(Control::NoticeActor(id, kind, reply)) => {
                        let _ = reply.send(observation.key_actor(id, kind));
                    },
                    #[cfg(target_os = "linux")]
                    Some(Control::DesktopActor(id, kind, image, verified_at, reply)) => {
                        let result = (verified_at.elapsed() < sodashitsu_pty::INPUT_PROOF_FRESHNESS)
                            .then(|| observation.desktop_actor(id, kind, &image))
                            .flatten();
                        let _ = reply.send(result);
                    },
                    #[cfg(target_os = "linux")]
                    Some(Control::DesktopCandidate(id, kind, reply)) => {
                        let _ = reply.send(observation.input_actor(id, kind));
                    },
                    #[cfg(target_os = "linux")]
                    Some(Control::RemoteApprovalReply(input)) => {
                        if prompt.start_remote_approval_reply(input, &pty, &terminal, pending.is_empty(), &observation) && !observation.changed() {
                            closing = true; controls.close(); pty.stop();
                        }
                    },
                    #[cfg(target_os = "linux")]
                    Some(Control::ApprovalReply(input)) => {
                        if prompt.start_approval_reply(input, &pty, &terminal, pending.is_empty(), &observation) && !observation.changed() {
                            closing = true;
                            controls.close();
                            pty.stop();
                        }
                    },
                    None=>{closing=true;controls.close();pty.stop();},
                    Some(Control::Observe(reply))=>{let _=reply.send(publisher.observe(&terminal));},
                    Some(Control::Info(reply))=>{let _=reply.send(TextSnapshot::read(&terminal));},
                    #[cfg(target_os = "linux")]
                    Some(Control::PrepareHandoff(reply)) => {
                        let result = pty
                            .prepare_handoff()
                            .map_err(|_| Error::Internal)
                            .map(|fd| {
                                let screen = TextSnapshot::read(&terminal)
                                    .map(|snap| snap.handoff_text())
                                    .unwrap_or_default();
                                (fd, screen)
                            });
                        let _ = reply.send(result);
                    }
                    #[cfg(target_os = "linux")]
                    Some(Control::ResumeHandoff) => {
                        pty.resume();
                    }
                    Some(Control::AutoResumeInput(bytes)) => {
                        if !bytes.is_empty() && bytes.len() <= 4096 {
                            let _ = prompt.enqueue_manual(&pty, &bytes);
                        }
                    }
                    Some(Control::Input(grant,bytes,reply))=>{
                        let result=if grant.check().is_err(){Err(Error::Unauthorized)}else if bytes.is_empty()||bytes.len()>8192 {Err(Error::InvalidInput)} else if !pending.is_empty(){Err(Error::Busy)}else{
                            #[cfg(target_os = "linux")]
                            let _manual = observation.manual_input_gate().lock().unwrap_or_else(|error| error.into_inner());
                            let result = prompt.enqueue_manual(&pty,&bytes).map(|_|bytes.len()).map_err(input_error);
                            #[cfg(target_os = "linux")]
                            if result.is_ok() { observation.mark_manual_input(); }
                            result
                        };
                        if result.is_ok() {
                            prompt.reject();
                            if !observation.changed() {
                                closing = true;
                                controls.close();
                                pty.stop();
                            }
                        }
                        let _ = reply.send(result);
                    },
                    #[cfg(target_os = "linux")]
                    Some(Control::PromptInput(input)) => prompt.start(input),
                    Some(Control::Resize(grant,geometry,reply))=>{
                        let result = if grant.check().is_err() { Err(Error::Unauthorized) }
                        else if validate_grid(&terminal, geometry).is_err() { Err(Error::InvalidInput) }
                        else {
                            #[cfg(target_os = "linux")]
                            let deferred = if let Some(lease) = grid.as_mut() { lease.ordinary = Some((grant,geometry)); true } else { false };
                            #[cfg(not(target_os = "linux"))]
                            let deferred = false;
                            if deferred { Ok(false) } else {
                                apply_grid(&mut pty,&mut terminal,&mut context,&mut prompt,&mut publisher,geometry).map(|()| true)
                            }
                        };
                        if matches!(result, Ok(true)) && !observation.changed(){closing=true;controls.close();pty.stop();}
                        if matches!(result, Err(Error::Internal)){error=Some("resize_incomplete");closing=true;controls.close();pty.stop();}
                        let _=reply.send(result);
                    },
                    #[cfg(target_os = "linux")]
                    Some(Control::Grid(grant,id,action,reply))=>{
                        let valid = grant.normal_session() && !id.is_nil();
                        let same = grid.as_ref().is_some_and(|g| g.id==id && g.grant.id()==grant.id());
                        let occupied=grid.is_some();
                        let mut result = if !valid { Err(Error::Unauthorized) } else { match action {
                            super::GridAction::Acquire(geometry) => {
                                if grid.is_some() && !same { Ok("busy") }
                                else if same {
                                    if validate_grid(&terminal,geometry).is_err() { Err(Error::InvalidInput) }
                                    else {
                                        let lease=grid.as_mut().expect("same grid");
                                        let applied=if lease.applied==geometry {Ok(())} else {apply_grid(&mut pty,&mut terminal,&mut context,&mut prompt,&mut publisher,geometry)};
                                        applied.map(|()| { lease.applied=geometry;lease.expires=Instant::now()+Duration::from_secs(30);"acquired" })
                                    }
                                }
                                else if validate_grid(&terminal,geometry).is_err() { Err(Error::InvalidInput) }
                                else { match (pty.geometry(), grant.cancellation()) {
                                    (Ok(baseline), Ok(cancel)) => {
                                        match apply_grid(&mut pty,&mut terminal,&mut context,&mut prompt,&mut publisher,geometry) {
                                            Ok(()) => { let invalidations=grant.memo_invalidations(); grid=Some(GridLease { grant,id,cancel,invalidations,expires:Instant::now()+Duration::from_secs(30),baseline,applied:geometry,ordinary:None }); Ok("acquired") },
                                            Err(e)=>Err(e),
                                        }
                                    }, _ => Err(Error::Conflict),
                                }}
                            },
                            super::GridAction::Update(geometry) => {
                                if !same { Ok("stale") }
                                else if validate_grid(&terminal,geometry).is_err() { Err(Error::InvalidInput) }
                                else {
                                    let lease=grid.as_mut().expect("same grid");
                                    let applied=if lease.applied==geometry { Ok(()) } else {apply_grid(&mut pty,&mut terminal,&mut context,&mut prompt,&mut publisher,geometry)};
                                    applied.map(|()| {lease.applied=geometry;lease.expires=Instant::now()+Duration::from_secs(30);"updated"})
                                }
                            },
                            super::GridAction::Release => {
                                if !same { Ok("stale") } else {
                                    let lease=grid.take().expect("same grid");
                                    let restore=lease.ordinary.filter(|(g,_)|g.check().is_ok()).map_or(lease.baseline,|(_,v)|v);
                                    if restore==lease.applied { Ok("released") } else { apply_grid(&mut pty,&mut terminal,&mut context,&mut prompt,&mut publisher,restore).map(|()|"released").map_err(|_|Error::Internal) }
                                }
                            },
                        }};
                        if matches!(result, Ok("released")) || (!occupied && matches!(result, Ok("acquired"))) {
                            if publisher.grid_changed().is_err() { result=Err(Error::Internal); }
                        }
                        if matches!(result, Err(Error::Internal)){error=Some("resize_incomplete");closing=true;controls.close();pty.stop();}
                        if result.is_ok() && !observation.changed(){closing=true;controls.close();pty.stop();}
                        let _=reply.send(result.map(|status|(status,publisher.grid_generation())));
                    },
                }
            },
        }
    }
    prompt.reject();
    controls.close();
    while let Some(control) = controls.recv().await {
        match control {
            Control::BindTheme(_) => {}
            #[cfg(all(test, target_os = "linux"))]
            Control::InternalStop(reply) => {
                drop(reply);
            }
            #[cfg(all(test, target_os = "linux"))]
            Control::GraphForTest(reply) => {
                let _ = reply.send(None);
            }
            #[cfg(all(test, target_os = "linux"))]
            Control::GraphicsForTest(reply) => {
                drop(reply);
            }
            #[cfg(all(test, target_os = "linux"))]
            Control::PauseReadForTest(_, _) => {}
            Control::Agent(job) => job.reject(crate::runtime::agents::Failure::Cancelled),
            #[cfg(target_os = "linux")]
            Control::DisplaySeen { reply, .. } => {
                let _ = reply.send(Err(Error::Closed));
            }
            #[cfg(target_os = "linux")]
            Control::MixedGraphTail(request) => {
                let _ = request.reply.send(Err(Error::Closed));
            }
            #[cfg(target_os = "linux")]
            Control::RemoteGraphTail(request) => {
                let _ = request.reply.send(Err(Error::Closed));
            }
            #[cfg(target_os = "linux")]
            Control::GraphTail(request) => {
                let _ = request.reply.send(Err(Error::Closed));
            }
            #[cfg(target_os = "linux")]
            Control::AgentKeys(input) => input.reply_with(Err(Error::Conflict)),
            #[cfg(target_os = "linux")]
            Control::StartInput(input) => {
                let _ = input.reply.send(Err(Error::Conflict));
            }
            #[cfg(target_os = "linux")]
            Control::ForkInput(input) => {
                let _ = input.reply.send(Err(Error::Conflict));
            }
            #[cfg(target_os = "linux")]
            Control::ApprovalPin(_, _, reply) => {
                let _ = reply.send(None);
            }
            #[cfg(target_os = "linux")]
            Control::GraphDeliveryTake(_, _, reply) => {
                let _ = reply.send(None);
            }
            #[cfg(target_os = "linux")]
            Control::NoticeActor(_, _, reply) => {
                let _ = reply.send(None);
            }
            #[cfg(target_os = "linux")]
            Control::DesktopActor(_, _, _, _, reply) => {
                let _ = reply.send(None);
            }
            #[cfg(target_os = "linux")]
            Control::DesktopCandidate(_, _, reply) => {
                let _ = reply.send(None);
            }
            #[cfg(target_os = "linux")]
            Control::ApprovalReply(input) => {
                let _ = input.reply.send(Err(Error::Conflict));
            }
            #[cfg(target_os = "linux")]
            Control::RemoteApprovalReply(input) => {
                let _ = input.reply.send(Err(Error::Conflict));
            }
            Control::Observe(reply) => {
                let _ = reply.send(Err(Error::Closed));
            }
            Control::Info(reply) => {
                let _ = reply.send(Err(Error::Closed));
            }
            Control::AutoResumeInput(_) => {}
            Control::Input(_, _, reply) => {
                let _ = reply.send(Err(Error::Conflict));
            }
            #[cfg(target_os = "linux")]
            Control::PromptInput(input) => input.reply_with(Err(Error::Conflict)),
            #[cfg(target_os = "linux")]
            Control::Grid(_, _, _, reply) => {
                let _ = reply.send(Err(Error::Conflict));
            }
            Control::Resize(_, _, reply) => {
                let _ = reply.send(Err(Error::Conflict));
            }
            #[cfg(target_os = "linux")]
            Control::PrepareHandoff(reply) => {
                let _ = reply.send(Err(Error::Closed));
            }
            #[cfg(target_os = "linux")]
            Control::ResumeHandoff => {}
        }
    }
    observation.drain().await;
    let exit = observer
        .wait()
        .await
        .map_err(|_| Error::ShutdownIncomplete)?;
    if !complete(&exit) {
        return Err(Error::ShutdownIncomplete);
    }
    publisher.publish(&terminal, true, Some(&exit), error);
    Ok(FinalPane {
        terminal: Some(terminal),
        exit,
        error,
        owner_joined: true,
        render_sequence: publisher.sequence(),
    })
}

#[cfg(all(test, target_os = "linux"))]
mod tests {
    use super::*;
    use crate::runtime::lifecycle::Clients;
    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn local_prompt_callback_does_not_wait_for_manual_input_mutex() {
        use crate::runtime::{
            http::AgentHttpFixture, panes::Operation, test_graph_pty::recording_key_agent,
        };
        use sodashitsu_agent_observation::{Evidence, Request};
        use std::sync::{atomic::Ordering, mpsc};
        use uuid::Uuid;

        let fixture = AgentHttpFixture::new().await;
        let (program, _, _) = recording_key_agent(&fixture.root.join("local-lock-order"));
        let shared = &fixture.server.shared;
        let created = shared
            .panes
            .call(
                fixture.secret(),
                Operation::Create {
                    cwd: fixture.root.to_str().unwrap().into(),
                    shell: program.to_str().unwrap().into(),
                },
            )
            .await
            .unwrap();
        let workspace: Uuid = serde_json::from_value(created["workspace_id"].clone()).unwrap();
        let pane: Uuid = serde_json::from_value(created["pane_id"].clone()).unwrap();
        let status: serde_json::Value = fixture
            .client
            .get(format!(
                "{}/api/v1/panes/{pane}/status",
                fixture.server.url()
            ))
            .header("cookie", &fixture.cookie)
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        let run: Uuid = serde_json::from_value(status["run_id"].clone()).unwrap();
        let target = Request::new(workspace, pane, run).unwrap();
        let lease = shared
            .clients
            .register(&shared.auth, fixture.secret())
            .unwrap();
        let grant = lease.grant(&shared.auth).unwrap();
        let caller = shared.agents.caller(fixture.secret()).unwrap();
        let agent = tokio::time::timeout(Duration::from_secs(6), async {
            loop {
                let held = shared.agents.bind_held(caller.clone(), target).unwrap();
                // Admission and the owner can both report the existing per-run interval.
                let observed = match shared.agents.admit(held) {
                    Ok(admission) => shared.panes.observe_agent(admission).await,
                    Err(error) => Err(error),
                };
                match observed {
                    Ok(reply) => {
                        if let Some(agent) = reply
                            .agent()
                            .filter(|a| a.evidence() == Evidence::ScreenIdle)
                        {
                            break agent;
                        }
                    }
                    Err(crate::runtime::agents::Failure::Busy) => (),
                    Err(error) => panic!("held actor setup failed: {error:?}"),
                }
                tokio::time::sleep(crate::runtime::agents::RUN_INTERVAL).await;
            }
        })
        .await
        .unwrap();
        let target = shared.agents.bind(caller, target).unwrap();
        let binding = shared.panes.binding_scope(target).await.unwrap();
        let generation = binding.run().manual_input_generation();
        let (proof, actor_gate) = binding
            .notice_actor(agent.id(), agent.kind())
            .await
            .unwrap();
        let scope = PromptAuthority::Local {
            checked: None,
            binding: binding.clone(),
            grant,
            actor_gate,
            proof,
            agent_id: agent.id(),
            manual_input: generation,
            deadline: Instant::now() + Duration::from_secs(8),
            text: Arc::from("hello"),
        };
        let guard = binding
            .run()
            .lock_manual_input_generation(generation)
            .unwrap();
        let (send, receive) = mpsc::channel();
        let thread_scope = scope.clone();
        let worker = std::thread::spawn(move || {
            let result = thread_scope.with_current(|| 42);
            let _ = send.send(result);
        });
        let while_locked = receive.recv_timeout(Duration::from_secs(1));
        drop(guard);
        let joined = worker.join();
        // Advance the same generation that manual input updates, under its real gate.
        let guard = binding
            .run()
            .lock_manual_input_generation(generation)
            .unwrap();
        binding
            .run()
            .activity
            .manual_input
            .store(generation.saturating_add(1), Ordering::Release);
        drop(guard);
        let after_input = scope.with_current(|| 43);
        drop(scope);
        drop(binding);
        drop(lease);
        fixture.finish().await;
        assert!(joined.is_ok());
        assert_eq!(
            while_locked.ok(),
            Some(Some(42)),
            "callback waited for the manual-input mutex"
        );
        assert_eq!(
            after_input, None,
            "changed manual-input generation must reject the callback"
        );
    }

    fn spec() -> SpawnSpec {
        SpawnSpec {
            program: "/bin/sh".into(),
            args: vec!["-c".into(), "sleep 60".into()],
            cwd: "/tmp".into(),
            env: [("PATH".into(), "/usr/bin:/bin".into())].into(),
            geometry: Geometry::default(),
        }
    }
    #[tokio::test]
    async fn owner_revokes_a_prompt_before_acknowledging_a_manual_enqueue() {
        let pty = Pty::spawn(spec(), Limits::default()).unwrap();
        let mut exit = pty.exit_observer();
        let gate = Arc::new(InputGate::default());
        let prompt = PromptVerification {
            active: Some(Arc::downgrade(&gate)),
            ..Default::default()
        };
        assert!(gate.is_current());
        prompt.enqueue_manual(&pty, b"manual").unwrap();
        assert!(!gate.is_current());
        pty.stop();
        tokio::time::timeout(Duration::from_secs(3), exit.wait())
            .await
            .unwrap()
            .unwrap();
    }

    async fn reopen(path: &std::path::Path) -> Arc<StateFiles> {
        tokio::time::timeout(Duration::from_secs(3), async {
            loop {
                match StateFiles::open(path.to_owned(), Clients::new()).await {
                    Ok((files, _)) => return files,
                    Err(Error::StateInUse) => tokio::time::sleep(Duration::from_millis(1)).await,
                    Err(error) => panic!("unexpected reopen category {error:?}"),
                }
            }
        })
        .await
        .unwrap()
    }
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn unknown_child_outcome_keeps_namespace_closed_until_runtime_ownership_ends() {
        let path = std::env::temp_dir().join(format!(
            "soda-unknown-child-{}",
            sodashitsu_domain::new_id().unwrap()
        ));
        let (files, _) = StateFiles::open(path.clone(), Clients::new())
            .await
            .unwrap();
        let mut lease = tokio::spawn(retain_until_reaped(files, None));
        let held = matches!(
            StateFiles::open(path.clone(), Clients::new()).await,
            Err(Error::StateInUse)
        );
        let pending = tokio::time::timeout(Duration::from_millis(30), &mut lease)
            .await
            .is_err();
        // Only this test simulates runtime teardown. No product caller can abort the lease observer.
        lease.abort();
        let _ = lease.await;
        let files = reopen(&path).await;
        drop(files);
        std::fs::remove_dir_all(path).unwrap();
        assert!(held && pending);
    }
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn cold_result_drop_keeps_new_process_lease_until_independent_observer_settles() {
        let path = std::env::temp_dir().join(format!(
            "soda-spawn-result-owner-{}",
            sodashitsu_domain::new_id().unwrap()
        ));
        let (files, _) = StateFiles::open(path.clone(), Clients::new())
            .await
            .unwrap();
        let permit = Arc::new(Semaphore::new(2)).acquire_owned().await.unwrap();
        let (entered, started) = oneshot::channel();
        let (release, blocked) = std::sync::mpsc::channel::<()>();
        let callback = tokio::task::spawn_blocking(move || {
            let started = spawn_owned(
                spec(),
                files,
                permit,
                StartLocation::Configured(None),
                || Ok(()),
            )
            .unwrap();
            let _ = entered.send(started.observer.clone());
            let _ = blocked.recv();
            started
        });
        let requester = tokio::spawn(callback);
        let mut observer = started.await.unwrap();
        requester.abort();
        let _ = requester.await;
        // Record the assertion, but always clean up the owned process before failing a negative control.
        let opened = StateFiles::open(path.clone(), Clients::new()).await;
        let held = matches!(opened, Err(Error::StateInUse));
        drop(opened);
        drop(release);
        let report = tokio::time::timeout(Duration::from_secs(4), observer.wait())
            .await
            .unwrap()
            .unwrap();
        let files = reopen(&path).await;
        drop(files);
        std::fs::remove_dir_all(path).unwrap();
        assert!(
            held,
            "new-process lease was released before result delivery and child cleanup"
        );
        assert!(
            report.leader_reaped && !report.timed_out && !report.group_signal_error,
            "{report:?}"
        );
        // Dropping the output consumer can leave io_drained=false; this is not a successful drain.
    }
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn natural_pane_eof_closes_the_send_gate_before_draining_controls() {
        let path = std::env::temp_dir().join(format!(
            "soda-pane-eof-gate-{}",
            sodashitsu_domain::new_id().unwrap()
        ));
        let (files, _) = StateFiles::open(path.clone(), Clients::new())
            .await
            .unwrap();
        let release = path.join("child-may-exit");
        let mut child = spec();
        child.args = vec![
            "-c".into(),
            "while [ ! -e \"$1\" ]; do sleep .01; done".into(),
            "pane-eof".into(),
            release.clone().into_os_string(),
        ];
        let mut handle = start(
            child,
            files,
            Arc::new(Semaphore::new(2)),
            RenderBudget::default(),
            None,
        )
        .await
        .unwrap();
        let binding = handle.binding_run();
        assert!(binding.is_current());
        let drain = handle.send.clone().reserve_owned().await.unwrap();
        std::fs::write(release, b"exit").unwrap();
        tokio::time::timeout(Duration::from_secs(4), handle.send.closed())
            .await
            .unwrap();
        let owner_still_draining = !handle.finished();
        let gate_closed = binding.send_gate.while_open(|| ()).is_none();
        let current = binding.is_current();
        drop(drain);
        tokio::time::timeout(Duration::from_secs(4), handle.finish())
            .await
            .unwrap()
            .unwrap();
        drop(handle);
        let files = reopen(&path).await;
        drop(files);
        std::fs::remove_dir_all(path).unwrap();
        assert!(owner_still_draining && !current);
        assert!(
            gate_closed,
            "natural EOF left the physical send gate open during drain"
        );
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn aborted_pane_owner_stops_child_and_joins_independent_lease_owner() {
        let path = std::env::temp_dir().join(format!(
            "soda-pane-abort-owner-{}",
            sodashitsu_domain::new_id().unwrap()
        ));
        let (files, _) = StateFiles::open(path.clone(), Clients::new())
            .await
            .unwrap();
        let mut handle = start(
            spec(),
            files,
            Arc::new(Semaphore::new(2)),
            RenderBudget::default(),
            None,
        )
        .await
        .unwrap();
        let binding = handle.binding_run();
        handle.task.as_ref().unwrap().abort();
        let opened = StateFiles::open(path.clone(), Clients::new()).await;
        let held = matches!(opened, Err(Error::StateInUse));
        drop(opened);
        tokio::time::timeout(Duration::from_secs(4), handle.send.closed())
            .await
            .unwrap();
        let gate_closed_before_finish = binding.send_gate.while_open(|| ()).is_none();
        let outcome = tokio::time::timeout(Duration::from_secs(4), handle.finish())
            .await
            .unwrap();
        let failed = match &outcome {
            Err(Error::ShutdownIncomplete) => true,
            Ok(final_pane) => !final_pane.owner_joined && final_pane.error == Some("owner_lost"),
            _ => false,
        };
        let report = handle.observer.wait().await.unwrap();
        assert!(
            report.leader_reaped && !report.timed_out && !report.group_signal_error,
            "{report:?}"
        );
        assert!(
            failed,
            "a lost owner must not be reported as completed cleanup"
        );
        drop(handle);
        let files = reopen(&path).await;
        drop(files);
        std::fs::remove_dir_all(path).unwrap();
        assert!(held);
        assert!(gate_closed_before_finish);
    }

    // Run the actual owner and PTY with a terminal whose input was accepted before
    // EOF. This exposes the terminal retained by FinalPane after the owner exits.
    async fn finish_with_terminal(terminal: LiveSession) -> FinalPane {
        let mut child = spec();
        child.args = vec!["-c".into(), "exit 0".into()];
        let pty = Pty::spawn(child, Limits::default()).unwrap();
        let observer = pty.exit_observer();
        let (_send, receiver) = mpsc::channel(8);
        let (finished, _completed) = watch::channel(None);
        let (_stop_send, stop) = watch::channel(false);
        let mut controls = OwnerControls {
            receiver,
            finished,
            send_gate: Arc::new(RunSendGate::default()),
        };
        tokio::time::timeout(
            Duration::from_secs(4),
            run(
                pty,
                terminal,
                observer,
                &mut controls,
                stop,
                RenderBudget::default(),
                Arc::new(observation::Activity::default()),
                None,
            ),
        )
        .await
        .unwrap()
        .unwrap()
    }

    #[tokio::test]
    async fn owner_eof_flushes_sync_and_discards_incomplete_graphics() {
        let mut terminal = LiveSession::new(
            LiveConfig::default(),
            QueryContext::default(),
            ResponseRole::Owner,
        )
        .unwrap();
        assert!(terminal.graphics_deadline().is_none());
        terminal
            .feed(b"\x1b_Ga=T,s=1,v=1,c=1,r=1,m=1\x1b\\\x1b[?2026hvisible")
            .unwrap();
        assert!(terminal.graphics_deadline().is_some());
        assert!(terminal.next_deadline().is_some());
        let final_pane = finish_with_terminal(terminal).await;
        assert_eq!(final_pane.error, None);
        let terminal = final_pane.terminal.unwrap();
        assert!(terminal.graphics_deadline().is_none());
        assert!(terminal.next_deadline().is_none());
        assert_eq!(
            terminal.view().active().cell(0, 0).unwrap().character(),
            'v'
        );
    }

    #[tokio::test]
    async fn owner_eof_discards_incomplete_graphics_even_when_poisoned() {
        let mut terminal = LiveSession::new(
            LiveConfig::default(),
            QueryContext::default(),
            ResponseRole::Owner,
        )
        .unwrap();
        terminal
            .feed(b"\x1b_Ga=T,s=1,v=1,c=1,r=1,m=1\x1b\\")
            .unwrap();
        assert!(terminal.feed(&b"\x1b[5n".repeat(1500)).is_err());
        assert!(terminal.is_poisoned());
        assert!(terminal.graphics_deadline().is_none());
        let final_pane = finish_with_terminal(terminal).await;
        assert_eq!(final_pane.error, Some("terminal_resource_limit"));
        let terminal = final_pane.terminal.unwrap();
        assert!(terminal.is_poisoned());
        assert!(terminal.graphics_deadline().is_none());
    }

    async fn assert_owner_reclaims_idle_graphics(script: &str, context: QueryContext) {
        let mut child = spec();
        child.args = vec!["-c".into(), script.into()];
        let pty = Pty::spawn(child, Limits::default()).unwrap();
        let observer = pty.exit_observer();
        let (send, receiver) = mpsc::channel(8);
        let (finished, _completed) = watch::channel(None);
        let (stop_send, stop) = watch::channel(false);
        let mut controls = OwnerControls {
            receiver,
            finished,
            send_gate: Arc::new(RunSendGate::default()),
        };
        let terminal =
            LiveSession::new(LiveConfig::default(), context, ResponseRole::Owner).unwrap();
        assert!(terminal.graphics_deadline().is_none());
        let owner = tokio::spawn(async move {
            run(
                pty,
                terminal,
                observer,
                &mut controls,
                stop,
                RenderBudget::default(),
                Arc::new(observation::Activity::default()),
                None,
            )
            .await
        });
        let deadline = tokio::time::timeout(Duration::from_secs(4), async {
            loop {
                let (reply, received) = oneshot::channel();
                send.send(Control::GraphicsForTest(reply)).await.unwrap();
                let (graphics, sync) = received.await.unwrap();
                assert!(sync.is_none());
                if let Some(deadline) = graphics {
                    break deadline;
                }
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
        })
        .await
        .unwrap();
        tokio::time::sleep_until((deadline + Duration::from_millis(200)).into()).await;
        let (reply, received) = oneshot::channel();
        send.send(Control::GraphicsForTest(reply)).await.unwrap();
        let (graphics, sync) = received.await.unwrap();
        let _ = stop_send.send(true);
        let final_pane = tokio::time::timeout(Duration::from_secs(4), owner)
            .await
            .unwrap()
            .unwrap()
            .unwrap();
        assert_eq!(final_pane.error, None);
        assert!(graphics.is_none(), "owner did not wake to reclaim graphics");
        assert!(sync.is_none());
    }

    #[tokio::test]
    async fn owner_reclaims_idle_kitty_at_its_deadline() {
        assert_owner_reclaims_idle_graphics(
            "printf '\\033_Ga=T,s=1,v=1,c=1,r=1,m=1\\033\\\\'; sleep 30",
            QueryContext::default(),
        )
        .await;
    }

    #[tokio::test]
    async fn owner_reclaims_idle_sixel_at_its_deadline() {
        assert_owner_reclaims_idle_graphics(
            "printf '\\033P0;1q\"1;1;1;1?'; sleep 30",
            QueryContext {
                cell_pixels: Some(CellPixels::new(2, 2).unwrap()),
                ..QueryContext::default()
            },
        )
        .await;
    }
}

#[cfg(all(test, target_os = "linux"))]
mod task_tests;
