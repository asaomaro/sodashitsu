//! Run the browser's loopback preview gateways over one current management connection.

mod gateway;
pub mod probe;
mod session;

use serde_json::{Value, json};
pub use sodashitsu_management_client::{CallError, PreviewMethod};
use sodashitsu_management_client::{Method, Socket, before_deadline};
use sodashitsu_protocol::web_preview::helper::{Attached, Lease};
use std::{future::Future, io, time::Duration};
use tokio::{
    io::{AsyncRead, AsyncWrite},
    time::Instant,
};
use uuid::Uuid;

const RENEWAL: Duration = Duration::from_secs(10);
const REPLY_TIME: Duration = Duration::from_secs(5);

#[derive(Debug)]
pub enum Error {
    InvalidInput(&'static str),
    Io(io::Error),
    Unavailable,
    Call(CallError),
}

/// One management connection with typed preview operations. Start the physical
/// send strictly before `start_by`. After starting, an unknown outcome or a
/// dropped call future must retire the transport.
pub trait Rpc: Send + 'static {
    fn call_with_start(
        &mut self,
        method: PreviewMethod,
        params: Value,
        start_by: Instant,
        reply_by: Instant,
    ) -> impl Future<Output = Result<Option<Value>, CallError>> + Send;
}

impl<Io: AsyncRead + AsyncWrite + Unpin + Send + 'static> Rpc for Socket<Io> {
    async fn call_with_start(
        &mut self,
        method: PreviewMethod,
        params: Value,
        start_by: Instant,
        reply_by: Instant,
    ) -> Result<Option<Value>, CallError> {
        Socket::call_with_start(self, Method::Preview(method), params, start_by, reply_by).await
    }
}

async fn call_current(
    socket: &mut impl Rpc,
    method: PreviewMethod,
    params: Value,
    start_by: Instant,
    reply_by: Instant,
) -> Result<Option<Value>, CallError> {
    if Instant::now() >= start_by.min(reply_by) {
        return Ok(None);
    }
    before_deadline(reply_by, async {
        socket
            .call_with_start(method, params, start_by, reply_by)
            .await
    })
    .await
    .unwrap_or(Err(CallError::Transport))
}

pub async fn run(
    socket: impl Rpc,
    viewer: Uuid,
    stop: impl Future<Output = io::Result<()>>,
    ready: impl FnOnce(&Attached) -> io::Result<()>,
) -> Result<(), Error> {
    drive(socket, viewer, RENEWAL, stop, ready).await
}

async fn drive(
    mut socket: impl Rpc,
    viewer: Uuid,
    renewal: Duration,
    stop: impl Future<Output = io::Result<()>>,
    ready: impl FnOnce(&Attached) -> io::Result<()>,
) -> Result<(), Error> {
    tokio::pin!(stop);
    let deadline = Instant::now() + REPLY_TIME;
    let attached = tokio::select! {
        biased;
        result = &mut stop => return result.map_err(Error::Io),
        result = call_current(&mut socket, PreviewMethod::Attach, json!({"viewer_id":viewer}), deadline, deadline) => {
            result.map_err(Error::Call)?.ok_or(Error::Call(CallError::Unsent))?
        },
    };
    let attached = Attached::parse(attached).map_err(|_| Error::Unavailable)?;
    if attached.lease.viewer_id != viewer || !gateway::valid_parent(&attached.origin) {
        return Err(Error::Unavailable);
    }
    ready(&attached).map_err(Error::Io)?;
    session::maintain(socket, attached, renewal, stop).await
}

#[cfg(test)]
mod fixture;
#[cfg(test)]
mod gateway_tests;
#[cfg(test)]
mod tests;

#[cfg(feature = "test-support")]
pub mod test_support {
    pub use crate::gateway::ListenerPause;
    use crate::gateway::PAUSE_LISTENER_SHUTDOWN;
    use std::{cell::RefCell, future::Future};

    pub async fn with_listener_pause<F: Future>(
        pause: Option<ListenerPause>,
        task: F,
    ) -> F::Output {
        PAUSE_LISTENER_SHUTDOWN
            .scope(RefCell::new(pause), task)
            .await
    }
}
