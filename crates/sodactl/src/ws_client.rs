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
    web_preview::helper as preview_helper,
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

pub(super) enum Method {
    ExportStart,
    ExportRead,
    ImportStart,
    ImportChunk,
    ImportFinish,
    ImportInstall,
    PreviewAttach,
    PreviewRenew,
}

impl Method {
    fn wire(&self) -> (&'static str, usize, usize) {
        match self {
            Self::PreviewAttach => (
                preview_helper::ATTACH,
                preview_helper::REQUEST_BYTES,
                preview_helper::RESPONSE_BYTES,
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
            };
            let text = socket.next_text().await.map_err(|_| client::network())?;
            let welcome = parse(&text, SMALL_REQUEST_BYTES).map_err(|_| client::network())?;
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
        let (method, request_bytes, reply_bytes) = method.wire();
        let id = self.next;
        let text = wire::encode(
            &json!({"id":id,"method":method,"params":params}),
            Limits {
                output_bytes: request_bytes,
                ..Limits::default()
            },
        )
        .map_err(|_| CallError::Unsent)?;
        if Instant::now() >= deadline {
            return Err(CallError::Unsent);
        }
        self.next = id.checked_add(1).ok_or(CallError::Unsent)?;
        let mut attempted = false;
        let outcome = before_deadline(deadline, async {
            poll_fn(|task| Pin::new(&mut self.ws).poll_ready(task))
                .await
                .map_err(|_| CallError::Unsent)?;
            if Instant::now() >= deadline {
                return Err(CallError::Unsent);
            }
            attempted = true;
            Pin::new(&mut self.ws)
                .start_send(Message::Text(text.into()))
                .map_err(|_| CallError::Transport)?;
            poll_fn(|task| {
                if Instant::now() >= deadline {
                    return Poll::Ready(Err(CallError::Transport));
                }
                Pin::new(&mut self.ws)
                    .poll_flush(task)
                    .map_err(|_| CallError::Transport)
            })
            .await?;
            loop {
                let text = self.next_text().await?;
                if Instant::now() >= deadline {
                    return Err(CallError::Transport);
                }
                if let Some(reply) = parse_reply(&text, id, reply_bytes)? {
                    return Ok(reply);
                }
            }
        })
        .await;
        outcome.unwrap_or(Err(if attempted {
            CallError::Transport
        } else {
            CallError::Unsent
        }))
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

fn parse(text: &str, limit: usize) -> Result<Value, CallError> {
    wire::parse(
        text.as_bytes(),
        Limits {
            input_bytes: limit,
            max_depth: 12,
            max_nodes: 512,
            ..Limits::default()
        },
    )
    .map_err(|_| CallError::InvalidReply)
}

fn parse_reply(text: &str, expected: u32, maximum: usize) -> Result<Option<Value>, CallError> {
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
    let Value::Object(mut fields) = parse(text, maximum)? else {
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
