use super::{Actor, Broker, Error, PathBuf, Reply, Result, authorize, verifier};
use sodashitsu_tasks::machine_operator::project_read as wire;
use sodashitsu_workspace_files::{self as workspace, FilePath};
use std::{sync::Arc, time::Instant};

impl Broker {
    pub(super) async fn read_operator_project_file(
        self: &Arc<Self>,
        actor: &Actor,
        request: &wire::Request,
    ) -> Result<Reply> {
        let deadline = Instant::now() + wire::IO_TIMEOUT;
        let query = &request.query;
        let claim = verifier(&request.claim);
        let check =
            self.operator_project_check(actor, query.workspace_id, query.request_id, |record| {
                record.check_claim(actor, &claim)?;
                record.check_launched_run(query.run_id)
            })?;
        let path = FilePath::parse(query.path.as_str()).map_err(read_error)?;
        let root = PathBuf::from(&check.target.binding.project);
        let broker = self.clone();
        let reading = check.clone();
        let text = self
            .operator_io_for(
                deadline.saturating_duration_since(Instant::now()),
                move |context| {
                    let read = workspace::read_scoped_bounded(
                        context,
                        &root,
                        &reading.project,
                        &path,
                        wire::TEXT_BYTES,
                    );
                    #[cfg(test)]
                    broker.pause_operator_observation();
                    let outcome = match read {
                        Ok(data) => Ok(data.text),
                        Err(workspace::Error::Stale) => broker
                            .retire_observed_projects(&[reading], None)
                            .and(Err(Error::Conflict)),
                        Err(error) => Err(read_error(error)),
                    };
                    Ok(outcome)
                },
            )
            .await
            .map_err(|_| Error::Unavailable)??;
        let actor = actor.clone();
        let run = query.run_id;
        let reply = wire::Reply::new(query.clone(), String::from(text).into_boxed_str())
            .map_err(|_| Error::Internal)?;
        let reply = self
            .in_current_operator_project(
                check,
                Error::Conflict,
                deadline.saturating_duration_since(Instant::now()),
                move |broker, check, records| {
                    authorize(&actor)?;
                    let record = records
                        .operators
                        .get_mut(&check.id)
                        .ok_or(Error::NotFound)?;
                    if !check.matches(record) || record.expires <= broker.now() {
                        return Err(Error::NotFound);
                    }
                    record.retire_actor();
                    record.check_claim(&actor, &claim)?;
                    record.check_launched_run(run)?;
                    Ok(Reply::ProjectRead(reply))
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
            publish_before(Instant::now() + wire::IO_TIMEOUT, "within limit"),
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
