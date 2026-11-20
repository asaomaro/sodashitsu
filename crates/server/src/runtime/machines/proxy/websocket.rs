use super::*;
use crate::runtime::ws::{FRAME_BYTES, STATE_BYTES};
use axum::extract::ws::{CloseFrame, Message, Utf8Bytes, WebSocket};
use futures_util::{Sink, SinkExt, StreamExt};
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
pub(in crate::runtime) const INPUT_BYTES: usize = 16 * 1024;
pub(in crate::runtime) const PROTOCOL: &str = "soda.v1";

pub(in crate::runtime) struct Upgrade {
    job: Job,
    scope: Scope,
    caller: CallerGrant,
}

impl Relay {
    pub fn prepare_websocket(
        self: &Arc<Self>,
        scope: Scope,
        caller: CallerGrant,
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
        Ok(Upgrade { job, scope, caller })
    }
}

impl Upgrade {
    pub async fn run(self, socket: WebSocket) {
        let Self {
            mut job,
            scope,
            caller,
        } = self;
        job.settled = false;
        let settled = websocket(&job.owner, scope, caller, socket).await;
        job.finish(settled);
    }
}

async fn websocket(
    owner: &Arc<Relay>,
    scope: Scope,
    caller: CallerGrant,
    socket: WebSocket,
) -> bool {
    if owner.check(&scope, &caller).is_err() {
        return true;
    }
    let stream = match scope
        .begin_channel(&caller, sodashitsu_machines::control::ChannelKind::Ws)
        .await
    {
        Ok(stream) => stream,
        Err(_) => return true,
    };
    let retired = stream.retired();
    let deadline = Instant::now() + HANDSHAKE;
    let upgraded = Arc::new(AtomicBool::new(false));
    let fence: Arc<SendFence> = {
        let upgraded = upgraded.clone();
        let owner = owner.clone();
        let scope = scope.clone();
        let caller = caller.clone();
        Arc::new(SendFence {
            #[cfg(test)]
            after_data_check: None,
            check: Box::new(move || {
                (upgraded.load(Ordering::Acquire) || Instant::now() < deadline)
                    && owner.check(&scope, &caller).is_ok()
            }),
            run_gate: None,
            physical_write: None,
        })
    };
    let mut boundary = Boundary { stream, fence };
    let result = match boundary.stream.install_send_fence(&boundary.fence) {
        Ok(()) => tokio::select! { biased;
            error = cancelled(owner, &scope, &caller, &Exchange::Http) => Err(error),
            result = exchange(&mut boundary, socket, deadline, &upgraded) => result,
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

// The WebSocket library owns HTTP parsing. Limit its pre-upgrade reader
// independently so an unconfirmed peer cannot buffer a large header block.
struct HandshakeIo<T> {
    inner: T,
    remaining: Option<usize>,
}
impl<T: AsyncRead + Unpin> AsyncRead for HandshakeIo<T> {
    fn poll_read(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &mut ReadBuf<'_>,
    ) -> Poll<io::Result<()>> {
        let Some(remaining) = self.remaining else {
            return Pin::new(&mut self.inner).poll_read(cx, buf);
        };
        if buf.remaining() == 0 {
            return Poll::Ready(Ok(()));
        }
        if remaining == 0 {
            return Poll::Ready(Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "machine websocket header budget",
            )));
        }
        let mut chunk = [0u8; 4096];
        let limit = remaining.min(buf.remaining()).min(chunk.len());
        let mut limited = ReadBuf::new(&mut chunk[..limit]);
        match Pin::new(&mut self.inner).poll_read(cx, &mut limited) {
            Poll::Ready(Ok(())) => {
                let data = limited.filled();
                self.remaining = Some(remaining - data.len());
                buf.put_slice(data);
                Poll::Ready(Ok(()))
            }
            other => other,
        }
    }
}
impl<T: AsyncWrite + Unpin> AsyncWrite for HandshakeIo<T> {
    fn poll_write(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        bytes: &[u8],
    ) -> Poll<io::Result<usize>> {
        Pin::new(&mut self.inner).poll_write(cx, bytes)
    }
    fn poll_flush(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.inner).poll_flush(cx)
    }
    fn poll_shutdown(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.inner).poll_shutdown(cx)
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

async fn exchange(
    boundary: &mut Boundary,
    socket: WebSocket,
    deadline: Instant,
    upgraded: &AtomicBool,
) -> Result<()> {
    let mut request = "ws://machine.invalid/api/v1/ws"
        .into_client_request()
        .map_err(|_| Error::Internal)?;
    request.headers_mut().insert(
        header::SEC_WEBSOCKET_PROTOCOL,
        axum::http::HeaderValue::from_static(PROTOCOL),
    );
    let config = WebSocketConfig::default()
        .read_buffer_size(4096)
        .write_buffer_size(0)
        .max_write_buffer_size(INPUT_BYTES + 8192)
        .max_message_size(Some(STATE_BYTES))
        .max_frame_size(Some(STATE_BYTES));
    let authority = boundary.fence.clone();
    let io = HandshakeIo {
        inner: &mut *boundary,
        remaining: Some(HEADER_BYTES),
    };
    let connection = client_async_with_config(request, io, Some(config));
    let (mut remote, response) = tokio::time::timeout_at(deadline, connection)
        .await
        .map_err(|_| Error::Unavailable)?
        .map_err(|_| Error::Unavailable)?;
    let mut protocol = response
        .headers()
        .get_all(header::SEC_WEBSOCKET_PROTOCOL)
        .iter();
    if protocol.next().map(|p| p.as_bytes()) != Some(PROTOCOL.as_bytes())
        || protocol.next().is_some()
        || !valid_header_budget(response.headers())
        || response
            .headers()
            .contains_key(header::SEC_WEBSOCKET_EXTENSIONS)
        || !(authority.check)()
    {
        return Err(Error::InvalidInput);
    }
    remote.get_mut().remaining = None;
    upgraded.store(true, Ordering::Release);
    let (mut browser_send, mut browser_read) = socket.split();
    let (mut remote_send, mut remote_read) = remote.split();
    let (browser_closing, mut browser_close) = oneshot::channel();
    let (remote_closing, mut remote_close) = oneshot::channel();
    // Each sink is owned by one direction. Ping only signals that direction
    // to flush the automatic Pong; repeated pending signals coalesce.
    let (browser_ping, mut flush_browser) = watch::channel(());
    let (remote_ping, mut flush_remote) = watch::channel(());
    let up = async {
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
                message = browser_read.next() => message.ok_or(Error::Closed)?,
            };
            let message = message.map_err(|_| Error::Closed)?;
            let message = match message {
                Message::Text(text) => RemoteMessage::Text(text.as_str().into()),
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
        loop {
            let message = tokio::select! { biased;
                _ = &mut browser_close => {
                    return flush_control(&mut browser_send, authority.check.as_ref(), WRITE_TIMEOUT).await;
                }
                changed = flush_browser.changed() => {
                    changed.map_err(|_| Error::Closed)?;
                    flush_control(&mut browser_send, authority.check.as_ref(), WRITE_TIMEOUT).await?;
                    continue;
                }
                message = remote_read.next() => message.ok_or(Error::Closed)?,
            };
            let message = message.map_err(|_| Error::Closed)?;
            let message = match message {
                // Native text includes state documents as well as terminal
                // frames, whose smaller per-frame limit is enforced by B.
                RemoteMessage::Text(text) => Message::Text(
                    Utf8Bytes::try_from(Bytes::from(text)).map_err(|_| Error::InvalidInput)?,
                ),
                RemoteMessage::Binary(bytes) if bytes.len() <= FRAME_BYTES => {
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
            let closing = matches!(message, Message::Close(_));
            tokio::time::timeout(WRITE_TIMEOUT, browser_send.send(message))
                .await
                .map_err(|_| Error::Unavailable)?
                .map_err(|_| Error::Closed)?;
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

    #[tokio::test]
    async fn websocket_peer_header_budget_applies_before_native_frames() {
        let (mut peer, stream) = tokio::io::duplex(HEADER_BYTES + 16);
        peer.write_all(&vec![b'x'; HEADER_BYTES + 1]).await.unwrap();
        let mut bounded = HandshakeIo {
            inner: stream,
            remaining: Some(HEADER_BYTES),
        };
        let mut bytes = vec![];
        let error = tokio::time::timeout(Duration::from_secs(1), bounded.read_to_end(&mut bytes))
            .await
            .unwrap()
            .unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::InvalidData);
        assert_eq!(bytes.len(), HEADER_BYTES);
        bounded.remaining = None;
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
