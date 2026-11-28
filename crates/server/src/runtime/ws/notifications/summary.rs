//! Authenticated local notification-summary request and final publication.
use super::{ClientLease, Request, Shared, WebSocket, encode, publication, wait_writer};
use crate::runtime::{
    agent_summary::{self, record::Settings},
    agents,
    lifecycle::RunSendGate,
    panes::{NoticeSummaryAuthority, NotificationRequest, ObservedNotice},
};
use sodashitsu_protocol::notifications::summary::{self, Response, Status};
use std::{
    sync::Arc,
    time::{Duration, Instant},
};
use tokio::sync::oneshot;

pub(in crate::runtime::ws) struct ResultValue {
    authority: Arc<NoticeSummaryAuthority>,
    observed: ObservedNotice,
    physical_at: Instant,
    response: Response,
}

pub(super) fn start(
    request: Request,
    shared: &Arc<Shared>,
    lease: &ClientLease,
    admission: Arc<RunSendGate>,
) -> agents::Result<oneshot::Receiver<agents::Result<ResultValue>>> {
    if shared.actor.is_some() || shared.ws_output.is_some() {
        return Err(agents::Failure::Unauthorized);
    }
    let params = request.params.ok_or(agents::Failure::Invalid)?;
    if serde_json::to_vec(&params)
        .map_err(|_| agents::Failure::Invalid)?
        .len()
        > summary::REQUEST_LIMIT
    {
        return Err(agents::Failure::Invalid);
    }
    let command = summary::Request::parse(params).map_err(|_| agents::Failure::Invalid)?;
    let connection = lease.grant(&shared.auth).map_err(agents::runtime)?;
    let session = lease.secret();
    let settings = shared
        .summary_settings
        .get(&connection)
        .map_err(agents::runtime)?;
    let shared = shared.clone();
    let (send, receive) = oneshot::channel();
    tokio::spawn(async move {
        let result = async {
            let target = command.target();
            let deadline = Instant::now() + Duration::from_secs(4);
            let mut observed = shared
                .panes
                .notification(NotificationRequest {
                    target,
                    connection: connection.clone(),
                    session: session.clone(),
                    actor: None,
                    expected: Some(command.notice_id),
                    deadline,
                    admission: admission.clone(),
                })
                .await?;
            if observed
                .notice
                .is_none_or(|notice| notice.notice_id != command.notice_id)
            {
                return Err(agents::Failure::Changed);
            }
            let caller = shared.agents.caller(session.clone())?;
            let request = sodashitsu_agent_observation::Request::new(
                target.workspace_id,
                target.pane_id,
                target.run_id,
            )
            .map_err(|_| agents::Failure::Invalid)?;
            let bound = shared.agents.bind_notice_observation(caller, request)?;
            let reply = shared
                .panes
                .observe_agent(shared.agents.admit(bound)?)
                .await?;
            let actor = reply.agent().ok_or(agents::Failure::Changed)?;
            if observed.completion.is_some()
                && observed
                    .verified_at
                    .is_none_or(|at| at.elapsed() >= sodashitsu_pty::INPUT_PROOF_FRESHNESS / 2)
            {
                observed = shared
                    .panes
                    .notification(NotificationRequest {
                        target,
                        connection: connection.clone(),
                        session: session.clone(),
                        actor: None,
                        expected: Some(command.notice_id),
                        deadline,
                        admission: admission.clone(),
                    })
                    .await?;
            }
            let (authority, mut physical_at) = NoticeSummaryAuthority::new(
                &observed,
                target,
                actor.id(),
                actor.kind(),
                shared.notifications.clone(),
                shared.summary_settings.clone(),
                settings.revision,
                &shared.agents,
            )
            .await?;
            let authority = Arc::new(authority);
            authority.publish_verified(physical_at, || ())?;
            let (status, generated, sources) = match settings.settings.as_ref() {
                Some(saved) if saved.notification_summary => {
                    let config = Settings::from_saved(saved).map_err(agents::runtime)?;
                    match shared
                        .agent_summaries
                        .notification(
                            shared.clone(),
                            authority.clone(),
                            config,
                            command.refresh,
                            physical_at,
                        )
                        .map_err(agents::runtime)?
                    {
                        agent_summary::NoticeState::Waiting => (Status::Waiting, None, None),
                        agent_summary::NoticeState::Summarizing => {
                            (Status::Summarizing, None, None)
                        }
                        agent_summary::NoticeState::Ready(result, sources) => {
                            (Status::Ready, Some(result), Some(sources))
                        }
                        agent_summary::NoticeState::Error => (Status::Error, None, None),
                    }
                }
                _ => (Status::Disabled, None, None),
            };
            let response = Response {
                target,
                notice: authority.notice(),
                agent_id: authority.agent_id(),
                revision: settings.revision,
                status,
                headline: generated.as_ref().map(|v| v.headline.clone()),
                sections: generated.as_ref().map(|v| v.sections.clone()),
                reply_draft: generated.and_then(|v| v.reply_draft),
                sources,
            };
            let refresh_at = sodashitsu_pty::INPUT_PROOF_FRESHNESS / 2;
            if observed.completion.is_some()
                && observed
                    .verified_at
                    .is_none_or(|at| at.elapsed() >= refresh_at)
            {
                observed = shared
                    .panes
                    .notification(NotificationRequest {
                        target,
                        connection: connection.clone(),
                        session: session.clone(),
                        actor: None,
                        expected: Some(command.notice_id),
                        deadline,
                        admission: admission.clone(),
                    })
                    .await?;
            }
            if physical_at.elapsed() >= refresh_at {
                physical_at = shared
                    .agents
                    .confirm_image(authority.image(), deadline)
                    .await
                    .ok_or(agents::Failure::Changed)?;
            }
            Ok(ResultValue {
                authority,
                observed,
                physical_at,
                response,
            })
        }
        .await;
        let _ = send.send(result);
    });
    Ok(receive)
}

pub(super) async fn deliver(
    id: u32,
    value: ResultValue,
    socket: &mut WebSocket,
    shared: &Shared,
    lease: &mut ClientLease,
) -> Result<(), ()> {
    let encoded = match encode(&serde_json::json!({"id":id,"result":value.response}), summary::RESPONSE_LIMIT) {
        Ok(encoded) => encoded,
        Err(()) => return super::send(&serde_json::json!({"id":id,"error":{"code":super::Failure::Target(agents::Failure::Invalid).code()}}), socket, shared, lease).await,
    };
    let scope = value.authority.scope().clone();
    let connection = value.observed.connection.clone();
    let deadline = value.observed.deadline;
    let authority = publication::Authority {
        subject: publication::Subject::NoticeSummary(
            value.authority,
            value.observed,
            value.physical_at,
        ),
        scope,
        connection,
        actor: None,
        deadline,
    };
    wait_writer(socket, lease).await?;
    match publication::queue(socket, shared, authority, encoded) {
        Ok(Ok(queued)) => queued.flush(socket, lease).await,
        Ok(Err(_)) => Err(()),
        Err(error) => {
            super::send(
                &serde_json::json!({"id":id,"error":{"code":super::Failure::Target(error).code()}}),
                socket,
                shared,
                lease,
            )
            .await
        }
    }
}
