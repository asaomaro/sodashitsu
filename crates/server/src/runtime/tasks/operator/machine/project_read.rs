use super::{
    Actor, Broker, Error, PathBuf, ProjectCheck, Record, Records, Reply, Result, authorize,
    verifier,
};
use sodashitsu_persist::{file::ParentDir, operation::Context};
use sodashitsu_tasks::{
    Id,
    machine_operator::{
        Claim, project_list as list, project_read as read, project_search as search,
    },
};
use sodashitsu_workspace_files::{self as workspace, FilePath, ProjectInstance};
use std::{
    path::Path,
    sync::Arc,
    time::{Duration, Instant},
};

pub(super) const SCAN_FINAL_RESERVE: Duration = Duration::from_millis(250);

#[derive(Clone)]
pub(super) struct ProjectAccess {
    pub(super) check: ProjectCheck,
    actor: Actor,
    run: Id,
    proof: [u8; 32],
    pub(super) deadline: Instant,
}

impl ProjectAccess {
    pub(super) fn current_record<'a>(
        &self,
        broker: &Broker,
        records: &'a mut Records,
    ) -> Result<&'a mut Record> {
        authorize(&self.actor)?;
        let record = records
            .operators
            .get_mut(&self.check.id)
            .ok_or(Error::NotFound)?;
        if !self.check.matches(record) || record.expires <= broker.now() {
            return Err(Error::NotFound);
        }
        record.retire_actor();
        record.check_claim(&self.actor, &self.proof)?;
        record.check_launched_run(self.run)?;
        Ok(record)
    }
}

impl Broker {
    pub(super) fn project_file_access(
        &self,
        actor: &Actor,
        workspace: Id,
        request: Id,
        run: Id,
        claim: &Claim,
    ) -> Result<ProjectAccess> {
        let deadline = Instant::now() + read::IO_TIMEOUT;
        let proof = verifier(claim);
        let check = self.operator_project_check(actor, workspace, request, |record| {
            record.check_claim(actor, &proof)?;
            record.check_launched_run(run)
        })?;
        Ok(ProjectAccess {
            check,
            actor: actor.clone(),
            run,
            proof,
            deadline,
        })
    }

    pub(super) async fn read_operator_project_file(
        self: &Arc<Self>,
        actor: &Actor,
        request: &read::Request,
    ) -> Result<Reply> {
        let query = &request.query;
        let access = self.project_file_access(
            actor,
            query.workspace_id,
            query.request_id,
            query.run_id,
            &request.claim,
        )?;
        let path = FilePath::parse(query.path.as_str()).map_err(read_error)?;
        let text = self
            .observe_operator_file(access, move |context, root, project| {
                workspace::read_scoped_bounded(context, root, project, &path, read::TEXT_BYTES)
                    .map(|data| String::from(data.text).into_boxed_str())
            })
            .await?;
        read::Reply::new(query.clone(), text)
            .map(Reply::ProjectRead)
            .map_err(|_| Error::Internal)
    }

    pub(super) async fn list_operator_project_directory(
        self: &Arc<Self>,
        actor: &Actor,
        request: &list::Request,
    ) -> Result<Reply> {
        let query = &request.query;
        let access = self.project_file_access(
            actor,
            query.workspace_id,
            query.request_id,
            query.run_id,
            &request.claim,
        )?;
        let cutoff = access.deadline - SCAN_FINAL_RESERVE;
        let path = query.path.clone();
        let listing = self
            .observe_operator_file(access, move |context, root, project| {
                workspace::list_scoped(context, root, project, path.relative(), cutoff)
            })
            .await?;
        list::Reply::new(query.clone(), listing)
            .map(Reply::ProjectList)
            .map_err(|_| Error::Internal)
    }

    pub(super) async fn search_operator_project_files(
        self: &Arc<Self>,
        actor: &Actor,
        request: &search::Request,
    ) -> Result<Reply> {
        let query = &request.query;
        let access = self.project_file_access(
            actor,
            query.workspace_id,
            query.request_id,
            query.run_id,
            &request.claim,
        )?;
        let cutoff = access.deadline - SCAN_FINAL_RESERVE;
        let filter = query.filter.clone();
        let results = self
            .observe_operator_file(access, move |context, root, project| {
                workspace::search_scoped(
                    context,
                    root,
                    project,
                    filter.path(),
                    filter.query(),
                    filter.mode(),
                    filter.case_sensitive(),
                    cutoff,
                )
            })
            .await?;
        search::Reply::new(query.clone(), results)
            .map(Reply::ProjectSearch)
            .map_err(|_| Error::Internal)
    }

    async fn observe_operator_file<T: Send + 'static>(
        self: &Arc<Self>,
        access: ProjectAccess,
        observe: impl FnOnce(&Context, &Path, &ProjectInstance) -> workspace::Result<T> + Send + 'static,
    ) -> Result<T> {
        self.observe_and_publish_operator_file(
            access,
            Duration::ZERO,
            observe,
            |_, _, _, _, result| Ok(result),
        )
        .await
    }

    pub(super) async fn observe_and_publish_operator_file<T: Send + 'static, R: Send + 'static>(
        self: &Arc<Self>,
        access: ProjectAccess,
        publish_reserve: Duration,
        observe: impl FnOnce(&Context, &Path, &ProjectInstance) -> workspace::Result<T> + Send + 'static,
        publish: impl FnOnce(&Broker, &ProjectAccess, &mut Records, &Path, T) -> Result<R>
        + Send
        + 'static,
    ) -> Result<R> {
        let result = self
            .observe_operator_project(&access, publish_reserve, observe)
            .await?;
        self.in_project_file_access(
            access,
            |_, _| Ok(()),
            move |broker, check, records, canonical_root| {
                publish(broker, check, records, canonical_root, result)
            },
        )
        .await
    }

    pub(super) async fn observe_operator_project<T: Send + 'static>(
        self: &Arc<Self>,
        access: &ProjectAccess,
        publish_reserve: Duration,
        observe: impl FnOnce(&Context, &Path, &ProjectInstance) -> workspace::Result<T> + Send + 'static,
    ) -> Result<T> {
        let root = PathBuf::from(&access.check.target.binding.project);
        let broker = self.clone();
        let reading = access.check.clone();
        self.operator_io_for(
            (access.deadline - publish_reserve).saturating_duration_since(Instant::now()),
            move |context| {
                let read = observe(context, &root, &reading.project);
                #[cfg(test)]
                broker.pause_operator_observation();
                let outcome = match read {
                    Ok(data) => Ok(data),
                    Err(workspace::Error::Stale) => broker
                        .retire_observed_projects(&[reading], None)
                        .and(Err(Error::Conflict)),
                    Err(error) => Err(read_error(error)),
                };
                Ok(outcome)
            },
        )
        .await
        .map_err(|_| Error::Unavailable)?
    }

    pub(super) async fn in_project_file_access<T: Send + 'static>(
        self: &Arc<Self>,
        access: ProjectAccess,
        verify: impl FnOnce(&Context, &ParentDir<'_>) -> Result<()> + Send + 'static,
        publish: impl FnOnce(&Broker, &ProjectAccess, &mut Records, &Path) -> Result<T> + Send + 'static,
    ) -> Result<T> {
        self.publish_project_file_access(
            access,
            super::super::ProjectVerification::InRecord(verify),
            publish,
        )
        .await
    }

    pub(super) async fn publish_project_file_access<T: Send + 'static>(
        self: &Arc<Self>,
        access: ProjectAccess,
        verify: super::super::ProjectVerification<
            impl FnOnce(&Context, &ParentDir<'_>) -> Result<()> + Send + 'static,
        >,
        publish: impl FnOnce(&Broker, &ProjectAccess, &mut Records, &Path) -> Result<T> + Send + 'static,
    ) -> Result<T> {
        let deadline = access.deadline;
        let reply = self
            .in_current_operator_project(
                access.check.clone(),
                Error::Conflict,
                deadline.saturating_duration_since(Instant::now()),
                verify,
                move |broker, _, records, canonical_root| {
                    access.current_record(broker, records)?;
                    publish(broker, &access, records, canonical_root)
                },
            )
            .await?;
        publish_before(deadline, reply)
    }
}

fn publish_before<T>(deadline: Instant, reply: T) -> Result<T> {
    if Instant::now() >= deadline {
        return Err(Error::Unavailable);
    }
    Ok(reply)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn operator_project_read_publication_rejects_a_finished_but_late_response() {
        assert_eq!(
            publish_before(Instant::now(), "late"),
            Err(Error::Unavailable)
        );
        assert_eq!(
            publish_before(Instant::now() + read::IO_TIMEOUT, "within limit"),
            Ok("within limit")
        );
    }
}

fn read_error(error: workspace::Error) -> Error {
    match error {
        workspace::Error::Invalid | workspace::Error::Unsupported => Error::InvalidInput,
        workspace::Error::Limit => Error::ResourceLimit,
        workspace::Error::Changed | workspace::Error::Stale => Error::Conflict,
        workspace::Error::NotFound => Error::NotFound,
        workspace::Error::Busy => Error::Busy,
        _ => Error::Unavailable,
    }
}
