//! Bounded clipboard upload bound to one current connection and PTY run.
mod storage;

use super::{
    Error, agents,
    bridge::realm::{Actor, WeakActor},
    lifecycle::ConnectionGrant,
    panes::{BindingRun, BindingScope, Hub},
    storage::StateFiles,
};
use crate::auth::Secret;
use sodashitsu_persist::{
    Kind, TargetEffect,
    operation::{OperationPool, Outcome},
};
use sodashitsu_protocol::clipboard_image::{Format, ImageError};
use std::{
    sync::{
        Arc,
        atomic::{AtomicU8, Ordering},
    },
    time::{Duration, Instant},
};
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
enum Target {
    Local {
        connection: ConnectionGrant,
        run: Arc<BindingRun>,
    },
    Remote(RemoteTarget),
}

#[derive(Clone)]
pub(super) struct RemoteTarget {
    pub(super) connection: ConnectionGrant,
    pub(super) scope: Arc<BindingScope>,
    pub(super) actor: WeakActor,
    pub(super) deadline: Instant,
    publication: Arc<AtomicU8>,
}

impl Target {
    fn check(&self) -> Result<()> {
        match self {
            Self::Local { connection, run } => {
                connection.check().map_err(|_| Failure::Unauthorized)?;
                run.is_current().then_some(()).ok_or(Failure::Changed)
            }
            Self::Remote(target) => target.check(),
        }
    }

    async fn invalidated(&self) -> Failure {
        match self {
            Self::Local { connection, run } => tokio::select! { biased;
                _ = disconnected(connection) => Failure::Unauthorized,
                _ = run.ended() => Failure::Changed,
            },
            Self::Remote(target) => tokio::select! { biased;
                _ = disconnected(&target.connection) => Failure::Unauthorized,
                _ = target.actor.ended() => Failure::Unauthorized,
                _ = target.scope.run_ended() => Failure::Changed,
                _ = tokio::time::sleep_until(target.deadline.into()) => Failure::Timeout,
            },
        }
    }
}

impl RemoteTarget {
    const OPEN: u8 = 0;
    const CANCELLED: u8 = 1;
    const PUBLISHING: u8 = 2;

    pub(super) fn cancel(&self) {
        let _ = self.publication.compare_exchange(
            Self::OPEN,
            Self::CANCELLED,
            Ordering::AcqRel,
            Ordering::Acquire,
        );
    }

    fn publish_file(
        &self,
        rename: impl FnOnce() -> sodashitsu_persist::Result<()>,
    ) -> sodashitsu_persist::Result<()> {
        self.scope
            .publish_run(&self.connection, Some(&self.actor), || {
                if Instant::now() >= self.deadline {
                    return Err(agents::Failure::Cancelled);
                }
                self.publication
                    .compare_exchange(
                        Self::OPEN,
                        Self::PUBLISHING,
                        Ordering::AcqRel,
                        Ordering::Acquire,
                    )
                    .map_err(|_| agents::Failure::Changed)?;
                Ok(rename())
            })
            .map_err(|error| storage::target_error(agent_error(error)))?
    }

    fn check(&self) -> Result<()> {
        if self.publication.load(Ordering::Acquire) == Self::CANCELLED {
            return Err(Failure::Changed);
        }
        if Instant::now() >= self.deadline {
            return Err(Failure::Timeout);
        }
        self.scope
            .publish_run(&self.connection, Some(&self.actor), || Ok(()))
            .map_err(agent_error)
    }
}

async fn disconnected(connection: &ConnectionGrant) {
    if let Ok(mut disconnected) = connection.cancellation() {
        let _ = disconnected.wait_for(|value| *value).await;
    }
}

fn agent_error(error: agents::Failure) -> Failure {
    match error {
        agents::Failure::Unauthorized => Failure::Unauthorized,
        agents::Failure::NotFound | agents::Failure::Changed => Failure::Changed,
        agents::Failure::Busy => Failure::Busy,
        agents::Failure::Cancelled => Failure::Timeout,
        _ => Failure::Storage,
    }
}

pub(super) struct Upload {
    target: Target,
    permit: OwnedSemaphorePermit,
}
impl Upload {
    pub(super) fn check(&self) -> Result<()> {
        self.target.check()
    }

    pub(super) fn remote_target(&self) -> Option<RemoteTarget> {
        match &self.target {
            Target::Remote(remote) => Some(remote.clone()),
            Target::Local { .. } => None,
        }
    }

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
    remote_lifetime: std::sync::Mutex<Option<Duration>>,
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
            remote_lifetime: std::sync::Mutex::new(None),
            #[cfg(test)]
            first_body_bytes: std::sync::Mutex::new(None),
        })
    }

    #[cfg(test)]
    pub(in crate::runtime) fn set_remote_lifetime_for_test(&self, lifetime: Duration) {
        *self.remote_lifetime.lock().unwrap() = Some(lifetime);
    }

    #[cfg(test)]
    pub(super) fn remote_lifetime_for_test(&self, fallback: Duration) -> Duration {
        self.remote_lifetime
            .lock()
            .unwrap()
            .take()
            .unwrap_or(fallback)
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
        let target = Target::Local {
            connection,
            run: Arc::new(owner),
        };
        target.check()?;
        Ok(Upload { target, permit })
    }

    pub(super) async fn admit_remote(
        &self,
        secret: Secret,
        connection: ConnectionGrant,
        actor: &Actor,
        context: &Arc<agents::Context>,
        begin: sodashitsu_protocol::clipboard_image::remote::Begin,
        deadline: Instant,
    ) -> Result<Upload> {
        let owner = actor.downgrade();
        if !owner.owns_terminal_session(&secret) || !owner.current() {
            return Err(Failure::Unauthorized);
        }
        connection
            .check_session(&secret)
            .map_err(|_| Failure::Unauthorized)?;
        let location = sodashitsu_agent_observation::Request::new(
            begin.workspace_id,
            begin.pane_id,
            begin.run_id,
        )
        .map_err(|_| Failure::Invalid)?;
        let caller = context.caller(secret).map_err(agent_error)?;
        let bound = context.bind(caller, location).map_err(agent_error)?;
        let permit = self
            .serial
            .clone()
            .try_acquire_owned()
            .map_err(|_| Failure::Busy)?;
        let scope = tokio::time::timeout(
            LOOKUP_TIME,
            self.panes.conversation_scope(bound, Some(actor)),
        )
        .await
        .map_err(|_| Failure::Timeout)?
        .map_err(agent_error)?;
        let target = Target::Remote(RemoteTarget {
            connection,
            actor: owner,
            scope: Arc::new(scope),
            deadline,
            publication: Arc::default(),
        });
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
