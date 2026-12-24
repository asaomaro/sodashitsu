use super::{
    Error, Shared,
    lifecycle::{ClientLease, Window},
    panes::render::{Observation, Receiver},
};
use axum::extract::ws::{CloseFrame, Message, WebSocket};
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use futures_util::{
    Sink, SinkExt,
    future::{poll_fn, select_all},
};
use serde::{Deserialize, Serialize};
use serde_json::json;
use sodashitsu_protocol::MANAGEMENT_REQUESTS_PER_SECOND;
use sodashitsu_terminal::render::{RenderBuffer, RenderGraphics, RenderSnapshot};
use std::{
    collections::{HashSet, VecDeque},
    io::Write,
    pin::Pin,
    sync::Arc,
    time::{Duration, Instant},
};
use uuid::Uuid;
#[cfg(target_os = "linux")]
mod agent_display;
#[cfg(target_os = "linux")]
mod agent_fork;
mod resource_monitor;
#[cfg(target_os = "linux")]
pub(super) use agent_fork::readiness::Registry as ForkReadiness;
#[cfg(target_os = "linux")]
mod agent_keys;
#[cfg(target_os = "linux")]
mod child_control;
#[cfg(target_os = "linux")]
mod clipboard;
#[cfg(target_os = "linux")]
mod conversation;
#[cfg(target_os = "linux")]
mod dropped_file;
#[cfg(target_os = "linux")]
mod graph;
#[cfg(target_os = "linux")]
mod history;
#[cfg(target_os = "linux")]
pub(super) mod notifications;
#[cfg(target_os = "linux")]
mod preview;
#[cfg(target_os = "linux")]
mod usage_analysis;
#[cfg(all(test, target_os = "linux"))]
pub(super) use preview::LocalRpc as PreviewLocalRpc;
#[cfg(target_os = "linux")]
pub(super) use preview::controller::Controller as PreviewController;
#[cfg(all(test, target_os = "linux"))]
pub(super) use preview::managed::{
    ManagedRun as ManagedPreviewRun, Pauses as ManagedPreviewPauses,
    ReadyPause as ManagedPreviewReadyPause, start as start_managed_preview,
};
#[cfg(target_os = "linux")]
pub(super) use preview::remote_channel::serve as serve_managed_preview;
#[cfg(target_os = "linux")]
pub(super) mod publication;
#[cfg(target_os = "linux")]
mod questions;
mod summary_settings;
#[cfg(target_os = "linux")]
mod transfer;
mod web_preferences;
#[cfg(target_os = "linux")]
pub(super) const QUESTION_RESPONSE_BYTES: usize = questions::RESPOND_BYTES;

pub(in crate::runtime) const FRAME_BYTES: usize = 1024 * 1024;
pub(in crate::runtime) const STATE_BYTES: usize = sodashitsu_domain::MAX_DOCUMENT_BYTES + 8192;
const TRANSACTION_BYTES: usize = 16 * 1024 * 1024;
const ORDINARY_INPUT_BYTES: usize = 16 * 1024;
#[cfg(target_os = "linux")]
pub(super) use sodashitsu_protocol::agent_transfer::TRANSFER_PARTS_PER_SECOND;

pub(super) fn client_message_bytes(_shared: &Shared) -> usize {
    #[cfg(target_os = "linux")]
    if _shared
        .actor
        .as_ref()
        .is_none_or(|actor| actor.role() == sodashitsu_machines::control::Role::TerminalClient)
    {
        return questions::RESPOND_BYTES
            .max(sodashitsu_protocol::session_tools::SAVE_REQUEST_BYTES)
            .max(graph::LINK_UPDATE_BYTES)
            .max(256 * 1024)
            .max(sodashitsu_protocol::agent_transfer::IMPORT_CHUNK_REQUEST_BYTES)
            .max(sodashitsu_protocol::clipboard_image::remote::CHUNK_REQUEST_BYTES)
            .max(sodashitsu_protocol::dropped_file::remote::CHUNK_REQUEST_BYTES)
            .max(sodashitsu_protocol::web_preview::http::LARGE_REQUEST_BYTES)
            .max(sodashitsu_protocol::web_preview::app_socket::WRITE_REQUEST_BYTES);
    }
    #[cfg(not(target_os = "linux"))]
    {
        return 256 * 1024;
    }
    #[cfg(target_os = "linux")]
    ORDINARY_INPUT_BYTES
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Request {
    id: u32,
    method: Method,
    params: Option<serde_json::Value>,
}

fn parse_request(text: &str, limit: usize) -> Option<Request> {
    let value = sodashitsu_protocol::json::parse(
        text.as_bytes(),
        sodashitsu_protocol::json::Limits {
            input_bytes: limit,
            output_bytes: limit,
            max_depth: 12,
            max_nodes: 4096,
        },
    )
    .ok()?;
    serde_json::from_value(value).ok()
}

/// Enforce file method capability and correlation on both small and large frames.
#[cfg(target_os = "linux")]
pub(super) fn file_relay_input(
    text: &str,
    maximum: usize,
    allowed: bool,
) -> super::Result<Option<Option<u32>>> {
    use sodashitsu_protocol::dropped_file::remote::{
        CHUNK_REQUEST_BYTES, CONTROL_REQUEST_BYTES, Selection,
    };
    if text.len() > maximum {
        return Err(Error::InvalidInput);
    }
    let value = match sodashitsu_protocol::json::parse(
        text.as_bytes(),
        sodashitsu_protocol::json::Limits {
            input_bytes: maximum,
            output_bytes: maximum,
            max_depth: 12,
            max_nodes: 4096,
        },
    ) {
        Ok(value) => value,
        Err(_) => return Ok(None),
    };
    let Some(method) = value.get("method").and_then(|v| v.as_str()) else {
        return Ok(None);
    };
    if !matches!(
        method,
        "dropped_file_begin" | "dropped_file_chunk" | "dropped_file_commit" | "dropped_file_cancel"
    ) {
        return Ok(None);
    }
    let limit = if method == "dropped_file_chunk" {
        CHUNK_REQUEST_BYTES
    } else {
        CONTROL_REQUEST_BYTES
    };
    if !allowed || text.len() > limit || text.len() > maximum {
        return Err(Error::InvalidInput);
    }
    let request: Request = serde_json::from_value(value).map_err(|_| Error::InvalidInput)?;
    if request.id == 0 {
        return Err(Error::InvalidInput);
    }
    let correlated = request
        .params
        .as_ref()
        .and_then(Selection::supplied_id)
        .is_some();
    Ok(Some((!correlated).then_some(request.id)))
}

/// Returns a local error request id for a recognized, bounded chunk whose
/// parameters are invalid. Unrelated or oversized input still closes the relay.
#[cfg(target_os = "linux")]
pub(super) fn large_relay_input(
    text: &str,
    maximum: usize,
    allow_questions: bool,
) -> super::Result<Option<u32>> {
    use sodashitsu_protocol::agent_transfer::{IMPORT_CHUNK_REQUEST_BYTES, ImportChunk};
    use sodashitsu_protocol::clipboard_image::remote::{CHUNK_REQUEST_BYTES, Selection};
    use sodashitsu_protocol::web_preview::{app_socket, http};
    let request = parse_request(text, maximum).ok_or(Error::InvalidInput)?;
    match request.method {
        Method::QuestionRespond if allow_questions && text.len() <= QUESTION_RESPONSE_BYTES => {
            questions::response(request.params)
                .map(|_| None)
                .map_err(|_| Error::InvalidInput)
        }
        Method::WorkImportChunk if text.len() <= IMPORT_CHUNK_REQUEST_BYTES => {
            let valid = request
                .params
                .is_some_and(|params| ImportChunk::parse(params).is_ok());
            Ok((!valid).then_some(request.id))
        }
        Method::ClipboardImageChunk if request.id != 0 && text.len() <= CHUNK_REQUEST_BYTES => {
            // B owns upload state and must receive malformed parts that can
            // be correlated to its current transfer. A validates the bounded
            // envelope without decoding or storing the image.
            let correlated = request
                .params
                .as_ref()
                .and_then(Selection::supplied_id)
                .is_some();
            Ok((!correlated).then_some(request.id))
        }
        method @ (Method::PreviewHttpBegin | Method::PreviewHttpWrite)
            if text.len() <= http::LARGE_REQUEST_BYTES =>
        {
            let method = if matches!(method, Method::PreviewHttpBegin) {
                http::Method::Begin
            } else {
                http::Method::Write
            };
            let valid = request
                .params
                .is_some_and(|params| http::Request::parse(method, params).is_ok());
            Ok((!valid).then_some(request.id))
        }
        method @ (Method::PreviewWsBegin | Method::PreviewWsWrite) => {
            let method = if matches!(method, Method::PreviewWsBegin) {
                app_socket::Method::Begin
            } else {
                app_socket::Method::Write
            };
            if text.len() > method.request_bytes() {
                return Err(Error::InvalidInput);
            }
            let valid = request
                .params
                .is_some_and(|params| app_socket::Request::parse(method, params).is_ok());
            Ok((!valid).then_some(request.id))
        }
        _ => Err(Error::InvalidInput),
    }
}
#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
enum Method {
    StateRead,
    SystemResources,
    ResourceMonitor,
    AgentDisplayWatch,
    AgentDisplaySeen,
    AgentIntegrationsStatus,
    AgentHookChange,
    AgentStatuslineInstall,
    AgentStatuslineUninstall,
    GraphRead,
    GraphScreenRead,
    GraphPaneOptions,
    GraphPaneAdd,
    GraphPaneReceipt,
    GraphPaneContinue,
    GraphLinksGet,
    GraphRemoteCatalogGet,
    GraphForkOriginsGet,
    GraphLayoutGet,
    GraphArrangementGet,
    GraphArrangementMove,
    GraphLinksUpdate,
    GraphHistory,
    GraphHistoryWatch,
    GraphHistoryUnwatch,
    GraphSettingsWatch,
    GraphSettingsUnwatch,
    GraphLimitWatch,
    GraphLimitUnwatch,
    AgentSendKeys,
    AgentPrompt,
    AgentPromptChecked,
    AgentStart,
    AgentNameSet,
    AgentNameResolve,
    AgentStartNameStatus,
    DesktopConversationGet,
    DesktopConversationChange,
    DesktopConversationReceipt,
    AgentConversation,
    AgentSessionToolsWatch,
    AgentSessionNotes,
    AgentSessionTodos,
    AgentSessionNoteSave,
    AgentSessionNoteDelete,
    AgentConversationSourceWatch,
    AgentConversationSourceUnwatch,
    AgentUsage,
    AgentUsageAccounts,
    AgentUsageInsights,
    AgentUsageAccountCost,
    CodexSubagents,
    ChildHistory,
    ChildControl,
    ChildSend,
    ChildHistoryTranscriptOpen,
    ChildHistoryUsageOpen,
    ChildTranscriptOpen,
    ChildTranscriptRead,
    ChildTranscriptClose,
    ChildUsageOpen,
    ChildUsageRead,
    AgentSummary,
    AgentSummaryCached,
    AgentSummaryModels,
    AgentSummaryModelOptions,
    AgentSummaryCancel,
    AgentUsageAnalysisGenerate,
    AgentUsageAnalysisCancel,
    AgentSummarySettingsGet,
    WebPreferencesGet,
    WebPreferencesPatch,
    AgentSummarySettingsSet,
    AgentSessions,
    AgentResume,
    AgentForkPreview,
    AgentForkWorktreePreview,
    AgentForkWorktreeStart,
    AgentForkStart,
    AgentForkStatus,
    AgentForkNoticeStatus,
    PreviewRegister,
    PreviewList,
    PreviewStop,
    PreviewRemove,
    PreviewWatch,
    PreviewUnwatch,
    PreviewHelperAttach,
    PreviewHelperRenew,
    PreviewHelperBind,
    PreviewHelperSelect,
    PreviewHelperProbe,
    PreviewHelperStart,
    PreviewHelperStop,
    PreviewPrepare,
    PreviewHelperWork,
    PreviewHelperActive,
    PreviewCancelPrepare,
    PreviewHelperReady,
    PreviewHelperReadiness,
    PreviewViewReadiness,
    PreviewOfferList,
    PreviewOfferGet,
    PreviewViewAccept,
    PreviewViewStatus,
    PreviewViewClose,
    PreviewHttpBegin,
    PreviewHttpWrite,
    PreviewHttpRead,
    PreviewHttpCancel,
    PreviewWsBegin,
    PreviewWsWrite,
    PreviewWsRead,
    PreviewWsCancel,
    NotificationCurrent,
    NotificationConfirmOpen,
    NotificationState,
    NotificationSubscribe,
    NotificationUpdate,
    NotificationLiveSubscribe,
    NotificationInboxSubscribe,
    NotificationInboxUnsubscribe,
    NotificationSummary,
    NotificationReply,
    NotificationReplyStatus,
    WorkExportStart,
    WorkExportRead,
    WorkImportStart,
    WorkImportChunk,
    WorkImportFinish,
    WorkImportInstall,
    ClipboardImageBegin,
    ClipboardImageChunk,
    ClipboardImageCommit,
    ClipboardImageCancel,
    DroppedFileBegin,
    DroppedFileChunk,
    DroppedFileCommit,
    DroppedFileCancel,
    TerminalTheme,
    CustomCommandsList,
    CustomCommandsReload,
    CustomCommandRun,
    CustomCommandPopupClose,
    PaneSubscribe,
    PaneUnsubscribe,
    PaneUnsubscribeAll,
    Ping,
    PaneAck,
    PaneConfirm,
    PaneInput,
    PaneGrid,
    MachinesSubscribe,
    MachinesUnsubscribe,
    DisplaySubscribe,
    DisplayFrame,
    DisplayAck,
    QuestionSubscribe,
    QuestionSubscribeSingle,
    QuestionSubscribeText,
    QuestionUnsubscribe,
    QuestionList,
    QuestionRead,
    QuestionMediaRead,
    QuestionRespond,
    SchedulesSubscribe,
    SchedulesUnsubscribe,
}
#[cfg(target_os = "linux")]
impl Method {
    fn preview_controller(&self) -> Option<sodashitsu_protocol::web_preview::controller::Method> {
        use sodashitsu_protocol::web_preview::controller::Method as Command;
        match self {
            Self::PreviewHelperBind => Some(Command::Bind),
            Self::PreviewHelperProbe => Some(Command::Probe),
            Self::PreviewHelperStart => Some(Command::Start),
            Self::PreviewHelperStop => Some(Command::Stop),
            _ => None,
        }
    }

    fn notification(&self) -> Option<notifications::ScreenMethod> {
        use notifications::ScreenMethod;
        use sodashitsu_protocol::notifications::Method as Notice;
        Some(ScreenMethod::Shared(match self {
            Self::NotificationCurrent => Notice::Current,
            Self::NotificationConfirmOpen => Notice::ConfirmOpen,
            Self::NotificationState => Notice::State,
            Self::NotificationSubscribe => Notice::Subscribe,
            Self::NotificationUpdate => Notice::Update,
            Self::NotificationLiveSubscribe => return Some(ScreenMethod::Live),
            Self::NotificationInboxSubscribe => return Some(ScreenMethod::Inbox),
            Self::NotificationInboxUnsubscribe => return Some(ScreenMethod::InboxUnsubscribe),
            Self::NotificationSummary => return Some(ScreenMethod::Summary),
            Self::NotificationReply => return Some(ScreenMethod::Reply),
            Self::NotificationReplyStatus => return Some(ScreenMethod::ReplyStatus),
            _ => return None,
        }))
    }

    fn preview_stream_part(&self) -> bool {
        matches!(
            self,
            Self::PreviewHttpRead
                | Self::PreviewHttpWrite
                | Self::PreviewWsRead
                | Self::PreviewWsWrite
        )
    }

    fn preview(&self) -> Option<preview::Method> {
        use preview::Method::{AppSocket, Candidate, Helper, Http, Offer, Preparation, Viewer};
        use sodashitsu_protocol::web_preview::{
            Method as Preview, app_socket, helper, http, offers, preparations,
            viewers::Method as Viewers,
        };
        Some(match self {
            Self::PreviewRegister => Candidate(Preview::Register),
            Self::PreviewList => Candidate(Preview::List),
            Self::PreviewStop => Candidate(Preview::Stop),
            Self::PreviewRemove => Candidate(Preview::Remove),
            Self::PreviewWatch => Viewer(Viewers::Watch),
            Self::PreviewUnwatch => Viewer(Viewers::Unwatch),
            Self::PreviewHelperAttach => Helper(helper::Method::Attach),
            Self::PreviewHelperRenew => Helper(helper::Method::Renew),
            Self::PreviewPrepare => Preparation(preparations::Method::Prepare),
            Self::PreviewHelperWork => Preparation(preparations::Method::Work),
            Self::PreviewHelperActive => Preparation(preparations::Method::Active),
            Self::PreviewCancelPrepare => Preparation(preparations::Method::Cancel),
            Self::PreviewHelperReady => Offer(offers::Method::Ready),
            Self::PreviewHelperReadiness => Offer(offers::Method::HelperReadiness),
            Self::PreviewViewReadiness => Offer(offers::Method::ViewReadiness),
            Self::PreviewOfferList => Offer(offers::Method::List),
            Self::PreviewOfferGet => Offer(offers::Method::Get),
            Self::PreviewViewAccept => Offer(offers::Method::Accept),
            Self::PreviewViewStatus => Offer(offers::Method::Status),
            Self::PreviewViewClose => Offer(offers::Method::Close),
            Self::PreviewHttpBegin => Http(http::Method::Begin),
            Self::PreviewHttpWrite => Http(http::Method::Write),
            Self::PreviewHttpRead => Http(http::Method::Read),
            Self::PreviewHttpCancel => Http(http::Method::Cancel),
            Self::PreviewWsBegin => AppSocket(app_socket::Method::Begin),
            Self::PreviewWsWrite => AppSocket(app_socket::Method::Write),
            Self::PreviewWsRead => AppSocket(app_socket::Method::Read),
            Self::PreviewWsCancel => AppSocket(app_socket::Method::Cancel),
            _ => return None,
        })
    }
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Subscribe {
    pane_id: Uuid,
    run_id: Uuid,
    #[serde(default)]
    inline_images: bool,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Ack {
    pane_id: Uuid,
    run_id: Uuid,
    sequence: String,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Unsubscribe {
    pane_id: Uuid,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct InputRequest {
    pane_id: Uuid,
    run_id: Uuid,
    data_base64: String,
}
fn decode_input(params: Option<serde_json::Value>) -> Result<(Uuid, Uuid, Vec<u8>), Error> {
    let input: InputRequest = serde_json::from_value(params.ok_or(Error::InvalidInput)?)
        .map_err(|_| Error::InvalidInput)?;
    if input.pane_id.is_nil() || input.run_id.is_nil() || input.data_base64.len() > 10923 {
        return Err(Error::InvalidInput);
    }
    let bytes = URL_SAFE_NO_PAD
        .decode(&input.data_base64)
        .map_err(|_| Error::InvalidInput)?;
    if bytes.is_empty() || bytes.len() > 8192 || URL_SAFE_NO_PAD.encode(&bytes) != input.data_base64
    {
        return Err(Error::InvalidInput);
    }
    Ok((input.pane_id, input.run_id, bytes))
}
struct Subscription {
    pane: Uuid,
    run: Uuid,
    receiver: Receiver,
    inline_images: bool,
    last: Option<Arc<Observation>>,
    in_flight: bool,
    ack_deadline: Instant,
}
struct Limited {
    bytes: Vec<u8>,
    maximum: usize,
}
impl Write for Limited {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        if bytes.len() > self.maximum - self.bytes.len() {
            return Err(std::io::Error::other("frame limit"));
        }
        self.bytes.extend_from_slice(bytes);
        Ok(bytes.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}
fn encode(value: &impl Serialize, maximum: usize) -> Result<String, ()> {
    let mut writer = Limited {
        bytes: Vec::new(),
        maximum,
    };
    serde_json::to_writer(&mut writer, value).map_err(|_| ())?;
    String::from_utf8(writer.bytes).map_err(|_| ())
}
#[cfg(target_os = "linux")]
type MachineSubscription = super::machines::metadata::Subscription;
#[cfg(not(target_os = "linux"))]
type MachineSubscription = ();
#[cfg(target_os = "linux")]
type MachinePacket = super::machines::metadata::Packet;
#[cfg(not(target_os = "linux"))]
type MachinePacket = ();

async fn next_machine(_subscription: &mut Option<MachineSubscription>) -> Option<MachinePacket> {
    #[cfg(target_os = "linux")]
    if let Some(subscription) = _subscription.as_mut() {
        return subscription.next().await;
    }
    std::future::pending().await
}

#[cfg(target_os = "linux")]
type QuestionSubscription = questions::Subscription;
#[cfg(not(target_os = "linux"))]
type QuestionSubscription = ();

async fn next_question(_subscription: &mut Option<QuestionSubscription>) -> bool {
    #[cfg(target_os = "linux")]
    return questions::changed(_subscription).await;
    #[cfg(not(target_os = "linux"))]
    std::future::pending().await
}

#[cfg(target_os = "linux")]
type ConversationPending = conversation::Pending;
#[cfg(not(target_os = "linux"))]
type ConversationPending = ();
#[cfg(target_os = "linux")]
type ConversationReply = conversation::Reply;
#[cfg(not(target_os = "linux"))]
type ConversationReply = ();

async fn next_conversation(_pending: &mut Option<ConversationPending>) -> ConversationReply {
    #[cfg(target_os = "linux")]
    return conversation::next(_pending).await;
    #[cfg(not(target_os = "linux"))]
    std::future::pending().await
}

#[cfg(target_os = "linux")]
type UsageAnalysisPending = usage_analysis::Pending;
#[cfg(not(target_os = "linux"))]
type UsageAnalysisPending = ();
#[cfg(target_os = "linux")]
type UsageAnalysisReply = usage_analysis::Reply;
#[cfg(not(target_os = "linux"))]
type UsageAnalysisReply = ();
async fn next_usage_analysis(_pending: &mut Option<UsageAnalysisPending>) -> UsageAnalysisReply {
    #[cfg(target_os = "linux")]
    return usage_analysis::next(_pending).await;
    #[cfg(not(target_os = "linux"))]
    std::future::pending().await
}

#[cfg(target_os = "linux")]
type ChildControlPending = child_control::Pending;
#[cfg(not(target_os = "linux"))]
type ChildControlPending = ();
#[cfg(target_os = "linux")]
type ChildControlReply = child_control::Reply;
#[cfg(not(target_os = "linux"))]
type ChildControlReply = ();
async fn next_child_control(_pending: &mut Option<ChildControlPending>) -> ChildControlReply {
    #[cfg(target_os = "linux")]
    return child_control::next(_pending).await;
    #[cfg(not(target_os = "linux"))]
    std::future::pending().await
}

#[cfg(target_os = "linux")]
type ConversationSource = conversation::SourceSubscription;
#[cfg(target_os = "linux")]
type ConversationSources = conversation::SourceSubscriptions;
#[cfg(not(target_os = "linux"))]
type ConversationSource = ();
#[cfg(not(target_os = "linux"))]
type ConversationSources = ();

async fn changed_conversation_source(_source: &mut ConversationSources) -> ConversationSource {
    #[cfg(target_os = "linux")]
    return conversation::source_changed(_source).await;
    #[cfg(not(target_os = "linux"))]
    std::future::pending().await
}

#[cfg(target_os = "linux")]
type HistoryPending = history::Pending;
#[cfg(not(target_os = "linux"))]
type HistoryPending = ();
#[cfg(target_os = "linux")]
type HistoryReply = history::Reply;
#[cfg(not(target_os = "linux"))]
type HistoryReply = ();

async fn next_history(_pending: &mut Option<HistoryPending>) -> HistoryReply {
    #[cfg(target_os = "linux")]
    return history::next(_pending).await;
    #[cfg(not(target_os = "linux"))]
    std::future::pending().await
}

#[cfg(target_os = "linux")]
type PreviewPending = preview::Pending;
#[cfg(not(target_os = "linux"))]
type PreviewPending = ();
#[cfg(target_os = "linux")]
type PreviewReply = preview::Reply;
#[cfg(not(target_os = "linux"))]
type PreviewReply = ();

async fn next_preview(_pending: &mut Option<PreviewPending>) -> PreviewReply {
    #[cfg(target_os = "linux")]
    return preview::next(_pending).await;
    #[cfg(not(target_os = "linux"))]
    std::future::pending().await
}

#[cfg(target_os = "linux")]
type PreviewControllerScreen = preview::controller_screen::Screen;
#[cfg(not(target_os = "linux"))]
type PreviewControllerScreen = ();
#[cfg(target_os = "linux")]
type PreviewControllerReply = (
    u32,
    super::agents::Result<preview::controller_screen::Success>,
);
#[cfg(not(target_os = "linux"))]
type PreviewControllerReply = ();

async fn next_preview_controller(_screen: &mut PreviewControllerScreen) -> PreviewControllerReply {
    #[cfg(target_os = "linux")]
    return _screen.next().await;
    #[cfg(not(target_os = "linux"))]
    std::future::pending().await
}

#[cfg(target_os = "linux")]
type NotificationScreen = notifications::Screen;
#[cfg(not(target_os = "linux"))]
type NotificationScreen = ();
#[cfg(target_os = "linux")]
type NotificationEvent = notifications::Event;
#[cfg(not(target_os = "linux"))]
type NotificationEvent = ();

async fn next_notification(_screen: &mut NotificationScreen) -> NotificationEvent {
    #[cfg(target_os = "linux")]
    return _screen.next().await;
    #[cfg(not(target_os = "linux"))]
    std::future::pending().await
}

#[cfg(target_os = "linux")]
type TransferPending = transfer::Pending;
#[cfg(not(target_os = "linux"))]
type TransferPending = ();
#[cfg(target_os = "linux")]
type TransferReply = transfer::Reply;
#[cfg(not(target_os = "linux"))]
type TransferReply = ();

async fn next_transfer(_pending: &mut Option<TransferPending>) -> TransferReply {
    #[cfg(target_os = "linux")]
    return transfer::next(_pending).await;
    #[cfg(not(target_os = "linux"))]
    std::future::pending().await
}

#[cfg(target_os = "linux")]
type ClipboardScreen = clipboard::Screen;
#[cfg(not(target_os = "linux"))]
type ClipboardScreen = ();
#[cfg(target_os = "linux")]
type ClipboardEvent = clipboard::Event;
#[cfg(not(target_os = "linux"))]
type ClipboardEvent = ();

async fn next_clipboard(_screen: &mut ClipboardScreen) -> ClipboardEvent {
    #[cfg(target_os = "linux")]
    return _screen.next().await;
    #[cfg(not(target_os = "linux"))]
    std::future::pending().await
}

#[cfg(target_os = "linux")]
type FileScreen = dropped_file::Screen;
#[cfg(not(target_os = "linux"))]
type FileScreen = ();
#[cfg(target_os = "linux")]
type FileEvent = dropped_file::Event;
#[cfg(not(target_os = "linux"))]
type FileEvent = ();
async fn next_file(_screen: &mut FileScreen) -> FileEvent {
    #[cfg(target_os = "linux")]
    return _screen.next().await;
    #[cfg(not(target_os = "linux"))]
    std::future::pending().await
}

type ScheduleSubscription = tokio::sync::watch::Receiver<Arc<sodashitsu_schedules::Document>>;

async fn next_schedule(subscription: &mut Option<ScheduleSubscription>) -> Option<u64> {
    if let Some(subscription) = subscription.as_mut() {
        return subscription
            .changed()
            .await
            .ok()
            .map(|()| subscription.borrow_and_update().revision());
    }
    std::future::pending().await
}

#[cfg(target_os = "linux")]
async fn send_machine(
    socket: &mut WebSocket,
    shared: &Shared,
    lease: &mut ClientLease,
    subscription: &MachineSubscription,
    packet: MachinePacket,
) -> Result<(), ()> {
    let writable = tokio::select! { biased;
        _=lease.cancelled()=>Err(()),
        result=tokio::time::timeout(Duration::from_secs(3),poll_fn(|cx| Pin::new(&mut *socket).poll_ready(cx)))
            =>result.map_err(|_|()).and_then(|result|result.map_err(|_|())),
    };
    writable?;
    let service = shared.machines.get().ok_or(())?;
    if !subscription.current(&packet, &service.store, &service.manager) {
        return Ok(());
    }
    if !lease.authorized(&shared.auth) {
        return Err(());
    }
    Pin::new(&mut *socket)
        .start_send(Message::Text(packet.text.as_ref().to_owned().into()))
        .map_err(|_| ())?;
    tokio::select! { biased;
        _=lease.cancelled()=>Err(()),
        result=tokio::time::timeout(Duration::from_secs(3),socket.flush())
            =>result.map_err(|_|()).and_then(|result|result.map_err(|_|())),
    }
}

async fn send(
    socket: &mut WebSocket,
    shared: &Shared,
    lease: &mut ClientLease,
    message: Message,
) -> Result<(), ()> {
    if !lease.authorized(&shared.auth) {
        return Err(());
    }
    tokio::select! {biased;
        _=lease.cancelled()=>Err(()),
        result=tokio::time::timeout(Duration::from_secs(3),socket.send(message))=>result.map_err(|_|())?.map_err(|_|()),
    }
}

#[cfg(target_os = "linux")]
async fn wait_writer(socket: &mut WebSocket, lease: &mut ClientLease) -> Result<(), ()> {
    tokio::select! { biased;
        _ = lease.cancelled() => Err(()),
        ready = tokio::time::timeout(Duration::from_secs(3), poll_fn(|cx| Pin::new(&mut *socket).poll_ready(cx))) =>
            ready.map_err(|_| ()).and_then(|result| result.map_err(|_| ())),
    }
}

#[cfg(target_os = "linux")]
async fn flush(socket: &mut WebSocket, lease: &mut ClientLease) -> Result<(), ()> {
    tokio::select! { biased;
        _ = lease.cancelled() => Err(()),
        flushed = tokio::time::timeout(Duration::from_secs(3), socket.flush()) =>
            flushed.map_err(|_| ()).and_then(|result| result.map_err(|_| ())),
    }
}
async fn json_send(
    socket: &mut WebSocket,
    shared: &Shared,
    lease: &mut ClientLease,
    value: &impl Serialize,
    maximum: usize,
) -> Result<(), ()> {
    send(
        socket,
        shared,
        lease,
        Message::Text(encode(value, maximum)?.into()),
    )
    .await
}
#[derive(Serialize)]
struct BufferOrder<'a> {
    history: usize,
    cursor: (usize, usize),
    lines: Vec<&'a str>,
}
fn order(buffer: &RenderBuffer) -> BufferOrder<'_> {
    BufferOrder {
        history: buffer.history,
        cursor: buffer.cursor,
        lines: buffer.lines.iter().map(|row| row.key.as_str()).collect(),
    }
}
async fn display(
    socket: &mut WebSocket,
    shared: &Shared,
    lease: &mut ClientLease,
    sub: &Subscription,
    current: &Observation,
) -> Result<(), ()> {
    let Some(view) = &current.display else {
        return Err(());
    };
    let base = sub.last.as_ref().map(|last| last.sequence.to_string());
    let sequence = current.sequence.to_string();
    #[derive(Serialize)]
    struct Begin<'a> {
        event: &'static str,
        pane_id: Uuid,
        run_id: Uuid,
        base_sequence: Option<String>,
        sequence: &'a str,
        cols: usize,
        rows: usize,
        normal: BufferOrder<'a>,
        alternate: BufferOrder<'a>,
        alternate_active: bool,
        cursor: &'a sodashitsu_terminal::render::Cursor,
        input: &'a sodashitsu_terminal::render::InputModes,
        palette: &'a [(sodashitsu_terminal::render::RenderColor, [u8; 3])],
        metadata: &'a sodashitsu_terminal::render::RenderMetadata,
        host_palette: &'a sodashitsu_terminal::render::HostPalette,
        limits: &'a sodashitsu_terminal::render::RenderLimits,
    }
    let begin = Begin {
        event: "terminal_begin",
        pane_id: sub.pane,
        run_id: sub.run,
        base_sequence: base,
        sequence: &sequence,
        cols: view.cols,
        rows: view.rows,
        normal: order(&view.normal),
        alternate: order(&view.alternate),
        alternate_active: view.alternate_active,
        cursor: &view.cursor,
        input: &view.input,
        palette: &view.palette,
        metadata: &view.metadata,
        host_palette: &view.host_palette,
        limits: &view.limits,
    };
    let begin = encode(&begin, FRAME_BYTES)?;
    let mut sent = begin.len();
    send(socket, shared, lease, Message::Text(begin.into())).await?;
    let known: HashSet<&str> = sub
        .last
        .as_ref()
        .and_then(|last| last.display.as_ref())
        .map(|old| {
            old.normal
                .lines
                .iter()
                .chain(&old.alternate.lines)
                .map(|row| row.key.as_str())
                .collect()
        })
        .unwrap_or_default();
    let mut prefix = encode(
        &json!({"event":"terminal_rows","pane_id":sub.pane,"run_id":sub.run,"sequence":sequence}),
        FRAME_BYTES,
    )?;
    prefix.pop();
    prefix.push_str(",\"rows\":[");
    let mut page = prefix.clone();
    let mut count = 0;
    for row in view.normal.lines.iter().chain(&view.alternate.lines) {
        if known.contains(row.key.as_str()) {
            continue;
        }
        let encoded = encode(row.as_ref(), FRAME_BYTES)?;
        if prefix.len() + encoded.len() + 2 > FRAME_BYTES {
            return Err(());
        }
        if page.len() + encoded.len() + 3 > FRAME_BYTES {
            page.push_str("]}");
            sent = sent.checked_add(page.len()).ok_or(())?;
            if sent > TRANSACTION_BYTES {
                return Err(());
            }
            send(socket, shared, lease, Message::Text(page.into())).await?;
            page = prefix.clone();
            count = 0;
        }
        if count != 0 {
            page.push(',');
        }
        page.push_str(&encoded);
        count += 1;
    }
    if count != 0 {
        page.push_str("]}");
        sent = sent.checked_add(page.len()).ok_or(())?;
        if sent > TRANSACTION_BYTES {
            return Err(());
        }
        send(socket, shared, lease, Message::Text(page.into())).await?;
    }
    let commit = finish_display(
        view,
        &json!({"event":"terminal_commit","pane_id":sub.pane,"run_id":sub.run,"sequence":sequence,"exit":current.exit,"error":current.error}),
        sent,
        sub.inline_images,
    )?;
    send(socket, shared, lease, Message::Text(commit.into())).await
}

fn finish_display(
    view: &RenderSnapshot,
    commit: &serde_json::Value,
    sent: usize,
    inline_images: bool,
) -> Result<String, ()> {
    let remaining = FRAME_BYTES.min(TRANSACTION_BYTES.checked_sub(sent).ok_or(())?);
    let text = encode(commit, remaining)?;
    if inline_images && let Some(graphics) = view.graphics() {
        #[derive(Serialize)]
        struct GraphicsCommit<'a> {
            #[serde(flatten)]
            text: &'a serde_json::Value,
            graphics: RenderGraphics<'a>,
        }
        if let Ok(image_commit) = encode(
            &GraphicsCommit {
                text: commit,
                graphics,
            },
            remaining,
        ) {
            return Ok(image_commit);
        }
    }
    Ok(text)
}
async fn transmit(
    socket: &mut WebSocket,
    shared: &Shared,
    lease: &mut ClientLease,
    sub: &mut Subscription,
    grid_watch: bool,
) -> Result<(), ()> {
    let current = sub.receiver.borrow_and_update().clone();
    if grid_watch
        && sub
            .last
            .as_ref()
            .is_none_or(|last| last.grid_generation != current.grid_generation)
    {
        tokio::time::timeout(Duration::from_secs(3),json_send(socket, shared, lease, &json!({"event":"pane_grid_changed","pane_id":sub.pane,"run_id":sub.run,"generation":current.grid_generation.to_string()}), FRAME_BYTES)).await.map_err(|_| ())??;
    }
    if sub
        .last
        .as_ref()
        .is_some_and(|last| last.sequence == current.sequence)
    {
        sub.last = Some(current);
        return Ok(());
    }
    tokio::time::timeout(
        Duration::from_secs(3),
        display(socket, shared, lease, sub, &current),
    )
    .await
    .map_err(|_| ())??;
    sub.last = Some(current);
    sub.in_flight = true;
    sub.ack_deadline = Instant::now() + Duration::from_secs(3);
    Ok(())
}
async fn changed(subscriptions: &mut [Subscription], cursor: usize) -> (usize, bool) {
    // One transaction per connection bounds the consumer's paint/ACK backlog,
    // regardless of how many panes have produced a newer latest value.
    if subscriptions.iter().any(|sub| sub.in_flight) {
        return std::future::pending().await;
    }
    let length = subscriptions.len();
    for offset in 0..length {
        let index = (cursor + offset) % length;
        if subscriptions[index].last.is_none() {
            return (index, true);
        }
    }
    let mut futures = Vec::new();
    let mut indexes = Vec::new();
    // Poll ready watches starting after the last transmitted pane. select_all
    // otherwise always prefers the first continuously changing receiver.
    let start = cursor.min(length);
    let (before, after) = subscriptions.split_at_mut(start);
    for (index, sub) in after
        .iter_mut()
        .enumerate()
        .map(|(i, s)| (i + start, s))
        .chain(before.iter_mut().enumerate())
    {
        indexes.push(index);
        futures.push(Box::pin(sub.receiver.changed()));
    }
    if futures.is_empty() {
        return std::future::pending().await;
    }
    let (result, index, _) = select_all(futures).await;
    (indexes[index], result.is_ok())
}

#[cfg(target_os = "linux")]
fn desktop_params<T: serde::de::DeserializeOwned>(
    params: Option<serde_json::Value>,
) -> Result<T, Error> {
    serde_json::from_value(params.ok_or(Error::InvalidInput)?).map_err(|_| Error::InvalidInput)
}

fn category(error: Error) -> &'static str {
    match error {
        Error::OutcomeUnknown => "outcome_unknown",
        Error::InvalidInput => "invalid_request",
        Error::Unauthorized => "authentication_required",
        Error::NotFound => "not_found",
        Error::Conflict => "run_changed",
        Error::NameConflict => "agent_name_conflict",
        Error::NameNotFound => "agent_name_not_found",
        Error::Busy => "capacity",
        Error::ObservationLimit => "observation_limit",
        _ => "unavailable",
    }
}
pub(super) async fn run(
    mut socket: WebSocket,
    shared: Arc<Shared>,
    mut lease: ClientLease,
    _preview_origin: Option<super::http::preview_origin::PreviewOrigin>,
    #[cfg(target_os = "linux")] directly_local_preview: bool,
    #[cfg(target_os = "linux")] desktop_local: bool,
) {
    let display_view = match lease
        .grant(&shared.auth)
        .and_then(|grant| shared.displays.attach_view(grant))
    {
        Ok(view) => view,
        Err(_) => return,
    };
    let mut display_updates = match display_view.changed() {
        Ok(changed) => changed,
        Err(_) => return,
    };
    display_updates.borrow_and_update();
    let mut display_frames = Window::new();
    let mut display_acks = Window::new();
    let mut rate = Window::new();
    #[cfg(target_os = "linux")]
    let mut preview_parts = Window::new();
    let mut input_rate = Window::new();
    let mut machines: Option<MachineSubscription> = None;
    let mut questions: Option<QuestionSubscription> = None;
    let mut conversation: Option<ConversationPending> = None;
    let mut usage_analysis: Option<UsageAnalysisPending> = None;
    let mut child_control_pending: Option<ChildControlPending> = None;
    #[cfg(target_os = "linux")]
    let mut agent_keys_pending = None;
    #[cfg(target_os = "linux")]
    let mut agent_start_name_lease = None;
    let mut summary_settings = summary_settings::Screen::default();
    #[cfg(target_os = "linux")]
    let mut agent_display = agent_display::Screen::default();
    let mut resource_screen = resource_monitor::Screen::default();
    let mut web_preferences = web_preferences::Screen::default();
    let mut custom_watch: Option<
        tokio::sync::watch::Receiver<sodashitsu_protocol::custom_commands::Catalog>,
    > = None;
    #[cfg(target_os = "linux")]
    let mut custom_pending: Option<(
        u32,
        tokio::sync::oneshot::Receiver<Result<serde_json::Value, Error>>,
    )> = None;
    #[cfg(target_os = "linux")]
    let mut popup_notices = shared.panes.popup_notices();
    #[cfg(target_os = "linux")]
    let mut graph_links = None;
    #[cfg(target_os = "linux")]
    let mut graph_catalog = None;
    #[cfg(target_os = "linux")]
    let mut graph_observations = None;
    #[cfg(target_os = "linux")]
    let mut graph_runs = graph::runs::Screen::default();
    let mut source_watch: Option<ConversationPending> = None;
    let mut model_catalog: Option<ConversationPending> = None;
    let mut conversation_source = ConversationSources::default();
    #[cfg(target_os = "linux")]
    let mut child_selections = conversation::ChildSelections::default();
    let mut preview: Option<PreviewPending> = None;
    #[cfg(target_os = "linux")]
    let mut preview_controller = PreviewControllerScreen::new(
        &shared,
        &lease,
        directly_local_preview,
        _preview_origin.clone(),
    );
    #[cfg(not(target_os = "linux"))]
    let mut preview_controller = ();
    let mut notification = NotificationScreen::default();
    let mut deferred = VecDeque::new();
    let mut deferred_preview = VecDeque::new();
    let mut history: Option<HistoryPending> = None;
    let mut accounts: Option<HistoryPending> = None;
    let mut usage_insights: Option<HistoryPending> = None;
    let mut account_cost: Option<HistoryPending> = None;
    let mut transfer: Option<TransferPending> = None;
    let mut clipboard_screen = ClipboardScreen::default();
    let mut file_screen = FileScreen::default();
    #[cfg(target_os = "linux")]
    let mut file_chunks = Window::new();
    #[cfg(target_os = "linux")]
    let mut file_controls = Window::new();
    #[cfg(target_os = "linux")]
    let mut clipboard_requests = Window::new();
    #[cfg(target_os = "linux")]
    let mut finished_upload = None;
    #[cfg(target_os = "linux")]
    let mut transfer_reads = Window::new();
    let mut schedules: Option<ScheduleSubscription> = None;
    let mut subscriptions: Vec<Subscription> = Vec::new();
    let mut grid_watches: HashSet<(Uuid, Uuid, Uuid)> = HashSet::new();
    let mut cursor = 0;
    let mut domain = shared.panes.changed();
    domain.borrow_and_update();
    let welcome = json!({"event":"welcome","connection_id":lease.id().to_string()});
    if json_send(&mut socket, &shared, &mut lease, &welcome, FRAME_BYTES)
        .await
        .is_err()
    {
        return;
    }
    let idle_timeout = Duration::from_secs(60);
    #[cfg(all(test, target_os = "linux"))]
    let idle_timeout = shared.agent_summaries.management_idle(idle_timeout);
    let mut idle = Instant::now() + idle_timeout;
    let mut code = 1000;
    #[cfg(target_os = "linux")]
    type GraphReply = graph::Reply;
    #[cfg(not(target_os = "linux"))]
    type GraphReply = ();
    #[cfg(target_os = "linux")]
    type AgentKeysReply = agent_keys::Reply;
    #[cfg(not(target_os = "linux"))]
    type AgentKeysReply = ();
    #[cfg(target_os = "linux")]
    type GraphResultEvent = graph::runs::Event;
    #[cfg(not(target_os = "linux"))]
    type GraphResultEvent = ();
    type SummarySettingsEvent = summary_settings::Event;
    type WebPreferencesEvent = web_preferences::Event;
    enum Event {
        AgentDisplay,
        Resource(Result<super::resource_monitor::Snapshot, Error>),
        WebPreferences(WebPreferencesEvent),
        CustomCommandsChanged(bool),
        CustomCommandDone(
            Result<Result<serde_json::Value, Error>, tokio::sync::oneshot::error::RecvError>,
        ),
        PopupNotice(Result<(Uuid, serde_json::Value), tokio::sync::broadcast::error::RecvError>),
        SummarySettings(SummarySettingsEvent),
        Incoming(Option<Result<Message, axum::Error>>),
        Pane(usize, bool),
        Domain(bool),
        Display(bool),
        Machine(Option<MachinePacket>),
        Questions(bool),
        Conversation(ConversationReply),
        UsageAnalysis(UsageAnalysisReply),
        ChildControl(ChildControlReply),
        AgentKeys(AgentKeysReply),
        NameExpired,
        GraphLinks(GraphReply),
        GraphResult(GraphResultEvent),
        ConversationSource(ConversationSource),
        Preview(PreviewReply),
        PreviewController(PreviewControllerReply),
        Notification(NotificationEvent),
        History(HistoryReply),
        Transfer(TransferReply),
        Clipboard(ClipboardEvent),
        File(FileEvent),
        Schedules(Option<u64>),
        Idle,
        AckTimeout,
    }
    loop {
        if !lease.authorized(&shared.auth) {
            break;
        }
        // poll_readyはguard外。最後の同期start_sendだけをcurrent guard内へ渡す。
        let pending = match display_view.next() {
            Ok(pending) => pending,
            Err(_) => {
                code = 1013;
                break;
            }
        };
        if let Some(token) = pending {
            let ready = tokio::select! {biased;
                _=lease.cancelled()=>Err(()),
                result=tokio::time::timeout(Duration::from_secs(3),poll_fn(|cx|Pin::new(&mut socket).poll_ready(cx)))=>result.map_err(|_|()).and_then(|value|value.map_err(|_|())),
            };
            if ready.is_err() {
                code = 1013;
                break;
            }
            match display_view.deliver(token, |encoded| {
                Pin::new(&mut socket)
                    .start_send(Message::Text(encoded.to_owned().into()))
                    .map_err(|_| Error::Closed)
            }) {
                Ok(true) => {
                    let flushed = tokio::select! {biased;
                        _=lease.cancelled()=>Err(()),
                        result=tokio::time::timeout(Duration::from_secs(3),socket.flush())=>result.map_err(|_|()).and_then(|value|value.map_err(|_|())),
                    };
                    if flushed.is_err() {
                        code = 1013;
                        break;
                    }
                }
                Ok(false) => {}
                Err(_) => {
                    code = 1013;
                    break;
                }
            }
        }
        let display_deadline = match display_view.deadline_in() {
            Ok(deadline) => deadline,
            Err(_) => break,
        };
        let ack_deadline = subscriptions
            .iter()
            .filter(|sub| sub.in_flight)
            .map(|sub| sub.ack_deadline)
            .min()
            .unwrap_or(idle);
        #[cfg(target_os = "linux")]
        let generating_summary = conversation
            .as_ref()
            .is_some_and(ConversationPending::generates_summary)
            || usage_analysis.is_some();
        #[cfg(not(target_os = "linux"))]
        let generating_summary = false;
        let event = tokio::select! {
            biased;
            _=lease.cancelled()=>break,
            _=tokio::time::sleep_until(idle.into()),if !generating_summary=>Event::Idle,
            _=tokio::time::sleep_until(ack_deadline.into()),if subscriptions.iter().any(|sub|sub.in_flight)=>Event::AckTimeout,
            _=async{match display_deadline{Some(wait)=>tokio::time::sleep(wait).await,None=>std::future::pending().await}}=>Event::AckTimeout,
            event=async {tokio::select! {
                incoming=async { match deferred.pop_front() {
                    Some(message) => Some(Ok(message)),
                    None => socket.recv().await,
                }}=>Event::Incoming(incoming),
                (index,changed)=changed(&mut subscriptions,cursor)=>Event::Pane(index,changed),
                value=domain.changed()=>Event::Domain(value.is_ok()),
                _=async {
                    #[cfg(target_os = "linux")]
                    { agent_display.next().await }
                    #[cfg(not(target_os = "linux"))]
                    { std::future::pending::<()>().await }
                }=>Event::AgentDisplay,
                value=resource_screen.next()=>Event::Resource(value),
                value=display_updates.changed()=>Event::Display(value.is_ok()),
                value=summary_settings.next()=>Event::SummarySettings(value),
                value=web_preferences.next()=>Event::WebPreferences(value),
                value=async { match &mut custom_watch { Some(watch) => watch.changed().await.is_ok(), None => std::future::pending().await } }=>Event::CustomCommandsChanged(value),
                value=async {
                    #[cfg(target_os = "linux")]
                    { match &mut custom_pending { Some((_, receiver)) => receiver.await, None => std::future::pending().await } }
                    #[cfg(not(target_os = "linux"))]
                    { std::future::pending().await }
                }=>Event::CustomCommandDone(value),
                value=async {
                    #[cfg(target_os = "linux")]
                    { popup_notices.recv().await }
                    #[cfg(not(target_os = "linux"))]
                    { std::future::pending().await }
                }=>Event::PopupNotice(value),
                value=next_machine(&mut machines)=>Event::Machine(value),
                value=next_question(&mut questions)=>Event::Questions(value),
                value=next_conversation(&mut conversation)=>Event::Conversation(value),
                value=next_usage_analysis(&mut usage_analysis)=>Event::UsageAnalysis(value),
                value=next_child_control(&mut child_control_pending)=>Event::ChildControl(value),
                value=next_conversation(&mut source_watch)=>Event::Conversation(value),
                value=next_conversation(&mut model_catalog)=>Event::Conversation(value),
                _=async {
                    #[cfg(target_os = "linux")]
                    { agent_keys::expire_name(&mut agent_start_name_lease).await }
                    #[cfg(not(target_os = "linux"))]
                    { std::future::pending::<()>().await }
                }=>Event::NameExpired,
                value=async {
                    #[cfg(target_os = "linux")]
                    { agent_keys::next(&mut agent_keys_pending).await }
                    #[cfg(not(target_os = "linux"))]
                    { std::future::pending().await }
                }=>Event::AgentKeys(value),
                value=async {
                    #[cfg(target_os = "linux")]
                    { graph::next(&mut graph_links).await }
                    #[cfg(not(target_os = "linux"))]
                    { std::future::pending().await }
                }=>Event::GraphLinks(value),
                value=async {
                    #[cfg(target_os = "linux")]
                    { graph::next(&mut graph_catalog).await }
                    #[cfg(not(target_os = "linux"))]
                    { std::future::pending().await }
                }=>Event::GraphLinks(value),
                value=async {
                    #[cfg(target_os = "linux")]
                    { graph::next(&mut graph_observations).await }
                    #[cfg(not(target_os = "linux"))]
                    { std::future::pending().await }
                }=>Event::GraphLinks(value),
                value=async {
                    #[cfg(target_os = "linux")]
                    { graph_runs.next().await }
                    #[cfg(not(target_os = "linux"))]
                    { std::future::pending().await }
                }=>Event::GraphResult(value),
                id=changed_conversation_source(&mut conversation_source)=>Event::ConversationSource(id),
                value=async { match deferred_preview.pop_front() {
                    Some(reply) => reply,
                    None => next_preview(&mut preview).await,
                }}=>Event::Preview(value),
                reply=next_preview_controller(&mut preview_controller)=>Event::PreviewController(reply),
                value=next_notification(&mut notification)=>Event::Notification(value),
                value=next_history(&mut history)=>Event::History(value),
                value=next_history(&mut accounts)=>Event::History(value),
                value=next_history(&mut usage_insights)=>Event::History(value),
                value=next_history(&mut account_cost)=>Event::History(value),
                value=next_transfer(&mut transfer)=>Event::Transfer(value),
                value=next_clipboard(&mut clipboard_screen)=>Event::Clipboard(value),
                value=next_file(&mut file_screen)=>Event::File(value),
                revision=next_schedule(&mut schedules)=>Event::Schedules(revision),
            }}=>event,
        };
        match event {
            Event::Resource(value) => {
                if resource_screen
                    .deliver(value, &mut socket, &shared, &mut lease)
                    .await
                    .is_err()
                {
                    break;
                }
            }
            Event::AgentDisplay => {
                #[cfg(target_os = "linux")]
                if agent_display
                    .deliver(&mut socket, &shared, &mut lease)
                    .await
                    .is_err()
                {
                    break;
                }
            }
            Event::WebPreferences(value) => {
                if web_preferences
                    .deliver(value, &mut socket, &shared, &mut lease)
                    .await
                    .is_err()
                {
                    break;
                }
            }
            Event::SummarySettings(value) => {
                if summary_settings
                    .deliver(value, &mut socket, &shared, &mut lease)
                    .await
                    .is_err()
                {
                    break;
                }
            }
            Event::AckTimeout => {
                code = 1013;
                break;
            }
            Event::Idle | Event::Incoming(None) | Event::Incoming(Some(Err(_))) => break,
            Event::Domain(false) | Event::Display(false) => break,
            Event::Display(true) => {
                display_updates.borrow_and_update();
            }
            Event::Schedules(Some(revision)) => {
                if json_send(
                    &mut socket,
                    &shared,
                    &mut lease,
                    &json!({"event":"schedules_changed","revision":revision}),
                    FRAME_BYTES,
                )
                .await
                .is_err()
                {
                    break;
                }
            }
            Event::Schedules(None) => schedules = None,
            Event::NameExpired => {}
            Event::AgentKeys(_reply) => {
                #[cfg(target_os = "linux")]
                if agent_keys::deliver(_reply, &mut socket, &shared, &mut lease)
                    .await
                    .is_err()
                {
                    break;
                }
            }
            Event::GraphLinks(_reply) => {
                #[cfg(target_os = "linux")]
                if graph::deliver(_reply, &mut socket, &shared, &mut lease)
                    .await
                    .is_err()
                {
                    break;
                }
            }
            Event::GraphResult(_event) => {
                #[cfg(target_os = "linux")]
                if graph_runs
                    .deliver(_event, &mut socket, &shared, &mut lease)
                    .await
                    .is_err()
                {
                    break;
                }
            }
            Event::ChildControl(_reply) => {
                #[cfg(target_os = "linux")]
                if child_control::deliver(_reply, &mut socket, &shared, &mut lease)
                    .await
                    .is_err()
                {
                    return;
                }
            }
            Event::UsageAnalysis(_reply) => {
                #[cfg(target_os = "linux")]
                if usage_analysis::deliver(_reply, &mut socket, &shared, &mut lease)
                    .await
                    .is_err()
                {
                    shared.work_transfer.owner_left(lease.id());
                    return;
                }
                if generating_summary && idle <= Instant::now() {
                    idle = Instant::now() + idle_timeout;
                }
            }
            Event::Conversation(_reply) => {
                #[cfg(target_os = "linux")]
                if conversation::deliver(
                    _reply,
                    &mut socket,
                    &shared,
                    &mut lease,
                    &mut conversation_source,
                    &mut child_selections,
                )
                .await
                .is_err()
                {
                    // Drop protected output without flushing another frame.
                    shared.work_transfer.owner_left(lease.id());
                    return;
                }
                if generating_summary && idle <= Instant::now() {
                    idle = Instant::now() + idle_timeout;
                }
            }
            Event::ConversationSource(_source) => {
                #[cfg(target_os = "linux")]
                if conversation::send_source_changed(_source, &mut socket, &shared, &mut lease)
                    .await
                    .is_err()
                {
                    shared.work_transfer.owner_left(lease.id());
                    return;
                }
            }
            Event::Preview(_reply) => {
                #[cfg(target_os = "linux")]
                if preview::deliver(_reply, &mut socket, &shared, &mut lease)
                    .await
                    .is_err()
                {
                    // A Close write could flush a candidate reply whose grant has ended.
                    shared.work_transfer.owner_left(lease.id());
                    return;
                }
            }
            Event::PreviewController(_reply) => {
                #[cfg(target_os = "linux")]
                if preview::controller_screen::deliver(
                    _reply.0,
                    _reply.1,
                    &mut socket,
                    &shared,
                    &mut lease,
                    preview::controller_screen::ReadWhileWriting {
                        screen: &mut preview_controller,
                        rate: &mut rate,
                        deferred: &mut deferred,
                        preview: &mut preview,
                        preview_replies: &mut deferred_preview,
                        origin: _preview_origin.as_ref(),
                        unwatch_pending: false,
                    },
                )
                .await
                .is_err()
                {
                    shared.work_transfer.owner_left(lease.id());
                    return;
                }
            }
            Event::CustomCommandsChanged(_changed) =>
            {
                #[cfg(target_os = "linux")]
                if !_changed {
                    custom_watch = None;
                } else if let Some(watch) = &mut custom_watch {
                    let catalog = watch.borrow_and_update().clone();
                    if json_send(
                        &mut socket,
                        &shared,
                        &mut lease,
                        &json!({"event":"custom_commands_changed","catalog":catalog}),
                        STATE_BYTES,
                    )
                    .await
                    .is_err()
                    {
                        break;
                    }
                }
            }
            Event::CustomCommandDone(_value) => {
                #[cfg(target_os = "linux")]
                {
                    let value = _value;
                    let Some((id, _)) = custom_pending.take() else {
                        break;
                    };
                    let reply = match value.unwrap_or(Err(Error::OutcomeUnknown)) {
                        Ok(value) => json!({"id":id,"result":value}),
                        Err(error) => {
                            json!({"id":id,"error":{"code":if error == Error::SpawnFailed { "spawn_failed" } else { category(error) }}})
                        }
                    };
                    if json_send(&mut socket, &shared, &mut lease, &reply, STATE_BYTES)
                        .await
                        .is_err()
                    {
                        break;
                    }
                }
            }
            Event::PopupNotice(_value) =>
            {
                #[cfg(target_os = "linux")]
                match _value {
                    Ok((connection, notice)) if connection == lease.id() => {
                        if json_send(&mut socket, &shared, &mut lease, &notice, STATE_BYTES)
                            .await
                            .is_err()
                        {
                            break;
                        }
                    }
                    Ok(_) => {}
                    Err(_) => {
                        code = 1013;
                        break;
                    }
                }
            }
            Event::Notification(_event) => {
                #[cfg(target_os = "linux")]
                if notification
                    .deliver(_event, &mut socket, &shared, &mut lease)
                    .await
                    .is_err()
                {
                    shared.work_transfer.owner_left(lease.id());
                    return;
                }
            }
            Event::History(_reply) => {
                #[cfg(target_os = "linux")]
                if history::deliver(_reply, &mut socket, &shared, &mut lease)
                    .await
                    .is_err()
                {
                    break;
                }
            }
            Event::Transfer(_reply) => {
                #[cfg(target_os = "linux")]
                if transfer::deliver(
                    _reply,
                    &mut socket,
                    &shared,
                    &mut lease,
                    &mut finished_upload,
                )
                .await
                .is_err()
                {
                    // Close can flush a protected frame queued before revocation.
                    // Drop the transport without another write in this path.
                    shared.work_transfer.owner_left(lease.id());
                    return;
                }
            }
            Event::File(_event) => {
                #[cfg(target_os = "linux")]
                if file_screen
                    .deliver(_event, &mut socket, &shared, &mut lease)
                    .await
                    .is_err()
                {
                    shared.work_transfer.owner_left(lease.id());
                    return;
                }
            }
            Event::Clipboard(_event) => {
                #[cfg(target_os = "linux")]
                if clipboard_screen
                    .deliver(_event, &mut socket, &shared, &mut lease)
                    .await
                    .is_err()
                {
                    shared.work_transfer.owner_left(lease.id());
                    return;
                }
            }
            Event::Questions(_changed) =>
            {
                #[cfg(target_os = "linux")]
                if _changed {
                    if json_send(
                        &mut socket,
                        &shared,
                        &mut lease,
                        &json!({"event":"questions_changed"}),
                        FRAME_BYTES,
                    )
                    .await
                    .is_err()
                    {
                        break;
                    }
                } else {
                    questions = None;
                }
            }
            Event::Machine(_packet) =>
            {
                #[cfg(target_os = "linux")]
                match _packet {
                    Some(packet) => {
                        if let Some(subscription) = &machines
                            && send_machine(&mut socket, &shared, &mut lease, subscription, packet)
                                .await
                                .is_err()
                        {
                            code = 1013;
                            break;
                        }
                    }
                    None => machines = None,
                }
            }
            Event::Domain(true) => {
                let document = domain.borrow_and_update().clone();
                if json_send(
                    &mut socket,
                    &shared,
                    &mut lease,
                    &json!({"event":"state_changed","state":document.as_ref()}),
                    STATE_BYTES,
                )
                .await
                .is_err()
                {
                    break;
                }
            }
            Event::Pane(index, false) => {
                if subscriptions[index]
                    .last
                    .as_ref()
                    .is_none_or(|last| last.exit.is_none())
                {
                    code = 1013;
                    break;
                }
                let removed = subscriptions.remove(index);
                grid_watches.retain(|(pane, run, _)| *pane != removed.pane || *run != removed.run);
                shared
                    .clients
                    .themes
                    .unsubscribe(lease.id(), Some(removed.pane));
            }
            Event::Pane(index, true) => {
                let watched = grid_watches.iter().any(|(pane, run, _)| {
                    *pane == subscriptions[index].pane && *run == subscriptions[index].run
                });
                if transmit(
                    &mut socket,
                    &shared,
                    &mut lease,
                    &mut subscriptions[index],
                    watched,
                )
                .await
                .is_err()
                {
                    code = 1013;
                    break;
                }
                cursor = (index + 1) % subscriptions.len();
            }
            Event::Incoming(Some(Ok(message))) => {
                idle = Instant::now() + idle_timeout;
                let (request, incoming_bytes) = match message {
                    Message::Ping(data) => {
                        if send(&mut socket, &shared, &mut lease, Message::Pong(data))
                            .await
                            .is_err()
                        {
                            break;
                        }
                        continue;
                    }
                    Message::Pong(_) => continue,
                    Message::Close(_) => {
                        #[cfg(target_os = "linux")]
                        drop(agent_keys_pending.take());
                        #[cfg(target_os = "linux")]
                        lease.close_preview_lease();
                        #[cfg(target_os = "linux")]
                        preview_controller.clear();
                        drop(questions.take());
                        drop(conversation.take());
                        drop(preview.take());
                        #[cfg(target_os = "linux")]
                        notification.clear();
                        drop(history.take());
                        drop(accounts.take());
                        drop(usage_insights.take());
                        drop(account_cost.take());
                        drop(transfer.take());
                        #[cfg(target_os = "linux")]
                        drop(clipboard_screen);
                        #[cfg(target_os = "linux")]
                        drop(file_screen);
                        #[cfg(target_os = "linux")]
                        shared.work_transfer.owner_left(lease.id());
                        #[cfg(all(test, target_os = "linux"))]
                        shared.questions.before_screen_close().await;
                        // Tungstenite queued the peer's close reply; flush it instead of sending a second close.
                        let _ = tokio::time::timeout(Duration::from_secs(1), socket.flush()).await;
                        return;
                    }
                    Message::Text(text) => {
                        match parse_request(&text, client_message_bytes(&shared)) {
                            Some(request) => (request, text.len()),
                            None => {
                                code = 1008;
                                break;
                            }
                        }
                    }
                    _ => break,
                };
                let maximum = match request.method {
                    #[cfg(target_os = "linux")]
                    Method::DroppedFileChunk => {
                        sodashitsu_protocol::dropped_file::remote::CHUNK_REQUEST_BYTES
                    }
                    #[cfg(target_os = "linux")]
                    Method::DroppedFileBegin
                    | Method::DroppedFileCommit
                    | Method::DroppedFileCancel => {
                        sodashitsu_protocol::dropped_file::remote::CONTROL_REQUEST_BYTES
                    }
                    #[cfg(target_os = "linux")]
                    Method::ClipboardImageChunk => {
                        sodashitsu_protocol::clipboard_image::remote::CHUNK_REQUEST_BYTES
                    }
                    Method::PaneInput => ORDINARY_INPUT_BYTES,
                    #[cfg(target_os = "linux")]
                    Method::AgentIntegrationsStatus
                    | Method::AgentHookChange
                    | Method::AgentStatuslineInstall
                    | Method::AgentStatuslineUninstall => {
                        sodashitsu_protocol::agent_integrations::REQUEST_BYTES
                    }
                    Method::AgentSendKeys => sodashitsu_protocol::agent_keys::REQUEST_BYTES,
                    Method::AgentPrompt => sodashitsu_protocol::agent_prompt::REQUEST_BYTES,
                    Method::AgentPromptChecked => {
                        sodashitsu_protocol::agent_prompt::CHECKED_REQUEST_BYTES
                    }
                    Method::AgentStart => sodashitsu_protocol::agent_start::REQUEST_BYTES,
                    Method::AgentNameSet
                    | Method::AgentNameResolve
                    | Method::AgentStartNameStatus => {
                        sodashitsu_protocol::agent_names::REQUEST_BYTES
                    }
                    #[cfg(target_os = "linux")]
                    Method::DesktopConversationGet
                    | Method::DesktopConversationChange
                    | Method::DesktopConversationReceipt => {
                        sodashitsu_protocol::desktop_conversation::REQUEST_BYTES
                    }
                    Method::DisplaySubscribe => 8192,
                    #[cfg(target_os = "linux")]
                    Method::QuestionRespond => questions::RESPOND_BYTES,
                    #[cfg(target_os = "linux")]
                    Method::GraphLinksUpdate => graph::LINK_UPDATE_BYTES,
                    #[cfg(target_os = "linux")]
                    Method::GraphPaneOptions
                    | Method::GraphPaneAdd
                    | Method::GraphPaneReceipt
                    | Method::GraphPaneContinue => sodashitsu_protocol::graph_pane::MAX_BYTES,
                    #[cfg(target_os = "linux")]
                    Method::GraphArrangementMove => graph::ARRANGEMENT_MOVE_BYTES,
                    Method::AgentSessions => 2048,
                    Method::AgentUsageAccountCost => {
                        sodashitsu_protocol::agent_usage_account_cost::REQUEST_BYTES
                    }
                    Method::AgentUsageInsights => {
                        sodashitsu_protocol::agent_usage_insights::REQUEST_BYTES
                    }
                    Method::AgentUsageAccounts => {
                        sodashitsu_protocol::agent_usage_accounts::REQUEST_BYTES
                    }
                    #[cfg(target_os = "linux")]
                    Method::ChildControl => sodashitsu_protocol::child_control::CONTROL_BYTES,
                    #[cfg(target_os = "linux")]
                    Method::ChildSend => sodashitsu_protocol::child_control::SEND_BYTES,
                    #[cfg(target_os = "linux")]
                    Method::AgentUsage | Method::CodexSubagents | Method::ChildHistory => {
                        super::agent_usage::REQUEST_BYTES
                    }
                    Method::WebPreferencesPatch => 256 * 1024,
                    Method::WebPreferencesGet => 2048,
                    #[cfg(target_os = "linux")]
                    Method::AgentUsageAnalysisGenerate => 4096,
                    Method::AgentSummarySettingsGet
                    | Method::AgentSummarySettingsSet
                    | Method::AgentSummaryModelOptions => 2048,
                    #[cfg(target_os = "linux")]
                    Method::AgentSummary
                    | Method::AgentSummaryCached
                    | Method::NotificationSummary => 2048,
                    #[cfg(target_os = "linux")]
                    Method::NotificationReplyStatus => 2048,
                    #[cfg(target_os = "linux")]
                    Method::NotificationReply => 48 * 1024,
                    #[cfg(target_os = "linux")]
                    Method::AgentDisplayWatch => {
                        sodashitsu_protocol::agent_display::WATCH_REQUEST_BYTES
                    }
                    #[cfg(target_os = "linux")]
                    Method::AgentSessionNoteSave => {
                        sodashitsu_protocol::session_tools::SAVE_REQUEST_BYTES
                    }
                    #[cfg(target_os = "linux")]
                    Method::AgentSessionToolsWatch
                    | Method::AgentSessionNotes
                    | Method::AgentSessionTodos
                    | Method::AgentSessionNoteDelete
                    | Method::AgentConversationSourceWatch
                    | Method::AgentConversationSourceUnwatch
                    | Method::AgentSummaryCancel
                    | Method::AgentUsageAnalysisCancel
                    | Method::AgentSummaryModels => 1024,
                    #[cfg(target_os = "linux")]
                    Method::WorkExportStart | Method::WorkExportRead | Method::WorkImportFinish => {
                        transfer::REQUEST_BYTES
                    }
                    #[cfg(target_os = "linux")]
                    Method::WorkImportStart | Method::WorkImportInstall => {
                        sodashitsu_protocol::agent_transfer::IMPORT_START_REQUEST_BYTES
                    }
                    #[cfg(target_os = "linux")]
                    Method::WorkImportChunk => {
                        sodashitsu_protocol::agent_transfer::IMPORT_CHUNK_REQUEST_BYTES
                    }
                    #[cfg(target_os = "linux")]
                    Method::PreviewHttpBegin | Method::PreviewHttpWrite => {
                        sodashitsu_protocol::web_preview::http::LARGE_REQUEST_BYTES
                    }
                    #[cfg(target_os = "linux")]
                    Method::PreviewWsBegin => {
                        sodashitsu_protocol::web_preview::app_socket::BEGIN_REQUEST_BYTES
                    }
                    #[cfg(target_os = "linux")]
                    Method::PreviewWsWrite => {
                        sodashitsu_protocol::web_preview::app_socket::WRITE_REQUEST_BYTES
                    }
                    _ => 1024,
                };
                #[cfg(target_os = "linux")]
                if let Some(actor) = &shared.actor
                    && ((request.method.notification().is_some()
                        && actor.role() != sodashitsu_machines::control::Role::TerminalClient)
                        || matches!(
                            request.method,
                            Method::DisplaySubscribe
                                | Method::DisplayFrame
                                | Method::DisplayAck
                                | Method::MachinesSubscribe
                                | Method::MachinesUnsubscribe
                                | Method::SchedulesSubscribe
                                | Method::SchedulesUnsubscribe
                        ))
                {
                    code = 1008;
                    break;
                }
                if incoming_bytes > maximum {
                    code = 1008;
                    break;
                }
                if matches!(request.method, Method::DisplayAck) {
                    if request.id != 0 || !display_acks.take(240) {
                        code = 1008;
                        break;
                    }
                    match request
                        .params
                        .as_ref()
                        .ok_or(Error::InvalidInput)
                        .and_then(|params| display_view.acknowledge(params))
                    {
                        Ok(_) => continue,
                        Err(_) => {
                            code = 1008;
                            break;
                        }
                    }
                }
                if matches!(request.method, Method::PaneAck) {
                    if request.id != 0 {
                        code = 1008;
                        break;
                    }
                    let ack = request
                        .params
                        .and_then(|params| serde_json::from_value::<Ack>(params).ok());
                    let accepted = ack.and_then(|ack| {
                        subscriptions
                            .iter_mut()
                            .find(|sub| sub.pane == ack.pane_id && sub.run == ack.run_id)
                            .filter(|sub| {
                                sub.in_flight
                                    && sub.last.as_ref().is_some_and(|last| {
                                        last.sequence.to_string() == ack.sequence
                                    })
                            })
                    });
                    if let Some(sub) = accepted {
                        sub.in_flight = false;
                        continue;
                    } else {
                        code = 1008;
                        break;
                    }
                }
                #[cfg(target_os = "linux")]
                if matches!(
                    request.method,
                    Method::DroppedFileBegin
                        | Method::DroppedFileChunk
                        | Method::DroppedFileCommit
                        | Method::DroppedFileCancel
                ) {
                    let allowed = if matches!(request.method, Method::DroppedFileChunk) {
                        file_chunks.take(128)
                    } else {
                        file_controls.take(64)
                    };
                    if request.id == 0 || !allowed {
                        code = 1008;
                        break;
                    }
                    if file_screen
                        .request(request, &mut socket, &shared, &mut lease)
                        .await
                        .is_err()
                    {
                        break;
                    }
                    continue;
                }
                #[cfg(target_os = "linux")]
                if matches!(
                    request.method,
                    Method::ClipboardImageBegin
                        | Method::ClipboardImageChunk
                        | Method::ClipboardImageCommit
                        | Method::ClipboardImageCancel
                ) {
                    if request.id == 0 || !clipboard_requests.take(128) {
                        code = 1008;
                        break;
                    }
                    if clipboard_screen
                        .request(request, &mut socket, &shared, &mut lease)
                        .await
                        .is_err()
                    {
                        break;
                    }
                    continue;
                }
                #[cfg(target_os = "linux")]
                if matches!(
                    request.method,
                    Method::WorkExportStart
                        | Method::WorkExportRead
                        | Method::WorkImportStart
                        | Method::WorkImportChunk
                        | Method::WorkImportFinish
                        | Method::WorkImportInstall
                ) {
                    let admitted = if matches!(
                        request.method,
                        Method::WorkExportRead | Method::WorkImportChunk
                    ) {
                        transfer_reads.take(TRANSFER_PARTS_PER_SECOND)
                    } else {
                        rate.take(MANAGEMENT_REQUESTS_PER_SECOND)
                    };
                    let result = if admitted {
                        transfer::start(
                            request,
                            &transfer,
                            &shared,
                            &lease,
                            finished_upload.as_ref(),
                        )
                    } else {
                        Err((request.id, super::agents::Failure::Busy.into()))
                    };
                    match result {
                        Ok(pending) => transfer = Some(pending),
                        Err((id, error)) => {
                            if transfer::reject(id, error, &mut socket, &shared, &mut lease)
                                .await
                                .is_err()
                            {
                                break;
                            }
                        }
                    }
                    continue;
                }
                #[cfg(target_os = "linux")]
                let preview_part = request.method.preview_stream_part();
                #[cfg(target_os = "linux")]
                if preview_part
                    && !preview_parts.take(sodashitsu_protocol::web_preview::http::PARTS_PER_SECOND)
                {
                    if preview::reject(
                        request.id,
                        super::agents::Failure::Busy,
                        &mut socket,
                        &shared,
                        &mut lease,
                    )
                    .await
                    .is_err()
                    {
                        break;
                    }
                    continue;
                }
                let within_rate = match request.method {
                    Method::PaneInput => input_rate.take(240),
                    Method::DisplayFrame => display_frames.take(256),
                    #[cfg(target_os = "linux")]
                    _ if preview_part => true,
                    _ => rate.take(MANAGEMENT_REQUESTS_PER_SECOND),
                };
                if !within_rate {
                    code = 1008;
                    break;
                }
                #[cfg(target_os = "linux")]
                if matches!(
                    request.method,
                    Method::GraphHistoryWatch
                        | Method::GraphHistoryUnwatch
                        | Method::GraphLimitWatch
                        | Method::GraphLimitUnwatch
                        | Method::GraphSettingsWatch
                        | Method::GraphSettingsUnwatch
                ) {
                    if request.id == 0 {
                        code = 1008;
                        break;
                    }
                    if graph_runs
                        .request(request, &mut socket, &shared, &mut lease)
                        .await
                        .is_err()
                    {
                        break;
                    }
                    continue;
                }
                #[cfg(target_os = "linux")]
                if matches!(request.method, Method::GraphRemoteCatalogGet) {
                    if request.id == 0 {
                        code = 1008;
                        break;
                    }
                    let observation = request
                        .params
                        .as_ref()
                        .and_then(serde_json::Value::as_object)
                        .and_then(|object| object.get("observations_only"))
                        == Some(&serde_json::Value::Bool(true));
                    let slot = if observation {
                        &mut graph_observations
                    } else {
                        &mut graph_catalog
                    };
                    match graph::start(request, slot.is_some(), &shared, &lease) {
                        Ok(pending) => *slot = Some(pending),
                        Err((id, error)) => {
                            if graph::reject(id, error, &mut socket, &shared, &mut lease)
                                .await
                                .is_err()
                            {
                                break;
                            }
                        }
                    }
                    continue;
                }
                #[cfg(target_os = "linux")]
                if matches!(
                    request.method,
                    Method::AgentIntegrationsStatus
                        | Method::AgentHookChange
                        | Method::AgentStatuslineInstall
                        | Method::AgentStatuslineUninstall
                        | Method::GraphLinksGet
                        | Method::GraphPaneOptions
                        | Method::GraphPaneAdd
                        | Method::GraphPaneReceipt
                        | Method::GraphPaneContinue
                        | Method::GraphScreenRead
                        | Method::GraphForkOriginsGet
                        | Method::GraphLayoutGet
                        | Method::GraphArrangementGet
                        | Method::GraphArrangementMove
                        | Method::GraphLinksUpdate
                        | Method::GraphHistory
                ) {
                    if request.id == 0 {
                        code = 1008;
                        break;
                    }
                    match graph::start(request, graph_links.is_some(), &shared, &lease) {
                        Ok(pending) => graph_links = Some(pending),
                        Err((id, error)) => {
                            if graph::reject(id, error, &mut socket, &shared, &mut lease)
                                .await
                                .is_err()
                            {
                                break;
                            }
                        }
                    }
                    continue;
                }
                #[cfg(target_os = "linux")]
                if matches!(request.method, Method::GraphRead) {
                    if request.id == 0 {
                        code = 1008;
                        break;
                    }
                    if graph::respond_projection(request, &mut socket, &shared, &mut lease)
                        .await
                        .is_err()
                    {
                        shared.work_transfer.owner_left(lease.id());
                        return;
                    }
                    continue;
                }
                #[cfg(target_os = "linux")]
                if let Some(method) = request.method.preview_controller() {
                    let id = request.id;
                    if let Err(error) = preview_controller.request(request, method, &shared, &lease)
                        && preview::controller_screen::send_state(
                            id,
                            Err(error),
                            &mut socket,
                            &shared,
                            &mut lease,
                        )
                        .await
                        .is_err()
                    {
                        shared.work_transfer.owner_left(lease.id());
                        return;
                    }
                    continue;
                }
                if matches!(
                    request.method,
                    Method::WebPreferencesGet | Method::WebPreferencesPatch
                ) {
                    if web_preferences
                        .request(request, &mut socket, &shared, &mut lease)
                        .await
                        .is_err()
                    {
                        break;
                    }
                    continue;
                }
                if matches!(
                    request.method,
                    Method::SystemResources | Method::ResourceMonitor
                ) {
                    if resource_screen
                        .request(request, &mut socket, &shared, &mut lease)
                        .await
                        .is_err()
                    {
                        break;
                    }
                    continue;
                }
                #[cfg(target_os = "linux")]
                if matches!(
                    request.method,
                    Method::AgentDisplayWatch | Method::AgentDisplaySeen
                ) {
                    if agent_display
                        .request(request, &mut socket, &shared, &mut lease)
                        .await
                        .is_err()
                    {
                        break;
                    }
                    continue;
                }
                if matches!(
                    request.method,
                    Method::AgentSummarySettingsGet
                        | Method::AgentSummarySettingsSet
                        | Method::AgentSummaryModelOptions
                ) {
                    if summary_settings
                        .request(request, &mut socket, &shared, &mut lease)
                        .await
                        .is_err()
                    {
                        break;
                    }
                    continue;
                }
                #[cfg(target_os = "linux")]
                if matches!(
                    request.method,
                    Method::DesktopConversationGet
                        | Method::DesktopConversationChange
                        | Method::DesktopConversationReceipt
                ) {
                    use super::desktop_conversation as desktop;
                    let result = match request.method {
                        Method::DesktopConversationGet => match desktop_params(request.params) {
                            Ok(params) => desktop::get(&shared, &lease, desktop_local, params)
                                .await
                                .map(|reply| json!(reply)),
                            Err(error) => Err(error),
                        },
                        Method::DesktopConversationChange => desktop_params(request.params)
                            .and_then(|params| {
                                desktop::change(&shared, &lease, desktop_local, params)
                            })
                            .map(|reply| json!(reply)),
                        _ => desktop_params(request.params)
                            .and_then(|params| {
                                desktop::receipt(&shared, &lease, desktop_local, params)
                            })
                            .map(|reply| json!(reply)),
                    };
                    let response = match result {
                        Ok(result) => json!({"id":request.id,"result":result}),
                        Err(error) => json!({"id":request.id,"error":{"code":category(error)}}),
                    };
                    if json_send(
                        &mut socket,
                        &shared,
                        &mut lease,
                        &response,
                        sodashitsu_protocol::desktop_conversation::RESPONSE_BYTES,
                    )
                    .await
                    .is_err()
                    {
                        break;
                    }
                    continue;
                }
                #[cfg(target_os = "linux")]
                if matches!(
                    request.method,
                    Method::AgentSendKeys
                        | Method::AgentPrompt
                        | Method::AgentPromptChecked
                        | Method::AgentStart
                        | Method::AgentNameSet
                        | Method::AgentNameResolve
                        | Method::AgentStartNameStatus
                ) {
                    let id = request.id;
                    let started = if agent_keys_pending.is_some() {
                        Err(Error::Busy)
                    } else {
                        agent_keys::start(request, &shared, &lease, &mut agent_start_name_lease)
                    };
                    match started {
                        Ok(job) => agent_keys_pending = Some(job),
                        Err(error) => {
                            if agent_keys::reject(id, error, &mut socket, &shared, &mut lease)
                                .await
                                .is_err()
                            {
                                break;
                            }
                        }
                    }
                    continue;
                }
                #[cfg(target_os = "linux")]
                if matches!(request.method, Method::ChildControl | Method::ChildSend) {
                    let is_send = matches!(request.method, Method::ChildSend);
                    match child_control::start(
                        request,
                        is_send,
                        &child_control_pending,
                        &shared,
                        &lease,
                    ) {
                        Ok(pending) => child_control_pending = Some(pending),
                        Err((id, error)) => {
                            if conversation::reject(id, error, &mut socket, &shared, &mut lease)
                                .await
                                .is_err()
                            {
                                break;
                            }
                        }
                    }
                    continue;
                }
                #[cfg(target_os = "linux")]
                if matches!(
                    request.method,
                    Method::ChildHistoryTranscriptOpen
                        | Method::ChildHistoryUsageOpen
                        | Method::ChildTranscriptOpen
                        | Method::ChildTranscriptRead
                        | Method::ChildUsageOpen
                        | Method::ChildUsageRead
                ) {
                    match conversation::start_child(
                        request,
                        &conversation,
                        &mut child_selections,
                        &shared,
                        &lease,
                    ) {
                        Ok(pending) => conversation = Some(pending),
                        Err((id, error)) => {
                            if conversation::reject(id, error, &mut socket, &shared, &mut lease)
                                .await
                                .is_err()
                            {
                                break;
                            }
                        }
                    }
                    continue;
                }
                #[cfg(target_os = "linux")]
                if matches!(request.method, Method::ChildTranscriptClose) {
                    if conversation::close_child(
                        request,
                        &mut conversation,
                        &mut child_selections,
                        &mut socket,
                        &shared,
                        &mut lease,
                    )
                    .await
                    .is_err()
                    {
                        break;
                    }
                    continue;
                }
                #[cfg(target_os = "linux")]
                if matches!(
                    request.method,
                    Method::AgentUsageAnalysisGenerate | Method::AgentUsageAnalysisCancel
                ) {
                    if usage_analysis::dispatch(
                        request,
                        &mut usage_analysis,
                        &mut socket,
                        &shared,
                        &mut lease,
                    )
                    .await
                    .is_err()
                    {
                        break;
                    }
                    continue;
                }
                #[cfg(target_os = "linux")]
                if matches!(
                    request.method,
                    Method::AgentConversation
                        | Method::AgentSessionToolsWatch
                        | Method::AgentSessionNotes
                        | Method::AgentSessionTodos
                        | Method::AgentSessionNoteSave
                        | Method::AgentSessionNoteDelete
                        | Method::AgentConversationSourceWatch
                        | Method::AgentUsage
                        | Method::CodexSubagents
                        | Method::ChildHistory
                        | Method::AgentSummary
                        | Method::AgentSummaryCached
                        | Method::AgentSummaryModels
                ) {
                    let slot = match request.method {
                        Method::AgentConversationSourceWatch | Method::AgentSessionToolsWatch => {
                            &mut source_watch
                        }
                        Method::AgentSummaryModels => &mut model_catalog,
                        _ => &mut conversation,
                    };
                    match conversation::start(request, slot, &shared, &lease, &conversation_source)
                    {
                        Ok(pending) => *slot = Some(pending),
                        Err((id, error)) => {
                            if conversation::reject(id, error, &mut socket, &shared, &mut lease)
                                .await
                                .is_err()
                            {
                                break;
                            }
                        }
                    }
                    continue;
                }
                #[cfg(target_os = "linux")]
                if matches!(
                    request.method,
                    Method::AgentConversationSourceUnwatch | Method::AgentSummaryCancel
                ) {
                    let slot = if matches!(request.method, Method::AgentConversationSourceUnwatch) {
                        &mut source_watch
                    } else {
                        &mut conversation
                    };
                    if conversation::withdraw(
                        request,
                        slot,
                        &mut conversation_source,
                        &mut socket,
                        &shared,
                        &mut lease,
                    )
                    .await
                    .is_err()
                    {
                        break;
                    }
                    continue;
                }
                #[cfg(target_os = "linux")]
                if let Some(method) = request.method.preview() {
                    let started = if method
                        .request_bytes()
                        .is_some_and(|maximum| incoming_bytes > maximum)
                    {
                        Err((request.id, super::agents::Failure::Invalid))
                    } else {
                        preview::start(
                            request,
                            method,
                            &preview,
                            &shared,
                            &lease,
                            _preview_origin.as_ref(),
                        )
                    };
                    match started {
                        Ok(pending) => preview = Some(pending),
                        Err((id, error)) => {
                            if preview::reject(id, error, &mut socket, &shared, &mut lease)
                                .await
                                .is_err()
                            {
                                break;
                            }
                        }
                    }
                    continue;
                }
                #[cfg(target_os = "linux")]
                if let Some(method) = request.method.notification() {
                    if let Some(event) = notification.request(request, method, &shared, &lease)
                        && notification
                            .deliver(event, &mut socket, &shared, &mut lease)
                            .await
                            .is_err()
                    {
                        shared.work_transfer.owner_left(lease.id());
                        return;
                    }
                    continue;
                }
                #[cfg(not(target_os = "linux"))]
                if matches!(
                    request.method,
                    Method::AgentSessions
                        | Method::AgentUsageAccounts
                        | Method::AgentUsageInsights
                        | Method::AgentUsageAccountCost
                ) {
                    let id = request.id;
                    let result: Result<String, &'static str> = match lease.grant(&shared.auth) {
                        Err(_) => Err("authentication_required"),
                        Ok(connection) if !connection.is_normal_for(&shared.clients) => {
                            Err("authentication_required")
                        }
                        Ok(connection) => {
                            let deadline = super::agent_usage::deadline();
                            match request.method {
                                Method::AgentUsageAccountCost => {
                                    if let Some(key) = request.params.as_ref().and_then(
                                        sodashitsu_protocol::agent_usage_account_cost::request,
                                    ) {
                                        shared
                                            .agent_usage
                                            .account_cost(connection, key, deadline)
                                            .await
                                            .map_err(|_| "unavailable")
                                            .and_then(|(cost, _)| {
                                                cost.encode(id).map_err(|_| "internal")
                                            })
                                    } else {
                                        Err("invalid_request")
                                    }
                                }
                                Method::AgentUsageInsights => {
                                    if let Some(params) = request.params.and_then(
                                        sodashitsu_protocol::agent_usage_insights::Request::parse,
                                    ) {
                                        let labels = std::collections::BTreeMap::new();
                                        shared
                                            .agent_usage
                                            .insights(
                                                shared.files.clone(),
                                                connection,
                                                params,
                                                labels,
                                                std::env::var_os("PATH").unwrap_or_default(),
                                                deadline,
                                            )
                                            .await
                                            .map_err(|_| "unavailable")
                                            .and_then(|snap| {
                                                snap.encode(id).map_err(|_| "internal")
                                            })
                                    } else {
                                        Err("invalid_request")
                                    }
                                }
                                Method::AgentUsageAccounts => {
                                    if request.params.as_ref().is_some_and(
                                        sodashitsu_protocol::agent_usage_accounts::request,
                                    ) {
                                        shared
                                            .agent_usage
                                            .accounts(connection, deadline)
                                            .await
                                            .map_err(|_| "unavailable")
                                            .and_then(|snap| {
                                                snap.encode(id).map_err(|_| "internal")
                                            })
                                    } else {
                                        Err("invalid_request")
                                    }
                                }
                                Method::AgentSessions => {
                                    if let Ok(params) =
                                        sodashitsu_protocol::agent_history::ListRequest::parse(
                                            request.params.unwrap_or_else(|| json!({})),
                                        )
                                    {
                                        shared
                                            .agent_usage
                                            .catalogue(connection, None, deadline)
                                            .await
                                            .map_err(|_| "unavailable")
                                            .and_then(|cat| {
                                                cat.encode(id, &params).map_err(|_| "internal")
                                            })
                                    } else {
                                        Err("invalid_request")
                                    }
                                }
                                _ => Err("invalid_request"),
                            }
                        }
                    };
                    let send_ok = match result {
                        Ok(encoded) => send(
                            &mut socket,
                            &shared,
                            &mut lease,
                            Message::Text(encoded.into()),
                        )
                        .await
                        .is_ok(),
                        Err(code) => {
                            let reply = json!({"id": id, "error": {"code": code}});
                            json_send(&mut socket, &shared, &mut lease, &reply, FRAME_BYTES)
                                .await
                                .is_ok()
                        }
                    };
                    if !send_ok {
                        break;
                    }
                    continue;
                }
                #[cfg(target_os = "linux")]
                if matches!(
                    request.method,
                    Method::AgentSessions
                        | Method::AgentUsageAccounts
                        | Method::AgentUsageInsights
                        | Method::AgentUsageAccountCost
                        | Method::AgentResume
                        | Method::AgentForkPreview
                        | Method::AgentForkWorktreePreview
                        | Method::AgentForkWorktreeStart
                        | Method::AgentForkStart
                        | Method::AgentForkStatus
                        | Method::AgentForkNoticeStatus
                ) {
                    let slot = if matches!(request.method, Method::AgentUsageInsights) {
                        &mut usage_insights
                    } else if matches!(request.method, Method::AgentUsageAccountCost) {
                        &mut account_cost
                    } else if matches!(request.method, Method::AgentUsageAccounts) {
                        &mut accounts
                    } else {
                        &mut history
                    };
                    match history::start(request, slot, &shared, &lease) {
                        Ok(pending) => *slot = Some(pending),
                        Err((id, error)) => {
                            if conversation::reject(id, error, &mut socket, &shared, &mut lease)
                                .await
                                .is_err()
                            {
                                break;
                            }
                        }
                    }
                    continue;
                }
                #[cfg(target_os = "linux")]
                if questions::handles(&request.method) {
                    if questions::handle(request, &mut questions, &mut socket, &shared, &mut lease)
                        .await
                        .is_err()
                    {
                        break;
                    }
                    continue;
                }
                #[cfg(target_os = "linux")]
                if matches!(request.method, Method::CustomCommandRun) {
                    let result: Result<(), Error> = if shared.actor.is_some()
                        || !shared.auth.verify_normal_session(&lease.secret())
                    {
                        Err(Error::Unauthorized)
                    } else if custom_pending.is_some() {
                        Err(Error::Busy)
                    } else if let Some(params) = request.params.and_then(|v| {
                        serde_json::from_value::<sodashitsu_protocol::custom_commands::Run>(v).ok()
                    }) {
                        match lease.grant(&shared.auth) {
                            Ok(grant) => {
                                let shared = shared.clone();
                                let secret = lease.secret();
                                let (tx, rx) = tokio::sync::oneshot::channel();
                                tokio::spawn(async move {
                                    let result = shared
                                        .panes
                                        .call(
                                            secret,
                                            super::panes::Operation::RunCustomCommand(
                                                params,
                                                grant,
                                                shared.custom_commands.clone(),
                                            ),
                                        )
                                        .await;
                                    let _ = tx.send(result);
                                });
                                custom_pending = Some((request.id, rx));
                                continue;
                            }
                            Err(error) => Err(error),
                        }
                    } else {
                        Err(Error::InvalidInput)
                    };
                    let Err(error) = result else { unreachable!() };
                    let reply = json!({"id":request.id,"error":{"code":category(error)}});
                    if json_send(&mut socket, &shared, &mut lease, &reply, STATE_BYTES)
                        .await
                        .is_err()
                    {
                        break;
                    }
                    continue;
                }
                let is_display = matches!(
                    request.method,
                    Method::DisplaySubscribe | Method::DisplayFrame | Method::DisplayAck
                );
                let result: Result<serde_json::Value, Error> = match request.method {
                    #[cfg(target_os = "linux")]
                    Method::MachinesSubscribe if request.params.is_none() => {
                        if machines.is_some() {
                            Ok(json!({"subscribed":true}))
                        } else {
                            shared
                                .machines
                                .get()
                                .ok_or(Error::Unavailable)
                                .and_then(|service| service.metadata.subscribe())
                                .map(|subscription| {
                                    machines = Some(subscription);
                                    json!({"subscribed":true})
                                })
                        }
                    }
                    #[cfg(target_os = "linux")]
                    Method::MachinesUnsubscribe if request.params.is_none() => {
                        machines = None;
                        Ok(json!({"unsubscribed":true}))
                    }
                    Method::SchedulesSubscribe if request.params.is_none() => {
                        let mut subscription = shared.schedules.changes();
                        let revision = subscription.borrow_and_update().revision();
                        schedules = Some(subscription);
                        Ok(json!({"revision":revision}))
                    }
                    Method::SchedulesUnsubscribe if request.params.is_none() => {
                        schedules = None;
                        Ok(json!({"unsubscribed":true}))
                    }
                    Method::DisplaySubscribe => request
                        .params
                        .as_ref()
                        .ok_or(Error::InvalidInput)
                        .and_then(|params| display_view.subscribe(params))
                        .map(|id| json!({"subscription":id})),
                    Method::DisplayFrame => request
                        .params
                        .as_ref()
                        .ok_or(Error::InvalidInput)
                        .and_then(|params| display_view.frame(params))
                        .map(|registered| json!({"registered":registered})),
                    Method::CustomCommandsList | Method::CustomCommandsReload => {
                        if shared.is_actor()
                            || !shared.auth.verify_normal_session(&lease.secret())
                            || lease.grant(&shared.auth).is_err()
                        {
                            Err(Error::Unauthorized)
                        } else if !matches!(request.params, Some(ref p) if p.as_object().is_some_and(|v| v.is_empty()))
                        {
                            Err(Error::InvalidInput)
                        } else {
                            let watch = shared.custom_commands.subscribe();
                            let result = if matches!(request.method, Method::CustomCommandsReload) {
                                shared.custom_commands.reload().await
                            } else {
                                shared.custom_commands.catalog()
                            };
                            if result.is_ok() && custom_watch.is_none() {
                                custom_watch = Some(watch);
                            }
                            result.and_then(|catalog| {
                                serde_json::to_value(catalog).map_err(|_| Error::Internal)
                            })
                        }
                    }
                    #[cfg(target_os = "linux")]
                    Method::CustomCommandPopupClose => {
                        if shared.actor.is_some() || !shared.auth.verify_normal_session(&lease.secret()) { Err(Error::Unauthorized) }
                        else if let Some(params) = request.params.and_then(|v| serde_json::from_value::<sodashitsu_protocol::custom_commands::Close>(v).ok()) {
                            match lease.grant(&shared.auth) {
                                Ok(grant) => shared.panes.call(lease.secret(), super::panes::Operation::CloseCustomPopup(params.launch_id, grant)).await,
                                Err(error) => Err(error),
                            }
                        } else { Err(Error::InvalidInput) }
                    }
                    Method::TerminalTheme => {
                        let normal = {
                            #[cfg(target_os = "linux")]
                            let no_actor = shared.actor.is_none();
                            #[cfg(not(target_os = "linux"))]
                            let no_actor = true;
                            no_actor && shared.auth.verify_normal_session(&lease.secret())
                        };
                        if !normal || lease.grant(&shared.auth).is_err() {
                            Err(Error::Unauthorized)
                        } else if let Some(theme) = request.params.and_then(|v| {
                            serde_json::from_value::<super::terminal_theme::ThemeRequest>(v).ok()
                        }) {
                            shared.clients.themes.set(lease.id(), theme);
                            Ok(json!({}))
                        } else {
                            Err(Error::InvalidInput)
                        }
                    }
                    Method::PaneGrid => {
                        #[derive(Deserialize)]
                        #[serde(deny_unknown_fields)]
                        struct GridSize {
                            cols: u16,
                            rows: u16,
                            pixel_width: u16,
                            pixel_height: u16,
                        }
                        impl From<GridSize> for sodashitsu_pty::Geometry {
                            fn from(v: GridSize) -> Self {
                                Self {
                                    cols: v.cols,
                                    rows: v.rows,
                                    pixel_width: v.pixel_width,
                                    pixel_height: v.pixel_height,
                                }
                            }
                        }
                        #[derive(Deserialize)]
                        #[serde(tag = "operation", rename_all = "snake_case", deny_unknown_fields)]
                        enum RequestGrid {
                            Acquire {
                                pane_id: Uuid,
                                run_id: Uuid,
                                lease_id: Uuid,
                                geometry: GridSize,
                            },
                            Update {
                                pane_id: Uuid,
                                run_id: Uuid,
                                lease_id: Uuid,
                                geometry: GridSize,
                            },
                            Release {
                                pane_id: Uuid,
                                run_id: Uuid,
                                lease_id: Uuid,
                            },
                        }
                        let parsed = request
                            .params
                            .and_then(|v| serde_json::from_value::<RequestGrid>(v).ok());
                        let parts = parsed.map(|v| match v {
                            RequestGrid::Acquire {
                                pane_id,
                                run_id,
                                lease_id,
                                geometry,
                            } => (
                                pane_id,
                                run_id,
                                lease_id,
                                super::panes::GridAction::Acquire(geometry.into()),
                            ),
                            RequestGrid::Update {
                                pane_id,
                                run_id,
                                lease_id,
                                geometry,
                            } => (
                                pane_id,
                                run_id,
                                lease_id,
                                super::panes::GridAction::Update(geometry.into()),
                            ),
                            RequestGrid::Release {
                                pane_id,
                                run_id,
                                lease_id,
                            } => (pane_id, run_id, lease_id, super::panes::GridAction::Release),
                        });
                        match parts {
                            Some((pane, run, id, action))
                                if request.id != 0
                                    && !pane.is_nil()
                                    && !run.is_nil()
                                    && !id.is_nil()
                                    && !shared.is_actor()
                                    && shared.auth.verify_normal_session(&lease.secret()) =>
                            {
                                let watch = !matches!(action, super::panes::GridAction::Release)
                                    && subscriptions
                                        .iter()
                                        .any(|sub| sub.pane == pane && sub.run == run);
                                let full = watch
                                    && grid_watches.len() >= 256
                                    && !grid_watches.contains(&(pane, run, id));
                                if matches!(action, super::panes::GridAction::Release) {
                                    grid_watches.remove(&(pane, run, id));
                                } else if watch && !full {
                                    grid_watches.insert((pane, run, id));
                                }
                                if full {
                                    Err(Error::Busy)
                                } else {
                                    match lease.grant(&shared.auth) {
                                        Ok(grant) => {
                                            let secret = lease.secret();
                                            tokio::select! { biased;
                                                _=lease.cancelled()=>Err(Error::Unauthorized),
                                                result=tokio::time::timeout(Duration::from_secs(3),shared.panes.call(secret,super::panes::Operation::Grid(pane,run,grant,id,action)))=>result.unwrap_or(Err(Error::OutcomeUnknown)),
                                            }
                                        }
                                        Err(error) => Err(error),
                                    }
                                }
                            }
                            _ => Err(Error::InvalidInput),
                        }
                    }
                    Method::PaneInput => {
                        match decode_input(request.params).and_then(|(pane, run, bytes)| {
                            lease
                                .grant(&shared.auth)
                                .map(|grant| (pane, run, bytes, grant))
                        }) {
                            Err(error) => Err(error),
                            Ok((pane, run, bytes, grant)) => {
                                let secret = lease.secret();
                                tokio::select! {biased;
                                    _=lease.cancelled()=>Err(Error::Unauthorized),
                                    result=tokio::time::timeout(Duration::from_secs(3),shared.panes.call(secret,super::panes::Operation::Input(pane,run,grant,bytes)))=>result.unwrap_or(Err(Error::OutcomeUnknown)),
                                }
                            }
                        }
                    }
                    Method::PaneConfirm => {
                        let confirm = request
                            .params
                            .and_then(|params| serde_json::from_value::<Ack>(params).ok());
                        match confirm {
                            Some(ack)
                                if request.id != 0
                                    && subscriptions.iter().any(|sub| {
                                        sub.pane == ack.pane_id
                                            && sub.run == ack.run_id
                                            && sub.in_flight
                                            && sub.last.as_ref().is_some_and(|last| {
                                                last.sequence.to_string() == ack.sequence
                                                    && last.exit.is_none()
                                                    && last.error.is_none()
                                            })
                                    }) =>
                            {
                                match lease.grant(&shared.auth) {
                                    Err(error) => Err(error),
                                    Ok(grant) => {
                                        let secret = lease.secret();
                                        tokio::select! {biased;
                                            _=lease.cancelled()=>Err(Error::Unauthorized),
                                            result=tokio::time::timeout(Duration::from_secs(3),shared.panes.call(secret,super::panes::Operation::ConfirmProjection(ack.pane_id,ack.run_id,grant)))=>result.unwrap_or(Err(Error::Busy)),
                                        }
                                    }
                                }
                            }
                            _ => Err(Error::InvalidInput),
                        }
                    }
                    Method::StateRead if request.params.is_none() => {
                        shared.panes.current().map(|value| json!(value.as_ref()))
                    }
                    Method::Ping if request.params.is_none() => Ok(json!({"pong":true})),
                    Method::PaneUnsubscribe => {
                        match request
                            .params
                            .and_then(|value| serde_json::from_value::<Unsubscribe>(value).ok())
                        {
                            Some(value) if !value.pane_id.is_nil() => {
                                subscriptions.retain(|sub| sub.pane != value.pane_id);
                                grid_watches.retain(|(pane, _, _)| *pane != value.pane_id);
                                shared
                                    .clients
                                    .themes
                                    .unsubscribe(lease.id(), Some(value.pane_id));
                                Ok(json!({"unsubscribed":true}))
                            }
                            _ => Err(Error::InvalidInput),
                        }
                    }
                    Method::PaneUnsubscribeAll if request.params.is_none() => {
                        subscriptions.clear();
                        grid_watches.clear();
                        shared.clients.themes.unsubscribe(lease.id(), None);
                        Ok(json!({"unsubscribed":true}))
                    }
                    Method::PaneSubscribe => {
                        let value = request
                            .params
                            .and_then(|value| serde_json::from_value::<Subscribe>(value).ok());
                        match value {
                            Some(value) if !value.pane_id.is_nil() && !value.run_id.is_nil() => {
                                if subscriptions.len() >= 64
                                    && !subscriptions.iter().any(|sub| sub.pane == value.pane_id)
                                {
                                    Err(Error::Busy)
                                } else {
                                    let grant = lease.grant(&shared.auth);
                                    match grant {
                                        Err(error) => Err(error),
                                        Ok(grant) => {
                                            let secret = lease.secret();
                                            let observed = tokio::select! {biased;
                                                _=lease.cancelled()=>Err(Error::Unauthorized),
                                                result=tokio::time::timeout(Duration::from_secs(3),shared.panes.observe(secret,value.pane_id,value.run_id,grant))=>result.unwrap_or(Err(Error::Busy)),
                                            };
                                            match observed {
                                                Err(error) => Err(error),
                                                Ok(receiver) => {
                                                    subscriptions
                                                        .retain(|sub| sub.pane != value.pane_id);
                                                    grid_watches.retain(|(pane, _, _)| {
                                                        *pane != value.pane_id
                                                    });
                                                    #[cfg(target_os = "linux")]
                                                    let inline_images = value.inline_images
                                                        && shared.actor.as_ref().is_none_or(|actor| {
                                                            actor.role() == sodashitsu_machines::control::Role::TerminalClient
                                                        });
                                                    #[cfg(not(target_os = "linux"))]
                                                    let inline_images = value.inline_images;
                                                    let sub = Subscription {
                                                        pane: value.pane_id,
                                                        run: value.run_id,
                                                        receiver,
                                                        inline_images,
                                                        last: None,
                                                        in_flight: false,
                                                        ack_deadline: Instant::now(),
                                                    };
                                                    subscriptions.push(sub);
                                                    #[cfg(target_os = "linux")]
                                                    let no_actor = shared.actor.is_none();
                                                    #[cfg(not(target_os = "linux"))]
                                                    let no_actor = true;
                                                    if no_actor
                                                        && shared
                                                            .auth
                                                            .verify_normal_session(&lease.secret())
                                                    {
                                                        shared.clients.themes.subscribe(
                                                            lease.id(),
                                                            value.pane_id,
                                                            value.run_id,
                                                        );
                                                    }
                                                    Ok(json!({"subscribed":true}))
                                                }
                                            }
                                        }
                                    }
                                }
                            }
                            _ => Err(Error::InvalidInput),
                        }
                    }
                    #[cfg(target_os = "linux")]
                    _ => Err(Error::InvalidInput),
                    #[cfg(not(target_os = "linux"))]
                    Method::AgentIntegrationsStatus => {
                        if !shared.auth.verify_normal_session(&lease.secret())
                            || lease.grant(&shared.auth).is_err()
                        {
                            Err(Error::Unauthorized)
                        } else if !matches!(request.params, Some(ref p) if p.as_object().is_some_and(|v| v.is_empty()))
                        {
                            Err(Error::InvalidInput)
                        } else {
                            let sources = shared.agent_integrations.sources();
                            match shared
                                .agent_integrations
                                .pool
                                .start(Duration::from_secs(4), move |ctx| {
                                    super::agent_integrations::read(ctx, &sources)
                                }) {
                                Ok(op) => match op.wait().await {
                                    sodashitsu_persist::operation::Outcome::Finished(Ok(
                                        status,
                                    )) => serde_json::to_value(status).map_err(|_| Error::Internal),
                                    _ => Err(Error::Unavailable),
                                },
                                Err(_) => Err(Error::Busy),
                            }
                        }
                    }
                    #[cfg(not(target_os = "linux"))]
                    _ => Err(Error::Unavailable),
                };
                let reply = match result {
                    Ok(value) => json!({"id":request.id,"result":value}),
                    Err(error) => {
                        json!({"id":request.id,"error":{"code":if is_display && error==Error::Conflict {"conflict"}else{category(error)}}})
                    }
                };
                if json_send(&mut socket, &shared, &mut lease, &reply, STATE_BYTES)
                    .await
                    .is_err()
                {
                    break;
                }
            }
        }
    }
    #[cfg(target_os = "linux")]
    drop(agent_keys_pending.take());
    #[cfg(target_os = "linux")]
    lease.close_preview_lease();
    #[cfg(target_os = "linux")]
    preview_controller.clear();
    drop(questions.take());
    drop(conversation.take());
    drop(preview.take());
    #[cfg(target_os = "linux")]
    notification.clear();
    drop(history.take());
    drop(accounts.take());
    drop(usage_insights.take());
    drop(account_cost.take());
    drop(transfer.take());
    #[cfg(target_os = "linux")]
    drop(clipboard_screen);
    #[cfg(target_os = "linux")]
    drop(file_screen);
    #[cfg(target_os = "linux")]
    shared.work_transfer.owner_left(lease.id());
    #[cfg(all(test, target_os = "linux"))]
    shared.questions.before_screen_close().await;
    let _ = tokio::time::timeout(
        Duration::from_secs(1),
        socket.send(Message::Close(Some(CloseFrame {
            code,
            reason: if code == 1013 {
                "resubscribe required"
            } else {
                "closed"
            }
            .into(),
        }))),
    )
    .await;
}

#[cfg(test)]
mod tests {
    use super::*;
    use sodashitsu_terminal::{
        LiveConfig, LiveSession, QueryContext, ResponseRole, render::RenderCache,
    };

    #[test]
    fn inline_png_commit_preserves_text_at_frame_and_transaction_limits() {
        let mut terminal = LiveSession::new(
            LiveConfig::default(),
            QueryContext::default(),
            ResponseRole::Owner,
        )
        .unwrap();
        terminal.feed(b"TEXT\x1b[1;1H\x1b]1337;File=inline=1;size=70;width=2;height=1;preserveAspectRatio=0:iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR4nGP4byzwHwAFuQJC7TDWsgAAAABJRU5ErkJggg==\x07").unwrap();
        let mut cache = RenderCache::default();
        let display = cache.capture(&terminal).unwrap();
        let commit =
            json!({"event": "terminal_commit", "sequence": "1", "exit": null, "error": null});
        let text = finish_display(&display, &commit, 0, false).unwrap();
        let remaining = TRANSACTION_BYTES - text.len();
        assert_eq!(
            finish_display(&display, &commit, remaining, true).unwrap(),
            text
        );
        assert!(finish_display(&display, &commit, remaining + 1, true).is_err());
        let full = finish_display(&display, &commit, 0, true).unwrap();
        let mut full = serde_json::from_str::<serde_json::Value>(&full).unwrap();
        let graphics = full.as_object_mut().unwrap().remove("graphics").unwrap();
        assert_eq!(full, commit);
        assert_eq!(graphics["assets"][0]["id"], "1");
        assert_eq!(graphics["rows"][0]["key"], display.normal.lines[0].key);
        assert_eq!(
            graphics["rows"][0]["spans"],
            json!([{"image":"1","column":0,"length":2,"x":0,"y":0}])
        );
        let near_limit = json!({"text": "X".repeat(FRAME_BYTES - 11)});
        let near_limit_text = finish_display(&display, &near_limit, 0, false).unwrap();
        assert_eq!(
            finish_display(&display, &near_limit, 0, true).unwrap(),
            near_limit_text
        );

        terminal.feed(b"Z").unwrap();
        let updated = cache.capture(&terminal).unwrap();
        assert_ne!(display.normal.lines[0].key, updated.normal.lines[0].key);
        assert_eq!(display.normal.lines[1].key, updated.normal.lines[1].key);
        let graphics = serde_json::to_value(updated.graphics().unwrap()).unwrap();
        assert_eq!(
            graphics["rows"][0]["spans"],
            json!([{"image":"1","column":1,"length":1,"x":1,"y":0}])
        );
        assert!(
            serde_json::to_value(&updated.normal.lines[0])
                .unwrap()
                .get("graphics")
                .is_none()
        );
    }

    #[tokio::test]
    async fn one_unacknowledged_pane_blocks_display_only_and_ready_watches_rotate() {
        let mut senders = Vec::new();
        let mut subscriptions = Vec::new();
        for index in 0..3 {
            let observation = Arc::new(Observation {
                grid_generation: 0,
                sequence: 1,
                display: None,
                exit: None,
                error: None,
            });
            let (sender, receiver) = tokio::sync::watch::channel(observation.clone());
            senders.push(sender);
            subscriptions.push(Subscription {
                pane: Uuid::from_u128(index + 1),
                run: Uuid::from_u128(index + 10),
                receiver,
                inline_images: false,
                last: Some(observation),
                in_flight: false,
                ack_deadline: Instant::now(),
            });
        }
        subscriptions[0].in_flight = true;
        subscriptions[1].last = None;
        assert!(
            tokio::time::timeout(Duration::from_millis(20), changed(&mut subscriptions, 1))
                .await
                .is_err()
        );
        subscriptions[0].in_flight = false;
        assert_eq!(changed(&mut subscriptions, 1).await, (1, true));
        let observed = subscriptions[1].receiver.borrow().clone();
        subscriptions[1].last = Some(observed);
        // Every watch is ready. A continuously ready first pane cannot take the
        // next turn ahead of the supplied cursor, including wrap-around.
        for sender in &senders {
            sender.send_modify(|_| {});
        }
        assert_eq!(changed(&mut subscriptions, 2).await, (2, true));
        assert_eq!(changed(&mut subscriptions, 1).await, (1, true));
        assert_eq!(changed(&mut subscriptions, 0).await, (0, true));
    }
    #[test]
    fn json_writer_rejects_expansion_before_retaining_an_oversized_frame() {
        let mut writer = Limited {
            bytes: Vec::new(),
            maximum: 32,
        };
        assert!(serde_json::to_writer(&mut writer, &"\u{1}".repeat(64)).is_err());
        assert!(writer.bytes.len() <= 32);
        assert!(encode(&"too long", 3).is_err());
        assert_eq!(encode(&json!({"ok":true}), 32).unwrap(), "{\"ok\":true}");
    }
}

#[cfg(test)]
mod input_tests {
    use super::*;
    #[test]
    fn native_input_is_bounded_canonical_base64url_and_opaque_bytes() {
        let pane = Uuid::from_u128(1);
        let run = Uuid::from_u128(2);
        let request = |data: &str| Some(json!({"pane_id":pane,"run_id":run,"data_base64":data}));
        assert_eq!(
            decode_input(request("_wAB")).unwrap(),
            (pane, run, vec![255, 0, 1])
        );
        for bad in ["", "A", "_x", "/wAB", "_wAB=", "_wAB\n"] {
            assert!(matches!(
                decode_input(request(bad)),
                Err(Error::InvalidInput)
            ));
        }
        let maximum = URL_SAFE_NO_PAD.encode(vec![b'x'; 8192]);
        assert_eq!(decode_input(request(&maximum)).unwrap().2.len(), 8192);
        assert!(matches!(
            decode_input(request(&URL_SAFE_NO_PAD.encode(vec![b'x'; 8193]))),
            Err(Error::InvalidInput)
        ));
        assert!(
            decode_input(Some(
                json!({"pane_id":pane,"run_id":Uuid::nil(),"data_base64":"QQ"})
            ))
            .is_err()
        );
        assert!(
            decode_input(Some(
                json!({"pane_id":pane,"run_id":run,"data_base64":"QQ","old_field":true})
            ))
            .is_err()
        );
    }
}

#[cfg(all(test, target_os = "linux"))]
mod dropped_file_relay_tests {
    use super::*;
    #[test]
    fn file_methods_require_capability_and_bounded_correlated_envelopes_even_when_small() {
        let id = uuid::Uuid::new_v4();
        let chunk = json!({"id":1,"method":"dropped_file_chunk","params":{"transfer_id":id,"offset":0,"data":"eA=="}}).to_string();
        let limit = sodashitsu_protocol::dropped_file::remote::CHUNK_REQUEST_BYTES;
        assert!(file_relay_input(&chunk, limit, false).is_err());
        assert_eq!(file_relay_input(&chunk, limit, true).unwrap(), Some(None));
        let bad = json!({"id":2,"method":"dropped_file_chunk","params":{"transfer_id":"bad"}})
            .to_string();
        assert_eq!(file_relay_input(&bad, limit, true).unwrap(), Some(Some(2)));
        let control = json!({"id":3,"method":"dropped_file_cancel","params":{"transfer_id":id,"extra":"x".repeat(2048)}}).to_string();
        assert!(file_relay_input(&control, limit, true).is_err());
    }
}
