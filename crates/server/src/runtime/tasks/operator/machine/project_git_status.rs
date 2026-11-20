use super::{Actor, Broker, Result, project_read::SCAN_FINAL_RESERVE};
use crate::runtime::git_history;
use sodashitsu_tasks::machine_operator::project_git_status::{Reply, Request};
use std::sync::Arc;

impl Broker {
    #[cfg(test)]
    pub(in crate::runtime) fn operator_file_slots_for_test(&self) -> usize {
        self.operator_io.slots.available_permits()
    }

    pub(in crate::runtime) async fn machine_project_git_status(
        self: &Arc<Self>,
        actor: &Actor,
        git: &Arc<git_history::Broker>,
        request: &Request,
    ) -> Result<Reply> {
        let query = request.query;
        let access = self.project_file_access(
            actor,
            query.workspace_id,
            query.request_id,
            query.run_id,
            &request.claim,
        )?;
        let process = git.reserve_project_status()?;
        let (changes, binding) = self
            .observe_operator_project(
                &access,
                SCAN_FINAL_RESERVE,
                move |context, root, expected| process.read(context, root, expected),
            )
            .await?;
        self.in_project_file_access(
            access,
            move |context, pinned| binding.verify(context, pinned),
            move |_, _, _, _| Ok(Reply::new(query, changes)),
        )
        .await
    }
}
