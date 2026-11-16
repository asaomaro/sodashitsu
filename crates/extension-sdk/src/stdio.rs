//! Process stdio is a single owner, with no uncancellable blocking read thread.
use crate::{Options, Result, Session};
impl Session {
    /// Exclusively owns SDK access to process stdin/stdout. Log only to stderr.
    /// Linux requires pollable descriptors and an IO/time-enabled Tokio runtime.
    /// A successful connection permanently claims stdio for this process.
    pub async fn stdio(options: Options) -> Result<Self> {
        #[cfg(target_os = "linux")]
        {
            linux::connect(options).await
        }
        #[cfg(not(target_os = "linux"))]
        {
            let _ = options;
            Err(crate::Error::new(crate::ErrorKind::Unsupported))
        }
    }
}

#[cfg(target_os = "linux")]
mod linux {
    use super::*;
    use crate::{Error, ErrorKind};
    use nix::{
        fcntl::{FcntlArg, OFlag, fcntl},
        unistd,
    };
    use std::{
        io,
        os::fd::{AsFd, AsRawFd, BorrowedFd, OwnedFd, RawFd},
        pin::Pin,
        sync::{
            Arc, OnceLock,
            atomic::{AtomicU8, Ordering},
        },
        task::{Context, Poll, ready},
    };
    use tokio::{
        io::Interest,
        io::{AsyncRead, AsyncWrite, ReadBuf, unix::AsyncFd},
    };
    static STATE: OnceLock<Arc<AtomicU8>> = OnceLock::new();
    struct Claim(Arc<AtomicU8>);
    impl Claim {
        fn acquire(state: Arc<AtomicU8>) -> Result<Arc<Self>> {
            state
                .compare_exchange(0, 1, Ordering::AcqRel, Ordering::Acquire)
                .map_err(|_| Error::new(ErrorKind::AlreadyClaimed))?;
            Ok(Arc::new(Self(state)))
        }
        fn commit(&self) {
            self.0.store(2, Ordering::Release);
        }
    }
    impl Drop for Claim {
        fn drop(&mut self) {
            let _ = self
                .0
                .compare_exchange(1, 0, Ordering::AcqRel, Ordering::Acquire);
        }
    }
    struct Restore {
        input: OwnedFd,
        output: OwnedFd,
        read_flags: OFlag,
        write_flags: OFlag,
        _claim: Arc<Claim>,
    }
    impl Drop for Restore {
        fn drop(&mut self) {
            let _ = fcntl(&self.input, FcntlArg::F_SETFL(self.read_flags));
            let _ = fcntl(&self.output, FcntlArg::F_SETFL(self.write_flags));
        }
    }
    struct FlaggedFd {
        restore: Arc<Restore>,
        input: bool,
    }
    impl FlaggedFd {
        fn fd(&self) -> &OwnedFd {
            if self.input {
                &self.restore.input
            } else {
                &self.restore.output
            }
        }
    }
    impl AsRawFd for FlaggedFd {
        fn as_raw_fd(&self) -> RawFd {
            self.fd().as_raw_fd()
        }
    }
    struct Pipe(AsyncFd<FlaggedFd>);
    fn transport() -> Error {
        Error::new(ErrorKind::Transport)
    }
    fn flags(fd: impl AsFd) -> Result<OFlag> {
        fcntl(fd, FcntlArg::F_GETFL)
            .map(OFlag::from_bits_retain)
            .map_err(|_| transport())
    }
    fn register(fd: FlaggedFd, interest: Interest) -> Result<Pipe> {
        // SAFETY: the private Restore owner holds both valid OwnedFds until the
        // last adapter drops. Each adapter always returns its own same descriptor;
        // neither descriptor is exposed for replacement/close. AsyncFd deregisters
        // before dropping its FlaggedFd; the last Arc then restores both flags
        // and closes both descriptors. No raw FD ownership conversion occurs.
        unsafe { AsyncFd::register_with_interest(fd, interest) }
            .map(Pipe)
            .map_err(|failure| {
                let (fd, error) = failure.into_parts();
                drop(fd);
                Error::new(if error.raw_os_error() == Some(nix::libc::EPERM) {
                    ErrorKind::Unsupported
                } else {
                    ErrorKind::Transport
                })
            })
    }
    fn adapters(
        input: BorrowedFd<'_>,
        output: BorrowedFd<'_>,
        claim: Arc<Claim>,
    ) -> Result<(Pipe, Pipe)> {
        // Both snapshots precede either mutation, including aliased descriptions.
        let input = input.try_clone_to_owned().map_err(|_| transport())?;
        let output = output.try_clone_to_owned().map_err(|_| transport())?;
        let read_flags = flags(&input)?;
        let write_flags = flags(&output)?;
        let restore = Arc::new(Restore {
            input,
            output,
            read_flags,
            write_flags,
            _claim: claim,
        });
        fcntl(
            &restore.input,
            FcntlArg::F_SETFL(read_flags | OFlag::O_NONBLOCK),
        )
        .map_err(|_| transport())?;
        fcntl(
            &restore.output,
            FcntlArg::F_SETFL(write_flags | OFlag::O_NONBLOCK),
        )
        .map_err(|_| transport())?;
        let input = FlaggedFd {
            restore: restore.clone(),
            input: true,
        };
        let output = FlaggedFd {
            restore,
            input: false,
        };
        Ok((
            register(input, Interest::READABLE)?,
            register(output, Interest::WRITABLE)?,
        ))
    }
    pub(super) async fn connect(options: Options) -> Result<Session> {
        let claim = Claim::acquire(STATE.get_or_init(|| Arc::new(AtomicU8::new(0))).clone())?;
        let (reader, writer) = adapters(
            std::io::stdin().as_fd(),
            std::io::stdout().as_fd(),
            claim.clone(),
        )?;
        let session = Session::connect(reader, writer, options).await?;
        claim.commit();
        Ok(session)
    }
    impl AsyncRead for Pipe {
        fn poll_read(
            self: Pin<&mut Self>,
            cx: &mut Context<'_>,
            buf: &mut ReadBuf<'_>,
        ) -> Poll<io::Result<()>> {
            if buf.remaining() == 0 {
                return Poll::Ready(Ok(()));
            }
            loop {
                let mut guard = ready!(self.0.poll_read_ready(cx))?;
                match guard.try_io(|inner| {
                    unistd::read(inner.get_ref().fd(), buf.initialize_unfilled())
                        .map_err(io::Error::from)
                }) {
                    Ok(Ok(count)) => {
                        buf.advance(count);
                        return Poll::Ready(Ok(()));
                    }
                    Ok(Err(error)) if error.kind() == io::ErrorKind::Interrupted => continue,
                    Ok(Err(error)) => return Poll::Ready(Err(error)),
                    Err(_) => continue,
                }
            }
        }
    }
    impl AsyncWrite for Pipe {
        fn poll_write(
            self: Pin<&mut Self>,
            cx: &mut Context<'_>,
            buf: &[u8],
        ) -> Poll<io::Result<usize>> {
            if buf.is_empty() {
                return Poll::Ready(Ok(0));
            }
            loop {
                let mut guard = ready!(self.0.poll_write_ready(cx))?;
                match guard.try_io(|inner| {
                    unistd::write(inner.get_ref().fd(), buf).map_err(io::Error::from)
                }) {
                    Ok(Err(error)) if error.kind() == io::ErrorKind::Interrupted => continue,
                    Ok(result) => return Poll::Ready(result),
                    Err(_) => continue,
                }
            }
        }
        fn poll_flush(self: Pin<&mut Self>, _: &mut Context<'_>) -> Poll<io::Result<()>> {
            Poll::Ready(Ok(()))
        }
        // Pipe writes are unbuffered. The owned clone closes when its IO owner ends.
        fn poll_shutdown(self: Pin<&mut Self>, _: &mut Context<'_>) -> Poll<io::Result<()>> {
            Poll::Ready(Ok(()))
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;
        use std::{future::Future, task::Waker, time::Duration};
        use tokio::{
            io::{AsyncReadExt, AsyncWriteExt},
            time::timeout,
        };
        fn state() -> Arc<AtomicU8> {
            Arc::new(AtomicU8::new(0))
        }
        #[tokio::test]
        async fn actual_pipes_read_write_backpressure_and_restore_flags() {
            let (input, peer_write) = unistd::pipe().unwrap();
            let (peer_read, output) = unistd::pipe().unwrap();
            let before_read = flags(&input).unwrap();
            let before_write = flags(&output).unwrap();
            let state = state();
            let claim = Claim::acquire(state.clone()).unwrap();
            let (mut reader, mut writer) =
                adapters(input.as_fd(), output.as_fd(), claim.clone()).unwrap();
            drop(claim);
            assert!(flags(&input).unwrap().contains(OFlag::O_NONBLOCK));
            assert!(flags(&output).unwrap().contains(OFlag::O_NONBLOCK));
            let mut buf = [0; 4];
            let mut read = Box::pin(reader.read_exact(&mut buf));
            assert!(
                read.as_mut()
                    .poll(&mut Context::from_waker(Waker::noop()))
                    .is_pending()
            );
            unistd::write(&peer_write, b"test").unwrap();
            timeout(Duration::from_secs(2), read)
                .await
                .unwrap()
                .unwrap();
            assert_eq!(&buf, b"test");
            writer.write_all(b"pipe").await.unwrap();
            let mut output_buf = [0; 4];
            assert_eq!(unistd::read(&peer_read, &mut output_buf).unwrap(), 4);
            assert_eq!(&output_buf, b"pipe");
            let fill = [b'x'; 4096];
            loop {
                match unistd::write(&output, &fill) {
                    Ok(_) => {}
                    Err(nix::errno::Errno::EAGAIN) => break,
                    Err(e) => panic!("{e}"),
                }
            }
            let mut write = Box::pin(writer.write_all(b"queued"));
            assert!(
                write
                    .as_mut()
                    .poll(&mut Context::from_waker(Waker::noop()))
                    .is_pending()
            );
            let mut drain = [0; 8192];
            assert!(unistd::read(&peer_read, &mut drain).unwrap() > 0);
            timeout(Duration::from_secs(2), write)
                .await
                .unwrap()
                .unwrap();
            drop(reader);
            assert!(flags(&input).unwrap().contains(OFlag::O_NONBLOCK));
            assert_eq!(state.load(Ordering::Acquire), 1);
            drop(writer);
            assert_eq!(flags(&input).unwrap(), before_read);
            assert_eq!(flags(&output).unwrap(), before_write);
            assert_eq!(state.load(Ordering::Acquire), 0);
        }
        #[tokio::test]
        async fn constructor_failure_restores_input_and_releases_claim_after_adapters_drop() {
            let (input, _peer_write) = unistd::pipe().unwrap();
            let invalid = std::fs::File::open("/dev/null").unwrap();
            let before = flags(&input).unwrap();
            let invalid_before = flags(&invalid).unwrap();
            let state = state();
            let claim = Claim::acquire(state.clone()).unwrap();
            let result = adapters(input.as_fd(), invalid.as_fd(), claim.clone());
            assert!(matches!(result,Err(error) if error.kind()==ErrorKind::Unsupported));
            assert_eq!(flags(&input).unwrap(), before);
            assert_eq!(flags(&invalid).unwrap(), invalid_before);
            drop(claim);
            assert_eq!(state.load(Ordering::Acquire), 0);
        }
        #[tokio::test]
        async fn aliased_descriptors_capture_original_flags_before_either_mutation() {
            let (socket, _peer) = std::os::unix::net::UnixStream::pair().unwrap();
            let original = flags(&socket).unwrap();
            let state = state();
            let claim = Claim::acquire(state.clone()).unwrap();
            let (reader, writer) = adapters(socket.as_fd(), socket.as_fd(), claim.clone()).unwrap();
            drop(reader);
            assert!(
                flags(&socket).unwrap().contains(OFlag::O_NONBLOCK),
                "live aliased writer must stay nonblocking"
            );
            drop(writer);
            assert_eq!(flags(&socket).unwrap(), original);
            claim.commit();
            drop(claim);
            assert_eq!(
                Claim::acquire(state).err().unwrap().kind(),
                ErrorKind::AlreadyClaimed
            );
        }
        #[tokio::test]
        async fn successful_session_close_restores_flags_and_preserves_original_descriptors() {
            let (input, peer_write) = unistd::pipe().unwrap();
            let (peer_read, output) = unistd::pipe().unwrap();
            let before_read = flags(&input).unwrap();
            let before_write = flags(&output).unwrap();
            let state = state();
            let claim = Claim::acquire(state.clone()).unwrap();
            let (reader, writer) = adapters(input.as_fd(), output.as_fd(), claim.clone()).unwrap();
            let hello = serde_json::json!({"type":"ext.hello","v":1,"runId":"9909396f-0463-4099-82af-95ac6815ec65","extension":{"id":"test","scope":"user"},"allow":[],"onUnresponsive":"pass","methods":["ext.features","ext.panes"],"events":["ext.hello","ext.result","ext.error","ext.dropped","ext.panes"],"display":{"features":[],"scriptEnabled":false,"limits":{}},"limits":{"lineBytes":4194304,"requestsPerSec":50,"inputBytesPerSec":2097152,"outQueueLines":512,"displays":16,"displayBytes":8388608}});
            let mut line = serde_json::to_vec(&hello).unwrap();
            line.push(b'\n');
            assert_eq!(unistd::write(&peer_write, &line).unwrap(), line.len());
            let session = Session::connect(reader, writer, Options::default())
                .await
                .unwrap();
            claim.commit();
            drop(claim);
            assert!(session.close().await.unwrap().transport_closed);
            assert_eq!(flags(&input).unwrap(), before_read);
            assert_eq!(flags(&output).unwrap(), before_write);
            assert_eq!(
                Claim::acquire(state).err().unwrap().kind(),
                ErrorKind::AlreadyClaimed
            );
            assert_eq!(unistd::write(&output, b"original").unwrap(), 8);
            let mut bytes = [0; 8];
            assert_eq!(unistd::read(&peer_read, &mut bytes).unwrap(), 8);
            assert_eq!(&bytes, b"original");
        }
        #[tokio::test]
        async fn constructor_cancel_ends_pending_pipe_read_and_restores_both_fd_flags() {
            let (input, peer_write) = unistd::pipe().unwrap();
            let (_peer_read, output) = unistd::pipe().unwrap();
            let rflags = flags(&input).unwrap();
            let wflags = flags(&output).unwrap();
            let state = state();
            let claim = Claim::acquire(state.clone()).unwrap();
            let (reader, writer) = adapters(input.as_fd(), output.as_fd(), claim.clone()).unwrap();
            drop(claim);
            // No hello: cancelling connect must stop an actual pending pipe read.
            let mut connect = Box::pin(Session::connect(reader, writer, Options::default()));
            assert!(
                connect
                    .as_mut()
                    .poll(&mut Context::from_waker(Waker::noop()))
                    .is_pending()
            );
            drop(connect);
            timeout(Duration::from_secs(2), async {
                while state.load(Ordering::Acquire) != 0 {
                    tokio::task::yield_now().await;
                }
            })
            .await
            .unwrap();
            assert_eq!(flags(&input).unwrap(), rflags);
            assert_eq!(flags(&output).unwrap(), wflags);
            drop(peer_write);
        }
    }
}
