//! Owned metadata-only Hub admission. The prepared FD stays in its record until
//! the Hub takes it outside the admission guard; queue loss cannot drop it there.
use super::*;
use std::sync::{
    Weak,
    atomic::{AtomicBool, Ordering},
};
pub(in crate::runtime) struct TaskJob {
    id: Uuid,
    target: targets::Target,
    broker: Weak<Broker>,
    lost: Arc<AtomicBool>,
    finished: bool,
    _files: Arc<StateFiles>,
}
pub(in crate::runtime) struct Completion {
    pub state: TaskState,
    pub error: Option<ErrorCode>,
}
enum Admission {
    Known(TaskStatus),
    NotReady,
}
impl Broker {
    pub(in crate::runtime) fn bind(&self, hub: super::super::panes::TaskHandle) -> Result<()> {
        self.hub.set(hub).map_err(|_| Error::Conflict)
    }
    pub(super) fn start(
        self: &Arc<Self>,
        context: &RunContext,
        id: Uuid,
    ) -> std::result::Result<Value, BusinessError> {
        let target = self.record_target(context, id).map_err(business)?;
        let admitted = self
            .with_target(&target, |records| {
                let record = records.values.get_mut(&id).ok_or(Error::NotFound)?;
                if record.expires <= self.now() {
                    return Err(Error::NotFound);
                }
                if record.state == TaskState::Preparing {
                    return Ok(Admission::NotReady);
                }
                if record.state != TaskState::Ready {
                    return Ok(Admission::Known(record.status()?));
                }
                if record.prepared.is_none() || record.cancelled {
                    return Err(Error::NotFound);
                }
                let permit = self.hub.get().ok_or(Error::Unavailable)?.reserve()?;
                let deadline = self
                    .now()
                    .checked_add(limits::START_TIMEOUT_MS)
                    .ok_or(Error::Internal)?;
                let status = record.status_at(TaskState::Queued)?;
                let lost = Arc::new(AtomicBool::new(false));
                record.state = TaskState::Queued;
                record.start_deadline = Some(deadline);
                record.delivery_lost = Some(lost.clone());
                permit.submit(TaskJob {
                    id,
                    target: target.clone(),
                    broker: Arc::downgrade(self),
                    lost,
                    finished: false,
                    _files: self.files.clone(),
                });
                Ok(Admission::Known(status))
            })
            .map_err(business)?;
        match admitted {
            Admission::Known(status) => value(status).map_err(business),
            Admission::NotReady => Err(BusinessError::new(
                "task_not_ready",
                "タスクの準備がまだ完了していません",
            )),
        }
    }
}
impl TaskJob {
    fn broker(&self) -> Result<Arc<Broker>> {
        self.broker.upgrade().ok_or(Error::Closed)
    }
    fn check_record(record: &Record, now: u64) -> Result<()> {
        if record.cancelled
            || record.expires <= now
            || record.start_deadline.is_none_or(|deadline| deadline <= now)
        {
            return Err(Error::Closed);
        }
        if !matches!(record.state, TaskState::Queued | TaskState::Creating) {
            return Err(Error::Conflict);
        }
        Ok(())
    }
    pub fn check(&self) -> Result<()> {
        let broker = self.broker()?;
        broker.with_target(&self.target, |records| {
            Self::check_record(
                records.values.get(&self.id).ok_or(Error::NotFound)?,
                broker.now(),
            )
        })
    }
    pub fn reason(&self, error: Error) -> ErrorCode {
        let Ok(broker) = self.broker() else {
            return ErrorCode::TaskStale;
        };
        if let Ok(records) = broker.records.lock()
            && let Some(record) = records.values.get(&self.id)
        {
            if let Some(reason) = record.cancel_reason {
                return reason;
            }
            if record
                .start_deadline
                .is_some_and(|deadline| deadline <= broker.now())
                || record.expires <= broker.now()
            {
                return ErrorCode::TaskCancelled;
            }
        }
        if broker.clients.status() != Status::Running {
            return ErrorCode::TaskCancelled;
        }
        match error {
            Error::Busy => ErrorCode::TaskBusy,
            Error::Internal => ErrorCode::TaskInternal,
            _ => ErrorCode::TaskStale,
        }
    }
    pub fn take_prepared(&self) -> Result<Prepared> {
        let broker = self.broker()?;
        broker.with_target(&self.target, |records| {
            let record = records.values.get_mut(&self.id).ok_or(Error::NotFound)?;
            Self::check_record(record, broker.now())?;
            record.prepared.take().ok_or(Error::Internal)
        })
    }
    pub async fn revalidate(&self, prepared: Prepared) -> std::result::Result<Prepared, ErrorCode> {
        let broker = self.broker().map_err(|e| self.reason(e))?;
        self.check().map_err(|e| self.reason(e))?;
        broker
            .io
            .revalidate(prepared, broker.search_path.clone())
            .await
            .map_err(core_error)
    }
    pub fn environment(&self) -> Result<BTreeMap<OsString, OsString>> {
        Ok(self.broker()?.agent_env.clone())
    }
    pub fn plan(
        &self,
        document: &sodashitsu_domain::SessionDocument,
        saved_ms: u64,
    ) -> Result<sodashitsu_domain::Change> {
        self.check()?;
        document
            .plan_task_pane(
                sodashitsu_domain::TaskPane {
                    workspace_id: self.target.binding.workspace,
                    tab_id: self.target.binding.tab,
                    pane_id: self.target.binding.pane,
                    project_dir: self.target.binding.project.clone(),
                },
                saved_ms,
            )
            .map_err(|e| match e {
                sodashitsu_domain::EditError::Limit => Error::Busy,
                sodashitsu_domain::EditError::Entropy => Error::Internal,
                _ => Error::Conflict,
            })
    }
    pub fn creating(&self, pane: Uuid) -> Result<()> {
        let broker = self.broker()?;
        broker.with_target(&self.target, |records| {
            let record = records.values.get_mut(&self.id).ok_or(Error::NotFound)?;
            Self::check_record(record, broker.now())?;
            if record.state != TaskState::Queued {
                return Err(Error::Conflict);
            }
            record.pane = Some(pane);
            // The owned save is unsettled until its actual report arrives.
            record.effect = SaveEffect::Unknown;
            record.state = TaskState::Creating;
            Ok(())
        })
    }
    pub fn publication(
        &self,
        effect: sodashitsu_persist::TargetEffect,
        cleanup: bool,
    ) -> Result<()> {
        let broker = self.broker()?;
        let mut records = broker.records.lock().map_err(|_| Error::Internal)?;
        let record = records.values.get_mut(&self.id).ok_or(Error::NotFound)?;
        record.effect = match effect {
            sodashitsu_persist::TargetEffect::None => SaveEffect::None,
            sodashitsu_persist::TargetEffect::Unknown => SaveEffect::Unknown,
            sodashitsu_persist::TargetEffect::Replaced => SaveEffect::Replaced,
        };
        record.cleanup_incomplete = cleanup;
        Ok(())
    }
    pub fn remaining(&self) -> Result<Duration> {
        let broker = self.broker()?;
        let records = broker.records.lock().map_err(|_| Error::Internal)?;
        let record = records.values.get(&self.id).ok_or(Error::NotFound)?;
        Self::check_record(record, broker.now())?;
        Ok(Duration::from_millis(
            record
                .start_deadline
                .ok_or(Error::Internal)?
                .min(record.expires)
                .checked_sub(broker.now())
                .filter(|v| *v > 0)
                .ok_or(Error::Closed)?,
        ))
    }
    pub fn commit(&self, run: Uuid) -> Result<()> {
        let broker = self.broker()?;
        broker.with_target(&self.target, |records| {
            let record = records.values.get_mut(&self.id).ok_or(Error::NotFound)?;
            Self::check_record(record, broker.now())?;
            if record.state != TaskState::Creating
                || record.effect != SaveEffect::Replaced
                || record.cleanup_incomplete
            {
                return Err(Error::Conflict);
            }
            record.run = Some(run);
            record.state = TaskState::Committed;
            Ok(())
        })
    }
    #[cfg(all(test, target_os = "linux"))]
    pub async fn before_commit(&self) {
        let gate = self
            .broker()
            .ok()
            .and_then(|broker| broker.before_commit_gate.lock().unwrap().clone());
        if let Some(gate) = gate {
            let mut release = gate.release.subscribe();
            gate.entered
                .fetch_add(1, std::sync::atomic::Ordering::AcqRel);
            let _ = release.wait_for(|ready| *ready).await;
        }
    }
    #[cfg(all(test, target_os = "linux"))]
    pub async fn after_commit(&self) {
        let gate = self
            .broker()
            .ok()
            .and_then(|broker| broker.commit_gate.lock().unwrap().clone());
        if let Some(gate) = gate {
            let mut release = gate.release.subscribe();
            gate.entered
                .fetch_add(1, std::sync::atomic::Ordering::AcqRel);
            let _ = release.wait_for(|ready| *ready).await;
        }
    }
    pub fn finish(mut self, completion: Completion) {
        let retired = if let Some(broker) = self.broker.upgrade() {
            match broker.records.lock() {
                Ok(mut records) => records.values.get_mut(&self.id).and_then(|record| {
                    record.state = completion.state;
                    record.error = completion.error;
                    if record.effect == SaveEffect::None && record.run.is_none() {
                        record.pane = None;
                    }
                    record.prepared.take()
                }),
                Err(_) => {
                    broker.clients.fault();
                    None
                }
            }
        } else {
            None
        };
        self.finished = true;
        drop(retired);
    }
}
impl Drop for TaskJob {
    fn drop(&mut self) {
        if !self.finished {
            self.lost.store(true, Ordering::Release);
        }
    }
}

#[cfg(all(test, target_os = "linux"))]
mod tests {
    use super::*;
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn dropped_metadata_token_is_unknown_even_after_prepare_worker_shutdown() {
        let f = super::super::tests::Fixture::new().await;
        let ready = f.broker.prepare(&f.contexts[0], f.input()).await.unwrap();
        let id = ready.task_id().as_uuid();
        let lost = Arc::new(AtomicBool::new(false));
        // Exercise the real metadata token's destructor/observer without running a Hub job.
        let target = {
            let mut records = f.broker.records.lock().unwrap();
            let record = records.values.get_mut(&id).unwrap();
            record.state = TaskState::Queued;
            record.start_deadline = Some(limits::START_TIMEOUT_MS);
            record.delivery_lost = Some(lost.clone());
            record.target.clone()
        };
        let token = TaskJob {
            id,
            target,
            broker: Arc::downgrade(&f.broker),
            lost,
            finished: false,
            _files: f.broker.files.clone(),
        };
        f.broker.shutdown().await.unwrap();
        drop(token);
        let (status, no_cached_fd) = {
            let records = f.broker.records.lock().unwrap();
            let record = records.values.get(&id).unwrap();
            (record.status().unwrap(), record.prepared.is_none())
        };
        f.close().await;
        assert_eq!(status.state(), TaskState::Unknown);
        assert_eq!(status.error(), Some(ErrorCode::TaskResultUnknown));
        assert!(!status.cancel_allowed());
        assert!(no_cached_fd);
    }
}
