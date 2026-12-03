//! Operator launch requests owned by this runtime's current authenticated actors.
pub(in crate::runtime) mod graph;
mod launch;
pub(in crate::runtime) use launch::LaunchJob;
pub(in crate::runtime) mod desktop;
mod machine;
pub(super) mod project_read;
mod records;

use super::{
    agents,
    caller::CallerGrant,
    files,
    lifecycle::{Clients, ConnectionGrant, Status},
    panes::{BindingScope, Hub, Source},
};
use records::{Actor, Change, Records};
use sha2::{Digest, Sha256};
use sodashitsu_extension_host::controller::runtime::Clock;
use sodashitsu_persist::{
    Kind,
    operation::{OperationPool, Outcome},
};
use sodashitsu_tasks::{
    Id,
    operator::{Claim, Create, Reply, Request},
};
use sodashitsu_workspace_files::{self as project, ProjectInstance};
use std::{
    ffi::OsString,
    path::PathBuf,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};
use tokio::sync::{Semaphore, watch};
use uuid::Uuid;

pub(in crate::runtime) enum OperatorLaunch {
    Local(LaunchJob),
    Machine(machine::Job),
    Resume(resume::ResumeJob),
    Desktop(desktop::LaunchJob),
    Graph(graph::GraphJob),
}

pub(in crate::runtime) mod resume;

impl OperatorLaunch {
    pub(in crate::runtime) fn workspace(&self) -> Option<Uuid> {
        match self {
            Self::Local(job) => Some(job.workspace()),
            Self::Machine(_) | Self::Desktop(_) => None,
            Self::Resume(job) => Some(job.workspace()),
            Self::Graph(job) => Some(job.request.workspace_id),
        }
    }

    pub(in crate::runtime) fn path(&self) -> &std::path::Path {
        match self {
            Self::Local(job) => job.path(),
            Self::Machine(job) => job.path(),
            Self::Resume(job) => job.path(),
            Self::Desktop(job) => job.path(),
            Self::Graph(job) => std::path::Path::new(&job.target.cwd),
        }
    }

    pub(in crate::runtime) fn deadline(&self) -> Instant {
        match self {
            Self::Local(job) => job.deadline(),
            Self::Machine(job) => job.deadline(),
            Self::Resume(job) => job.deadline(),
            Self::Desktop(job) => job.deadline(),
            Self::Graph(job) => job.deadline(),
        }
    }

    pub(in crate::runtime) fn check(
        &self,
    ) -> std::result::Result<(), sodashitsu_tasks::operator::LaunchFailure> {
        match self {
            Self::Local(job) => job.check(),
            Self::Machine(job) => job.check(),
            Self::Resume(job) => job.check(),
            Self::Desktop(job) => job.check(),
            Self::Graph(job) => job.check(),
        }
    }

    pub(in crate::runtime) fn commit(
        &self,
    ) -> std::result::Result<(), sodashitsu_tasks::operator::LaunchFailure> {
        match self {
            Self::Local(job) => job.commit(),
            Self::Machine(job) => job.check(),
            Self::Resume(job) => job.commit(),
            Self::Desktop(job) => job.check(),
            Self::Graph(job) => job.commit(),
        }
    }

    pub(in crate::runtime) fn verify_before_spawn(&self) -> super::Result<()> {
        if let Self::Resume(job) = self {
            job.verify_record()?;
        }
        Ok(())
    }

    pub(in crate::runtime) fn active(&self) -> bool {
        match self {
            Self::Local(job) => job.active(),
            Self::Machine(job) => job.active(),
            Self::Resume(job) => job.active(),
            Self::Desktop(job) => job.active(),
            Self::Graph(job) => job.active(),
        }
    }

    pub(in crate::runtime) async fn prepare(
        &self,
        existing: Option<sodashitsu_tasks::InitialLaunch>,
    ) -> std::result::Result<
        sodashitsu_tasks::InitialLaunch,
        sodashitsu_tasks::operator::LaunchFailure,
    > {
        match self {
            Self::Local(job) => job.prepare(existing).await,
            Self::Machine(job) => job.prepare(existing).await,
            Self::Resume(job) => job.prepare(existing).await,
            Self::Desktop(job) => job.prepare(existing).await,
            Self::Graph(_) => Err(sodashitsu_tasks::operator::LaunchFailure::Internal),
        }
    }

    pub(in crate::runtime) fn finish(&self, result: sodashitsu_tasks::operator::Activation) {
        match self {
            Self::Local(job) => job.finish(result),
            Self::Machine(job) => job.finish(result),
            Self::Resume(job) => job.finish(result),
            Self::Desktop(job) => job.finish(result),
            Self::Graph(job) => job.finish(
                sodashitsu_protocol::graph_pane::Phase::Unknown,
                None,
                Some(sodashitsu_protocol::graph_pane::Reason::OutcomeUnknown),
            ),
        }
    }
}

const CAPACITY: u32 = 2;
const PROMPT_CAPACITY: u32 = 32;
const TIME: Duration = Duration::from_secs(4);

pub(super) fn deadline() -> Instant {
    Instant::now() + TIME
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Failure {
    Invalid,
    Unauthorized,
    NotFound,
    Changed,
    Busy,
    Cancelled,
    Unavailable,
    Internal,
}

type Result<T> = std::result::Result<T, Failure>;

struct Origin {
    caller: CallerGrant,
    input: Create,
    scope: BindingScope,
    epoch: u64,
    path: PathBuf,
    project: ProjectInstance,
}

impl Origin {
    fn current(&self, document: &sodashitsu_domain::SessionDocument) -> Result<()> {
        if !self.caller.owner_current() {
            return Err(Failure::Changed);
        }
        self.scope.check_snapshot(document).map_err(agent_failure)?;
        self.scope.check_live_run().map_err(agent_failure)
    }
}

pub(super) struct Broker {
    panes: Arc<Hub>,
    source: Source,
    files: Arc<files::Broker>,
    clients: Arc<Clients>,
    clock: Arc<dyn Clock>,
    records: Mutex<Records>,
    graph_records: Mutex<graph::Ledger>,
    machine_ledger: Mutex<sodashitsu_tasks::machine_launch::Ledger>,
    slots: Arc<Semaphore>,
    pool: OperationPool,
    launch_slots: Arc<Semaphore>,
    launch_pool: OperationPool,
    prompt_slots: Arc<Semaphore>,
    prompt_io_slots: Arc<Semaphore>,
    prompt_stop: watch::Sender<bool>,
    project_reads: Mutex<std::collections::HashMap<Uuid, Arc<project_read::Scope>>>,
    project_read_slots: Arc<Semaphore>,
    search_path: OsString,
    operator_cli: Option<PathBuf>,
    #[cfg(test)]
    test_launch_path: Mutex<Option<OsString>>,
    #[cfg(test)]
    test_operator_cli: Mutex<Option<PathBuf>>,
    #[cfg(test)]
    test_project: Mutex<Option<Arc<ProjectGate>>>,
    #[cfg(test)]
    project_pane_publication: Mutex<Option<ProjectPanePause>>,
    #[cfg(test)]
    resume_commit_pause: Mutex<Option<resume::CommitPause>>,
    #[cfg(test)]
    resume_spawn_pause: Mutex<Option<resume::CommitPause>>,
}

#[cfg(test)]
struct ProjectPanePause {
    after_write: bool,
    entered: tokio::sync::oneshot::Sender<()>,
    release: tokio::sync::oneshot::Receiver<()>,
}

impl Broker {
    #[cfg(test)]
    pub(in crate::runtime) fn pause_next_project_pane_publication(
        &self,
        after_write: bool,
    ) -> (
        tokio::sync::oneshot::Receiver<()>,
        tokio::sync::oneshot::Sender<()>,
    ) {
        let (entered, observed) = tokio::sync::oneshot::channel();
        let (resume, release) = tokio::sync::oneshot::channel();
        let previous = self
            .project_pane_publication
            .lock()
            .unwrap()
            .replace(ProjectPanePause {
                after_write,
                entered,
                release,
            });
        assert!(previous.is_none());
        (observed, resume)
    }

    #[cfg(test)]
    pub(in crate::runtime) fn project_pane_pauses_after_write(&self) -> bool {
        self.project_pane_publication
            .lock()
            .unwrap()
            .as_ref()
            .is_some_and(|pause| pause.after_write)
    }

    #[cfg(test)]
    pub(in crate::runtime) async fn pause_project_pane_publication(&self, after_write: bool) {
        let pause = self
            .project_pane_publication
            .lock()
            .unwrap()
            .take_if(|pause| pause.after_write == after_write);
        if let Some(pause) = pause {
            let _ = pause.entered.send(());
            let _ = pause.release.await;
        }
    }

    #[cfg(test)]
    pub(in crate::runtime) fn set_launch_path_for_test(&self, path: OsString) {
        *self.test_launch_path.lock().unwrap() = Some(path);
    }

    #[cfg(test)]
    pub(in crate::runtime) async fn wait_for_launch_slots_for_test(&self) {
        let _all = self.launch_slots.acquire_many(CAPACITY).await.unwrap();
    }

    #[cfg(test)]
    pub(in crate::runtime) fn set_operator_cli_for_test(&self, path: PathBuf) {
        *self.test_operator_cli.lock().unwrap() = Some(path);
    }

    fn operator_cli(&self) -> Option<PathBuf> {
        #[cfg(test)]
        if let Some(path) = self.test_operator_cli.lock().unwrap().clone() {
            return Some(path);
        }
        self.operator_cli.clone()
    }

    pub(super) fn new(
        panes: Arc<Hub>,
        files: Arc<files::Broker>,
        clients: Arc<Clients>,
        clock: Arc<dyn Clock>,
        operator_cli: Option<PathBuf>,
    ) -> Self {
        let source = panes.source();
        Self {
            panes,
            source,
            files,
            clients,
            clock,
            records: Mutex::default(),
            graph_records: Mutex::default(),
            machine_ledger: Mutex::default(),
            slots: Arc::new(Semaphore::new(CAPACITY as usize)),
            pool: OperationPool::new(),
            launch_slots: Arc::new(Semaphore::new(CAPACITY as usize)),
            launch_pool: OperationPool::new(),
            prompt_slots: Arc::new(Semaphore::new(PROMPT_CAPACITY as usize)),
            prompt_io_slots: Arc::new(Semaphore::new(CAPACITY as usize)),
            prompt_stop: watch::channel(false).0,
            project_reads: Mutex::default(),
            project_read_slots: Arc::new(Semaphore::new(project_read::ACTIVE_READS)),
            search_path: std::env::var_os("PATH").unwrap_or_default(),
            operator_cli,
            #[cfg(test)]
            test_launch_path: Mutex::new(None),
            #[cfg(test)]
            test_operator_cli: Mutex::new(None),
            #[cfg(test)]
            test_project: Mutex::new(None),
            #[cfg(test)]
            project_pane_publication: Mutex::new(None),
            #[cfg(test)]
            resume_commit_pause: Mutex::new(None),
            #[cfg(test)]
            resume_spawn_pause: Mutex::new(None),
        }
    }

    pub(super) async fn drain(&self) -> super::Result<()> {
        self.prompt_stop.send_replace(true);
        let _all = self
            .slots
            .acquire_many(CAPACITY)
            .await
            .map_err(|_| super::Error::ShutdownIncomplete)?;
        self.slots.close();
        let _launches = self
            .launch_slots
            .acquire_many(CAPACITY)
            .await
            .map_err(|_| super::Error::ShutdownIncomplete)?;
        self.launch_slots.close();
        let _prompts = self
            .prompt_slots
            .acquire_many(PROMPT_CAPACITY)
            .await
            .map_err(|_| super::Error::ShutdownIncomplete)?;
        self.prompt_slots.close();
        self.prompt_io_slots.close();
        self.drain_project_reads().await?;
        self.records
            .lock()
            .map_err(|_| super::Error::Internal)?
            .clear();
        Ok(())
    }

    pub(super) async fn handle(
        &self,
        caller: CallerGrant,
        connection: Option<Uuid>,
        request: Request,
        deadline: Instant,
    ) -> Result<Reply> {
        self.check(&caller, deadline)?;
        match request {
            Request::Create(input) => self.create(caller, input, deadline).await,
            Request::List { workspace } => self.list(&caller, workspace, deadline),
            Request::Launch { .. } => Err(Failure::Invalid),
            change => {
                let connection = caller
                    .connection(connection.ok_or(Failure::Unauthorized)?)
                    .map_err(runtime_failure)?;
                let (id, change) = match change {
                    Request::Claim { request } => {
                        let mut bytes = [0; 32];
                        getrandom::fill(&mut bytes).map_err(|_| Failure::Internal)?;
                        (
                            request,
                            Change::Claim {
                                secret: Claim::new(bytes),
                                digest: digest(&bytes),
                            },
                        )
                    }
                    Request::Reject { request } => (request, Change::Reject),
                    Request::Finish {
                        request,
                        claim,
                        result,
                    } => (
                        request,
                        Change::Finish {
                            result,
                            digest: digest(claim.bytes()),
                        },
                    ),
                    _ => return Err(Failure::Internal),
                };
                self.change(&caller, &connection, id, change, deadline)
                    .await
            }
        }
    }

    fn check(&self, caller: &CallerGrant, deadline: Instant) -> Result<()> {
        if !caller.belongs_to(&self.clients) || caller.session().is_bridge() {
            return Err(Failure::Unauthorized);
        }
        if Instant::now() >= deadline {
            return Err(Failure::Cancelled);
        }
        caller.check().map_err(runtime_failure)
    }

    async fn create(&self, caller: CallerGrant, input: Create, deadline: Instant) -> Result<Reply> {
        let target = input.target;
        let workspace = target.workspace.as_uuid();
        let context = self.panes.agent_context();
        let request = sodashitsu_agent_observation::Request::new(
            workspace,
            target.pane.as_uuid(),
            target.run.as_uuid(),
        )
        .map_err(|_| Failure::Invalid)?;
        let target = context
            .bind(caller.clone(), request)
            .map_err(agent_failure)?;
        let scope = tokio::time::timeout_at(deadline.into(), self.panes.binding_scope(target))
            .await
            .map_err(|_| Failure::Cancelled)?
            .map_err(agent_failure)?;
        let binding = self
            .files
            .inspection_binding(
                &caller,
                project::Id::parse(&workspace.to_string()).map_err(|_| Failure::Invalid)?,
            )
            .map_err(file_failure)?;
        let epoch = binding.epoch();
        if scope.workspace_epoch() != epoch {
            return Err(Failure::Changed);
        }
        let path = PathBuf::from(binding.project());
        let instance = self.project(path.clone(), None, deadline).await?;
        let id = sodashitsu_domain::new_id().map_err(|_| Failure::Internal)?;
        let id = Id::parse(&id.to_string()).map_err(|_| Failure::Internal)?;
        self.source
            .with_workspace_epochs(&[(workspace, epoch)], |document| {
                let mut records = self.records.lock().map_err(|_| Failure::Internal)?;
                self.check(&caller, deadline)?;
                let origin = Arc::new(Origin {
                    caller,
                    input,
                    scope,
                    epoch,
                    path,
                    project: instance,
                });
                origin.current(document)?;
                records
                    .create(self.clock.monotonic_ms(), id, origin)
                    .map(Reply::Single)
            })
            .map_err(runtime_failure)?
    }

    fn list(&self, caller: &CallerGrant, workspace: Id, deadline: Instant) -> Result<Reply> {
        let (_, epoch) = self
            .source
            .workspace_version(workspace.as_uuid())
            .map_err(runtime_failure)?;
        self.source
            .with_workspace_epochs(&[(workspace.as_uuid(), epoch)], |document| {
                let mut records = self.records.lock().map_err(|_| Failure::Internal)?;
                self.check(caller, deadline)?;
                Ok(Reply::Listed(records.list(
                    self.clock.monotonic_ms(),
                    workspace,
                    |origin| origin.epoch == epoch && origin.current(document).is_ok(),
                )))
            })
            .map_err(runtime_failure)?
    }

    async fn change(
        &self,
        caller: &CallerGrant,
        connection: &ConnectionGrant,
        id: Id,
        change: Change,
        deadline: Instant,
    ) -> Result<Reply> {
        let origin = self
            .records
            .lock()
            .map_err(|_| Failure::Internal)?
            .origin(id, self.clock.monotonic_ms())?;
        let workspace = origin.input.target.workspace.as_uuid();
        self.source
            .with_workspace_epochs(&[(workspace, origin.epoch)], |document| {
                origin.current(document)
            })
            .map_err(runtime_failure)??;
        let project = self
            .project(origin.path.clone(), Some(connection), deadline)
            .await?;
        if project != origin.project {
            return Err(Failure::Changed);
        }
        self.source
            .with_workspace_epochs(&[(workspace, origin.epoch)], |document| {
                let mut records = self.records.lock().map_err(|_| Failure::Internal)?;
                self.check(caller, deadline)?;
                caller
                    .check_connection(connection)
                    .map_err(runtime_failure)?;
                origin.current(document)?;
                let actor = Actor {
                    owner: caller.owner(),
                    connection: connection.id(),
                };
                records.apply(self.clock.monotonic_ms(), id, &origin, actor, change)
            })
            .map_err(runtime_failure)?
    }

    async fn project(
        &self,
        path: PathBuf,
        connection: Option<&ConnectionGrant>,
        deadline: Instant,
    ) -> Result<ProjectInstance> {
        let mut shutdown = self.clients.subscribe();
        if *shutdown.borrow() != Status::Running {
            return Err(Failure::Cancelled);
        }
        let mut disconnected = connection
            .map(ConnectionGrant::cancellation)
            .transpose()
            .map_err(runtime_failure)?;
        let remaining = deadline.saturating_duration_since(Instant::now());
        if remaining.is_zero() {
            return Err(Failure::Cancelled);
        }
        let permit = self
            .slots
            .clone()
            .try_acquire_owned()
            .map_err(|_| Failure::Busy)?;
        #[cfg(test)]
        let gate = self.test_project.lock().unwrap().take();
        let op = self
            .pool
            .start(remaining, move |context| {
                let _permit = permit;
                #[cfg(test)]
                if let Some(gate) = gate {
                    gate.entered.notify_one();
                    let interrupted = context.wait(Duration::from_secs(30));
                    gate.exited.notify_one();
                    interrupted?;
                }
                Ok(project::project_instance(context, &path))
            })
            .map_err(|error| match error.kind {
                Kind::PoolFull => Failure::Busy,
                _ => Failure::Internal,
            })?;
        let cancellation = op.cancellation();
        let wait = op.wait();
        tokio::pin!(wait);
        let output = tokio::select! { biased;
            _ = shutdown.changed() => {
                cancellation.cancel();
                return Err(Failure::Cancelled);
            }
            _ = disconnected_screen(&mut disconnected) => {
                cancellation.cancel();
                return Err(Failure::Unauthorized);
            }
            output = &mut wait => output,
        };
        match output {
            Outcome::Finished(Ok(result)) => {
                result.map_err(|error| file_failure(files::core_error(error)))
            }
            Outcome::Cancelled(_) | Outcome::TimedOut(_) => Err(Failure::Cancelled),
            _ => Err(Failure::Internal),
        }
    }
}

async fn disconnected_screen(connection: &mut Option<watch::Receiver<bool>>) {
    if let Some(connection) = connection {
        let _ = connection.wait_for(|cancelled| *cancelled).await;
    } else {
        std::future::pending().await
    }
}

#[cfg(test)]
#[derive(Default)]
pub(super) struct ProjectGate {
    pub(super) entered: tokio::sync::Notify,
    pub(super) exited: tokio::sync::Notify,
}

#[cfg(test)]
impl Broker {
    pub(super) fn gate_project(&self) -> Arc<ProjectGate> {
        let gate = Arc::new(ProjectGate::default());
        *self.test_project.lock().unwrap() = Some(gate.clone());
        gate
    }

    pub(super) async fn wait_for_project_capacity(&self) {
        let _all = self.slots.acquire_many(CAPACITY).await.unwrap();
    }
}

fn digest(claim: &[u8; 32]) -> [u8; 32] {
    Sha256::digest(claim).into()
}

fn runtime_failure(error: super::Error) -> Failure {
    match error {
        super::Error::Unauthorized => Failure::Unauthorized,
        super::Error::Conflict => Failure::Changed,
        super::Error::NotFound => Failure::NotFound,
        _ => Failure::Internal,
    }
}

fn agent_failure(error: agents::Failure) -> Failure {
    match error {
        agents::Failure::Unauthorized => Failure::Unauthorized,
        agents::Failure::NotFound => Failure::NotFound,
        agents::Failure::Invalid => Failure::Invalid,
        agents::Failure::Changed => Failure::Changed,
        agents::Failure::Busy => Failure::Busy,
        agents::Failure::Cancelled => Failure::Cancelled,
        agents::Failure::Internal => Failure::Internal,
    }
}

fn file_failure(error: files::Failure) -> Failure {
    match error {
        files::Failure::Unauthorized => Failure::Unauthorized,
        files::Failure::NotFound => Failure::NotFound,
        files::Failure::Stale | files::Failure::Changed => Failure::Changed,
        files::Failure::Invalid => Failure::Invalid,
        files::Failure::Busy => Failure::Busy,
        files::Failure::Timeout | files::Failure::Cancelled => Failure::Cancelled,
        files::Failure::Unsupported | files::Failure::Io => Failure::Unavailable,
        files::Failure::Internal => Failure::Internal,
    }
}

#[cfg(test)]
mod tests;
