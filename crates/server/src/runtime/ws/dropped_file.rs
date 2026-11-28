//! Streaming file uploads owned by one remote terminal screen.
use super::{
    ClientLease, Method, Request, Shared, WebSocket, encode, json_send, publication, wait_writer,
};
use crate::runtime::dropped_files::{
    Completion, Failure, PART_BYTES, RemoteOwner, Stop, StreamInput, StreamingSave,
};
use axum::body::Bytes;
use serde_json::{Value, json};
use sodashitsu_machines::control::Role;
use sodashitsu_protocol::dropped_file::remote::{Begin, Chunk, Selection};
use std::{
    collections::VecDeque,
    future::{Future, pending},
    pin::Pin,
    sync::Arc,
    time::{Duration, Instant},
};
use uuid::Uuid;

const REPLY_BYTES: usize = 32 * 1024;
type Result<T> = std::result::Result<T, Failure>;
type Task = Pin<Box<dyn Future<Output = Outcome> + Send>>;
struct Part {
    id: u32,
    bytes: Vec<u8>,
    end: u64,
}
struct Stage {
    id: Uuid,
    size: u64,
    received: u64,
    acked: u64,
    stop: Stop,
    owner: Option<RemoteOwner>,
    save: Option<StreamingSave>,
    input: Option<StreamInput>,
    completion: Option<Completion>,
    queue: VecDeque<Part>,
    failures: VecDeque<u32>,
    task: Option<Task>,
    retiring: bool,
    committing: bool,
}
impl Stage {
    fn retire(&mut self) {
        self.stop.cancel();
        self.retiring = true;
        self.failures
            .extend(self.queue.drain(..).map(|part| part.id));
    }
}
pub(super) struct Event(Outcome);
enum Outcome {
    Begun(u32, Result<StreamingSave>),
    Part(u32, u64, StreamInput, Result<()>),
    Committed(u32, Result<crate::runtime::dropped_files::Saved>),
    Rejected(u32),
    Settled(Result<()>),
}
#[derive(Default)]
pub(super) struct Screen {
    stage: Option<Stage>,
}
impl Drop for Screen {
    fn drop(&mut self) {
        if let Some(s) = &self.stage {
            s.stop.cancel();
        }
    }
}
impl Screen {
    pub(super) async fn next(&mut self) -> Event {
        if let Some(s) = &mut self.stage {
            if let Some(id) = s.failures.pop_front() {
                return Event(Outcome::Rejected(id));
            }
            if let Some(task) = &mut s.task {
                return Event(task.await);
            }
            if s.input.is_some() && !s.queue.is_empty() {
                let mut input = s.input.take().unwrap();
                let part = s.queue.pop_front().unwrap();
                let id = part.id;
                let end = part.end;
                s.task = Some(Box::pin(async move {
                    let mut result = Ok(());
                    let bytes = Bytes::from(part.bytes);
                    for offset in (0..bytes.len()).step_by(PART_BYTES) {
                        let end = (offset + PART_BYTES).min(bytes.len());
                        if let Err(e) = input.part(bytes.slice(offset..end)).await {
                            result = Err(e);
                            break;
                        }
                    }
                    Outcome::Part(id, end, input, result)
                }));
                return Event(s.task.as_mut().unwrap().await);
            }
            // No operation is in flight. Cancellation and expiry are monitored by the broker.
            if let Some(save) = &mut s.save {
                let result = save.result().await;
                return Event(Outcome::Committed(0, result));
            }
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
        let Some(s) = self.stage.as_mut() else {
            return Ok(());
        };
        if !matches!(event.0, Outcome::Rejected(_)) {
            s.task = None;
        }
        match event.0 {
            Outcome::Settled(result) => {
                result.map_err(|_| ())?;
                self.stage = None;
            }
            Outcome::Rejected(id) => {
                reply(id, Err(Failure::Changed), socket, shared, lease).await?
            }
            Outcome::Begun(id, result) => match result {
                Ok(mut save) if !s.retiring => {
                    let owner = save.remote_owner().ok_or(())?;
                    s.completion = Some(save.completion());
                    s.input = save.take_input();
                    s.owner = Some(owner.clone());
                    s.save = Some(save);
                    if !protected(
                        id,
                        &owner,
                        json!({"transfer_id":s.id}),
                        socket,
                        shared,
                        lease,
                    )
                    .await?
                    {
                        s.retire();
                    }
                }
                Ok(save) => {
                    s.completion = Some(save.completion());
                    s.save = Some(save);
                    reply(id, Err(Failure::Changed), socket, shared, lease).await?;
                }
                Err(e) => {
                    reply(id, Err(e), socket, shared, lease).await?;
                    self.stage = None;
                }
            },
            Outcome::Part(id, end, input, result) => {
                s.input = Some(input);
                match result {
                    Ok(()) if !s.retiring => {
                        let owner = s.owner.as_ref().ok_or(())?;
                        if protected(id, owner, json!({"next_offset":end}), socket, shared, lease)
                            .await?
                        {
                            s.acked = end;
                        } else {
                            s.retire();
                        }
                    }
                    Ok(()) => {
                        reply(id, Err(Failure::Changed), socket, shared, lease).await?;
                    }
                    Err(e) => {
                        s.retire();
                        reply(id, Err(e), socket, shared, lease).await?;
                    }
                }
            }
            Outcome::Committed(id, result) => {
                if id != 0 {
                    match result {
                        Ok(saved) if !s.retiring => {
                            let owner = saved.remote_owner().ok_or(())?;
                            let value = saved.response(|path| json!({"path":path}));
                            match value {
                                Ok(value) => {
                                    protected(id, &owner, value, socket, shared, lease).await?;
                                }
                                Err(e) => reply(id, Err(e), socket, shared, lease).await?,
                            }
                            self.stage = None;
                            return Ok(());
                        }
                        Ok(_) => reply(id, Err(Failure::Changed), socket, shared, lease).await?,
                        Err(e) => reply(id, Err(e), socket, shared, lease).await?,
                    }
                }
                if let Some(completion) = s.completion.take() {
                    s.task = Some(settlement_task(completion));
                } else {
                    self.stage = None;
                }
            }
        }
        Ok(())
    }
    pub(super) async fn request(
        &mut self,
        request: Request,
        socket: &mut WebSocket,
        shared: &Arc<Shared>,
        lease: &mut ClientLease,
    ) -> std::result::Result<(), ()> {
        let id = request.id;
        let result = self.accept(request, shared, lease);
        match result {
            Ok(None) => Ok(()),
            Ok(Some(value)) => reply(id, Ok(value), socket, shared, lease).await,
            Err(e) => reply(id, Err(e), socket, shared, lease).await,
        }
    }
    fn accept(
        &mut self,
        request: Request,
        shared: &Arc<Shared>,
        lease: &ClientLease,
    ) -> Result<Option<Value>> {
        if !shared
            .actor
            .as_ref()
            .is_some_and(|a| a.role() == Role::TerminalClient)
        {
            return Err(Failure::Unauthorized);
        }
        let params = request.params.ok_or(Failure::Invalid)?;
        let supplied = Selection::supplied_id(&params);
        if matches!(request.method, Method::DroppedFileBegin) {
            if self.stage.is_some() {
                return Err(Failure::Busy);
            }
            let begin = Begin::parse(params).map_err(wire_error)?;
            let actor = shared.actor.clone().ok_or(Failure::Unauthorized)?;
            let grant = lease
                .grant(&shared.auth)
                .map_err(|_| Failure::Unauthorized)?;
            let secret = lease.secret();
            let shared = shared.clone();
            let stop = Stop::new();
            let task_stop = stop.clone();
            let transfer_id = begin.transfer_id;
            let size = begin.size;
            let deadline = Instant::now() + Duration::from_millis(begin.hold_ms);
            let id = request.id;
            let task = Box::pin(async move {
                Outcome::Begun(
                    id,
                    shared
                        .dropped_files
                        .admit_remote(
                            secret,
                            grant,
                            &actor,
                            &shared.agents,
                            begin,
                            deadline,
                            task_stop,
                        )
                        .await,
                )
            });
            self.stage = Some(Stage {
                id: transfer_id,
                size,
                received: 0,
                acked: 0,
                stop,
                owner: None,
                save: None,
                input: None,
                completion: None,
                queue: VecDeque::new(),
                failures: VecDeque::new(),
                task: Some(task),
                retiring: false,
                committing: false,
            });
            return Ok(None);
        }
        let s = self
            .stage
            .as_mut()
            .filter(|s| Some(s.id) == supplied)
            .ok_or(Failure::Changed)?;
        if matches!(request.method, Method::DroppedFileCancel) {
            if Selection::parse(params).is_err() {
                s.retire();
                return Err(Failure::Invalid);
            }
            s.retire();
            return Ok(Some(json!({})));
        }
        if s.retiring {
            return Err(Failure::Changed);
        }
        let result = (|| -> Result<Option<Value>> {
            match request.method {
                Method::DroppedFileChunk => {
                    if s.owner.is_none()
                        || s.committing
                        || s.queue.len() + usize::from(s.task.is_some()) >= 4
                    {
                        return Err(Failure::Invalid);
                    }
                    let chunk = Chunk::parse(params).map_err(wire_error)?;
                    let end = chunk
                        .offset
                        .checked_add(chunk.bytes.len() as u64)
                        .ok_or(Failure::Limit)?;
                    if chunk.offset != s.received || end > s.size {
                        Err(Failure::Invalid)
                    } else {
                        s.received = end;
                        s.queue.push_back(Part {
                            id: request.id,
                            bytes: chunk.bytes,
                            end,
                        });
                        Ok(None)
                    }
                }
                Method::DroppedFileCommit => {
                    Selection::parse(params).map_err(wire_error)?;
                    if s.task.is_some() || !s.queue.is_empty() || s.acked != s.size {
                        Err(Failure::Invalid)
                    } else {
                        s.committing = true;
                        let mut input = s.input.take().ok_or(Failure::Changed)?;
                        let mut save = s.save.take().ok_or(Failure::Changed)?;
                        let id = request.id;
                        s.task = Some(Box::pin(async move {
                            let result = match input.finish().await {
                                Ok(()) => save.result().await,
                                Err(e) => {
                                    save.cancel();
                                    Err(e)
                                }
                            };
                            Outcome::Committed(id, result)
                        }));
                        Ok(None)
                    }
                }
                _ => Err(Failure::Invalid),
            }
        })();
        if result.is_err() {
            s.retire();
        }
        result
    }
}
fn settlement_task(mut completion: Completion) -> Task {
    Box::pin(async move { Outcome::Settled(completion.settled().await) })
}

fn wire_error(e: sodashitsu_protocol::json::Error) -> Failure {
    if matches!(e, sodashitsu_protocol::json::Error::InputLimit) {
        Failure::Limit
    } else {
        Failure::Invalid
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
        Err(e) => {
            let code = match e {
                Failure::Invalid => "dropped_file_invalid",
                Failure::Limit => "dropped_file_limit",
                Failure::Unauthorized => "authentication_required",
                Failure::Changed => "run_changed",
                Failure::Busy => "dropped_file_busy",
                Failure::Timeout => "dropped_file_timeout",
                Failure::Storage => "dropped_file_storage",
                Failure::Unknown => "outcome_unknown",
            };
            json!({"id":id,"error":{"code":code}})
        }
    };
    json_send(socket, shared, lease, &response, REPLY_BYTES).await
}
async fn protected(
    id: u32,
    owner: &RemoteOwner,
    value: Value,
    socket: &mut WebSocket,
    shared: &Shared,
    lease: &mut ClientLease,
) -> std::result::Result<bool, ()> {
    wait_writer(socket, lease).await?;
    let bytes = encode(&json!({"id":id,"result":value}), REPLY_BYTES)?;
    let authority = publication::Authority {
        subject: publication::Subject::DroppedFile(owner.clone()),
        scope: owner.scope.clone(),
        connection: owner.connection.clone(),
        actor: Some(owner.actor.clone()),
        deadline: owner.deadline.min(Instant::now() + Duration::from_secs(3)),
    };
    match publication::queue(socket, shared, authority, bytes) {
        Ok(Ok(queued)) => queued.flush(socket, lease).await.map(|()| true),
        Ok(Err(())) => Err(()),
        Err(_) => {
            reply(id, Err(Failure::Changed), socket, shared, lease).await?;
            Ok(false)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[tokio::test]
    async fn dropped_file_completion_sender_loss_wakes_screen_with_error() {
        let mut screen = Screen {
            stage: Some(Stage {
                id: Uuid::new_v4(),
                size: 0,
                received: 0,
                acked: 0,
                stop: Stop::new(),
                owner: None,
                save: None,
                input: None,
                completion: None,
                queue: VecDeque::new(),
                failures: VecDeque::new(),
                task: Some(settlement_task(Completion::closed_for_test())),
                retiring: true,
                committing: true,
            }),
        };
        let event = tokio::time::timeout(Duration::from_millis(100), screen.next())
            .await
            .expect("sender loss must wake the screen");
        assert!(matches!(event.0, Outcome::Settled(Err(Failure::Unknown))));
    }
}
