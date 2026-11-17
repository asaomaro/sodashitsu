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
}
impl Record {
    pub fn status(&self) -> Result<TaskStatus> {
        let id = |v: Uuid| Id::parse(&v.to_string()).map_err(|_| Error::Internal);
        TaskStatus::new(StatusInput {
            task_id: id(self.id)?,
            kind: self.kind,
            task_file: self.path.clone(),
            state: self.state,
            pane_id: self.pane.map(id).transpose()?,
            run_id: self.run.map(id).transpose()?,
            error: self.error,
            save_effect: self.effect,
            cleanup_incomplete: self.cleanup_incomplete,
        })
        .map_err(|_| Error::Internal)
    }
    pub fn cancel(&mut self, reason: ErrorCode) -> Option<Prepared> {
        if self.state.cancel_allowed() {
            self.cancelled = true;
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
    pub closed: bool,
}
