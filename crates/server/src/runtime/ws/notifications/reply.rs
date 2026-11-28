//! Explicit local notification replies and read-only receipt lookup.
use super::{ClientLease, Request, Shared};
use crate::runtime::{
    agents,
    lifecycle::RunSendGate,
    panes::{NotificationRequest, ReplyAdmission},
};
use sodashitsu_protocol::notifications::reply::{self, Response, State, Target};
use std::{
    sync::Arc,
    time::{Duration, Instant},
};
use tokio::sync::oneshot;

pub(super) fn start(
    request: Request,
    status: bool,
    shared: &Arc<Shared>,
    lease: &ClientLease,
    admission: Arc<RunSendGate>,
) -> agents::Result<oneshot::Receiver<agents::Result<serde_json::Value>>> {
    if shared.actor.is_some() || shared.ws_output.is_some() {
        return Err(agents::Failure::Unauthorized);
    }
    let params = request.params.ok_or(agents::Failure::Invalid)?;
    let limit = if status {
        reply::STATUS_REQUEST_LIMIT
    } else {
        reply::REQUEST_LIMIT
    };
    if serde_json::to_vec(&params)
        .map_err(|_| agents::Failure::Invalid)?
        .len()
        > limit
    {
        return Err(agents::Failure::Invalid);
    }
    let (target, text) = if status {
        (
            Target::parse(params).map_err(|_| agents::Failure::Invalid)?,
            None,
        )
    } else {
        let command = reply::Request::parse(params).map_err(|_| agents::Failure::Invalid)?;
        (command.target, Some(command.text))
    };
    let connection = lease.grant(&shared.auth).map_err(agents::runtime)?;
    if !connection.is_normal_for(&shared.clients) {
        return Err(agents::Failure::Unauthorized);
    }
    let session = lease.secret();
    let verifier = crate::auth::verifier(&session);
    let shared = shared.clone();
    let (send, receive) = oneshot::channel();
    tokio::spawn(async move {
        let result = async {
            let deadline = Instant::now() + Duration::from_secs(4);
            if status {
                connection.check().map_err(agents::runtime)?;
                let mut response = shared
                    .notification_reply_receipts
                    .read(verifier, target)
                    .ok_or(agents::Failure::NotFound)?;
                if let Some(binding) = shared.notification_reply_receipts.binding(verifier, target)
                {
                    response.can_open_run = Some(
                        binding
                            .can_open_run(&shared.agents, &connection, deadline)
                            .await,
                    );
                }
                connection.check().map_err(agents::runtime)?;
                return serde_json::to_value(response).map_err(|_| agents::Failure::Internal);
            }
            let mut observed = shared
                .panes
                .notification(NotificationRequest {
                    target: target.notice_target(),
                    connection: connection.clone(),
                    session: session.clone(),
                    actor: None,
                    expected: Some(target.notice_id),
                    deadline,
                    admission: admission.clone(),
                })
                .await?;
            let caller = shared.agents.caller(session.clone())?;
            let request = sodashitsu_agent_observation::Request::new(
                target.workspace_id,
                target.pane_id,
                target.run_id,
            )
            .map_err(|_| agents::Failure::Invalid)?;
            let bound = shared.agents.bind_notice_observation(caller, request)?;
            let observed_actor = shared
                .panes
                .observe_agent(shared.agents.admit(bound)?)
                .await?;
            let actor = observed_actor.agent().ok_or(agents::Failure::Changed)?;
            if observed.completion.is_some()
                && observed
                    .verified_at
                    .is_none_or(|at| at.elapsed() >= sodashitsu_pty::INPUT_PROOF_FRESHNESS / 2)
            {
                observed = shared
                    .panes
                    .notification(NotificationRequest {
                        target: target.notice_target(),
                        connection: connection.clone(),
                        session,
                        actor: None,
                        expected: Some(target.notice_id),
                        deadline,
                        admission,
                    })
                    .await?;
            }
            let receive = shared
                .panes
                .submit_notification_reply(
                    observed,
                    target,
                    actor.id(),
                    actor.kind(),
                    text.expect("reply text"),
                    shared.auth.clone(),
                    verifier,
                    shared.notifications.clone(),
                    shared.notification_reply_receipts.clone(),
                )
                .await?;
            let state = match receive.await {
                Ok(ReplyAdmission::Accepted) => State::Pending,
                Ok(ReplyAdmission::AlreadyAttempted) => State::AlreadyAttempted,
                Ok(ReplyAdmission::Rejected(error)) => return Err(agents::runtime(error)),
                Ok(ReplyAdmission::Unknown) | Err(_) => State::Unknown,
            };
            serde_json::to_value(Response {
                target,
                state,
                bytes: None,
                can_open_run: None,
            })
            .map_err(|_| agents::Failure::Internal)
        }
        .await;
        let _ = send.send(result);
    });
    Ok(receive)
}
