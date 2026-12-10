//! Local-connection adapter for one-shot child capability and send.
use super::*;
use crate::runtime::{
    agent_usage::{self, codex_control::Outcome},
    agents::{self, Failure},
    lifecycle::ConnectionGrant,
    panes::BindingScope,
};
use sodashitsu_agent_observation::Request as PaneRequest;
use sodashitsu_protocol::child_control as wire;
use std::{
    sync::Arc,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};
use tokio::sync::oneshot;

pub(super) struct Pending {
    id: u32,
    result: oneshot::Receiver<Result<Prepared, Failure>>,
}
struct Prepared {
    encoded: String,
    scope: Arc<BindingScope>,
    proof: Option<agent_usage::codex_selected::Proof>,
    connection: ConnectionGrant,
    deadline: Instant,
}
pub(super) struct Reply {
    id: u32,
    result: Result<Prepared, Failure>,
}

/// `is_send` is chosen by the typed method dispatch, not the JSON request.
pub(super) fn start(
    request: Request,
    is_send: bool,
    pending: &Option<Pending>,
    shared: &Arc<Shared>,
    lease: &ClientLease,
) -> Result<Pending, (u32, Failure)> {
    let id = request.id;
    if id == 0 {
        return Err((id, Failure::Invalid));
    }
    if pending.is_some() {
        return Err((id, Failure::Busy));
    }
    if shared.actor.is_some() {
        return Err((id, Failure::Unauthorized));
    }
    let connection = lease
        .grant(&shared.auth)
        .map_err(|e| (id, agents::runtime(e)))?;
    if !connection.is_normal_for(&shared.clients) {
        return Err((id, Failure::Unauthorized));
    }
    let caller = shared.agents.caller(lease.secret()).map_err(|e| (id, e))?;
    let params = request.params.ok_or((id, Failure::Invalid))?;
    let (target, input) = if is_send {
        let input = wire::Send::parse(params).ok_or((id, Failure::Invalid))?;
        let target = PaneRequest::new(
            input.target.workspace_id,
            input.target.pane_id,
            input.target.run_id,
        )
        .map_err(|_| (id, Failure::Invalid))?;
        (target, Some(input))
    } else {
        let input = wire::control(params).ok_or((id, Failure::Invalid))?;
        let target = PaneRequest::new(input.workspace_id, input.pane_id, input.run_id)
            .map_err(|_| (id, Failure::Invalid))?;
        // Keep the exact revision and agent id for the read-only probe.
        let shared = shared.clone();
        let (send, result) = oneshot::channel();
        tokio::spawn(async move {
            let read = async {
                let bound = shared.agents.bind(caller, target)?;
                let scope = shared.panes.conversation_scope(bound, None).await?;
                if scope.report_revision() != input.report_revision {
                    return Err(Failure::Changed);
                }
                let deadline = agent_usage::deadline();
                let capability = shared
                    .agent_usage
                    .child_control_preview(
                        scope.clone(),
                        connection.clone(),
                        input.agent_id,
                        deadline,
                    )
                    .await;
                let (value, scope, proof) = match capability {
                    Ok(Some(cap)) => {
                        let wall = SystemTime::now()
                            .duration_since(UNIX_EPOCH)
                            .map_err(|_| Failure::Internal)?
                            .as_millis();
                        let expires_at_ms = u64::try_from(
                            wall.saturating_add(
                                cap.expires
                                    .saturating_duration_since(Instant::now())
                                    .as_millis(),
                            ),
                        )
                        .map_err(|_| Failure::Internal)?;
                        (
                            json!({"version":1,"mode":"direct","reason":"ready","lease_id":cap.lease_id,"expires_at_ms":expires_at_ms}),
                            cap.scope,
                            Some(cap.proof),
                        )
                    }
                    Ok(None) | Err(Failure::NotFound | Failure::Busy | Failure::Cancelled) => (
                        json!({"version":1,"mode":"parent_draft","reason":"transport_unavailable","lease_id":null,"expires_at_ms":null}),
                        scope,
                        None,
                    ),
                    Err(error) => return Err(error),
                };
                let encoded = wire::reply(id, value).map_err(|_| Failure::Internal)?;
                Ok(Prepared {
                    encoded,
                    scope: Arc::new(scope),
                    proof,
                    connection,
                    deadline,
                })
            };
            let _ = send.send(read.await);
        });
        return Ok(Pending { id, result });
    };
    let input = input.expect("send branch");
    let shared = shared.clone();
    let (send, result) = oneshot::channel();
    tokio::spawn(async move {
        let read = async {
            let bound = shared.agents.bind(caller, target)?;
            let scope = shared.panes.conversation_scope(bound, None).await?;
            let deadline = Instant::now() + Duration::from_secs(10);
            let slot = shared
                .operator_requests
                .hold_desktop_action()
                .ok_or(Failure::Busy)?;
            let admitted = shared.agent_usage.child_control_send(
                scope.clone(),
                connection.clone(),
                input,
                slot,
            );
            let (value, scope, proof) = match admitted {
                Err(reason) => (
                    json!({"version":1,"status":"rejected","reason":reason,"turn_id":null}),
                    scope,
                    None,
                ),
                Ok(mut receipt) => {
                    let outcome = loop {
                        if let Some(value) = receipt.receiver.borrow_and_update().clone() {
                            break value;
                        }
                        if receipt.receiver.changed().await.is_err() {
                            break Outcome::Unknown;
                        }
                    };
                    let value = match outcome {
                        Outcome::Accepted(turn) => {
                            json!({"version":1,"status":"accepted","reason":"accepted","turn_id":turn})
                        }
                        Outcome::Rejected(reason) => {
                            json!({"version":1,"status":"rejected","reason":reason,"turn_id":null})
                        }
                        Outcome::Unknown => {
                            json!({"version":1,"status":"delivery_unknown","reason":"delivery_unknown","turn_id":null})
                        }
                    };
                    (value, receipt.scope, Some(receipt.proof))
                }
            };
            let encoded = wire::reply(id, value).map_err(|_| Failure::Internal)?;
            Ok(Prepared {
                encoded,
                scope: Arc::new(scope),
                proof,
                connection,
                deadline,
            })
        };
        let _ = send.send(read.await);
    });
    Ok(Pending { id, result })
}

pub(super) async fn next(slot: &mut Option<Pending>) -> Reply {
    let Some(pending) = slot.as_mut() else {
        return std::future::pending().await;
    };
    let id = pending.id;
    let result = (&mut pending.result)
        .await
        .unwrap_or(Err(Failure::Internal));
    slot.take();
    Reply { id, result }
}
pub(super) async fn deliver(
    reply: Reply,
    socket: &mut WebSocket,
    shared: &Shared,
    lease: &mut ClientLease,
) -> Result<(), ()> {
    let prepared = match reply.result {
        Ok(value) => value,
        Err(error) => return conversation::reject(reply.id, error, socket, shared, lease).await,
    };
    wait_writer(socket, lease).await?;
    let authority = publication::Authority {
        subject: prepared.proof.map_or(
            publication::Subject::AgentReport,
            publication::Subject::CodexChild,
        ),
        scope: prepared.scope,
        connection: prepared.connection,
        actor: None,
        deadline: prepared.deadline,
    };
    match publication::queue(socket, shared, authority, prepared.encoded) {
        Ok(Ok(queued)) => queued.flush(socket, lease).await,
        Ok(Err(())) => Err(()),
        Err(error) => conversation::reject(reply.id, error, socket, shared, lease).await,
    }
}
