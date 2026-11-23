//! Run a local graph read on a current normal management socket.
use super::{
    ClientLease, Error, Request, STATE_BYTES, Shared, WebSocket, category, encode, json_send,
    publication, wait_writer,
};
use crate::runtime::panes::Operation;
use serde_json::json;
use std::time::{Duration, Instant};

const CAPTURE_TIME: Duration = Duration::from_secs(2);
const SEND_TIME: Duration = Duration::from_secs(3);

pub(super) async fn respond(
    request: Request,
    socket: &mut WebSocket,
    shared: &Shared,
    lease: &mut ClientLease,
) -> Result<(), ()> {
    let id = request.id;
    if shared.actor.is_some() {
        return reject(id, Error::Unauthorized, socket, shared, lease).await;
    }
    if request.params.is_some() {
        return reject(id, Error::InvalidInput, socket, shared, lease).await;
    }
    let grant = lease.grant(&shared.auth).map_err(|_| ())?;
    let secret = lease.secret();
    let query = shared
        .panes
        .call(secret, Operation::GraphRead(grant.clone()));
    let result = tokio::select! { biased;
        _ = lease.cancelled() => return Err(()),
        result = tokio::time::timeout(CAPTURE_TIME, query) => result.unwrap_or(Err(Error::Unavailable)),
    };
    let observation = match result {
        Ok(observation) => observation,
        Err(error) => return reject(id, error, socket, shared, lease).await,
    };
    let encoded = encode(&json!({"id":id,"result":observation}), STATE_BYTES)?;
    wait_writer(socket, lease).await?;
    #[cfg(test)]
    shared.ws_output_test.before_write(lease.id());
    let queued =
        publication::queue_connection(socket, shared, grant, Instant::now() + SEND_TIME, encoded)
            .map_err(|_| ())?
            .map_err(|_| ())?;
    queued.flush(socket, lease).await
}

async fn reject(
    id: u32,
    error: Error,
    socket: &mut WebSocket,
    shared: &Shared,
    lease: &mut ClientLease,
) -> Result<(), ()> {
    let response = json!({"id":id,"error":{"code":category(error)}});
    json_send(socket, shared, lease, &response, 1024).await
}

#[cfg(test)]
mod tests;
