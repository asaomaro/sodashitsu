//! Kernel-authenticated local connections to a particular running pane.
use super::{Error, Result, Shared, lifecycle::Status};
use sodashitsu_protocol::pane_invocation::{
    Failure, LINE_BYTES, Operation, Reply, Request, socket_name,
};
use std::{os::linux::net::SocketAddrExt, os::unix::net::SocketAddr, sync::Arc, time::Duration};
use tokio::{
    io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader},
    net::{UnixListener, UnixStream},
    sync::{OwnedSemaphorePermit, Semaphore},
    task::{JoinHandle, JoinSet},
    time::Instant,
};
mod approval_reply;
mod display;
mod preview;
mod project_read;
mod question;
#[cfg(test)]
pub(in crate::runtime) mod test_reporter;

const CONNECTIONS: usize = 16;
const PREVIEW_WAITERS: usize = 16;
const DEADLINE: Duration = Duration::from_secs(2);

/// The constructor is confined to the socket handler after checking its peer.
pub(super) struct Authenticated {
    request: Request,
    deadline: Instant,
}

impl Authenticated {
    pub(super) fn request(&self) -> &Request {
        &self.request
    }

    pub(super) fn into_request(self) -> Request {
        self.request
    }

    pub(super) fn expired(&self) -> bool {
        Instant::now() >= self.deadline
    }

    pub(super) fn deadline(&self) -> Instant {
        self.deadline
    }

    #[cfg(test)]
    pub(super) fn for_test(request: Request, deadline: Instant) -> Self {
        Self { request, deadline }
    }
}

pub(super) struct Endpoint {
    listener: UnixListener,
    name: String,
}

impl Endpoint {
    pub(super) fn bind() -> Result<Self> {
        let instance = sodashitsu_domain::new_id().map_err(|_| Error::Internal)?;
        let name = socket_name(instance);
        let address = SocketAddr::from_abstract_name(name.as_bytes()).map_err(|_| Error::Bind)?;
        let listener = UnixListener::bind_addr(&address.into()).map_err(|_| Error::Bind)?;
        Ok(Self { listener, name })
    }

    pub(super) fn name(&self) -> &str {
        &self.name
    }

    pub(super) fn start(self, shared: Arc<Shared>) -> JoinHandle<Result<()>> {
        tokio::spawn(run(self.listener, shared))
    }
}

fn peer_is_owner(socket: &UnixStream, expected_uid: u32) -> bool {
    socket
        .peer_cred()
        .is_ok_and(|peer| peer.uid() == expected_uid)
}

async fn run(listener: UnixListener, shared: Arc<Shared>) -> Result<()> {
    let mut status = shared.clients.subscribe();
    let uid = nix::unistd::geteuid().as_raw();
    let mut connections = JoinSet::new();
    let initial = Arc::new(Semaphore::new(CONNECTIONS));
    let mut complete = true;
    let display_bodies = Arc::new(Semaphore::new(4));
    let preview_waiting = Arc::new(Semaphore::new(PREVIEW_WAITERS));
    while shared.clients.status() == Status::Running {
        tokio::select! {
            biased;
            _ = status.changed() => {}
            result = connections.join_next(), if !connections.is_empty() => {
                if matches!(result, Some(Err(_))) {
                    complete = false;
                    shared.clients.fault();
                }
            }
            accepted = async {
                let permit = initial.clone().acquire_owned().await.expect("endpoint keeps the semaphore open");
                listener.accept().await.map(|(socket, _)| (socket, permit))
            } => {
                match accepted {
                    Ok((socket, permit)) => {
                        let deadline = Instant::now() + DEADLINE;
                        connections.spawn(connection(socket, shared.clone(), uid, deadline, permit, display_bodies.clone(), preview_waiting.clone()));
                    }
                    Err(_) => {
                        complete = false;
                        shared.clients.fault();
                    }
                }
            }
        }
    }
    drop(listener);
    while let Some(result) = connections.join_next().await {
        complete &= result.is_ok();
    }
    if complete {
        Ok(())
    } else {
        Err(Error::ShutdownIncomplete)
    }
}

async fn read_line(
    reader: &mut (impl tokio::io::AsyncBufRead + Unpin),
    limit: usize,
) -> std::io::Result<Vec<u8>> {
    let mut line = Vec::new();
    reader
        .take(limit as u64)
        .read_until(b'\n', &mut line)
        .await?;
    Ok(line)
}

async fn connection(
    mut socket: UnixStream,
    shared: Arc<Shared>,
    uid: u32,
    deadline: Instant,
    initial: OwnedSemaphorePermit,
    display_bodies: Arc<Semaphore>,
    preview_waiting: Arc<Semaphore>,
) {
    let mut status = shared.clients.subscribe();
    if shared.clients.status() != Status::Running {
        return;
    }
    if !peer_is_owner(&socket, uid) {
        let response = Reply::Rejected(Failure::Unauthorized).encode();
        let _ = tokio::time::timeout_at(deadline, socket.write_all(&response)).await;
        return;
    }
    let (inbound, mut outbound) = socket.split();
    let mut reader = BufReader::with_capacity(LINE_BYTES, inbound);
    let line = tokio::select! { biased;
        _ = status.changed() => return,
        result = tokio::time::timeout_at(deadline, read_line(&mut reader, LINE_BYTES)) => match result {
            Ok(Ok(line)) if !line.is_empty() => line,
            _ => return,
        },
    };
    let request = match Request::parse(&line) {
        Some(request) if matches!(request.operation, Operation::ApprovalReply(_)) => {
            let authenticated = Authenticated { request, deadline };
            approval_reply::serve(shared, reader, outbound, authenticated).await;
            return;
        }
        Some(request) if matches!(request.operation, Operation::Ask) => {
            let authenticated = Authenticated { request, deadline };
            question::serve(shared, reader, outbound, authenticated, initial).await;
            return;
        }
        Some(request) if request.operation.is_operator_project() => {
            let authenticated = Authenticated { request, deadline };
            project_read::serve(shared, reader, outbound, authenticated, initial).await;
            return;
        }
        Some(request) if matches!(&request.operation, Operation::Preview(_)) => {
            let authenticated = Authenticated { request, deadline };
            preview::serve(shared, reader, outbound, authenticated, initial).await;
            return;
        }
        Some(request) if matches!(&request.operation, Operation::PreviewOpen(_)) => {
            let authenticated = Authenticated { request, deadline };
            preview::serve_open(
                shared,
                reader,
                outbound,
                authenticated,
                initial,
                preview_waiting,
            )
            .await;
            return;
        }
        Some(
            request @ Request {
                operation: Operation::Display(operation),
                ..
            },
        ) => {
            let authenticated = Authenticated { request, deadline };
            display::serve(
                shared,
                reader,
                outbound,
                authenticated,
                operation,
                initial,
                display_bodies,
            )
            .await;
            return;
        }
        request => request,
    };
    let exchange = async {
        let result = match request {
            Some(request) => {
                let authenticated = Authenticated { request, deadline };
                tokio::select! { biased;
                    _ = reader.read_u8() => return,
                    result = shared.panes.current_invocation(authenticated) => result,
                }
            }
            None => Reply::Rejected(Failure::InvalidRequest),
        };
        let _ = outbound.write_all(&result.encode()).await;
    };
    tokio::select! {
        biased;
        _ = status.changed() => {}
        _ = tokio::time::timeout_at(deadline, exchange) => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn kernel_unix_uid_must_equal_the_expected_owner() {
        let (peer, _other) = UnixStream::pair().unwrap();
        let uid = nix::unistd::geteuid().as_raw();
        assert!(peer_is_owner(&peer, uid));
        assert!(!peer_is_owner(&peer, uid.wrapping_add(1)));
    }
}
