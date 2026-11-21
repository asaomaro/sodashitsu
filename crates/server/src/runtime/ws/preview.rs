//! One pending preview operation per live WebSocket.
use super::*;
use crate::runtime::{
    agents::{self, Failure},
    bridge::realm::Actor,
    http::preview_origin::PreviewOrigin,
    lifecycle::RunSendGate,
    panes::{PreviewAction, PreviewHelperJob, WsPreview},
};
use serde_json::Value;
use sodashitsu_protocol::{
    json::{self as wire, Limits},
    web_preview::{self as preview, Command, PANE_REPLY_BYTES, helper, viewers},
};
use tokio::sync::oneshot;

const DEADLINE: Duration = Duration::from_secs(4);

pub(super) enum Method {
    Candidate(preview::Method),
    Viewer(viewers::Method),
    Helper(helper::Method),
}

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
    authority: Option<publication::Authority>,
}

pub(super) struct Reply {
    id: u32,
    result: agents::Result<Prepared>,
}

pub(super) fn start(
    request: Request,
    method: Method,
    pending: &Option<Pending>,
    shared: &Arc<Shared>,
    lease: &ClientLease,
    origin: Option<&PreviewOrigin>,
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
    let params = request.params.ok_or((id, Failure::Invalid))?;
    enum Operation {
        Scoped(preview::Target, PreviewAction, agents::Target),
        Helper(helper::Request),
    }
    let operation = if let Method::Helper(method) = method {
        Operation::Helper(
            helper::Request::parse(method, params).map_err(|_| (id, Failure::Invalid))?,
        )
    } else {
        let (target, command) = match method {
            Method::Candidate(method) => Command::scoped(method, params)
                .map(|(target, command)| (target, PreviewAction::Candidate(command))),
            Method::Viewer(method) => viewers::Request::parse(method, params)
                .map(|request| (request.target, PreviewAction::Viewer(request))),
            Method::Helper(_) => unreachable!(),
        }
        .map_err(|_| (id, Failure::Invalid))?;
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
        Operation::Scoped(target, command, bound)
    };
    let connection = lease
        .grant(&shared.auth)
        .map_err(|error| (id, agents::runtime(error)))?;
    let attachment = shared.actor.as_ref().map(Actor::downgrade);
    let shared = shared.clone();
    let deadline = Instant::now() + DEADLINE;
    let origin = origin.cloned();
    let (mut send, result) = oneshot::channel();
    let admission = Arc::new(RunSendGate::default());
    let operation_admission = admission.clone();
    tokio::spawn(async move {
        let operation = async {
            match operation {
                Operation::Scoped(target, command, bound) => {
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
                            None,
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
                            origin,
                        })
                        .await?;
                    let envelope = match response {
                        Ok(reply) => json!({"id":id,"result":reply.value()}),
                        Err(error) => json!({"id":id,"error":{"code":error.code()}}),
                    };
                    Ok(Prepared {
                        encoded: encode(&envelope, PANE_REPLY_BYTES)?,
                        authority: Some(publication::Authority {
                            subject: publication::Subject::Run,
                            scope,
                            connection,
                            actor: attachment,
                            deadline,
                        }),
                    })
                }
                Operation::Helper(request) => {
                    #[cfg(test)]
                    shared
                        .panes
                        .pause_preview(
                            crate::runtime::panes::PreviewTestPoint::BeforeCommit,
                            Some(&operation_admission),
                            attachment.as_ref(),
                            None,
                        )
                        .await;
                    let response = shared
                        .panes
                        .preview_helper(PreviewHelperJob {
                            request,
                            admission: operation_admission,
                            connection: connection.clone(),
                            attachment: attachment.clone(),
                            deadline,
                        })
                        .await?;
                    let (envelope, authority) = match response {
                        Ok((reply, proof)) => (
                            json!({"id":id,"result":reply}),
                            Some(publication::Authority {
                                scope: proof.scope(),
                                subject: publication::Subject::PreviewHelper(proof),
                                connection,
                                actor: attachment,
                                deadline,
                            }),
                        ),
                        Err(error) => (json!({"id":id,"error":{"code":error.code()}}), None),
                    };
                    Ok(Prepared {
                        encoded: encode(&envelope, helper::RESPONSE_BYTES)?,
                        authority,
                    })
                }
            }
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

fn encode(envelope: &Value, bytes: usize) -> agents::Result<String> {
    wire::encode(
        envelope,
        Limits {
            input_bytes: bytes,
            output_bytes: bytes,
            max_depth: 8,
            max_nodes: 256,
        },
    )
    .map_err(|_| Failure::Internal)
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
    let Some(authority) = prepared.authority else {
        return send(
            socket,
            shared,
            lease,
            Message::Text(prepared.encoded.into()),
        )
        .await;
    };
    #[cfg(test)]
    {
        let helper_lease = matches!(&authority.subject, publication::Subject::PreviewHelper(_))
            .then(|| {
                let mut envelope: Value = serde_json::from_str(&prepared.encoded).unwrap();
                let response = envelope["result"].take();
                helper::Attached::parse(response.clone())
                    .map(|reply| reply.lease)
                    .or_else(|_| helper::Lease::parse(response))
                    .unwrap()
            });
        let _ = tokio::time::timeout_at(
            authority.deadline.into(),
            shared.panes.pause_preview(
                crate::runtime::panes::PreviewTestPoint::BeforePublication,
                None,
                authority.actor.as_ref(),
                helper_lease,
            ),
        )
        .await;
    }
    wait_writer(socket, lease).await?;
    let helper = matches!(authority.subject, publication::Subject::PreviewHelper(_));
    match publication::queue(socket, shared, authority, prepared.encoded) {
        Ok(Ok(queued)) => {
            #[cfg(test)]
            shared
                .panes
                .pause_preview(
                    crate::runtime::panes::PreviewTestPoint::BeforeFlush,
                    None,
                    None,
                    None,
                )
                .await;
            queued.flush(socket, lease).await
        }
        Ok(Err(_)) => Err(()),
        Err(_) if helper => Err(()),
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
