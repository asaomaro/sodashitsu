//! One bounded upload owned by a currently selected SSH management socket.
use super::{
    ClientLease, Method, Request, Shared, WebSocket, encode, json_send, publication, wait_writer,
};
use crate::runtime::clipboard_images::{Failure, RemoteTarget, Upload};
use serde_json::{Value, json};
use sodashitsu_machines::control::Role;
use sodashitsu_protocol::clipboard_image::{
    Format,
    remote::{Begin, Chunk, Selection},
};
use std::{
    future::{Future, pending},
    pin::Pin,
    sync::Arc,
    time::{Duration, Instant},
};
use uuid::Uuid;

const LIFETIME: Duration = Duration::from_secs(30);
const REPLY_BYTES: usize = 32 * 1024;
type Result<T> = std::result::Result<T, Failure>;

struct Stage {
    id: Uuid,
    upload: Upload,
    format: Format,
    size: usize,
    bytes: Vec<u8>,
}

impl Stage {
    fn append(&mut self, chunk: Chunk) -> Result<usize> {
        self.upload.check()?;
        if chunk.offset != self.bytes.len() || chunk.bytes.len() > self.size - self.bytes.len() {
            return Err(Failure::Invalid);
        }
        self.bytes.extend_from_slice(&chunk.bytes);
        Ok(self.bytes.len())
    }
}

enum Ready {
    Begun(Stage),
    Saved(RemoteTarget, String),
}

type Task = Pin<Box<dyn Future<Output = Result<Ready>> + Send>>;

struct Pending {
    id: u32,
    transfer: Option<(Uuid, RemoteTarget)>,
    task: Task,
}

pub(super) struct Event(Outcome);

enum Outcome {
    Completed(u32, Result<Ready>),
    Invalidated,
}

#[derive(Default)]
pub(super) struct Screen {
    stage: Option<Stage>,
    pending: Option<Pending>,
}

impl Drop for Screen {
    fn drop(&mut self) {
        if let Some((_, target)) = self
            .pending
            .as_ref()
            .and_then(|pending| pending.transfer.as_ref())
        {
            target.cancel();
        }
    }
}

impl Screen {
    pub(super) async fn next(&mut self) -> Event {
        if let Some(pending) = &mut self.pending {
            let result = pending.task.as_mut().await;
            let id = pending.id;
            self.pending = None;
            return Event(Outcome::Completed(id, result));
        }
        if let Some(stage) = &self.stage {
            stage.upload.invalidated().await;
            self.stage = None;
            return Event(Outcome::Invalidated);
        }
        pending().await
    }

    pub(super) async fn deliver(
        &mut self,
        event: Event,
        socket: &mut WebSocket,
        shared: &Shared,
        lease: &mut ClientLease,
    ) -> std::result::Result<(), ()> {
        match event.0 {
            Outcome::Invalidated => Ok(()),
            Outcome::Completed(id, Err(error)) => {
                reply(id, Err(error), socket, shared, lease).await
            }
            Outcome::Completed(id, Ok(Ready::Saved(target, path))) => {
                protected(id, &target, json!({"path":path}), socket, shared, lease)
                    .await
                    .map(|_| ())
            }
            Outcome::Completed(id, Ok(Ready::Begun(stage))) => {
                let target = stage.upload.remote_target().ok_or(())?;
                let result = protected(
                    id,
                    &target,
                    json!({"transfer_id":stage.id}),
                    socket,
                    shared,
                    lease,
                )
                .await;
                if result? && stage.upload.check().is_ok() {
                    self.stage = Some(stage);
                }
                Ok(())
            }
        }
    }

    pub(super) async fn request(
        &mut self,
        request: Request,
        socket: &mut WebSocket,
        shared: &Arc<Shared>,
        lease: &mut ClientLease,
    ) -> std::result::Result<(), ()> {
        let id = request.id;
        let result = if id != 0
            && shared
                .actor
                .as_ref()
                .is_some_and(|actor| actor.role() == Role::TerminalClient)
        {
            self.accept(request, shared, lease)
        } else {
            Err(Failure::Unauthorized)
        };
        match result {
            Ok(None) => Ok(()),
            Ok(Some(value)) => reply(id, Ok(value), socket, shared, lease).await,
            Err(error) => reply(id, Err(error), socket, shared, lease).await,
        }
    }

    fn accept(
        &mut self,
        request: Request,
        shared: &Arc<Shared>,
        lease: &ClientLease,
    ) -> Result<Option<Value>> {
        let params = request.params.ok_or(Failure::Invalid)?;
        let supplied = Selection::supplied_id(&params);
        match request.method {
            Method::ClipboardImageBegin => {
                if self.stage.is_some() || self.pending.is_some() {
                    return Err(Failure::Busy);
                }
                let begin = Begin::parse(params).map_err(wire_error)?;
                let actor = shared.actor.clone().ok_or(Failure::Unauthorized)?;
                let grant = lease
                    .grant(&shared.auth)
                    .map_err(|_| Failure::Unauthorized)?;
                let secret = lease.secret();
                let shared = shared.clone();
                let lifetime = LIFETIME;
                #[cfg(test)]
                let lifetime = shared.clipboard_images.remote_lifetime_for_test(lifetime);
                let deadline = Instant::now() + lifetime;
                self.pending = Some(Pending {
                    id: request.id,
                    transfer: None,
                    task: Box::pin(async move {
                        let upload = shared
                            .clipboard_images
                            .admit_remote(secret, grant, &actor, &shared.agents, begin, deadline)
                            .await?;
                        let id = sodashitsu_domain::new_id().map_err(|_| Failure::Storage)?;
                        let mut bytes = Vec::new();
                        bytes
                            .try_reserve_exact(begin.size)
                            .map_err(|_| Failure::Busy)?;
                        Ok(Ready::Begun(Stage {
                            id,
                            upload,
                            format: begin.format,
                            size: begin.size,
                            bytes,
                        }))
                    }),
                });
                Ok(None)
            }
            Method::ClipboardImageChunk => {
                let Some(stage) = self
                    .stage
                    .as_mut()
                    .filter(|stage| Some(stage.id) == supplied)
                else {
                    return Err(Failure::Changed);
                };
                let result = Chunk::parse(params)
                    .map_err(wire_error)
                    .and_then(|chunk| stage.append(chunk));
                if result.is_err() {
                    self.stage = None;
                }
                result.map(|next_offset| Some(json!({"next_offset":next_offset})))
            }
            Method::ClipboardImageCommit => {
                let stage = self.take_stage(supplied)?;
                Selection::parse(params).map_err(wire_error)?;
                if stage.bytes.len() != stage.size {
                    return Err(Failure::Invalid);
                }
                let target = stage.upload.remote_target().ok_or(Failure::Storage)?;
                let broker = shared.clipboard_images.clone();
                self.pending = Some(Pending {
                    id: request.id,
                    transfer: Some((stage.id, target.clone())),
                    task: Box::pin(async move {
                        let path = broker.save(stage.upload, stage.format, stage.bytes).await?;
                        Ok(Ready::Saved(target, path))
                    }),
                });
                Ok(None)
            }
            Method::ClipboardImageCancel => {
                let id = Selection::parse(params).map_err(wire_error)?.transfer_id;
                let committing = self
                    .pending
                    .as_ref()
                    .and_then(|pending| pending.transfer.as_ref());
                if let Some((_, target)) = committing.filter(|(transfer, _)| *transfer == id) {
                    target.cancel();
                    self.pending = None;
                } else {
                    self.take_stage(Some(id))?;
                }
                Ok(Some(json!({"cancelled":true})))
            }
            _ => Err(Failure::Invalid),
        }
    }

    fn take_stage(&mut self, requested: Option<Uuid>) -> Result<Stage> {
        if self
            .stage
            .as_ref()
            .is_some_and(|stage| Some(stage.id) == requested)
        {
            return self.stage.take().ok_or(Failure::Changed);
        }
        Err(Failure::Changed)
    }
}

fn wire_error(error: sodashitsu_protocol::json::Error) -> Failure {
    match error {
        sodashitsu_protocol::json::Error::InputLimit => Failure::Limit,
        _ => Failure::Invalid,
    }
}

async fn reply(
    id: u32,
    result: Result<Value>,
    socket: &mut WebSocket,
    shared: &Shared,
    lease: &mut ClientLease,
) -> std::result::Result<(), ()> {
    let response = match result {
        Ok(value) => json!({"id":id,"result":value}),
        Err(error) => {
            let code = match error {
                Failure::Invalid => "invalid_input",
                Failure::Limit => "clipboard_image_limit",
                Failure::Unauthorized => "authentication_required",
                Failure::Changed => "run_changed",
                Failure::Busy => "capacity",
                Failure::Timeout => "clipboard_image_timeout",
                Failure::Storage => "unavailable",
                Failure::Unknown => "clipboard_image_result_unknown",
            };
            json!({"id":id,"error":{"code":code}})
        }
    };
    json_send(socket, shared, lease, &response, REPLY_BYTES).await
}

async fn protected(
    id: u32,
    target: &RemoteTarget,
    value: Value,
    socket: &mut WebSocket,
    shared: &Shared,
    lease: &mut ClientLease,
) -> std::result::Result<bool, ()> {
    wait_writer(socket, lease).await?;
    let bytes = encode(&json!({"id":id,"result":value}), REPLY_BYTES)?;
    let authority = publication::Authority {
        subject: publication::Subject::Run,
        scope: target.scope.clone(),
        connection: target.connection.clone(),
        actor: Some(target.actor.clone()),
        deadline: target.deadline.min(Instant::now() + Duration::from_secs(3)),
    };
    match publication::queue(socket, shared, authority, bytes) {
        Ok(Ok(queued)) => queued.flush(socket, lease).await.map(|()| true),
        Ok(Err(())) => Err(()),
        Err(error) => {
            let failure = match error {
                crate::runtime::agents::Failure::Unauthorized => Failure::Unauthorized,
                crate::runtime::agents::Failure::Cancelled => Failure::Timeout,
                _ => Failure::Changed,
            };
            reply(id, Err(failure), socket, shared, lease)
                .await
                .map(|()| false)
        }
    }
}
