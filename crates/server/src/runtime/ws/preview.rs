//! One pending preview operation per live WebSocket.
use super::*;
use crate::runtime::{
    agents::{self, Failure},
    bridge::realm::Actor,
    http::preview_origin::PreviewOrigin,
    lifecycle::RunSendGate,
    panes::{
        ManagedPreviewViewer, PreviewAction, PreviewHelperJob, PreviewHttpJob, PreviewOfferJob,
        PreviewPreparationJob, PreviewSocketJob, WsPreview,
    },
};
use serde_json::Value;
use sodashitsu_protocol::{
    json::{self as wire, Limits},
    web_preview::{
        self as preview, Command, PANE_REPLY_BYTES, app_socket, helper, http, offers, preparations,
        viewers,
    },
};
use tokio::sync::oneshot;

const DEADLINE: Duration = Duration::from_secs(4);

pub(super) mod controller;
pub(super) mod controller_screen;
mod local;
pub(super) mod managed;
pub(in crate::runtime) mod remote_channel;
#[cfg(test)]
pub(in crate::runtime) use local::LocalRpc;

pub(super) enum Method {
    Candidate(preview::Method),
    Viewer(viewers::Method),
    Helper(helper::Method),
    Preparation(preparations::Method),
    Offer(offers::Method),
    Http(http::Method),
    AppSocket(app_socket::Method),
}

impl Method {
    pub(super) fn request_bytes(&self) -> Option<usize> {
        match self {
            Self::Helper(_) => Some(helper::REQUEST_BYTES),
            Self::Preparation(_) => Some(preparations::REQUEST_BYTES),
            Self::Offer(_) => Some(offers::REQUEST_BYTES),
            Self::Http(method) => Some(method.request_bytes()),
            Self::AppSocket(method) => Some(method.request_bytes()),
            _ => None,
        }
    }
}

pub(super) struct Pending {
    id: u32,
    result: oneshot::Receiver<agents::Result<Prepared>>,
    admission: Arc<RunSendGate>,
    deadline: Instant,
}

impl Drop for Pending {
    fn drop(&mut self) {
        self.admission.close();
    }
}

struct Prepared {
    encoded: String,
    authority: Option<publication::Authority>,
    #[cfg(test)]
    stream_data: Option<(crate::runtime::panes::PreviewTestPoint, uuid::Uuid)>,
}

pub(super) struct Reply {
    id: u32,
    result: agents::Result<Prepared>,
}

#[derive(Default)]
struct Admission<'a> {
    origin: Option<&'a PreviewOrigin>,
    viewer: Option<&'a ManagedPreviewViewer>,
    start_by: Option<Instant>,
    reply_by: Option<Instant>,
}

pub(super) fn start(
    request: Request,
    method: Method,
    pending: &Option<Pending>,
    shared: &Arc<Shared>,
    lease: &ClientLease,
    origin: Option<&PreviewOrigin>,
) -> Result<Pending, (u32, Failure)> {
    let Request { id, params, .. } = request;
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
    start_operation(
        id,
        method,
        params.ok_or((id, Failure::Invalid))?,
        shared,
        lease,
        Admission {
            origin,
            ..Admission::default()
        },
    )?
    .ok_or((id, Failure::Cancelled))
}

fn start_operation(
    id: u32,
    method: Method,
    params: Value,
    shared: &Arc<Shared>,
    lease: &ClientLease,
    limits: Admission<'_>,
) -> Result<Option<Pending>, (u32, Failure)> {
    enum AppOperation {
        Preparation(preparations::Request),
        Offer(offers::Request),
    }
    enum Operation {
        Scoped(preview::Target, PreviewAction, agents::Target),
        Helper(helper::Request),
        App(AppOperation),
        Http(http::Request),
        AppSocket(app_socket::Request),
    }
    let scoped = |parsed: wire::Result<(preview::Target, PreviewAction)>| {
        let (target, command) = parsed.map_err(|_| (id, Failure::Invalid))?;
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
        Ok(Operation::Scoped(target, command, bound))
    };
    let operation = match method {
        Method::Candidate(method) => scoped(
            Command::scoped(method, params)
                .map(|(target, command)| (target, PreviewAction::Candidate(command))),
        )?,
        Method::Viewer(method) => scoped(
            viewers::Request::parse(method, params)
                .map(|request| (request.target, PreviewAction::Viewer(request))),
        )?,
        Method::Helper(method) => Operation::Helper(
            helper::Request::parse(method, params).map_err(|_| (id, Failure::Invalid))?,
        ),
        Method::Preparation(method) => Operation::App(AppOperation::Preparation(
            preparations::Request::parse(method, params).map_err(|_| (id, Failure::Invalid))?,
        )),
        Method::Offer(method) => Operation::App(AppOperation::Offer(
            offers::Request::parse(method, params).map_err(|_| (id, Failure::Invalid))?,
        )),
        Method::Http(method) => Operation::Http(
            http::Request::parse(method, params).map_err(|_| (id, Failure::Invalid))?,
        ),
        Method::AppSocket(method) => Operation::AppSocket(
            app_socket::Request::parse(method, params).map_err(|_| (id, Failure::Invalid))?,
        ),
    };
    let connection = lease
        .grant(&shared.auth)
        .map_err(|error| (id, agents::runtime(error)))?;
    let attachment = shared.actor.as_ref().map(Actor::downgrade);
    let shared = shared.clone();
    let origin = limits.origin.cloned();
    let managed_viewer = limits.viewer.cloned();
    let (mut send, result) = oneshot::channel();
    let admission = Arc::new(RunSendGate::default());
    let operation_admission = admission.clone();
    let now = Instant::now();
    if limits.start_by.is_some_and(|by| now >= by) || limits.reply_by.is_some_and(|by| now >= by) {
        return Ok(None);
    }
    let deadline = limits
        .reply_by
        .map_or(now + DEADLINE, |by| by.min(now + DEADLINE));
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
                        #[cfg(test)]
                        stream_data: None,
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
                            managed_viewer,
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
                        #[cfg(test)]
                        stream_data: None,
                        authority,
                    })
                }
                Operation::App(application) => {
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
                    use crate::runtime::panes::PreviewPreparationProof;
                    let (response, subject, maximum): (_, fn(PreviewPreparationProof) -> _, _) =
                        match application {
                            AppOperation::Preparation(request) => {
                                let subject = if matches!(request, preparations::Request::Active(_))
                                {
                                    publication::Subject::PreviewActive
                                } else {
                                    publication::Subject::PreviewPreparation
                                };
                                (
                                    shared
                                        .panes
                                        .preview_preparation(PreviewPreparationJob {
                                            request,
                                            admission: operation_admission,
                                            connection: connection.clone(),
                                            attachment: attachment.clone(),
                                            deadline,
                                        })
                                        .await?
                                        .map(|(reply, proof)| (reply.value(), proof)),
                                    subject,
                                    preparations::RESPONSE_BYTES,
                                )
                            }
                            AppOperation::Offer(request) => (
                                shared
                                    .panes
                                    .preview_offer(PreviewOfferJob {
                                        request,
                                        admission: operation_admission,
                                        connection: connection.clone(),
                                        attachment: attachment.clone(),
                                        deadline,
                                    })
                                    .await?
                                    .map(|(reply, proof)| (reply.value(), proof)),
                                publication::Subject::PreviewOffer,
                                offers::RESPONSE_BYTES,
                            ),
                        };
                    let (envelope, authority) = match response {
                        Ok((reply, proof)) => (
                            json!({"id":id,"result":reply}),
                            proof.map(|proof| publication::Authority {
                                scope: proof.scope(),
                                subject: subject(proof),
                                connection,
                                actor: attachment,
                                deadline,
                            }),
                        ),
                        Err(error) => (json!({"id":id,"error":{"code":error.code()}}), None),
                    };
                    Ok(Prepared {
                        encoded: encode(&envelope, maximum)?,
                        #[cfg(test)]
                        stream_data: None,
                        authority,
                    })
                }
                operation @ (Operation::Http(_) | Operation::AppSocket(_)) => {
                    #[cfg(test)]
                    let stream_data = {
                        use crate::runtime::panes::PreviewTestPoint;
                        match &operation {
                            Operation::Http(http::Request::Read { stream_id, .. }) => {
                                Some((PreviewTestPoint::BeforeHttpData, *stream_id))
                            }
                            Operation::AppSocket(app_socket::Request::Read { stream_id }) => {
                                Some((PreviewTestPoint::BeforeAppSocketData, *stream_id))
                            }
                            _ => None,
                        }
                    };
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
                    let (response, maximum, nodes) = match operation {
                        Operation::Http(request) => (
                            shared
                                .panes
                                .preview_http(PreviewHttpJob {
                                    request,
                                    admission: operation_admission,
                                    connection: connection.clone(),
                                    attachment: attachment.clone(),
                                    deadline,
                                })
                                .await?
                                .map(|(reply, proof)| (reply.value(), proof)),
                            http::RESPONSE_BYTES,
                            http::MAX_NODES,
                        ),
                        Operation::AppSocket(request) => (
                            shared
                                .panes
                                .preview_socket(PreviewSocketJob {
                                    request,
                                    admission: operation_admission,
                                    connection: connection.clone(),
                                    attachment: attachment.clone(),
                                    deadline,
                                })
                                .await?
                                .map(|(reply, proof)| (reply.value(), proof)),
                            app_socket::RESPONSE_BYTES,
                            256,
                        ),
                        _ => unreachable!("preview stream operation"),
                    };
                    let (envelope, authority) = match response {
                        Ok((reply, proof)) => (
                            json!({"id":id,"result":reply}),
                            proof.map(|proof| publication::Authority {
                                scope: proof.scope(),
                                subject: publication::Subject::PreviewStream(proof),
                                connection,
                                actor: attachment,
                                deadline,
                            }),
                        ),
                        Err(error) => (json!({"id":id,"error":{"code":error.code()}}), None),
                    };
                    Ok(Prepared {
                        encoded: encode_limited(&envelope, maximum, nodes)?,
                        #[cfg(test)]
                        stream_data: stream_data.filter(|_| envelope["result"]["kind"] == "data"),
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
    Ok(Some(Pending {
        id,
        result,
        admission,
        deadline,
    }))
}

fn encode(envelope: &Value, bytes: usize) -> agents::Result<String> {
    encode_limited(envelope, bytes, 256)
}

fn encode_limited(envelope: &Value, bytes: usize, max_nodes: usize) -> agents::Result<String> {
    wire::encode(
        envelope,
        Limits {
            input_bytes: bytes,
            output_bytes: bytes,
            max_depth: 8,
            max_nodes,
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

#[cfg(test)]
async fn pause_publication(
    encoded: &str,
    stream_data: Option<(crate::runtime::panes::PreviewTestPoint, uuid::Uuid)>,
    authority: &publication::Authority,
    id: u32,
    shared: &Shared,
) -> bool {
    use crate::runtime::panes::{
        PreviewEvidence, PreviewPreparationEvidence, PreviewTestPoint, PreviewTransferEvidence,
    };
    let mut point = PreviewTestPoint::BeforePublication;
    let evidence = match &authority.subject {
        publication::Subject::PreviewActive(_) => {
            let mut envelope: Value = serde_json::from_str(encoded).unwrap();
            let active = preparations::parse_active(envelope["result"].take()).unwrap();
            point = PreviewTestPoint::BeforeActivePublication;
            Some(PreviewEvidence::Active(id, active))
        }
        publication::Subject::PreviewHelper(_) => {
            let mut envelope: Value = serde_json::from_str(encoded).unwrap();
            let response = envelope["result"].take();
            let lease = helper::Attached::parse(response.clone())
                .map(|reply| reply.lease)
                .or_else(|_| helper::Lease::parse(response))
                .unwrap();
            Some(PreviewEvidence::Helper(lease))
        }
        publication::Subject::PreviewPreparation(proof)
        | publication::Subject::PreviewOffer(proof) => {
            let envelope: Value = serde_json::from_str(encoded).unwrap();
            let result = &envelope["result"];
            if result["read"] == true {
                point = PreviewTestPoint::BeforeReadinessPublication;
                Some(PreviewEvidence::Readiness(authority.connection.id()))
            } else {
                let response_point = match &authority.subject {
                    publication::Subject::PreviewPreparation(_) => {
                        Some(PreviewTestPoint::BeforePreparationPublication)
                    }
                    publication::Subject::PreviewOffer(_) if result["url"].is_string() => {
                        Some(PreviewTestPoint::BeforeOfferPublication)
                    }
                    _ => None,
                };
                response_point.zip(result["request_id"].as_str()).map(
                    |(response_point, request_id)| {
                        point = response_point;
                        PreviewEvidence::Preparation(PreviewPreparationEvidence {
                            connection: authority.connection.id(),
                            request_id: request_id.parse().unwrap(),
                            lease: proof.lease,
                        })
                    },
                )
            }
        }
        publication::Subject::PreviewStream(_) => stream_data.map(|(selected, stream_id)| {
            point = selected;
            PreviewEvidence::TransferData(PreviewTransferEvidence {
                connection: authority.connection.id(),
                rpc_id: id,
                stream_id,
            })
        }),
        _ => None,
    };
    tokio::time::timeout_at(
        authority.deadline.into(),
        shared
            .panes
            .pause_preview(point, None, authority.actor.as_ref(), evidence),
    )
    .await
    .unwrap_or(false)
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
    if pause_publication(
        &prepared.encoded,
        prepared.stream_data,
        &authority,
        reply.id,
        shared,
    )
    .await
    {
        return Ok(());
    }
    wait_writer(socket, lease).await?;
    let requires_preview_owners = requires_preview_owners(&authority);
    let closed_view = view_closed(&authority);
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
        // No bytes of this reply were queued. Retiring one view does not end
        // the current helper when it still owns other requests.
        Err(Failure::Changed) if closed_view() => {
            reject(reply.id, Failure::Changed, socket, shared, lease).await
        }
        Err(_) if requires_preview_owners => Err(()),
        Err(error) => reject(reply.id, error, socket, shared, lease).await,
    }
}

fn requires_preview_owners(authority: &publication::Authority) -> bool {
    matches!(
        authority.subject,
        publication::Subject::PreviewHelper(_)
            | publication::Subject::PreviewPreparation(_)
            | publication::Subject::PreviewOffer(_)
            | publication::Subject::PreviewStream(_)
    )
}

fn view_closed(authority: &publication::Authority) -> impl FnOnce() -> bool + use<> {
    let pane_requester = match &authority.subject {
        publication::Subject::PreviewPreparation(proof)
        | publication::Subject::PreviewOffer(proof) => proof.pane_requester(),
        publication::Subject::PreviewStream(proof) => proof.pane_requester(),
        _ => None,
    };
    let stream = match &authority.subject {
        publication::Subject::PreviewStream(proof) => Some(proof.clone()),
        _ => None,
    };
    move || {
        pane_requester.is_some_and(|live| live.while_open(|| ()).is_none())
            || stream.is_some_and(|proof| proof.view_explicitly_closed())
    }
}

pub(super) async fn reject(
    id: u32,
    error: Failure,
    socket: &mut WebSocket,
    shared: &Shared,
    lease: &mut ClientLease,
) -> Result<(), ()> {
    json_send(
        socket,
        shared,
        lease,
        &json!({"id":id,"error":{"code":failure_code(error)}}),
        PANE_REPLY_BYTES,
    )
    .await
}

fn failure_code(error: Failure) -> &'static str {
    match error {
        Failure::Unauthorized => "authentication_required",
        Failure::Invalid => "invalid_request",
        Failure::NotFound => "preview_not_found",
        Failure::Changed => "preview_changed",
        Failure::Busy => "capacity",
        Failure::Cancelled | Failure::Internal => "unavailable",
    }
}
