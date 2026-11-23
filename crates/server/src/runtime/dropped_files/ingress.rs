use super::storage::{self, CHUNK_BYTES, Part};
use crate::{
    auth::Secret,
    runtime::{
        Error,
        lifecycle::ConnectionGrant,
        panes::{BindingRun, Hub},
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
use std::{sync::Arc, time::Duration};
use tokio::{
    sync::{Semaphore, mpsc, watch},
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

#[derive(Clone)]
struct Owner {
    connection: ConnectionGrant,
    run: BindingRun,
}

impl Owner {
    fn publish<T>(&self, effect: impl FnOnce() -> T) -> Result<T> {
        self.connection
            .publish(|| self.run.while_current(effect))
            .map_err(runtime_failure)?
            .ok_or(Failure::Changed)
    }

    async fn invalidated(&self) -> Failure {
        tokio::select! { biased;
            _ = disconnected(&self.connection) => Failure::Unauthorized,
            _ = self.run.ended() => Failure::Changed,
        }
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
        let owner = Owner { connection, run };
        owner.publish(|| ())?;

        #[cfg(test)]
        let (receive_time, idle_time, pause) = {
            let mut settings = self.settings.lock().unwrap();
            let (receive, idle) = settings.deadlines.unwrap_or((RECEIVE_TIME, IDLE_TIME));
            (receive, idle, settings.pause.take())
        };
        #[cfg(not(test))]
        let (receive_time, idle_time) = (RECEIVE_TIME, IDLE_TIME);
        let (send, receive) = mpsc::channel(QUEUE_CHUNKS);
        let files = self.files.clone();
        let worker_owner = owner.clone();
        let operation = self
            .worker
            .start(STORAGE_TIME, move |context| {
                let _permit = permit;
                #[cfg(test)]
                let gate = test_control::WorkerPause::new(pause);
                let result = storage::save(context, &files, name, length, receive, |apply| {
                    #[cfg(test)]
                    gate.accepting();
                    worker_owner.publish(apply).map_err(persist_failure)?
                });
                #[cfg(test)]
                if result.is_ok() {
                    gate.published();
                }
                result
            })
            .map_err(|_| Failure::Busy)?;
        if let Some(deadline) = deadline {
            deadline.allow_admitted_upload(STORAGE_TIME + CLEANUP_TIME + RESPONSE_TIME);
        }
        let control = operation.cancellation();
        let saving = operation.wait();
        tokio::pin!(saving);
        let invalidated = async {
            tokio::select! { biased;
                failure = owner.invalidated() => failure,
                () = self.stop_signal() => Failure::Unauthorized,
            }
        };
        tokio::pin!(invalidated);
        let read = timeout(receive_time, read_body(body, length, send, idle_time));
        let mut body_failure = None;
        let outcome = tokio::select! { biased;
            failure = &mut invalidated => {
                body_failure = Some(failure);
                control.cancel();
                saving.await
            },
            ready = &mut saving => ready,
            read = read => {
                body_failure = read.unwrap_or(Err(Failure::Timeout)).err();
                if body_failure.is_some() {
                    control.cancel();
                    saving.await
                } else {
                    tokio::select! { biased;
                        failure = &mut invalidated => {
                            body_failure = Some(failure);
                            control.cancel();
                            saving.await
                        },
                        ready = &mut saving => ready,
                    }
                }
            }
        };
        let path = match outcome {
            Outcome::Finished(result) => {
                let report = control.settled().await;
                match (
                    result,
                    report.effect,
                    report.cleanup_incomplete,
                    body_failure,
                ) {
                    (Ok(path), TargetEffect::Replaced, false, None) => Ok(path),
                    (_, TargetEffect::None, false, Some(failure)) => Err(failure),
                    (Err(error), TargetEffect::None, false, None) => Err(worker_failure(error)),
                    _ => Err(Failure::Unknown),
                }
            }
            Outcome::TimedOut(_) | Outcome::Cancelled(_) => {
                match timeout(CLEANUP_TIME, control.settled()).await {
                    Ok(report)
                        if report.effect == TargetEffect::None && !report.cleanup_incomplete =>
                    {
                        Err(body_failure.unwrap_or(Failure::Timeout))
                    }
                    _ => Err(Failure::Unknown),
                }
            }
            Outcome::CommitInProgress(_) => Err(Failure::Unknown),
        };
        owner.publish(|| ())?;
        Ok(Saved {
            owner: owner.clone(),
            path: path?,
        })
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
