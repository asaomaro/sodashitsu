//! History reads and resume requests stay independent of the WebSocket input loop.
use super::agent_fork::readiness::StatusRequest as ForkStatusRequest;
use super::*;
use crate::runtime::{
    agent_usage,
    agents::{self, Failure},
    bridge::realm::{Actor, WeakActor},
    lifecycle::{ConnectionGrant, RunSendGate},
    operator_requests::resume::{self, ResumeError},
    panes::{BindingRun, BindingScope, ForkReservation},
};
use sha2::{Digest, Sha256};
use sodashitsu_machines::control::Role;
use sodashitsu_protocol::agent_history::{ListRequest, ResumeRequest};
use std::collections::BTreeMap;
use tokio::sync::oneshot;

fn current_workspace_labels(shared: &Shared) -> Result<BTreeMap<String, String>, Failure> {
    let document = shared.panes.source().current().map_err(agents::runtime)?;
    let mut labels = BTreeMap::new();
    let mut seen = std::collections::BTreeSet::new();
    for workspace in &document.snapshot().workspaces {
        let digest = Sha256::digest(workspace.cwd.as_bytes());
        let key: String = digest[..12].iter().map(|b| format!("{b:02x}")).collect();
        if !seen.insert(key.clone()) {
            continue;
        }
        let label = &workspace.label;
        if label.is_empty()
            || label.len() > 512
            || label.encode_utf16().count() > 128
            || label.chars().any(char::is_control)
        {
            continue;
        }
        labels.insert(key, label.clone());
    }
    Ok(labels)
}

// A 200-unit query may use six JSON bytes per UTF-16 unit.
pub(super) const LIST_INPUT_BYTES: usize = 2048;

pub(super) struct Pending {
    id: u32,
    receive: oneshot::Receiver<Result<Prepared, ResumeError>>,
    resume_admission: Option<Arc<RunSendGate>>,
}

impl Drop for Pending {
    fn drop(&mut self) {
        if let Some(admission) = &self.resume_admission {
            admission.close();
        }
    }
}

struct Prepared {
    encoded: String,
    connection: ConnectionGrant,
    attachment: Option<WeakActor>,
    deadline: Option<Instant>,
    publication_scope: Option<PublicationScope>,
}

enum PublicationScope {
    Report(BindingScope, bool),
    Run(BindingRun),
    Insights,
    AccountCost(String, Option<u64>),
}

pub(super) struct Reply {
    id: u32,
    output: Result<Prepared, ResumeError>,
}

enum Action {
    List(ListRequest, Instant),
    Accounts(Instant),
    Insights(sodashitsu_protocol::agent_usage_insights::Request, Instant),
    AccountCost(String, Instant),
    Resume(ResumeRequest, Instant, Arc<RunSendGate>),
    ForkPreview(sodashitsu_agent_observation::Request, Instant),
    ForkWorktreePreview(super::agent_fork::WorktreePreviewRequest, Instant),
    ForkStart(
        super::agent_fork::LaunchRequest,
        Instant,
        Arc<RunSendGate>,
        Arc<ForkReservation>,
    ),
    ForkWorktreeStart(
        super::agent_fork::WorktreeStartRequest,
        Instant,
        Arc<RunSendGate>,
        Arc<ForkReservation>,
    ),
    ForkStatus(ForkStatusRequest, Instant),
    ForkNoticeStatus(ForkStatusRequest, Instant),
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
        .is_some_and(|actor| actor.role() != Role::TerminalClient)
    {
        return Err((id, Failure::Unauthorized));
    }
    if pending.is_some() {
        return Err((id, Failure::Busy));
    }
    let connection = lease
        .grant(&shared.auth)
        .map_err(|error| (id, agents::runtime(error)))?;
    if matches!(
        request.method,
        Method::AgentUsageAccounts | Method::AgentUsageInsights | Method::AgentUsageAccountCost
    ) && (shared.actor.is_some() || !connection.is_normal_for(&shared.clients))
    {
        return Err((id, Failure::Unauthorized));
    }
    if matches!(
        request.method,
        Method::AgentForkPreview
            | Method::AgentForkWorktreePreview
            | Method::AgentForkWorktreeStart
            | Method::AgentForkStart
            | Method::AgentForkStatus
            | Method::AgentForkNoticeStatus
    ) {
        let authorized = match shared.actor.as_ref() {
            Some(actor) => {
                connection.belongs_to(&shared.clients)
                    && actor.role() == Role::TerminalClient
                    && actor
                        .secret()
                        .is_some_and(|secret| connection.check_session(&secret).is_ok())
            }
            None => connection.is_normal_for(&shared.clients),
        };
        if !authorized {
            return Err((id, Failure::Unauthorized));
        }
    }
    let (action, resume_admission) = match request.method {
        Method::AgentUsageAccountCost => {
            let key = request
                .params
                .as_ref()
                .and_then(sodashitsu_protocol::agent_usage_account_cost::request)
                .ok_or((id, Failure::Invalid))?;
            (Action::AccountCost(key, agent_usage::deadline()), None)
        }
        Method::AgentUsageInsights => {
            let params = sodashitsu_protocol::agent_usage_insights::Request::parse(
                request.params.ok_or((id, Failure::Invalid))?,
            )
            .ok_or((id, Failure::Invalid))?;
            (Action::Insights(params, agent_usage::deadline()), None)
        }
        Method::AgentUsageAccounts => {
            if !request
                .params
                .as_ref()
                .is_some_and(sodashitsu_protocol::agent_usage_accounts::request)
            {
                return Err((id, Failure::Invalid));
            }
            (Action::Accounts(agent_usage::deadline()), None)
        }
        Method::AgentSessions => {
            let params = ListRequest::parse(request.params.unwrap_or_else(|| json!({})))
                .map_err(|_| (id, Failure::Invalid))?;
            (Action::List(params, agent_usage::deadline()), None)
        }
        Method::AgentResume => {
            let params = request.params.ok_or((id, Failure::Invalid))?;
            let params = ResumeRequest::parse(params).map_err(|_| (id, Failure::Invalid))?;
            let admission = Arc::new(RunSendGate::default());
            (
                Action::Resume(params, resume::deadline(), admission.clone()),
                Some(admission),
            )
        }
        method @ (Method::AgentForkPreview | Method::AgentForkStart) => {
            let params = request.params.ok_or((id, Failure::Invalid))?;
            if matches!(method, Method::AgentForkPreview) {
                let params = sodashitsu_agent_observation::Request::parse_value(params)
                    .map_err(|_| (id, Failure::Invalid))?;
                (Action::ForkPreview(params, agent_usage::deadline()), None)
            } else {
                let params =
                    super::agent_fork::LaunchRequest::parse(params).map_err(|error| (id, error))?;
                let admission = Arc::new(RunSendGate::default());
                let reservation = ForkReservation::acquire(params.target.pane_id())
                    .map_err(|error| (id, agents::runtime(error)))?;
                (
                    Action::ForkStart(
                        params,
                        super::agent_fork::deadline(),
                        admission.clone(),
                        reservation,
                    ),
                    Some(admission),
                )
            }
        }
        Method::AgentForkStatus => {
            let params = request.params.ok_or((id, Failure::Invalid))?;
            let params = ForkStatusRequest::parse(params).map_err(|error| (id, error))?;
            (Action::ForkStatus(params, agent_usage::deadline()), None)
        }
        Method::AgentForkNoticeStatus => {
            let params = request.params.ok_or((id, Failure::Invalid))?;
            let params = ForkStatusRequest::parse(params).map_err(|error| (id, error))?;
            (
                Action::ForkNoticeStatus(params, agent_usage::deadline()),
                None,
            )
        }
        Method::AgentForkWorktreePreview => {
            let params = request.params.ok_or((id, Failure::Invalid))?;
            let params = super::agent_fork::WorktreePreviewRequest::parse(params)
                .map_err(|error| (id, error))?;
            (
                Action::ForkWorktreePreview(params, agent_usage::deadline()),
                None,
            )
        }
        Method::AgentForkWorktreeStart => {
            let params = request.params.ok_or((id, Failure::Invalid))?;
            let params = super::agent_fork::WorktreeStartRequest::parse(params)
                .map_err(|error| (id, error))?;
            let admission = Arc::new(RunSendGate::default());
            let reservation = ForkReservation::acquire(params.target.pane_id())
                .map_err(|error| (id, agents::runtime(error)))?;
            (
                Action::ForkWorktreeStart(
                    params,
                    super::agent_fork::worktree_deadline(),
                    admission.clone(),
                    reservation,
                ),
                Some(admission),
            )
        }
        _ => return Err((id, Failure::Invalid)),
    };
    let credential = lease.secret();
    let attachment = shared.actor.as_ref().map(Actor::downgrade);
    let shared = shared.clone();
    let (mut send, receive) = oneshot::channel();
    tokio::spawn(async move {
        let operation = async {
            let (encoded, deadline, publication_scope) = match action {
                Action::AccountCost(key, deadline) => {
                    let (cost, generation) = shared
                        .agent_usage
                        .account_cost(connection.clone(), key.clone(), deadline)
                        .await?;
                    let encoded = cost.encode(id).map_err(|_| Failure::Internal)?;
                    (
                        encoded,
                        Some(deadline),
                        Some(PublicationScope::AccountCost(key, generation)),
                    )
                }
                Action::Insights(params, deadline) => {
                    let labels = current_workspace_labels(&shared)?;
                    let snapshot = shared
                        .agent_usage
                        .insights(
                            shared.files.clone(),
                            connection.clone(),
                            params,
                            labels,
                            shared.operator_requests.launch_path(),
                            deadline,
                        )
                        .await?;
                    let encoded = snapshot.encode(id).map_err(|_| Failure::Internal)?;
                    (encoded, Some(deadline), Some(PublicationScope::Insights))
                }
                Action::Accounts(deadline) => {
                    let snapshot = shared
                        .agent_usage
                        .accounts(connection.clone(), deadline)
                        .await?;
                    let encoded = snapshot.encode(id).map_err(|_| Failure::Internal)?;
                    (encoded, Some(deadline), None)
                }
                Action::List(params, deadline) => {
                    let catalogue = tokio::time::timeout_at(
                        deadline.into(),
                        shared.agent_usage.catalogue(
                            connection.clone(),
                            attachment.clone(),
                            deadline,
                        ),
                    )
                    .await
                    .map_err(|_| Failure::Cancelled)??;
                    let encoded = catalogue
                        .encode(id, &params)
                        .map_err(|_| Failure::Internal)?;
                    (encoded, Some(deadline), None)
                }
                Action::Resume(params, deadline, admission) => {
                    let caller = shared.agents.caller(credential)?;
                    let target = sodashitsu_agent_observation::Request::new(
                        params.workspace_id,
                        params.pane_id,
                        params.run_id,
                    )
                    .map_err(|_| Failure::Invalid)?;
                    let target = shared.agents.bind(caller, target)?;
                    let scope = shared
                        .panes
                        .conversation_scope(target, shared.actor.as_ref())
                        .await?;
                    let location = shared
                        .operator_requests
                        .resume(
                            scope,
                            connection.clone(),
                            shared.actor.as_ref(),
                            admission,
                            params,
                            shared.agent_usage.sources(),
                            deadline,
                        )
                        .await?;
                    let encoded = encode(
                        &json!({"id":id,"result":{
                            "workspace_id":location.workspace,"tab_id":location.tab,
                            "pane_id":location.pane,"run_id":location.run,
                        }}),
                        FRAME_BYTES,
                    )
                    .map_err(|_| Failure::Internal)?;
                    (encoded, None, None)
                }
                Action::ForkPreview(params, deadline) => {
                    let (scope, preview) = tokio::time::timeout_at(
                        deadline.into(),
                        super::agent_fork::preview(&shared, credential, params, deadline),
                    )
                    .await
                    .map_err(|_| Failure::Cancelled)??;
                    let encoded = encode(&json!({"id":id,"result":preview}), FRAME_BYTES)
                        .map_err(|_| Failure::Internal)?;
                    (
                        encoded,
                        Some(deadline),
                        Some(PublicationScope::Report(
                            scope,
                            preview.requires_foreground(),
                        )),
                    )
                }
                Action::ForkWorktreePreview(params, deadline) => {
                    let (scope, preview, requires_foreground) = tokio::time::timeout_at(
                        deadline.into(),
                        super::agent_fork::preview_worktree(&shared, credential, params, deadline),
                    )
                    .await
                    .map_err(|_| Failure::Cancelled)??;
                    let encoded = encode(&json!({"id":id,"result":preview}), FRAME_BYTES)
                        .map_err(|_| Failure::Internal)?;
                    (
                        encoded,
                        Some(deadline),
                        Some(PublicationScope::Report(scope, requires_foreground)),
                    )
                }
                Action::ForkStart(params, deadline, admission, reservation) => {
                    // Revocation stops new input, while the fork owner settles
                    // an already-created terminal or a submitted command.
                    let work = tokio::spawn(super::agent_fork::launch(
                        shared.clone(),
                        credential,
                        params,
                        connection.clone(),
                        admission,
                        deadline,
                        reservation,
                    ));
                    let launched = work.await.map_err(|_| Failure::Internal)??;
                    let encoded = encode(&json!({"id":id,"result":launched}), FRAME_BYTES)
                        .map_err(|_| Failure::Internal)?;
                    (encoded, None, None)
                }
                Action::ForkWorktreeStart(params, deadline, admission, reservation) => {
                    // The operation keeps ownership of an admitted Git child
                    // after a management connection drops its response.
                    let work = tokio::spawn(super::agent_fork::launch_worktree(
                        shared.clone(),
                        credential,
                        params,
                        connection.clone(),
                        admission,
                        deadline,
                        reservation,
                    ));
                    let launched = work.await.map_err(|_| Failure::Internal)??;
                    let encoded = encode(&json!({"id":id,"result":launched}), FRAME_BYTES)
                        .map_err(|_| Failure::Internal)?;
                    (encoded, None, None)
                }
                Action::ForkStatus(params, deadline) => {
                    let (status, run) = shared.fork_readiness.lookup(params)?;
                    let encoded = encode(&json!({"id":id,"result":status}), FRAME_BYTES)
                        .map_err(|_| Failure::Internal)?;
                    (encoded, Some(deadline), run.map(PublicationScope::Run))
                }
                Action::ForkNoticeStatus(params, deadline) => {
                    let status = shared.fork_readiness.lookup_notice(params)?;
                    let encoded = encode(&json!({"id":id,"result":status}), FRAME_BYTES)
                        .map_err(|_| Failure::Internal)?;
                    (encoded, Some(deadline), None)
                }
            };
            Ok(Prepared {
                encoded,
                connection,
                attachment,
                deadline,
                publication_scope,
            })
        };
        let result = tokio::select! { biased;
            _ = send.closed() => return,
            result = operation => result,
        };
        let _ = send.send(result);
    });
    Ok(Pending {
        id,
        receive,
        resume_admission,
    })
}

pub(super) async fn next(slot: &mut Option<Pending>) -> Reply {
    if let Some(pending) = slot.as_mut() {
        let id = pending.id;
        let output = (&mut pending.receive)
            .await
            .unwrap_or(Err(Failure::Internal.into()));
        slot.take();
        return Reply { id, output };
    }
    std::future::pending().await
}

pub(super) async fn deliver(
    reply: Reply,
    socket: &mut WebSocket,
    shared: &Shared,
    lease: &mut ClientLease,
) -> Result<(), ()> {
    let prepared = match reply.output {
        Ok(prepared) => prepared,
        Err(ResumeError::Request(error)) => {
            return conversation::reject(reply.id, error, socket, shared, lease).await;
        }
        Err(ResumeError::StartFailed) => {
            return json_send(
                socket,
                shared,
                lease,
                &json!({"id":reply.id,"error":{"code":"agent_start_failed"}}),
                FRAME_BYTES,
            )
            .await;
        }
    };
    wait_writer(socket, lease).await?;
    #[cfg(test)]
    if let Some(deadline) = prepared.deadline {
        shared.agent_usage.before_publication(deadline).await;
    }
    if matches!(prepared.publication_scope, Some(PublicationScope::Insights)) {
        let deadline = prepared.deadline.ok_or(())?;
        if let Err(error) = shared
            .agent_usage
            .insights_verify_namespace(shared.files.clone(), prepared.connection.clone(), deadline)
            .await
        {
            return conversation::reject(reply.id, error, socket, shared, lease).await;
        }
    }
    let send = || {
        if prepared
            .deadline
            .is_some_and(|deadline| Instant::now() >= deadline)
        {
            return Err(Failure::Cancelled);
        }
        Ok(Pin::new(&mut *socket).start_send(Message::Text(prepared.encoded.into())))
    };
    let result = match prepared.publication_scope {
        Some(PublicationScope::Report(scope, requires_foreground)) => {
            scope.publish_report(&prepared.connection, prepared.attachment.as_ref(), || {
                if requires_foreground && !scope.matches_reported_foreground() {
                    return Err(Failure::Changed);
                }
                send()
            })
        }
        Some(PublicationScope::AccountCost(key, generation)) => prepared
            .connection
            .publish(|| {
                shared
                    .agent_usage
                    .publish_cost(&key, generation, send)
                    .ok_or(Failure::NotFound)?
            })
            .map_err(agents::runtime)
            .and_then(|result| result),
        Some(PublicationScope::Insights) => prepared
            .connection
            .publish_with_attachment(prepared.attachment.as_ref(), send)
            .map_err(agents::runtime)
            .and_then(|result| result),
        Some(PublicationScope::Run(run)) => prepared
            .connection
            .publish_with_attachment(prepared.attachment.as_ref(), || {
                run.while_current(send).ok_or(Failure::Changed)?
            })
            .map_err(agents::runtime)
            .and_then(|result| result),
        None => prepared
            .connection
            .publish_with_attachment(prepared.attachment.as_ref(), send)
            .map_err(agents::runtime)
            .and_then(|result| result),
    };
    match result {
        Ok(Ok(())) => flush(socket, lease).await,
        Ok(Err(_)) => Err(()),
        Err(error) => conversation::reject(reply.id, error, socket, shared, lease).await,
    }
}
