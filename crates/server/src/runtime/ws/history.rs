//! History reads stay independent of the WebSocket input loop.
use super::*;
use crate::runtime::{
    agent_usage,
    agents::{self, Failure},
    lifecycle::ConnectionGrant,
};
use sodashitsu_protocol::agent_history::ListRequest;
use tokio::sync::oneshot;

// A 200-unit query may use six JSON bytes per UTF-16 unit.
pub(super) const LIST_INPUT_BYTES: usize = 2048;

pub(super) struct Pending {
    id: u32,
    receive: oneshot::Receiver<agents::Result<Prepared>>,
}

struct Prepared {
    encoded: String,
    connection: ConnectionGrant,
    deadline: Instant,
}

pub(super) struct Reply {
    id: u32,
    output: agents::Result<Prepared>,
}

pub(super) fn start(
    request: Request,
    pending: &Option<Pending>,
    shared: &Arc<Shared>,
    lease: &ClientLease,
) -> Result<Pending, (u32, Failure)> {
    let id = request.id;
    if shared.actor.is_some() {
        return Err((id, Failure::Unauthorized));
    }
    if pending.is_some() {
        return Err((id, Failure::Busy));
    }
    let params = ListRequest::parse(request.params.unwrap_or_else(|| json!({})))
        .map_err(|_| (id, Failure::Invalid))?;
    let connection = lease
        .grant(&shared.auth)
        .map_err(|error| (id, agents::runtime(error)))?;
    let deadline = agent_usage::deadline();
    let broker = shared.agent_usage.clone();
    let (mut send, receive) = oneshot::channel();
    tokio::spawn(async move {
        let read = async {
            let catalogue = broker.catalogue(connection.clone(), deadline).await?;
            let encoded = catalogue
                .encode(id, &params)
                .map_err(|_| Failure::Internal)?;
            Ok(Prepared {
                encoded,
                connection,
                deadline,
            })
        };
        let result = tokio::select! { biased;
            _ = send.closed() => return,
            result = tokio::time::timeout_at(deadline.into(), read) => result.unwrap_or(Err(Failure::Cancelled)),
        };
        let _ = send.send(result);
    });
    Ok(Pending { id, receive })
}

pub(super) async fn next(slot: &mut Option<Pending>) -> Reply {
    if let Some(pending) = slot.as_mut() {
        let id = pending.id;
        let output = (&mut pending.receive)
            .await
            .unwrap_or(Err(Failure::Internal));
        slot.take();
        return Reply { id, output };
    }
    std::future::pending().await
}

pub(super) async fn deliver(
    reply: Reply,
    socket: &mut WebSocket,
    shared: &Shared,
    lease: &mut ClientLease,
) -> Result<(), ()> {
    let prepared = match reply.output {
        Ok(prepared) => prepared,
        Err(error) => return conversation::reject(reply.id, error, socket, shared, lease).await,
    };
    wait_writer(socket, lease).await?;
    #[cfg(test)]
    shared
        .agent_usage
        .before_publication(prepared.deadline)
        .await;
    match prepared.connection.publish(|| {
        if Instant::now() >= prepared.deadline {
            return Err(Failure::Cancelled);
        }
        Ok(Pin::new(&mut *socket).start_send(Message::Text(prepared.encoded.into())))
    }) {
        Ok(Ok(Ok(()))) => flush(socket, lease).await,
        Ok(Ok(Err(_))) => Err(()),
        Ok(Err(error)) => conversation::reject(reply.id, error, socket, shared, lease).await,
        Err(error) => {
            conversation::reject(reply.id, agents::runtime(error), socket, shared, lease).await
        }
    }
}
