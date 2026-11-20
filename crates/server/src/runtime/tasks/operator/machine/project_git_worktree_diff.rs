use super::{Actor, Broker, Error, Result, project_read::SCAN_FINAL_RESERVE};
use crate::runtime::git_history;
use sodashitsu_tasks::machine_operator::project_git_worktree_diff::{Reply, Request};
use std::sync::Arc;

impl Broker {
    pub(in crate::runtime) async fn machine_project_git_worktree_diff(
        self: &Arc<Self>,
        actor: &Actor,
        git: &Arc<git_history::Broker>,
        request: &Request,
    ) -> Result<Reply> {
        let query = request.query.clone();
        let access = self.project_file_access(
            actor,
            query.workspace_id,
            query.request_id,
            query.run_id,
            &request.claim,
        )?;
        let process = git.reserve_project_git()?;
        let path = query.path.clone();
        let mode = query.mode;
        let (diff, binding) = self
            .observe_operator_project(
                &access,
                SCAN_FINAL_RESERVE,
                move |context, root, expected| {
                    process.worktree_diff(context, root, expected, mode, path.as_ref())
                },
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
            move |_, _, _, _| Reply::new(query, diff).map_err(|_| Error::Internal),
        )
        .await
    }
}
