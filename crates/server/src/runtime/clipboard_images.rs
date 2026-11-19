//! Bounded clipboard upload bound to a current local login, screen and PTY run.
mod storage;

use super::{
    Error,
    lifecycle::ConnectionGrant,
    panes::{BindingRun, Hub},
    storage::StateFiles,
};
use crate::auth::Secret;
use sodashitsu_persist::{
    Kind, TargetEffect,
    operation::{OperationPool, Outcome},
};
use sodashitsu_protocol::clipboard_image::{Format, ImageError};
use std::{sync::Arc, time::Duration};
use tokio::sync::{OwnedSemaphorePermit, Semaphore};
use uuid::Uuid;

const SAVE_TIME: Duration = Duration::from_secs(5);
const LOOKUP_TIME: Duration = Duration::from_secs(2);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Failure {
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
struct Target {
    connection: ConnectionGrant,
    run: Arc<BindingRun>,
}

impl Target {
    fn check(&self) -> Result<()> {
        self.connection.check().map_err(|_| Failure::Unauthorized)?;
        if !self.run.is_current() {
            return Err(Failure::Changed);
        }
        Ok(())
    }

    async fn invalidated(&self) -> Failure {
        let Ok(mut disconnected) = self.connection.cancellation() else {
            return Failure::Unauthorized;
        };
        tokio::select! { biased;
            _ = disconnected.wait_for(|value| *value) => Failure::Unauthorized,
            _ = self.run.ended() => Failure::Changed,
        }
    }
}

pub(super) struct Upload {
    target: Target,
    permit: OwnedSemaphorePermit,
}
impl Upload {
    pub(super) async fn invalidated(&self) -> Failure {
        self.target.invalidated().await
    }
}

pub(super) struct Broker {
    files: Arc<StateFiles>,
    panes: Arc<Hub>,
    serial: Arc<Semaphore>,
    pool: OperationPool,
    #[cfg(test)]
    commit_gate: std::sync::Mutex<Option<CommitGate>>,
    #[cfg(test)]
    first_body_bytes: std::sync::Mutex<Option<tokio::sync::oneshot::Sender<()>>>,
}
#[cfg(test)]
struct CommitGate {
    entered: tokio::sync::oneshot::Sender<()>,
    release: std::sync::mpsc::Receiver<()>,
}
impl Broker {
    pub(super) fn new(files: Arc<StateFiles>, panes: Arc<Hub>) -> Arc<Self> {
        Arc::new(Self {
            files,
            panes,
            serial: Arc::new(Semaphore::new(1)),
            pool: OperationPool::new(),
            #[cfg(test)]
            commit_gate: std::sync::Mutex::new(None),
            #[cfg(test)]
            first_body_bytes: std::sync::Mutex::new(None),
        })
    }

    #[cfg(test)]
    pub(in crate::runtime) fn available_for_test(&self) -> bool {
        self.serial.available_permits() == 1
    }

    #[cfg(test)]
    pub(in crate::runtime) fn observe_next_body_for_test(
        &self,
    ) -> tokio::sync::oneshot::Receiver<()> {
        let (send, receive) = tokio::sync::oneshot::channel();
        assert!(
            self.first_body_bytes
                .lock()
                .unwrap()
                .replace(send)
                .is_none()
        );
        receive
    }

    #[cfg(test)]
    pub(in crate::runtime) fn take_body_observer_for_test(
        &self,
    ) -> Option<tokio::sync::oneshot::Sender<()>> {
        self.first_body_bytes.lock().unwrap().take()
    }

    #[cfg(test)]
    pub(in crate::runtime) fn pause_next_commit_for_test(
        &self,
    ) -> (
        tokio::sync::oneshot::Receiver<()>,
        std::sync::mpsc::Sender<()>,
    ) {
        let (entered, observed) = tokio::sync::oneshot::channel();
        let (resume, release) = std::sync::mpsc::channel();
        assert!(
            self.commit_gate
                .lock()
                .unwrap()
                .replace(CommitGate { entered, release })
                .is_none()
        );
        (observed, resume)
    }

    pub(super) async fn prune_on_start(&self) {
        let files = self.files.clone();
        let Ok(permit) = self.serial.clone().try_acquire_owned() else {
            return;
        };
        let result = self.files.pool.start(SAVE_TIME, move |context| {
            let _permit = permit;
            storage::startup(context, &files)
        });
        if let Ok(operation) = result {
            let completion = operation.cancellation();
            let _ = operation.wait().await;
            completion.settled().await;
        }
    }

    pub(super) async fn drain(&self) -> super::Result<()> {
        let _permit = self
            .serial
            .acquire()
            .await
            .map_err(|_| Error::ShutdownIncomplete)?;
        self.serial.close();
        Ok(())
    }

    pub(super) async fn admit(
        &self,
        secret: Secret,
        connection: ConnectionGrant,
        pane: Uuid,
        run: Uuid,
    ) -> Result<Upload> {
        connection
            .check_session(&secret)
            .map_err(|_| Failure::Unauthorized)?;
        let permit = self
            .serial
            .clone()
            .try_acquire_owned()
            .map_err(|_| Failure::Busy)?;
        let owner = tokio::time::timeout(
            LOOKUP_TIME,
            self.panes
                .clipboard_run(secret, pane, run, connection.clone()),
        )
        .await
        .map_err(|_| Failure::Timeout)?
        .map_err(|error| match error {
            Error::Unauthorized => Failure::Unauthorized,
            Error::NotFound | Error::Conflict => Failure::Changed,
            Error::Busy => Failure::Busy,
            _ => Failure::Storage,
        })?;
        let target = Target {
            connection,
            run: Arc::new(owner),
        };
        target.check()?;
        Ok(Upload { target, permit })
    }

    pub(super) async fn save(
        &self,
        upload: Upload,
        format: Format,
        bytes: Vec<u8>,
    ) -> Result<String> {
        format.verify(&bytes).map_err(|error| match error {
            ImageError::Limit => Failure::Limit,
            _ => Failure::Invalid,
        })?;
        upload.target.check()?;
        let Upload { target, permit } = upload;
        let files = self.files.clone();
        let worker_target = target.clone();
        #[cfg(test)]
        let gate = self.commit_gate.lock().unwrap().take();
        let operation = self
            .pool
            .start(SAVE_TIME, move |context| {
                let _permit = permit;
                storage::write(
                    context,
                    &files,
                    &worker_target,
                    format,
                    &bytes,
                    #[cfg(test)]
                    gate,
                )
            })
            .map_err(|error| {
                if error.kind == Kind::PoolFull {
                    Failure::Busy
                } else {
                    Failure::Storage
                }
            })?;
        let control = operation.cancellation();
        let wait = operation.wait();
        tokio::pin!(wait);
        let outcome = tokio::select! { biased;
            _ = target.invalidated() => { control.cancel(); wait.await },
            result = &mut wait => result,
        };
        let result = match outcome {
            Outcome::Finished(result) => result,
            Outcome::CommitInProgress(pending) => pending.wait().await,
            Outcome::Cancelled(_) | Outcome::TimedOut(_) => Err(sodashitsu_persist::Error::new(
                Kind::TimedOut,
                sodashitsu_persist::Stage::Operation,
            )),
        };
        let report = control.settled().await;
        target.check()?;
        if report.effect == TargetEffect::Unknown
            || report.cleanup_incomplete
            || report.effect == TargetEffect::Replaced && result.is_err()
        {
            return Err(Failure::Unknown);
        }
        match result {
            Ok(path) if report.effect == TargetEffect::Replaced => Ok(path),
            Err(error) if error.kind == Kind::ConditionChanged => Err(Failure::Changed),
            Err(error) if matches!(error.kind, Kind::Cancelled | Kind::TimedOut) => {
                Err(Failure::Timeout)
            }
            _ => Err(Failure::Storage),
        }
    }
}
