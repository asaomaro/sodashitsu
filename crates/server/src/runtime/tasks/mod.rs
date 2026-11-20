//! Actual-run task preparation. A task ID alone never authorizes a process.
mod operator;
mod owner;
mod prepare;
mod records;
mod start;
mod targets;
use super::{
    Error, Result,
    lifecycle::{Clients, Status},
    panes::Source,
    storage::StateFiles,
};
use records::{Record, Records};
use serde_json::Value;
use sodashitsu_extension_host::{
    controller::{
        ports::{BusinessError, RunContext},
        runtime::Clock,
    },
    registration::Allow,
};
use sodashitsu_tasks::{
    ErrorCode, Id, IoOwner, Kind, Prepare, Prepared, SaveEffect, State as TaskState,
    Status as TaskStatus, StatusInput, TaskRef, limits,
};
pub(in crate::runtime) use start::{Completion, TaskJob};
use std::{
    collections::BTreeMap,
    ffi::OsString,
    sync::{Arc, Mutex, OnceLock},
    time::Duration,
};
use tokio::sync::{mpsc, oneshot, watch};
use uuid::Uuid;
pub(super) struct Broker {
    source: Source,
    clients: Arc<Clients>,
    clock: Arc<dyn Clock>,
    records: Mutex<Records>,
    io: Arc<IoOwner>,
    search_path: OsString,
    agent_env: BTreeMap<OsString, OsString>,
    send: mpsc::Sender<prepare::QueueJob>,
    owner: OnceLock<owner::Owner>,
    files: Arc<StateFiles>,
    operator_io: Arc<operator::ProjectIo>,
    #[cfg(target_os = "linux")]
    operator_exec: Arc<operator::ExecJobs>,
    hub: OnceLock<super::panes::TaskHandle>,
    #[cfg(all(test, target_os = "linux"))]
    prepared_gate: Mutex<Option<Arc<tests::Gate>>>,
    #[cfg(all(test, target_os = "linux"))]
    guard_pause: Mutex<Option<tests::GuardPause>>,
    #[cfg(all(test, target_os = "linux"))]
    commit_gate: Mutex<Option<Arc<tests::Gate>>>,
    #[cfg(all(test, target_os = "linux"))]
    before_commit_gate: Mutex<Option<Arc<tests::Gate>>>,
    #[cfg(all(test, target_os = "linux"))]
    operator_observed_pause: Mutex<Option<tests::OperatorPause>>,
    #[cfg(all(test, target_os = "linux"))]
    operator_commit_pause: Mutex<Option<tests::OperatorPause>>,
    #[cfg(all(test, target_os = "linux"))]
    operator_final_io_pause: Mutex<Option<tests::OperatorPause>>,
    #[cfg(all(test, target_os = "linux"))]
    operator_git_metadata_pause: Mutex<Option<tests::OperatorPause>>,
    #[cfg(all(test, target_os = "linux"))]
    operator_prompt_read_pause: Mutex<Option<tests::OperatorPause>>,
    #[cfg(all(test, target_os = "linux"))]
    operator_edit_permission_pause:
        Mutex<Option<(sodashitsu_workspace_files::State, tests::OperatorPause)>>,
    #[cfg(all(test, target_os = "linux"))]
    operator_edit_response_pause: Mutex<Option<tests::ResponsePause>>,
    #[cfg(all(test, target_os = "linux"))]
    operator_skill_reply_pause: Mutex<Option<tests::ResponsePause>>,
    #[cfg(all(test, target_os = "linux"))]
    operator_memory_reply_pause: Mutex<Option<tests::ResponsePause>>,
    #[cfg(all(test, target_os = "linux"))]
    operator_memory_records_probe: Mutex<Option<tokio::sync::oneshot::Sender<bool>>>,
    #[cfg(all(test, target_os = "linux"))]
    operator_memory_names_pause: Mutex<Option<tests::OperatorPause>>,
    #[cfg(all(test, target_os = "linux"))]
    operator_memory_commit_pause: Mutex<
        Option<(
            super::work_binding::memory::WriteStage,
            tests::OperatorPause,
        )>,
    >,
    #[cfg(all(test, target_os = "linux"))]
    operator_claim_probe: Mutex<Option<Arc<operator::ClaimProbe>>>,
    #[cfg(all(test, target_os = "linux"))]
    operator_result_probe: Mutex<Option<Arc<operator::ResultProbe>>>,
    #[cfg(all(test, target_os = "linux"))]
    operator_list_snapshot: Mutex<Option<Arc<tests::Gate>>>,
}
fn business(error: Error) -> BusinessError {
    let (code, message) = match error {
        Error::InvalidInput => ("invalid_params", "タスクの指定が不正です"),
        Error::Busy => ("task_busy", "タスクの準備が混雑しています"),
        Error::Conflict => ("task_conflict", "同じ指示を別の種類で準備中です"),
        Error::Unsupported => ("unsupported", "タスク起動はこの環境で使えません"),
        Error::Internal | Error::ShutdownIncomplete => ("internal", "タスクの処理に失敗しました"),
        _ => ("task_not_found", "タスクまたは現在の対象が利用できません"),
    };
    BusinessError::new(code, message)
}
fn core_error(error: sodashitsu_tasks::Error) -> ErrorCode {
    use sodashitsu_tasks::Error as E;
    match error {
        E::Invalid | E::Limit => ErrorCode::TaskFileInvalid,
        E::Changed => ErrorCode::TaskChanged,
        E::Unavailable | E::Unsupported => ErrorCode::TaskUnavailable,
        E::Busy => ErrorCode::TaskBusy,
        E::Cancelled | E::Closed => ErrorCode::TaskCancelled,
        E::Io => ErrorCode::TaskFileInvalid,
        E::Internal => ErrorCode::TaskInternal,
    }
}
fn value(status: TaskStatus) -> Result<Value> {
    serde_json::to_value(status).map_err(|_| Error::Internal)
}
impl Broker {
    pub fn available(&self, context: &RunContext) -> bool {
        cfg!(target_os = "linux")
            && context
                .authority
                .with_allow(None, Allow::AgentStart, || {
                    self.clients.status() == Status::Running
                        && self.hub.get().is_some_and(|hub| hub.available())
                        && self.records.lock().is_ok_and(|records| !records.closed)
                })
                .unwrap_or(false)
    }
    pub fn new(
        source: Source,
        clients: Arc<Clients>,
        clock: Arc<dyn Clock>,
        files: Arc<StateFiles>,
        search_path: OsString,
    ) -> Result<Arc<Self>> {
        let agent_env = std::env::vars_os()
            .filter(|(key, _)| !matches!(key.to_str(), Some("SODA_TOKEN" | "SODA_SESSION")))
            .chain([("TERM".into(), "xterm-256color".into())])
            .collect();
        Self::new_with_environment(source, clients, clock, files, search_path, agent_env)
    }
    fn new_with_environment(
        source: Source,
        clients: Arc<Clients>,
        clock: Arc<dyn Clock>,
        files: Arc<StateFiles>,
        search_path: OsString,
        agent_env: BTreeMap<OsString, OsString>,
    ) -> Result<Arc<Self>> {
        let (send, receive) = mpsc::channel(limits::IO_QUEUE);
        #[cfg(target_os = "linux")]
        let operator_exec = Arc::new(operator::ExecJobs::new(
            search_path.clone(),
            agent_env
                .get(std::ffi::OsStr::new("HOME"))
                .map(std::path::PathBuf::from)
                .filter(|path| path.is_absolute())
                .unwrap_or_else(|| "/".into()),
        ));
        let broker = Arc::new(Self {
            source,
            clients,
            clock,
            records: Mutex::new(Records::default()),
            io: IoOwner::new().map_err(|_| Error::Internal)?,
            search_path,
            agent_env,
            send,
            owner: OnceLock::new(),
            files,
            operator_io: Arc::new(operator::ProjectIo::new()),
            #[cfg(target_os = "linux")]
            operator_exec,
            hub: OnceLock::new(),
            #[cfg(all(test, target_os = "linux"))]
            prepared_gate: Mutex::new(None),
            #[cfg(all(test, target_os = "linux"))]
            guard_pause: Mutex::new(None),
            #[cfg(all(test, target_os = "linux"))]
            commit_gate: Mutex::new(None),
            #[cfg(all(test, target_os = "linux"))]
            before_commit_gate: Mutex::new(None),
            #[cfg(all(test, target_os = "linux"))]
            operator_observed_pause: Mutex::new(None),
            #[cfg(all(test, target_os = "linux"))]
            operator_commit_pause: Mutex::new(None),
            #[cfg(all(test, target_os = "linux"))]
            operator_final_io_pause: Mutex::new(None),
            #[cfg(all(test, target_os = "linux"))]
            operator_git_metadata_pause: Mutex::new(None),
            #[cfg(all(test, target_os = "linux"))]
            operator_prompt_read_pause: Mutex::new(None),
            #[cfg(all(test, target_os = "linux"))]
            operator_edit_permission_pause: Mutex::new(None),
            #[cfg(all(test, target_os = "linux"))]
            operator_edit_response_pause: Mutex::new(None),
            #[cfg(all(test, target_os = "linux"))]
            operator_skill_reply_pause: Mutex::new(None),
            #[cfg(all(test, target_os = "linux"))]
            operator_memory_reply_pause: Mutex::new(None),
            #[cfg(all(test, target_os = "linux"))]
            operator_memory_records_probe: Mutex::new(None),
            #[cfg(all(test, target_os = "linux"))]
            operator_memory_names_pause: Mutex::new(None),
            #[cfg(all(test, target_os = "linux"))]
            operator_memory_commit_pause: Mutex::new(None),
            #[cfg(all(test, target_os = "linux"))]
            operator_claim_probe: Mutex::new(None),
            #[cfg(all(test, target_os = "linux"))]
            operator_result_probe: Mutex::new(None),
            #[cfg(all(test, target_os = "linux"))]
            operator_list_snapshot: Mutex::new(None),
        });
        broker
            .owner
            .set(owner::Owner::start(&broker, receive))
            .map_err(|_| Error::Internal)?;
        Ok(broker)
    }
    fn now(&self) -> u64 {
        self.clock.monotonic_ms()
    }
    pub async fn handle(
        self: &Arc<Self>,
        context: &RunContext,
        request: &sodashitsu_extension_host::request::Request,
    ) -> std::result::Result<Option<Value>, BusinessError> {
        if operator::handles(request.method()) {
            return self.handle_operator(context, request).await.map(Some);
        }
        if !matches!(
            request.method(),
            "task.kinds" | "task.prepare" | "task.status" | "task.cancel" | "task.start"
        ) {
            return Ok(None);
        }
        if !cfg!(target_os = "linux") {
            return Err(business(Error::Unsupported));
        }
        let params = request.params().cloned().unwrap_or(Value::Null);
        let result = match request.method() {
            "task.kinds" => {
                let input = sodashitsu_tasks::Target::from_value(params)
                    .map_err(|_| business(Error::InvalidInput))?;
                let target = self.select(context, &input).map_err(business)?;
                let kinds = self
                    .io
                    .kinds(self.search_path.clone())
                    .await
                    .map_err(|error| match error {
                        sodashitsu_tasks::Error::Busy => business(Error::Busy),
                        sodashitsu_tasks::Error::Internal => business(Error::Internal),
                        _ => BusinessError::new("task_unavailable", "タスクの種類を確認できません"),
                    })?;
                self.with_target(&target, |_| Ok(())).map_err(business)?;
                serde_json::to_value(kinds).map_err(|_| Error::Internal)
            }
            "task.prepare" => {
                let input =
                    Prepare::from_value(params).map_err(|_| business(Error::InvalidInput))?;
                self.prepare(context, input).await.and_then(value)
            }
            "task.start" => {
                let input =
                    TaskRef::from_value(params).map_err(|_| business(Error::InvalidInput))?;
                return self.start(context, input.task_id().as_uuid()).map(Some);
            }
            "task.status" | "task.cancel" => {
                let input =
                    TaskRef::from_value(params).map_err(|_| business(Error::InvalidInput))?;
                if request.method() == "task.cancel" {
                    self.cancel(context, input.task_id().as_uuid())
                        .and_then(value)
                } else {
                    self.status(context, input.task_id().as_uuid())
                        .and_then(value)
                }
            }
            _ => return Ok(None),
        };
        result.map(Some).map_err(business)
    }
    fn status(&self, context: &RunContext, id: Uuid) -> Result<TaskStatus> {
        self.with_record(context, id, |r| r.status())
    }
    fn cancel(&self, context: &RunContext, id: Uuid) -> Result<TaskStatus> {
        let (status, retired) = self.with_record(context, id, |r| {
            let retired = r.cancel(ErrorCode::TaskCancelled);
            Ok((r.status(), retired))
        })?;
        drop(retired);
        status
    }
    pub fn stopped(&self, context: &RunContext) {
        let stopped = context.authority.run_id().as_str();
        self.retire_operators(Some(stopped));
        let retired = (|| -> Result<Vec<Prepared>> {
            let mut records = self.records.lock().map_err(|_| Error::Internal)?;
            Ok(records
                .values
                .values_mut()
                .filter(|r| r.target.run() == context.authority.run_id().as_str())
                .filter_map(|r| r.cancel(ErrorCode::TaskStale))
                .collect())
        })();
        match retired {
            Ok(retired) => drop(retired),
            Err(_) => self.clients.fault(),
        }
    }
    fn cancel_all(&self) -> Result<()> {
        let (retired, operators) = {
            let mut records = self.records.lock().map_err(|_| Error::Internal)?;
            records.closed = true;
            let retired = records
                .values
                .values_mut()
                .filter_map(|r| {
                    let retired = r.cancel(ErrorCode::TaskCancelled);
                    retired.or_else(|| r.prepared.take())
                })
                .collect::<Vec<_>>();
            (retired, std::mem::take(&mut records.operators))
        };
        drop(retired);
        drop(operators);
        Ok(())
    }
    fn sweep(&self) -> Result<()> {
        self.sweep_operators()?;
        let retired = {
            let mut records = self.records.lock().map_err(|_| Error::Internal)?;
            let mut retired = Vec::new();
            for record in records.values.values_mut() {
                if !record.state.terminal()
                    && record
                        .delivery_lost
                        .as_ref()
                        .is_some_and(|lost| lost.load(std::sync::atomic::Ordering::Acquire))
                {
                    record.state = TaskState::Unknown;
                    record.error = Some(ErrorCode::TaskResultUnknown);
                    if let Some(payload) = record.prepared.take() {
                        retired.push(payload);
                    }
                }
            }
            retired
        };
        drop(retired);
        let candidates = {
            let records = self.records.lock().map_err(|_| Error::Internal)?;
            records
                .values
                .iter()
                .map(|(id, r)| (*id, r.target.clone(), r.expires))
                .collect::<Vec<_>>()
        };
        for (id, target, expires) in candidates {
            let expired = expires <= self.now();
            let stale = match self.with_target(&target, |_| Ok(())) {
                Ok(()) | Err(Error::Busy) => false,
                Err(Error::Internal) => return Err(Error::Internal),
                Err(_) => true,
            };
            if !expired && !stale {
                continue;
            }
            let (payload, removed) = {
                let mut records = self.records.lock().map_err(|_| Error::Internal)?;
                let payload = records.values.get_mut(&id).and_then(|r| {
                    r.cancel(if expired {
                        ErrorCode::TaskCancelled
                    } else {
                        ErrorCode::TaskStale
                    })
                });
                let remove = expired && records.values.get(&id).is_some_and(|r| r.state.terminal());
                (
                    payload,
                    if remove {
                        records.values.remove(&id)
                    } else {
                        None
                    },
                )
            };
            drop(payload);
            drop(removed);
        }
        Ok(())
    }
    pub async fn shutdown(&self) -> Result<()> {
        let owner = match self.owner.get() {
            Some(owner) => owner.shutdown().await,
            None => Ok(()),
        };
        let io = self
            .io
            .shutdown()
            .await
            .map_err(|_| Error::ShutdownIncomplete);
        owner.and(io)
    }
}
#[cfg(all(test, target_os = "linux"))]
mod tests;

#[cfg(all(test, target_os = "linux"))]
mod hub_tests;
