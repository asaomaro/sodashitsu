use super::{
    ClientLease, Error, Message, Method, Request, Shared, WebSocket, flush, json_send, wait_writer,
};
use crate::runtime::{
    agent_summary::{ReportJob, ReportPrepared},
    agents::Failure,
};
use futures_util::Sink;
use serde_json::{Value, json};
use sodashitsu_protocol::{agent_summary, agent_usage_analysis};
use std::{pin::Pin, sync::Arc};

type ResultValue = crate::runtime::Result<ReportPrepared>;

pub(super) struct Pending {
    id: u32,
    job: ReportJob,
    completed: Option<ResultValue>,
}
pub(super) struct Reply {
    id: u32,
    result: ResultValue,
    // Keep the live gate open until publication has completed.
    _job: ReportJob,
}

pub(super) async fn next(slot: &mut Option<Pending>) -> Reply {
    let Some(pending) = slot.as_mut() else {
        return std::future::pending().await;
    };
    let result = match pending.completed.take() {
        Some(result) => result,
        None => (&mut pending.job.receive)
            .await
            .unwrap_or(Err(Error::Unavailable)),
    };
    let pending = slot.take().expect("pending report");
    Reply {
        id: pending.id,
        result,
        _job: pending.job,
    }
}

fn cancel(slot: &mut Option<Pending>, id: u32) -> Option<Pending> {
    let pending = slot.as_mut().filter(|entry| entry.id == id)?;
    if pending.completed.is_some() {
        return None;
    }
    pending.job.receive.close();
    match pending.job.receive.try_recv() {
        Ok(result) => {
            pending.completed = Some(result);
            None
        }
        Err(_) => slot.take(),
    }
}

async fn reject(
    id: u32,
    code: &str,
    socket: &mut WebSocket,
    shared: &Shared,
    lease: &mut ClientLease,
) -> Result<(), ()> {
    json_send(
        socket,
        shared,
        lease,
        &json!({"id":id,"error":{"code":code}}),
        1024,
    )
    .await
}

pub(super) async fn dispatch(
    request: Request,
    slot: &mut Option<Pending>,
    socket: &mut WebSocket,
    shared: &Arc<Shared>,
    lease: &mut ClientLease,
) -> Result<(), ()> {
    let id = request.id;
    if shared.actor.is_some()
        || shared.ws_output.is_some()
        || !shared.auth.verify_normal_session(&lease.secret())
    {
        return reject(id, "authentication_required", socket, shared, lease).await;
    }
    let connection = match lease.grant(&shared.auth) {
        Ok(grant) if grant.is_normal_for(&shared.clients) => grant,
        _ => return reject(id, "authentication_required", socket, shared, lease).await,
    };
    match request.method {
        Method::AgentUsageAnalysisGenerate => {
            let Some(mut params) = request.params else {
                return reject(id, "invalid_request", socket, shared, lease).await;
            };
            // Validate the entire request even for a known unsupported provider.
            // Otherwise malformed settings could be misclassified as unavailable.
            let unsupported = params
                .get("settings")
                .and_then(|v| v.get("kind"))
                .and_then(Value::as_str)
                .is_some_and(|kind| matches!(kind, "copilot" | "muse" | "agy"));
            if unsupported {
                params["settings"]["kind"] = Value::String("claude".into());
            }
            let Some(parsed) = agent_usage_analysis::Request::parse(params) else {
                return reject(id, "invalid_request", socket, shared, lease).await;
            };
            if unsupported {
                return reject(id, "unavailable", socket, shared, lease).await;
            }
            if slot.is_some() {
                return reject(id, "capacity", socket, shared, lease).await;
            }
            match shared.agent_summaries.start_report(
                shared.clone(),
                lease.secret(),
                connection,
                parsed,
            ) {
                Ok(job) => {
                    *slot = Some(Pending {
                        id,
                        job,
                        completed: None,
                    })
                }
                Err(error) => {
                    return reject(id, super::category(error), socket, shared, lease).await;
                }
            }
            Ok(())
        }
        Method::AgentUsageAnalysisCancel => {
            let target = match agent_summary::cancel_request(request.params.unwrap_or(Value::Null))
            {
                Ok(target) => target,
                Err(_) => return reject(id, "invalid_request", socket, shared, lease).await,
            };
            let cancelled = cancel(slot, target);
            if let Some(pending) = cancelled {
                let pending_id = pending.id;
                drop(pending);
                reject(pending_id, "agent_cancelled", socket, shared, lease).await?;
                json_send(
                    socket,
                    shared,
                    lease,
                    &json!({"id":id,"result":{"cancelled":true}}),
                    1024,
                )
                .await
            } else {
                json_send(
                    socket,
                    shared,
                    lease,
                    &json!({"id":id,"result":{"cancelled":false}}),
                    1024,
                )
                .await
            }
        }
        _ => unreachable!(),
    }
}

pub(super) async fn deliver(
    reply: Reply,
    socket: &mut WebSocket,
    shared: &Shared,
    lease: &mut ClientLease,
) -> Result<(), ()> {
    let Reply { id, result, _job } = reply;
    let prepared = match result {
        Ok(prepared) => prepared,
        Err(error) => return reject(id, super::category(error), socket, shared, lease).await,
    };
    let encoded = match prepared.reply.encode(id) {
        Ok(encoded) => encoded,
        Err(_) => return reject(id, "unavailable", socket, shared, lease).await,
    };
    wait_writer(socket, lease).await?;
    if shared.actor.is_some() || shared.ws_output.is_some() {
        return Err(());
    }
    match prepared.authority.publish(|| {
        Pin::new(&mut *socket)
            .start_send(Message::Text(encoded.into()))
            .map_err(|_| Failure::Internal)
    }) {
        Ok(()) => flush(socket, lease).await,
        // The socket must not flush a stale protected result on authority loss.
        Err(_) => Err(()),
    }
}
