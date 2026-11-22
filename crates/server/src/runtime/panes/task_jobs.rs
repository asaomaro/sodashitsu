//! Task-specific background publication: never use ordinary launch-before-save.
use super::*;
use crate::runtime::tasks::{Completion, TaskJob};
use sodashitsu_tasks::{ErrorCode, State as TaskState};
enum Failure {
    Code(ErrorCode),
    Unknown,
}
fn rejected(job: &TaskJob, error: Error) -> Failure {
    Failure::Code(job.reason(error))
}
impl State {
    pub(super) async fn extension_task(&mut self, job: TaskJob) {
        let outcome = self.run_task(&job).await;
        let completion = match outcome {
            Ok(()) => Completion {
                state: TaskState::Started,
                error: None,
            },
            Err(Failure::Unknown) => Completion {
                state: TaskState::Unknown,
                error: Some(ErrorCode::TaskResultUnknown),
            },
            Err(Failure::Code(code)) => Completion {
                state: if code == ErrorCode::TaskCancelled {
                    TaskState::Cancelled
                } else {
                    TaskState::Failed
                },
                error: Some(code),
            },
        };
        job.finish(completion);
    }
    #[cfg(not(target_os = "linux"))]
    async fn run_task(&mut self, _: &TaskJob) -> std::result::Result<(), Failure> {
        Err(Failure::Code(ErrorCode::TaskUnavailable))
    }
    #[cfg(target_os = "linux")]
    async fn run_task(&mut self, job: &TaskJob) -> std::result::Result<(), Failure> {
        let prepared = job.take_prepared().map_err(|error| rejected(job, error))?;
        let prepared = job.revalidate(prepared).await.map_err(Failure::Code)?;
        let expected = self.current().map_err(|error| rejected(job, error))?;
        let change = job
            .plan(&expected, now().map_err(|error| rejected(job, error))?)
            .map_err(|error| rejected(job, error))?;
        super::super::preflight(&change.document).map_err(|error| rejected(job, error))?;
        let pane = change
            .added
            .first()
            .filter(|p| p.content.terminal().is_some())
            .cloned()
            .ok_or(Failure::Code(ErrorCode::TaskInternal))?;
        let workspace = Self::workspace_for_pane(&change.document, pane.id)
            .map_err(|error| rejected(job, error))?;
        let run = self.prepare_run().map_err(|error| rejected(job, error))?;
        job.creating(pane.id)
            .map_err(|error| rejected(job, error))?;
        // This path publishes no child. The slot remains a normal unstarted shell.
        let publication = match self.publish(expected, change.document).await {
            Ok(publication) => publication,
            Err(
                Error::Conflict
                | Error::InvalidInput
                | Error::InvalidState
                | Error::Unavailable
                | Error::Busy,
            ) => {
                job.publication(sodashitsu_persist::TargetEffect::None, false)
                    .map_err(|_| Failure::Unknown)?;
                return Err(Failure::Code(ErrorCode::TaskSaveFailed));
            }
            Err(_) => {
                self.clients.fault();
                return Err(Failure::Unknown);
            }
        };
        job.publication(
            publication.saved.effect,
            publication.saved.cleanup_incomplete,
        )
        .map_err(|_| Failure::Unknown)?;
        if publication.published {
            let slot = self.fresh_slot(pane.clone(), workspace);
            self.slots.insert(pane.id, slot);
        }
        if publication.saved.effect == sodashitsu_persist::TargetEffect::Unknown {
            return Err(Failure::Unknown);
        }
        if !publication.published
            || publication.saved.result.is_err()
            || publication.saved.cleanup_incomplete
        {
            return Err(Failure::Code(ErrorCode::TaskSaveFailed));
        }
        job.check().map_err(|error| rejected(job, error))?;
        let prepared = job.revalidate(prepared).await.map_err(Failure::Code)?;
        let remaining = job.remaining().map_err(|error| rejected(job, error))?;
        let resources = tokio::time::timeout(
            remaining,
            owner::prepare_start(self.spawns.clone(), self.render_budget.clone()),
        )
        .await
        .map_err(|_| Failure::Code(ErrorCode::TaskCancelled))?
        .map_err(|error| rejected(job, error))?;
        // Actual current Authority/instance/cancel/deadline commit is after all waits.
        #[cfg(all(test, target_os = "linux"))]
        job.before_commit().await;
        job.commit(run.id).map_err(|error| rejected(job, error))?;
        #[cfg(all(test, target_os = "linux"))]
        job.after_commit().await;
        let (cwd, shell) = pane
            .content
            .terminal()
            .ok_or(Failure::Code(ErrorCode::TaskInternal))?;
        let activated = resources
            .activate(
                SpawnSpec {
                    program: shell.into(),
                    args: vec![],
                    cwd: cwd.into(),
                    env: self.run_environment(
                        job.environment().map_err(|error| rejected(job, error))?,
                        pane.id,
                        &run,
                    ),
                    geometry: Geometry::default(),
                },
                self.files.clone(),
                Some(prepared.into_launch()),
            )
            .await;
        let handle = match activated {
            Ok(handle) => handle,
            Err(Error::OutcomeUnknown) => {
                self.clients.fault();
                return Err(Failure::Unknown);
            }
            Err(_) => return Err(Failure::Code(ErrorCode::TaskSpawnFailed)),
        };
        let Some(slot) = self.slots.get_mut(&pane.id) else {
            let mut handle = handle;
            handle.stop();
            if handle.finish().await.is_err() {
                self.clients.fault();
            }
            return Err(Failure::Unknown);
        };
        slot.install(run, handle);
        Ok(())
    }
}
