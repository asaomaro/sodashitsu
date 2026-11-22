//! Restricted helper RPC socket owned by one current bridge and viewer.
use super::{
    super::{
        ClientLease, Message, Method as WsMethod, Shared, WebSocket, json_send, parse_request,
        publication,
    },
    Admission, DEADLINE, Method, deliver, next, reject, start_operation,
};
use crate::runtime::{
    agents::Failure,
    http::preview_origin::{ManagedChannel, PreviewOrigin},
    lifecycle::Window,
    panes::{PreviewHelperProof, RemoteViewerRequest},
};
use futures_util::StreamExt;
use serde_json::json;
use sodashitsu_protocol::web_preview::{managed, offers, preparations};
use std::{sync::Arc, time::Instant};

const SMALL: usize = 1024;

pub(in crate::runtime) async fn serve(
    mut socket: WebSocket,
    shared: Arc<Shared>,
    mut lease: ClientLease,
    origin: Option<PreviewOrigin>,
    mode: ManagedChannel,
) {
    let _ = run(&mut socket, &shared, &mut lease, origin, mode).await;
}

async fn run(
    socket: &mut WebSocket,
    shared: &Arc<Shared>,
    lease: &mut ClientLease,
    origin: Option<PreviewOrigin>,
    mode: ManagedChannel,
) -> Result<(), ()> {
    let origin = origin.ok_or(())?;
    let actor = shared.actor.as_ref().ok_or(())?;
    if actor.role() != sodashitsu_machines::control::Role::TerminalClient {
        return Err(());
    }
    let actor = actor.downgrade();
    let connection = lease.grant(&shared.auth).map_err(|_| ())?;
    json_send(
        socket,
        shared,
        lease,
        &json!({"event":"welcome","connection_id":lease.id()}),
        SMALL,
    )
    .await?;

    let deadline = Instant::now() + DEADLINE;
    let first = tokio::time::timeout_at(deadline.into(), socket.next())
        .await
        .map_err(|_| ())?;
    let Some(Ok(Message::Text(text))) = first else {
        return Err(());
    };
    let request = parse_request(&text, SMALL).ok_or(())?;
    if !matches!(request.method, WsMethod::PreviewHelperSelect) {
        return reject(request.id, Failure::Invalid, socket, shared, lease).await;
    }
    let Some(select) = request
        .params
        .and_then(|value| managed::Select::parse(value).ok())
    else {
        return reject(request.id, Failure::Invalid, socket, shared, lease).await;
    };
    let qualification = shared
        .panes
        .managed_remote_preview_viewer(RemoteViewerRequest {
            select,
            connection: connection.clone(),
            actor: actor.clone(),
            origin,
        });
    let viewer = match tokio::time::timeout_at(deadline.into(), qualification).await {
        Ok(Ok(Some(viewer))) => viewer,
        Ok(Ok(None)) => {
            return json_send(
                socket,
                shared,
                lease,
                &json!({"id":request.id, "error":{"code":managed::BINDING_RETIRED}}),
                SMALL,
            )
            .await;
        }
        Ok(Err(failure)) => return reject(request.id, failure, socket, shared, lease).await,
        Err(_) => return Err(()),
    };
    let authority = publication::Authority {
        subject: publication::Subject::PreviewViewer(viewer.clone()),
        scope: viewer.scope(),
        connection: connection.clone(),
        actor: Some(actor),
        deadline,
    };
    let encoded = super::super::encode(
        &json!({
            "id":request.id, "result":viewer.description().value(),
        }),
        SMALL,
    )?;
    publication::queue(socket, shared, authority, encoded)
        .map_err(|_| ())??
        .flush(socket, lease)
        .await?;

    let mut helper = None;
    let mut management_rate = Window::new();
    let mut data_rate = Window::new();
    loop {
        let next_message = tokio::select! { biased;
            _ = viewer.ended() => return Ok(()),
            _ = helper_ended(helper.as_ref()) => return Ok(()),
            _ = lease.cancelled() => return Ok(()),
            message = tokio::time::timeout(std::time::Duration::from_secs(60), socket.next()) => {
                message.map_err(|_| ())?
            }
        };
        let Some(Ok(Message::Text(text))) = next_message else {
            return Ok(());
        };
        let request = parse_request(&text, super::super::client_message_bytes(shared)).ok_or(())?;
        if request.method.preview_stream_part() {
            if !data_rate.take(sodashitsu_protocol::web_preview::http::PARTS_PER_SECOND) {
                reject(request.id, Failure::Busy, socket, shared, lease).await?;
                continue;
            }
        } else if !management_rate.take(sodashitsu_protocol::MANAGEMENT_REQUESTS_PER_SECOND) {
            return Err(());
        }
        if matches!(mode, ManagedChannel::Inspect) {
            reject(request.id, Failure::Invalid, socket, shared, lease).await?;
            continue;
        }
        let method = request.method.preview().filter(|method| {
            matches!(
                method,
                Method::Helper(_)
                    | Method::Preparation(
                        preparations::Method::Work | preparations::Method::Active
                    )
                    | Method::Offer(offers::Method::Ready | offers::Method::HelperReadiness)
                    | Method::Http(_)
                    | Method::AppSocket(_)
            )
        });
        let (Some(method), Some(params)) = (method, request.params) else {
            reject(request.id, Failure::Invalid, socket, shared, lease).await?;
            continue;
        };
        if method
            .request_bytes()
            .is_some_and(|maximum| text.len() > maximum)
        {
            reject(request.id, Failure::Invalid, socket, shared, lease).await?;
            continue;
        }
        let attaching = matches!(
            method,
            Method::Helper(sodashitsu_protocol::web_preview::helper::Method::Attach)
        );
        if attaching && helper.is_some() {
            reject(request.id, Failure::Invalid, socket, shared, lease).await?;
            continue;
        }
        let mut pending = match start_operation(
            request.id,
            method,
            params,
            shared,
            lease,
            Admission {
                viewer: Some(&viewer),
                ..Admission::default()
            },
        ) {
            Ok(Some(pending)) => Some(pending),
            Ok(None) => return Err(()),
            Err((id, error)) => {
                reject(id, error, socket, shared, lease).await?;
                continue;
            }
        };
        let reply = tokio::select! { biased;
            _ = viewer.ended() => return Ok(()),
            _ = helper_ended(helper.as_ref()) => return Ok(()),
            _ = lease.cancelled() => return Ok(()),
            reply = next(&mut pending) => reply,
        };
        let assigned = if attaching {
            reply
                .result
                .as_ref()
                .ok()
                .and_then(|reply| reply.authority.as_ref())
                .and_then(|authority| match &authority.subject {
                    publication::Subject::PreviewHelper(proof) => Some(proof.clone()),
                    _ => None,
                })
        } else {
            None
        };
        tokio::select! { biased;
            _ = viewer.ended() => return Ok(()),
            _ = helper_ended(assigned.as_ref().or(helper.as_ref())) => return Ok(()),
            result = async {
                #[cfg(test)]
                if assigned.is_some() {
                    shared.preview_controller.before_remote_attach(viewer.description().viewer_id).await;
                }
                deliver(reply, socket, shared, lease).await
            } => result?,
        }
        if assigned.is_some() {
            helper = assigned;
        }
    }
}

async fn helper_ended(helper: Option<&PreviewHelperProof>) {
    match helper {
        Some(helper) => helper.assignment_ended().await,
        None => std::future::pending::<()>().await,
    }
}
