//! Move owned transfer replies through the current authenticated WebSocket.
use super::*;
use crate::runtime::{
    agents::{self, Failure as AgentFailure},
    bridge::realm::Actor,
    panes::BindingScope,
    work_binding::Project,
    work_transfer::{
        self, Failure, FinishedUpload, Owner, Part, Prepared, PreparedUpload, ReadyInstall,
        UploadedPart,
    },
};
use sodashitsu_machines::control::Role;
use sodashitsu_protocol::agent_transfer::{
    ImportChunk, ImportFinish, ImportStart, Install, Read, Start,
};
use tokio::{sync::oneshot, time::Instant as TransferInstant};

pub(super) const REQUEST_BYTES: usize = 2048;

type Result<T> = std::result::Result<T, Failure>;

pub(super) struct Pending {
    id: u32,
    receive: oneshot::Receiver<Result<Ready>>,
}

pub(super) struct Reply {
    id: u32,
    output: Result<Ready>,
}

enum Delivery {
    Start(Prepared, Arc<BindingScope>),
    Read(Part),
    ImportStart(PreparedUpload),
    ImportChunk(UploadedPart),
    ImportFinish(FinishedUpload),
    ImportInstall(ReadyInstall),
}

struct Ready {
    deadline: TransferInstant,
    owner: Owner,
    delivery: Delivery,
    encoded: String,
}

enum Action {
    Start(Start),
    Read(Read),
    ImportStart(ImportStart),
    ImportChunk(ImportChunk),
    ImportFinish(ImportFinish),
    ImportInstall(Install, Option<Project>),
}

pub(super) fn start(
    request: Request,
    pending: &Option<Pending>,
    shared: &Arc<Shared>,
    lease: &ClientLease,
    finished: Option<&FinishedUpload>,
) -> std::result::Result<Pending, (u32, Failure)> {
    let id = request.id;
    if shared
        .actor
        .as_ref()
        .is_some_and(|actor| actor.role() != Role::TerminalClient)
    {
        return Err((id, AgentFailure::Unauthorized.into()));
    }
    if pending.is_some() {
        return Err((id, AgentFailure::Busy.into()));
    }
    let params = request
        .params
        .ok_or((id, Failure::from(AgentFailure::Invalid)))?;
    let now = TransferInstant::now();
    let (action, deadline) = match request.method {
        Method::WorkExportStart => (
            Action::Start(
                Start::parse(params).map_err(|_| (id, Failure::from(AgentFailure::Invalid)))?,
            ),
            now + work_transfer::START_TIME,
        ),
        Method::WorkExportRead => (
            Action::Read(
                Read::parse(params).map_err(|_| (id, Failure::from(AgentFailure::Invalid)))?,
            ),
            now + work_transfer::READ_TIME,
        ),
        Method::WorkImportStart => (
            Action::ImportStart(
                ImportStart::parse(params)
                    .map_err(|_| (id, Failure::from(AgentFailure::Invalid)))?,
            ),
            now + work_transfer::START_TIME,
        ),
        Method::WorkImportChunk => (
            Action::ImportChunk(
                ImportChunk::parse(params)
                    .map_err(|_| (id, Failure::from(AgentFailure::Invalid)))?,
            ),
            now + work_transfer::READ_TIME,
        ),
        Method::WorkImportFinish => (
            Action::ImportFinish(
                ImportFinish::parse(params)
                    .map_err(|_| (id, Failure::from(AgentFailure::Invalid)))?,
            ),
            now + work_transfer::FINISH_TIME,
        ),
        Method::WorkImportInstall => {
            let install =
                Install::parse(params).map_err(|_| (id, Failure::from(AgentFailure::Invalid)))?;
            let received_in = if install.require_current_receipt {
                Some(
                    finished
                        .ok_or((id, Failure::from(AgentFailure::NotFound)))?
                        .project_for(&install)
                        .map_err(|error| (id, error))?,
                )
            } else {
                None
            };
            (
                Action::ImportInstall(install, received_in),
                now + work_transfer::FINISH_TIME,
            )
        }
        _ => return Err((id, Failure::from(AgentFailure::Invalid))),
    };
    let grant = lease
        .grant(&shared.auth)
        .map_err(|error| (id, Failure::from(agents::runtime(error))))?;
    let owner = Owner::new(grant, shared.actor.as_ref().map(Actor::downgrade));
    let credential = lease.secret();
    let shared = shared.clone();
    let (mut send, receive) = oneshot::channel();
    tokio::spawn(async move {
        let work = async {
            let (delivery, encoded) = match action {
                Action::Start(start) => {
                    let caller = shared.agents.caller(credential)?;
                    let target = sodashitsu_agent_observation::Request::new(
                        start.workspace_id,
                        start.pane_id,
                        start.run_id,
                    )
                    .map_err(|_| AgentFailure::Invalid)?;
                    let target = shared.agents.bind(caller, target)?;
                    let scope = Arc::new(
                        shared
                            .panes
                            .conversation_scope(target, shared.actor.as_ref())
                            .await?,
                    );
                    let prepared = shared
                        .work_transfer
                        .prepare(
                            &owner,
                            &scope,
                            start,
                            shared.agent_usage.sources(),
                            deadline,
                        )
                        .await?;
                    let encoded = prepared.encode(id)?;
                    (Delivery::Start(prepared, scope), encoded)
                }
                Action::Read(read) => {
                    let part = shared.work_transfer.read(&owner, &read, deadline).await?;
                    let encoded = part.encode(id, &read)?;
                    (Delivery::Read(part), encoded)
                }
                Action::ImportStart(start) => {
                    let prepared = shared
                        .work_transfer
                        .prepare_upload(&owner, shared.panes.source(), start, deadline)
                        .await?;
                    let encoded = prepared.encode(id);
                    (Delivery::ImportStart(prepared), encoded)
                }
                Action::ImportChunk(chunk) => {
                    let part = shared
                        .work_transfer
                        .upload_part(&owner, chunk, deadline)
                        .await?;
                    let encoded = part.encode(id);
                    (Delivery::ImportChunk(part), encoded)
                }
                Action::ImportFinish(finish) => {
                    let finished = shared
                        .work_transfer
                        .finish_upload(&owner, shared.panes.source(), finish.id, deadline)
                        .await?;
                    let directory = finished.directory();
                    (
                        Delivery::ImportFinish(finished),
                        json!({"id":id,"result":{"directory":directory}}).to_string(),
                    )
                }
                Action::ImportInstall(install, received_in) => {
                    let prepared = shared
                        .work_transfer
                        .install_history(
                            &owner,
                            shared.panes.source(),
                            install,
                            received_in,
                            shared.agent_usage.clone(),
                            deadline,
                        )
                        .await?;
                    let encoded = prepared.encode(id)?;
                    (Delivery::ImportInstall(prepared), encoded)
                }
            };
            Ok(Ready {
                deadline,
                owner,
                delivery,
                encoded,
            })
        };
        let result = tokio::select! { biased;
            _ = send.closed() => return,
            result = work => result,
        };
        let _ = send.send(result);
    });
    Ok(Pending { id, receive })
}

pub(super) async fn next(slot: &mut Option<Pending>) -> Reply {
    if let Some(pending) = slot.as_mut() {
        let id = pending.id;
        let output = (&mut pending.receive)
            .await
            .unwrap_or(Err(AgentFailure::Internal.into()));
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
    finished: &mut Option<FinishedUpload>,
) -> std::result::Result<(), ()> {
    let Ready {
        deadline,
        owner,
        delivery,
        encoded,
    } = match reply.output {
        Ok(ready) => ready,
        Err(error) => return reject(reply.id, error, socket, shared, lease).await,
    };
    wait_writer(socket, lease).await?;
    #[cfg(test)]
    shared
        .work_transfer
        .before_wire_for_test(work_transfer::WireStage::Acceptance)
        .await;
    #[cfg(test)]
    if matches!(
        &delivery,
        Delivery::ImportFinish(_) | Delivery::ImportInstall(_)
    ) && shared.work_transfer.take_lost_reply_for_test()
    {
        return Err(());
    }
    let send = || {
        Pin::new(&mut *socket)
            .start_send(Message::Text(encoded.into()))
            .map_err(|_| Failure::Transport)
    };
    let broker = &shared.work_transfer;
    let result = match delivery {
        Delivery::Start(prepared, scope) => {
            let outcome = scope.publish_report(owner.connection(), owner.attachment(), || {
                Ok(broker.register(owner.id(), &prepared, deadline, send))
            });
            outcome
                .map_err(Failure::from)
                .and_then(|result| result)
                .map(|expiry| {
                    broker.watch(&owner, expiry);
                })
        }
        Delivery::Read(part) => broker.publish_part(&owner, &part, deadline, send),
        Delivery::ImportStart(prepared) => broker
            .register_upload(&owner, &shared.panes.source(), &prepared, deadline, send)
            .map(|watch| broker.watch_upload(&owner, prepared, watch)),
        Delivery::ImportChunk(part) => broker.publish_upload_part(&owner, &part, deadline, send),
        Delivery::ImportFinish(upload) => owner.publish(send).map(|()| *finished = Some(upload)),
        Delivery::ImportInstall(install) => install.publish(&shared.panes.source(), &owner, send),
    };
    match result {
        Ok(()) => {
            #[cfg(test)]
            broker
                .before_wire_for_test(work_transfer::WireStage::Flush)
                .await;
            flush(socket, lease).await
        }
        Err(error) => reject(reply.id, error, socket, shared, lease).await,
    }
}

pub(super) async fn reject(
    id: u32,
    failure: Failure,
    socket: &mut WebSocket,
    shared: &Shared,
    lease: &mut ClientLease,
) -> std::result::Result<(), ()> {
    let code = match failure {
        Failure::Agent(error) => {
            return conversation::reject(id, error, socket, shared, lease).await;
        }
        Failure::Transport => return Err(()),
        Failure::ResultUnknown => "transfer_result_unknown",
        Failure::SyncUnknown => "transfer_sync_unknown",
        Failure::Unsupported => "transfer_unsupported",
        Failure::TimedOut => "transfer_timeout",
    };
    json_send(
        socket,
        shared,
        lease,
        &json!({"id":id,"error":{"code":code}}),
        FRAME_BYTES,
    )
    .await
}
