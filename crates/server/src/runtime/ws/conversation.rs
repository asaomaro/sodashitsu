//! One pending read per live WebSocket. The record owner keeps the physical I/O.
use super::*;
use crate::runtime::{
    agent_usage,
    agents::{self, Failure},
    bridge::realm::{Actor, WeakActor},
    lifecycle::ConnectionGrant,
    panes::BindingScope,
};
use sodashitsu_protocol::agent_conversation::Request as ReadRequest;
use tokio::sync::oneshot;

pub(super) struct Pending {
    id: u32,
    result: oneshot::Receiver<agents::Result<Prepared>>,
}

struct Prepared {
    encoded: String,
    scope: BindingScope,
    connection: ConnectionGrant,
    attachment: Option<WeakActor>,
    deadline: Instant,
}

pub(super) struct Reply {
    id: u32,
    result: agents::Result<Prepared>,
}

pub(super) fn start(
    request: Request,
    pending: &Option<Pending>,
    shared: &Arc<Shared>,
    lease: &ClientLease,
) -> Result<Pending, (u32, Failure)> {
    let id = request.id;
    if shared
        .actor
        .as_ref()
        .is_some_and(|actor| actor.role() != sodashitsu_machines::control::Role::TerminalClient)
    {
        return Err((id, Failure::NotFound));
    }
    if pending.is_some() {
        return Err((id, Failure::Busy));
    }
    let deadline = agent_usage::deadline();
    let request = request
        .params
        .and_then(|value| ReadRequest::parse(value).ok())
        .ok_or((id, Failure::Invalid))?;
    let caller = shared
        .agents
        .caller(lease.secret())
        .map_err(|error| (id, error))?;
    let connection = lease
        .grant(&shared.auth)
        .map_err(|error| (id, agents::runtime(error)))?;
    let shared = shared.clone();
    let (mut send, result) = oneshot::channel();
    tokio::spawn(async move {
        let read = async {
            let observation = sodashitsu_agent_observation::Request::new(
                request.workspace_id,
                request.pane_id,
                request.run_id,
            )
            .map_err(|_| Failure::Invalid)?;
            let target = shared.agents.bind(caller, observation)?;
            let scope = shared
                .panes
                .conversation_scope(target, shared.actor.as_ref())
                .await?;
            let (page, scope) = shared
                .agent_usage
                .conversation(
                    scope,
                    request.engine,
                    request.session_id,
                    request.cursor,
                    deadline,
                )
                .await?;
            let encoded = page.encode(id).map_err(|_| Failure::Internal)?;
            Ok(Prepared {
                encoded,
                scope,
                connection,
                attachment: shared.actor.as_ref().map(Actor::downgrade),
                deadline,
            })
        };
        let read = tokio::select! { biased;
            _ = send.closed() => return,
            result = tokio::time::timeout_at(deadline.into(), read) => result.unwrap_or(Err(Failure::Cancelled)),
        };
        let _ = send.send(read);
    });
    Ok(Pending { id, result })
}

pub(super) async fn next(slot: &mut Option<Pending>) -> Reply {
    if let Some(pending) = slot.as_mut() {
        let id = pending.id;
        let result = (&mut pending.result)
            .await
            .unwrap_or(Err(Failure::Internal));
        slot.take();
        return Reply { id, result };
    }
    std::future::pending().await
}

pub(super) async fn deliver(
    reply: Reply,
    socket: &mut WebSocket,
    shared: &Shared,
    lease: &mut ClientLease,
) -> Result<(), ()> {
    let prepared = match reply.result {
        Ok(prepared) => prepared,
        Err(error) => return reject(reply.id, error, socket, shared, lease).await,
    };
    #[cfg(test)]
    shared
        .agent_usage
        .before_publication(prepared.deadline)
        .await;
    wait_writer(socket, lease).await?;
    let outcome =
        prepared
            .scope
            .publish_report(&prepared.connection, prepared.attachment.as_ref(), || {
                if Instant::now() >= prepared.deadline {
                    return Err(Failure::Cancelled);
                }
                Ok(Pin::new(&mut *socket).start_send(Message::Text(prepared.encoded.into())))
            });
    match outcome {
        Ok(Ok(())) => flush(socket, lease).await,
        Ok(Err(_)) => Err(()),
        Err(error) => reject(reply.id, error, socket, shared, lease).await,
    }
}

pub(super) async fn reject(
    id: u32,
    error: Failure,
    socket: &mut WebSocket,
    shared: &Shared,
    lease: &mut ClientLease,
) -> Result<(), ()> {
    let code = match error {
        Failure::Unauthorized => "authentication_required",
        Failure::Invalid => "invalid_request",
        Failure::NotFound => "agent_not_found",
        Failure::Changed => "agent_changed",
        Failure::Busy => "capacity",
        Failure::Cancelled => "agent_cancelled",
        Failure::Internal => "unavailable",
    };
    json_send(
        socket,
        shared,
        lease,
        &json!({"id":id,"error":{"code":code}}),
        FRAME_BYTES,
    )
    .await
}
