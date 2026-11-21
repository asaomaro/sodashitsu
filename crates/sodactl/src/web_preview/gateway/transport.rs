mod actor;
mod headers;

use super::{
    App, AppContext, AppRoute, Reply, access::Access, cancelled, common_headers, local, navigation,
};
use crate::ws_client::{CallError, Method, Socket};
use actor::Stream;
use base64::{Engine as _, engine::general_purpose::STANDARD};
use futures_util::{SinkExt, StreamExt};
use http_body_util::{BodyExt, StreamBody};
use hyper::{
    Request, Response, StatusCode,
    body::{Bytes, Frame, Incoming},
    header,
};
use hyper_util::rt::TokioIo;
use serde_json::{Value, json};
use sodashitsu_protocol::{
    pane_invocation::parse_id,
    web_preview::{app_socket, helper::Lease, http},
};
use std::{io, sync::Arc, time::Duration};
use tokio::{
    sync::{OwnedSemaphorePermit, mpsc, oneshot, watch},
    time::{Instant, sleep},
};
use tokio_tungstenite::{
    WebSocketStream,
    tungstenite::{
        Message,
        handshake::server::create_response,
        protocol::{Role, WebSocketConfig},
    },
};
use uuid::Uuid;

pub(in crate::web_preview) use actor::Control;

const HTTP_LIMIT: Duration = Duration::from_secs(120);
const HTTP_WAIT: Duration = Duration::from_millis(25);
const WS_WAIT: Duration = Duration::from_millis(50);

pub(in crate::web_preview) struct Transport {
    pub(in crate::web_preview) control: Control,
    pub(in crate::web_preview) lease: Lease,
    pub(in crate::web_preview) request_id: Uuid,
    #[cfg(test)]
    pub(in crate::web_preview) request_timeout: Option<Duration>,
}

impl App for Transport {
    async fn serve(&self, request: Request<Incoming>, context: AppContext) -> Reply {
        let http = matches!(context.route, AppRoute::Http(_));
        let mut reply = match context.route {
            AppRoute::Http(ref path) => self.http(request, path.clone(), context).await,
            AppRoute::Socket(ref path) => self.websocket(request, path.clone(), context).await,
        }
        .unwrap_or_else(|error| local(status(error), Bytes::new()));
        if http {
            // The cutoff owns the application exchange until Hyper closes the socket.
            reply.headers_mut().insert(
                header::CONNECTION,
                header::HeaderValue::from_static("close"),
            );
        }
        reply
    }
}

fn invalid() -> CallError {
    CallError::InvalidReply
}

fn result_error() -> io::Error {
    io::Error::other("preview transfer ended")
}

fn status(error: CallError) -> StatusCode {
    match error {
        CallError::Rejected(code) if code == "capacity" => StatusCode::TOO_MANY_REQUESTS,
        CallError::Rejected(code) if code == "input" => StatusCode::BAD_REQUEST,
        _ => StatusCode::BAD_GATEWAY,
    }
}

impl Transport {
    async fn http(
        &self,
        mut request: Request<Incoming>,
        path: http::Path,
        context: AppContext,
    ) -> Result<Reply, CallError> {
        let limit = HTTP_LIMIT;
        #[cfg(test)]
        let limit = self.request_timeout.unwrap_or(limit);
        let deadline = Instant::now() + limit;
        context.deadline.send_replace(Some(deadline));
        let verb = http::Verb::parse(request.method().as_str()).ok_or_else(invalid)?;
        let navigation_id =
            navigation::take_referer(&mut request, context.access.endpoint().origin());
        let request_headers = headers::for_upstream(request.headers()).ok_or_else(invalid)?;
        let mut stop = context.stop;
        let mut stream = tokio::select! {
            biased;
            _ = cancelled(&mut stop) => return Err(CallError::Unsent),
            _ = tokio::time::sleep_until(deadline) => return Err(CallError::Unsent),
            result = self.control.begin(Kind::Http, json!({
                "request_id": self.request_id, "viewer_id": self.lease.viewer_id, "helper_id": self.lease.helper_id,
                "method": verb.as_str(), "path": path.as_str(), "headers": request_headers,
            }), Some(deadline)) => result?.0,
        };
        // The receiver drops when Hyper abandons the response, even while the input is stalled.
        let (response, received) = oneshot::channel();
        let exchange = HttpExchange {
            deadline,
            physical_deadline: context.deadline,
            access: context.access,
            navigation: context.navigation,
            navigation_id,
            path,
            verb,
        };
        tokio::spawn(async move {
            let app_slot = Arc::new(context.permit);
            let mut response = Some(response);
            let mut output = None;
            let upload = upload(request.into_body(), &stream);
            let forward = http_response(
                &stream,
                &exchange,
                &mut response,
                app_slot.clone(),
                &mut output,
            );
            let lifetime = async {
                tokio::pin!(upload, forward);
                tokio::select! {
                    result = &mut upload => {
                        result?;
                        forward.await
                    }
                    result = &mut forward => result,
                }
            };
            let result = tokio::select! {
                biased;
                _ = cancelled(&mut stop) => Err(CallError::Unsent),
                result = lifetime => result,
            };
            if result.is_ok() {
                stream.finish();
            }
            if let Some(output) = output {
                let _ = output.end.send(result.map_err(|_| result_error()));
            } else if let (Some(response), Err(error)) = (response, result) {
                let _ = response.send(Err(error));
            }
        });
        received.await.map_err(|_| CallError::Transport)?
    }

    async fn websocket(
        &self,
        mut request: Request<Incoming>,
        path: http::Path,
        context: AppContext,
    ) -> Result<Reply, CallError> {
        navigation::take_referer(&mut request, context.access.endpoint().origin());
        let handshake = Request::builder()
            .method(request.method().clone())
            .version(request.version())
            .body(())
            .map_err(|_| invalid())?;
        let protocols = headers::protocols(request.headers()).ok_or_else(invalid)?;
        let mut handshake = handshake;
        *handshake.headers_mut() = request.headers().clone();
        let Ok(handshake) = create_response(&handshake) else {
            return Ok(local(StatusCode::BAD_REQUEST, Bytes::new()));
        };
        let request_headers = headers::for_upstream(request.headers()).ok_or_else(invalid)?;
        let mut stop = context.stop;
        let (stream, protocol) = tokio::select! {
            biased;
            _ = cancelled(&mut stop) => return Err(CallError::Unsent),
            result = self.control.begin(Kind::WebSocket, json!({
                "request_id": self.request_id, "viewer_id": self.lease.viewer_id, "helper_id": self.lease.helper_id,
                "path": path.as_str(), "headers": request_headers, "protocols": protocols.names(),
            }), None) => result?,
        };
        let protocol = protocol.ok_or_else(invalid)?;
        let (mut parts, ()) = handshake.into_parts();
        if !protocol.is_empty() {
            if !protocols.names().contains(&protocol) {
                return Err(invalid());
            }
            parts.headers.insert(
                header::SEC_WEBSOCKET_PROTOCOL,
                protocol.parse().map_err(|_| invalid())?,
            );
        }
        common_headers(&mut parts.headers);
        let upgrade = hyper::upgrade::on(&mut request);
        tokio::spawn(async move {
            let _app_slot = context.permit;
            let task = async {
                let socket = upgrade.await.map_err(|_| CallError::Transport)?;
                let config = WebSocketConfig::default()
                    .max_frame_size(Some(app_socket::MESSAGE_BYTES))
                    .max_message_size(Some(app_socket::MESSAGE_BYTES));
                let websocket = WebSocketStream::from_raw_socket(
                    TokioIo::new(socket),
                    Role::Server,
                    Some(config),
                )
                .await;
                pipe_socket(websocket, &stream).await
            };
            tokio::select! {
                biased;
                _ = cancelled(&mut stop) => {}
                _ = task => {}
            }
        });
        let (_, body) = local(StatusCode::SWITCHING_PROTOCOLS, Bytes::new()).into_parts();
        Ok(Response::from_parts(parts, body))
    }
}

async fn upload(mut incoming: Incoming, stream: &Stream) -> Result<(), CallError> {
    let mut total = 0;
    while let Some(frame) = incoming.frame().await {
        let frame = frame.map_err(|_| CallError::Unsent)?;
        if let Some(data) = frame.data_ref() {
            total += data.len() as u64;
            if total > http::UPLOAD_BYTES {
                return Err(CallError::Rejected("input".into()));
            }
            for part in data.chunks(http::CHUNK_BYTES) {
                stream.write_http(part, false).await?;
            }
        }
    }
    stream.write_http(&[], true).await
}

#[derive(Clone, Copy)]
enum Kind {
    Http,
    WebSocket,
}

enum HttpPart {
    Wait,
    Head(StatusCode, http::Headers),
    Data(Bytes),
    End,
}

enum SocketPart {
    Wait,
    Data(Message),
    End,
}

fn stream_part(mut fields: serde_json::Map<String, Value>) -> Result<HttpPart, CallError> {
    let kind = fields.remove("kind").ok_or_else(invalid)?;
    match (kind.as_str(), fields.len()) {
        (Some("wait"), 0) => Ok(HttpPart::Wait),
        (Some("end"), 0) => Ok(HttpPart::End),
        (Some("head"), 2) => {
            let status = fields
                .remove("status")
                .and_then(|value| value.as_u64())
                .and_then(|value| u16::try_from(value).ok())
                .and_then(|value| StatusCode::from_u16(value).ok())
                .filter(|status| !status.is_informational())
                .ok_or_else(invalid)?;
            let headers = http::Headers::parse(fields.remove("headers").ok_or_else(invalid)?)
                .map_err(|_| invalid())?;
            Ok(HttpPart::Head(status, headers))
        }
        (Some("data"), 1) => Ok(HttpPart::Data(
            payload(&mut fields, http::READ_BYTES)?.into(),
        )),
        _ => Err(invalid()),
    }
}

fn socket_part(mut fields: serde_json::Map<String, Value>) -> Result<SocketPart, CallError> {
    let kind = fields.remove("kind").ok_or_else(invalid)?;
    match (kind.as_str(), fields.len()) {
        (Some("wait"), 0) => Ok(SocketPart::Wait),
        (Some("end"), 0) => Ok(SocketPart::End),
        (Some("data"), 2) => {
            let binary = fields
                .remove("binary")
                .and_then(|value| value.as_bool())
                .ok_or_else(invalid)?;
            let data = payload(&mut fields, app_socket::MESSAGE_BYTES)?;
            let message = if binary {
                Message::Binary(data.into())
            } else {
                let text = String::from_utf8(data).map_err(|_| invalid())?;
                Message::Text(text.into())
            };
            Ok(SocketPart::Data(message))
        }
        _ => Err(invalid()),
    }
}

fn payload(
    fields: &mut serde_json::Map<String, Value>,
    limit: usize,
) -> Result<Vec<u8>, CallError> {
    let Some(Value::String(encoded)) = fields.remove("data") else {
        return Err(invalid());
    };
    if encoded.len() > limit.div_ceil(3) * 4 {
        return Err(invalid());
    }
    STANDARD
        .decode(encoded)
        .ok()
        .filter(|data| data.len() <= limit)
        .ok_or_else(invalid)
}

struct Download {
    data: mpsc::Sender<Bytes>,
    end: oneshot::Sender<Result<(), io::Error>>,
}

fn response_body(permit: Arc<OwnedSemaphorePermit>) -> (super::Body, Download) {
    let (data, received) = mpsc::channel(1);
    let (end, ended) = oneshot::channel();
    let stream = futures_util::stream::unfold(Some((received, ended, permit)), |state| async {
        let (mut received, ended, permit) = state?;
        if let Some(bytes) = received.recv().await {
            return Some((Ok(Frame::data(bytes)), Some((received, ended, permit))));
        }
        match ended.await {
            Ok(Ok(())) => None,
            _ => Some((Err(result_error()), None)),
        }
    });
    (
        StreamBody::new(stream).boxed_unsync(),
        Download { data, end },
    )
}

type Head = oneshot::Sender<Result<Reply, CallError>>;

struct HttpExchange {
    deadline: Instant,
    physical_deadline: watch::Sender<Option<Instant>>,
    access: Arc<Access>,
    navigation: Arc<navigation::Navigation>,
    navigation_id: Option<Uuid>,
    path: http::Path,
    verb: http::Verb,
}

impl HttpExchange {
    fn observe_response(
        &self,
        status: StatusCode,
        is_sse: bool,
        headers: &mut hyper::HeaderMap,
    ) -> bool {
        let Some(id) = self.navigation_id else {
            return false;
        };
        if navigation::continues(
            status,
            headers,
            self.access.endpoint().origin(),
            self.path.as_str(),
        ) {
            headers.insert(
                header::REFERRER_POLICY,
                header::HeaderValue::from_static("same-origin"),
            );
        } else if status.is_success()
            && !is_sse
            && !matches!(status, StatusCode::NO_CONTENT | StatusCode::RESET_CONTENT)
            && navigation::document_allowed(
                headers,
                self.access.endpoint().origin(),
                self.access.parent(),
            )
        {
            self.navigation.select(id);
            return true;
        }
        false
    }
}

async fn http_response(
    stream: &Stream,
    exchange: &HttpExchange,
    response: &mut Option<Head>,
    permit: Arc<OwnedSemaphorePermit>,
    output: &mut Option<Download>,
) -> Result<(), CallError> {
    let head = response.as_mut().ok_or_else(invalid)?;
    let first = tokio::select! {
        biased;
        _ = head.closed() => return Err(CallError::Unsent),
        result = tokio::time::timeout_at(exchange.deadline, poll_http_head(stream)) => {
            result.map_err(|_| CallError::Transport)??
        }
    };
    let (status, headers) = first;
    let mut headers = headers::to_browser(headers, exchange.access.parent()).ok_or_else(invalid)?;
    let sse = headers
        .get(header::CONTENT_TYPE)
        .and_then(|value| value.to_str().ok())
        .is_some_and(|value| {
            value
                .split(';')
                .next()
                .is_some_and(|kind| kind.trim().eq_ignore_ascii_case("text/event-stream"))
        });
    let (body, download) = response_body(permit);
    if sse
        && !exchange.physical_deadline.send_if_modified(|cutoff| {
            if cutoff.is_some_and(|at| Instant::now() < at) {
                *cutoff = None;
                true
            } else {
                false
            }
        })
    {
        return Err(CallError::Unsent);
    }
    let observe = exchange.observe_response(status, sse, &mut headers);
    let length = if observe {
        super::access::unique(&headers, header::CONTENT_LENGTH)
            .ok_or_else(invalid)?
            .map(str::parse::<u64>)
            .transpose()
            .map_err(|_| invalid())?
    } else {
        None
    };
    if length == Some(0) {
        let head = response.as_mut().ok_or_else(invalid)?;
        tokio::select! {
            biased;
            _ = head.closed() => return Err(CallError::Unsent),
            result = tokio::time::timeout_at(exchange.deadline, expect_end(stream)) => {
                result.map_err(|_| CallError::Transport)??;
            }
        }
        exchange.navigation.body_ended();
    }
    let empty = exchange.verb == http::Verb::Head
        || matches!(status, StatusCode::NO_CONTENT | StatusCode::NOT_MODIFIED)
        || length == Some(0);
    let mut reply = if empty {
        local(status, Bytes::new())
    } else {
        Response::new(body)
    };
    *reply.status_mut() = status;
    *reply.headers_mut() = headers;
    response
        .take()
        .ok_or_else(invalid)?
        .send(Ok(reply))
        .map_err(|_| CallError::Unsent)?;
    if length == Some(0) {
        return Ok(());
    }
    // Hyper drops a HEAD/204/304 body after writing the head. Finish reading the upstream terminal event.
    let forward = async {
        if empty {
            while !matches!(read_http(stream).await?, HttpPart::End) {}
            return Ok(());
        }
        *output = Some(download);
        let download = output.as_ref().ok_or_else(invalid)?;
        tokio::select! {
            biased;
            _ = download.data.closed() => Err(CallError::Unsent),
            result = download_http(stream, &download.data, length, &exchange.navigation) => result,
        }
    };
    if sse {
        forward.await
    } else {
        tokio::time::timeout_at(exchange.deadline, forward)
            .await
            .map_err(|_| CallError::Transport)?
    }
}

async fn read_http(stream: &Stream) -> Result<HttpPart, CallError> {
    loop {
        match stream_part(stream.read().await?)? {
            HttpPart::Wait => sleep(HTTP_WAIT).await,
            part => return Ok(part),
        }
    }
}

async fn poll_http_head(stream: &Stream) -> Result<(StatusCode, http::Headers), CallError> {
    match read_http(stream).await? {
        HttpPart::Head(status, headers) => Ok((status, headers)),
        _ => Err(invalid()),
    }
}

async fn expect_end(stream: &Stream) -> Result<(), CallError> {
    match read_http(stream).await? {
        HttpPart::End => Ok(()),
        _ => Err(invalid()),
    }
}

async fn download_http(
    stream: &Stream,
    result: &mpsc::Sender<Bytes>,
    length: Option<u64>,
    navigation: &navigation::Navigation,
) -> Result<(), CallError> {
    let mut total = 0;
    loop {
        match read_http(stream).await? {
            HttpPart::Data(bytes) => {
                total += bytes.len() as u64;
                if total
                    > length
                        .unwrap_or(http::DOWNLOAD_BYTES)
                        .min(http::DOWNLOAD_BYTES)
                {
                    return Err(invalid());
                }
                if length == Some(total) {
                    // Hyper may finish the Content-Length response with this frame.
                    // Verify upstream completion before releasing those bytes.
                    expect_end(stream).await?;
                    navigation.body_ended();
                    return result.send(bytes).await.map_err(|_| CallError::Unsent);
                }
                result.send(bytes).await.map_err(|_| CallError::Unsent)?;
            }
            HttpPart::End if length.is_none() => {
                navigation.body_ended();
                return Ok(());
            }
            _ => return Err(invalid()),
        }
    }
}

async fn pipe_socket(
    socket: WebSocketStream<TokioIo<hyper::upgrade::Upgraded>>,
    stream: &Stream,
) -> Result<(), CallError> {
    let (mut to_browser, mut from_browser) = socket.split();
    let input = async {
        while let Some(message) = from_browser.next().await {
            match message.map_err(|_| CallError::Transport)? {
                Message::Text(text) => stream.write_socket(text.as_bytes(), false).await?,
                Message::Binary(bytes) => stream.write_socket(&bytes, true).await?,
                Message::Ping(_) | Message::Pong(_) => {}
                Message::Close(_) => return Ok(true),
                Message::Frame(_) => return Err(invalid()),
            }
        }
        Ok(false)
    };
    let output = async {
        loop {
            match socket_part(stream.read().await?)? {
                SocketPart::Wait => {
                    to_browser.flush().await.map_err(|_| CallError::Transport)?;
                    sleep(WS_WAIT).await;
                }
                SocketPart::Data(message) => {
                    to_browser
                        .send(message)
                        .await
                        .map_err(|_| CallError::Transport)?;
                }
                SocketPart::End => {
                    to_browser
                        .send(Message::Close(None))
                        .await
                        .map_err(|_| CallError::Transport)?;
                    return Ok(());
                }
            }
        }
    };
    let drain_close = tokio::select! {
        biased;
        result = input => result?,
        result = output => return result,
    };
    if drain_close {
        // Tungstenite queued the matching close response while reading the browser frame.
        tokio::time::timeout(Duration::from_secs(2), to_browser.flush())
            .await
            .map_err(|_| CallError::Transport)?
            .map_err(|_| CallError::Transport)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests;
