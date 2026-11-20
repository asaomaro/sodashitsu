use super::{
    Actor, Broker, Error, Result,
    project_read::{ProjectAccess, SCAN_FINAL_RESERVE},
};
use crate::runtime::work_binding::memory;
use sodashitsu_persist::{
    TargetEffect,
    file::ParentDir,
    operation::{Context, Outcome},
};
use sodashitsu_protocol::work_memory::Action;
use sodashitsu_tasks::machine_operator::project_memory as wire;
use sodashitsu_workspace_files as files;
use std::{
    path::Path,
    sync::Arc,
    time::{Duration, Instant},
};

const WRITE_TIMEOUT: Duration = Duration::from_secs(5);

impl Broker {
    pub(in crate::runtime) async fn encoded_operator_memory(
        self: &Arc<Self>,
        actor: &Actor,
        request: &wire::Request,
    ) -> Result<String> {
        let scope = request.scope;
        let mut access = self.project_file_access(
            actor,
            scope.workspace_id,
            scope.request_id,
            scope.run_id,
            &request.claim,
        )?;
        let writes = wire::Kind::for_action(&request.action) == wire::Kind::Write;
        if writes {
            access.deadline = Instant::now() + WRITE_TIMEOUT;
        }
        let (result, publication_area) = match self
            .perform_operator_memory(&access, request.action.clone())
            .await
        {
            Ok(observed) => (Ok(observed.reply), observed.area),
            Err(reason) => (Err(reason), None),
        };
        let encoded = wire::encode_reply(request, &result).map_err(|error| match error {
            sodashitsu_tasks::Error::Limit => Error::ResourceLimit,
            _ => Error::Internal,
        })?;
        #[cfg(test)]
        self.pause_encoded_memory_reply().await;
        #[cfg(test)]
        let broker = self.clone();
        let witness = Arc::new(publication_area);
        let before = witness.clone();
        self.publish_project_file_access(
            access,
            super::super::ProjectVerification::BeforeAndInRecord(
                Box::new(move |context, root| {
                    if let Some(area) = before.as_ref() {
                        #[cfg(test)]
                        broker.observe_memory_records_lock();
                        area.verify(context, root)?;
                        #[cfg(test)]
                        broker.pause_memory_names_recheck();
                    }
                    Ok(())
                }),
                move |context: &Context, root: &ParentDir<'_>| {
                    witness
                        .as_ref()
                        .as_ref()
                        .map_or(Ok(()), |area| area.verify_names(context, root))
                },
            ),
            |_, _, _, _| Ok(()),
        )
        .await?;
        if !actor.current() {
            return Err(Error::Unauthorized);
        }
        Ok(encoded)
    }

    async fn perform_operator_memory(
        self: &Arc<Self>,
        access: &ProjectAccess,
        action: Arc<Action>,
    ) -> std::result::Result<memory::Observation, wire::Failure> {
        let worker = self.clone();
        let memory_access = access.clone();
        let write = wire::Kind::for_action(&action) == wire::Kind::Write;
        let operation = self
            .start_operator_io(
                (access.deadline - SCAN_FINAL_RESERVE).saturating_duration_since(Instant::now()),
                move |context| Ok(worker.operate_on_memory(context, &memory_access, &action)),
            )
            .map_err(|_| wire::Failure::Unavailable)?;
        let monitor = operation.cancellation();
        match operation.wait().await {
            Outcome::Finished(result) => {
                let effect = monitor.settled().await.effect;
                match result {
                    Ok(Ok(reply)) => Ok(reply),
                    _ if write && effect != TargetEffect::None => {
                        Err(wire::Failure::OutcomeUnknown)
                    }
                    Ok(Err(error)) => Err(memory_failure(error)),
                    Err(_) => Err(wire::Failure::Unavailable),
                }
            }
            Outcome::CommitInProgress(_) if write => Err(wire::Failure::OutcomeUnknown),
            _ => Err(wire::Failure::Unavailable),
        }
    }

    fn operate_on_memory(
        &self,
        context: &Context,
        access: &ProjectAccess,
        action: &Action,
    ) -> Result<memory::Observation> {
        let target = &access.check.target;
        let root = Path::new(&target.binding.project);
        let authority = || {
            self.with_target(target, |records| {
                access.current_record(self, records).map(|_| ())
            })
        };
        let result =
            files::with_scoped_project(context, root, &access.check.project, |context, root| {
                let reply = memory::operate(
                    context,
                    root,
                    target.binding.pane,
                    access.deadline - SCAN_FINAL_RESERVE,
                    action,
                    &authority,
                    memory::Publication::Deferred,
                    #[cfg(test)]
                    Some(&|stage| self.pause_operator_memory_commit(stage)),
                );
                Ok(reply)
            });
        match result {
            Ok(reply) => reply,
            Err(files::Error::Stale) => {
                self.retire_observed_projects(std::slice::from_ref(&access.check), None)?;
                Err(Error::Conflict)
            }
            Err(files::Error::Cancelled | files::Error::TimedOut) => Err(Error::Unavailable),
            Err(_) => Err(Error::Persistence),
        }
    }
}

fn memory_failure(error: Error) -> wire::Failure {
    match error {
        Error::Conflict => wire::Failure::Conflict,
        Error::NotFound => wire::Failure::NotFound,
        Error::ResourceLimit => wire::Failure::ResourceLimit,
        Error::InvalidInput | Error::Unsupported => wire::Failure::InvalidRequest,
        Error::Unauthorized | Error::Closed => wire::Failure::Unauthorized,
        Error::Busy => wire::Failure::Busy,
        _ => wire::Failure::Unavailable,
    }
}

#[cfg(test)]
impl Broker {
    pub(in crate::runtime) fn probe_next_memory_records_lock(
        &self,
    ) -> tokio::sync::oneshot::Receiver<bool> {
        let (report, observed) = tokio::sync::oneshot::channel();
        assert!(
            self.operator_memory_records_probe
                .lock()
                .unwrap()
                .replace(report)
                .is_none()
        );
        observed
    }

    fn observe_memory_records_lock(&self) {
        if let Some(report) = self.operator_memory_records_probe.lock().unwrap().take() {
            let _ = report.send(self.records.try_lock().is_ok());
        }
    }

    pub(in crate::runtime) fn pause_next_memory_names_recheck(
        &self,
    ) -> (
        tokio::sync::oneshot::Receiver<()>,
        std::sync::mpsc::Sender<()>,
    ) {
        use super::super::super::tests::OperatorPause;
        let (entered, observed) = tokio::sync::oneshot::channel();
        let (resume, release) = std::sync::mpsc::channel();
        assert!(
            self.operator_memory_names_pause
                .lock()
                .unwrap()
                .replace(OperatorPause { entered, release })
                .is_none()
        );
        (observed, resume)
    }

    fn pause_memory_names_recheck(&self) {
        let pause = self.operator_memory_names_pause.lock().unwrap().take();
        if let Some(pause) = pause {
            pause.wait();
        }
    }

    pub(in crate::runtime) fn pause_next_memory_reply_after_encoding(
        &self,
    ) -> (
        tokio::sync::oneshot::Receiver<()>,
        tokio::sync::oneshot::Sender<()>,
    ) {
        use super::super::super::tests::ResponsePause;
        let (entered, observed) = tokio::sync::oneshot::channel();
        let (resume, release) = tokio::sync::oneshot::channel();
        assert!(
            self.operator_memory_reply_pause
                .lock()
                .unwrap()
                .replace(ResponsePause { entered, release })
                .is_none()
        );
        (observed, resume)
    }

    async fn pause_encoded_memory_reply(&self) {
        let pause = self.operator_memory_reply_pause.lock().unwrap().take();
        if let Some(pause) = pause {
            let _ = pause.entered.send(());
            let _ = pause.release.await;
        }
    }

    pub(in crate::runtime) fn pause_next_operator_memory_commit(
        &self,
        stage: memory::WriteStage,
    ) -> (
        tokio::sync::oneshot::Receiver<()>,
        std::sync::mpsc::Sender<()>,
    ) {
        use super::super::super::tests::OperatorPause;
        let (entered, observed) = tokio::sync::oneshot::channel();
        let (resume, release) = std::sync::mpsc::channel();
        assert!(
            self.operator_memory_commit_pause
                .lock()
                .unwrap()
                .replace((stage, OperatorPause { entered, release }))
                .is_none()
        );
        (observed, resume)
    }

    fn pause_operator_memory_commit(&self, stage: memory::WriteStage) {
        let pause = {
            let mut gate = self.operator_memory_commit_pause.lock().unwrap();
            if !gate
                .as_ref()
                .is_some_and(|(expected, _)| *expected == stage)
            {
                return;
            }
            gate.take()
        };
        if let Some((_, pause)) = pause {
            pause.wait();
        }
    }
}
