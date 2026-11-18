//! Cancellable pipe/socket IO on a current-thread runtime, without stdin workers.
use super::{
    super::{Error, Result},
    endpoint::Located,
    io,
};
use nix::{
    fcntl::{FcntlArg, FdFlag, OFlag, fcntl},
    sys::stat::{SFlag, fstat},
    unistd,
};
use sodashitsu_machines::{
    control::Control,
    wire::{Decoder, Encoder},
};
use std::{
    os::fd::{AsFd, OwnedFd},
    pin::Pin,
    task::{Context, Poll, ready},
    time::Duration,
};
use tokio::io::{AsyncRead, AsyncWrite, AsyncWriteExt, Interest, ReadBuf, unix::AsyncFd};

struct Pipe {
    fd: AsyncFd<OwnedFd>,
    old_flags: OFlag,
}
fn os(error: nix::errno::Errno) -> std::io::Error {
    std::io::Error::from_raw_os_error(error as i32)
}
impl Pipe {
    fn new(source: impl AsFd, interest: Interest) -> Result<Self> {
        let fd = unistd::dup(&source).map_err(|_| Error::Unavailable)?;
        fcntl(&fd, FcntlArg::F_SETFD(FdFlag::FD_CLOEXEC)).map_err(|_| Error::Unavailable)?;
        let kind = SFlag::from_bits_truncate(fstat(&fd).map_err(|_| Error::Unavailable)?.st_mode)
            & SFlag::S_IFMT;
        // Never change the inherited flags of a user's terminal or block the
        // sole runtime thread on an unpollable regular/device file.
        if kind != SFlag::S_IFIFO && kind != SFlag::S_IFSOCK {
            return Err(Error::Unsupported);
        }
        let old_flags = OFlag::from_bits_truncate(
            fcntl(&fd, FcntlArg::F_GETFL).map_err(|_| Error::Unavailable)?,
        );
        fcntl(&fd, FcntlArg::F_SETFL(old_flags | OFlag::O_NONBLOCK))
            .map_err(|_| Error::Unavailable)?;
        // SAFETY: this private wrapper owns a freshly duplicated OwnedFd. It
        // never closes/replaces that descriptor or exposes mutable/raw access
        // while registered. All syscalls below borrow this same OwnedFd; only
        // AsyncFd's Drop closes it, after deregistration. The inherited fd is
        // distinct, so its lifetime cannot invalidate this registration.
        let registered = unsafe { AsyncFd::register_with_interest(fd, interest) };
        match registered {
            Ok(fd) => Ok(Self { fd, old_flags }),
            Err(_) => {
                let _ = fcntl(source, FcntlArg::F_SETFL(old_flags));
                Err(Error::Unavailable)
            }
        }
    }
}
impl Drop for Pipe {
    fn drop(&mut self) {
        let _ = fcntl(self.fd.get_ref(), FcntlArg::F_SETFL(self.old_flags));
    }
}
impl AsyncRead for Pipe {
    fn poll_read(
        self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buffer: &mut ReadBuf<'_>,
    ) -> Poll<std::io::Result<()>> {
        if buffer.remaining() == 0 {
            return Poll::Ready(Ok(()));
        }
        loop {
            let mut guard = ready!(self.fd.poll_read_ready(cx))?;
            match guard
                .try_io(|fd| unistd::read(fd.get_ref(), buffer.initialize_unfilled()).map_err(os))
            {
                Ok(Ok(n)) => {
                    buffer.advance(n);
                    return Poll::Ready(Ok(()));
                }
                Ok(Err(e)) if e.kind() == std::io::ErrorKind::Interrupted => continue,
                Ok(Err(e)) => return Poll::Ready(Err(e)),
                Err(_) => continue,
            }
        }
    }
}
impl AsyncWrite for Pipe {
    fn poll_write(
        self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        bytes: &[u8],
    ) -> Poll<std::io::Result<usize>> {
        loop {
            let mut guard = ready!(self.fd.poll_write_ready(cx))?;
            match guard.try_io(|fd| unistd::write(fd.get_ref(), bytes).map_err(os)) {
                Ok(Err(e)) if e.kind() == std::io::ErrorKind::Interrupted => continue,
                Ok(result) => return Poll::Ready(result),
                Err(_) => continue,
            }
        }
    }
    fn poll_flush(self: Pin<&mut Self>, _: &mut Context<'_>) -> Poll<std::io::Result<()>> {
        Poll::Ready(Ok(()))
    }
    fn poll_shutdown(self: Pin<&mut Self>, _: &mut Context<'_>) -> Poll<std::io::Result<()>> {
        Poll::Ready(Ok(()))
    }
}
pub(in crate::runtime) async fn run() -> Result<()> {
    let mut input = Pipe::new(std::io::stdin(), Interest::READABLE)?;
    let mut output = Pipe::new(std::io::stdout(), Interest::WRITABLE)?;
    relay(&mut input, &mut output).await
}
async fn relay<R: AsyncRead + Unpin, W: AsyncWrite + Unpin>(
    input: &mut R,
    output: &mut W,
) -> Result<()> {
    let bootstrap = async {
        let mut decoder = Decoder::new();
        let first = io::read(input, &mut decoder)
            .await?
            .ok_or(Error::InvalidInput)?;
        let Control::Connect { state_dir } = first.control().map_err(|_| Error::InvalidInput)?
        else {
            return Err(Error::InvalidInput);
        };
        let nonce = first.channel_id();
        let located = Located::read(state_dir.as_str().into()).await?;
        let mut socket = located.connect().await?;
        let expected = located.record.instance();
        let attach = Control::Attach {
            expected_instance_id: expected,
        };
        let mut encoder = Encoder::new();
        io::write(
            &mut socket,
            &mut encoder,
            attach.kind(),
            nonce,
            &attach.encode().map_err(|_| Error::Internal)?,
        )
        .await?;
        let mut remote = Decoder::new();
        let hello = io::read(&mut socket, &mut remote)
            .await?
            .ok_or(Error::InvalidInput)?;
        if hello.channel_id() != nonce
            || !matches!(hello.control().map_err(|_| Error::InvalidInput)?, Control::Hello { server_instance_id, .. } if server_instance_id == expected)
        {
            return Err(Error::Unauthorized);
        }
        // Only the proven B Hello reaches stdout. Keep seq1 and the request
        // nonce; subsequent A/B bytes already start at their global seq2.
        io::write(
            output,
            &mut Encoder::new(),
            hello.kind(),
            nonce,
            hello.payload(),
        )
        .await?;
        Ok(socket)
    };
    let mut socket = tokio::time::timeout(Duration::from_secs(5), bootstrap)
        .await
        .map_err(|_| Error::Unavailable)??;
    let (mut remote_read, mut remote_write) = socket.split();
    tokio::select! {
        result = tokio::io::copy(input, &mut remote_write) => {
            result.map_err(|_| Error::Unavailable)?;
            remote_write.shutdown().await.map_err(|_| Error::Unavailable)
        },
        result = tokio::io::copy(&mut remote_read, output) => {
            result.map_err(|_| Error::Unavailable)?;
            output.flush().await.map_err(|_| Error::Unavailable)
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::runtime::http::AgentHttpFixture;
    use sodashitsu_machines::{RemoteDirectory, control::Role};
    use tokio::{io::AsyncReadExt, net::UnixStream};
    fn id() -> uuid::Uuid {
        sodashitsu_domain::new_id().unwrap()
    }
    #[tokio::test]
    async fn unproven_hello_nonce_or_instance_never_reaches_binary_stdout() {
        use crate::runtime::{bridge::endpoint, lifecycle::Clients, storage::StateFiles};
        use std::os::unix::fs::DirBuilderExt;
        for wrong_instance in [false, true] {
            let root = std::env::temp_dir().join(format!("soda-bridge-hello-{}", id()));
            std::fs::DirBuilder::new()
                .mode(0o700)
                .create(&root)
                .unwrap();
            let (files, _) = StateFiles::open(root.clone(), Clients::new())
                .await
                .unwrap();
            let instance = id();
            let (listener, published) = endpoint::bind(files.clone(), instance).await.unwrap();
            let (mut input, mut bridge_input) = UnixStream::pair().unwrap();
            let (mut bridge_output, mut output) = UnixStream::pair().unwrap();
            let child =
                tokio::spawn(async move { relay(&mut bridge_input, &mut bridge_output).await });
            let fake = tokio::spawn(async move {
                let (mut socket, _) = listener.accept().await.unwrap();
                let attach = io::read(&mut socket, &mut Decoder::new())
                    .await
                    .unwrap()
                    .unwrap();
                assert!(
                    matches!(attach.control().unwrap(),Control::Attach { expected_instance_id } if expected_instance_id==instance)
                );
                let hello = Control::Hello {
                    server_instance_id: if wrong_instance { id() } else { instance },
                    capabilities: sodashitsu_machines::control::CAPABILITIES
                        .iter()
                        .map(|s| (*s).to_owned())
                        .collect(),
                };
                let nonce = if wrong_instance {
                    attach.channel_id()
                } else {
                    id()
                };
                io::write(
                    &mut socket,
                    &mut Encoder::new(),
                    hello.kind(),
                    nonce,
                    &hello.encode().unwrap(),
                )
                .await
                .unwrap();
            });
            let connect = Control::Connect {
                state_dir: RemoteDirectory::parse(root.to_str().unwrap()).unwrap(),
            };
            io::write(
                &mut input,
                &mut Encoder::new(),
                connect.kind(),
                id(),
                &connect.encode().unwrap(),
            )
            .await
            .unwrap();
            let result = tokio::time::timeout(Duration::from_secs(5), child)
                .await
                .unwrap()
                .unwrap();
            let mut bytes = Vec::new();
            output.read_to_end(&mut bytes).await.unwrap();
            fake.await.unwrap();
            published.cleanup().await.unwrap();
            drop(published);
            drop(files);
            std::fs::remove_dir_all(root).unwrap();
            assert_eq!(result, Err(Error::Unauthorized));
            assert!(bytes.is_empty());
        }
    }
    #[tokio::test]
    async fn private_owned_pollable_fd_cancellation_and_drop_restore_original_flags() {
        let (left, mut right) = std::os::unix::net::UnixStream::pair().unwrap();
        let original = fcntl(&left, FcntlArg::F_GETFL).unwrap();
        let mut pipe = Pipe::new(&left, Interest::READABLE).unwrap();
        assert!(
            OFlag::from_bits_truncate(fcntl(&left, FcntlArg::F_GETFL).unwrap())
                .contains(OFlag::O_NONBLOCK)
        );
        let mut byte = [0];
        assert!(
            tokio::time::timeout(Duration::from_millis(1), pipe.read_exact(&mut byte))
                .await
                .is_err()
        );
        std::io::Write::write_all(&mut right, b"z").unwrap();
        pipe.read_exact(&mut byte).await.unwrap();
        assert_eq!(byte, [b'z']);
        drop(pipe);
        assert_eq!(fcntl(&left, FcntlArg::F_GETFL).unwrap(), original);
        let file = std::fs::File::open("/dev/null").unwrap();
        let flags = fcntl(&file, FcntlArg::F_GETFL).unwrap();
        assert!(Pipe::new(&file, Interest::READABLE).is_err());
        assert_eq!(fcntl(&file, FcntlArg::F_GETFL).unwrap(), flags);
    }
    #[tokio::test]
    async fn actual_connect_attach_hello_relay_preserves_sequences_and_remote_eof_exits_with_stdin_open()
     {
        let f = AgentHttpFixture::new().await;
        let state = f.config.state_dir.clone();
        let (mut input, mut bridge_input) = UnixStream::pair().unwrap();
        let (mut bridge_output, mut output) = UnixStream::pair().unwrap();
        let child = tokio::spawn(async move { relay(&mut bridge_input, &mut bridge_output).await });
        let nonce = id();
        let mut encoder = Encoder::new();
        let mut decoder = Decoder::new();
        let connect = Control::Connect {
            state_dir: RemoteDirectory::parse(state.to_str().unwrap()).unwrap(),
        };
        io::write(
            &mut input,
            &mut encoder,
            connect.kind(),
            nonce,
            &connect.encode().unwrap(),
        )
        .await
        .unwrap();
        let hello = io::read(&mut output, &mut decoder).await.unwrap().unwrap();
        let expected = Located::read(state).await.unwrap().record.instance();
        assert_eq!(hello.sequence(), 1);
        assert_eq!(hello.channel_id(), nonce);
        assert!(
            matches!(hello.control().unwrap(),Control::Hello { server_instance_id,.. } if server_instance_id==expected)
        );
        let request = id();
        let open = Control::RealmOpen {
            request_id: request,
            role: Role::TerminalClient,
        };
        io::write(
            &mut input,
            &mut encoder,
            open.kind(),
            nonce,
            &open.encode().unwrap(),
        )
        .await
        .unwrap();
        let ready = io::read(&mut output, &mut decoder).await.unwrap().unwrap();
        assert_eq!(ready.sequence(), 2);
        assert!(
            matches!(ready.control().unwrap(),Control::RealmReady { request_id,.. } if request_id==request)
        );
        assert!(f.server.shutdown().await.unwrap().complete);
        assert!(
            tokio::time::timeout(Duration::from_secs(5), child)
                .await
                .unwrap()
                .unwrap()
                .is_ok()
        );
        assert_eq!(output.read(&mut [0]).await.unwrap(), 0);
        drop(input);
        drop(output);
        std::fs::remove_dir_all(f.root).unwrap();
    }
}
