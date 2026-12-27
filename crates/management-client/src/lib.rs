//! Bounded sequential RPCs over the current management WebSocket.
use futures_util::{FutureExt, Sink, SinkExt, StreamExt};
use serde::Deserialize;
use serde_json::{Value, json};
use sodashitsu_protocol::{
    agent_keys, agent_names, agent_prompt, agent_start,
    agent_transfer::{
        CHUNK_REPLY_BYTES, IMPORT_CHUNK_REQUEST_BYTES, IMPORT_START_REQUEST_BYTES,
        INSTALL_REPLY_BYTES, START_REPLY_BYTES,
    },
    json::{self as wire, Limits},
    pane_invocation::parse_id,
    web_preview::{helper as preview_helper, managed, offers, preparations},
};
use std::{
    borrow::Cow,
    future::{Future, poll_fn},
    pin::Pin,
    task::Poll,
};
use tokio::{
    io::{AsyncRead, AsyncWrite},
    time::{Instant, sleep_until},
};
use tokio_tungstenite::{
    WebSocketStream,
    tungstenite::{
        Message, Utf8Bytes,
        handshake::derive_accept_key,
        http::header,
        protocol::{Role, WebSocketConfig},
    },
};

pub mod agent_fork;
pub mod agent_history;
#[cfg(target_os = "linux")]
pub mod local_tui;
pub mod loopback;

pub const PROTOCOL: &str = "soda.v1";
const MESSAGE_BYTES: usize = sodashitsu_domain::MAX_DOCUMENT_BYTES + 8192;
const SMALL_REQUEST_BYTES: usize = 2048;
const DEFAULT_NODES: usize = 512;

pub async fn before_deadline<T>(deadline: Instant, work: impl Future<Output = T>) -> Option<T> {
    tokio::pin!(work);
    let operation = poll_fn(|task| {
        if Instant::now() >= deadline {
            return Poll::Ready(None);
        }
        work.as_mut()
            .poll(task)
            .map(|value| (Instant::now() < deadline).then_some(value))
    });
    tokio::select! {
        biased;
        _ = sleep_until(deadline) => None,
        value = operation => value,
    }
}

#[derive(Clone, Copy)]
pub enum Method {
    AgentSessionToolsWatch,
    AgentSessionNotes,
    AgentSessionTodos,
    AgentSessionNoteSave,
    AgentSessionNoteDelete,
    AgentConversationSourceUnwatch,
    AgentIntegrationsStatus,
    AgentHookChange,
    StateRead,
    GraphLinksGet,
    GraphLinksUpdate,
    GraphRead,
    GraphHistory,
    AgentSendKeys,
    AgentPrompt,
    AgentPromptChecked,
    AgentStart,
    AgentNameSet,
    AgentNameResolve,
    AgentStartNameStatus,
    AgentSessions,
    AgentResume,
    AgentForkPreview,
    AgentForkStart,
    AgentForkWorktreePreview,
    AgentForkWorktreeStart,
    AgentForkStatus,
    AgentForkNoticeStatus,
    ExportStart,
    ExportRead,
    ImportStart,
    ImportChunk,
    ImportFinish,
    ImportInstall,
    Preview(PreviewMethod),
    PreviewSelect,
}

impl Method {
    fn wire(&self) -> (&'static str, usize, usize) {
        match self {
            Self::AgentSessionToolsWatch => ("agent_session_tools_watch", 1024, 1024),
            Self::AgentSessionNotes => ("agent_session_notes", 1024, 784 * 1024),
            Self::AgentSessionTodos => ("agent_session_todos", 1024, 512 * 1024),
            Self::AgentSessionNoteSave => ("agent_session_note_save", 258 * 1024, 784 * 1024),
            Self::AgentSessionNoteDelete => ("agent_session_note_delete", 1024, 784 * 1024),
            Self::AgentConversationSourceUnwatch => {
                ("agent_conversation_source_unwatch", 1024, 1024)
            }
            Self::AgentIntegrationsStatus => (
                sodashitsu_protocol::agent_integrations::METHOD,
                SMALL_REQUEST_BYTES,
                SMALL_REQUEST_BYTES,
            ),
            Self::AgentHookChange => (
                sodashitsu_protocol::agent_integrations::CHANGE_METHOD,
                SMALL_REQUEST_BYTES,
                SMALL_REQUEST_BYTES,
            ),
            Self::StateRead => ("state_read", SMALL_REQUEST_BYTES, MESSAGE_BYTES),
            Self::GraphLinksGet => ("graph_links_get", SMALL_REQUEST_BYTES, MESSAGE_BYTES),
            Self::GraphLinksUpdate => ("graph_links_update", 128 * 1024, MESSAGE_BYTES),
            Self::GraphRead => ("graph_read", SMALL_REQUEST_BYTES, MESSAGE_BYTES),
            Self::GraphHistory => ("graph_history", SMALL_REQUEST_BYTES, MESSAGE_BYTES),
            Self::AgentSessions => (
                "agent_sessions",
                SMALL_REQUEST_BYTES,
                sodashitsu_protocol::agent_conversation::FRAME_BYTES,
            ),
            Self::AgentResume => ("agent_resume", SMALL_REQUEST_BYTES, SMALL_REQUEST_BYTES),
            Self::AgentSendKeys => (
                agent_keys::METHOD,
                agent_keys::REQUEST_BYTES,
                agent_keys::REPLY_BYTES,
            ),
            Self::AgentPrompt => (
                agent_prompt::METHOD,
                agent_prompt::REQUEST_BYTES,
                agent_prompt::REPLY_BYTES,
            ),
            Self::AgentPromptChecked => (
                agent_prompt::CHECKED_METHOD,
                agent_prompt::CHECKED_REQUEST_BYTES,
                agent_prompt::REPLY_BYTES,
            ),
            Self::AgentNameSet => (
                agent_names::SET_METHOD,
                agent_names::REQUEST_BYTES,
                agent_names::REPLY_BYTES,
            ),
            Self::AgentStartNameStatus => (
                agent_start::NAME_STATUS_METHOD,
                agent_start::NAME_STATUS_BYTES,
                agent_start::NAME_STATUS_BYTES,
            ),
            Self::AgentNameResolve => (
                agent_names::RESOLVE_METHOD,
                agent_names::REQUEST_BYTES,
                agent_names::REPLY_BYTES,
            ),
            Self::AgentStart => (
                agent_start::METHOD,
                agent_start::REQUEST_BYTES,
                agent_start::REPLY_BYTES,
            ),
            Self::AgentForkPreview => (
                "agent_fork_preview",
                SMALL_REQUEST_BYTES,
                SMALL_REQUEST_BYTES,
            ),
            Self::AgentForkStart => ("agent_fork_start", SMALL_REQUEST_BYTES, SMALL_REQUEST_BYTES),
            Self::AgentForkWorktreePreview => (
                "agent_fork_worktree_preview",
                SMALL_REQUEST_BYTES,
                64 * 1024,
            ),
            Self::AgentForkWorktreeStart => {
                ("agent_fork_worktree_start", SMALL_REQUEST_BYTES, 32 * 1024)
            }
            Self::AgentForkStatus => (
                "agent_fork_status",
                SMALL_REQUEST_BYTES,
                SMALL_REQUEST_BYTES,
            ),
            Self::AgentForkNoticeStatus => (
                "agent_fork_notice_status",
                SMALL_REQUEST_BYTES,
                SMALL_REQUEST_BYTES,
            ),
            Self::Preview(method) => method.wire(),
            Self::PreviewSelect => (managed::SELECT, SMALL_REQUEST_BYTES, SMALL_REQUEST_BYTES),
            Self::ExportStart => ("work_export_start", SMALL_REQUEST_BYTES, START_REPLY_BYTES),
            Self::ExportRead => ("work_export_read", SMALL_REQUEST_BYTES, CHUNK_REPLY_BYTES),
            Self::ImportStart => (
                "work_import_start",
                IMPORT_START_REQUEST_BYTES,
                START_REPLY_BYTES,
            ),
            Self::ImportChunk => (
                "work_import_chunk",
                IMPORT_CHUNK_REQUEST_BYTES,
                SMALL_REQUEST_BYTES,
            ),
            Self::ImportFinish => (
                "work_import_finish",
                SMALL_REQUEST_BYTES,
                SMALL_REQUEST_BYTES,
            ),
            Self::ImportInstall => (
                "work_import_install",
                IMPORT_START_REQUEST_BYTES,
                INSTALL_REPLY_BYTES,
            ),
        }
    }
    fn max_nodes(self) -> usize {
        match self {
            Self::AgentSessionNotes
            | Self::AgentSessionTodos
            | Self::AgentSessionNoteSave
            | Self::AgentSessionNoteDelete => 8192,
            Self::AgentSessions => 2048,
            Self::StateRead => wire::MAX_NODES,
            Self::GraphLinksGet | Self::GraphLinksUpdate | Self::GraphRead | Self::GraphHistory => {
                wire::MAX_NODES
            }
            Self::Preview(PreviewMethod::Http(_) | PreviewMethod::AppSocket(_)) => {
                sodashitsu_protocol::web_preview::http::MAX_NODES
            }
            _ => DEFAULT_NODES,
        }
    }
}

#[derive(Clone, Copy)]
pub enum PreviewMethod {
    Attach,
    Renew,
    Work,
    Active,
    Ready,
    Readiness,
    Http(sodashitsu_protocol::web_preview::http::Method),
    AppSocket(sodashitsu_protocol::web_preview::app_socket::Method),
}

impl PreviewMethod {
    pub fn request_name(self) -> &'static str {
        self.wire().0
    }

    fn wire(&self) -> (&'static str, usize, usize) {
        match self {
            Self::Http(method) => {
                use sodashitsu_protocol::web_preview::http::{self, Method::*};
                let name = match method {
                    Begin => "preview_http_begin",
                    Write => "preview_http_write",
                    Read => "preview_http_read",
                    Cancel => "preview_http_cancel",
                };
                (
                    name,
                    method.request_bytes(),
                    if *method == Read {
                        http::RESPONSE_BYTES
                    } else {
                        http::SMALL_REQUEST_BYTES
                    },
                )
            }
            Self::AppSocket(method) => {
                use sodashitsu_protocol::web_preview::{
                    app_socket::{self, Method::*},
                    http,
                };
                let name = match method {
                    Begin => "preview_ws_begin",
                    Write => "preview_ws_write",
                    Read => "preview_ws_read",
                    Cancel => "preview_ws_cancel",
                };
                (
                    name,
                    method.request_bytes(),
                    if *method == Read {
                        app_socket::RESPONSE_BYTES
                    } else {
                        http::SMALL_REQUEST_BYTES
                    },
                )
            }
            Self::Attach => (
                preview_helper::ATTACH,
                preview_helper::REQUEST_BYTES,
                preview_helper::RESPONSE_BYTES,
            ),
            Self::Work => (
                preparations::WORK,
                preparations::REQUEST_BYTES,
                preparations::RESPONSE_BYTES,
            ),
            Self::Active => (
                preparations::ACTIVE,
                preparations::REQUEST_BYTES,
                preparations::RESPONSE_BYTES,
            ),
            Self::Readiness => (
                "preview_helper_readiness",
                offers::REQUEST_BYTES,
                offers::RESPONSE_BYTES,
            ),
            Self::Ready => (
                "preview_helper_ready",
                offers::REQUEST_BYTES,
                offers::RESPONSE_BYTES,
            ),
            Self::Renew => (
                preview_helper::RENEW,
                preview_helper::REQUEST_BYTES,
                preview_helper::RESPONSE_BYTES,
            ),
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum CallError {
    Unsent,
    Transport,
    InvalidReply,
    Rejected(String),
}

/// Validate the distinct flattened save response before exposing its note list.
pub fn parse_session_note_save(
    value: Value,
) -> Result<(sodashitsu_protocol::session_tools::Notes, uuid::Uuid), CallError> {
    let Value::Object(mut fields) = value else {
        return Err(CallError::InvalidReply);
    };
    if fields.len() != 3 {
        return Err(CallError::InvalidReply);
    }
    let saved_id = fields
        .remove("saved_id")
        .and_then(|v| v.as_str().and_then(parse_id))
        .ok_or(CallError::InvalidReply)?;
    let bytes = serde_json::to_vec(&Value::Object(fields)).map_err(|_| CallError::InvalidReply)?;
    let notes = sodashitsu_protocol::session_tools::Notes::parse(&bytes)
        .map_err(|_| CallError::InvalidReply)?;
    if !notes.notes.iter().any(|note| note.id == saved_id) {
        return Err(CallError::InvalidReply);
    }
    Ok((notes, saved_id))
}

pub struct Socket<Io> {
    ws: WebSocketStream<Io>,
    connection_id: uuid::Uuid,
    read_ahead: Option<Message>,
    next: u32,
    reusable: bool,
    tools_source_observer: Option<Box<dyn FnMut(uuid::Uuid) + Send>>,
    #[cfg(any(test, feature = "test-support"))]
    flush_pause: Option<(
        tokio::sync::oneshot::Sender<()>,
        tokio::sync::oneshot::Receiver<()>,
    )>,
}

impl<Io: AsyncRead + AsyncWrite + Unpin> Socket<Io> {
    pub async fn from_upgraded(io: Io, deadline: Instant) -> Result<Self, CallError> {
        let config = WebSocketConfig::default()
            .max_message_size(Some(MESSAGE_BYTES))
            .max_frame_size(Some(MESSAGE_BYTES));
        let socket = WebSocketStream::from_raw_socket(io, Role::Client, Some(config)).await;
        Self::from_websocket(socket, deadline).await
    }

    pub async fn from_websocket(
        ws: WebSocketStream<Io>,
        deadline: Instant,
    ) -> Result<Self, CallError> {
        before_deadline(deadline, async {
            let mut socket = Self {
                ws,
                connection_id: uuid::Uuid::nil(),
                read_ahead: None,
                next: 1,
                reusable: true,
                tools_source_observer: None,
                #[cfg(any(test, feature = "test-support"))]
                flush_pause: None,
            };
            let text = socket.next_text().await?;
            let welcome = parse(&text, SMALL_REQUEST_BYTES, DEFAULT_NODES)?;
            if welcome.as_object().is_none_or(|fields| fields.len() != 2)
                || welcome["event"] != "welcome"
                || welcome["connection_id"]
                    .as_str()
                    .and_then(parse_id)
                    .is_none()
            {
                return Err(CallError::InvalidReply);
            }
            socket.connection_id = parse_id(welcome["connection_id"].as_str().unwrap()).unwrap();
            Ok(socket)
        })
        .await
        .unwrap_or(Err(CallError::Transport))
    }

    /// The validated ID from this physical connection's welcome event.
    pub fn connection_id(&self) -> uuid::Uuid {
        self.connection_id
    }

    /// Opt in to the one session-tools source subscription on this socket.
    /// The callback runs as the notification is received, including during RPCs.
    pub fn observe_tools_source(&mut self, observe: impl FnMut(uuid::Uuid) + Send + 'static) {
        self.tools_source_observer = Some(Box::new(observe));
    }

    /// Wait for a source notification between calls. Cancellation retains the socket.
    pub async fn next_tools_source(&mut self) -> Result<uuid::Uuid, CallError> {
        if !self.reusable || self.tools_source_observer.is_none() {
            return Err(CallError::Unsent);
        }
        loop {
            let message = match self.read_ahead.take() {
                Some(message) => Some(Ok(message)),
                None => self.ws.next().await,
            };
            match message {
                Some(Ok(Message::Text(text))) => match tools_source_event(&text) {
                    Ok(Some(id)) => {
                        self.tools_source_observer.as_mut().unwrap()(id);
                        return Ok(id);
                    }
                    Ok(None) if matches!(state_event(&text), Ok(Some(_))) => continue,
                    _ => {
                        self.reusable = false;
                        return Err(CallError::InvalidReply);
                    }
                },
                Some(Ok(Message::Ping(_) | Message::Pong(_))) => {}
                _ => {
                    self.reusable = false;
                    return Err(CallError::Transport);
                }
            }
        }
    }

    /// Detect an already readable disconnect before attempting a side effect.
    pub fn check_before_send(&mut self) -> Result<(), CallError> {
        if !self.reusable {
            return Err(CallError::Unsent);
        }
        if self.read_ahead.is_none()
            && let Some(next) = self.ws.next().now_or_never()
        {
            match next {
                Some(Ok(message @ (Message::Text(_) | Message::Ping(_) | Message::Pong(_)))) => {
                    self.read_ahead = Some(message);
                }
                _ => {
                    self.reusable = false;
                    return Err(CallError::Unsent);
                }
            }
        }
        Ok(())
    }

    /// Drain already-readable state changes before a guarded side effect.
    pub fn drain_state(
        &mut self,
        observe: &mut (impl FnMut(sodashitsu_domain::SessionDocument) + Send + ?Sized),
    ) -> Result<(), CallError> {
        if !self.reusable {
            return Err(CallError::Unsent);
        }
        loop {
            let next = match self.read_ahead.take() {
                Some(message) => Some(Some(Ok(message))),
                None => self.ws.next().now_or_never(),
            };
            match next {
                None => return Ok(()),
                Some(Some(Ok(Message::Text(text)))) => {
                    if let Some(observer) = self.tools_source_observer.as_mut() {
                        match tools_source_event(&text) {
                            Ok(Some(id)) => {
                                observer(id);
                                continue;
                            }
                            Ok(None) => {}
                            Err(_) => {
                                self.reusable = false;
                                return Err(CallError::Unsent);
                            }
                        }
                    }
                    match state_event(&text) {
                        Ok(Some(state)) => observe(state),
                        _ => {
                            self.reusable = false;
                            return Err(CallError::Unsent);
                        }
                    }
                }
                Some(Some(Ok(Message::Ping(_) | Message::Pong(_)))) => {}
                _ => {
                    self.reusable = false;
                    return Err(CallError::Unsent);
                }
            }
        }
    }

    #[cfg(any(test, feature = "test-support"))]
    pub fn pause_before_flush(
        &mut self,
    ) -> (
        tokio::sync::oneshot::Receiver<()>,
        tokio::sync::oneshot::Sender<()>,
    ) {
        let (entered, ready) = tokio::sync::oneshot::channel();
        let (resume, release) = tokio::sync::oneshot::channel();
        assert!(self.flush_pause.replace((entered, release)).is_none());
        (ready, resume)
    }

    pub async fn call(
        &mut self,
        method: Method,
        params: Value,
        deadline: Instant,
    ) -> Result<Value, CallError> {
        self.call_with_start(method, params, deadline, deadline)
            .await?
            .ok_or(CallError::Unsent)
    }

    /// A start deadline can be shorter than the time allowed to read a committed RPC's response.
    pub async fn call_with_start(
        &mut self,
        method: Method,
        params: Value,
        start_by: Instant,
        reply_by: Instant,
    ) -> Result<Option<Value>, CallError> {
        self.call_inner(method, params, start_by, reply_by, None, None)
            .await
    }

    /// Calls one RPC and observes every state event received before its response.
    pub async fn call_with_start_observe(
        &mut self,
        method: Method,
        params: Value,
        start_by: Instant,
        reply_by: Instant,
        observe: &mut (impl FnMut(sodashitsu_domain::SessionDocument) + Send),
    ) -> Result<Option<Value>, CallError> {
        self.call_inner(method, params, start_by, reply_by, Some(observe), None)
            .await
    }

    /// Observe queued state immediately before sending and recheck the caller's guard.
    pub async fn call_with_start_guarded(
        &mut self,
        method: Method,
        params: Value,
        start_by: Instant,
        reply_by: Instant,
        observe: &mut (impl FnMut(sodashitsu_domain::SessionDocument) + Send),
        before_send: &mut (impl FnMut() -> bool + Send),
    ) -> Result<Option<Value>, CallError> {
        self.call_inner(
            method,
            params,
            start_by,
            reply_by,
            Some(observe),
            Some(before_send),
        )
        .await
    }

    async fn call_inner(
        &mut self,
        method: Method,
        params: Value,
        start_by: Instant,
        reply_by: Instant,
        mut observe: Option<&mut (dyn FnMut(sodashitsu_domain::SessionDocument) + Send)>,
        mut before_send: Option<&mut (dyn FnMut() -> bool + Send)>,
    ) -> Result<Option<Value>, CallError> {
        if !self.reusable {
            return Err(CallError::Transport);
        }
        let max_nodes = method.max_nodes();
        let (method, request_bytes, reply_bytes) = method.wire();
        let id = self.next;
        let envelope = if method == "state_read" && params.is_null() {
            json!({"id":id,"method":method})
        } else {
            json!({"id":id,"method":method,"params":params})
        };
        let text = wire::encode(
            &envelope,
            Limits {
                output_bytes: request_bytes,
                max_nodes,
                ..Limits::default()
            },
        )
        .map_err(|_| CallError::Unsent)?;
        let start_by = start_by.min(reply_by);
        let ready = before_deadline(
            start_by,
            poll_fn(|task| Pin::new(&mut self.ws).poll_ready(task)),
        )
        .await;
        let Some(ready) = ready else { return Ok(None) };
        ready.map_err(|_| CallError::Unsent)?;
        if Instant::now() >= start_by {
            return Ok(None);
        }
        if let Some(guard) = before_send.as_deref_mut() {
            self.drain_state(observe.as_deref_mut().ok_or(CallError::Unsent)?)?;
            if !guard() || Instant::now() >= start_by {
                return Err(CallError::Unsent);
            }
        }
        self.next = id.checked_add(1).ok_or(CallError::Unsent)?;
        // Once tungstenite can buffer this frame, cancellation or a lost reply
        // must leave the socket unable to flush it during a later call.
        self.reusable = false;
        Pin::new(&mut self.ws)
            .start_send(Message::Text(text.into()))
            .map_err(|_| CallError::Transport)?;
        // start_send may buffer the entire frame. Keep the original start
        // deadline across the flush, and treat any incomplete send as ambiguous.
        before_deadline(start_by, async {
            #[cfg(any(test, feature = "test-support"))]
            if let Some((entered, release)) = self.flush_pause.take() {
                let _ = entered.send(());
                let _ = release.await;
            }
            poll_fn(|task| {
                if Instant::now() >= start_by {
                    return Poll::Ready(Err(CallError::Transport));
                }
                Pin::new(&mut self.ws)
                    .poll_flush(task)
                    .map_err(|_| CallError::Transport)
            })
            .await
        })
        .await
        .ok_or(CallError::Transport)??;
        let result = before_deadline(reply_by, async {
            loop {
                let text = self.next_text().await?;
                if Instant::now() >= reply_by {
                    return Err(CallError::Transport);
                }
                if let Some(observe) = observe.as_deref_mut()
                    && let Some(state) = state_event(&text)?
                {
                    observe(state);
                    continue;
                }
                if let Some(reply) = parse_reply(&text, id, reply_bytes, max_nodes)? {
                    return Ok(Some(reply));
                }
            }
        })
        .await
        .unwrap_or(Err(CallError::Transport));
        self.reusable = matches!(result, Ok(Some(_)) | Err(CallError::Rejected(_)));
        result
    }

    /// Wait for one state event or disconnect. Cancelling the wait retains the socket.
    pub async fn next_state(&mut self) -> Result<sodashitsu_domain::SessionDocument, CallError> {
        if !self.reusable {
            return Err(CallError::Transport);
        }
        loop {
            let message = match self.read_ahead.take() {
                Some(message) => Some(Ok(message)),
                None => self.ws.next().await,
            };
            match message {
                Some(Ok(Message::Text(text))) => match state_event(&text) {
                    Ok(Some(state)) => return Ok(state),
                    _ => {
                        self.reusable = false;
                        return Err(CallError::InvalidReply);
                    }
                },
                Some(Ok(Message::Ping(_) | Message::Pong(_))) => {}
                _ => {
                    self.reusable = false;
                    return Err(CallError::Transport);
                }
            }
        }
    }

    /// Consume state events until this physical connection closes.
    /// Use after the last RPC; cancelling this future retires the socket.
    pub async fn wait_closed_observe(
        &mut self,
        observe: &mut (impl FnMut(sodashitsu_domain::SessionDocument) + Send),
    ) -> CallError {
        if !self.reusable {
            return CallError::Transport;
        }
        loop {
            match self.next_text().await {
                Ok(text) => match state_event(&text) {
                    Ok(Some(state)) => observe(state),
                    _ => {
                        self.reusable = false;
                        return CallError::InvalidReply;
                    }
                },
                Err(error) => {
                    self.reusable = false;
                    return error;
                }
            }
        }
    }

    pub async fn wait_closed(&mut self) -> CallError {
        self.wait_closed_observe(&mut |_| {}).await
    }

    async fn next_text(&mut self) -> Result<Utf8Bytes, CallError> {
        loop {
            let message = match self.read_ahead.take() {
                Some(message) => Ok(message),
                None => self.ws.next().await.ok_or(CallError::Transport)?,
            };
            match message.map_err(|_| CallError::Transport)? {
                Message::Text(text) => {
                    if let Some(observer) = self.tools_source_observer.as_mut() {
                        if let Some(id) = tools_source_event(&text)? {
                            observer(id);
                            continue;
                        }
                    }
                    return Ok(text);
                }
                Message::Ping(_) => self.ws.flush().await.map_err(|_| CallError::Transport)?,
                Message::Pong(_) => {}
                Message::Close(_) => return Err(CallError::Transport),
                Message::Binary(_) | Message::Frame(_) => return Err(CallError::InvalidReply),
            }
        }
    }
}

fn tools_source_event(text: &str) -> Result<Option<uuid::Uuid>, CallError> {
    #[derive(Deserialize)]
    struct Header<'a> {
        #[serde(borrow)]
        event: Option<Cow<'a, str>>,
    }
    let header: Header<'_> = serde_json::from_str(text).map_err(|_| CallError::InvalidReply)?;
    if header.event.as_deref() != Some("agent_conversation_source_changed") {
        return Ok(None);
    }
    let value = parse(text, 1024, DEFAULT_NODES)?;
    let object = value.as_object().ok_or(CallError::InvalidReply)?;
    if object.len() != 2 {
        return Err(CallError::InvalidReply);
    }
    object
        .get("subscription_id")
        .and_then(Value::as_str)
        .and_then(parse_id)
        .map(Some)
        .ok_or(CallError::InvalidReply)
}

pub fn accepted_upgrade(headers: &header::HeaderMap, key: &str) -> bool {
    single(headers, header::UPGRADE).is_some_and(|value| value.eq_ignore_ascii_case("websocket"))
        && single(headers, header::CONNECTION).is_some_and(|value| {
            value
                .split(',')
                .any(|token| token.trim().eq_ignore_ascii_case("upgrade"))
        })
        && single(headers, header::SEC_WEBSOCKET_PROTOCOL) == Some(PROTOCOL)
        && single(headers, header::SEC_WEBSOCKET_ACCEPT)
            == Some(derive_accept_key(key.as_bytes()).as_str())
        && !headers.contains_key(header::SEC_WEBSOCKET_EXTENSIONS)
}

fn single(headers: &header::HeaderMap, name: header::HeaderName) -> Option<&str> {
    let mut matching = headers.get_all(name).iter();
    let value = matching.next()?.to_str().ok()?;
    matching.next().is_none().then_some(value)
}

fn parse(text: &str, limit: usize, max_nodes: usize) -> Result<Value, CallError> {
    wire::parse(
        text.as_bytes(),
        Limits {
            input_bytes: limit,
            max_depth: 12,
            max_nodes,
            ..Limits::default()
        },
    )
    .map_err(|_| CallError::InvalidReply)
}

fn state_event(text: &str) -> Result<Option<sodashitsu_domain::SessionDocument>, CallError> {
    let value = parse(text, MESSAGE_BYTES, wire::MAX_NODES)?;
    let Some(object) = value.as_object() else {
        return Err(CallError::InvalidReply);
    };
    if !object.contains_key("event") {
        return Ok(None);
    }
    if object.len() != 2 || object.get("event").and_then(Value::as_str) != Some("state_changed") {
        return Err(CallError::InvalidReply);
    }
    let state = object.get("state").ok_or(CallError::InvalidReply)?;
    let bytes = serde_json::to_vec(state).map_err(|_| CallError::InvalidReply)?;
    sodashitsu_domain::SessionDocument::parse(&bytes)
        .map(Some)
        .map_err(|_| CallError::InvalidReply)
}

fn parse_reply(
    text: &str,
    expected: u32,
    maximum: usize,
    max_nodes: usize,
) -> Result<Option<Value>, CallError> {
    #[derive(Deserialize)]
    struct Header<'a> {
        #[serde(borrow)]
        event: Option<Cow<'a, str>>,
        id: Option<u32>,
    }

    let header: Header<'_> = serde_json::from_str(text).map_err(|_| CallError::InvalidReply)?;
    if header.id.is_none() && header.event.as_deref() == Some("state_changed") {
        return Ok(None);
    }
    if header.id != Some(expected) || header.event.is_some() {
        return Err(CallError::InvalidReply);
    }
    let Value::Object(mut fields) = parse(text, maximum, max_nodes)? else {
        return Err(CallError::InvalidReply);
    };
    if fields.len() != 2 {
        return Err(CallError::InvalidReply);
    }
    if let Some(result) = fields.remove("result") {
        return Ok(Some(result));
    }
    let Some(Value::Object(error)) = fields.remove("error") else {
        return Err(CallError::InvalidReply);
    };
    let code = error
        .get("code")
        .filter(|_| error.len() == 1)
        .and_then(Value::as_str)
        .filter(|code| {
            !code.is_empty()
                && code.len() <= 64
                && code.bytes().all(|b| b.is_ascii_lowercase() || b == b'_')
        })
        .ok_or(CallError::InvalidReply)?;
    Err(CallError::Rejected(code.to_owned()))
}

#[cfg(test)]
mod tests;
