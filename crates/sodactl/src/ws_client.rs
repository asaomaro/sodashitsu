//! Bounded sequential RPCs over the current management WebSocket.
use crate::{Failure, client};
use futures_util::{Sink, SinkExt, StreamExt};
use reqwest::{RequestBuilder, StatusCode, Upgraded, header};
use serde::Deserialize;
use serde_json::{Value, json};
use sodashitsu_protocol::{
    agent_transfer::{
        CHUNK_REPLY_BYTES, IMPORT_CHUNK_REQUEST_BYTES, IMPORT_START_REQUEST_BYTES,
        INSTALL_REPLY_BYTES, START_REPLY_BYTES,
    },
    json::{self as wire, Limits},
    pane_invocation::parse_id,
    web_preview::{helper as preview_helper, offers, preparations},
};
use std::{
    borrow::Cow,
    future::{Future, poll_fn},
    pin::Pin,
    task::Poll,
    time::Duration,
};
use tokio::time::{Instant, sleep_until};
use tokio_tungstenite::{
    WebSocketStream,
    tungstenite::{
        Message, Utf8Bytes,
        handshake::{client::generate_key, derive_accept_key},
        protocol::{Role, WebSocketConfig},
    },
};

const PROTOCOL: &str = "soda.v1";
const OPEN_TIME: Duration = Duration::from_secs(10);
const MESSAGE_BYTES: usize = sodashitsu_domain::MAX_DOCUMENT_BYTES + 8192;
const SMALL_REQUEST_BYTES: usize = 2048;
const DEFAULT_NODES: usize = 512;

async fn before_deadline<T>(deadline: Instant, work: impl Future<Output = T>) -> Option<T> {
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
pub(super) enum Method {
    ExportStart,
    ExportRead,
    ImportStart,
    ImportChunk,
    ImportFinish,
    ImportInstall,
    PreviewAttach,
    PreviewRenew,
    PreviewWork,
    PreviewActive,
    PreviewReady,
    PreviewHelperReadiness,
    PreviewHttp(sodashitsu_protocol::web_preview::http::Method),
    PreviewSocket(sodashitsu_protocol::web_preview::app_socket::Method),
}

impl Method {
    fn wire(&self) -> (&'static str, usize, usize) {
        match self {
            Self::PreviewHttp(method) => {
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
            Self::PreviewSocket(method) => {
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
            Self::PreviewAttach => (
                preview_helper::ATTACH,
                preview_helper::REQUEST_BYTES,
                preview_helper::RESPONSE_BYTES,
            ),
            Self::PreviewWork => (
                preparations::WORK,
                preparations::REQUEST_BYTES,
                preparations::RESPONSE_BYTES,
            ),
            Self::PreviewActive => (
                preparations::ACTIVE,
                preparations::REQUEST_BYTES,
                preparations::RESPONSE_BYTES,
            ),
            Self::PreviewHelperReadiness => (
                "preview_helper_readiness",
                offers::REQUEST_BYTES,
                offers::RESPONSE_BYTES,
            ),
            Self::PreviewReady => (
                "preview_helper_ready",
                offers::REQUEST_BYTES,
                offers::RESPONSE_BYTES,
            ),
            Self::PreviewRenew => (
                preview_helper::RENEW,
                preview_helper::REQUEST_BYTES,
                preview_helper::RESPONSE_BYTES,
            ),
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
            Self::PreviewHttp(_) | Self::PreviewSocket(_) => {
                sodashitsu_protocol::web_preview::http::MAX_NODES
            }
            _ => DEFAULT_NODES,
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
pub(super) enum CallError {
    Unsent,
    Transport,
    InvalidReply,
    Rejected(String),
}

pub(super) struct Socket {
    ws: WebSocketStream<Upgraded>,
    next: u32,
    #[cfg(test)]
    flush_pause: Option<(
        tokio::sync::oneshot::Sender<()>,
        tokio::sync::oneshot::Receiver<()>,
    )>,
}

impl Socket {
    pub(super) async fn connect(request: RequestBuilder, origin: &str) -> Result<Self, Failure> {
        let deadline = Instant::now() + OPEN_TIME;
        before_deadline(deadline, async {
            let key = generate_key();
            let response = request
                .header(header::ORIGIN, origin)
                .header(header::CONNECTION, "Upgrade")
                .header(header::UPGRADE, "websocket")
                .header(header::SEC_WEBSOCKET_VERSION, "13")
                .header(header::SEC_WEBSOCKET_PROTOCOL, PROTOCOL)
                .header(header::SEC_WEBSOCKET_KEY, &key)
                .send()
                .await
                .map_err(|_| client::network())?;
            if response.status() == StatusCode::UNAUTHORIZED {
                return Err(client::unauthorized());
            }
            if response.status() != StatusCode::SWITCHING_PROTOCOLS
                || !accepted_upgrade(response.headers(), &key)
            {
                return Err(client::network());
            }
            let io = response.upgrade().await.map_err(|_| client::network())?;
            let config = WebSocketConfig::default()
                .max_message_size(Some(MESSAGE_BYTES))
                .max_frame_size(Some(MESSAGE_BYTES));
            let mut socket = Self {
                ws: WebSocketStream::from_raw_socket(io, Role::Client, Some(config)).await,
                next: 1,
                #[cfg(test)]
                flush_pause: None,
            };
            let text = socket.next_text().await.map_err(|_| client::network())?;
            let welcome =
                parse(&text, SMALL_REQUEST_BYTES, DEFAULT_NODES).map_err(|_| client::network())?;
            if welcome.as_object().is_none_or(|fields| fields.len() != 2)
                || welcome["event"] != "welcome"
                || welcome["connection_id"]
                    .as_str()
                    .and_then(parse_id)
                    .is_none()
            {
                return Err(client::network());
            }
            Ok(socket)
        })
        .await
        .ok_or_else(client::network)?
    }

    pub(super) async fn call(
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
    pub(super) async fn call_with_start(
        &mut self,
        method: Method,
        params: Value,
        start_by: Instant,
        reply_by: Instant,
    ) -> Result<Option<Value>, CallError> {
        let max_nodes = method.max_nodes();
        let (method, request_bytes, reply_bytes) = method.wire();
        let id = self.next;
        let text = wire::encode(
            &json!({"id":id,"method":method,"params":params}),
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
        self.next = id.checked_add(1).ok_or(CallError::Unsent)?;
        Pin::new(&mut self.ws)
            .start_send(Message::Text(text.into()))
            .map_err(|_| CallError::Transport)?;
        // start_send may buffer the entire frame. Keep the original start
        // deadline across the flush, and treat any incomplete send as ambiguous.
        before_deadline(start_by, async {
            #[cfg(test)]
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
        before_deadline(reply_by, async {
            loop {
                let text = self.next_text().await?;
                if Instant::now() >= reply_by {
                    return Err(CallError::Transport);
                }
                if let Some(reply) = parse_reply(&text, id, reply_bytes, max_nodes)? {
                    return Ok(Some(reply));
                }
            }
        })
        .await
        .unwrap_or(Err(CallError::Transport))
    }

    async fn next_text(&mut self) -> Result<Utf8Bytes, CallError> {
        while let Some(message) = self.ws.next().await {
            match message.map_err(|_| CallError::Transport)? {
                Message::Text(text) => return Ok(text),
                Message::Ping(_) => self.ws.flush().await.map_err(|_| CallError::Transport)?,
                Message::Pong(_) => {}
                Message::Close(_) => return Err(CallError::Transport),
                Message::Binary(_) | Message::Frame(_) => return Err(CallError::InvalidReply),
            }
        }
        Err(CallError::Transport)
    }
}

fn accepted_upgrade(headers: &header::HeaderMap, key: &str) -> bool {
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
pub(super) mod tests;
