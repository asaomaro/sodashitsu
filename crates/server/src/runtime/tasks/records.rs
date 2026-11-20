use super::*;
pub(super) struct Record {
    pub id: Uuid,
    pub target: targets::Target,
    pub kind: Kind,
    pub path: sodashitsu_tasks::RelativePath,
    pub state: TaskState,
    pub pane: Option<Uuid>,
    pub run: Option<Uuid>,
    pub error: Option<ErrorCode>,
    pub effect: SaveEffect,
    pub cleanup_incomplete: bool,
    pub expires: u64,
    pub cancelled: bool,
    pub prepared: Option<Prepared>,
    pub start_deadline: Option<u64>,
    pub cancel_reason: Option<ErrorCode>,
    pub delivery_lost: Option<Arc<std::sync::atomic::AtomicBool>>,
}
impl Record {
    pub fn status(&self) -> Result<TaskStatus> {
        if !self.state.terminal()
            && self
                .delivery_lost
                .as_ref()
                .is_some_and(|lost| lost.load(std::sync::atomic::Ordering::Acquire))
        {
            return self.status_values(TaskState::Unknown, Some(ErrorCode::TaskResultUnknown));
        }
        self.status_at(self.state)
    }
    pub fn status_at(&self, state: TaskState) -> Result<TaskStatus> {
        self.status_values(state, self.error)
    }
    fn status_values(&self, state: TaskState, error: Option<ErrorCode>) -> Result<TaskStatus> {
        let id = |v: Uuid| Id::parse(&v.to_string()).map_err(|_| Error::Internal);
        TaskStatus::new(StatusInput {
            task_id: id(self.id)?,
            kind: self.kind,
            task_file: self.path.clone(),
            state,
            pane_id: self.pane.map(id).transpose()?,
            run_id: self.run.map(id).transpose()?,
            error,
            save_effect: self.effect,
            cleanup_incomplete: self.cleanup_incomplete,
        })
        .map_err(|_| Error::Internal)
    }
    pub fn cancel(&mut self, reason: ErrorCode) -> Option<Prepared> {
        if self.state.cancel_allowed() {
            self.cancelled = true;
            self.cancel_reason = Some(reason);
            if matches!(self.state, TaskState::Queued | TaskState::Creating) {
                return None;
            }
            self.state = if reason == ErrorCode::TaskCancelled {
                TaskState::Cancelled
            } else {
                TaskState::Failed
            };
            self.error = Some(reason);
            self.prepared.take()
        } else {
            None
        }
    }
}
#[derive(Default)]
pub(super) struct Records {
    pub values: BTreeMap<Uuid, Record>,
    pub operators: BTreeMap<Id, operator::Record>,
    pub closed: bool,
    #[cfg(target_os = "linux")]
    pub(super) operator_exec_order: u64,
}

impl Records {
    pub(super) fn can_retain(&self, run: &str) -> bool {
        self.values.len() + self.operators.len() < limits::RECORDS
            && self
                .values
                .values()
                .filter(|r| r.target.run() == run)
                .count()
                + self
                    .operators
                    .values()
                    .filter(|r| r.target.run() == run)
                    .count()
                < limits::RECORDS_PER_RUN
    }
}
