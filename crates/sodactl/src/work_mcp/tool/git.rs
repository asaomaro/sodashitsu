use crate::project_read::GitObservation;
use serde::{Deserialize, Deserializer};
use serde_json::Value;
use sodashitsu_workspace_files::{
    FilePath, GitDiffMode, GitObjectId, pane_git_commit_diff, pane_git_worktree_diff,
};

#[derive(Deserialize)]
#[serde(tag = "action", rename_all = "snake_case", deny_unknown_fields)]
enum Arguments {
    Status {},
    History {},
    Diff {
        #[serde(default)]
        staged: bool,
        #[serde(default, deserialize_with = "specified_path")]
        path: Option<FilePath>,
    },
    Show {
        commit_id: GitObjectId,
        #[serde(default, deserialize_with = "specified_path")]
        path: Option<FilePath>,
    },
}

fn specified_path<'de, D: Deserializer<'de>>(value: D) -> Result<Option<FilePath>, D::Error> {
    FilePath::deserialize(value).map(Some)
}

pub(super) fn parse(value: Value) -> Option<GitObservation> {
    Some(match serde_json::from_value(value).ok()? {
        Arguments::Status {} => GitObservation::Status,
        Arguments::History {} => GitObservation::History,
        Arguments::Diff { staged, path } => {
            let mode = if staged {
                GitDiffMode::Staged
            } else {
                GitDiffMode::Unstaged
            };
            GitObservation::WorktreeDiff(pane_git_worktree_diff::Selection { mode, path })
        }
        Arguments::Show { commit_id, path } => {
            GitObservation::CommitDiff(pane_git_commit_diff::Selection { commit_id, path })
        }
    })
}
