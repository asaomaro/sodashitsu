#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub(in crate::runtime) struct WorkspaceCloseRequest {
    pub workspace_id: uuid::Uuid,
    pub action: WorkspaceCloseAction,
}
#[derive(serde::Deserialize)]
#[serde(tag = "op", rename_all = "snake_case", deny_unknown_fields)]
pub(in crate::runtime) enum WorkspaceCloseAction {
    InspectClose {},
    CloseConfirmed { digest: [u8; 32] },
    InspectLinked {},
    CloseLinked { digest: [u8; 32] },
}
mod display_author;
pub(in crate::runtime) use display_author::DisplayAuthor;
mod graph;
mod graph_delivery;
pub(in crate::runtime) use graph_delivery::{
    GraphEndpoint, GraphWrite, LimitEvent, SupervisionWrite,
};
mod agent_names;
pub(in crate::runtime) mod graph_history;
mod graph_sampling;
mod graph_worktrees;
mod hub;
pub(in crate::runtime) use hub::agent_start::Receipts as StartReceipts;
pub(in crate::runtime) use hub::fork_child::{
    ForkChild, ForkMspWrite, ForkReservation, ForkSource,
};
pub(in crate::runtime) use hub::graph_remote_input;
pub(in crate::runtime) use hub::remote_approval_recipients;
mod notifications;
pub(in crate::runtime) use notifications::{
    CompletionScope, NoticeSummaryAuthority, NoticeSummaryKey, NotificationRequest,
    NotificationWrite, ObservedLiveNotices, ObservedNotice, ReplyAdmission, ReplyBinding,
    WorkspaceChanges,
};
mod source;
pub(super) use source::Source;
#[cfg(test)]
pub(super) use source::scope_snapshot;
mod owner;
pub(in crate::runtime) use owner::BindingRun as NameBindingRun;
mod preview;
pub(super) use preview::preparations::transfer::{
    TransferJob as PreviewTransferJob, TransferProof as PreviewTransferProof,
    TransferRequest as PreviewTransferRequest, TransferResult as PreviewTransferResult,
    TransferSource as PreviewTransferSource,
};
pub(super) use preview::preparations::{
    OfferJob as PreviewOfferJob, PreparationJob as PreviewPreparationJob,
    Proof as PreviewPreparationProof, ResultReply as PreviewPreparationResult,
};
pub(super) type PreviewHttpJob =
    preview::preparations::Job<sodashitsu_protocol::web_preview::http::Request>;
pub(super) type PreviewSocketJob =
    preview::preparations::Job<sodashitsu_protocol::web_preview::app_socket::Request>;
pub(super) type PreviewOfferResult =
    preview::preparations::ResultReply<sodashitsu_protocol::web_preview::offers::Reply>;
type PaneOpenResult = std::result::Result<
    std::result::Result<
        preview::preparations::PendingPaneOpen,
        sodashitsu_protocol::web_preview::Failure,
    >,
    sodashitsu_protocol::pane_invocation::Failure,
>;
pub(super) use preview::{
    Action as PreviewAction, HelperJob as PreviewHelperJob, HelperProof as PreviewHelperProof,
    ManagedViewer as ManagedPreviewViewer, Pending as PendingPreview, RemoteViewerRequest,
    WsCommand as WsPreview,
};
#[cfg(all(test, target_os = "linux"))]
pub(super) struct PreviewPublication {
    point: PreviewTestPoint,
    pub(super) ready: tokio::sync::Notify,
    pub(super) resume: tokio::sync::Notify,
    pub(super) suppress_response: std::sync::atomic::AtomicBool,
    pub(super) admission: std::sync::OnceLock<Arc<super::lifecycle::RunSendGate>>,
    pub(super) actor: std::sync::OnceLock<super::bridge::realm::WeakActor>,
    pub(super) helper_lease: std::sync::OnceLock<sodashitsu_protocol::web_preview::helper::Lease>,
    pub(super) preparation: std::sync::OnceLock<PreviewPreparationEvidence>,
    pub(super) stream_data: std::sync::OnceLock<PreviewTransferEvidence>,
    pub(super) readiness_connection: std::sync::OnceLock<uuid::Uuid>,
    pub(super) active_offers: std::sync::OnceLock<(u32, Vec<uuid::Uuid>)>,
    pub(super) pane_close: std::sync::Mutex<Option<PreviewPaneClosePause>>,
}
#[cfg(all(test, target_os = "linux"))]
pub(super) enum PreviewEvidence {
    Helper(sodashitsu_protocol::web_preview::helper::Lease),
    Preparation(PreviewPreparationEvidence),
    TransferData(PreviewTransferEvidence),
    Readiness(uuid::Uuid),
    Active(u32, Vec<uuid::Uuid>),
    PaneClose(PreviewPaneClosePause),
}

#[cfg(all(test, target_os = "linux"))]
pub(super) struct PreviewPaneClosePause {
    pub(super) reached: tokio::sync::oneshot::Receiver<()>,
    pub(super) resume: std::sync::mpsc::Sender<()>,
}

#[cfg(all(test, target_os = "linux"))]
#[derive(serde::Serialize)]
pub(super) struct PreviewPreparationEvidence {
    #[serde(skip)]
    pub(super) connection: uuid::Uuid,
    pub(super) request_id: uuid::Uuid,
    #[serde(flatten)]
    pub(super) lease: sodashitsu_protocol::web_preview::helper::Lease,
}

#[cfg(all(test, target_os = "linux"))]
#[derive(serde::Serialize)]
pub(super) struct PreviewTransferEvidence {
    #[serde(skip)]
    pub(super) connection: uuid::Uuid,
    #[serde(skip)]
    pub(super) rpc_id: u32,
    pub(super) stream_id: uuid::Uuid,
}

#[cfg(all(test, target_os = "linux"))]
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum PreviewTestPoint {
    BeforeCommit,
    BeforePublication,
    BeforePreparationPublication,
    BeforeActivePublication,
    BeforeOfferPublication,
    BeforeReadinessPublication,
    BeforePaneOpenWait,
    BeforePaneOpenPublication,
    AfterPaneOpenPrefix,
    BeforeHttpData,
    BeforeAppSocketData,
    BeforeFlush,
}
mod question;
pub(crate) mod render;
pub(in crate::runtime) use hub::prompt_input::{
    PromptActor, PromptReadiness, PromptScope, ScheduledTarget,
};
pub(in crate::runtime) use question::{QuestionAuthor, QuestionOrigin};
mod snapshot;
mod work_binding;
use super::{
    Error, Result,
    lifecycle::{Clients, ConnectionGrant, Status},
    storage::StateFiles,
};
use crate::auth::{AuthService, Secret};
pub(in crate::runtime) use hub::desktop_conversation::ActionTarget as DesktopActionTarget;
pub(in crate::runtime) use hub::graph_remote_input::RemoteSourceAuthority;
pub(in crate::runtime) use owner::BindingRun;
pub(in crate::runtime) use owner::{GraphDeliveryProof, GraphSelection, PinnedActor};
use sodashitsu_domain::SessionDocument;
use sodashitsu_pty::Geometry;
use std::{path::Path, sync::Arc};
use tokio::{
    sync::{Mutex, mpsc, oneshot, watch},
    task::JoinHandle,
};
use uuid::Uuid;
pub(in crate::runtime) use work_binding::{BindingScope, UsageReportAuthority};

#[derive(Clone, Copy)]
pub(super) enum TerminalTabEdit {
    Focus,
    ToggleZoom,
    Split(sodashitsu_domain::Direction),
}

#[derive(Clone, Copy)]
pub(super) enum GridAction {
    Acquire(Geometry),
    Update(Geometry),
    Release,
}

pub(super) enum Operation {
    TerminalLaunch(
        sodashitsu_protocol::terminal_launch::Request,
        ConnectionGrant,
    ),
    Create {
        cwd: String,
        shell: String,
    },
    InitialTerminalTab {
        cwd: String,
        shell: String,
    },
    EditTerminalTab(
        TerminalTabEdit,
        sodashitsu_protocol::local_tui::TabFocus,
        ConnectionGrant,
        Option<ObservedNotice>,
    ),
    CaptureTransferScreen(uuid::Uuid, uuid::Uuid, uuid::Uuid, ConnectionGrant),
    TransferTerminalPane(
        sodashitsu_protocol::local_tui::TransferRequest,
        ConnectionGrant,
    ),
    ArrangeTerminalPane(
        sodashitsu_protocol::local_tui::ArrangementRequest,
        ConnectionGrant,
    ),
    ManageTerminalPane(
        sodashitsu_protocol::local_tui::PaneManagementRequest,
        ConnectionGrant,
    ),
    RunCustomCommand(
        sodashitsu_protocol::custom_commands::Run,
        ConnectionGrant,
        Arc<super::custom_commands::Service>,
    ),
    CloseCustomPopup(Uuid, ConnectionGrant),
    ManageTerminalWorkspace(
        sodashitsu_protocol::local_tui::WorkspaceManagementRequest,
        ConnectionGrant,
    ),
    ManageWebWorkspaceClose(WorkspaceCloseRequest, ConnectionGrant),
    ManageTerminalTab(
        sodashitsu_protocol::local_tui::TabManagementRequest,
        ConnectionGrant,
    ),
    WorkspaceOrganization(sodashitsu_protocol::workspace_organization::Request),
    WorkspaceOrganizationItems(ConnectionGrant),
    WorktreeManagement(
        sodashitsu_protocol::worktree_management::Request,
        ConnectionGrant,
        Arc<crate::runtime::git_history::Broker>,
    ),
    WorkspaceOrganizationItem(
        sodashitsu_protocol::workspace_organization::Request,
        ConnectionGrant,
    ),
    Remove(Uuid),
    Edit(sodashitsu_domain::Edit),
    App(crate::runtime::apps::control::AppJob),
    Info(Uuid),
    Status(Uuid),
    ResourceRoots(ConnectionGrant, oneshot::Sender<Vec<ResourceRoot>>),
    DisplaySubscribe(
        sodashitsu_protocol::agent_display::Pane,
        ConnectionGrant,
        oneshot::Sender<(
            tokio::sync::watch::Receiver<owner::observation::DisplayValue>,
            BindingRun,
        )>,
    ),
    DisplaySeen(sodashitsu_protocol::agent_display::Seen, ConnectionGrant),
    DisplayInterest(
        Vec<sodashitsu_protocol::agent_display::Pane>,
        ConnectionGrant,
        crate::runtime::caller::CallerGrant,
        std::sync::Weak<()>,
    ),
    GraphRead(ConnectionGrant),
    ConfirmProjection(Uuid, Uuid, ConnectionGrant),
    Start(Uuid),
    UploadRun(Uuid, Uuid, ConnectionGrant, oneshot::Sender<BindingRun>),
    Stop(Uuid, Uuid, ConnectionGrant),
    DesktopStop(DesktopActionTarget),
    Input(Uuid, Uuid, ConnectionGrant, Vec<u8>),
    Resize(Uuid, Uuid, ConnectionGrant, Geometry),
    Grid(Uuid, Uuid, ConnectionGrant, Uuid, GridAction),
    Observe(
        Uuid,
        Uuid,
        ConnectionGrant,
        oneshot::Sender<Result<render::Receiver>>,
    ),
}
impl Operation {
    fn touches_only_live_pane(&self) -> bool {
        matches!(
            self,
            Self::Info(_)
                | Self::Status(_)
                | Self::ResourceRoots(..)
                | Self::DisplaySubscribe(..)
                | Self::DisplaySeen(..)
                | Self::DisplayInterest(..)
                | Self::GraphRead(_)
                | Self::ConfirmProjection(..)
                | Self::Stop(..)
                | Self::DesktopStop(..)
                | Self::Input(..)
                | Self::Resize(..)
                | Self::Grid(..)
                | Self::Observe(..)
                | Self::UploadRun(..)
        )
    }
}
struct AuthenticatedJob {
    secret: Secret,
    operation: Operation,
    reply: oneshot::Sender<Result<serde_json::Value>>,
}

pub(in crate::runtime) enum GraphSettingsRequest {
    Screen,
    Links,
    ForkOrigins,
    Layout,
    Arrangement {
        deadline: std::time::Instant,
    },
    Move {
        request: sodashitsu_domain::graph_links::MoveRequest,
        deadline: std::time::Instant,
    },
    Update {
        patch: sodashitsu_domain::graph_links::Patch,
        deadline: std::time::Instant,
    },
}
#[derive(Clone)]
pub(super) enum ReportKind {
    Parent,
    Subagents,
    WorkBinding,
    Usage,
    Child {
        id: sodashitsu_protocol::subagent_report::Id,
        revision: Uuid,
        require_active: bool,
    },
    ChildUsage {
        id: sodashitsu_protocol::subagent_report::Id,
        revision: Uuid,
        started_at: Option<u64>,
        require_active: bool,
    },
}
pub(super) enum ReportSnapshot {
    Parent(sodashitsu_protocol::agent_report::State),
    Subagents(sodashitsu_protocol::subagent_report::Snapshot, Option<Uuid>),
    WorkBinding(BindingScope),
    Child(BindingScope, bool),
    ChildUsage(
        BindingScope,
        Option<u64>,
        bool,
        Option<sodashitsu_protocol::agent_report::ChildUsageProof>,
    ),
}
struct ReportRead {
    target: super::agents::Target,
    kind: ReportKind,
    deadline: tokio::time::Instant,
    reply: oneshot::Sender<super::agents::Result<ReportSnapshot>>,
    _permit: tokio::sync::OwnedSemaphorePermit,
}
pub(in crate::runtime) struct GraphRemoteGuard {
    lane: Uuid,
    send: mpsc::Sender<Job>,
}
impl Drop for GraphRemoteGuard {
    fn drop(&mut self) {
        let send = self.send.clone();
        let lane = self.lane;
        if let Ok(runtime) = tokio::runtime::Handle::try_current() {
            runtime.spawn(async move {
                let _ = send.send(Job::GraphRemoteRelease(lane)).await;
            });
        }
    }
}

#[cfg(target_os = "linux")]
pub(in crate::runtime) struct PreparedHandoffPane {
    pub pane_id: Uuid,
    pub fd: sodashitsu_pty::HandoffFd,
    pub screen: String,
    pub run_id: Option<Uuid>,
    pub capability: Option<String>,
}

#[cfg(target_os = "linux")]
pub(in crate::runtime) struct AdoptedPane {
    pub pane_id: Uuid,
    pub fd: std::os::fd::OwnedFd,
    pub pid: u32,
    pub screen: String,
    pub run_id: Option<Uuid>,
    pub capability: Option<String>,
}

pub(in crate::runtime) struct ViewModelPaneRun {
    pub workspace_id: Uuid,
    pub tab_id: Uuid,
    pub pane_id: Uuid,
    pub run_id: Uuid,
    pub display: DisplayValue,
}

enum Job {
    AutoStartTerminal(Uuid, oneshot::Sender<Result<()>>),
    EnsureNotEmpty(String, String, oneshot::Sender<Result<()>>),
    SendPaneInput(Uuid, Vec<u8>, oneshot::Sender<Result<()>>),
    SnapshotPaneText(Uuid, oneshot::Sender<Result<String>>),
    FlushPaneHistories(oneshot::Sender<usize>),
    ViewModelSnapshot(oneshot::Sender<Result<(SessionDocument, Vec<ViewModelPaneRun>)>>),
    ApplyEdit(
        sodashitsu_domain::Edit,
        oneshot::Sender<Result<serde_json::Value>>,
    ),
    DesktopSelection(
        Uuid,
        oneshot::Sender<Result<hub::desktop_conversation::Selection>>,
    ),
    DesktopPrompt(hub::desktop_conversation::DesktopPrompt),
    ForkChild(hub::fork_child::Job),
    AnnotateFork {
        source: sodashitsu_agent_observation::Request,
        child: sodashitsu_agent_observation::Request,
        routing: hub::operator_jobs::PublicationRouting,
    },
    DiscardForkChild {
        pane: Uuid,
        run: Uuid,
        routing: hub::operator_jobs::PublicationRouting,
        reply: oneshot::Sender<Result<bool>>,
    },
    PrepareRemoteApprovalReply(
        super::pane_invocation::Authenticated,
        oneshot::Sender<hub::approval_reply::RemotePrepared>,
        tokio::sync::OwnedSemaphorePermit,
    ),
    AdmitRemoteApprovalReply(
        super::pane_invocation::Authenticated,
        hub::approval_reply::RemoteRoute,
        PinnedActor,
        sodashitsu_agent_observation::Kind,
        Arc<sodashitsu_pty::InputGate>,
        oneshot::Sender<hub::approval_reply::RemoteAdmitted>,
        tokio::sync::OwnedSemaphorePermit,
    ),
    PrepareApprovalReply(
        super::pane_invocation::Authenticated,
        Arc<sodashitsu_pty::InputGate>,
        oneshot::Sender<hub::approval_reply::PreparedReply>,
        tokio::sync::OwnedSemaphorePermit,
    ),
    AdmitApprovalReply(
        super::pane_invocation::Authenticated,
        hub::approval_reply::Admission,
        oneshot::Sender<hub::approval_reply::AdmittedReply>,
        tokio::sync::OwnedSemaphorePermit,
    ),
    RemoteDelegateAction {
        link: Uuid,
        id: Uuid,
        live: Arc<super::lifecycle::RunSendGate>,
        action: hub::graph_jobs::DelegateAction,
        reply:
            oneshot::Sender<Result<Option<Arc<graph_delivery::remote_pair::RemoteApprovalWrite>>>>,
    },
    StageRemoteApproval {
        key: hub::remote_approval_recipients::RecipientKey,
        row: hub::remote_approval_recipients::Recipient,
        reply: oneshot::Sender<Result<()>>,
    },
    DeliveredRemoteApproval {
        key: hub::remote_approval_recipients::RecipientKey,
        stream: Uuid,
        gate: Arc<super::lifecycle::RunSendGate>,
        proof: hub::graph_remote_input::DeliveredRecipientProof,
        reply: oneshot::Sender<Result<()>>,
    },
    CommitRemoteApproval {
        key: hub::remote_approval_recipients::RecipientKey,
        stream: Uuid,
        gate: Arc<super::lifecycle::RunSendGate>,
        fresh: PinnedActor,
        kind: sodashitsu_agent_observation::Kind,
        deadline: std::time::Instant,
        relay: oneshot::Sender<hub::remote_approval_recipients::RemoteDecision>,
        reply: oneshot::Sender<Result<()>>,
    },
    RetireRemoteApproval {
        key: hub::remote_approval_recipients::RecipientKey,
        stream: Uuid,
        gate: Arc<super::lifecycle::RunSendGate>,
        reply: oneshot::Sender<bool>,
    },
    #[cfg(all(test, target_os = "linux"))]
    RemoteApprovalContainsForTest(
        hub::remote_approval_recipients::RecipientKey,
        oneshot::Sender<bool>,
    ),
    GraphRemoteApprovalKey(hub::graph_remote_input::RemoteKeyAdmission),
    GraphRemoteRefresh,
    GraphRemoteProjection {
        grant: ConnectionGrant,
        reply: oneshot::Sender<Result<Vec<super::machines::graph_catalog::Projection>>>,
    },
    GraphRemoteObserved {
        machine: Uuid,
        worker: Uuid,
        pane: Uuid,
        sample: Option<(
            sodashitsu_protocol::graph_agent::Sample,
            super::machines::graph_proof::RemoteProof,
        )>,
    },
    GraphRemoteUnavailable {
        machine: Uuid,
        worker: Uuid,
    },
    GraphRemoteInput(hub::graph_remote_input::Admission),
    GraphRemoteTail(hub::graph_remote_input::TailAdmission),
    GraphRemoteDemand {
        lane: Uuid,
        panes: Vec<Uuid>,
        grant: ConnectionGrant,
        actor: crate::runtime::bridge::realm::WeakActor,
        reply: oneshot::Sender<Result<u64>>,
    },
    GraphRemoteRelease(Uuid),
    GraphRemoteSample {
        lane: Uuid,
        pane: Uuid,
        grant: ConnectionGrant,
        actor: crate::runtime::bridge::realm::WeakActor,
        reply: oneshot::Sender<
            Result<
                Option<(
                    u64,
                    super::agents::Target,
                    super::agents::GraphObservation,
                    Option<sodashitsu_agent_observation::DisplayState>,
                )>,
            >,
        >,
    },
    GraphRemoteSelect {
        grant: ConnectionGrant,
        actor: crate::runtime::bridge::realm::WeakActor,
        run: sodashitsu_protocol::graph_agent::Run,
        reply: oneshot::Sender<Result<GraphSelection>>,
    },
    GraphOrdered {
        routing: hub::operator_jobs::PublicationRouting,
        reply: oneshot::Sender<hub::operator_jobs::PublicationRouting>,
    },
    GraphSettings {
        grant: ConnectionGrant,
        request: GraphSettingsRequest,
        routing: hub::operator_jobs::PublicationRouting,
        reply: oneshot::Sender<Result<serde_json::Value>>,
    },
    GraphHistory {
        grant: ConnectionGrant,
        link_id: Option<Uuid>,
        limit: usize,
        routing: hub::operator_jobs::PublicationRouting,
        reply: oneshot::Sender<Result<Vec<Arc<graph_history::Run>>>>,
    },
    #[cfg(all(test, target_os = "linux"))]
    GraphOwnerForTest(Uuid, oneshot::Sender<Option<owner::GraphOwnerProbe>>),
    #[cfg(all(test, target_os = "linux"))]
    GraphApprovalForTest(Uuid, oneshot::Sender<Option<Uuid>>),
    #[cfg(all(test, target_os = "linux"))]
    GraphResultForTest(Uuid, oneshot::Sender<()>),
    #[cfg(all(test, target_os = "linux"))]
    RetainedAgentReport(
        Uuid,
        oneshot::Sender<(sodashitsu_protocol::agent_report::State, Option<usize>)>,
    ),
    #[cfg(all(test, target_os = "linux"))]
    InputWaitingForTest(
        Uuid,
        std::time::Instant,
        oneshot::Sender<Option<sodashitsu_protocol::agent_report::WaitingGeneration>>,
    ),
    #[cfg(all(test, target_os = "linux"))]
    CompletionCandidateForTest(Uuid, oneshot::Sender<Option<bool>>),
    #[cfg(all(test, target_os = "linux"))]
    CompletionReadyForTest(Uuid, oneshot::Sender<bool>),
    #[cfg(all(test, target_os = "linux"))]
    InternalStop(uuid::Uuid, oneshot::Sender<()>),
    #[cfg(all(test, target_os = "linux"))]
    AbortOwner(uuid::Uuid, oneshot::Sender<()>),
    #[cfg(all(test, target_os = "linux"))]
    ExitObserver(
        uuid::Uuid,
        oneshot::Sender<Option<sodashitsu_pty::ExitObserver>>,
    ),
    #[cfg(target_os = "linux")]
    PrepareHandoff(oneshot::Sender<Result<Vec<PreparedHandoffPane>>>),
    #[cfg(target_os = "linux")]
    ResumeHandoff(oneshot::Sender<()>),
    #[cfg(target_os = "linux")]
    AdoptHandoff(Vec<AdoptedPane>, oneshot::Sender<Result<(usize, usize)>>),
    Authenticated(AuthenticatedJob),
    ExtensionTask(crate::runtime::tasks::TaskJob),
    Operator(hub::operator_jobs::OperatorJob),
    Agent(crate::runtime::agents::Job),
    AgentKeys(owner::AgentKeyInput),
    AgentPrompt(hub::agent_keys::LocalPrompt),
    AgentStart(hub::agent_start::Reservation),
    ReportRead(ReportRead),
    SummaryIdWatch(
        super::agent_summary::record::Key,
        oneshot::Sender<Result<Arc<super::lifecycle::RunSendGate>>>,
    ),
    SummarySpawn {
        command: std::process::Command,
        dedicated: Option<super::agent_summary::record::Key>,
        authority: super::agent_summary::SpawnAuthority,
        waiting: tokio::sync::watch::Receiver<()>,
        deadline: std::time::Instant,
        reply: oneshot::Sender<Result<(std::process::Child, std::time::Instant)>>,
    },
    Notification(notifications::Lookup),
    LiveNotices(notifications::LiveLookup),
    PromptRead(hub::prompt_input::Read),
    PromptWrite(hub::prompt_input::Write),
    ScheduledPromptTarget(Uuid, oneshot::Sender<Result<ScheduledTarget>>),
    CursorTicket(
        super::pane_invocation::Authenticated,
        oneshot::Sender<
            std::result::Result<
                super::pane_invocation::Authenticated,
                sodashitsu_protocol::pane_invocation::Failure,
            >,
        >,
        tokio::sync::OwnedSemaphorePermit,
    ),
    InvocationProbe(
        super::pane_invocation::Authenticated,
        oneshot::Sender<
            std::result::Result<
                (
                    super::pane_invocation::Authenticated,
                    Option<sodashitsu_pty::ObservationProbe>,
                ),
                sodashitsu_protocol::pane_invocation::Failure,
            >,
        >,
        tokio::sync::OwnedSemaphorePermit,
    ),
    CurrentInvocation(
        super::pane_invocation::Authenticated,
        oneshot::Sender<sodashitsu_protocol::pane_invocation::Reply>,
        tokio::sync::OwnedSemaphorePermit,
    ),
    PreviewInvocation(
        super::pane_invocation::Authenticated,
        oneshot::Sender<
            std::result::Result<PendingPreview, sodashitsu_protocol::pane_invocation::Failure>,
        >,
        tokio::sync::OwnedSemaphorePermit,
    ),
    PreviewOpenInvocation(
        super::pane_invocation::Authenticated,
        Arc<super::lifecycle::RunSendGate>,
        oneshot::Sender<PaneOpenResult>,
        tokio::sync::OwnedSemaphorePermit,
    ),
    PreviewWs(WsPreview, oneshot::Sender<preview::WsResult>),
    ManagedPreviewViewer(
        uuid::Uuid,
        super::lifecycle::ConnectionGrant,
        oneshot::Sender<super::agents::Result<ManagedPreviewViewer>>,
    ),
    ManagedRemotePreviewViewer(
        preview::RemoteViewerRequest,
        oneshot::Sender<super::agents::Result<Option<ManagedPreviewViewer>>>,
    ),
    PreviewHelper(PreviewHelperJob, oneshot::Sender<preview::HelperResult>),
    PreviewPreparation(
        PreviewPreparationJob,
        oneshot::Sender<PreviewPreparationResult>,
    ),
    PreviewOffer(PreviewOfferJob, oneshot::Sender<PreviewOfferResult>),
    PreviewTransfer(PreviewTransferJob, oneshot::Sender<PreviewTransferResult>),
    SessionToolsProof(
        super::pane_invocation::Authenticated,
        oneshot::Sender<
            std::result::Result<SessionToolsProof, sodashitsu_protocol::pane_invocation::Failure>,
        >,
        tokio::sync::OwnedSemaphorePermit,
    ),
    ProjectInvocation(
        super::pane_invocation::Authenticated,
        oneshot::Sender<
            std::result::Result<ProjectInvocation, sodashitsu_protocol::pane_invocation::Failure>,
        >,
        tokio::sync::OwnedSemaphorePermit,
    ),
    DisplayAuthor(
        super::pane_invocation::Authenticated,
        oneshot::Sender<
            std::result::Result<DisplayAuthor, sodashitsu_protocol::pane_invocation::Failure>,
        >,
        tokio::sync::OwnedSemaphorePermit,
    ),
    QuestionAuthor(
        super::pane_invocation::Authenticated,
        oneshot::Sender<
            std::result::Result<QuestionAuthor, sodashitsu_protocol::pane_invocation::Failure>,
        >,
        tokio::sync::OwnedSemaphorePermit,
    ),
}
type ProjectInvocation = (
    sodashitsu_protocol::pane_invocation::Target,
    watch::Receiver<super::operator_requests::project_read::Readiness>,
);

pub(super) struct SessionToolsProof {
    pub target: sodashitsu_protocol::pane_invocation::Target,
    pub report: sodashitsu_protocol::session_tools::ReportRef,
    source: Source,
    workspace: uuid::Uuid,
    epoch: u64,
    run: BindingRun,
    generation: std::sync::Weak<super::lifecycle::RunSendGate>,
    provider_origin: Option<(
        std::sync::Arc<super::pane_invocation::ReportOrigin>,
        sodashitsu_pty::ObservationProbe,
    )>,
}
impl SessionToolsProof {
    pub fn publish<T>(&self, effect: impl FnOnce() -> T) -> Option<T> {
        self.source
            .with_workspace_epochs(&[(self.workspace, self.epoch)], |document| {
                let exists = document.snapshot().workspaces.iter().any(|workspace| {
                    workspace.id == self.workspace
                        && workspace
                            .tabs
                            .iter()
                            .any(|tab| tab.panes.iter().any(|pane| pane.id == self.target.pane_id))
                });
                if !exists {
                    return None;
                }
                let generation = self.generation.upgrade()?;
                let _run = self.run.lock_current()?;
                generation
                    .while_open(|| {
                        if self
                            .provider_origin
                            .as_ref()
                            .is_some_and(|(origin, probe)| !origin.report_is_foreground(probe))
                        {
                            return None;
                        }
                        Some(effect())
                    })
                    .flatten()
            })
            .ok()
            .flatten()
    }
}

#[derive(Clone)]
pub(in crate::runtime) struct TaskHandle {
    send: mpsc::Sender<Job>,
}
pub(in crate::runtime) struct TaskPermit(mpsc::OwnedPermit<Job>);
impl TaskHandle {
    pub fn available(&self) -> bool {
        !self.send.is_closed()
    }
    pub fn reserve(&self) -> Result<TaskPermit> {
        self.send
            .clone()
            .try_reserve_owned()
            .map(TaskPermit)
            .map_err(|error| match error {
                mpsc::error::TrySendError::Full(_) => Error::Busy,
                mpsc::error::TrySendError::Closed(_) => Error::Closed,
            })
    }
}
impl TaskPermit {
    pub fn submit(self, job: crate::runtime::tasks::TaskJob) {
        self.0.send(Job::ExtensionTask(job));
    }
}
#[derive(Clone)]
pub(in crate::runtime) struct AppHandle {
    send: mpsc::Sender<Job>,
}
pub(in crate::runtime) struct AppPermit(mpsc::OwnedPermit<Job>);
impl AppHandle {
    pub fn reserve(&self) -> Result<AppPermit> {
        self.send
            .clone()
            .try_reserve_owned()
            .map(AppPermit)
            .map_err(|e| match e {
                mpsc::error::TrySendError::Full(_) => Error::Busy,
                mpsc::error::TrySendError::Closed(_) => Error::Closed,
            })
    }
}
impl AppPermit {
    pub fn submit(self, secret: Secret, job: crate::runtime::apps::control::AppJob) {
        let (reply, _) = oneshot::channel();
        self.0.send(Job::Authenticated(AuthenticatedJob {
            secret,
            operation: Operation::App(job),
            reply,
        }));
    }
}
pub(in crate::runtime) struct AppReport {
    pub result: Result<serde_json::Value>,
    pub effect: sodashitsu_persist::TargetEffect,
    pub cleanup_incomplete: bool,
    pub published: bool,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub(super) enum GraphRevision {
    Unread,
    Current { revision: u64 },
    ReadbackRequired,
}

pub(in crate::runtime) use owner::observation::DisplayValue;

#[derive(Clone)]
pub(in crate::runtime) struct ResourceRoot {
    pub workspace: Uuid,
    pub pane: Uuid,
    pub run: Uuid,
    pub pid: u32,
    pub label: String,
    pub agent: tokio::sync::watch::Receiver<DisplayValue>,
    pub probe: sodashitsu_pty::ObservationProbe,
    pub binding: BindingRun,
}
impl ResourceRoot {
    pub fn binding_current(&self) -> bool {
        { self.binding.is_current() }
    }
    pub fn is_agent(&self) -> bool {
        self.agent_identity().is_some()
    }
    pub fn agent_identity(&self) -> Option<(Uuid, std::time::Instant)> {
        {
            let DisplayValue::Observed(state, _) = *self.agent.borrow() else {
                return None;
            };
            std::time::Instant::now()
                .checked_duration_since(state.captured_at)
                .filter(|age| {
                    *age < std::time::Duration::from_millis(
                        sodashitsu_agent_observation::limits::FRESH_MS,
                    )
                })?;
            Some((state.agent.id(), state.captured_at))
        }
    }
}

pub(super) struct Hub {
    send: mpsc::Sender<Job>,
    auto_shared: Arc<std::sync::OnceLock<std::sync::Weak<super::Shared>>>,
    live: mpsc::Sender<AuthenticatedJob>,
    operator_publications: Arc<std::sync::Mutex<usize>>,
    source: Source,
    popup_notices: tokio::sync::broadcast::Sender<(Uuid, serde_json::Value)>,
    auth: AuthService,
    clients: Arc<Clients>,
    agents: Arc<super::agents::Context>,
    notice_changes: notifications::NoticeChanges,
    graph_results: tokio::sync::broadcast::Sender<graph_history::RunEvent>,
    graph_limits: tokio::sync::broadcast::Sender<LimitEvent>,
    graph_revision: tokio::sync::watch::Sender<GraphRevision>,
    graph_remote_events: tokio::sync::broadcast::Sender<(u64, Uuid, Option<(Uuid, Uuid)>)>,
    graph_remote_hard: tokio::sync::watch::Sender<Uuid>,
    invocation_jobs: Arc<tokio::sync::Semaphore>,
    preview_http: super::preview_http::Manager,
    preview_socket: super::preview_socket::Manager,
    #[cfg(all(test, target_os = "linux"))]
    preview_publication: std::sync::Mutex<Option<Arc<PreviewPublication>>>,
    report_reads: Arc<tokio::sync::Semaphore>,
    #[cfg(all(test, target_os = "linux"))]
    invocation_lookups: Arc<std::sync::atomic::AtomicUsize>,
    #[cfg(all(test, target_os = "linux"))]
    operator_pause: std::sync::Mutex<Option<hub::operator_jobs::ActivationPause>>,
    join: Mutex<Option<JoinHandle<Result<()>>>>,
}
fn queue_error<T>(error: mpsc::error::TrySendError<T>) -> Error {
    match error {
        mpsc::error::TrySendError::Full(_) => Error::Busy,
        mpsc::error::TrySendError::Closed(_) => Error::Closed,
    }
}
fn valid_path(value: &str) -> bool {
    value.len() <= 4096 && !value.contains('\0') && Path::new(value).is_absolute()
}
pub(super) fn preflight(document: &SessionDocument) -> Result<()> {
    let snapshot = document.snapshot();
    let mut count = 0usize;
    for workspace in &snapshot.workspaces {
        for tab in &workspace.tabs {
            for pane in &tab.panes {
                count += 1;
                if count > 64
                    || pane
                        .content
                        .terminal()
                        .is_some_and(|(cwd, shell)| !valid_path(cwd) || !valid_path(shell))
                {
                    return Err(Error::InvalidState);
                }
            }
        }
    }
    Ok(())
}
impl Hub {
    #[cfg(all(test, target_os = "linux"))]
    pub(in crate::runtime) fn queued_capacity_for_test(&self) -> usize {
        self.send.capacity()
    }
    #[cfg(target_os = "linux")]
    pub(in crate::runtime) async fn prepare_handoff(&self) -> Result<Vec<PreparedHandoffPane>> {
        let (reply, receive) = oneshot::channel();
        self.send
            .send(Job::PrepareHandoff(reply))
            .await
            .map_err(|_| Error::Closed)?;
        receive.await.map_err(|_| Error::Closed)?
    }
    #[cfg(target_os = "linux")]
    pub(in crate::runtime) async fn resume_handoff(&self) {
        let (reply, receive) = oneshot::channel();
        if self.send.send(Job::ResumeHandoff(reply)).await.is_ok() {
            let _ = receive.await;
        }
    }
    #[cfg(target_os = "linux")]
    pub(in crate::runtime) async fn adopt_handoff(
        &self,
        panes: Vec<AdoptedPane>,
    ) -> Result<(usize, usize)> {
        let (reply, receive) = oneshot::channel();
        self.send
            .send(Job::AdoptHandoff(panes, reply))
            .await
            .map_err(|_| Error::Closed)?;
        receive.await.map_err(|_| Error::Closed)?
    }
    #[cfg(all(test, target_os = "linux"))]
    pub(in crate::runtime) async fn internal_stop_for_test(&self, pane: uuid::Uuid) {
        let (reply, receive) = oneshot::channel();
        self.send
            .send(Job::InternalStop(pane, reply))
            .await
            .unwrap_or_else(|_| panic!("private hub closed"));
        receive.await.unwrap();
    }
    #[cfg(all(test, target_os = "linux"))]
    pub(in crate::runtime) async fn abort_owner_for_test(&self, pane: uuid::Uuid) {
        let (reply, receive) = oneshot::channel();
        self.send
            .send(Job::AbortOwner(pane, reply))
            .await
            .unwrap_or_else(|_| panic!("private hub closed"));
        receive.await.unwrap();
    }
    #[cfg(all(test, target_os = "linux"))]
    pub(in crate::runtime) async fn exit_observer_for_test(
        &self,
        pane: uuid::Uuid,
    ) -> sodashitsu_pty::ExitObserver {
        let (reply, receive) = oneshot::channel();
        self.send
            .send(Job::ExitObserver(pane, reply))
            .await
            .unwrap_or_else(|_| panic!("private hub closed"));
        receive.await.unwrap().unwrap()
    }
    pub fn start(
        document: Arc<SessionDocument>,
        files: Arc<StateFiles>,
        auth: AuthService,
        clients: Arc<Clients>,
        pane_socket: Option<String>,
        management_port: u16,
    ) -> Result<Self> {
        Self::start_with_hook(
            document,
            files,
            auth,
            clients,
            pane_socket,
            management_port,
            None,
        )
    }

    pub fn start_with_hook(
        document: Arc<SessionDocument>,
        files: Arc<StateFiles>,
        auth: AuthService,
        clients: Arc<Clients>,
        pane_socket: Option<String>,
        management_port: u16,
        hook_endpoint: Option<(String, String)>,
    ) -> Result<Self> {
        preflight(&document)?;
        let source = Source::new(document);
        let (send, receive) = mpsc::channel(32);
        let (live, live_jobs) = mpsc::channel(32);
        let state = hub::State::new(source.clone(), files, auth.clone(), clients.clone())?;
        let state = state
            .with_pane_socket(pane_socket)
            .with_hook_endpoint(hook_endpoint)
            .with_management_port(management_port)
            .with_graph_job_route(send.downgrade());
        #[cfg(all(test, target_os = "linux"))]
        let invocation_lookups = state.invocation_lookups.clone();
        let agents = state.agents.clone();
        let auto_shared = state.auto_shared.clone();
        let popup_notices = state.popup_notices.clone();
        let notice_changes = state.notice_changes.clone();
        let graph_results = state.graph_result_publisher();
        let graph_limits = state.graph_limits.clone();
        let graph_revision = state.graph_revision.clone();
        let graph_remote_events = state.graph_remote_events.clone();
        let graph_remote_hard = state.graph_remote_hard.clone();
        let operator_publications = state.operator_publications.clone();
        let future = hub::run(state, receive, live_jobs);
        let preview_pool = super::preview_stream::Pool::default();
        Ok(Self {
            send,
            auto_shared,
            live,
            operator_publications,
            source,
            popup_notices,
            auth,
            clients,
            agents,
            notice_changes,
            graph_results,
            graph_limits,
            graph_revision,
            graph_remote_events,
            graph_remote_hard,
            invocation_jobs: Arc::new(tokio::sync::Semaphore::new(16)),
            #[cfg(all(test, target_os = "linux"))]
            preview_publication: std::sync::Mutex::new(None),
            preview_http: super::preview_http::Manager::new(preview_pool.clone()),
            preview_socket: super::preview_socket::Manager::new(preview_pool),
            report_reads: Arc::new(tokio::sync::Semaphore::new(4)),
            #[cfg(all(test, target_os = "linux"))]
            invocation_lookups,
            #[cfg(all(test, target_os = "linux"))]
            operator_pause: std::sync::Mutex::new(None),
            join: Mutex::new(Some(tokio::spawn(future))),
        })
    }
    pub(in crate::runtime) fn task_handle(&self) -> TaskHandle {
        TaskHandle {
            send: self.send.clone(),
        }
    }
    pub(in crate::runtime) fn app_handle(&self) -> AppHandle {
        AppHandle {
            send: self.send.clone(),
        }
    }
    pub fn source(&self) -> Source {
        self.source.clone()
    }
    pub(in crate::runtime) fn bind_auto_shared(&self, shared: &Arc<super::Shared>) -> Result<()> {
        self.auto_shared
            .set(Arc::downgrade(shared))
            .map_err(|_| Error::Internal)
    }
    pub(in crate::runtime) fn agent_context(&self) -> Arc<super::agents::Context> {
        self.agents.clone()
    }
    pub(super) async fn cursor_ticket(
        &self,
        authenticated: super::pane_invocation::Authenticated,
    ) -> std::result::Result<
        super::pane_invocation::Authenticated,
        sodashitsu_protocol::pane_invocation::Failure,
    > {
        use sodashitsu_protocol::pane_invocation::Failure;
        self.queue_invocation(authenticated, Job::CursorTicket)?
            .await
            .unwrap_or(Err(Failure::Unavailable))
    }
    pub(super) async fn invocation_probe(
        &self,
        authenticated: super::pane_invocation::Authenticated,
    ) -> std::result::Result<
        (
            super::pane_invocation::Authenticated,
            Option<sodashitsu_pty::ObservationProbe>,
        ),
        sodashitsu_protocol::pane_invocation::Failure,
    > {
        use sodashitsu_protocol::pane_invocation::Failure;
        self.queue_invocation(authenticated, Job::InvocationProbe)?
            .await
            .unwrap_or(Err(Failure::Unavailable))
    }
    pub(super) async fn current_invocation(
        &self,
        authenticated: super::pane_invocation::Authenticated,
    ) -> sodashitsu_protocol::pane_invocation::Reply {
        use sodashitsu_protocol::pane_invocation::{Failure, Reply};

        match self.queue_invocation(authenticated, Job::CurrentInvocation) {
            Ok(receive) => receive
                .await
                .unwrap_or(Reply::Rejected(Failure::Unavailable)),
            Err(error) => Reply::Rejected(error),
        }
    }

    pub(super) async fn preview_invocation(
        &self,
        authenticated: super::pane_invocation::Authenticated,
    ) -> std::result::Result<PendingPreview, sodashitsu_protocol::pane_invocation::Failure> {
        use sodashitsu_protocol::pane_invocation::Failure;
        self.queue_invocation(authenticated, Job::PreviewInvocation)?
            .await
            .unwrap_or(Err(Failure::Unavailable))
    }

    pub(super) async fn preview_open_invocation(
        &self,
        authenticated: super::pane_invocation::Authenticated,
        live: Arc<super::lifecycle::RunSendGate>,
    ) -> PaneOpenResult {
        use sodashitsu_protocol::pane_invocation::Failure;
        self.queue_invocation(authenticated, |request, reply, permit| {
            Job::PreviewOpenInvocation(request, live, reply, permit)
        })?
        .await
        .unwrap_or(Err(Failure::Unavailable))
    }

    pub(super) async fn preview_ws(&self, request: WsPreview) -> preview::WsResult {
        use super::agents::Failure;
        let (reply, receive) = oneshot::channel();
        self.send
            .try_send(Job::PreviewWs(request, reply))
            .map_err(|error| match error {
                mpsc::error::TrySendError::Full(_) => Failure::Busy,
                mpsc::error::TrySendError::Closed(_) => Failure::Cancelled,
            })?;
        receive.await.map_err(|_| Failure::Cancelled)?
    }

    pub(super) async fn preview_helper(&self, request: PreviewHelperJob) -> preview::HelperResult {
        use super::agents::Failure;
        let (reply, receive) = oneshot::channel();
        self.send
            .try_send(Job::PreviewHelper(request, reply))
            .map_err(|error| match error {
                mpsc::error::TrySendError::Full(_) => Failure::Busy,
                mpsc::error::TrySendError::Closed(_) => Failure::Cancelled,
            })?;
        receive.await.map_err(|_| Failure::Cancelled)?
    }

    pub(super) async fn managed_preview_viewer(
        &self,
        id: uuid::Uuid,
        owner: super::lifecycle::ConnectionGrant,
    ) -> super::agents::Result<ManagedPreviewViewer> {
        use super::agents::Failure;
        let (reply, receive) = oneshot::channel();
        self.send
            .try_send(Job::ManagedPreviewViewer(id, owner, reply))
            .map_err(|error| match error {
                mpsc::error::TrySendError::Full(_) => Failure::Busy,
                mpsc::error::TrySendError::Closed(_) => Failure::Cancelled,
            })?;
        receive.await.map_err(|_| Failure::Cancelled)?
    }

    pub(super) async fn managed_remote_preview_viewer(
        &self,
        request: preview::RemoteViewerRequest,
    ) -> super::agents::Result<Option<ManagedPreviewViewer>> {
        use super::agents::Failure;
        let (reply, receive) = oneshot::channel();
        self.send
            .try_send(Job::ManagedRemotePreviewViewer(request, reply))
            .map_err(|error| match error {
                mpsc::error::TrySendError::Full(_) => Failure::Busy,
                mpsc::error::TrySendError::Closed(_) => Failure::Cancelled,
            })?;
        receive.await.map_err(|_| Failure::Cancelled)?
    }

    pub(super) async fn preview_preparation(
        &self,
        request: PreviewPreparationJob,
    ) -> PreviewPreparationResult {
        use super::agents::Failure;
        let (reply, receive) = oneshot::channel();
        self.send
            .try_send(Job::PreviewPreparation(request, reply))
            .map_err(|error| match error {
                mpsc::error::TrySendError::Full(_) => Failure::Busy,
                mpsc::error::TrySendError::Closed(_) => Failure::Cancelled,
            })?;
        receive.await.map_err(|_| Failure::Cancelled)?
    }

    pub(super) async fn preview_offer(&self, request: PreviewOfferJob) -> PreviewOfferResult {
        use crate::runtime::agents::Failure;
        let (reply, receive) = oneshot::channel();
        self.send
            .try_send(Job::PreviewOffer(request, reply))
            .map_err(|error| match error {
                mpsc::error::TrySendError::Full(_) => Failure::Busy,
                mpsc::error::TrySendError::Closed(_) => Failure::Cancelled,
            })?;
        receive.await.map_err(|_| Failure::Cancelled)?
    }

    pub(super) async fn preview_transfer(
        &self,
        request: PreviewTransferJob,
    ) -> PreviewTransferResult {
        use crate::runtime::agents::Failure;
        let (reply, receive) = oneshot::channel();
        self.send
            .try_send(Job::PreviewTransfer(request, reply))
            .map_err(|error| match error {
                mpsc::error::TrySendError::Full(_) => Failure::Busy,
                mpsc::error::TrySendError::Closed(_) => Failure::Cancelled,
            })?;
        receive.await.map_err(|_| Failure::Cancelled)?
    }

    pub(super) async fn preview_http(
        &self,
        job: PreviewHttpJob,
    ) -> super::preview_http::ResultReply {
        use sodashitsu_protocol::web_preview::http::Request;
        let PreviewHttpJob {
            request,
            admission,
            connection,
            attachment,
            deadline,
        } = job;
        match request {
            Request::Begin(request) => match self
                .preview_transfer(PreviewTransferJob {
                    request: PreviewTransferRequest {
                        lease: request.lease,
                        request_id: request.request_id,
                    },
                    admission: admission.clone(),
                    connection,
                    attachment,
                    deadline,
                })
                .await?
            {
                Ok(source) => self
                    .preview_http
                    .begin(source, request, &admission, deadline),
                Err(error) => Ok(Err(error)),
            },
            request => self.preview_http.existing(
                request,
                &connection,
                attachment.as_ref(),
                &admission,
                deadline,
            ),
        }
    }

    pub(super) async fn preview_socket(
        &self,
        job: PreviewSocketJob,
    ) -> super::preview_socket::ResultReply {
        use sodashitsu_protocol::web_preview::app_socket::Request;
        let PreviewSocketJob {
            request,
            admission,
            connection,
            attachment,
            deadline,
        } = job;
        let attempt = super::preview_stream::io::Operation::new(admission.clone(), deadline);
        match request {
            Request::Begin(request) => match self
                .preview_transfer(PreviewTransferJob {
                    request: PreviewTransferRequest {
                        lease: request.lease,
                        request_id: request.request_id,
                    },
                    admission,
                    connection,
                    attachment,
                    deadline,
                })
                .await?
            {
                Ok(source) => self.preview_socket.begin(source, request, attempt).await,
                Err(error) => Ok(Err(error)),
            },
            request => {
                self.preview_socket
                    .existing(request, &connection, attachment.as_ref(), attempt)
                    .await
            }
        }
    }

    #[cfg(all(test, target_os = "linux"))]
    pub(super) fn preview_fixture(&self, point: PreviewTestPoint) -> Arc<PreviewPublication> {
        let fixture = Arc::new(PreviewPublication {
            point,
            ready: Default::default(),
            resume: Default::default(),
            suppress_response: Default::default(),
            admission: Default::default(),
            actor: Default::default(),
            helper_lease: Default::default(),
            preparation: Default::default(),
            stream_data: Default::default(),
            readiness_connection: Default::default(),
            active_offers: Default::default(),
            pane_close: Default::default(),
        });
        assert!(
            self.preview_publication
                .lock()
                .unwrap()
                .replace(fixture.clone())
                .is_none()
        );
        fixture
    }

    #[cfg(all(test, target_os = "linux"))]
    pub(super) fn preview_fixture_pending(&self, point: PreviewTestPoint) -> bool {
        self.preview_publication
            .lock()
            .unwrap()
            .as_ref()
            .is_some_and(|fixture| fixture.point == point)
    }

    #[cfg(all(test, target_os = "linux"))]
    pub(super) async fn pause_preview(
        &self,
        point: PreviewTestPoint,
        admission: Option<&Arc<super::lifecycle::RunSendGate>>,
        actor: Option<&super::bridge::realm::WeakActor>,
        evidence: Option<PreviewEvidence>,
    ) -> bool {
        let fixture = {
            let mut slot = self.preview_publication.lock().unwrap();
            if slot.as_ref().is_some_and(|fixture| {
                fixture.point == point
                    || (matches!(
                        point,
                        PreviewTestPoint::BeforePreparationPublication
                            | PreviewTestPoint::BeforeActivePublication
                            | PreviewTestPoint::BeforeOfferPublication
                            | PreviewTestPoint::BeforeReadinessPublication
                            | PreviewTestPoint::BeforeHttpData
                            | PreviewTestPoint::BeforeAppSocketData
                    ) && fixture.point == PreviewTestPoint::BeforePublication)
            }) {
                slot.take()
            } else {
                None
            }
        };
        if let Some(fixture) = fixture {
            if let Some(admission) = admission {
                assert!(fixture.admission.set(admission.clone()).is_ok());
            }
            if let Some(actor) = actor {
                assert!(fixture.actor.set(actor.clone()).is_ok());
            }
            match evidence {
                Some(PreviewEvidence::Helper(lease)) => {
                    assert!(fixture.helper_lease.set(lease).is_ok());
                }
                Some(PreviewEvidence::Preparation(preparation)) => {
                    assert!(fixture.preparation.set(preparation).is_ok());
                }
                Some(PreviewEvidence::TransferData(stream_data)) => {
                    assert!(fixture.stream_data.set(stream_data).is_ok());
                }
                Some(PreviewEvidence::Readiness(connection)) => {
                    assert!(fixture.readiness_connection.set(connection).is_ok());
                }
                Some(PreviewEvidence::Active(id, offers)) => {
                    assert!(fixture.active_offers.set((id, offers)).is_ok());
                }
                Some(PreviewEvidence::PaneClose(pause)) => {
                    assert!(fixture.pane_close.lock().unwrap().replace(pause).is_none());
                }
                None => {}
            }
            fixture.ready.notify_one();
            fixture.resume.notified().await;
            return fixture
                .suppress_response
                .load(std::sync::atomic::Ordering::Acquire);
        }
        false
    }

    pub(super) async fn session_tools_proof(
        &self,
        authenticated: super::pane_invocation::Authenticated,
    ) -> std::result::Result<SessionToolsProof, sodashitsu_protocol::pane_invocation::Failure> {
        use sodashitsu_protocol::pane_invocation::Failure;
        self.queue_invocation(authenticated, Job::SessionToolsProof)?
            .await
            .unwrap_or(Err(Failure::Unavailable))
    }

    pub(super) async fn project_invocation(
        &self,
        authenticated: super::pane_invocation::Authenticated,
    ) -> std::result::Result<ProjectInvocation, sodashitsu_protocol::pane_invocation::Failure> {
        use sodashitsu_protocol::pane_invocation::Failure;
        self.queue_invocation(authenticated, Job::ProjectInvocation)?
            .await
            .unwrap_or(Err(Failure::Unavailable))
    }

    pub(super) async fn question_author(
        &self,
        authenticated: super::pane_invocation::Authenticated,
    ) -> std::result::Result<QuestionAuthor, sodashitsu_protocol::pane_invocation::Failure> {
        use sodashitsu_protocol::pane_invocation::Failure;
        self.queue_invocation(authenticated, Job::QuestionAuthor)?
            .await
            .unwrap_or(Err(Failure::Unavailable))
    }

    pub(super) async fn display_author(
        &self,
        authenticated: super::pane_invocation::Authenticated,
    ) -> std::result::Result<DisplayAuthor, sodashitsu_protocol::pane_invocation::Failure> {
        use sodashitsu_protocol::pane_invocation::Failure;
        self.queue_invocation(authenticated, Job::DisplayAuthor)?
            .await
            .unwrap_or(Err(Failure::Unavailable))
    }

    fn queue_invocation<T>(
        &self,
        authenticated: super::pane_invocation::Authenticated,
        job: impl FnOnce(
            super::pane_invocation::Authenticated,
            oneshot::Sender<T>,
            tokio::sync::OwnedSemaphorePermit,
        ) -> Job,
    ) -> std::result::Result<oneshot::Receiver<T>, sodashitsu_protocol::pane_invocation::Failure>
    {
        use sodashitsu_protocol::pane_invocation::Failure;
        if self.clients.status() != Status::Running || authenticated.expired() {
            return Err(Failure::Unavailable);
        }
        // Retain this queue permit after a socket disconnects, until the Hub discards its job.
        let permit = self
            .invocation_jobs
            .clone()
            .try_acquire_owned()
            .map_err(|_| Failure::Busy)?;
        let (reply, receive) = oneshot::channel();
        self.send
            .try_send(job(authenticated, reply, permit))
            .map_err(|error| match error {
                mpsc::error::TrySendError::Full(_) => Failure::Busy,
                mpsc::error::TrySendError::Closed(_) => Failure::Unavailable,
            })?;
        Ok(receive)
    }
    pub(in crate::runtime) async fn observe_agent(
        &self,
        admission: super::agents::Admission,
    ) -> super::agents::Result<sodashitsu_agent_observation::Reply> {
        use super::agents::Failure;
        if !admission.target().is_for(&self.agents) {
            return Err(Failure::Unauthorized);
        }
        admission.target().check()?;
        let report_target = admission.target().clone();
        let (reply, receive) = oneshot::channel();
        self.send
            .try_send(Job::Agent(super::agents::Job {
                admission,
                reply: super::agents::ObservationReply::Caller(reply),
            }))
            .map_err(|error| match error {
                mpsc::error::TrySendError::Full(_) => Failure::Busy,
                mpsc::error::TrySendError::Closed(_) => Failure::Cancelled,
            })?;
        let observed = receive.await.map_err(|_| Failure::Internal)??;
        if report_target.is_local_session()
            && matches!(
                observed.status(),
                sodashitsu_agent_observation::Status::Observed
                    | sodashitsu_agent_observation::Status::Unrecognized
            )
        {
            self.read_report_job(report_target, ReportKind::Parent)
                .await?;
        }
        Ok(observed)
    }
    pub(super) async fn read_agent_report(
        &self,
        target: super::agents::Target,
        kind: ReportKind,
    ) -> super::agents::Result<ReportSnapshot> {
        if !target.is_local_session() {
            return Err(super::agents::Failure::Unauthorized);
        }
        self.read_report_job(target, kind).await
    }

    async fn read_report_job(
        &self,
        target: super::agents::Target,
        kind: ReportKind,
    ) -> super::agents::Result<ReportSnapshot> {
        use super::agents::Failure;
        use tokio::time::{Instant, timeout_at};

        let deadline = Instant::now() + std::time::Duration::from_secs(2);
        if !target.is_for(&self.agents) {
            return Err(Failure::Unauthorized);
        }
        target.check()?;
        let permit = self
            .report_reads
            .clone()
            .try_acquire_owned()
            .map_err(|_| Failure::Busy)?;
        let (reply, receive) = oneshot::channel();
        self.send
            .try_send(Job::ReportRead(ReportRead {
                target,
                kind,
                deadline,
                reply,
                _permit: permit,
            }))
            .map_err(|error| match error {
                mpsc::error::TrySendError::Full(_) => Failure::Busy,
                mpsc::error::TrySendError::Closed(_) => Failure::Cancelled,
            })?;
        timeout_at(deadline, receive)
            .await
            .map_err(|_| Failure::Cancelled)?
            .map_err(|_| Failure::Cancelled)?
    }
    pub(in crate::runtime) async fn refresh_graph_remote(&self) -> Result<()> {
        self.send
            .send(Job::GraphRemoteRefresh)
            .await
            .map_err(|_| Error::Closed)
    }
    pub(in crate::runtime) async fn graph_remote_projection(
        &self,
        grant: ConnectionGrant,
    ) -> Result<Vec<super::machines::graph_catalog::Projection>> {
        if !grant.is_normal_for(&self.clients) {
            return Err(Error::Unauthorized);
        }
        let (reply, receive) = oneshot::channel();
        self.send
            .try_send(Job::GraphRemoteProjection { grant, reply })
            .map_err(|_| Error::Busy)?;
        receive.await.map_err(|_| Error::Closed)?
    }
    pub(in crate::runtime) fn graph_remote_hard(&self) -> tokio::sync::watch::Receiver<Uuid> {
        self.graph_remote_hard.subscribe()
    }
    pub(in crate::runtime) fn graph_remote_events(
        &self,
    ) -> tokio::sync::broadcast::Receiver<(u64, Uuid, Option<(Uuid, Uuid)>)> {
        self.graph_remote_events.subscribe()
    }

    pub(in crate::runtime) async fn graph_remote_demand(
        &self,
        lane: Uuid,
        panes: Vec<Uuid>,
        grant: ConnectionGrant,
        actor: crate::runtime::bridge::realm::WeakActor,
    ) -> Result<u64> {
        let (reply, receive) = oneshot::channel();
        self.send
            .try_send(Job::GraphRemoteDemand {
                lane,
                panes,
                grant,
                actor,
                reply,
            })
            .map_err(|_| Error::Busy)?;
        receive.await.map_err(|_| Error::Closed)?
    }
    pub(in crate::runtime) fn graph_remote_guard(&self, lane: Uuid) -> GraphRemoteGuard {
        GraphRemoteGuard {
            lane,
            send: self.send.clone(),
        }
    }
    pub(in crate::runtime) async fn graph_remote_sample(
        &self,
        lane: Uuid,
        pane: Uuid,
        grant: ConnectionGrant,
        actor: crate::runtime::bridge::realm::WeakActor,
    ) -> Result<
        Option<(
            u64,
            super::agents::Target,
            super::agents::GraphObservation,
            Option<sodashitsu_agent_observation::DisplayState>,
        )>,
    > {
        let (reply, receive) = oneshot::channel();
        self.send
            .try_send(Job::GraphRemoteSample {
                lane,
                pane,
                grant,
                actor,
                reply,
            })
            .map_err(|_| Error::Busy)?;
        receive.await.map_err(|_| Error::Closed)?
    }

    pub(in crate::runtime) async fn graph_remote_selection(
        &self,
        grant: ConnectionGrant,
        actor: crate::runtime::bridge::realm::WeakActor,
        run: sodashitsu_protocol::graph_agent::Run,
    ) -> Result<GraphSelection> {
        let (reply, receive) = oneshot::channel();
        self.send
            .try_send(Job::GraphRemoteSelect {
                grant,
                actor,
                run,
                reply,
            })
            .map_err(|_| Error::Busy)?;
        receive.await.map_err(|_| Error::Closed)?
    }

    pub(in crate::runtime) async fn binding_scope(
        &self,
        target: super::agents::Target,
    ) -> super::agents::Result<BindingScope> {
        match self
            .read_agent_report(target, ReportKind::WorkBinding)
            .await?
        {
            ReportSnapshot::WorkBinding(scope) => Ok(scope),
            _ => Err(super::agents::Failure::Internal),
        }
    }

    pub(in crate::runtime) async fn graph_delivery_binding_scope(
        &self,
        target: super::agents::Target,
    ) -> super::agents::Result<BindingScope> {
        if target.graph_delivery_proof().is_none() {
            return Err(super::agents::Failure::Unauthorized);
        }
        match self
            .read_report_job(target, ReportKind::WorkBinding)
            .await?
        {
            ReportSnapshot::WorkBinding(scope) => Ok(scope),
            _ => Err(super::agents::Failure::Internal),
        }
    }

    pub(in crate::runtime) async fn fork_binding_scope(
        &self,
        target: super::agents::Target,
    ) -> super::agents::Result<BindingScope> {
        if !target.is_fork_read() {
            return Err(super::agents::Failure::Unauthorized);
        }
        match self
            .read_report_job(target, ReportKind::WorkBinding)
            .await?
        {
            ReportSnapshot::WorkBinding(scope) => Ok(scope),
            _ => Err(super::agents::Failure::Internal),
        }
    }
    pub(in crate::runtime) async fn watch_summary_id(
        &self,
        key: super::agent_summary::record::Key,
    ) -> Result<Arc<super::lifecycle::RunSendGate>> {
        let (reply, result) = oneshot::channel();
        self.send
            .try_send(Job::SummaryIdWatch(key, reply))
            .map_err(|error| match error {
                mpsc::error::TrySendError::Full(_) => Error::Busy,
                mpsc::error::TrySendError::Closed(_) => Error::Closed,
            })?;
        result.await.map_err(|_| Error::Closed)?
    }

    pub(in crate::runtime) fn spawn_summary_process(
        &self,
        command: std::process::Command,
        dedicated: Option<super::agent_summary::record::Key>,
        authority: super::agent_summary::SpawnAuthority,
        waiting: tokio::sync::watch::Receiver<()>,
        deadline: std::time::Instant,
    ) -> Result<(std::process::Child, std::time::Instant)> {
        let (reply, result) = oneshot::channel();
        self.send
            .try_send(Job::SummarySpawn {
                command,
                dedicated,
                authority,
                waiting,
                deadline,
                reply,
            })
            .map_err(|error| match error {
                mpsc::error::TrySendError::Full(_) => Error::Busy,
                mpsc::error::TrySendError::Closed(_) => Error::Closed,
            })?;
        result.blocking_recv().map_err(|_| Error::Closed)?
    }

    pub(in crate::runtime) async fn usage_scope(
        &self,
        target: super::agents::Target,
        actor: Option<&super::bridge::realm::Actor>,
    ) -> super::agents::Result<BindingScope> {
        if let Some(actor) = actor {
            if !target.is_terminal_session(actor) {
                return Err(super::agents::Failure::Unauthorized);
            }
        } else if !target.is_local_session() {
            return Err(super::agents::Failure::Unauthorized);
        }
        match self.read_report_job(target, ReportKind::Usage).await? {
            ReportSnapshot::WorkBinding(scope) => Ok(scope),
            _ => Err(super::agents::Failure::Internal),
        }
    }
    pub(in crate::runtime) async fn conversation_scope(
        &self,
        target: super::agents::Target,
        actor: Option<&super::bridge::realm::Actor>,
    ) -> super::agents::Result<BindingScope> {
        if let Some(actor) = actor {
            if !target.is_terminal_session(actor) {
                return Err(super::agents::Failure::Unauthorized);
            }
            match self
                .read_report_job(target, ReportKind::WorkBinding)
                .await?
            {
                ReportSnapshot::WorkBinding(scope) => Ok(scope),
                _ => Err(super::agents::Failure::Internal),
            }
        } else {
            self.binding_scope(target).await
        }
    }
    pub fn changed(&self) -> watch::Receiver<Arc<SessionDocument>> {
        self.source.changed()
    }
    pub fn current(&self) -> Result<Arc<SessionDocument>> {
        self.source.current()
    }
    pub(in crate::runtime) async fn auto_start_terminal(&self, pane: Uuid) -> Result<()> {
        let (reply, receive) = oneshot::channel();
        self.send
            .send(Job::AutoStartTerminal(pane, reply))
            .await
            .map_err(|_| Error::Closed)?;
        receive.await.map_err(|_| Error::Closed)?
    }
    pub(in crate::runtime) async fn ensure_not_empty(
        &self,
        cwd: String,
        shell: String,
    ) -> Result<()> {
        let (reply, receive) = oneshot::channel();
        self.send
            .send(Job::EnsureNotEmpty(cwd, shell, reply))
            .await
            .map_err(|_| Error::Closed)?;
        receive.await.map_err(|_| Error::Closed)?
    }
    pub(in crate::runtime) async fn send_pane_input_internal(
        &self,
        pane: Uuid,
        bytes: Vec<u8>,
    ) -> Result<()> {
        let (reply, receive) = oneshot::channel();
        self.send
            .send(Job::SendPaneInput(pane, bytes, reply))
            .await
            .map_err(|_| Error::Closed)?;
        receive.await.map_err(|_| Error::Closed)?
    }
    pub(in crate::runtime) async fn snapshot_pane_text_internal(
        &self,
        pane: Uuid,
    ) -> Result<String> {
        let (reply, receive) = oneshot::channel();
        self.send
            .send(Job::SnapshotPaneText(pane, reply))
            .await
            .map_err(|_| Error::Closed)?;
        receive.await.map_err(|_| Error::Closed)?
    }
    pub(in crate::runtime) async fn flush_pane_histories_internal(&self) -> Result<usize> {
        let (reply, receive) = oneshot::channel();
        self.send
            .send(Job::FlushPaneHistories(reply))
            .await
            .map_err(|_| Error::Closed)?;
        receive.await.map_err(|_| Error::Closed)
    }
    pub(in crate::runtime) async fn view_model_snapshot(
        &self,
    ) -> Result<(SessionDocument, Vec<ViewModelPaneRun>)> {
        let (reply, receive) = oneshot::channel();
        self.send
            .send(Job::ViewModelSnapshot(reply))
            .await
            .map_err(|_| Error::Closed)?;
        receive.await.map_err(|_| Error::Closed)?
    }
    pub(in crate::runtime) async fn apply_edit_internal(
        &self,
        edit: sodashitsu_domain::Edit,
    ) -> Result<serde_json::Value> {
        let (reply, receive) = oneshot::channel();
        self.send
            .send(Job::ApplyEdit(edit, reply))
            .await
            .map_err(|_| Error::Closed)?;
        receive.await.map_err(|_| Error::Closed)?
    }
    #[cfg(all(test, target_os = "linux"))]
    pub(in crate::runtime) async fn completion_candidate_for_test(
        &self,
        pane: Uuid,
    ) -> Option<bool> {
        let (reply, receive) = oneshot::channel();
        self.send
            .try_send(Job::CompletionCandidateForTest(pane, reply))
            .unwrap();
        receive.await.unwrap()
    }
    #[cfg(all(test, target_os = "linux"))]
    pub(in crate::runtime) async fn completion_ready_for_test(&self, pane: Uuid) -> bool {
        let (reply, receive) = oneshot::channel();
        self.send
            .try_send(Job::CompletionReadyForTest(pane, reply))
            .unwrap();
        receive.await.unwrap()
    }
    #[cfg(all(test, target_os = "linux"))]
    pub(in crate::runtime) async fn graph_owner_for_test(
        &self,
        pane: Uuid,
    ) -> Option<owner::GraphOwnerProbe> {
        let (reply, receive) = oneshot::channel();
        self.send
            .try_send(Job::GraphOwnerForTest(pane, reply))
            .ok()?;
        tokio::time::timeout(std::time::Duration::from_secs(2), receive)
            .await
            .ok()?
            .ok()?
    }

    #[cfg(all(test, target_os = "linux"))]
    pub(in crate::runtime) async fn graph_approval_for_test(&self, link: Uuid) -> Option<Uuid> {
        let (reply, receive) = oneshot::channel();
        self.send
            .try_send(Job::GraphApprovalForTest(link, reply))
            .ok()?;
        tokio::time::timeout(std::time::Duration::from_secs(2), receive)
            .await
            .ok()?
            .ok()?
    }

    #[cfg(all(test, target_os = "linux"))]
    pub(in crate::runtime) async fn record_graph_result_for_test(&self, link: Uuid) {
        let (reply, receive) = oneshot::channel();
        self.send
            .send(Job::GraphResultForTest(link, reply))
            .await
            .unwrap();
        tokio::time::timeout(std::time::Duration::from_secs(2), receive)
            .await
            .unwrap()
            .unwrap();
    }

    pub(super) async fn graph_settings(
        &self,
        grant: ConnectionGrant,
        request: GraphSettingsRequest,
    ) -> Result<serde_json::Value> {
        if !grant.is_normal_for(&self.clients) {
            return Err(Error::Unauthorized);
        }
        grant.check()?;
        let (reply, receive) = oneshot::channel();
        hub::operator_jobs::PublicationRouting::enqueue(
            &self.send,
            &self.operator_publications,
            |routing| Job::GraphSettings {
                grant,
                request,
                routing,
                reply,
            },
        )?;
        receive.await.map_err(|_| Error::Internal)?
    }

    pub(in crate::runtime) fn queue_fork_origin(
        &self,
        source: sodashitsu_agent_observation::Request,
        child: sodashitsu_agent_observation::Request,
    ) -> Result<()> {
        hub::operator_jobs::PublicationRouting::enqueue(
            &self.send,
            &self.operator_publications,
            |routing| Job::AnnotateFork {
                source,
                child,
                routing,
            },
        )
    }

    pub(super) fn subscribe_graph_results(
        &self,
        grant: &ConnectionGrant,
    ) -> Result<tokio::sync::broadcast::Receiver<graph_history::RunEvent>> {
        if !grant.is_normal_for(&self.clients) {
            return Err(Error::Unauthorized);
        }
        grant.check()?;
        Ok(self.graph_results.subscribe())
    }

    #[cfg(all(test, target_os = "linux"))]
    pub(in crate::runtime) fn send_graph_limit_for_test(&self, link_id: Uuid, limit: u16) {
        self.graph_limits
            .send(LimitEvent {
                link_id,
                limit,
                skip_connection: None,
                current: Arc::default(),
            })
            .unwrap_or_else(|_| panic!("private test has no limit receiver"));
    }

    pub(super) fn subscribe_graph_limits(
        &self,
        grant: &ConnectionGrant,
    ) -> Result<tokio::sync::broadcast::Receiver<LimitEvent>> {
        if !grant.is_normal_for(&self.clients) {
            return Err(Error::Unauthorized);
        }
        grant.check()?;
        Ok(self.graph_limits.subscribe())
    }

    pub(super) fn subscribe_graph_revision(
        &self,
        grant: &ConnectionGrant,
    ) -> Result<tokio::sync::watch::Receiver<GraphRevision>> {
        if !grant.is_normal_for(&self.clients) {
            return Err(Error::Unauthorized);
        }
        grant.check()?;
        Ok(self.graph_revision.subscribe())
    }

    pub(super) async fn graph_history(
        &self,
        grant: ConnectionGrant,
        link_id: Option<Uuid>,
        limit: usize,
    ) -> Result<Vec<Arc<graph_history::Run>>> {
        if !grant.is_normal_for(&self.clients) {
            return Err(Error::Unauthorized);
        }
        grant.check()?;
        let (reply, receive) = oneshot::channel();
        hub::operator_jobs::PublicationRouting::enqueue(
            &self.send,
            &self.operator_publications,
            |routing| Job::GraphHistory {
                grant,
                link_id,
                limit,
                routing,
                reply,
            },
        )?;
        receive.await.map_err(|_| Error::Internal)?
    }

    pub(super) fn popup_notices(
        &self,
    ) -> tokio::sync::broadcast::Receiver<(Uuid, serde_json::Value)> {
        self.popup_notices.subscribe()
    }
    pub async fn call(&self, secret: Secret, operation: Operation) -> Result<serde_json::Value> {
        if self.clients.status() != Status::Running {
            return Err(Error::Closed);
        }
        if !self.auth.verify_session(Some(&secret)) {
            return Err(Error::Unauthorized);
        }
        let (reply, receive) = oneshot::channel();
        let job = AuthenticatedJob {
            secret,
            operation,
            reply,
        };
        {
            let publishing = self
                .operator_publications
                .lock()
                .map_err(|_| Error::Internal)?;
            if *publishing != 0 && job.operation.touches_only_live_pane() {
                self.live.try_send(job).map_err(queue_error)?;
            } else {
                self.send
                    .try_send(Job::Authenticated(job))
                    .map_err(queue_error)?;
            }
        }
        receive.await.map_err(|_| Error::Internal)?
    }
    pub(in crate::runtime) async fn upload_run(
        &self,
        secret: Secret,
        pane: Uuid,
        run: Uuid,
        grant: ConnectionGrant,
    ) -> Result<BindingRun> {
        let (send, receive) = oneshot::channel();
        self.call(secret, Operation::UploadRun(pane, run, grant, send))
            .await?;
        receive.await.map_err(|_| Error::Internal)
    }

    pub async fn observe(
        &self,
        secret: Secret,
        pane: Uuid,
        run: Uuid,
        grant: ConnectionGrant,
    ) -> Result<render::Receiver> {
        let (send, receive) = oneshot::channel();
        self.call(secret, Operation::Observe(pane, run, grant, send))
            .await?;
        receive.await.map_err(|_| Error::Closed)?
    }
    pub async fn wait_stopped(&self) -> Result<()> {
        let mut join = self.join.lock().await;
        let result = join.as_mut().ok_or(Error::Closed)?.await;
        join.take();
        result.map_err(|_| Error::ShutdownIncomplete)?
    }
}

#[cfg(all(test, target_os = "linux"))]
pub(in crate::runtime) use hub::prompt_input::ScheduledPaneFixture;
