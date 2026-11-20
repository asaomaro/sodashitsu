use sodashitsu_protocol::pane_invocation::{Failure, LINE_BYTES, Reply, Request};
use tokio::{
    io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader},
    net::{UnixStream, unix::SocketAddr},
    time::{Instant, timeout_at},
};

pub(super) enum TransportError {
    Before(&'static str),
    After(&'static str),
    Rejected(Failure),
    WrongOwner,
}

pub(super) async fn exchange(
    address: &SocketAddr,
    request: &Request,
    body: &[u8],
    reply_bytes: usize,
    deadline: Instant,
) -> Result<Vec<u8>, TransportError> {
    use TransportError::{After, Before, Rejected, WrongOwner};

    let mut write_started = false;
    let result = timeout_at(deadline, async {
        let stream = UnixStream::connect_addr(address)
            .await
            .map_err(|_| Before("current pane socket is unavailable"))?;
        if !stream
            .peer_cred()
            .is_ok_and(|peer| peer.uid() == nix::unistd::geteuid().as_raw())
        {
            return Err(WrongOwner);
        }
        let (read, mut write) = stream.into_split();
        let mut reader = BufReader::new(read);
        write
            .write_all(&request.encode())
            .await
            .map_err(|_| Before("project file header could not be sent"))?;
        let mut line = Vec::new();
        (&mut reader)
            .take(LINE_BYTES as u64 + 1)
            .read_until(b'\n', &mut line)
            .await
            .map_err(|_| Before("project file acknowledgement could not be read"))?;
        match Reply::parse(&line) {
            Some(Reply::Running(target)) if target == request.target => {}
            Some(Reply::Rejected(reason)) => return Err(Rejected(reason)),
            _ => return Err(Before("project file acknowledgement is invalid")),
        }
        write_started = true;
        write
            .write_all(body)
            .await
            .map_err(|_| After("project file request could not be sent"))?;
        line.clear();
        reader
            .take(reply_bytes as u64 + 1)
            .read_to_end(&mut line)
            .await
            .map_err(|_| After("project file reply could not be read"))?;
        Ok(line)
    })
    .await;
    const TIMED_OUT: &str = "project file operation timed out";
    match result {
        Ok(result) => result,
        Err(_) if write_started => Err(After(TIMED_OUT)),
        Err(_) => Err(Before(TIMED_OUT)),
    }
}
