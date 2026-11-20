//! Own one authenticated resume from selected record through real PTY settlement.
use super::{
    Broker, OperatorLaunch,
    launch::{LAUNCH_TIME, preparation_failure, prepare_io},
};
use crate::runtime::{
    agents::{self, Failure},
    bridge::realm::{Actor, WeakActor},
    lifecycle::{ConnectionGrant, RunSendGate},
    panes::BindingScope,
};
use sodashitsu_agent_usage::{ResumeRecord, Sources};
use sodashitsu_machines::control::Role;
use sodashitsu_persist::Kind;
use sodashitsu_protocol::agent_history::ResumeRequest;
use sodashitsu_tasks::{
    InitialLaunch,
    operator::{Activation, LaunchFailure, Location},
};
use std::{
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    time::Instant,
};
use tokio::sync::{OwnedSemaphorePermit, oneshot};
use uuid::Uuid;

#[derive(Clone, Copy, Debug)]
pub(in crate::runtime) enum ResumeError {
    Request(Failure),
    StartFailed,
}

impl From<Failure> for ResumeError {
    fn from(error: Failure) -> Self {
        Self::Request(error)
    }
}

type Result<T> = std::result::Result<T, ResumeError>;
type Preparation<T> = std::result::Result<T, LaunchFailure>;

pub(in crate::runtime) struct ResumeJob {
    broker: Arc<Broker>,
    request: ResumeRequest,
    scope: BindingScope,
    connection: ConnectionGrant,
    attachment: Option<WeakActor>,
    admission: Arc<RunSendGate>,
    path: PathBuf,
    sources: Arc<Sources>,
    record: Mutex<Option<ResumeRecord>>,
    initially_missing: AtomicBool,
    revoked: AtomicBool,
    committed: AtomicBool,
    reply: Mutex<Option<oneshot::Sender<Result<Location>>>>,
    deadline: Instant,
    slot: Arc<OwnedSemaphorePermit>,
}

pub(in crate::runtime) fn deadline() -> Instant {
    Instant::now() + LAUNCH_TIME
}

impl Broker {
    pub(in crate::runtime) async fn resume(
        self: &Arc<Self>,
        scope: BindingScope,
        connection: ConnectionGrant,
        actor: Option<&Actor>,
        admission: Arc<RunSendGate>,
        request: ResumeRequest,
        sources: Arc<Sources>,
        deadline: Instant,
    ) -> Result<Location> {
        if !connection.belongs_to(&self.clients) {
            return Err(Failure::Unauthorized.into());
        }
        let attachment = if let Some(actor) = actor {
            if actor.role() != Role::TerminalClient {
                return Err(Failure::Unauthorized.into());
            }
            let secret = actor.secret().ok_or(Failure::Unauthorized)?;
            connection.check_session(&secret).map_err(agents::runtime)?;
            Some(actor.downgrade())
        } else {
            if !connection.is_normal_for(&self.clients) {
                return Err(Failure::Unauthorized.into());
            }
            None
        };
        if admission.while_open(|| ()).is_none() || Instant::now() >= deadline {
            return Err(Failure::Cancelled.into());
        }
        connection.check().map_err(agents::runtime)?;
        scope.check_run()?;
        let (document, epoch) = self
            .source
            .workspace_version(request.workspace_id)
            .map_err(agents::runtime)?;
        if epoch != scope.workspace_epoch() {
            return Err(Failure::Changed.into());
        }
        scope.check_snapshot(&document)?;
        let workspace = document
            .snapshot()
            .workspaces
            .iter()
            .find(|workspace| workspace.id == request.workspace_id)
            .ok_or(Failure::NotFound)?;
        let pane = workspace
            .tabs
            .iter()
            .flat_map(|tab| &tab.panes)
            .find(|pane| pane.id == request.pane_id)
            .ok_or(Failure::NotFound)?;
        let (cwd, _) = pane.content.terminal().ok_or(Failure::Changed)?;
        let path = PathBuf::from(workspace.project_dir.as_deref().unwrap_or(cwd));

        let slot = self
            .launch_slots
            .clone()
            .try_acquire_owned()
            .map_err(|_| Failure::Busy)?;
        let (reply, receive) = oneshot::channel();
        let job = ResumeJob {
            broker: self.clone(),
            request,
            scope,
            connection,
            attachment,
            admission,
            path,
            sources,
            record: Mutex::new(None),
            initially_missing: AtomicBool::new(false),
            revoked: AtomicBool::new(false),
            committed: AtomicBool::new(false),
            reply: Mutex::new(Some(reply)),
            deadline,
            slot: Arc::new(slot),
        };
        self.panes
            .launch_operator_job(Arc::new(OperatorLaunch::Resume(job)));
        receive.await.map_err(|_| Failure::Internal)?
    }
}

impl ResumeJob {
    pub(super) fn workspace(&self) -> Uuid {
        self.request.workspace_id
    }

    pub(super) fn path(&self) -> &Path {
        &self.path
    }

    pub(super) fn deadline(&self) -> Instant {
        self.deadline
    }

    pub(super) fn active(&self) -> bool {
        self.reply.lock().is_ok_and(|reply| reply.is_some())
    }

    pub(super) fn check(&self) -> Preparation<()> {
        self.current(|| Ok(()))
    }

    pub(super) fn verify_record(&self) -> super::super::Result<()> {
        #[cfg(test)]
        self.broker.before_resume_spawn_for_test();
        let record = self
            .record
            .lock()
            .map_err(|_| super::super::Error::Internal)?
            .clone()
            .ok_or(super::super::Error::Internal)?;
        record
            .verify_current()
            .map_err(|_| super::super::Error::Conflict)
    }

    pub(super) fn commit(&self) -> Preparation<()> {
        self.current(|| {
            if self.committed.swap(true, Ordering::AcqRel) {
                return Err(Failure::Cancelled);
            }
            Ok(())
        })
    }

    fn current(&self, permission: impl FnOnce() -> agents::Result<()>) -> Preparation<()> {
        self.scope
            .publish_run(&self.connection, self.attachment.as_ref(), || {
                self.admission
                    .while_open(|| {
                        if Instant::now() >= self.deadline {
                            return Err(Failure::Cancelled);
                        }
                        permission()
                    })
                    .ok_or(Failure::Cancelled)?
            })
            .map_err(|error| match error {
                Failure::Unauthorized => {
                    self.revoked.store(true, Ordering::Release);
                    LaunchFailure::Cancelled
                }
                Failure::Cancelled => LaunchFailure::Cancelled,
                Failure::Changed | Failure::NotFound => LaunchFailure::ProjectChanged,
                Failure::Busy => LaunchFailure::Capacity,
                _ => LaunchFailure::Internal,
            })
    }

    pub(super) async fn prepare(
        &self,
        existing: Option<InitialLaunch>,
    ) -> Preparation<InitialLaunch> {
        self.check()?;
        let replacing = existing.is_some();
        let sources = self.sources.clone();
        let path = self.path.clone();
        let session = self.request.session_id.clone();
        let engine = self.request.engine;
        let search = self.broker.launch_path();
        let checked = prepare_io(
            &self.broker,
            self.deadline,
            &self.connection,
            Some(&self.admission),
            self.slot.clone(),
            move |context, cancel| {
                let Some(record) = sources.resume_record(context, engine, &session).map_err(
                    |error| match error.kind {
                        Kind::Cancelled | Kind::TimedOut => LaunchFailure::Cancelled,
                        Kind::ParentChanged | Kind::IdentityChanged | Kind::ConditionChanged => {
                            LaunchFailure::ProjectChanged
                        }
                        _ => LaunchFailure::Internal,
                    },
                )?
                else {
                    return Ok(None);
                };
                let launch = match existing {
                    Some(launch) => {
                        launch
                            .revalidate(&search, cancel)
                            .map_err(preparation_failure)?;
                        launch
                    }
                    None => InitialLaunch::resume(&path, engine, &session, &search, cancel)
                        .map_err(preparation_failure)?,
                };
                Ok(Some((record, launch)))
            },
        )
        .await??;
        self.check()?;
        let Some((record, launch)) = checked else {
            self.initially_missing.store(!replacing, Ordering::Release);
            return Err(LaunchFailure::ProjectChanged);
        };
        {
            let mut prepared = self.record.lock().map_err(|_| LaunchFailure::Internal)?;
            match prepared.as_ref() {
                Some(previous) if previous != &record => return Err(LaunchFailure::ProjectChanged),
                None => *prepared = Some(record),
                _ => {}
            }
        }
        #[cfg(test)]
        if replacing {
            self.broker.before_resume_commit_for_test().await;
        }
        Ok(launch)
    }

    pub(super) fn finish(&self, result: Activation) {
        let Some(reply) = self.reply.lock().ok().and_then(|mut reply| reply.take()) else {
            return;
        };
        let outcome = match result {
            Activation::Launched(location) => Ok(location),
            Activation::Failed(LaunchFailure::ProjectChanged)
                if self.initially_missing.load(Ordering::Acquire) =>
            {
                Err(Failure::NotFound.into())
            }
            Activation::Failed(LaunchFailure::ProjectChanged) => Err(Failure::Changed.into()),
            Activation::Failed(LaunchFailure::Cancelled)
                if self.revoked.load(Ordering::Acquire) =>
            {
                Err(Failure::Unauthorized.into())
            }
            Activation::Failed(LaunchFailure::Cancelled) => Err(Failure::Cancelled.into()),
            Activation::Failed(LaunchFailure::Capacity) => Err(Failure::Busy.into()),
            Activation::Failed(LaunchFailure::EngineUnavailable | LaunchFailure::SpawnFailed) => {
                Err(ResumeError::StartFailed)
            }
            _ => Err(Failure::Internal.into()),
        };
        let _ = reply.send(outcome);
    }
}

impl Drop for ResumeJob {
    fn drop(&mut self) {
        self.finish(Activation::Unknown);
    }
}

#[cfg(test)]
pub(super) struct CommitPause {
    entered: oneshot::Sender<()>,
    release: oneshot::Receiver<()>,
}

#[cfg(test)]
impl Broker {
    pub(in crate::runtime) fn pause_resume_commit_for_test(
        &self,
    ) -> (oneshot::Receiver<()>, oneshot::Sender<()>) {
        Self::pause_resume_at(&self.resume_commit_pause)
    }

    pub(in crate::runtime) fn pause_resume_spawn_for_test(
        &self,
    ) -> (oneshot::Receiver<()>, oneshot::Sender<()>) {
        Self::pause_resume_at(&self.resume_spawn_pause)
    }

    fn pause_resume_at(
        stage: &Mutex<Option<CommitPause>>,
    ) -> (oneshot::Receiver<()>, oneshot::Sender<()>) {
        let (entered, observed) = oneshot::channel();
        let (proceed, release) = oneshot::channel();
        assert!(
            stage
                .lock()
                .unwrap()
                .replace(CommitPause { entered, release })
                .is_none()
        );
        (observed, proceed)
    }

    fn before_resume_spawn_for_test(&self) {
        let pause = self.resume_spawn_pause.lock().unwrap().take();
        if let Some(pause) = pause {
            let _ = pause.entered.send(());
            let _ = pause.release.blocking_recv();
        }
    }

    async fn before_resume_commit_for_test(&self) {
        let pause = self.resume_commit_pause.lock().unwrap().take();
        if let Some(pause) = pause {
            let _ = pause.entered.send(());
            let _ = pause.release.await;
        }
    }
}
