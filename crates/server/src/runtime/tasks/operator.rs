use super::{Broker, Error, Id, Result, RunContext, business, limits, prepare, targets};
use crate::runtime::{caller::CallerGrant, lifecycle::ConnectionGrant};
use serde_json::Value;
use sodashitsu_extension_host::{controller::ports::BusinessError, request::Request};
use sodashitsu_persist::operation::{Context, Outcome};
use sodashitsu_tasks::extension_operator::{
    CANCEL_METHOD, Create, Failure, PAGE_SIZE, REQUEST_METHOD, RequestRef, STATUS_METHOD, State,
    Summary, page,
};
use sodashitsu_workspace_files::{self as workspace, FilePath, ProjectInstance};
use std::{
    path::{Path, PathBuf},
    sync::Arc,
    time::Duration,
};
use tokio::sync::oneshot;

const TTL_MS: u64 = 10 * 60 * 1000;
const IO_TIME: Duration = Duration::from_millis(limits::IO_TIMEOUT_MS);

pub(super) fn handles(method: &str) -> bool {
    matches!(method, REQUEST_METHOD | STATUS_METHOD | CANCEL_METHOD)
}

pub(super) struct Record {
    pub(super) target: targets::Target,
    summary: Summary,
    expires: u64,
    project: Option<ProjectInstance>,
    prepared: Option<Box<str>>,
}

struct Instruction {
    project: ProjectInstance,
    body: Box<str>,
}

#[cfg(all(test, target_os = "linux"))]
impl Record {
    pub(super) fn body_for_test(&self) -> Option<&str> {
        self.prepared.as_deref()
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
        let current = broker.with_target(&self.target, |records| {
            let record = records.operators.get(&self.id).ok_or(Error::NotFound)?;
            if record.summary.state != State::Preparing || record.expires <= broker.now() {
                return Err(Error::NotFound);
            }
            Ok(())
        });
        if current.is_ok() {
            let root = PathBuf::from(&self.target.binding.project);
            let result = broker
                .operator_io(move |ctx| read_instruction(ctx, &root, &self.input))
                .await;
            let mut result = Some(result);
            let published = broker.with_target(&self.target, |records| {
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
            });
            drop(result);
            if published == Err(Error::Internal) {
                broker.clients.fault();
            }
        }
        let _ = self.done.send(());
    }
}

impl Broker {
    pub(super) async fn handle_operator(
        self: &Arc<Self>,
        context: &RunContext,
        request: &Request,
    ) -> std::result::Result<Value, BusinessError> {
        if !cfg!(target_os = "linux") {
            return Err(business(Error::Unsupported));
        }
        let params = request.params().cloned().unwrap_or(Value::Null);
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
        result.map(|result| result.to_value()).map_err(business)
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
        let (id, wait) = self.with_target(&target, |records| {
            let now = self.now();
            for (id, record) in &records.operators {
                if !record.target.same(&target) || record.expires <= now {
                    continue;
                }
                if record.summary.origin == input {
                    return Ok((*id, None));
                }
                if record.summary.state.is_open()
                    || record.summary.origin.task_file() == input.task_file()
                {
                    return Err(Error::Conflict);
                }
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
                },
            );
            permit.send(prepare::QueueJob::Operator(Job {
                id,
                target: target.clone(),
                input,
                done,
            }));
            Ok((id, Some(wait)))
        })?;
        if let Some(wait) = wait {
            let _ = tokio::time::timeout(IO_TIME, wait).await;
        }
        self.operator_status(context, id, false).await
    }

    async fn operator_status(&self, context: &RunContext, id: Id, cancel: bool) -> Result<Summary> {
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
            if record.expires <= self.now() {
                return Err(Error::NotFound);
            }
            let retired = if cancel && record.summary.state.is_open() {
                record.summary.state = State::Cancelled;
                record.prepared.take()
            } else {
                None
            };
            let project = if record.summary.state == State::Pending {
                if record.prepared.as_ref().is_none_or(|body| body.is_empty()) {
                    return Err(Error::Internal);
                }
                Some(record.project.clone().ok_or(Error::Internal)?)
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
        let changed = match self
            .operator_io(move |ctx| {
                workspace::project_instance(ctx, &root)
                    .map(|actual| actual != project)
                    .map_err(file_failure)
            })
            .await
        {
            Ok(changed) => changed,
            Err(Failure::Changed | Failure::InvalidFile) => true,
            Err(Failure::Timeout | Failure::Unavailable) => return Err(Error::Unavailable),
        };
        let (summary, retired) = self.with_target(&target, |records| {
            let record = records.operators.get_mut(&id).ok_or(Error::NotFound)?;
            if record.expires <= self.now() {
                return Err(Error::NotFound);
            }
            let retired = if changed && record.summary.state == State::Pending {
                record.summary.state = State::Failed(Failure::Changed);
                record.prepared.take()
            } else {
                None
            };
            Ok((record.summary.clone(), retired))
        })?;
        drop(retired);
        Ok(summary)
    }

    pub(in crate::runtime) async fn list_operator_requests(
        &self,
        caller: &CallerGrant,
        workspace_id: Id,
        after: Option<Id>,
    ) -> Result<Value> {
        self.check_operator_caller(caller)?;
        let document = self.source.current()?;
        let root = document
            .snapshot()
            .workspaces
            .iter()
            .find(|workspace| workspace.id == workspace_id.as_uuid())
            .and_then(|workspace| workspace.project_dir.as_ref())
            .ok_or(Error::NotFound)?;
        let project = self.operator_project(PathBuf::from(root)).await?;
        let candidates = self
            .records
            .lock()
            .map_err(|_| Error::Internal)?
            .operators
            .iter()
            .filter(|(id, record)| {
                after.is_none_or(|after| **id > after)
                    && record.summary.workspace_id == workspace_id
                    && record.project.as_ref() == Some(&project)
            })
            .map(|(id, record)| (*id, record.target.clone()))
            .collect::<Vec<_>>();
        let mut rows = Vec::with_capacity(PAGE_SIZE);
        let mut more = false;
        for (id, target) in candidates {
            let summary = self.with_target(&target, |records| {
                let record = records.operators.get(&id).ok_or(Error::NotFound)?;
                if record.expires <= self.now()
                    || record.project.as_ref() != Some(&project)
                    || !matches!(record.summary.state, State::Pending | State::Rejected)
                {
                    return Err(Error::NotFound);
                }
                Ok(record.summary.clone())
            });
            match summary {
                Ok(summary) if rows.len() < PAGE_SIZE => rows.push(summary),
                Ok(_) => {
                    more = true;
                    break;
                }
                Err(Error::NotFound | Error::Unauthorized) => {}
                Err(error) => return Err(error),
            }
        }
        self.check_operator_caller(caller)?;
        if !Arc::ptr_eq(&document, &self.source.current()?) {
            return Err(Error::Conflict);
        }
        page(&rows, more).map_err(|_| Error::Internal)
    }

    pub(in crate::runtime) async fn reject_operator_request(
        &self,
        caller: &CallerGrant,
        grant: &ConnectionGrant,
        id: Id,
    ) -> Result<Summary> {
        self.check_operator_caller(caller)?;
        if !grant.is_normal_for(&self.clients) {
            return Err(Error::Unauthorized);
        }
        caller.check_connection(grant)?;
        let (target, project) = {
            let records = self.records.lock().map_err(|_| Error::Internal)?;
            let record = records.operators.get(&id).ok_or(Error::NotFound)?;
            if record.expires <= self.now() {
                return Err(Error::NotFound);
            }
            (
                record.target.clone(),
                record.project.clone().ok_or(Error::Conflict)?,
            )
        };
        if self
            .operator_project(PathBuf::from(&target.binding.project))
            .await?
            != project
        {
            return Err(Error::Conflict);
        }
        let (summary, retired) = self.with_target(&target, |records| {
            caller.check_connection(grant)?;
            let record = records.operators.get_mut(&id).ok_or(Error::NotFound)?;
            if record.expires <= self.now() || record.project.as_ref() != Some(&project) {
                return Err(Error::NotFound);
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

    fn check_operator_caller(&self, caller: &CallerGrant) -> Result<()> {
        if !caller.belongs_to(&self.clients) || caller.session().is_bridge() {
            return Err(Error::Unauthorized);
        }
        caller.check()
    }

    async fn operator_project(&self, root: PathBuf) -> Result<ProjectInstance> {
        self.operator_io(move |context| {
            workspace::project_instance(context, &root).map_err(file_failure)
        })
        .await
        .map_err(|failure| match failure {
            Failure::InvalidFile | Failure::Changed => Error::Conflict,
            Failure::Timeout | Failure::Unavailable => Error::Unavailable,
        })
    }

    async fn operator_io<T: Send + 'static>(
        &self,
        work: impl FnOnce(&Context) -> std::result::Result<T, Failure> + Send + 'static,
    ) -> std::result::Result<T, Failure> {
        let files = self.files.clone();
        let operation = self
            .files
            .pool
            .start(IO_TIME, move |ctx| {
                let _lease = files;
                Ok(work(ctx))
            })
            .map_err(|_| Failure::Unavailable)?;
        match operation.wait().await {
            Outcome::Finished(value) => value.map_err(|_| Failure::Unavailable)?,
            Outcome::CommitInProgress(pending) => {
                pending.wait().await.map_err(|_| Failure::Unavailable)?
            }
            Outcome::Cancelled(monitor) | Outcome::TimedOut(monitor) => {
                monitor.settled().await;
                Err(Failure::Timeout)
            }
        }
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
            match self.with_target(&target, |_| Ok(())) {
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
    input: &Create,
) -> std::result::Result<Instruction, Failure> {
    let path = FilePath::parse(input.task_file().as_str()).map_err(file_failure)?;
    let project = workspace::project_instance(context, root).map_err(file_failure)?;
    let spec = workspace::project(context, root).map_err(file_failure)?;
    if spec.identity() != project.stat {
        return Err(Failure::Changed);
    }
    let read =
        workspace::read_bounded(context, &spec, &path, limits::FILE_BYTES).map_err(file_failure)?;
    if read.text.as_str().trim().is_empty() {
        return Err(Failure::InvalidFile);
    }
    if workspace::project_instance(context, root).map_err(file_failure)? != project {
        return Err(Failure::Changed);
    }
    Ok(Instruction {
        project,
        body: Box::from(read.text.as_str()),
    })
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
