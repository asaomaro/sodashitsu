//! Browser worktree operations, serialized by the existing pane owner.
use super::State;
use crate::{
    auth::Secret,
    runtime::{
        git_history::{self, CheckoutEffect, CheckoutRejection, ForkUnavailable},
        lifecycle::ConnectionGrant,
    },
};
use sodashitsu_protocol::worktree_management::{Entry, Rejection, Reply, Request};
use std::{
    sync::Arc,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

impl State {
    pub(super) async fn manage_worktree(
        &mut self,
        request: Request,
        secret: Secret,
        grant: ConnectionGrant,
        broker: Arc<git_history::Broker>,
    ) -> crate::runtime::Result<serde_json::Value> {
        let reply = self
            .manage_worktree_inner(request, &secret, &grant, broker)
            .await;
        serde_json::to_value(reply).map_err(|_| crate::runtime::Error::Internal)
    }
    async fn manage_worktree_inner(
        &mut self,
        request: Request,
        secret: &Secret,
        grant: &ConnectionGrant,
        broker: Arc<git_history::Broker>,
    ) -> Reply {
        let reject = |code| Reply::Rejected { code };
        if !self.auth.verify_normal_session(secret) || grant.check_session(secret).is_err() {
            return reject(Rejection::Unauthorized);
        }
        let workspace_id = match &request {
            Request::List { workspace_id }
            | Request::Preview { workspace_id, .. }
            | Request::Create { workspace_id, .. }
            | Request::Remove { workspace_id, .. } => *workspace_id,
        };
        let document = match self.current() {
            Ok(document) => document,
            Err(_) => return reject(Rejection::Unavailable),
        };
        let target = match self
            .worktree_targets(&document)
            .into_iter()
            .find(|target| target.origin.workspace == workspace_id)
        {
            Some(target) => target,
            None => return reject(Rejection::TargetChanged),
        };
        let deadline = Instant::now() + Duration::from_secs(12);
        let directory = target.directory(deadline);
        let expected = directory.clone();
        let current_grant = grant.clone();
        let current = Arc::new(move || {
            current_grant.check().is_ok()
                && Instant::now() < deadline
                && target.directory(deadline) == expected
        });
        let path_string = |path: std::path::PathBuf| path.into_os_string().into_string().ok();
        let result = match request {
            Request::List { .. } | Request::Preview { .. } => {
                let branch = match request {
                    Request::Preview { branch, .. } => Some(branch),
                    _ => None,
                };
                let seed = SystemTime::now()
                    .duration_since(UNIX_EPOCH)
                    .unwrap_or_default()
                    .as_millis() as u64;
                match broker
                    .inspect_workspace_worktrees(
                        directory.0,
                        self.files.directory().to_owned(),
                        branch.clone(),
                        seed,
                        deadline,
                        current.clone(),
                    )
                    .await
                {
                    Ok((inventory, preview)) => {
                        if !current() || !self.auth.verify_normal_session(secret) {
                            return reject(Rejection::Unauthorized);
                        }
                        if let Some(branch) = branch {
                            match preview {
                                Some(Ok(details)) => match (
                                    details.target_path.and_then(path_string),
                                    details.checkout_revision,
                                ) {
                                    (Some(path), Some(revision)) => Reply::Previewed {
                                        workspace_id,
                                        branch,
                                        path,
                                        revision,
                                    },
                                    _ => reject(Rejection::Unavailable),
                                },
                                Some(Err(ForkUnavailable::NoHead)) => reject(Rejection::NoHead),
                                Some(Err(
                                    ForkUnavailable::InvalidBranch
                                    | ForkUnavailable::BranchNameConflict,
                                )) => reject(Rejection::BranchInvalid),
                                Some(Err(ForkUnavailable::NotGitRepository)) => {
                                    reject(Rejection::NotRepository)
                                }
                                _ => reject(Rejection::Unavailable),
                            }
                        } else {
                            match path_string(inventory.worktree_root) {
                                Some(worktree_root) => Reply::Listed {
                                    workspace_id,
                                    worktree_root,
                                    repo_name: inventory.repo_name,
                                    suggested_branch: inventory.suggested_branch,
                                    entries: inventory
                                        .entries
                                        .into_iter()
                                        .map(|item| Entry {
                                            path: item.path,
                                            branch: item.branch,
                                        })
                                        .collect(),
                                    revision: inventory.revision,
                                },
                                None => reject(Rejection::Unavailable),
                            }
                        }
                    }
                    Err(git_history::Failure::NotFile) => reject(Rejection::NotRepository),
                    Err(git_history::Failure::Changed) => reject(Rejection::TargetChanged),
                    Err(_) => reject(Rejection::Unavailable),
                }
            }
            Request::Create {
                branch,
                expected_revision,
                ..
            } => {
                match broker
                    .create_workspace_worktree(
                        directory.0,
                        self.files.clone(),
                        branch,
                        expected_revision,
                        deadline,
                        current.clone(),
                    )
                    .await
                {
                    Ok(CheckoutEffect::Created(location)) => {
                        match path_string(location.path.clone()) {
                            Some(path) if current() && self.auth.verify_normal_session(secret) => {
                                Reply::Created { workspace_id, path }
                            }
                            path => Reply::OutcomeUnknown { path },
                        }
                    }
                    Ok(CheckoutEffect::Rejected(CheckoutRejection::Checkout(reason))) => {
                        let code = match reason {
                            git_history::CheckoutReason::Changed => Rejection::TargetChanged,
                            git_history::CheckoutReason::BranchExists => Rejection::BranchInUse,
                            git_history::CheckoutReason::TargetOccupied => {
                                Rejection::TargetOccupied
                            }
                            git_history::CheckoutReason::RepositoryBusy => Rejection::Busy,
                        };
                        reject(code)
                    }
                    Ok(CheckoutEffect::Rejected(CheckoutRejection::Inspection(reason))) => {
                        reject(match reason {
                            ForkUnavailable::NoHead => Rejection::NoHead,
                            ForkUnavailable::InvalidBranch
                            | ForkUnavailable::BranchNameConflict => Rejection::BranchInvalid,
                            ForkUnavailable::NotGitRepository => Rejection::NotRepository,
                            _ => Rejection::Unavailable,
                        })
                    }
                    Ok(CheckoutEffect::NotStarted(_)) => reject(Rejection::TargetChanged),
                    Ok(CheckoutEffect::Unconfirmed(path)) => Reply::OutcomeUnknown {
                        path: path_string(path),
                    },
                    Err(git_history::Failure::Changed) => reject(Rejection::TargetChanged),
                    Err(_) => reject(Rejection::Unavailable),
                }
            }
            Request::Remove { .. } => reject(Rejection::Unavailable),
        };
        result
    }
}
