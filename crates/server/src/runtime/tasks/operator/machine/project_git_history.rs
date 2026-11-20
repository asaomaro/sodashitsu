use super::{Actor, Broker, Result, project_read::SCAN_FINAL_RESERVE};
use crate::runtime::git_history;
use sodashitsu_tasks::machine_operator::project_git_history::{Reply, Request};
use std::sync::Arc;

impl Broker {
    pub(in crate::runtime) async fn machine_project_git_history(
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
        let process = git.reserve_project_git()?;
        let (history, binding) = self
            .observe_operator_project(
                &access,
                SCAN_FINAL_RESERVE,
                move |context, root, expected| process.history(context, root, expected),
            )
            .await?;
        #[cfg(test)]
        let broker = self.clone();
        self.in_project_file_access(
            access,
            move |context, pinned| {
                let verified = binding.verify(context, pinned);
                #[cfg(test)]
                broker.pause_operator_git_metadata();
                verified
            },
            move |_, _, _, _| Ok(Reply::new(query, history)),
        )
        .await
    }
}
