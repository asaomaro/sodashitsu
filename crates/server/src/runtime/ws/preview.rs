//! One pending candidate operation per live WebSocket.
use super::*;
use crate::runtime::{
    agents::{self, Failure},
    bridge::realm::{Actor, WeakActor},
    lifecycle::{ConnectionGrant, RunSendGate},
    panes::{BindingScope, WsPreview},
};
use sodashitsu_protocol::{
    json::{self as wire, Limits},
    web_preview::{self as preview, Command, PANE_REPLY_BYTES},
};
use std::task::Poll;
use tokio::sync::oneshot;

const DEADLINE: Duration = Duration::from_secs(4);

pub(super) struct Pending {
    id: u32,
    result: oneshot::Receiver<agents::Result<Prepared>>,
    admission: Arc<RunSendGate>,
}

impl Drop for Pending {
    fn drop(&mut self) {
        self.admission.close();
    }
}

struct Prepared {
    encoded: String,
    scope: Arc<BindingScope>,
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
    method: preview::Method,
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
    let (target, command) = request
        .params
        .and_then(|params| Command::scoped(method, params).ok())
        .ok_or((id, Failure::Invalid))?;
    let location = sodashitsu_agent_observation::Request::new(
        target.workspace_id,
        target.pane_id,
        target.run_id,
    )
    .map_err(|_| (id, Failure::Invalid))?;
    let caller = shared
        .agents
        .caller(lease.secret())
        .map_err(|error| (id, error))?;
    let bound = shared
        .agents
        .bind(caller, location)
        .map_err(|error| (id, error))?;
    let connection = lease
        .grant(&shared.auth)
        .map_err(|error| (id, agents::runtime(error)))?;
    let attachment = shared.actor.as_ref().map(Actor::downgrade);
    let shared = shared.clone();
    let deadline = Instant::now() + DEADLINE;
    let (mut send, result) = oneshot::channel();
    let admission = Arc::new(RunSendGate::default());
    let operation_admission = admission.clone();
    tokio::spawn(async move {
        let operation = async {
            let scope = Arc::new(
                shared
                    .panes
                    .conversation_scope(bound, shared.actor.as_ref())
                    .await?,
            );
            #[cfg(test)]
            shared
                .panes
                .pause_preview(
                    crate::runtime::panes::PreviewTestPoint::BeforeCommit,
                    Some(&operation_admission),
                    attachment.as_ref(),
                )
                .await;
            let response = shared
                .panes
                .preview_ws(WsPreview {
                    admission: operation_admission,
                    target,
                    command,
                    scope: scope.clone(),
                    connection: connection.clone(),
                    attachment: attachment.clone(),
                    deadline,
                })
                .await?;
            let envelope = match response {
                Ok(reply) => json!({"id":id,"result":reply.value()}),
                Err(error) => json!({"id":id,"error":{"code":error.code()}}),
            };
            let encoded = wire::encode(
                &envelope,
                Limits {
                    input_bytes: PANE_REPLY_BYTES,
                    output_bytes: PANE_REPLY_BYTES,
                    max_depth: 8,
                    max_nodes: 256,
                },
            )
            .map_err(|_| Failure::Internal)?;
            Ok(Prepared {
                encoded,
                scope,
                connection,
                attachment,
                deadline,
            })
        };
        let result = tokio::select! { biased;
            _ = send.closed() => return,
            result = tokio::time::timeout_at(deadline.into(), operation) => result.unwrap_or(Err(Failure::Cancelled)),
        };
        let _ = send.send(result);
    });
    Ok(Pending {
        id,
        result,
        admission,
    })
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
    {
        let _ = tokio::time::timeout_at(
            prepared.deadline.into(),
            shared.panes.pause_preview(
                crate::runtime::panes::PreviewTestPoint::BeforePublication,
                None,
                prepared.attachment.as_ref(),
            ),
        )
        .await;
    }
    wait_writer(socket, lease).await?;
    let sent = publish(
        &prepared.scope,
        &prepared.connection,
        prepared.attachment.as_ref(),
        prepared.deadline,
        || Pin::new(&mut *socket).start_send(Message::Text(prepared.encoded.into())),
    );
    match sent {
        Ok(Ok(())) => {
            #[cfg(test)]
            shared
                .panes
                .pause_preview(
                    crate::runtime::panes::PreviewTestPoint::BeforeFlush,
                    None,
                    None,
                )
                .await;
            let flush = poll_fn(|cx| {
                // B's IO checks its actor again while polling. Release the
                // publication guards first, including the authentication lock.
                if publish(
                    &prepared.scope,
                    &prepared.connection,
                    prepared.attachment.as_ref(),
                    prepared.deadline,
                    || (),
                )
                .is_err()
                {
                    return Poll::Ready(Err(()));
                }
                Pin::new(&mut *socket).poll_flush(cx).map_err(|_| ())
            });
            tokio::select! { biased;
                _ = lease.cancelled() => Err(()),
                result = tokio::time::timeout_at(prepared.deadline.into(), flush) => result.map_err(|_| ())?,
            }
        }
        Ok(Err(_)) => Err(()),
        Err(error) => reject(reply.id, error, socket, shared, lease).await,
    }
}

fn publish<T>(
    scope: &BindingScope,
    connection: &ConnectionGrant,
    attachment: Option<&WeakActor>,
    deadline: Instant,
    send: impl FnOnce() -> T,
) -> agents::Result<T> {
    scope.publish_run(connection, attachment, || {
        if Instant::now() >= deadline {
            return Err(Failure::Cancelled);
        }
        Ok(send())
    })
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
        Failure::NotFound => "preview_not_found",
        Failure::Changed => "preview_changed",
        Failure::Busy => "capacity",
        Failure::Cancelled | Failure::Internal => "unavailable",
    };
    json_send(
        socket,
        shared,
        lease,
        &json!({"id":id,"error":{"code":code}}),
        PANE_REPLY_BYTES,
    )
    .await
}
