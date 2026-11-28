use super::storage::{self, CHUNK_BYTES, Part};
use crate::{
    auth::Secret,
    runtime::{
        Error, agents,
        bridge::realm::{Actor, WeakActor},
        lifecycle::ConnectionGrant,
        panes::{BindingRun, BindingScope, Hub},
        storage::StateFiles,
        transport::HttpDeadline,
    },
};
use axum::body::{Body, Bytes};
use futures_util::StreamExt;
use sodashitsu_persist::{
    Kind, Stage, TargetEffect,
    operation::{OperationPool, Outcome},
};
use sodashitsu_protocol::dropped_file::{FileName, MAX_BYTES};
use std::{
    sync::{
        Arc,
        atomic::{AtomicU8, Ordering},
    },
    time::{Duration, Instant as StdInstant},
};
use tokio::{
    sync::{Semaphore, mpsc, oneshot, watch},
    time::{Instant, timeout, timeout_at},
};
use uuid::Uuid;

const RECEIVE_TIME: Duration = Duration::from_secs(60);
const IDLE_TIME: Duration = Duration::from_secs(12);
const RESPONSE_TIME: Duration = Duration::from_secs(4);
const STORAGE_TIME: Duration = Duration::from_secs(75);
const CLEANUP_TIME: Duration = Duration::from_secs(2);
const LOOKUP_TIME: Duration = Duration::from_secs(2);
const STARTUP_TIME: Duration = Duration::from_secs(6);
const QUEUE_CHUNKS: usize = 2;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::runtime) enum Failure {
    Invalid,
    Limit,
    Unauthorized,
    Changed,
    Busy,
    Timeout,
    Storage,
    Unknown,
}

type Result<T> = std::result::Result<T, Failure>;

/// Created before asynchronous admission so cancellation can win the lookup.
#[derive(Clone)]
pub(in crate::runtime) struct Stop {
    state: Arc<AtomicU8>,
    changes: watch::Sender<bool>,
}
impl Stop {
    pub(in crate::runtime) fn new() -> Self {
        Self {
            state: Arc::new(AtomicU8::new(0)),
            changes: watch::channel(false).0,
        }
    }
    pub(in crate::runtime) fn cancel(&self) {
        self.state.fetch_or(1, Ordering::AcqRel);
        self.changes.send_replace(true);
    }
    fn while_open<T>(&self, effect: impl FnOnce() -> T) -> Result<T> {
        if self.state.load(Ordering::Acquire) & 1 != 0 {
            return Err(Failure::Changed);
        }
        Ok(effect())
    }
    fn begin_rename<T>(&self, effect: impl FnOnce() -> T) -> Result<T> {
        self.state
            .compare_exchange(0, 2, Ordering::AcqRel, Ordering::Acquire)
            .map_err(|_| Failure::Changed)?;
        Ok(effect())
    }
    async fn ended(&self) {
        let _ = self.changes.subscribe().wait_for(|v| *v).await;
    }
}

#[derive(Clone)]
pub(in crate::runtime) struct RemoteOwner {
    pub(in crate::runtime) connection: ConnectionGrant,
    pub(in crate::runtime) actor: WeakActor,
    pub(in crate::runtime) scope: Arc<BindingScope>,
    pub(in crate::runtime) deadline: StdInstant,
    pub(in crate::runtime) stop: Stop,
}
impl RemoteOwner {
    /// Also usable by the physical response publication fence.
    pub(in crate::runtime) fn publish<T>(&self, effect: impl FnOnce() -> T) -> Result<T> {
        self.scope
            .publish_run(&self.connection, Some(&self.actor), || {
                if StdInstant::now() >= self.deadline {
                    return Err(agents::Failure::Cancelled);
                }
                self.stop
                    .while_open(effect)
                    .map_err(|_| agents::Failure::Changed)
            })
            .map_err(agent_failure)
    }
}
#[derive(Clone)]
enum Owner {
    Local {
        connection: ConnectionGrant,
        run: BindingRun,
        stop: Stop,
    },
    Remote(RemoteOwner),
}
impl Owner {
    fn publish<T>(&self, effect: impl FnOnce() -> T) -> Result<T> {
        match self {
            Self::Local {
                connection,
                run,
                stop,
            } => connection
                .publish(|| run.while_current(|| stop.while_open(effect)))
                .map_err(runtime_failure)?
                .ok_or(Failure::Changed)?,
            Self::Remote(remote) => remote.publish(effect),
        }
    }
    fn rename<T>(&self, effect: impl FnOnce() -> T) -> Result<T> {
        match self {
            Self::Local {
                connection,
                run,
                stop,
            } => connection
                .publish(|| run.while_current(|| stop.begin_rename(effect)))
                .map_err(runtime_failure)?
                .ok_or(Failure::Changed)?,
            Self::Remote(remote) => remote
                .scope
                .publish_run(&remote.connection, Some(&remote.actor), || {
                    if StdInstant::now() >= remote.deadline {
                        return Err(agents::Failure::Cancelled);
                    }
                    remote
                        .stop
                        .begin_rename(effect)
                        .map_err(|_| agents::Failure::Changed)
                })
                .map_err(agent_failure),
        }
    }
    async fn invalidated(&self) -> Failure {
        match self {
            Self::Local {
                connection, run, ..
            } => tokio::select! { biased;
                _ = disconnected(connection) => Failure::Unauthorized,
                _ = run.ended() => Failure::Changed,
            },
            Self::Remote(remote) => tokio::select! { biased;
                _ = disconnected(&remote.connection) => Failure::Unauthorized,
                _ = remote.actor.ended() => Failure::Unauthorized,
                _ = remote.scope.run_ended() => Failure::Changed,
                _ = remote.stop.ended() => Failure::Changed,
                _ = tokio::time::sleep_until(remote.deadline.into()) => Failure::Timeout,
            },
        }
    }
}
fn agent_failure(error: agents::Failure) -> Failure {
    match error {
        agents::Failure::Unauthorized => Failure::Unauthorized,
        agents::Failure::NotFound | agents::Failure::Changed => Failure::Changed,
        agents::Failure::Cancelled => Failure::Timeout,
        agents::Failure::Busy => Failure::Busy,
        _ => Failure::Storage,
    }
}
pub(in crate::runtime) struct Saved {
    owner: Owner,
    path: String,
}
impl Saved {
    pub(in crate::runtime) fn response<T>(self, effect: impl FnOnce(String) -> T) -> Result<T> {
        self.owner.publish(|| effect(self.path))
    }
    pub(in crate::runtime) fn remote_owner(&self) -> Option<RemoteOwner> {
        match &self.owner {
            Owner::Remote(owner) => Some(owner.clone()),
            _ => None,
        }
    }
}

/// Dropping the transport cancels input, while the broker supervisor owns settlement.
pub(in crate::runtime) struct StreamInput {
    send: Option<mpsc::Sender<Part>>,
    owner: Owner,
    declared: u64,
    received: u64,
    progress: watch::Sender<Option<Instant>>,
}
impl StreamInput {
    pub(in crate::runtime) async fn part(&mut self, bytes: Bytes) -> Result<()> {
        if bytes.is_empty() || bytes.len() > CHUNK_BYTES {
            return Err(Failure::Invalid);
        }
        let next = self
            .received
            .checked_add(bytes.len() as u64)
            .ok_or(Failure::Limit)?;
        if next > self.declared {
            return Err(Failure::Invalid);
        }
        let independent = Bytes::copy_from_slice(&bytes);
        self.send
            .as_ref()
            .ok_or(Failure::Changed)?
            .send(Part::Bytes(independent))
            .await
            .map_err(|_| self.owner.publish(|| ()).err().unwrap_or(Failure::Storage))?;
        self.received = next;
        self.progress.send_replace(Some(Instant::now()));
        Ok(())
    }
    pub(in crate::runtime) async fn finish(&mut self) -> Result<()> {
        if self.received != self.declared {
            return Err(Failure::Invalid);
        }
        let send = self.send.take().ok_or(Failure::Changed)?;
        send.send(Part::Complete)
            .await
            .map_err(|_| self.owner.publish(|| ()).err().unwrap_or(Failure::Storage))?;
        self.progress.send_replace(None);
        Ok(())
    }
}
/// Completion of the worker and release of its shared admission permit.
#[derive(Clone)]
pub(in crate::runtime) struct Completion {
    receiver: watch::Receiver<bool>,
}
impl Completion {
    #[cfg(test)]
    pub(in crate::runtime) fn closed_for_test() -> Self {
        let (send, receiver) = watch::channel(false);
        drop(send);
        Self { receiver }
    }
    pub(in crate::runtime) async fn settled(&mut self) -> Result<()> {
        loop {
            if *self.receiver.borrow_and_update() {
                return Ok(());
            }
            self.receiver
                .changed()
                .await
                .map_err(|_| Failure::Unknown)?;
        }
    }
}

pub(in crate::runtime) struct StreamingSave {
    input: Option<StreamInput>,
    stop: Stop,
    owner: Owner,
    result: oneshot::Receiver<Result<Saved>>,
    armed: bool,
    _progress: watch::Sender<Option<Instant>>,
    completion: Completion,
}
impl StreamingSave {
    pub(in crate::runtime) fn completion(&self) -> Completion {
        self.completion.clone()
    }
    pub(in crate::runtime) fn take_input(&mut self) -> Option<StreamInput> {
        self.input.take()
    }
    pub(in crate::runtime) fn remote_owner(&self) -> Option<RemoteOwner> {
        match &self.owner {
            Owner::Remote(remote) => Some(remote.clone()),
            _ => None,
        }
    }
    pub(in crate::runtime) fn stop(&self) -> Stop {
        self.stop.clone()
    }
    pub(in crate::runtime) fn cancel(&self) {
        self.stop.cancel();
    }
    pub(in crate::runtime) async fn result(&mut self) -> Result<Saved> {
        let result = (&mut self.result).await.unwrap_or(Err(Failure::Unknown));
        self.armed = false;
        result
    }
}
impl Drop for StreamingSave {
    fn drop(&mut self) {
        if self.armed {
            self.stop.cancel();
        }
    }
}

pub(in crate::runtime) struct Broker {
    files: Arc<StateFiles>,
    panes: Arc<Hub>,
    slots: Arc<Semaphore>,
    worker: OperationPool,
    stopping: watch::Sender<bool>,
    #[cfg(test)]
    settings: std::sync::Mutex<test_control::Settings>,
}

impl Broker {
    pub(in crate::runtime) fn new(files: Arc<StateFiles>, panes: Arc<Hub>) -> Arc<Self> {
        Arc::new(Self {
            files,
            panes,
            slots: Arc::new(Semaphore::new(1)),
            worker: OperationPool::new(),
            stopping: watch::channel(false).0,
            #[cfg(test)]
            settings: std::sync::Mutex::default(),
        })
    }

    pub(in crate::runtime) async fn prune_on_start(&self) {
        let Ok(permit) = self.slots.clone().try_acquire_owned() else {
            eprintln!("soda: local file upload startup could not acquire retention capacity");
            return;
        };
        let files = self.files.clone();
        let result = if let Ok(job) = self.worker.start(STARTUP_TIME, move |context| {
            let _permit = permit;
            storage::startup(context, &files)
        }) {
            matches!(job.wait().await, Outcome::Finished(Ok(())))
        } else {
            false
        };
        if !result {
            eprintln!("soda: local file upload retention could not be reconciled");
        }
    }

    pub(in crate::runtime) async fn drain(&self) -> crate::runtime::Result<()> {
        self.stopping.send_replace(true);
        let _permit = self
            .slots
            .acquire()
            .await
            .map_err(|_| Error::ShutdownIncomplete)?;
        self.slots.close();
        Ok(())
    }

    async fn stop_signal(&self) {
        let _ = self
            .stopping
            .subscribe()
            .wait_for(|stopping| *stopping)
            .await;
    }

    /// Admit a remote owner only after checking the terminal session and pinned scope.
    pub(in crate::runtime) async fn admit_remote(
        &self,
        secret: Secret,
        connection: ConnectionGrant,
        actor: &Actor,
        context: &Arc<agents::Context>,
        begin: sodashitsu_protocol::dropped_file::remote::Begin,
        deadline: StdInstant,
        stop: Stop,
    ) -> Result<StreamingSave> {
        let deadline = deadline.min(StdInstant::now() + Duration::from_millis(begin.hold_ms));
        let weak = actor.downgrade();
        if !weak.owns_terminal_session(&secret) || !weak.current() {
            return Err(Failure::Unauthorized);
        }
        connection.check_session(&secret).map_err(runtime_failure)?;
        stop.while_open(|| ())?;
        if *self.stopping.borrow() {
            return Err(Failure::Unauthorized);
        }
        let permit = self
            .slots
            .clone()
            .try_acquire_owned()
            .map_err(|_| Failure::Busy)?;
        let location = sodashitsu_agent_observation::Request::new(
            begin.workspace_id,
            begin.pane_id,
            begin.run_id,
        )
        .map_err(|_| Failure::Invalid)?;
        let caller = context.caller(secret).map_err(agent_failure)?;
        let bound = context.bind(caller, location).map_err(agent_failure)?;
        let scope = tokio::select! { biased;
            _ = stop.ended() => return Err(Failure::Changed),
            _ = self.stop_signal() => return Err(Failure::Unauthorized),
            _ = tokio::time::sleep_until(deadline.into()) => return Err(Failure::Timeout),
            result = timeout(LOOKUP_TIME, self.panes.conversation_scope(bound, Some(actor))) =>
                result.map_err(|_| Failure::Timeout)?.map_err(agent_failure)?,
        };
        let remote = RemoteOwner {
            connection,
            actor: weak,
            scope: Arc::new(scope),
            deadline,
            stop: stop.clone(),
        };
        remote.publish(|| ())?;
        self.start(Owner::Remote(remote), stop, permit, begin.name, begin.size)
    }

    fn start(
        &self,
        owner: Owner,
        stop: Stop,
        permit: tokio::sync::OwnedSemaphorePermit,
        name: FileName,
        length: u64,
    ) -> Result<StreamingSave> {
        #[cfg(test)]
        let (pause, storage_time, cleanup_time) = {
            let mut settings = self.settings.lock().unwrap();
            let (storage, cleanup) = settings
                .worker_deadlines
                .unwrap_or((STORAGE_TIME, CLEANUP_TIME));
            (settings.pause.take(), storage, cleanup)
        };
        #[cfg(not(test))]
        let (storage_time, cleanup_time) = (STORAGE_TIME, CLEANUP_TIME);
        let (send, receive) = mpsc::channel(QUEUE_CHUNKS);
        let files = self.files.clone();
        let worker_owner = owner.clone();
        // Both worker and supervisor keep the slot until actual worker settlement.
        let permit = Arc::new(permit);
        let worker_permit = permit.clone();
        let operation = self
            .worker
            .start(storage_time, move |context| {
                let _permit = worker_permit;
                #[cfg(test)]
                let gate = test_control::WorkerPause::new(pause);
                let result = storage::save(
                    context,
                    &files,
                    name,
                    length,
                    receive,
                    |claim| {
                        #[cfg(test)]
                        gate.accepting();
                        worker_owner.publish(claim).map_err(persist_failure)?
                    },
                    |rename| {
                        #[cfg(test)]
                        gate.accepting();
                        worker_owner.rename(rename).map_err(persist_failure)?
                    },
                );
                #[cfg(test)]
                if result.is_ok() {
                    gate.published();
                }
                result
            })
            .map_err(|_| Failure::Busy)?;
        let control = operation.cancellation();
        let (result_send, result) = oneshot::channel();
        let (completed, completion) = watch::channel(false);
        let completion = Completion {
            receiver: completion,
        };
        #[cfg(test)]
        {
            self.settings.lock().unwrap().completion = Some(completion.clone());
        }
        let remote_idle = matches!(owner, Owner::Remote(_));
        let (progress, mut progress_rx) = watch::channel(Some(Instant::now()));
        let monitor_owner = owner.clone();
        let monitor_stop = stop.clone();
        let mut stopping = self.stopping.subscribe();
        tokio::spawn(async move {
            let saving = operation.wait();
            tokio::pin!(saving);
            let mut failure = None;
            let outcome = tokio::select! { biased;
                why = monitor_owner.invalidated() => { failure = Some(why); control.cancel(); saving.await },
                _ = async {
                    if !remote_idle { std::future::pending::<()>().await; }
                    loop {
                        let last = *progress_rx.borrow_and_update();
                        tokio::select! {
                            _ = async { match last { Some(last) => tokio::time::sleep_until(last + IDLE_TIME).await, None => std::future::pending::<()>().await } } => break,
                            changed = progress_rx.changed() => if changed.is_err() { break; },
                        }
                    }
                } => { failure = Some(Failure::Timeout); control.cancel(); saving.await },
                _ = monitor_stop.ended() => { failure = Some(Failure::Changed); control.cancel(); saving.await },
                _ = async { let _ = stopping.wait_for(|v| *v).await; } => { failure = Some(Failure::Unauthorized); control.cancel(); saving.await },
                outcome = &mut saving => outcome,
            };
            // Give the caller a bounded answer, but keep owning the slot until
            // the worker has actually completed its cleanup and settled.
            let report = match timeout(cleanup_time, control.settled()).await {
                Ok(report) => report,
                Err(_) => {
                    let failure = match &monitor_owner {
                        Owner::Local { .. } => monitor_owner
                            .publish(|| ())
                            .err()
                            .unwrap_or(Failure::Unknown),
                        Owner::Remote(_) => Failure::Unknown,
                    };
                    let _ = result_send.send(Err(failure));
                    control.settled().await;
                    drop(permit);
                    completed.send_replace(true);
                    return;
                }
            };
            let path = match outcome {
                Outcome::Finished(result) => {
                    match (result, report.effect, report.cleanup_incomplete, failure) {
                        (Ok(path), TargetEffect::Replaced, false, None) => Ok(path),
                        (_, TargetEffect::None, false, Some(why)) => Err(why),
                        (Err(error), TargetEffect::None, false, None) => Err(worker_failure(error)),
                        _ => Err(Failure::Unknown),
                    }
                }
                Outcome::TimedOut(_) | Outcome::Cancelled(_)
                    if report.effect == TargetEffect::None && !report.cleanup_incomplete =>
                {
                    Err(failure.unwrap_or(Failure::Timeout))
                }
                _ => Err(Failure::Unknown),
            };
            let response = match &monitor_owner {
                Owner::Local { .. } => monitor_owner.publish(|| ()).and(path),
                Owner::Remote(_) => path.and_then(|path| monitor_owner.publish(|| path)),
            }
            .map(|path| Saved {
                owner: monitor_owner,
                path,
            });
            drop(permit);
            completed.send_replace(true);
            let _ = result_send.send(response);
        });
        Ok(StreamingSave {
            input: Some(StreamInput {
                send: Some(send),
                owner: owner.clone(),
                declared: length,
                received: 0,
                progress: progress.clone(),
            }),
            stop,
            owner,
            result,
            armed: true,
            _progress: progress,
            completion,
        })
    }

    pub(in crate::runtime) async fn receive(
        &self,
        secret: Secret,
        connection: ConnectionGrant,
        pane: Uuid,
        run: Uuid,
        name: FileName,
        length: u64,
        body: Body,
        deadline: Option<HttpDeadline>,
    ) -> Result<Saved> {
        connection.check_session(&secret).map_err(runtime_failure)?;
        if *self.stopping.borrow() {
            return Err(Failure::Unauthorized);
        }
        let permit = self
            .slots
            .clone()
            .try_acquire_owned()
            .map_err(|_| Failure::Busy)?;
        let run = timeout(
            LOOKUP_TIME,
            self.panes.upload_run(secret, pane, run, connection.clone()),
        )
        .await
        .map_err(|_| Failure::Timeout)?
        .map_err(runtime_failure)?;
        let stop = Stop::new();
        let owner = Owner::Local {
            connection,
            run,
            stop: stop.clone(),
        };
        owner.publish(|| ())?;
        #[cfg(test)]
        let (receive_time, idle_time) = self
            .settings
            .lock()
            .unwrap()
            .deadlines
            .unwrap_or((RECEIVE_TIME, IDLE_TIME));
        #[cfg(not(test))]
        let (receive_time, idle_time) = (RECEIVE_TIME, IDLE_TIME);
        let mut upload = self.start(owner, stop, permit, name, length)?;
        if let Some(deadline) = deadline {
            deadline.allow_admitted_upload(STORAGE_TIME + CLEANUP_TIME + RESPONSE_TIME);
        }
        let send = upload
            .input
            .take()
            .expect("new upload owns sender")
            .send
            .expect("new input owns sender");
        let read = timeout(receive_time, read_body(body, length, send, idle_time));
        tokio::pin!(read);
        let failure = tokio::select! { biased;
            result = &mut upload.result => { upload.armed = false; return result.unwrap_or(Err(Failure::Unknown)); },
            result = &mut read => result.unwrap_or(Err(Failure::Timeout)).err(),
        };
        if let Some(failure) = failure {
            upload.cancel();
            // The monitor continues even when this request gives up waiting.
            return match timeout(CLEANUP_TIME, upload.result()).await {
                Ok(Err(Failure::Changed)) => Err(failure),
                Ok(Err(other)) => Err(other),
                Ok(Ok(_)) | Err(_) => Err(Failure::Unknown),
            };
        }
        upload.result().await
    }
}

async fn read_body(
    body: Body,
    declared: u64,
    send: mpsc::Sender<Part>,
    idle: Duration,
) -> Result<()> {
    let mut chunks = body.into_data_stream();
    let mut received = 0u64;
    let mut block = Vec::with_capacity(CHUNK_BYTES);
    let mut idle_limit = Instant::now() + idle;
    while let Some(chunk) = timeout_at(idle_limit, chunks.next())
        .await
        .map_err(|_| Failure::Timeout)?
    {
        let chunk = chunk.map_err(|_| Failure::Invalid)?;
        if chunk.is_empty() {
            continue;
        }
        received = received
            .checked_add(chunk.len() as u64)
            .ok_or(Failure::Limit)?;
        if received > MAX_BYTES {
            return Err(Failure::Limit);
        }
        if received > declared {
            return Err(Failure::Invalid);
        }
        let mut remaining = chunk.as_ref();
        while !remaining.is_empty() {
            let take = remaining.len().min(CHUNK_BYTES - block.len());
            let (portion, rest) = remaining.split_at(take);
            block.extend_from_slice(portion);
            remaining = rest;
            if block.len() == CHUNK_BYTES {
                let complete = std::mem::replace(&mut block, Vec::with_capacity(CHUNK_BYTES));
                send.send(Part::Bytes(Bytes::from(complete)))
                    .await
                    .map_err(|_| Failure::Storage)?;
            }
        }
        idle_limit = Instant::now() + idle;
    }
    if received != declared {
        return Err(Failure::Invalid);
    }
    if !block.is_empty() {
        send.send(Part::Bytes(Bytes::from(block)))
            .await
            .map_err(|_| Failure::Storage)?;
    }
    send.send(Part::Complete)
        .await
        .map_err(|_| Failure::Storage)
}

async fn disconnected(connection: &ConnectionGrant) {
    if let Ok(mut changes) = connection.cancellation() {
        let _ = changes.wait_for(|change| *change).await;
    }
}

fn runtime_failure(error: Error) -> Failure {
    match error {
        Error::Unauthorized | Error::Closed => Failure::Unauthorized,
        Error::NotFound | Error::Conflict => Failure::Changed,
        Error::Busy => Failure::Busy,
        _ => Failure::Storage,
    }
}

fn persist_failure(failure: Failure) -> sodashitsu_persist::Error {
    let kind = match failure {
        Failure::Unauthorized | Failure::Changed => Kind::ConditionChanged,
        _ => Kind::Cancelled,
    };
    sodashitsu_persist::Error::new(kind, Stage::Commit)
}

fn worker_failure(error: sodashitsu_persist::Error) -> Failure {
    match error.kind {
        Kind::ConditionChanged => Failure::Changed,
        Kind::Cancelled | Kind::TimedOut => Failure::Timeout,
        Kind::InvalidLimit => Failure::Invalid,
        _ => Failure::Storage,
    }
}

#[cfg(test)]
mod test_control;
#[cfg(test)]
pub(in crate::runtime) use test_control::PauseAt;
