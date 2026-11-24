use super::State;
use crate::{
    auth::Secret,
    runtime::{Error, caller::CallerGrant},
};
use sodashitsu_domain::{Direction, Edit, EditOutcome};
use sodashitsu_protocol::pane_invocation::{Failure, Operation, Request, SplitDirection, Target};
use tokio::time::Instant;

impl State {
    pub(super) async fn split_current(
        &mut self,
        request: Request,
        deadline: Instant,
    ) -> Result<Target, Failure> {
        let Operation::Split { direction, session } = &request.operation else {
            return Err(Failure::InvalidRequest);
        };
        let secret = Secret::parse(session).map_err(|_| Failure::Unauthorized)?;
        let caller = CallerGrant::new(self.auth.clone(), self.clients.clone(), secret)
            .map_err(|_| Failure::Unauthorized)?;
        let source = self.invocation_slot(&request)?;
        let (cwd, shell) = source
            .pane
            .content
            .terminal()
            .map(|(cwd, shell)| (cwd.to_owned(), shell.to_owned()))
            .ok_or(Failure::StalePane)?;
        let document = self.current().map_err(failure)?;
        let pane_id = request.target.pane_id;
        let workspace_id = Self::workspace_for_pane(&document, pane_id).map_err(failure)?;
        let cwd = document
            .snapshot()
            .workspaces
            .iter()
            .find(|workspace| workspace.id == workspace_id)
            .and_then(|workspace| workspace.project_dir.clone())
            .unwrap_or(cwd);
        let direction = match direction {
            SplitDirection::Right => Direction::Right,
            SplitDirection::Down => Direction::Down,
        };
        let change = Self::plan_edit(
            &document,
            Edit::SplitPane {
                pane_id,
                direction,
                ratio: 0.5,
                cwd,
                shell,
            },
        )
        .map_err(failure)?;
        let EditOutcome::Split { pane_id, .. } = change.outcome else {
            return Err(Failure::Unavailable);
        };
        if Instant::now() >= deadline {
            return Err(Failure::Unavailable);
        }
        caller.check().map_err(failure)?;
        self.invocation_slot(&request)?;
        self.apply_change(document, change).await.map_err(failure)?;
        let slot = self
            .slots
            .get_mut(&pane_id)
            .ok_or(Failure::OutcomeUnknown)?;
        let run_id = slot.run_id.ok_or(Failure::OutcomeUnknown)?;
        slot.lineage_parent = Some(request.target);
        Ok(Target { pane_id, run_id })
    }
}

fn failure(error: Error) -> Failure {
    match error {
        Error::Unauthorized => Failure::Unauthorized,
        Error::InvalidInput => Failure::InvalidRequest,
        Error::NotFound => Failure::StalePane,
        Error::Conflict => Failure::Conflict,
        Error::Busy => Failure::Busy,
        Error::OutcomeUnknown | Error::ShutdownIncomplete => Failure::OutcomeUnknown,
        _ => Failure::Unavailable,
    }
}
