//! Drive a single application WebSocket without sharing its IO with other exchanges.
use super::{Download, StreamState, Upload};
use crate::runtime::{
    panes::PreviewTransferSource,
    preview_http::upstream::sanitized_request_headers,
    preview_stream::{
        Lifetime, accounted,
        io::{HandshakeIo, Operation, PendingOperation, Transport},
    },
};
use axum::http::{HeaderValue, header};
use futures_util::{Sink, SinkExt, Stream, StreamExt};
use sodashitsu_protocol::web_preview::{Failure, app_socket as protocol, http};
use std::{
    net::{Ipv4Addr, SocketAddr},
    sync::Arc,
    time::{Duration, Instant},
};
use tokio::sync::{Semaphore, mpsc};
use tokio_tungstenite::{
    WebSocketStream, client_async_with_config,
    tungstenite::{Error, Message, client::IntoClientRequest, protocol::WebSocketConfig},
};

pub(super) enum Exit {
    Complete(Result<(), Failure>),
    Interrupted,
}

type Peer = WebSocketStream<HandshakeIo<Transport>>;

pub(super) async fn connect(
    source: PreviewTransferSource,
    request: protocol::Begin,
    lifetime: Arc<Lifetime>,
    pending: PendingOperation,
) -> Result<(Peer, String), Failure> {
    let port = source.port.get();
    let uri = format!("ws://127.0.0.1:{port}{}", request.path.as_str());
    let mut handshake = uri.into_client_request().map_err(|_| Failure::Invalid)?;
    handshake
        .headers_mut()
        .extend(sanitized_request_headers(&request.headers)?);
    handshake.headers_mut().remove(header::CONTENT_LENGTH);
    if !request.protocols.names().is_empty() {
        let values = request.protocols.names().join(", ");
        handshake.headers_mut().insert(
            header::SEC_WEBSOCKET_PROTOCOL,
            HeaderValue::from_str(&values).map_err(|_| Failure::Invalid)?,
        );
    }

    let address = SocketAddr::from((Ipv4Addr::LOCALHOST, port));
    let socket = Transport::connect(address, lifetime, Some(pending), None)
        .await
        .map_err(|_| Failure::Unavailable)?;
    let config = WebSocketConfig::default()
        .read_buffer_size(8192)
        .write_buffer_size(0)
        .max_write_buffer_size(protocol::MESSAGE_BYTES + 8192)
        .max_message_size(Some(protocol::MESSAGE_BYTES))
        .max_frame_size(Some(protocol::MESSAGE_BYTES));
    let (mut peer, response) = client_async_with_config(
        handshake,
        HandshakeIo::new(socket, http::HEADER_BYTES),
        Some(config),
    )
    .await
    .map_err(|_| Failure::Unavailable)?;
    let headers = response.headers();
    // The WebSocket client checks the selected protocol, but does not check extensions.
    if headers.contains_key(header::SEC_WEBSOCKET_EXTENSIONS) {
        return Err(Failure::Unavailable);
    }
    let mut selected = headers.get_all(header::SEC_WEBSOCKET_PROTOCOL).iter();
    let protocol = selected
        .next()
        .map(HeaderValue::to_str)
        .transpose()
        .map_err(|_| Failure::Unavailable)?
        .unwrap_or_default();
    if selected.next().is_some() {
        return Err(Failure::Unavailable);
    }
    peer.get_mut().established();
    Ok((peer, protocol.to_owned()))
}

pub(super) async fn drive(
    peer: Peer,
    state: Arc<StreamState>,
    pending: PendingOperation,
    upload: mpsc::Receiver<Upload>,
    download: mpsc::Sender<Download>,
) -> Exit {
    let (mut sink, mut source) = peer.split();
    let received = async {
        let result = receive(&mut source, download).await;
        // Snapshot the attempt before dropping the sink future can notify its caller.
        let unfinished = pending.take();
        if unfinished
            .as_ref()
            .is_some_and(|attempt| attempt.publish(|| ()).is_err())
        {
            return (Exit::Interrupted, false);
        }
        (Exit::Complete(result), unfinished.is_none())
    };
    let (result, may_flush) = tokio::select! {
        result = received => result,
        exit = send(&mut sink, &state, &pending, upload) => (exit, false),
    };
    if may_flush && matches!(result, Exit::Complete(Ok(()))) {
        // A Close queues a reply. Avoid flushing a partial frame from an interrupted write.
        let _ = tokio::time::timeout(Duration::from_secs(1), sink.flush()).await;
    }
    result
}

async fn receive(
    mut source: impl Stream<Item = Result<Message, Error>> + Unpin,
    download: mpsc::Sender<Download>,
) -> Result<(), Failure> {
    let bytes = Arc::new(Semaphore::new(super::RECEIVE_BYTES));
    let mut total = 0;
    loop {
        let slot = download.reserve().await.map_err(|_| Failure::Unavailable)?;
        let mut memory = bytes
            .clone()
            .acquire_many_owned(protocol::MESSAGE_BYTES as u32)
            .await
            .map_err(|_| Failure::Unavailable)?;
        let message = match source.next().await {
            Some(Ok(Message::Text(text))) => protocol::Message::Text(text.to_string()),
            Some(Ok(Message::Binary(bytes))) => protocol::Message::Binary(bytes.to_vec()),
            Some(Ok(Message::Ping(_) | Message::Pong(_))) => continue,
            Some(Ok(Message::Close(_))) | Some(Err(Error::ConnectionClosed)) | None => {
                return Ok(());
            }
            Some(Ok(Message::Frame(_))) => return Err(Failure::Unavailable),
            Some(Err(Error::Capacity(_))) => return Err(Failure::Capacity),
            Some(Err(_)) => return Err(Failure::Unavailable),
        };
        let payload = protocol::Payload::new(message).ok_or(Failure::Capacity)?;
        total = accounted(total, payload.len(), http::DOWNLOAD_BYTES).ok_or(Failure::Capacity)?;
        let used = memory
            .split(payload.len())
            .expect("message has reserved bytes");
        slot.send(Download {
            payload,
            _bytes: used,
        });
    }
}

async fn send(
    sink: &mut (impl Sink<Message, Error = Error> + Unpin),
    state: &StreamState,
    pending: &PendingOperation,
    mut upload: mpsc::Receiver<Upload>,
) -> Exit {
    while let Some(upload) = upload.recv().await {
        let Upload {
            payload,
            attempt,
            done,
        } = upload;
        let message = match payload.into_message() {
            protocol::Message::Text(text) => Message::Text(text.into()),
            protocol::Message::Binary(data) => Message::Binary(data.into()),
        };
        pending.set(Some(attempt.clone()));
        let result = write(sink, message, &attempt).await;
        pending.set(None);
        if let Err(exit) = result {
            return exit;
        }
        let acknowledged = state.lifetime.guard(|| {
            attempt.publish(|| {
                let mut control = state.control.lock().map_err(|_| Failure::Unavailable)?;
                state.lifetime.touch(Instant::now());
                control.writing = false;
                Ok::<(), Failure>(())
            })
        });
        if !matches!(acknowledged, Ok(Ok(Ok(())))) || done.send(()).is_err() {
            return Exit::Interrupted;
        }
    }
    Exit::Interrupted
}

async fn write(
    sink: &mut (impl Sink<Message, Error = Error> + Unpin),
    message: Message,
    attempt: &Operation,
) -> Result<(), Exit> {
    tokio::select! { biased;
        _ = attempt.ended() => Err(Exit::Interrupted),
        result = sink.send(message) => result.map_err(|_| {
            if attempt.publish(|| ()).is_ok() {
                Exit::Complete(Err(Failure::Unavailable))
            } else {
                Exit::Interrupted
            }
        }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::runtime::lifecycle::RunSendGate;
    use std::future::pending;
    use tokio::{sync::Notify, time::timeout};

    const WAIT: Duration = Duration::from_secs(2);

    #[tokio::test]
    async fn preview_app_socket_applies_byte_and_empty_message_receive_limits() {
        for (body, expected) in [
            (Vec::new(), super::super::RECEIVE_COUNT),
            (
                vec![42; protocol::MESSAGE_BYTES],
                super::super::RECEIVE_BYTES / protocol::MESSAGE_BYTES,
            ),
        ] {
            let (send, mut received) = mpsc::channel(super::super::RECEIVE_COUNT);
            let len = body.len();
            let burst = futures_util::stream::iter(
                std::iter::repeat_n(body.clone(), expected + 1)
                    .map(|frame| Ok(Message::Binary(frame.into())))
                    .chain(std::iter::once(Ok(Message::Close(None)))),
            );
            let worker = tokio::spawn(receive(burst, send));
            timeout(WAIT, async {
                while received.len() < expected {
                    tokio::task::yield_now().await;
                }
            })
            .await
            .unwrap();
            assert_eq!(received.len(), expected);
            assert!(!worker.is_finished());
            for _ in 0..=expected {
                let message = timeout(WAIT, received.recv()).await.unwrap().unwrap();
                assert_eq!(message.payload.len(), len);
                drop(message);
            }
            assert!(timeout(WAIT, worker).await.unwrap().unwrap().is_ok());
        }
    }

    #[tokio::test]
    async fn preview_app_socket_flush_cancel_never_acknowledges_the_held_frame() {
        let entered = Arc::new(Notify::new());
        let held = futures_util::sink::unfold((), {
            let entered = entered.clone();
            move |(), _message: Message| {
                let entered = entered.clone();
                async move {
                    entered.notify_one();
                    pending::<Result<(), Error>>().await
                }
            }
        });
        let mut held = std::pin::pin!(held);
        let gate = Arc::new(RunSendGate::default());
        let attempt = Operation::new(gate.clone(), Instant::now() + WAIT);
        let (result, ()) = tokio::join!(
            write(
                &mut held,
                Message::Text("held before flush".into()),
                &attempt
            ),
            async {
                timeout(WAIT, entered.notified()).await.unwrap();
                gate.close();
            }
        );
        assert!(matches!(result, Err(Exit::Interrupted)));
    }
}
