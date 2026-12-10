use super::*;
use crate::runtime::{
    bridge::mux::PhysicalWrite,
    http::preview_origin::{PreviewOrigin, RELAY_HEADER},
    lifecycle::Window,
    preview_stream::io::HandshakeIo,
    ws::{
        FRAME_BYTES, QUESTION_RESPONSE_BYTES, STATE_BYTES, TRANSFER_PARTS_PER_SECOND,
        file_relay_input, large_relay_input,
    },
};
use axum::extract::ws::{CloseFrame, Message, Utf8Bytes, WebSocket};
use futures_util::{Sink, SinkExt, Stream, StreamExt, future::poll_fn};
use sodashitsu_machines::control::{DROPPED_FILE_UPLOAD_CAPABILITY, PANE_QUESTIONS_CAPABILITY};
use tokio::sync::mpsc;
use tokio_tungstenite::{
    client_async_with_config,
    tungstenite::{
        Message as RemoteMessage,
        client::IntoClientRequest,
        protocol::{CloseFrame as RemoteClose, WebSocketConfig},
    },
};

const HANDSHAKE: Duration = Duration::from_secs(5);
const WRITE_TIMEOUT: Duration = Duration::from_secs(5);
const INPUT_BYTES: usize = 16 * 1024;
pub(in crate::runtime) const PROTOCOL: &str = "soda.v1";

pub(in crate::runtime) fn websocket_input_bytes(scope: &Scope) -> usize {
    use sodashitsu_protocol::agent_transfer::IMPORT_CHUNK_REQUEST_BYTES;
    let base = IMPORT_CHUNK_REQUEST_BYTES
        .max(sodashitsu_protocol::clipboard_image::remote::CHUNK_REQUEST_BYTES)
        .max(sodashitsu_protocol::web_preview::app_socket::WRITE_REQUEST_BYTES);
    let base = if scope
        .capabilities()
        .iter()
        .any(|cap| cap == DROPPED_FILE_UPLOAD_CAPABILITY)
    {
        base.max(sodashitsu_protocol::dropped_file::remote::CHUNK_REQUEST_BYTES)
    } else {
        base
    };
    if allows_questions(scope) {
        QUESTION_RESPONSE_BYTES.max(base)
    } else {
        base
    }
}

fn allows_questions(scope: &Scope) -> bool {
    scope
        .capabilities()
        .iter()
        .any(|cap| cap == PANE_QUESTIONS_CAPABILITY)
}

fn check_browser_input(text: &str, maximum: usize, allow_questions: bool) -> Result<Option<u32>> {
    if text.len() <= INPUT_BYTES {
        Ok(None)
    } else {
        large_relay_input(text, maximum, allow_questions)
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Lane {
    Terminal,
    Desktop,
    Cdp,
}

pub(in crate::runtime) struct Upgrade {
    job: Job,
    scope: Scope,
    caller: CallerGrant,
    origin: Option<PreviewOrigin>,
    lane: Lane,
}

impl Relay {
    pub fn prepare_websocket(
        self: &Arc<Self>,
        scope: Scope,
        caller: CallerGrant,
        origin: Option<PreviewOrigin>,
    ) -> Result<Upgrade> {
        self.prepare_lane(scope, caller, origin, Lane::Terminal)
    }
    pub fn prepare_desktop(self: &Arc<Self>, scope: Scope, caller: CallerGrant) -> Result<Upgrade> {
        self.prepare_lane(scope, caller, None, Lane::Desktop)
    }
    pub fn prepare_cdp(self: &Arc<Self>, scope: Scope, caller: CallerGrant) -> Result<Upgrade> {
        self.prepare_lane(scope, caller, None, Lane::Cdp)
    }
    fn prepare_lane(
        self: &Arc<Self>,
        scope: Scope,
        caller: CallerGrant,
        origin: Option<PreviewOrigin>,
        lane: Lane,
    ) -> Result<Upgrade> {
        self.check(&scope, &caller)?;
        let permit = self
            .slots
            .clone()
            .try_acquire_owned()
            .map_err(|_| Error::Busy)?;
        let job = Job {
            owner: self.clone(),
            permit: Some(permit),
            project_read_lease: None,
            // Ownership of B's stream begins only after the actual A upgrade.
            settled: true,
        };
        self.check(&scope, &caller)?;
        Ok(Upgrade {
            job,
            scope,
            caller,
            origin,
            lane,
        })
    }
}

impl Upgrade {
    pub async fn run(self, socket: WebSocket) {
        let Self {
            mut job,
            scope,
            caller,
            origin,
            lane,
        } = self;
        job.settled = false;
        let settled = websocket(&job.owner, scope, caller, socket, origin, lane).await;
        job.finish(settled);
    }
}

async fn websocket(
    owner: &Arc<Relay>,
    scope: Scope,
    caller: CallerGrant,
    socket: WebSocket,
    origin: Option<PreviewOrigin>,
    lane: Lane,
) -> bool {
    if owner.check(&scope, &caller).is_err() {
        return true;
    }
    let stream = match scope
        .begin_channel(
            &caller,
            match lane {
                Lane::Terminal => sodashitsu_machines::control::ChannelKind::Ws,
                Lane::Desktop => sodashitsu_machines::control::ChannelKind::Desktop,
                Lane::Cdp => sodashitsu_machines::control::ChannelKind::Cdp,
            },
        )
        .await
    {
        Ok(stream) => stream,
        Err(_) => return true,
    };
    let retired = stream.retired();
    let deadline = Instant::now() + HANDSHAKE;
    let upgraded = Arc::new(AtomicBool::new(false));
    let fence: Arc<SendFence> = {
        let owner = owner.clone();
        let scope = scope.clone();
        let caller = caller.clone();
        let handshake_current = {
            let upgraded = upgraded.clone();
            move || upgraded.load(Ordering::Acquire) || Instant::now() < deadline
        };
        Arc::new(SendFence {
            #[cfg(test)]
            after_data_check: Some(Box::new({
                let owner = owner.clone();
                move || {
                    let after = owner.after_data_check.lock().unwrap().take();
                    if let Some(after) = after {
                        after();
                    }
                }
            })),
            check: Box::new({
                let owner = owner.clone();
                let scope = scope.clone();
                let caller = caller.clone();
                let handshake_current = handshake_current.clone();
                move || handshake_current() && owner.check(&scope, &caller).is_ok()
            }),
            run_gate: None,
            physical_write: Some(PhysicalWrite {
                deadline: Some(scope.expires_at()),
                authorize: Box::new(move |poll| {
                    let stop = owner.stop.borrow();
                    if *stop {
                        return None;
                    }
                    scope.with_held_scope(&caller, || handshake_current().then(poll))
                }),
            }),
        })
    };
    let browser = BrowserAuthority {
        owner,
        scope: &scope,
        caller: &caller,
        write_deadline: std::sync::Mutex::new(None),
    };
    let mut boundary = Boundary { stream, fence };
    let result = match boundary.stream.install_send_fence(&boundary.fence) {
        Ok(()) => tokio::select! { biased;
            error = cancelled(owner, &scope, &caller, &Exchange::Http) => Err(error),
            result = exchange(&mut boundary, socket, deadline, &upgraded, browser, origin, lane) => result,
        },
        Err(error) => Err(error),
    };
    if result.is_err() {
        boundary.stream.abort_unsent();
    }
    drop(boundary);
    if retired.await {
        true
    } else {
        scope.physical_drained().await
    }
}

async fn flush_control<S, M>(
    sink: &mut S,
    authority: &(dyn Fn() -> bool + Send + Sync),
    deadline: Duration,
) -> Result<()>
where
    S: Sink<M> + Unpin,
{
    if !authority() {
        return Err(Error::Closed);
    }
    tokio::time::timeout(deadline, sink.flush())
        .await
        .map_err(|_| Error::Unavailable)?
        .map_err(|_| Error::Closed)
}

struct BrowserAuthority<'a> {
    owner: &'a Relay,
    scope: &'a Scope,
    caller: &'a CallerGrant,
    write_deadline: std::sync::Mutex<Option<Instant>>,
}

impl BrowserAuthority<'_> {
    fn poll<T>(
        &self,
        deadline: Option<Instant>,
        write: impl FnOnce() -> Poll<Result<T>>,
    ) -> Poll<Result<T>> {
        let stop = self.owner.stop.borrow();
        if *stop {
            return Poll::Ready(Err(Error::Closed));
        }
        self.scope
            .with_held_connection(self.caller, || {
                if deadline.is_some_and(|deadline| Instant::now() >= deadline) {
                    return Some(Poll::Ready(Err(Error::Unavailable)));
                }
                Some(write())
            })
            .unwrap_or(Poll::Ready(Err(Error::Closed)))
    }

    async fn read(
        &self,
        stream: &mut (impl Stream<Item = std::result::Result<Message, axum::Error>> + Unpin),
    ) -> Result<Message> {
        // Tungstenite can also flush queued output when reading control frames.
        poll_fn(|cx| {
            let deadline = *self.write_deadline.lock().map_err(|_| Error::Internal)?;
            self.poll(deadline, || {
                Pin::new(&mut *stream)
                    .poll_next(cx)
                    .map(|frame| frame.ok_or(Error::Closed)?.map_err(|_| Error::Closed))
            })
        })
        .await
    }

    async fn write<S: Sink<Message> + Unpin>(
        &self,
        sink: &mut S,
        mut message: Option<Message>,
    ) -> Result<()> {
        let deadline = Instant::now() + WRITE_TIMEOUT;
        *self.write_deadline.lock().map_err(|_| Error::Internal)? = Some(deadline);
        let result = tokio::time::timeout_at(deadline, async {
            if message.is_some() {
                poll_fn(|cx| {
                    self.poll(Some(deadline), || {
                        let mut sink = Pin::new(&mut *sink);
                        std::task::ready!(sink.as_mut().poll_ready(cx))
                            .map_err(|_| Error::Closed)?;
                        if Instant::now() >= deadline.min(self.scope.expires_at()) {
                            return Poll::Ready(Err(Error::Unavailable));
                        }
                        Poll::Ready(
                            sink.start_send(message.take().expect("one browser frame"))
                                .map_err(|_| Error::Closed),
                        )
                    })
                })
                .await?;
            }
            poll_fn(|cx| {
                self.poll(Some(deadline), || {
                    Pin::new(&mut *sink)
                        .poll_flush(cx)
                        .map_err(|_| Error::Closed)
                })
            })
            .await
        })
        .await;
        *self.write_deadline.lock().map_err(|_| Error::Internal)? = None;
        result.map_err(|_| Error::Unavailable)?
    }
}

enum Downstream {
    Remote(RemoteMessage),
    InvalidChunk(u32),
}

async fn next_downstream(
    remote: &mut (
             impl Stream<
        Item = std::result::Result<RemoteMessage, tokio_tungstenite::tungstenite::Error>,
    > + Unpin
         ),
    rejected: &mut mpsc::Receiver<u32>,
    remote_first: &mut bool,
) -> Result<Downstream> {
    let physical = async {
        remote
            .next()
            .await
            .ok_or(Error::Closed)?
            .map(Downstream::Remote)
            .map_err(|_| Error::Closed)
    };
    let local = async {
        rejected
            .recv()
            .await
            .map(Downstream::InvalidChunk)
            .ok_or(Error::Closed)
    };
    let result = if *remote_first {
        tokio::select! { biased; value = physical => value, value = local => value }
    } else {
        tokio::select! { biased; value = local => value, value = physical => value }
    }?;
    *remote_first = matches!(result, Downstream::InvalidChunk(_));
    Ok(result)
}

pub(super) fn peer_request(origin: Option<PreviewOrigin>) -> Result<axum::http::Request<()>> {
    let mut request = "ws://machine.invalid/api/v1/ws"
        .into_client_request()
        .map_err(|_| Error::Internal)?;
    request.headers_mut().insert(
        header::SEC_WEBSOCKET_PROTOCOL,
        axum::http::HeaderValue::from_static(PROTOCOL),
    );
    if let Some(origin) = origin {
        request
            .headers_mut()
            .insert(RELAY_HEADER, origin.into_header());
    }
    Ok(request)
}

pub(super) fn accept_upgrade(headers: &HeaderMap, authority: &SendFence) -> Result<()> {
    let mut protocol = headers.get_all(header::SEC_WEBSOCKET_PROTOCOL).iter();
    if protocol.next().map(|p| p.as_bytes()) != Some(PROTOCOL.as_bytes())
        || protocol.next().is_some()
        || !valid_header_budget(headers)
        || headers.contains_key(header::SEC_WEBSOCKET_EXTENSIONS)
        || !(authority.check)()
    {
        return Err(Error::InvalidInput);
    }
    Ok(())
}

async fn exchange(
    boundary: &mut Boundary,
    socket: WebSocket,
    deadline: Instant,
    upgraded: &AtomicBool,
    browser: BrowserAuthority<'_>,
    origin: Option<PreviewOrigin>,
    lane: Lane,
) -> Result<()> {
    let request = if lane == Lane::Terminal {
        peer_request(origin)?
    } else {
        let path = if lane == Lane::Cdp {
            "ws://machine.invalid/api/v1/cdp-view"
        } else {
            "ws://machine.invalid/api/v1/desktop-share"
        };
        let mut request = path.into_client_request().map_err(|_| Error::Internal)?;
        request.headers_mut().insert(
            header::SEC_WEBSOCKET_PROTOCOL,
            axum::http::HeaderValue::from_static(PROTOCOL),
        );
        request
    };
    let browser_input_bytes = if lane == Lane::Desktop {
        sodashitsu_protocol::desktop_view::CLIPBOARD_BYTES
    } else if lane == Lane::Cdp {
        sodashitsu_protocol::desktop_cdp::VIEWER_BYTES
    } else {
        websocket_input_bytes(browser.scope)
    };
    let browser_questions = allows_questions(browser.scope);
    let browser_files = browser
        .scope
        .capabilities()
        .iter()
        .any(|cap| cap == DROPPED_FILE_UPLOAD_CAPABILITY);
    let config = WebSocketConfig::default()
        .read_buffer_size(4096)
        .write_buffer_size(0)
        .max_write_buffer_size(browser_input_bytes + 8192)
        .max_message_size(Some(if lane == Lane::Desktop {
            sodashitsu_protocol::desktop_view::JPEG_BYTES
                + sodashitsu_protocol::desktop_view::HEADER_BYTES
                + 2
        } else if lane == Lane::Cdp {
            sodashitsu_protocol::desktop_cdp::WS_BYTES
        } else {
            STATE_BYTES
        }))
        .max_frame_size(Some(if lane == Lane::Desktop {
            sodashitsu_protocol::desktop_view::JPEG_BYTES
                + sodashitsu_protocol::desktop_view::HEADER_BYTES
                + 2
        } else if lane == Lane::Cdp {
            sodashitsu_protocol::desktop_cdp::WS_BYTES
        } else {
            STATE_BYTES
        }));
    let authority = boundary.fence.clone();
    let io = HandshakeIo::new(&mut *boundary, HEADER_BYTES);
    let connection = client_async_with_config(request, io, Some(config));
    let (mut remote, response) = tokio::time::timeout_at(deadline, connection)
        .await
        .map_err(|_| Error::Unavailable)?
        .map_err(|_| Error::Unavailable)?;
    accept_upgrade(response.headers(), &authority)?;
    remote.get_mut().established();
    upgraded.store(true, Ordering::Release);
    let (mut browser_send, mut browser_read) = socket.split();
    let (mut remote_send, mut remote_read) = remote.split();
    let (browser_closing, mut browser_close) = oneshot::channel();
    let (remote_closing, mut remote_close) = oneshot::channel();
    // Each sink is owned by one direction. Ping only signals that direction
    // to flush the automatic Pong; repeated pending signals coalesce.
    let (browser_ping, mut flush_browser) = watch::channel(());
    let (remote_ping, mut flush_remote) = watch::channel(());
    // Only the downstream task writes browser responses, including local
    // rejections. Keep one pending ID and no untrusted chunk body.
    let (reject_chunk, mut rejected_chunks) = mpsc::channel::<u32>(1);
    let up = async {
        let mut invalid_parts = Window::new();
        loop {
            let message = tokio::select! { biased;
                _ = &mut remote_close => {
                    return flush_control(&mut remote_send, authority.check.as_ref(), WRITE_TIMEOUT).await;
                }
                changed = flush_remote.changed() => {
                    changed.map_err(|_| Error::Closed)?;
                    flush_control(&mut remote_send, authority.check.as_ref(), WRITE_TIMEOUT).await?;
                    continue;
                }
                message = browser.read(&mut browser_read) => message?,
            };
            let message = match message {
                Message::Text(text) => {
                    if lane == Lane::Desktop {
                        sodashitsu_protocol::desktop_view::ViewerMessage::parse(text.as_bytes())
                            .map_err(|_| Error::InvalidInput)?;
                    } else if lane == Lane::Cdp {
                        sodashitsu_protocol::desktop_cdp::Viewer::parse(text.as_bytes())
                            .map_err(|_| Error::InvalidInput)?;
                    } else if let Some(id) =
                        match file_relay_input(&text, browser_input_bytes, browser_files)? {
                            Some(result) => result,
                            None => {
                                check_browser_input(&text, browser_input_bytes, browser_questions)?
                            }
                        }
                    {
                        if !invalid_parts.take(TRANSFER_PARTS_PER_SECOND) {
                            return Err(Error::ResourceLimit);
                        }
                        tokio::time::timeout(WRITE_TIMEOUT, reject_chunk.send(id))
                            .await
                            .map_err(|_| Error::Unavailable)?
                            .map_err(|_| Error::Closed)?;
                        continue;
                    }
                    RemoteMessage::Text(text.as_str().into())
                }
                Message::Close(frame) => RemoteMessage::Close(frame.map(|frame| RemoteClose {
                    code: frame.code.into(),
                    reason: frame.reason.as_str().into(),
                })),
                Message::Ping(_) => {
                    browser_ping.send_replace(());
                    tokio::task::yield_now().await;
                    continue;
                }
                Message::Pong(_) => continue,
                Message::Binary(_) => return Err(Error::InvalidInput),
            };
            if !(authority.check)() {
                return Err(Error::Closed);
            }
            let closing = matches!(message, RemoteMessage::Close(_));
            tokio::time::timeout(WRITE_TIMEOUT, remote_send.send(message))
                .await
                .map_err(|_| Error::Unavailable)?
                .map_err(|_| Error::Closed)?;
            if closing {
                let _ = browser_closing.send(());
                tokio::time::sleep(WRITE_TIMEOUT).await;
                return Err(Error::Unavailable);
            }
        }
    };
    let down = async {
        let mut remote_first = false;
        loop {
            let message = tokio::select! { biased;
                _ = &mut browser_close => {
                    return browser.write(&mut browser_send, None).await;
                }
                changed = flush_browser.changed() => {
                    changed.map_err(|_| Error::Closed)?;
                    browser.write(&mut browser_send, None).await?;
                    continue;
                }
                next = next_downstream(&mut remote_read, &mut rejected_chunks, &mut remote_first) => next?,
            };
            let message = match message {
                Downstream::Remote(message) => message,
                Downstream::InvalidChunk(id) => {
                    if !(authority.check)() {
                        return Err(Error::Closed);
                    }
                    let reply = serde_json::json!({"id":id,"error":{"code":"invalid_request"}});
                    browser
                        .write(
                            &mut browser_send,
                            Some(Message::Text(reply.to_string().into())),
                        )
                        .await?;
                    continue;
                }
            };
            let message = match message {
                // Native text includes state documents as well as terminal
                // frames, whose smaller per-frame limit is enforced by B.
                RemoteMessage::Text(text)
                    if lane == Lane::Terminal
                        || lane == Lane::Desktop
                            && (text.len() <= sodashitsu_protocol::desktop_view::CONTROL_BYTES
                                || sodashitsu_protocol::desktop_view::ClipboardResult::parse(
                                    text.as_bytes(),
                                )
                                .is_ok())
                        || lane == Lane::Cdp
                            && text.len() <= sodashitsu_protocol::desktop_cdp::WS_BYTES =>
                {
                    Message::Text(
                        Utf8Bytes::try_from(Bytes::from(text)).map_err(|_| Error::InvalidInput)?,
                    )
                }
                RemoteMessage::Text(_) => return Err(Error::ObservationLimit),
                RemoteMessage::Binary(bytes)
                    if lane != Lane::Cdp
                        && bytes.len()
                            <= if lane == Lane::Desktop {
                                sodashitsu_protocol::desktop_view::JPEG_BYTES
                                    + sodashitsu_protocol::desktop_view::HEADER_BYTES
                                    + 2
                            } else {
                                FRAME_BYTES
                            } =>
                {
                    Message::Binary(bytes)
                }
                RemoteMessage::Binary(_) => return Err(Error::ObservationLimit),
                RemoteMessage::Close(frame) => Message::Close(frame.map(|frame| CloseFrame {
                    code: frame.code.into(),
                    reason: frame.reason.as_str().into(),
                })),
                RemoteMessage::Ping(_) => {
                    remote_ping.send_replace(());
                    tokio::task::yield_now().await;
                    continue;
                }
                RemoteMessage::Pong(_) => continue,
                RemoteMessage::Frame(_) => return Err(Error::InvalidInput),
            };
            if !(authority.check)() {
                return Err(Error::Closed);
            }
            #[cfg(test)]
            {
                let after = browser.owner.after_browser_check.lock().unwrap().take();
                if let Some(after) = after {
                    after();
                }
            }
            let closing = matches!(message, Message::Close(_));
            browser.write(&mut browser_send, Some(message)).await?;
            if closing {
                let _ = remote_closing.send(());
                tokio::time::sleep(WRITE_TIMEOUT).await;
                return Err(Error::Unavailable);
            }
        }
    };
    tokio::select! { biased; result = up => result, result = down => result }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    #[test]
    fn preview_http_large_relay_admits_only_typed_begin_and_write() {
        use base64::{Engine, engine::general_purpose::STANDARD};
        use sodashitsu_protocol::web_preview::http::{CHUNK_BYTES, LARGE_REQUEST_BYTES};
        let stream_id = uuid::Uuid::new_v4();
        let mut request = serde_json::json!({
            "id": 37,
            "method": "preview_http_write",
            "params": {"stream_id": stream_id, "data": STANDARD.encode(vec![0; CHUNK_BYTES]), "end": true},
        });
        let maximum = QUESTION_RESPONSE_BYTES
            .max(sodashitsu_protocol::agent_transfer::IMPORT_CHUNK_REQUEST_BYTES);
        let mut message = request.to_string();
        assert!(message.len() > INPUT_BYTES && message.len() <= LARGE_REQUEST_BYTES);
        assert_eq!(check_browser_input(&message, maximum, false).unwrap(), None);

        request["params"]["data"] = serde_json::json!(STANDARD.encode(vec![0; CHUNK_BYTES + 1]));
        assert_eq!(
            check_browser_input(&request.to_string(), maximum, false).unwrap(),
            Some(37)
        );
        for method in [
            "pane_input",
            "state_read",
            "preview_http_read",
            "preview_http_cancel",
        ] {
            request["method"] = serde_json::json!(method);
            assert!(check_browser_input(&request.to_string(), maximum, false).is_err());
        }
        message.extend(std::iter::repeat_n(
            ' ',
            LARGE_REQUEST_BYTES + 1 - message.len(),
        ));
        assert!(check_browser_input(&message, maximum, false).is_err());
    }

    #[test]
    fn preview_app_socket_large_relay_checks_the_specific_typed_write() {
        use base64::{Engine, engine::general_purpose::STANDARD};
        use sodashitsu_protocol::web_preview::app_socket::{MESSAGE_BYTES, WRITE_REQUEST_BYTES};
        let mut request = serde_json::json!({
            "id":38,
            "method":"preview_ws_write",
            "params":{"stream_id":uuid::Uuid::new_v4(),"binary":true,"data":STANDARD.encode(vec![0;MESSAGE_BYTES])},
        });
        assert_eq!(
            check_browser_input(&request.to_string(), WRITE_REQUEST_BYTES, false).unwrap(),
            None
        );
        request["params"]["data"] = serde_json::json!(STANDARD.encode(vec![0; MESSAGE_BYTES + 1]));
        assert_eq!(
            check_browser_input(&request.to_string(), WRITE_REQUEST_BYTES, false).unwrap(),
            Some(38)
        );
        for other in [
            "preview_ws_read",
            "preview_http_write",
            "pane_input",
            "state_read",
        ] {
            request["method"] = serde_json::json!(other);
            assert!(check_browser_input(&request.to_string(), WRITE_REQUEST_BYTES, false).is_err());
        }
    }

    #[test]
    fn clipboard_chunk_is_the_only_large_clipboard_command_and_keeps_b_correlation() {
        use base64::{Engine, engine::general_purpose::STANDARD};
        use serde_json::json;
        use sodashitsu_protocol::clipboard_image::remote::{CHUNK_BYTES, CHUNK_REQUEST_BYTES};

        let transfer = sodashitsu_domain::new_id().unwrap();
        let mut part = json!({
            "id": 7, "method": "clipboard_image_chunk",
            "params": {"transfer_id":transfer,"offset":0,"data":STANDARD.encode(vec![0; CHUNK_BYTES])}
        });
        assert_eq!(
            check_browser_input(&part.to_string(), CHUNK_REQUEST_BYTES, false),
            Ok(None)
        );
        part["params"]["offset"] = json!("wrong");
        assert_eq!(
            check_browser_input(&part.to_string(), CHUNK_REQUEST_BYTES, false),
            Ok(None)
        );
        part["params"]["transfer_id"] = json!(uuid::Uuid::nil());
        assert_eq!(
            check_browser_input(&part.to_string(), CHUNK_REQUEST_BYTES, false),
            Ok(Some(7))
        );
        part["params"]["transfer_id"] = json!(transfer);
        for method in [
            "clipboard_image_begin",
            "clipboard_image_commit",
            "clipboard_image_cancel",
        ] {
            part["method"] = json!(method);
            assert_eq!(
                check_browser_input(&part.to_string(), CHUNK_REQUEST_BYTES, false),
                Err(Error::InvalidInput)
            );
        }
        part["method"] = json!("clipboard_image_chunk");
        part["id"] = json!(0);
        assert_eq!(
            check_browser_input(&part.to_string(), CHUNK_REQUEST_BYTES, false),
            Err(Error::InvalidInput)
        );
        part["id"] = json!(7);
        let oversized = format!("{}{}", part, " ".repeat(CHUNK_REQUEST_BYTES));
        assert_eq!(
            check_browser_input(&oversized, CHUNK_REQUEST_BYTES, false),
            Err(Error::InvalidInput)
        );
    }

    #[tokio::test]
    async fn preview_origin_peer_upgrade_uses_only_the_checked_public_origin() {
        let fixture = crate::runtime::http::AgentHttpFixture::new().await;
        let shared = &fixture.server.shared;
        let origin = &shared.access.origin;
        let mut public = axum::http::HeaderMap::new();
        public.insert(
            RELAY_HEADER,
            axum::http::HeaderValue::from_static("https://forged.test"),
        );
        let peer = |headers: &axum::http::HeaderMap| {
            peer_request(PreviewOrigin::from_public(headers, shared)).unwrap()
        };
        assert!(!peer(&public).headers().contains_key(RELAY_HEADER));
        public.insert(
            header::ORIGIN,
            axum::http::HeaderValue::from_static("https://unlisted.test"),
        );
        assert!(!peer(&public).headers().contains_key(RELAY_HEADER));
        public.insert(
            header::ORIGIN,
            axum::http::HeaderValue::from_str(origin).unwrap(),
        );
        let peer = peer(&public);
        assert_eq!(peer.headers()[RELAY_HEADER], origin.as_str());
        assert_eq!(peer.uri().host(), Some("machine.invalid"));
        assert!(!peer.headers().contains_key(header::ORIGIN));
        public.append(
            header::ORIGIN,
            axum::http::HeaderValue::from_str(origin).unwrap(),
        );
        assert!(PreviewOrigin::from_public(&public, shared).is_none());
        fixture.finish().await;
    }

    #[tokio::test]
    async fn browser_read_cannot_flush_output_after_the_shared_write_deadline() {
        use crate::runtime::{
            bridge::test_client,
            http::AgentHttpFixture,
            machines::{link, scope::Epoch},
        };

        let a = AgentHttpFixture::new().await;
        let b = AgentHttpFixture::new().await;
        let grant = CallerGrant::new(
            a.server.shared.auth.clone(),
            a.server.shared.clients.clone(),
            a.secret(),
        )
        .unwrap();
        let (peer, caps, nonce, mux, wire, incoming) =
            test_client::attach(b.config.state_dir.clone())
                .await
                .unwrap();
        let (link, mut wire) = link::start_wire(peer, caps, nonce, mux, wire, incoming).unwrap();
        let service = a.server.shared.machines.get().unwrap();
        let epoch = Epoch::new(sodashitsu_domain::new_id().unwrap()).unwrap();
        let scope = service
            .scopes
            .open(&grant, &epoch, link.clone())
            .await
            .unwrap();
        {
            let browser = BrowserAuthority {
                owner: &service.relay,
                scope: &scope,
                caller: &grant,
                write_deadline: std::sync::Mutex::new(None),
            };
            tokio::time::pause();
            let mut sink =
                futures_util::sink::unfold((), |(), _| std::future::pending::<Result<()>>());
            let mut write = std::pin::pin!(
                browser.write(&mut sink, Some(Message::Text("pending form".into())))
            );
            assert!(futures_util::poll!(&mut write).is_pending());
            tokio::time::advance(WRITE_TIMEOUT + Duration::from_millis(1)).await;
            assert!(scope.check(&grant).is_ok());
            let mut input = futures_util::stream::iter([Ok(Message::Ping(vec![7].into()))]);
            assert!(matches!(
                browser.read(&mut input).await,
                Err(Error::Unavailable)
            ));
            assert!(
                matches!(input.next().await, Some(Ok(Message::Ping(bytes))) if bytes.as_ref() == [7])
            );
            assert_eq!(write.await, Err(Error::Unavailable));
            tokio::time::resume();
        }
        a.finish().await;
        link.stop();
        assert!(wire.wait().await.complete);
        b.finish().await;
    }

    #[tokio::test]
    async fn relay_delivers_a_ready_remote_response_between_refilled_local_errors() {
        let (send, mut rejected) = mpsc::channel(1);
        let mut remote = futures_util::stream::iter([Ok(RemoteMessage::Text("B response".into()))]);
        let mut remote_first = false;
        send.try_send(1).unwrap();
        assert!(matches!(
            next_downstream(&mut remote, &mut rejected, &mut remote_first).await,
            Ok(Downstream::InvalidChunk(1))
        ));

        // A new local reply is queued while the existing B reply is still
        // ready. The second local reply cannot take precedence over B.
        send.try_send(2).unwrap();
        assert!(matches!(
            next_downstream(&mut remote, &mut rejected, &mut remote_first).await,
            Ok(Downstream::Remote(RemoteMessage::Text(text))) if text.as_str() == "B response"
        ));
        assert!(matches!(
            next_downstream(&mut remote, &mut rejected, &mut remote_first).await,
            Ok(Downstream::InvalidChunk(2))
        ));
    }

    #[test]
    fn relayed_uploads_accept_only_valid_large_chunks() {
        use base64::{Engine as _, engine::general_purpose::STANDARD};
        use serde_json::json;
        use sodashitsu_protocol::agent_transfer::{CHUNK_BYTES, IMPORT_CHUNK_REQUEST_BYTES};

        let piece = STANDARD.encode(vec![0xff; CHUNK_BYTES]);
        let id = "11111111-1111-4111-8111-111111111111";
        let good =
            json!({"id":1,"method":"work_import_chunk","params":{"id":id,"offset":0,"data":piece}});
        let text = good.to_string();
        assert!(text.len() > INPUT_BYTES);
        for (maximum, questions) in [
            (IMPORT_CHUNK_REQUEST_BYTES, false),
            (
                IMPORT_CHUNK_REQUEST_BYTES.max(QUESTION_RESPONSE_BYTES),
                true,
            ),
        ] {
            assert_eq!(check_browser_input(&text, maximum, questions), Ok(None));
            let mut wrong = good.clone();
            wrong["method"] = json!("ping");
            assert_eq!(
                check_browser_input(&wrong.to_string(), maximum, questions),
                Err(Error::InvalidInput)
            );
            let mut wrong = good.clone();
            wrong["params"]["memory"] = json!("../MEMORY.md");
            assert_eq!(
                check_browser_input(&wrong.to_string(), maximum, questions),
                Ok(Some(1))
            );
            let mut wrong = good.clone();
            wrong["params"]["data"] = json!(STANDARD.encode(vec![0xff; CHUNK_BYTES + 1]));
            assert_eq!(
                check_browser_input(&wrong.to_string(), maximum, questions),
                Ok(Some(1))
            );
            let padded = format!("{}{}", " ".repeat(IMPORT_CHUNK_REQUEST_BYTES), text);
            assert_eq!(
                check_browser_input(&padded, maximum, questions),
                Err(Error::InvalidInput)
            );
        }
    }

    #[tokio::test]
    async fn websocket_peer_header_budget_applies_before_native_frames() {
        let (mut peer, stream) = tokio::io::duplex(HEADER_BYTES + 16);
        peer.write_all(&vec![b'x'; HEADER_BYTES + 1]).await.unwrap();
        let mut bounded = HandshakeIo::new(stream, HEADER_BYTES);
        let mut bytes = vec![];
        let error = tokio::time::timeout(Duration::from_secs(1), bounded.read_to_end(&mut bytes))
            .await
            .unwrap()
            .unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::InvalidData);
        assert_eq!(bytes.len(), HEADER_BYTES);
        bounded.established();
        assert_eq!(bounded.read_u8().await.unwrap(), b'x');
    }
    #[tokio::test]
    async fn automatic_pong_cannot_keep_a_blocked_socket_past_the_write_deadline() {
        use tokio_tungstenite::{WebSocketStream, tungstenite::protocol::Role};

        let (one, two) = tokio::io::duplex(16);
        let mut sender = WebSocketStream::from_raw_socket(one, Role::Client, None).await;
        let mut receiver = WebSocketStream::from_raw_socket(two, Role::Server, None).await;
        let (sent, observed) = tokio::join!(
            sender.send(RemoteMessage::Ping(Bytes::from(vec![9; 64]))),
            receiver.next()
        );
        assert!(sent.is_ok() && matches!(observed, Some(Ok(RemoteMessage::Ping(_)))));
        // The peer does not read; the automatically queued Pong fills the
        // socket partway through writing and remains blocked.
        let result = tokio::time::timeout(
            Duration::from_secs(1),
            flush_control(&mut receiver, &|| true, Duration::from_millis(40)),
        )
        .await;
        assert_eq!(result.unwrap(), Err(Error::Unavailable));
    }
}
