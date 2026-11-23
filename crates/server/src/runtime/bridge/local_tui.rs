//! Same-owner terminal access to the existing management router.
use super::{
    super::{Error, Result, Shared, http, lifecycle::Status, transport},
    endpoint::{Located, Published},
};
use crate::auth::{Command, Reply, Secret};
use sodashitsu_management_client::{local_tui::LocalSocket, loopback};
use sodashitsu_protocol::local_tui::{
    ACCEPTED, BOOTSTRAP_HEADER_BYTES, Bootstrap, Operation, REQUEST_BYTES, Request, Scope,
    socket_name,
};
use sodashitsu_tui::connection::Endpoint as TerminalEndpoint;
use std::{
    future::pending, net::SocketAddr, os::linux::net::SocketAddrExt, path::PathBuf, sync::Arc,
    time::Duration,
};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::{UnixListener, UnixStream},
    sync::{OwnedSemaphorePermit, Semaphore},
    time::{Instant, timeout, timeout_at},
};
use uuid::Uuid;

const CONNECTIONS: usize = 16;
const DEADLINE: Duration = Duration::from_secs(5);

pub(in crate::runtime) async fn attach(state_dir: PathBuf) -> Result<(TerminalEndpoint, Secret)> {
    let located = Located::read(state_dir).await?;
    let socket = LocalSocket::new(
        Scope {
            instance: located.record.instance(),
            device: located.root.identity.device,
            inode: located.root.identity.inode,
        },
        located.root.uid,
    );
    let mut stream = socket.begin_session().await.map_err(|error| match error {
        loopback::Error::Unauthorized => Error::Unauthorized,
        _ => Error::Unavailable,
    })?;
    located.verify_current().await?;
    let mut header = [0; BOOTSTRAP_HEADER_BYTES];
    stream
        .read_exact(&mut header)
        .await
        .map_err(|_| Error::Unavailable)?;
    let len = Bootstrap::body_len(header).ok_or(Error::InvalidInput)?;
    let mut bytes = header.to_vec();
    bytes.resize(header.len() + len, 0);
    stream
        .read_exact(&mut bytes[header.len()..])
        .await
        .map_err(|_| Error::Unavailable)?;
    let grant = Bootstrap::decode(&bytes).ok_or(Error::InvalidInput)?;
    let session = Secret::parse(grant.session).map_err(|_| Error::Unauthorized)?;
    let endpoint =
        TerminalEndpoint::local(grant.address, socket).map_err(|_| Error::InvalidState)?;
    stream
        .write_u8(ACCEPTED)
        .await
        .map_err(|_| Error::Unavailable)?;
    Ok((endpoint, session))
}

pub(in crate::runtime) struct Endpoint {
    listener: UnixListener,
    address: SocketAddr,
    published: Arc<Published>,
    slots: Arc<Semaphore>,
}

pub(super) fn bind(instance: Uuid, shared: &Shared) -> Result<Option<(UnixListener, SocketAddr)>> {
    let Some(address) = shared
        .access
        .origin
        .strip_prefix("http://")
        .and_then(|origin| origin.parse::<SocketAddr>().ok())
        .filter(|address| address.ip().is_loopback())
    else {
        return Ok(None);
    };
    let name = socket_name(instance);
    let socket = std::os::unix::net::SocketAddr::from_abstract_name(name.as_bytes())
        .map_err(|_| Error::Bind)?;
    let listener = UnixListener::bind_addr(&socket.into()).map_err(|_| Error::Bind)?;
    Ok(Some((listener, address)))
}

impl Endpoint {
    pub(super) fn new(binding: (UnixListener, SocketAddr), published: Arc<Published>) -> Self {
        Self {
            listener: binding.0,
            address: binding.1,
            published,
            slots: Arc::new(Semaphore::new(CONNECTIONS)),
        }
    }
}

pub(in crate::runtime) struct Accepted {
    stream: UnixStream,
    address: SocketAddr,
    published: Arc<Published>,
    permits: (OwnedSemaphorePermit, OwnedSemaphorePermit),
}

pub(in crate::runtime) async fn accept(
    endpoint: Option<&Endpoint>,
    global: &Arc<Semaphore>,
) -> Result<Option<Accepted>> {
    let Some(endpoint) = endpoint else {
        return pending().await;
    };
    let (stream, _) = endpoint
        .listener
        .accept()
        .await
        .map_err(|_| Error::Unavailable)?;
    let (Ok(local), Ok(global)) = (
        endpoint.slots.clone().try_acquire_owned(),
        global.clone().try_acquire_owned(),
    ) else {
        return Ok(None);
    };
    Ok(Some(Accepted {
        stream,
        address: endpoint.address,
        published: endpoint.published.clone(),
        permits: (local, global),
    }))
}

impl Accepted {
    pub(in crate::runtime) async fn serve(mut self, shared: Arc<Shared>) -> Result<()> {
        let mut status = shared.clients.subscribe();
        if shared.clients.status() != Status::Running {
            return Err(Error::Closed);
        }
        let operation = tokio::select! {
            biased;
            _ = status.changed() => return Err(Error::Closed),
            outcome = timeout(DEADLINE, self.read_request()) => outcome.map_err(|_| Error::Unavailable)??,
        };
        if shared.clients.status() != Status::Running {
            return Err(Error::Closed);
        }
        match operation {
            Operation::IssueSession => self.issue_session(&shared).await,
            Operation::Http => {
                timeout(DEADLINE, self.stream.write_u8(ACCEPTED))
                    .await
                    .map_err(|_| Error::Unavailable)?
                    .map_err(|_| Error::Unavailable)?;
                let router = http::router(shared.clone());
                let socket = transport::with_permits(self.stream, self.permits);
                transport::serve(socket, shared, router, true).await;
                Ok(())
            }
        }
    }

    async fn read_request(&mut self) -> Result<Operation> {
        let uid = self
            .stream
            .peer_cred()
            .map_err(|_| Error::Unauthorized)?
            .uid();
        if uid != nix::unistd::geteuid().as_raw() {
            return Err(Error::Unauthorized);
        }
        let mut bytes = [0; REQUEST_BYTES];
        self.stream
            .read_exact(&mut bytes)
            .await
            .map_err(|_| Error::Unavailable)?;
        let request = Request::decode(&bytes).ok_or(Error::InvalidInput)?;
        let root = self.published.current_root().await?;
        let scope = Scope {
            instance: self.published.record().instance(),
            device: root.identity.device,
            inode: root.identity.inode,
        };
        if uid != root.uid || request.scope != scope {
            return Err(Error::Unauthorized);
        }
        Ok(request.operation)
    }

    async fn issue_session(&mut self, shared: &Shared) -> Result<()> {
        let generation = shared
            .auth
            .credential_version()
            .ok_or(Error::Unauthorized)?;
        let deadline = Instant::now() + DEADLINE;
        let mut issue = shared
            .auth
            .submit(Command::IssueSession {
                expected_version: Some(generation),
            })
            .map_err(|_| Error::Unavailable)?;
        let (reply, timely) = match issue
            .wait_until(deadline)
            .await
            .map_err(|_| Error::Persistence)?
        {
            Some(reply) => (reply, true),
            None => (issue.wait().await.map_err(|_| Error::Persistence)?, false),
        };
        let Reply::Session { session_id } = reply else {
            return Err(Error::Internal);
        };
        let delivered = timely
            && shared.clients.status() == Status::Running
            && shared.auth.credential_version() == Some(generation)
            && matches!(
                timeout_at(deadline, self.transfer(&session_id)).await,
                Ok(Ok(()))
            );
        if !delivered {
            revoke_unreceived(shared, session_id).await?;
        }
        Ok(())
    }

    async fn transfer(&mut self, session: &Secret) -> Result<()> {
        let reply = Bootstrap {
            address: self.address,
            session: session.expose(),
        };
        self.stream
            .write_all(&reply.encode().ok_or(Error::Internal)?)
            .await
            .map_err(|_| Error::Unavailable)?;
        if self
            .stream
            .read_u8()
            .await
            .map_err(|_| Error::Unavailable)?
            != ACCEPTED
        {
            return Err(Error::InvalidInput);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests;

async fn revoke_unreceived(shared: &Shared, session: Secret) -> Result<()> {
    let mut operation = loop {
        match shared.auth.submit(Command::Logout {
            session_id: session.clone(),
        }) {
            Ok(operation) => break operation,
            Err(crate::auth::Error::Busy) => tokio::time::sleep(Duration::from_millis(1)).await,
            Err(_) => return Err(Error::ShutdownIncomplete),
        }
    };
    match operation.wait().await {
        Ok(Reply::Unit) => Ok(()),
        _ => Err(Error::ShutdownIncomplete),
    }
}
