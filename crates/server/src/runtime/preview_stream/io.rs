//! Guard each physical socket operation with the active preview and request.
#[cfg(target_os = "linux")]
use super::Lifetime;
use super::{IDLE, current_time};
use crate::runtime::{agents, lifecycle::RunSendGate};
use std::{
    future::{Future, poll_fn},
    io,
    net::SocketAddr,
    pin::Pin,
    sync::{Arc, Mutex},
    task::{Context, Poll},
};
use tokio::{
    io::{AsyncRead, AsyncWrite, ReadBuf},
    net::TcpStream,
    time::{Instant, sleep_until},
};

#[derive(Clone)]
pub(in crate::runtime) struct Operation {
    admission: Arc<RunSendGate>,
    deadline: std::time::Instant,
    #[cfg(test)]
    pause_write: Option<Arc<tokio::sync::Notify>>,
}

impl Operation {
    pub(in crate::runtime) fn new(
        admission: Arc<RunSendGate>,
        deadline: std::time::Instant,
    ) -> Self {
        Self {
            admission,
            deadline,
            #[cfg(test)]
            pause_write: None,
        }
    }

    #[cfg(test)]
    pub(in crate::runtime) fn hold_write_for_test(
        admission: Arc<RunSendGate>,
        deadline: std::time::Instant,
    ) -> (Self, Arc<tokio::sync::Notify>) {
        let ready = Arc::new(tokio::sync::Notify::new());
        (
            Self {
                admission,
                deadline,
                pause_write: Some(ready.clone()),
            },
            ready,
        )
    }

    pub(in crate::runtime) fn publish<T>(&self, effect: impl FnOnce() -> T) -> agents::Result<T> {
        let _permit = self
            .admission
            .lock_open()
            .ok_or(agents::Failure::Cancelled)?;
        current_time(self.deadline)?;
        Ok(effect())
    }

    pub(in crate::runtime) async fn ended(&self) {
        tokio::select! {
            _ = self.admission.ended() => {},
            _ = sleep_until(self.deadline.into()) => {},
        }
    }
}

#[derive(Clone, Default)]
pub(in crate::runtime) struct PendingOperation(Arc<Mutex<Option<Operation>>>);

impl PendingOperation {
    pub(in crate::runtime) fn set(&self, operation: Option<Operation>) {
        *self.0.lock().unwrap() = operation;
    }

    pub(in crate::runtime) fn take(&self) -> Option<Operation> {
        self.0.lock().unwrap().take()
    }

    #[cfg(test)]
    fn hold_write_for_test(&self) -> bool {
        let operation = self.0.lock().unwrap();
        let Some(ready) = operation
            .as_ref()
            .and_then(|operation| operation.pause_write.as_ref())
        else {
            return false;
        };
        ready.notify_one();
        true
    }

    fn publish<T>(&self, effect: impl FnOnce() -> T) -> agents::Result<T> {
        match &*self.0.lock().map_err(|_| agents::Failure::Internal)? {
            Some(operation) => operation.publish(effect),
            None => Ok(effect()),
        }
    }
}

// Controller polling has a separate deadline from TCP activity.
pub(in crate::runtime) struct Activity(Mutex<Instant>);

impl Activity {
    pub(in crate::runtime) fn new() -> Self {
        Self(Mutex::new(Instant::now() + IDLE))
    }

    pub(in crate::runtime) fn progress(&self) {
        *self.0.lock().unwrap() = Instant::now() + IDLE;
    }

    pub(in crate::runtime) async fn idle(&self) {
        loop {
            let expires = *self.0.lock().unwrap();
            if Instant::now() >= expires {
                return;
            }
            sleep_until(expires).await;
        }
    }
}

#[cfg(target_os = "linux")]
pub(in crate::runtime) struct Transport {
    socket: TcpStream,
    lifetime: Arc<Lifetime>,
    pending: Option<PendingOperation>,
    activity: Option<Arc<Activity>>,
}

#[cfg(target_os = "linux")]
impl Transport {
    pub(in crate::runtime) async fn connect(
        address: SocketAddr,
        lifetime: Arc<Lifetime>,
        pending: Option<PendingOperation>,
        activity: Option<Arc<Activity>>,
    ) -> io::Result<Self> {
        let connect = TcpStream::connect(address);
        tokio::pin!(connect);
        let socket =
            poll_fn(|cx| authorized(&lifetime, pending.as_ref(), || connect.as_mut().poll(cx)))
                .await?;
        if let Some(activity) = &activity {
            activity.progress();
        }
        Ok(Self {
            socket,
            lifetime,
            pending,
            activity,
        })
    }
}

#[cfg(target_os = "linux")]
fn authorized<T>(
    lifetime: &Lifetime,
    pending: Option<&PendingOperation>,
    effect: impl FnOnce() -> Poll<io::Result<T>>,
) -> Poll<io::Result<T>> {
    lifetime
        .guard(|| match pending {
            Some(operation) => operation.publish(effect),
            None => Ok(effect()),
        })
        .and_then(std::convert::identity)
        .unwrap_or_else(|_| Poll::Ready(Err(io::Error::from(io::ErrorKind::PermissionDenied))))
}

#[cfg(target_os = "linux")]
impl AsyncRead for Transport {
    fn poll_read(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        data: &mut ReadBuf<'_>,
    ) -> Poll<io::Result<()>> {
        let Self {
            socket,
            lifetime,
            pending,
            activity,
        } = &mut *self;
        let before = data.filled().len();
        let result = authorized(lifetime, pending.as_ref(), || {
            Pin::new(socket).poll_read(cx, data)
        });
        if data.filled().len() > before
            && let Some(activity) = activity
        {
            activity.progress();
        }
        result
    }
}

#[cfg(target_os = "linux")]
impl AsyncWrite for Transport {
    fn poll_write(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        data: &[u8],
    ) -> Poll<io::Result<usize>> {
        let Self {
            socket,
            lifetime,
            pending,
            activity,
        } = &mut *self;
        #[cfg(test)]
        if pending
            .as_ref()
            .is_some_and(PendingOperation::hold_write_for_test)
        {
            return Poll::Pending;
        }
        let result = authorized(lifetime, pending.as_ref(), || {
            Pin::new(socket).poll_write(cx, data)
        });
        if matches!(result, Poll::Ready(Ok(count)) if count > 0)
            && let Some(activity) = activity
        {
            activity.progress();
        }
        result
    }

    fn poll_flush(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        let Self {
            socket,
            lifetime,
            pending,
            ..
        } = &mut *self;
        authorized(lifetime, pending.as_ref(), || {
            Pin::new(socket).poll_flush(cx)
        })
    }

    fn poll_shutdown(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.socket).poll_shutdown(cx)
    }
}

// The WebSocket library owns HTTP parsing. Limit its pre-upgrade reader
// independently so an unconfirmed peer cannot buffer a large header block.
pub(in crate::runtime) struct HandshakeIo<T> {
    inner: T,
    remaining: Option<usize>,
}
impl<T> HandshakeIo<T> {
    pub(in crate::runtime) fn new(inner: T, maximum: usize) -> Self {
        Self {
            inner,
            remaining: Some(maximum),
        }
    }

    pub(in crate::runtime) fn established(&mut self) {
        self.remaining = None;
    }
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
                "websocket header budget",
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
