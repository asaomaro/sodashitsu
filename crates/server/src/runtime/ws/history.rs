//! History reads and resume requests stay independent of the WebSocket input loop.
use super::*;
use crate::runtime::{
    agent_usage,
    agents::{self, Failure},
    bridge::realm::{Actor, WeakActor},
    lifecycle::{ConnectionGrant, RunSendGate},
    operator_requests::resume::{self, ResumeError},
};
use sodashitsu_machines::control::Role;
use sodashitsu_protocol::agent_history::{ListRequest, ResumeRequest};
use tokio::sync::oneshot;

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
}

pub(super) struct Reply {
    id: u32,
    output: Result<Prepared, ResumeError>,
}

enum Action {
    List(ListRequest, Instant),
    Resume(ResumeRequest, Instant, Arc<RunSendGate>),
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
    let (action, resume_admission) = match request.method {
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
        _ => return Err((id, Failure::Invalid)),
    };
    let connection = lease
        .grant(&shared.auth)
        .map_err(|error| (id, agents::runtime(error)))?;
    let credential = lease.secret();
    let attachment = shared.actor.as_ref().map(Actor::downgrade);
    let shared = shared.clone();
    let (mut send, receive) = oneshot::channel();
    tokio::spawn(async move {
        let operation = async {
            let (encoded, deadline) = match action {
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
                    (encoded, Some(deadline))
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
                    (encoded, None)
                }
            };
            Ok(Prepared {
                encoded,
                connection,
                attachment,
                deadline,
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
    match prepared
        .connection
        .publish_with_attachment(prepared.attachment.as_ref(), || {
            if prepared
                .deadline
                .is_some_and(|deadline| Instant::now() >= deadline)
            {
                return Err(Failure::Cancelled);
            }
            Ok(Pin::new(&mut *socket).start_send(Message::Text(prepared.encoded.into())))
        }) {
        Ok(Ok(Ok(()))) => flush(socket, lease).await,
        Ok(Ok(Err(_))) => Err(()),
        Ok(Err(error)) => conversation::reject(reply.id, error, socket, shared, lease).await,
        Err(error) => {
            conversation::reject(reply.id, agents::runtime(error), socket, shared, lease).await
        }
    }
}
