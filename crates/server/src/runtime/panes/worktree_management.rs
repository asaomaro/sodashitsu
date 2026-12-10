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

fn prepare_removal_close(
    document: &sodashitsu_domain::SessionDocument,
    selected: Option<uuid::Uuid>,
) -> Result<Option<sodashitsu_domain::Change>, Rejection> {
    let Some(id) = selected else {
        return Ok(None);
    };
    State::plan_edit(
        document,
        sodashitsu_domain::Edit::CloseWorkspace { workspace_id: id },
    )
    .map(Some)
    .map_err(|error| match error {
        crate::runtime::Error::Conflict | crate::runtime::Error::NotFound => {
            Rejection::TargetChanged
        }
        crate::runtime::Error::InvalidInput => Rejection::InvalidInput,
        crate::runtime::Error::Busy => Rejection::Busy,
        _ => Rejection::Unavailable,
    })
}

impl State {
    fn worktree_removal_revision(
        &self,
        document: &sodashitsu_domain::SessionDocument,
        inventory: &git_history::WorktreeInventory,
    ) -> Option<String> {
        use sha2::{Digest, Sha256};
        let paths: std::collections::HashSet<_> = inventory
            .entries
            .iter()
            .map(|entry| entry.path.as_str())
            .collect();
        let witnesses: Vec<_> = document
            .snapshot()
            .workspaces
            .iter()
            .filter(|workspace| paths.contains(workspace.cwd.as_str()))
            .map(|workspace| {
                let runs: Vec<_> = workspace
                    .tabs
                    .iter()
                    .flat_map(|tab| {
                        tab.panes.iter().map(|pane| {
                            (
                                pane.id,
                                self.slots.get(&pane.id).and_then(|slot| slot.run_id),
                            )
                        })
                    })
                    .collect();
                (workspace, runs)
            })
            .collect();
        let evidence = serde_json::to_vec(&(
            "sodashitsu.worktree_remove.v1",
            &inventory.revision,
            witnesses,
        ))
        .ok()?;
        Some(
            Sha256::digest(evidence)
                .iter()
                .map(|byte| format!("{byte:02x}"))
                .collect(),
        )
    }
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
                            let Some(revision) =
                                self.worktree_removal_revision(&document, &inventory)
                            else {
                                return reject(Rejection::Unavailable);
                            };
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
                                    revision,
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
            Request::Remove {
                path,
                force,
                expected_revision,
                ..
            } => {
                let selected = document
                    .snapshot()
                    .workspaces
                    .iter()
                    .find(|workspace| workspace.cwd == path)
                    .map(|workspace| workspace.id);
                let observed = broker
                    .inspect_workspace_worktrees(
                        directory.0.clone(),
                        self.files.directory().to_owned(),
                        None,
                        0,
                        deadline,
                        current.clone(),
                    )
                    .await;
                let inventory = match observed {
                    Ok((inventory, _)) => inventory,
                    Err(git_history::Failure::Changed) => return reject(Rejection::TargetChanged),
                    Err(_) => return reject(Rejection::Unavailable),
                };
                if self
                    .worktree_removal_revision(&document, &inventory)
                    .as_deref()
                    != Some(expected_revision.as_str())
                {
                    return reject(Rejection::TargetChanged);
                }
                if !current() || !self.auth.verify_normal_session(secret) {
                    return reject(Rejection::Unauthorized);
                }
                // Preflight the exact close before Git has any side effect. In particular,
                // protected app/view bindings must not be discovered only after deletion.
                let close = match prepare_removal_close(&document, selected) {
                    Ok(close) => close,
                    Err(code) => return reject(code),
                };
                let effect = broker
                    .remove_workspace_worktree(
                        directory.0,
                        self.files.directory().to_owned(),
                        path.clone().into(),
                        inventory.revision,
                        force,
                        deadline,
                        current.clone(),
                    )
                    .await;
                match effect {
                    Ok(git_history::WorktreeRemoveEffect::Dirty) => reject(Rejection::Dirty),
                    Ok(git_history::WorktreeRemoveEffect::Locked) => reject(Rejection::Locked),
                    Ok(git_history::WorktreeRemoveEffect::MainWorktree) => {
                        reject(Rejection::MainWorktree)
                    }
                    Ok(git_history::WorktreeRemoveEffect::Unknown) => {
                        Reply::OutcomeUnknown { path: Some(path) }
                    }
                    Ok(git_history::WorktreeRemoveEffect::Removed) => {
                        if let Some(change) = close {
                            if self
                                .apply_change_report(document, change)
                                .await
                                .result
                                .is_err()
                            {
                                return Reply::RemovedCloseUnknown { path };
                            }
                        }
                        if !self.auth.verify_normal_session(secret)
                            || grant.check_session(secret).is_err()
                        {
                            return Reply::OutcomeUnknown { path: Some(path) };
                        }
                        Reply::Removed {
                            workspace_id,
                            closed_workspace_id: selected,
                        }
                    }
                    Err(git_history::Failure::Changed) => reject(Rejection::TargetChanged),
                    Err(git_history::Failure::Scope(crate::runtime::files::Failure::Busy)) => {
                        reject(Rejection::Busy)
                    }
                    Err(git_history::Failure::Scope(
                        crate::runtime::files::Failure::Changed
                        | crate::runtime::files::Failure::Stale
                        | crate::runtime::files::Failure::NotFound,
                    )) => reject(Rejection::TargetChanged),
                    Err(_) => reject(Rejection::Unavailable),
                }
            }
        };
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sodashitsu_domain::{AppBinding, PaneContent, SessionDocument, Snapshot, Workspace};
    #[test]
    fn protected_workspace_close_is_rejected_before_remove() {
        let mut workspace = Workspace::single("/tmp/selected".into(), "/bin/sh".into()).unwrap();
        let id = workspace.id;
        workspace.tabs[0].panes[0].content = PaneContent::App {
            binding: AppBinding {
                id: uuid::Uuid::new_v4(),
                extension_key: "opaque:fixture".into(),
            },
        };
        let mut snapshot = Snapshot::empty(0);
        snapshot.workspaces.push(workspace);
        let doc = SessionDocument::new(snapshot).unwrap();
        assert!(matches!(
            prepare_removal_close(&doc, Some(id)),
            Err(Rejection::TargetChanged)
        ));
        assert!(matches!(prepare_removal_close(&doc, None), Ok(None)));
    }
}
