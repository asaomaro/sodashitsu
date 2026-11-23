//! Local graph projection and relationship settings on the ordinary management socket.
use super::{
    ClientLease, Error, Method, Request, STATE_BYTES, Shared, WebSocket, category, encode,
    json_send, publication, wait_writer,
};
use crate::runtime::{lifecycle::ConnectionGrant, panes::Operation};
use serde_json::{Value, json};
use std::{
    future::{Future, pending},
    pin::Pin,
    sync::Arc,
    time::{Duration, Instant},
};

const CAPTURE_TIME: Duration = Duration::from_secs(2);
const UPDATE_TIME: Duration = Duration::from_secs(8);
const SEND_TIME: Duration = Duration::from_secs(3);
pub(super) const LINK_UPDATE_BYTES: usize = 128 * 1024;

type Query = Pin<Box<dyn Future<Output = Result<Value, Error>> + Send>>;

pub(super) struct Pending {
    id: u32,
    grant: ConnectionGrant,
    query: Query,
}

pub(super) struct Reply {
    id: u32,
    grant: ConnectionGrant,
    result: Result<Value, Error>,
}

pub(super) fn start(
    request: Request,
    occupied: bool,
    shared: &Arc<Shared>,
    lease: &ClientLease,
) -> Result<Pending, (u32, Error)> {
    let id = request.id;
    if shared.actor.is_some() {
        return Err((id, Error::Unauthorized));
    }
    if occupied {
        return Err((id, Error::Busy));
    }
    let grant = lease.grant(&shared.auth).map_err(|error| (id, error))?;
    let started = Instant::now();
    let (edit, deadline, timeout_error) = match request.method {
        Method::GraphLinksGet if request.params.is_none() => {
            (None, started + CAPTURE_TIME, Error::Unavailable)
        }
        Method::GraphLinksUpdate => {
            let patch = request
                .params
                .and_then(|params| serde_json::from_value(params).ok())
                .ok_or((id, Error::InvalidInput))?;
            let deadline = started + UPDATE_TIME;
            (Some((patch, deadline)), deadline, Error::OutcomeUnknown)
        }
        _ => return Err((id, Error::InvalidInput)),
    };
    let panes = shared.panes.clone();
    let authority = grant.clone();
    let query = Box::pin(async move {
        tokio::time::timeout_at(deadline.into(), panes.graph_links(authority, edit))
            .await
            .unwrap_or(Err(timeout_error))
    });
    Ok(Pending { id, grant, query })
}

pub(super) async fn next(slot: &mut Option<Pending>) -> Reply {
    let Some(job) = slot.as_mut() else {
        return pending().await;
    };
    let result = job.query.as_mut().await;
    let Pending { id, grant, .. } = slot.take().expect("graph request has just completed");
    Reply { id, grant, result }
}

pub(super) async fn respond_projection(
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
    let query = shared
        .panes
        .call(lease.secret(), Operation::GraphRead(grant.clone()));
    let result = tokio::select! { biased;
        _ = lease.cancelled() => return Err(()),
        result = tokio::time::timeout(CAPTURE_TIME, query) => result.unwrap_or(Err(Error::Unavailable)),
    };
    deliver(Reply { id, grant, result }, socket, shared, lease).await
}

pub(super) async fn deliver(
    reply: Reply,
    socket: &mut WebSocket,
    shared: &Shared,
    lease: &mut ClientLease,
) -> Result<(), ()> {
    let Reply { id, grant, result } = reply;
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

pub(super) async fn reject(
    id: u32,
    error: Error,
    socket: &mut WebSocket,
    shared: &Shared,
    lease: &mut ClientLease,
) -> Result<(), ()> {
    let code = if error == Error::Conflict {
        "revision_conflict"
    } else {
        category(error)
    };
    let response = json!({"id":id,"error":{"code":code}});
    json_send(socket, shared, lease, &response, 1024).await
}

#[cfg(test)]
mod tests;
