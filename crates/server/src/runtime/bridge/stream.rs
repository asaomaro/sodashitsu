//! Async stream over the sole Core byte rings, without another per-channel buffer.
use super::mux::{Shared, Signals};
use sodashitsu_machines::limits;
use std::{
    io,
    pin::Pin,
    sync::Arc,
    task::{Context, Poll},
};
use tokio::io::{AsyncRead, AsyncWrite, ReadBuf};
use uuid::Uuid;
pub(in crate::runtime) struct MuxStream {
    shared: Arc<Shared>,
    id: Uuid,
    signals: Arc<Signals>,
}
impl MuxStream {
    pub(super) fn new(shared: Arc<Shared>, id: Uuid, signals: Arc<Signals>) -> Self {
        Self {
            shared,
            id,
            signals,
        }
    }
    /// Write-only consumers can observe actual channel closure without polling
    /// or confusing a peer's directional HalfClose with channel cancellation.
    /// Reserves the read waker; do not concurrently read this stream.
    pub(super) fn when_closed(
        &self,
    ) -> impl std::future::Future<Output = ()> + Send + 'static + use<> {
        let shared = self.shared.clone();
        let signals = self.signals.clone();
        let id = self.id;
        async move {
            std::future::poll_fn(|cx| {
                signals.read.register(cx.waker());
                let closing = shared
                    .lock()
                    .map(|mut state| {
                        state.closed.is_some()
                            || state.flow.status(id).map_or(true, |status| status.closing)
                    })
                    .unwrap_or(true);
                if closing {
                    Poll::Ready(())
                } else {
                    Poll::Pending
                }
            })
            .await
        }
    }
}
fn closed() -> io::Error {
    io::Error::new(io::ErrorKind::ConnectionReset, "machine stream closed")
}
impl AsyncRead for MuxStream {
    fn poll_read(
        self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buffer: &mut ReadBuf<'_>,
    ) -> Poll<io::Result<()>> {
        if buffer.remaining() == 0 {
            return Poll::Ready(Ok(()));
        }
        self.signals.read.register(cx.waker());
        let Ok(mut state) = self.shared.lock() else {
            return Poll::Ready(Err(closed()));
        };
        if state.closed.is_some() {
            return Poll::Ready(Err(closed()));
        }
        let Ok(status) = state.flow.status(self.id) else {
            return Poll::Ready(Err(closed()));
        };
        // Close can follow the final WINDOW before the consumer polls EOF.
        // Purging an unread queue never changes its actual consumed counter.
        if status.incoming_eof && status.incoming_consumed_all {
            return Poll::Ready(Ok(()));
        }
        if status.closing {
            return Poll::Ready(Err(closed()));
        }
        if !status.opened {
            return Poll::Pending;
        }
        match state.flow.read(self.id, buffer.remaining()) {
            Ok(Some((bytes, consumed))) => {
                buffer.put_slice(&bytes);
                if let Some(meta) = state.metas.get_mut(&self.id) {
                    meta.window = Some(consumed);
                }
                drop(state);
                self.shared.changed.notify_one();
                Poll::Ready(Ok(()))
            }
            Ok(None) if status.incoming_eof => Poll::Ready(Ok(())),
            Ok(None) => Poll::Pending,
            _ => Poll::Ready(Err(closed())),
        }
    }
}
impl AsyncWrite for MuxStream {
    fn poll_write(
        self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        bytes: &[u8],
    ) -> Poll<io::Result<usize>> {
        if bytes.is_empty() {
            return Poll::Ready(Ok(0));
        }
        self.signals.write.register(cx.waker());
        let Ok(mut state) = self.shared.lock() else {
            return Poll::Ready(Err(closed()));
        };
        if state.closed.is_some() {
            return Poll::Ready(Err(closed()));
        }
        let Ok(status) = state.flow.status(self.id) else {
            return Poll::Ready(Err(closed()));
        };
        if status.closing || status.finish_send {
            return Poll::Ready(Err(closed()));
        }
        if !status.opened {
            return Poll::Pending;
        }
        let Ok(available) = state.flow.writable(self.id) else {
            return Poll::Ready(Err(closed()));
        };
        let n = bytes.len().min(available).min(limits::DATA_BYTES);
        if n == 0 {
            return Poll::Pending;
        }
        if state.flow.enqueue(self.id, &bytes[..n]).is_err() {
            return Poll::Ready(Err(closed()));
        }
        drop(state);
        self.shared.changed.notify_one();
        Poll::Ready(Ok(n))
    }
    fn poll_flush(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        self.signals.write.register(cx.waker());
        let Ok(mut state) = self.shared.lock() else {
            return Poll::Ready(Err(closed()));
        };
        if state.closed.is_some() {
            return Poll::Ready(Err(closed()));
        }
        match state.flow.status(self.id) {
            Ok(s) if s.closing => Poll::Ready(Err(closed())),
            Ok(s) if s.opened && s.outgoing_empty => Poll::Ready(Ok(())),
            Ok(_) => Poll::Pending,
            Err(_) => Poll::Ready(Err(closed())),
        }
    }
    fn poll_shutdown(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        self.signals.write.register(cx.waker());
        let Ok(mut state) = self.shared.lock() else {
            return Poll::Ready(Err(closed()));
        };
        if state.closed.is_some() {
            return Poll::Ready(Err(closed()));
        }
        let Ok(status) = state.flow.status(self.id) else {
            return Poll::Ready(Err(closed()));
        };
        if status.outgoing_eof {
            return Poll::Ready(Ok(()));
        }
        if status.closing {
            if status.half_close_started {
                return Poll::Pending;
            }
            return Poll::Ready(Err(closed()));
        }
        if !status.opened {
            return Poll::Pending;
        }
        if !status.finish_send {
            if state.flow.finish_send(self.id).is_err() {
                return Poll::Ready(Err(closed()));
            }
            drop(state);
            self.shared.changed.notify_one();
        }
        Poll::Pending
    }
}
impl Drop for MuxStream {
    fn drop(&mut self) {
        self.shared.drop_stream(self.id);
    }
}
