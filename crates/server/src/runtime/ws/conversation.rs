//! A live WebSocket reads the current pane conversation or its numeric usage.
use super::*;
use crate::runtime::{
    agent_usage,
    agents::{self, Failure},
    bridge::realm::{Actor, WeakActor},
    lifecycle::ConnectionGrant,
    panes::BindingScope,
};
use sodashitsu_agent_observation::Request as PaneRequest;
use sodashitsu_protocol::agent_conversation::Request as ReadRequest;
use tokio::sync::oneshot;

enum Query {
    Conversation(ReadRequest),
    Usage,
}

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
    let params = request.params.ok_or((id, Failure::Invalid))?;
    let (location, query) = if matches!(request.method, Method::AgentUsage) {
        let location = PaneRequest::parse_value(params).map_err(|_| (id, Failure::Invalid))?;
        (location, Query::Usage)
    } else {
        let request = ReadRequest::parse(params).map_err(|_| (id, Failure::Invalid))?;
        let location = PaneRequest::new(request.workspace_id, request.pane_id, request.run_id)
            .map_err(|_| (id, Failure::Invalid))?;
        (location, Query::Conversation(request))
    };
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
            let target = shared.agents.bind(caller, location)?;
            let scope = shared
                .panes
                .conversation_scope(target, shared.actor.as_ref())
                .await?;
            let (encoded, scope) = match query {
                Query::Conversation(request) => {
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
                    (page.encode(id), scope)
                }
                Query::Usage => {
                    let (reading, scope) = shared.agent_usage.read_current(scope, deadline).await?;
                    (
                        reading.encode_reply(
                            id,
                            location.workspace_id(),
                            location.pane_id(),
                            location.run_id(),
                        ),
                        scope,
                    )
                }
            };
            let encoded = encoded.map_err(|_| Failure::Internal)?;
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
    let authority = publication::Authority {
        subject: publication::Subject::AgentReport,
        scope: Arc::new(prepared.scope),
        connection: prepared.connection,
        actor: prepared.attachment,
        deadline: prepared.deadline,
    };
    match publication::queue(socket, shared, authority, prepared.encoded) {
        Ok(Ok(queued)) => {
            #[cfg(test)]
            shared.agent_usage.before_flush(prepared.deadline).await;
            queued.flush(socket, lease).await
        }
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
