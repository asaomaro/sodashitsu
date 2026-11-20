use super::Records;
use super::{Broker, Error, Id, Result, RunContext, Status, business, limits, prepare, targets};
#[cfg(target_os = "linux")]
use crate::runtime::{caller::CallerGrant, lifecycle::ConnectionGrant};
use serde_json::Value;
use sodashitsu_extension_host::{controller::ports::BusinessError, request::Request};
use sodashitsu_persist::Kind as PersistKind;
#[cfg(target_os = "linux")]
use sodashitsu_persist::file::ParentDir;
use sodashitsu_persist::operation::{Context, Operation, OperationPool, Outcome};
use sodashitsu_tasks::extension_operator::{
    CANCEL_METHOD, Create, Failure, REQUEST_METHOD, RequestRef, STATUS_METHOD, State, Summary,
};
#[cfg(target_os = "linux")]
use sodashitsu_tasks::extension_operator::{PAGE_SIZE, PROMPT_METHOD, PROMPT_STATUS_METHOD, page};
use sodashitsu_tasks::machine_operator::Instruction as Snapshot;
use sodashitsu_workspace_files::{self as workspace, FilePath, ProjectInstance};
use std::{
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};
#[cfg(target_os = "linux")]
use std::{sync::mpsc, time::Instant};
use tokio::sync::{Semaphore, oneshot};

#[cfg(target_os = "linux")]
mod machine;
#[cfg(target_os = "linux")]
pub(super) use machine::project_exec::Jobs as ExecJobs;
#[cfg(target_os = "linux")]
mod prompt;

const TTL_MS: u64 = 10 * 60 * 1000;
const IO_TIME: Duration = Duration::from_millis(limits::IO_TIMEOUT_MS);
const PROJECT_IO_SLOTS: u32 = 2;
#[cfg(target_os = "linux")]
const FINAL_PROJECT_WAIT: Duration = Duration::from_millis(50);

#[cfg(target_os = "linux")]
enum ProjectVerification<V> {
    BeforeAndInRecord(
        Box<dyn FnOnce(&Context, &ParentDir<'_>) -> Result<()> + Send>,
        V,
    ),
    InRecord(V),
}

#[cfg(target_os = "linux")]
#[derive(Clone, Copy)]
enum ProjectName {
    Current,
    Changed,
    Unavailable,
    Rejected(Error),
}

pub(super) struct ProjectIo {
    pool: OperationPool,
    slots: Arc<Semaphore>,
    #[cfg(target_os = "linux")]
    skill_publications: Semaphore,
    closing: AtomicBool,
}

impl ProjectIo {
    pub(super) fn new() -> Self {
        Self {
            pool: OperationPool::new(),
            slots: Arc::new(Semaphore::new(PROJECT_IO_SLOTS as usize)),
            #[cfg(target_os = "linux")]
            skill_publications: Semaphore::new(PROJECT_IO_SLOTS as usize),
            closing: AtomicBool::new(false),
        }
    }

    pub(super) async fn drain(&self) {
        self.closing.store(true, Ordering::Release);
        if let Ok(_all) = self.slots.acquire_many(PROJECT_IO_SLOTS).await {
            self.slots.close();
        }
    }
}

pub(super) fn handles(method: &str) -> bool {
    #[cfg(target_os = "linux")]
    if matches!(method, PROMPT_METHOD | PROMPT_STATUS_METHOD) {
        return true;
    }
    matches!(method, REQUEST_METHOD | STATUS_METHOD | CANCEL_METHOD)
}

pub(super) struct Record {
    pub(super) target: targets::Target,
    summary: Summary,
    expires: u64,
    project: Option<ProjectInstance>,
    prepared: Option<Snapshot>,
    #[cfg(target_os = "linux")]
    claimed: Option<machine::Accepted>,
    #[cfg(target_os = "linux")]
    activation: Option<sodashitsu_tasks::operator::Activation>,
    #[cfg(target_os = "linux")]
    prompts: prompt::PromptHistory,
    #[cfg(target_os = "linux")]
    edits: std::collections::VecDeque<machine::project_edit::Document>,
    #[cfg(target_os = "linux")]
    executions: Vec<machine::project_exec::Entry>,
    #[cfg(target_os = "linux")]
    skill_catalogue: Option<machine::project_skill::Entry>,
}

#[derive(Clone)]
struct ProjectCheck {
    id: Id,
    target: targets::Target,
    project: ProjectInstance,
}

#[cfg(all(test, target_os = "linux"))]
pub(super) struct ClaimProbe {
    id: Id,
    attempts: Arc<std::sync::atomic::AtomicUsize>,
    response: std::sync::Mutex<Option<PausedClaimResponse>>,
}

#[cfg(all(test, target_os = "linux"))]
struct PausedClaimResponse {
    committed: oneshot::Sender<(State, bool)>,
    release: oneshot::Receiver<()>,
}

#[cfg(all(test, target_os = "linux"))]
pub(super) struct ResultProbe {
    id: Id,
    attempts: Arc<std::sync::atomic::AtomicUsize>,
    response: std::sync::Mutex<Option<PausedResultResponse>>,
}

#[cfg(all(test, target_os = "linux"))]
struct PausedResultResponse {
    committed: oneshot::Sender<sodashitsu_tasks::operator::Activation>,
    release: oneshot::Receiver<()>,
}

impl ProjectCheck {
    fn matches(&self, record: &Record) -> bool {
        record.target.same(&self.target) && record.project.as_ref() == Some(&self.project)
    }
}

struct Instruction {
    project: ProjectInstance,
    body: Snapshot,
}

fn activation_state(state: State) -> bool {
    matches!(
        state,
        State::Launched | State::LaunchFailed(_) | State::Unknown
    )
}

enum Admission {
    Ready(Id, Option<oneshot::Receiver<()>>),
    Reattest(Id),
}

impl ProjectCheck {
    fn invalidate(&self, records: &mut Records) -> Option<Snapshot> {
        let record = records.operators.get_mut(&self.id)?;
        if self.matches(record)
            && (matches!(
                record.summary.state,
                State::Pending | State::Claimed | State::Rejected
            ) || activation_state(record.summary.state))
        {
            record.invalidate_project()
        } else {
            None
        }
    }
}

impl Record {
    fn invalidate_project(&mut self) -> Option<Snapshot> {
        if matches!(self.summary.state, State::Pending | State::Claimed) {
            self.summary.state = State::Failed(Failure::Changed);
        }
        #[cfg(target_os = "linux")]
        {
            self.claimed = None;
            self.activation = None;
            self.prompts = prompt::PromptHistory::default();
            self.edits.clear();
            self.executions.clear();
            self.skill_catalogue = None;
        }
        self.project = None;
        self.prepared.take()
    }
}

#[cfg(all(test, target_os = "linux"))]
impl Record {
    pub(super) fn body_for_test(&self) -> Option<&str> {
        self.prepared.as_ref().map(Snapshot::as_str)
    }

    pub(super) fn prompt_for_test(&self) -> Option<String> {
        self.prompts.body().map(str::to_owned)
    }

    pub(super) fn set_id_for_test(&mut self, id: Id) {
        self.summary.request_id = id;
    }
}

pub(super) struct Job {
    id: Id,
    target: targets::Target,
    input: Create,
    done: oneshot::Sender<()>,
}

impl Job {
    pub(super) async fn run(self, broker: Arc<Broker>) {
        if let Err(error) = self.prepare(&broker).await {
            let failure = match error {
                Error::NotFound | Error::Unauthorized => Failure::Changed,
                _ => Failure::Unavailable,
            };
            broker.fail_operator_preparation(self.id, failure);
            if error == Error::Internal {
                broker.clients.fault();
            }
        }
        let _ = self.done.send(());
    }

    async fn prepare(&self, broker: &Broker) -> Result<()> {
        broker.with_target(&self.target, |records| {
            let record = records.operators.get(&self.id).ok_or(Error::NotFound)?;
            if record.summary.state != State::Preparing || record.expires <= broker.now() {
                return Err(Error::NotFound);
            }
            Ok(())
        })?;
        let root = PathBuf::from(&self.target.binding.project);
        let input = self.input.clone();
        let mut result = Some(
            broker
                .operator_io(move |ctx| read_instruction(ctx, &root, input.task_file()))
                .await,
        );
        broker.with_target(&self.target, |records| {
            let record = records.operators.get_mut(&self.id).ok_or(Error::NotFound)?;
            if record.summary.state != State::Preparing || record.expires <= broker.now() {
                return Err(Error::NotFound);
            }
            match result.take().ok_or(Error::Internal)? {
                Ok(instruction) => {
                    record.project = Some(instruction.project);
                    record.prepared = Some(instruction.body);
                    record.summary.state = State::Pending;
                }
                Err(failure) => record.summary.state = State::Failed(failure),
            }
            Ok(())
        })
    }
}

impl Broker {
    #[cfg(all(test, target_os = "linux"))]
    pub(in crate::runtime) fn pause_machine_claim_response(
        &self,
        id: Id,
    ) -> (
        Arc<std::sync::atomic::AtomicUsize>,
        oneshot::Receiver<(State, bool)>,
        oneshot::Sender<()>,
    ) {
        let attempts = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let (committed, observed) = oneshot::channel();
        let (resume, release) = oneshot::channel();
        let probe = Arc::new(ClaimProbe {
            id,
            attempts: attempts.clone(),
            response: std::sync::Mutex::new(Some(PausedClaimResponse { committed, release })),
        });
        assert!(
            self.operator_claim_probe
                .lock()
                .unwrap()
                .replace(probe)
                .is_none()
        );
        (attempts, observed, resume)
    }

    #[cfg(all(test, target_os = "linux"))]
    pub(in crate::runtime) fn pause_machine_result_response(
        &self,
        id: Id,
    ) -> (
        Arc<std::sync::atomic::AtomicUsize>,
        oneshot::Receiver<sodashitsu_tasks::operator::Activation>,
        oneshot::Sender<()>,
    ) {
        let attempts = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let (committed, observed) = oneshot::channel();
        let (resume, release) = oneshot::channel();
        let probe = Arc::new(ResultProbe {
            id,
            attempts: attempts.clone(),
            response: std::sync::Mutex::new(Some(PausedResultResponse { committed, release })),
        });
        assert!(
            self.operator_result_probe
                .lock()
                .unwrap()
                .replace(probe)
                .is_none()
        );
        (attempts, observed, resume)
    }

    #[cfg(all(test, target_os = "linux"))]
    pub(in crate::runtime) fn pause_next_operator_observation(
        &self,
    ) -> (oneshot::Receiver<()>, std::sync::mpsc::Sender<()>) {
        let (entered, observed) = oneshot::channel();
        let (release, resume) = std::sync::mpsc::channel();
        *self.operator_observed_pause.lock().unwrap() = Some(super::tests::OperatorPause {
            entered,
            release: resume,
        });
        (observed, release)
    }

    #[cfg(all(test, target_os = "linux"))]
    fn pause_operator_observation(&self) {
        let pause = self.operator_observed_pause.lock().unwrap().take();
        if let Some(pause) = pause {
            pause.wait();
        }
    }

    #[cfg(all(test, target_os = "linux"))]
    fn pause_operator_commit(&self) {
        let pause = self.operator_commit_pause.lock().unwrap().take();
        if let Some(pause) = pause {
            pause.wait();
        }
    }

    #[cfg(all(test, target_os = "linux"))]
    fn pause_operator_final_io(&self) {
        let pause = self.operator_final_io_pause.lock().unwrap().take();
        if let Some(pause) = pause {
            pause.wait();
        }
    }

    fn fail_operator_preparation(&self, id: Id, failure: Failure) {
        if let Ok(mut records) = self.records.lock() {
            if let Some(record) = records.operators.get_mut(&id)
                && record.summary.state == State::Preparing
            {
                record.summary.state = State::Failed(failure);
            }
        } else {
            self.clients.fault();
        }
    }

    pub(super) async fn handle_operator(
        self: &Arc<Self>,
        context: &RunContext,
        request: &Request,
    ) -> std::result::Result<Value, BusinessError> {
        if !cfg!(target_os = "linux") {
            return Err(business(Error::Unsupported));
        }
        let params = request.params().cloned().unwrap_or(Value::Null);
        #[cfg(target_os = "linux")]
        if matches!(request.method(), PROMPT_METHOD | PROMPT_STATUS_METHOD) {
            return self
                .handle_operator_prompt(context, request.method(), params)
                .await;
        }
        let result = match request.method() {
            REQUEST_METHOD => {
                let input =
                    Create::from_value(params).map_err(|_| business(Error::InvalidInput))?;
                self.prepare_operator(context, input).await
            }
            STATUS_METHOD | CANCEL_METHOD => {
                let id = RequestRef::from_value(params)
                    .map_err(|_| business(Error::InvalidInput))?
                    .request_id;
                self.operator_status(context, id, request.method() == CANCEL_METHOD)
                    .await
            }
            _ => return Err(business(Error::Unsupported)),
        };
        result.map(|result| result.to_value()).map_err(|error| {
            if error == Error::Unavailable {
                BusinessError::new("task_unavailable", "操作元への依頼の状態を確認できません")
            } else {
                business(error)
            }
        })
    }

    async fn prepare_operator(
        self: &Arc<Self>,
        context: &RunContext,
        input: Create,
    ) -> Result<Summary> {
        let target = self.select(context, input.target())?;
        let id = Id::parse(
            &sodashitsu_domain::new_id()
                .map_err(|_| Error::Internal)?
                .to_string(),
        )
        .map_err(|_| Error::Internal)?;
        let workspace_id =
            Id::parse(&target.binding.workspace.to_string()).map_err(|_| Error::Internal)?;
        let mut can_reattest = true;
        let (id, wait) = loop {
            let admission = self.with_target(&target, |records| {
                let now = self.now();
                let mut conflicting = false;
                let mut pending = None;
                for (id, record) in &records.operators {
                    if !record.target.same(&target) || record.expires <= now {
                        continue;
                    }
                    if record.summary.origin == input {
                        return Ok(Admission::Ready(*id, None));
                    }
                    if record.summary.origin.task_file() == input.task_file()
                        || record.summary.state == State::Preparing
                    {
                        conflicting = true;
                    } else if record.summary.state == State::Pending {
                        pending = Some(*id);
                    }
                }
                if conflicting {
                    return Err(Error::Conflict);
                }
                if let Some(pending) = pending {
                    return if can_reattest {
                        Ok(Admission::Reattest(pending))
                    } else {
                        Err(Error::Conflict)
                    };
                }
                if !records.can_retain(target.run()) {
                    return Err(Error::Busy);
                }
                if records.operators.contains_key(&id) {
                    return Err(Error::Internal);
                }
                let permit = self.send.try_reserve().map_err(|_| Error::Busy)?;
                let summary = Summary {
                    request_id: id,
                    workspace_id,
                    origin: input.clone(),
                    extension: context.id.clone(),
                    state: State::Preparing,
                };
                let (done, wait) = oneshot::channel();
                records.operators.insert(
                    id,
                    Record {
                        target: target.clone(),
                        summary,
                        expires: now.checked_add(TTL_MS).ok_or(Error::Internal)?,
                        project: None,
                        prepared: None,
                        #[cfg(target_os = "linux")]
                        claimed: None,
                        #[cfg(target_os = "linux")]
                        activation: None,
                        #[cfg(target_os = "linux")]
                        prompts: prompt::PromptHistory::default(),
                        #[cfg(target_os = "linux")]
                        edits: Default::default(),
                        #[cfg(target_os = "linux")]
                        executions: Vec::new(),
                        #[cfg(target_os = "linux")]
                        skill_catalogue: None,
                    },
                );
                permit.send(prepare::QueueJob::Operator(Job {
                    id,
                    target: target.clone(),
                    input: input.clone(),
                    done,
                }));
                Ok(Admission::Ready(id, Some(wait)))
            })?;
            match admission {
                Admission::Ready(id, wait) => break (id, wait),
                Admission::Reattest(pending) => {
                    // Check only the admitted blocker, with the target and records unlocked.
                    match self.operator_status(context, pending, false).await {
                        Ok(summary) if summary.state.is_open() => return Err(Error::Conflict),
                        Ok(_) | Err(Error::NotFound) => can_reattest = false,
                        Err(error) => return Err(error),
                    }
                }
            }
        };
        if let Some(wait) = wait {
            let _ = tokio::time::timeout(IO_TIME, wait).await;
        }
        self.operator_status(context, id, false).await
    }

    async fn operator_status(
        self: &Arc<Self>,
        context: &RunContext,
        id: Id,
        cancel: bool,
    ) -> Result<Summary> {
        let target = {
            let records = self.records.lock().map_err(|_| Error::Internal)?;
            let record = records.operators.get(&id).ok_or(Error::NotFound)?;
            if record.target.run() != context.authority.run_id().as_str()
                || record.expires <= self.now()
            {
                return Err(Error::NotFound);
            }
            record.target.clone()
        };
        let (initial, project, retired) = self.with_target(&target, |records| {
            let record = records.operators.get_mut(&id).ok_or(Error::NotFound)?;
            if !record.target.same(&target) || record.expires <= self.now() {
                return Err(Error::NotFound);
            }
            #[cfg(target_os = "linux")]
            record.retire_actor();
            let retired = if cancel && record.summary.state.is_open() {
                record.summary.state = State::Cancelled;
                record.prepared.take()
            } else {
                None
            };
            let activation = activation_state(record.summary.state);
            let project =
                if matches!(record.summary.state, State::Pending | State::Claimed) || activation {
                    if record.summary.state == State::Pending && record.prepared.is_none() {
                        return Err(Error::Internal);
                    }
                    Some(record.project.clone().ok_or(if activation {
                        Error::NotFound
                    } else {
                        Error::Internal
                    })?)
                } else {
                    None
                };
            Ok((record.summary.clone(), project, retired))
        })?;
        drop(retired);
        let Some(project) = project else {
            return Ok(initial);
        };
        let root = PathBuf::from(&target.binding.project);
        let check = ProjectCheck {
            id,
            target: target.clone(),
            project,
        };
        let observed = self.operator_project(root, vec![check.clone()]).await?;
        self.with_target(&target, |records| {
            let record = records.operators.get_mut(&id).ok_or(Error::NotFound)?;
            if !record.target.same(&target) || record.expires <= self.now() {
                return Err(Error::NotFound);
            }
            #[cfg(target_os = "linux")]
            record.retire_actor();
            if activation_state(record.summary.state)
                && (!check.matches(record) || observed.as_ref() != Some(&check.project))
            {
                return Err(Error::NotFound);
            }
            Ok(record.summary.clone())
        })
    }

    #[cfg(target_os = "linux")]
    pub(in crate::runtime) async fn list_operator_requests(
        self: &Arc<Self>,
        caller: &CallerGrant,
        workspace_id: Id,
        after: Option<Id>,
    ) -> Result<Value> {
        let (rows, more) = self
            .operator_rows(workspace_id, after, || self.check_operator_caller(caller))
            .await?;
        page(&rows, more).map_err(|_| Error::Internal)
    }

    #[cfg(target_os = "linux")]
    async fn operator_rows(
        self: &Arc<Self>,
        workspace_id: Id,
        after: Option<Id>,
        authorize: impl Fn() -> Result<()>,
    ) -> Result<(Vec<Summary>, bool)> {
        authorize()?;
        let (document, revision) = self.source.current_with_revision()?;
        let root = document
            .snapshot()
            .workspaces
            .iter()
            .find(|workspace| workspace.id == workspace_id.as_uuid())
            .and_then(|workspace| workspace.project_dir.as_ref())
            .ok_or(Error::NotFound)?;
        #[cfg(test)]
        {
            let gate = self.operator_list_snapshot.lock().unwrap().take();
            if let Some(gate) = gate {
                gate.entered.fetch_add(1, Ordering::Release);
                gate.release
                    .subscribe()
                    .wait_for(|ready| *ready)
                    .await
                    .unwrap();
            }
        }
        // Match retained identities to the same Source revision as the path.
        let candidates = self.source.with_version(&document, revision, || {
            let records = self.records.lock().map_err(|_| Error::Internal)?;
            Ok::<_, Error>(
                records
                    .operators
                    .iter()
                    .filter(|(_, record)| {
                        record.target.binding.workspace == workspace_id.as_uuid()
                            && record.target.binding.project == *root
                    })
                    .filter_map(|(id, record)| {
                        Some(ProjectCheck {
                            id: *id,
                            target: record.target.clone(),
                            project: record.project.clone()?,
                        })
                    })
                    .collect::<Vec<_>>(),
            )
        })??;
        let project = self
            .operator_project(PathBuf::from(root), candidates.clone())
            .await?;
        let mut rows = Vec::with_capacity(PAGE_SIZE);
        let mut more = false;
        for candidate in candidates {
            let summary = self.with_target(&candidate.target, |records| {
                authorize()?;
                let record = records
                    .operators
                    .get(&candidate.id)
                    .ok_or(Error::NotFound)?;
                if record.expires <= self.now()
                    || !matches!(record.summary.state, State::Pending | State::Rejected)
                    || !candidate.matches(record)
                {
                    return Err(Error::NotFound);
                }
                let summary = (project.as_ref() == Some(&candidate.project)
                    && after.is_none_or(|after| candidate.id > after))
                .then(|| record.summary.clone());
                Ok(summary)
            });
            match summary {
                Ok(Some(summary)) if rows.len() < PAGE_SIZE => rows.push(summary),
                Ok(Some(_)) => more = true,
                Ok(None) | Err(Error::NotFound | Error::Unauthorized) => {}
                Err(error) => return Err(error),
            }
        }
        authorize()?;
        self.source.with_version(&document, revision, || ())?;
        if project.is_none() {
            return Err(Error::Conflict);
        }
        Ok((rows, more))
    }

    #[cfg(target_os = "linux")]
    pub(in crate::runtime) async fn reject_operator_request(
        self: &Arc<Self>,
        caller: &CallerGrant,
        grant: &ConnectionGrant,
        id: Id,
    ) -> Result<Summary> {
        self.check_operator_caller(caller)?;
        if !grant.is_normal_for(&self.clients) {
            return Err(Error::Unauthorized);
        }
        caller.check_connection(grant)?;
        let target = {
            let records = self.records.lock().map_err(|_| Error::Internal)?;
            let record = records.operators.get(&id).ok_or(Error::NotFound)?;
            if record.expires <= self.now() {
                return Err(Error::NotFound);
            }
            record.target.clone()
        };
        let check = self.with_target(&target, |records| {
            caller.check_connection(grant)?;
            let record = records.operators.get(&id).ok_or(Error::NotFound)?;
            if !record.target.same(&target) || record.expires <= self.now() {
                return Err(Error::NotFound);
            }
            Ok(ProjectCheck {
                id,
                target: target.clone(),
                project: record.project.clone().ok_or(Error::Conflict)?,
            })
        })?;
        let observed = self
            .operator_project(PathBuf::from(&target.binding.project), vec![check.clone()])
            .await?;
        let (summary, retired) = self.with_target(&target, |records| {
            caller.check_connection(grant)?;
            let record = records.operators.get_mut(&id).ok_or(Error::NotFound)?;
            if record.expires <= self.now() || !record.target.same(&target) {
                return Err(Error::NotFound);
            }
            if !check.matches(record) || observed.as_ref() != Some(&check.project) {
                return Err(Error::Conflict);
            }
            match record.summary.state {
                State::Pending => {
                    record.summary.state = State::Rejected;
                    Ok((record.summary.clone(), record.prepared.take()))
                }
                State::Rejected => Ok((record.summary.clone(), None)),
                _ => Err(Error::Conflict),
            }
        })?;
        drop(retired);
        Ok(summary)
    }

    #[cfg(target_os = "linux")]
    fn check_operator_caller(&self, caller: &CallerGrant) -> Result<()> {
        if !caller.belongs_to(&self.clients) || caller.session().is_bridge() {
            return Err(Error::Unauthorized);
        }
        caller.check()
    }

    async fn operator_project(
        self: &Arc<Self>,
        root: PathBuf,
        candidates: Vec<ProjectCheck>,
    ) -> Result<Option<ProjectInstance>> {
        let broker = self.clone();
        self.operator_io(move |context| {
            let observation = if candidates.is_empty() {
                workspace::project_instance(context, &root).map_err(file_failure)
            } else {
                current_project(context, &root)
            };
            #[cfg(all(test, target_os = "linux"))]
            broker.pause_operator_observation();
            // The blocking worker owns this observation even when a waiter
            // times out, goes away, or cannot revalidate its Source snapshot.
            broker.resolve_operator_project(&candidates, observation)
        })
        .await
        .map_err(|_| Error::Unavailable)?
    }

    #[cfg(target_os = "linux")]
    async fn in_current_operator_project<T: Send + 'static>(
        self: &Arc<Self>,
        check: ProjectCheck,
        stale: Error,
        time: Duration,
        verify: ProjectVerification<
            impl FnOnce(&Context, &ParentDir<'_>) -> Result<()> + Send + 'static,
        >,
        apply: impl FnOnce(&Broker, &ProjectCheck, &mut Records, &Path) -> Result<T> + Send + 'static,
    ) -> Result<T> {
        let root = PathBuf::from(&check.target.binding.project);
        let broker = self.clone();
        let (timed_out, mut timeout) = oneshot::channel();
        let operation = self.operator_io_for(time, move |context| {
            #[cfg(test)]
            broker.pause_operator_observation();
            let invalidated = AtomicBool::new(false);
            let pinned = workspace::open_project(context, &root)
                .map(|directory| directory.observe_invalidation(&invalidated));
            let observation = pinned
                .as_ref()
                .map_err(Clone::clone)
                .and_then(|directory| workspace::pinned_project_instance(context, directory));
            let candidates = std::slice::from_ref(&check);
            let observed = broker.resolve_operator_project(
                candidates,
                observation.map_err(|error| {
                    if invalidated.load(Ordering::Relaxed) {
                        Failure::Changed
                    } else {
                        current_project_failure(error)
                    }
                }),
            )?;
            let pinned = match (observed, pinned) {
                (Ok(Some(instance)), Ok(pinned)) if instance == check.project => pinned,
                (Err(error), _) => return Ok(Err(error)),
                _ => return Ok(Err(stale)),
            };
            #[cfg(test)]
            broker.pause_operator_commit();

            let (verified_outside, verify_inside) = match verify {
                ProjectVerification::BeforeAndInRecord(before, verify) => {
                    (before(context, &pinned), verify)
                }
                ProjectVerification::InRecord(verify) => (Ok(()), verify),
            };

            // The IO worker keeps the pin and admission slot until both
            // threads finish. The guard can release shared state even when
            // the physical lookup is still blocked in the kernel.
            let deadline = context.deadline();
            let (start, started) = mpsc::sync_channel(1);
            let (send, name) = mpsc::sync_channel(1);
            std::thread::scope(|scope| {
                let broker = &*broker;
                let check = &check;
                let canonical_root = pinned.path();
                let guard = std::thread::Builder::new()
                    .spawn_scoped(scope, move || {
                        let mut retired = None;
                        let mut retired_change = false;
                        let mut expired = false;
                        let result = broker.with_target(&check.target, |records| {
                            let cutoff = (Instant::now() + FINAL_PROJECT_WAIT).min(deadline);
                            if Instant::now() >= cutoff || start.try_send(cutoff).is_err() {
                                return Err(Error::Unavailable);
                            }
                            let name =
                                name.recv_timeout(cutoff.saturating_duration_since(Instant::now()));
                            match name {
                                Ok(ProjectName::Changed) if Instant::now() < cutoff => {
                                    retired = check.invalidate(records);
                                    retired_change = true;
                                    Err(stale)
                                }
                                Ok(ProjectName::Current) if Instant::now() < cutoff => {
                                    apply(broker, check, records, canonical_root)
                                }
                                Ok(ProjectName::Rejected(error)) if Instant::now() < cutoff => {
                                    Err(error)
                                }
                                _ => {
                                    expired = Instant::now() >= cutoff;
                                    Err(Error::Unavailable)
                                }
                            }
                        });
                        drop(retired);
                        if expired {
                            let _ = timed_out.send(());
                        }
                        (result, retired_change)
                    })
                    .map_err(|_| Failure::Unavailable)?;

                let mut changed = false;
                if let Ok(cutoff) =
                    started.recv_timeout(deadline.saturating_duration_since(Instant::now()))
                    && Instant::now() < cutoff
                {
                    // Attest the configured project name after any additional
                    // metadata lookups so those lookups cannot outdate its proof.
                    let verified = verified_outside.and_then(|()| verify_inside(context, &pinned));
                    let name = pinned.verify_logical_name(context, &check.project.handle);
                    #[cfg(test)]
                    broker.pause_operator_final_io();
                    let proof = match name {
                        _ if invalidated.load(Ordering::Relaxed) => {
                            changed = true;
                            ProjectName::Changed
                        }
                        Err(error)
                            if matches!(
                                error.kind,
                                PersistKind::ParentChanged
                                    | PersistKind::WrongOwner
                                    | PersistKind::Permissions
                            ) =>
                        {
                            changed = true;
                            ProjectName::Changed
                        }
                        Ok(()) if context.ensure_live().is_ok() => match verified {
                            Ok(()) => ProjectName::Current,
                            Err(error) => ProjectName::Rejected(error),
                        },
                        _ => ProjectName::Unavailable,
                    };
                    let _ = send.try_send(proof);
                }
                drop(send);
                let (result, retired_change) = guard.join().map_err(|_| Failure::Unavailable)?;
                if changed && !retired_change {
                    broker
                        .retire_observed_projects(candidates, None)
                        .map_err(|_| Failure::Unavailable)?;
                }
                Ok(result)
            })
        });
        tokio::pin!(operation);
        tokio::select! {
            result = &mut operation => result.map_err(|_| Error::Unavailable)?,
            Ok(()) = &mut timeout => Err(Error::Unavailable),
        }
    }

    fn resolve_operator_project(
        &self,
        candidates: &[ProjectCheck],
        observation: std::result::Result<ProjectInstance, Failure>,
    ) -> std::result::Result<Result<Option<ProjectInstance>>, Failure> {
        let observed = match observation {
            Ok(project) => Some(project),
            Err(Failure::InvalidFile | Failure::Changed) => None,
            Err(failure @ (Failure::Timeout | Failure::Unavailable)) => return Err(failure),
        };
        Ok(self
            .retire_observed_projects(candidates, observed.as_ref())
            .map(|()| observed))
    }

    fn retire_observed_projects(
        &self,
        candidates: &[ProjectCheck],
        observed: Option<&ProjectInstance>,
    ) -> Result<()> {
        let mut changed = candidates
            .iter()
            .filter(|candidate| observed != Some(&candidate.project))
            .peekable();
        if changed.peek().is_none() {
            return Ok(());
        }
        let retired = {
            let mut records = self.records.lock().map_err(|_| Error::Internal)?;
            changed
                .filter_map(|candidate| candidate.invalidate(&mut records))
                .collect::<Vec<_>>()
        };
        drop(retired);
        Ok(())
    }

    pub(super) async fn operator_io<T: Send + 'static>(
        &self,
        work: impl FnOnce(&Context) -> std::result::Result<T, Failure> + Send + 'static,
    ) -> std::result::Result<T, Failure> {
        self.operator_io_for(IO_TIME, work).await
    }

    async fn operator_io_for<T: Send + 'static>(
        &self,
        time: Duration,
        work: impl FnOnce(&Context) -> std::result::Result<T, Failure> + Send + 'static,
    ) -> std::result::Result<T, Failure> {
        let operation = self.start_operator_io(time, move |context| Ok(work(context)))?;
        match operation.wait().await {
            Outcome::Finished(value) => value.map_err(|error| match error.kind {
                PersistKind::Cancelled | PersistKind::TimedOut => Failure::Timeout,
                _ => Failure::Unavailable,
            })?,
            Outcome::CommitInProgress(_) => Err(Failure::Unavailable),
            // The worker owns the admission slot and state lease through actual I/O.
            Outcome::Cancelled(_) | Outcome::TimedOut(_) => Err(Failure::Timeout),
        }
    }
    fn start_operator_io<T: Send + 'static>(
        &self,
        time: Duration,
        work: impl FnOnce(&Context) -> sodashitsu_persist::Result<T> + Send + 'static,
    ) -> std::result::Result<Operation<T>, Failure> {
        if time.is_zero() {
            return Err(Failure::Timeout);
        }
        let io = &self.operator_io;
        let slot = io
            .slots
            .clone()
            .try_acquire_owned()
            .map_err(|_| Failure::Unavailable)?;
        if io.closing.load(Ordering::Acquire) || self.clients.status() != Status::Running {
            return Err(Failure::Unavailable);
        }
        let files = self.files.clone();
        io.pool
            .start(time, move |ctx| {
                let _slot = slot;
                let _lease = files;
                work(ctx)
            })
            .map_err(|_| Failure::Unavailable)
    }

    pub(super) fn retire_operators(&self, run: Option<&str>) {
        let retired = self.records.lock().map(|mut records| {
            records
                .operators
                .extract_if(.., |_, record| {
                    run.is_some_and(|run| record.target.run() == run)
                        || record.expires <= self.now()
                })
                .map(|(_, record)| record)
                .collect::<Vec<_>>()
        });
        if retired.is_err() {
            self.clients.fault();
        }
    }

    pub(super) fn sweep_operators(&self) -> Result<()> {
        self.retire_operators(None);
        let candidates = self
            .records
            .lock()
            .map_err(|_| Error::Internal)?
            .operators
            .iter()
            .map(|(id, record)| (*id, record.target.clone()))
            .collect::<Vec<_>>();
        for (id, target) in candidates {
            match self.with_target(&target, |records| {
                #[cfg(target_os = "linux")]
                if let Some(record) = records.operators.get_mut(&id) {
                    record.retire_actor();
                }
                #[cfg(not(target_os = "linux"))]
                let _ = records;
                Ok(())
            }) {
                Ok(()) | Err(Error::Busy) => {}
                Err(Error::Internal) => return Err(Error::Internal),
                Err(_) => {
                    let removed = self
                        .records
                        .lock()
                        .map_err(|_| Error::Internal)?
                        .operators
                        .remove(&id);
                    drop(removed);
                }
            }
        }
        Ok(())
    }
}

fn read_instruction(
    context: &Context,
    root: &Path,
    relative: &sodashitsu_tasks::RelativePath,
) -> std::result::Result<Instruction, Failure> {
    let path = FilePath::parse(relative.as_str()).map_err(file_failure)?;
    let project = workspace::project_instance(context, root).map_err(file_failure)?;
    let spec = workspace::project(context, root).map_err(file_failure)?;
    if spec.identity() != project.stat {
        return Err(Failure::Changed);
    }
    let read =
        workspace::read_bounded(context, &spec, &path, limits::FILE_BYTES).map_err(file_failure)?;
    let body = Snapshot::new(Box::from(read.text.as_str())).map_err(|_| Failure::InvalidFile)?;
    if workspace::project_instance(context, root).map_err(file_failure)? != project {
        return Err(Failure::Changed);
    }
    Ok(Instruction { project, body })
}

fn current_project(
    context: &Context,
    root: &Path,
) -> std::result::Result<ProjectInstance, Failure> {
    workspace::project_instance(context, root).map_err(current_project_failure)
}

fn current_project_failure(error: workspace::Error) -> Failure {
    match error {
        // A filesystem or access failure at a previously attested path
        // invalidates the retained project and its prepared instruction.
        workspace::Error::Io | workspace::Error::Unsupported => Failure::Changed,
        _ => file_failure(error),
    }
}

fn file_failure(error: workspace::Error) -> Failure {
    match error {
        workspace::Error::Invalid | workspace::Error::Limit | workspace::Error::NotFound => {
            Failure::InvalidFile
        }
        workspace::Error::Changed | workspace::Error::Stale => Failure::Changed,
        workspace::Error::Cancelled | workspace::Error::TimedOut => Failure::Timeout,
        _ => Failure::Unavailable,
    }
}
