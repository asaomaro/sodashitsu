//! Physical output ownership for a single close-delimited download response.
use crate::runtime::bridge::mux::PhysicalWrite;
use futures_util::task::AtomicWaker;
use std::{
    future::Future,
    io,
    pin::Pin,
    sync::{Arc, Mutex},
    task::{Context, Poll},
    time::Duration,
};
use tokio::{
    io::{AsyncRead, AsyncWrite, ReadBuf},
    sync::Notify,
    time::{Instant, Sleep},
};

#[derive(Clone, Default)]
pub(in crate::runtime) struct WriteSlot(Arc<Mutex<Option<Arc<Guard>>>>);
impl WriteSlot {
    pub(in crate::runtime) fn arm(&self, guard: Arc<Guard>) -> bool {
        let mut slot = self.0.lock().unwrap_or_else(|p| p.into_inner());
        if slot.is_some() {
            return false;
        }
        *slot = Some(guard);
        true
    }
    pub(in crate::runtime) fn get(&self) -> Option<Arc<Guard>> {
        self.0.lock().unwrap_or_else(|p| p.into_inner()).clone()
    }
}
/// Per-download test synchronization at the last physical flush boundary.
#[cfg(test)]
pub(in crate::runtime) struct TestPause {
    entered: tokio::sync::watch::Sender<bool>,
    released: std::sync::atomic::AtomicBool,
    wake: AtomicWaker,
}
#[cfg(test)]
impl TestPause {
    pub(in crate::runtime) fn new() -> Arc<Self> {
        Arc::new(Self {
            entered: tokio::sync::watch::channel(false).0,
            released: std::sync::atomic::AtomicBool::new(false),
            wake: AtomicWaker::new(),
        })
    }
    pub(in crate::runtime) async fn entered(&self) {
        let mut entered = self.entered.subscribe();
        loop {
            if *entered.borrow_and_update() {
                return;
            }
            if entered.changed().await.is_err() {
                return;
            }
        }
    }
    pub(in crate::runtime) fn release(&self) {
        self.released
            .store(true, std::sync::atomic::Ordering::Release);
        self.wake.wake();
    }
    fn poll(&self, cx: &mut Context<'_>) -> Poll<()> {
        self.wake.register(cx.waker());
        self.entered.send_replace(true);
        if self.released.load(std::sync::atomic::Ordering::Acquire) {
            Poll::Ready(())
        } else {
            Poll::Pending
        }
    }
}
struct Status {
    state: &'static str,
    code: Option<&'static str>,
    produced: u64,
    complete: bool,
}
pub(in crate::runtime) struct Guard {
    physical: Arc<PhysicalWrite>,
    expected: u64,
    deadline: Instant,
    status: Mutex<Status>,
    wake: AtomicWaker,
    ended: Notify,
    #[cfg(test)]
    pause: Mutex<Option<Arc<TestPause>>>,
}
impl Guard {
    pub(in crate::runtime) fn new(
        physical: Arc<PhysicalWrite>,
        expected: u64,
        deadline: Instant,
    ) -> Arc<Self> {
        let deadline = physical
            .deadline
            .map_or(deadline, |limit| limit.min(deadline));
        Arc::new(Self {
            physical,
            expected,
            deadline,
            status: Mutex::new(Status {
                state: "accepted",
                code: None,
                produced: 0,
                complete: false,
            }),
            wake: AtomicWaker::new(),
            ended: Notify::new(),
            #[cfg(test)]
            pause: Mutex::new(None),
        })
    }
    #[cfg(test)]
    pub(in crate::runtime) fn pause_before_flush(&self, pause: Arc<TestPause>) {
        *self.pause.lock().unwrap_or_else(|p| p.into_inner()) = Some(pause);
    }
    pub(in crate::runtime) fn produced(&self, n: u64) -> bool {
        let mut s = self.status.lock().unwrap_or_else(|p| p.into_inner());
        if s.state != "accepted" {
            return false;
        }
        match s.produced.checked_add(n) {
            Some(total) if total <= self.expected => {
                s.produced = total;
                s.complete = total == self.expected;
                true
            }
            _ => {
                drop(s);
                self.fail();
                false
            }
        }
    }
    pub(in crate::runtime) fn empty(&self) -> bool {
        self.expected == 0 && self.produced(0)
    }
    fn finish(&self, state: &'static str, code: Option<&'static str>) {
        let mut s = self.status.lock().unwrap_or_else(|p| p.into_inner());
        if s.state == "accepted" {
            s.state = state;
            s.code = code;
            drop(s);
            self.wake.wake();
            self.ended.notify_waiters();
        }
    }
    pub(in crate::runtime) fn cancel(&self) {
        self.finish("interrupted", None);
    }
    pub(in crate::runtime) fn timeout(&self) {
        self.finish("interrupted", Some("timeout"));
    }
    pub(in crate::runtime) fn fail(&self) {
        self.finish("failed", Some("io_failed"));
    }
    pub(in crate::runtime) fn fail_with(&self, code: &'static str) {
        self.finish("failed", Some(code));
    }
    pub(in crate::runtime) fn snapshot(&self) -> (&'static str, Option<&'static str>) {
        let s = self.status.lock().unwrap_or_else(|p| p.into_inner());
        (s.state, s.code)
    }
    pub(in crate::runtime) async fn ended(&self) {
        loop {
            let notified = self.ended.notified();
            tokio::pin!(notified);
            notified.as_mut().enable();
            if self.snapshot().0 != "accepted" {
                return;
            }
            notified.await;
        }
    }
    pub(in crate::runtime) fn authorize(
        &self,
        poll: &mut dyn FnMut() -> Poll<io::Result<usize>>,
    ) -> Option<Poll<io::Result<usize>>> {
        let mut allowed = false;
        let result = (self.physical.authorize)(&mut || {
            let s = self.status.lock().unwrap_or_else(|p| p.into_inner());
            if s.state != "accepted" || Instant::now() >= self.deadline {
                return Poll::Ready(Err(stopped()));
            }
            allowed = true;
            poll()
        });
        if allowed { result } else { None }
    }
    fn final_flush(
        &self,
        poll: &mut dyn FnMut() -> Poll<io::Result<usize>>,
    ) -> Option<Poll<io::Result<usize>>> {
        let mut allowed = false;
        let mut notify = false;
        let result = (self.physical.authorize)(&mut || {
            let mut s = self.status.lock().unwrap_or_else(|p| p.into_inner());
            if s.state != "accepted" || Instant::now() >= self.deadline {
                return Poll::Ready(Err(stopped()));
            }
            allowed = true;
            let result = poll();
            if matches!(result, Poll::Ready(Ok(_))) {
                if s.complete && s.produced == self.expected {
                    s.state = "sent";
                } else {
                    s.state = "failed";
                    s.code = Some("io_failed");
                }
                notify = true;
            }
            result
        });
        if notify {
            self.wake.wake();
            self.ended.notify_waiters();
        }
        if allowed { result } else { None }
    }
}
fn stopped() -> io::Error {
    io::Error::new(io::ErrorKind::ConnectionAborted, "download stopped")
}
pub(super) struct GuardedIo<T> {
    inner: T,
    slot: WriteSlot,
    timer: Pin<Box<Sleep>>,
    last_progress: Instant,
    active: bool,
}
impl<T> GuardedIo<T> {
    pub(super) fn new(inner: T, slot: WriteSlot) -> Self {
        let now = Instant::now();
        Self {
            inner,
            slot,
            timer: Box::pin(tokio::time::sleep_until(now + Duration::from_secs(15))),
            last_progress: now,
            active: false,
        }
    }
    fn ready(&mut self, cx: &mut Context<'_>, guard: &Guard) -> io::Result<()> {
        if !self.active {
            self.active = true;
            self.last_progress = Instant::now();
        }
        guard.wake.register(cx.waker());
        let deadline = guard
            .deadline
            .min(self.last_progress + Duration::from_secs(15));
        self.timer.as_mut().reset(deadline);
        if self.timer.as_mut().poll(cx).is_ready() {
            guard.finish("interrupted", Some("timeout"));
            return Err(stopped());
        }
        Ok(())
    }
}
impl<T: AsyncRead + Unpin> AsyncRead for GuardedIo<T> {
    fn poll_read(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &mut ReadBuf<'_>,
    ) -> Poll<io::Result<()>> {
        Pin::new(&mut self.inner).poll_read(cx, buf)
    }
}
impl<T: AsyncWrite + Unpin> AsyncWrite for GuardedIo<T> {
    fn poll_write(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &[u8],
    ) -> Poll<io::Result<usize>> {
        let Some(g) = self.slot.get() else {
            return Pin::new(&mut self.inner).poll_write(cx, buf);
        };
        if self.ready(cx, &g).is_err() {
            return Poll::Ready(Err(stopped()));
        }
        let result = g.authorize(&mut || Pin::new(&mut self.inner).poll_write(cx, buf));
        match result {
            Some(Poll::Ready(Ok(n))) => {
                if n > 0 {
                    self.last_progress = Instant::now();
                }
                Poll::Ready(Ok(n))
            }
            Some(Poll::Ready(Err(e))) => {
                g.fail();
                Poll::Ready(Err(e))
            }
            Some(Poll::Pending) => Poll::Pending,
            None => {
                g.cancel();
                Poll::Ready(Err(stopped()))
            }
        }
    }
    fn poll_flush(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        let Some(g) = self.slot.get() else {
            return Pin::new(&mut self.inner).poll_flush(cx);
        };
        if self.ready(cx, &g).is_err() {
            return Poll::Ready(Err(stopped()));
        }
        match g.authorize(&mut || Pin::new(&mut self.inner).poll_flush(cx).map_ok(|()| 0)) {
            Some(Poll::Ready(Ok(_))) => {
                self.last_progress = Instant::now();
                Poll::Ready(Ok(()))
            }
            Some(Poll::Ready(Err(e))) => {
                g.fail();
                Poll::Ready(Err(e))
            }
            Some(Poll::Pending) => Poll::Pending,
            None => {
                g.cancel();
                Poll::Ready(Err(stopped()))
            }
        }
    }
    fn poll_shutdown(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        let Some(g) = self.slot.get() else {
            return Pin::new(&mut self.inner).poll_shutdown(cx);
        };
        if g.snapshot().0 == "sent" {
            return Pin::new(&mut self.inner).poll_shutdown(cx);
        }
        if self.ready(cx, &g).is_err() {
            return Poll::Ready(Err(stopped()));
        }
        #[cfg(test)]
        {
            if g.snapshot().0 != "accepted" {
                return Poll::Ready(Err(stopped()));
            }
            let pause = g.pause.lock().unwrap_or_else(|p| p.into_inner()).clone();
            if let Some(pause) = pause
                && pause.poll(cx).is_pending()
            {
                return Poll::Pending;
            }
        }
        match g.final_flush(&mut || Pin::new(&mut self.inner).poll_flush(cx).map_ok(|()| 0)) {
            Some(Poll::Ready(Ok(_))) => Pin::new(&mut self.inner).poll_shutdown(cx),
            Some(Poll::Ready(Err(e))) => {
                g.fail();
                Poll::Ready(Err(e))
            }
            Some(Poll::Pending) => Poll::Pending,
            None => {
                g.cancel();
                Poll::Ready(Err(stopped()))
            }
        }
    }
}
impl<T> Drop for GuardedIo<T> {
    fn drop(&mut self) {
        if let Some(g) = self.slot.get() {
            g.fail();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::io::AsyncWriteExt;

    fn guard(length: u64) -> Arc<Guard> {
        Guard::new(
            Arc::new(PhysicalWrite {
                deadline: None,
                authorize: Box::new(|poll| Some(poll())),
            }),
            length,
            Instant::now() + Duration::from_secs(180),
        )
    }

    #[tokio::test]
    async fn empty_requires_final_flush_and_cancel_wins() {
        let g = guard(0);
        assert!(g.empty());
        assert_eq!(g.snapshot().0, "accepted");
        let slot = WriteSlot::default();
        assert!(slot.arm(g.clone()));
        assert!(!slot.arm(guard(0)));
        let (io, _peer) = tokio::io::duplex(128);
        let mut io = GuardedIo::new(io, slot);
        g.cancel();
        assert!(io.shutdown().await.is_err());
        assert_eq!(g.snapshot(), ("interrupted", None));
    }

    #[tokio::test]
    async fn shutdown_marks_sent_only_after_matching_body() {
        let g = guard(3);
        let slot = WriteSlot::default();
        assert!(slot.arm(g.clone()));
        let (io, _peer) = tokio::io::duplex(128);
        let mut io = GuardedIo::new(io, slot);
        assert!(g.produced(3));
        io.write_all(b"abc").await.unwrap();
        assert_eq!(g.snapshot().0, "accepted");
        io.shutdown().await.unwrap();
        assert_eq!(g.snapshot(), ("sent", None));
        g.cancel();
        assert_eq!(g.snapshot().0, "sent");
    }

    struct PendingFlush;
    impl AsyncWrite for PendingFlush {
        fn poll_write(
            self: Pin<&mut Self>,
            _: &mut Context<'_>,
            bytes: &[u8],
        ) -> Poll<io::Result<usize>> {
            Poll::Ready(Ok(bytes.len()))
        }
        fn poll_flush(self: Pin<&mut Self>, _: &mut Context<'_>) -> Poll<io::Result<()>> {
            Poll::Pending
        }
        fn poll_shutdown(self: Pin<&mut Self>, _: &mut Context<'_>) -> Poll<io::Result<()>> {
            Poll::Ready(Ok(()))
        }
    }
    #[tokio::test]
    async fn cancel_wakes_pending_final_flush() {
        let g = guard(0);
        assert!(g.empty());
        let slot = WriteSlot::default();
        assert!(slot.arm(g.clone()));
        let mut io = GuardedIo::new(PendingFlush, slot);
        let writer = tokio::spawn(async move { io.shutdown().await });
        tokio::task::yield_now().await;
        assert_eq!(g.snapshot().0, "accepted");
        g.cancel();
        assert!(
            tokio::time::timeout(Duration::from_secs(1), writer)
                .await
                .unwrap()
                .unwrap()
                .is_err()
        );
        assert_eq!(g.snapshot().0, "interrupted");
    }

    #[tokio::test(start_paused = true)]
    async fn pending_flush_times_out_on_idle_and_whole_deadline() {
        for whole in [Duration::from_secs(180), Duration::from_secs(4)] {
            let g = Guard::new(
                Arc::new(PhysicalWrite {
                    deadline: None,
                    authorize: Box::new(|poll| Some(poll())),
                }),
                0,
                Instant::now() + whole,
            );
            assert!(g.empty());
            let slot = WriteSlot::default();
            assert!(slot.arm(g.clone()));
            let mut io = GuardedIo::new(PendingFlush, slot);
            let writer = tokio::spawn(async move { io.shutdown().await });
            tokio::task::yield_now().await;
            let remaining = if whole < Duration::from_secs(15) {
                whole
            } else {
                Duration::from_secs(15)
            };
            tokio::time::advance(remaining).await;
            assert!(writer.await.unwrap().is_err());
            assert_eq!(g.snapshot(), ("interrupted", Some("timeout")));
        }
    }
    #[tokio::test]
    async fn incomplete_body_fails_shutdown_and_empty_body_can_be_sent() {
        let incomplete = guard(3);
        assert!(incomplete.produced(2));
        let slot = WriteSlot::default();
        assert!(slot.arm(incomplete.clone()));
        let (io, _peer) = tokio::io::duplex(128);
        let mut io = GuardedIo::new(io, slot);
        io.shutdown().await.unwrap();
        assert_eq!(incomplete.snapshot(), ("failed", Some("io_failed")));
        let empty = guard(0);
        assert!(empty.empty());
        let slot = WriteSlot::default();
        assert!(slot.arm(empty.clone()));
        let (io, _peer) = tokio::io::duplex(128);
        let mut io = GuardedIo::new(io, slot);
        io.shutdown().await.unwrap();
        assert_eq!(empty.snapshot(), ("sent", None));
    }
    #[tokio::test]
    async fn ordinary_io_needs_no_guard() {
        let (io, mut peer) = tokio::io::duplex(128);
        let mut io = GuardedIo::new(io, WriteSlot::default());
        io.write_all(b"ok").await.unwrap();
        io.shutdown().await.unwrap();
        let mut data = Vec::new();
        tokio::io::AsyncReadExt::read_to_end(&mut peer, &mut data)
            .await
            .unwrap();
        assert_eq!(data, b"ok");
    }
}
