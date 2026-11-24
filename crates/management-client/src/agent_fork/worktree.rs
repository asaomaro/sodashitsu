//! Worktree planning and one guarded start over normal management transport.
use super::{Location, Start, Unavailable, id, tag};
use crate::{CallError, Method, Socket};
use serde::{Deserialize, Deserializer, de::DeserializeOwned};
use serde_json::{Value, json};
use tokio::{
    io::{AsyncRead, AsyncWrite},
    time::Instant,
};
use uuid::Uuid;

#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GitReason {
    NotGitRepository,
    NoHead,
    InvalidBranch,
    BranchNameConflict,
    GitUnavailable,
    GitReadFailed,
    Changed,
    BranchExists,
    TargetOccupied,
    RepositoryBusy,
}

#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(untagged)]
pub enum PreviewReason {
    Agent(Unavailable),
    Git(GitReason),
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GitPreview<Flag = bool, Field = String> {
    pub repo_root: String,
    pub repo_name: String,
    pub suggested_branch: String,
    pub branch_exists: Flag,
    pub target_path: Field,
    pub target_occupied: Flag,
    #[serde(deserialize_with = "nullable_count")]
    pub dirty_count: Option<usize>,
    checkout_revision: Field,
}

fn nullable_count<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Option<usize>, D::Error> {
    Option::deserialize(deserializer)
}

#[derive(Debug, Deserialize)]
#[serde(tag = "status", rename_all = "snake_case", deny_unknown_fields)]
pub enum Preview<Git = GitPreview> {
    Available {
        session_head: String,
        #[serde(deserialize_with = "id")]
        preview_id: Uuid,
        git: Git,
    },
    Unavailable {
        #[serde(deserialize_with = "tag")]
        reason: PreviewReason,
    },
}

pub type Suggestion = Preview<GitPreview<(), ()>>;

impl Preview {
    fn decode(raw: Value) -> Option<Self> {
        Self::decode_with(raw, |git| {
            valid_path(&git.target_path) && valid_revision(&git.checkout_revision)
        })
    }
}

impl<Flag: DeserializeOwned, Field: DeserializeOwned> Preview<GitPreview<Flag, Field>> {
    fn decode_with(
        raw: Value,
        checked: impl FnOnce(&GitPreview<Flag, Field>) -> bool,
    ) -> Option<Self> {
        let preview: Self = serde_json::from_value(raw).ok()?;
        if matches!(
            preview,
            Self::Unavailable {
                reason: PreviewReason::Git(
                    GitReason::Changed
                        | GitReason::BranchExists
                        | GitReason::TargetOccupied
                        | GitReason::RepositoryBusy
                )
            }
        ) {
            return None;
        }
        if let Self::Available {
            session_head, git, ..
        } = &preview
            && (!valid_path(&git.repo_root)
                || !valid_branch(&git.suggested_branch)
                || git.repo_name.is_empty()
                || git.repo_name.len() > 255
                || git.repo_name.contains(['\0', '/'])
                || !checked(git)
                || session_head.len() != 8
                || !session_head
                    .bytes()
                    .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte)))
        {
            return None;
        }
        Some(preview)
    }
}

#[derive(Debug, Deserialize)]
#[serde(tag = "status", rename_all = "snake_case", deny_unknown_fields)]
pub enum Receipt {
    Unavailable {
        #[serde(deserialize_with = "tag")]
        reason: Unavailable,
    },
    CheckoutRejected {
        #[serde(deserialize_with = "tag")]
        reason: GitReason,
    },
    CheckoutUnconfirmed {
        #[serde(deserialize_with = "id")]
        operation_id: Uuid,
        worktree_path: String,
    },
    CheckoutNotStarted {
        #[serde(deserialize_with = "id")]
        operation_id: Uuid,
        worktree_path: String,
    },
    CheckoutCreated {
        #[serde(deserialize_with = "id")]
        operation_id: Uuid,
        worktree_path: String,
        fork: Start,
    },
}

impl Receipt {
    fn decode(raw: Value, origin: Location, planned_path: &str) -> Option<Self> {
        let receipt: Self = serde_json::from_value(raw).ok()?;
        let (id, path, fork) = match &receipt {
            Self::Unavailable { .. } | Self::CheckoutRejected { .. } => return Some(receipt),
            Self::CheckoutUnconfirmed {
                operation_id,
                worktree_path,
            }
            | Self::CheckoutNotStarted {
                operation_id,
                worktree_path,
            } => (*operation_id, worktree_path, None),
            Self::CheckoutCreated {
                operation_id,
                worktree_path,
                fork,
            } => (*operation_id, worktree_path, Some(fork)),
        };
        let origin = [origin.workspace_id, origin.pane_id, origin.run_id];
        if origin.contains(&id) || !valid_path(path) || path != planned_path {
            return None;
        }
        if let Some((nested_id, child)) = fork.and_then(Start::identity)
            && (nested_id != id
                || child.is_some_and(|child| {
                    !child.valid()
                        || [child.workspace_id, child.pane_id, child.run_id]
                            .iter()
                            .any(|child_id| *child_id == id || origin.contains(child_id))
                }))
        {
            return None;
        }
        Some(receipt)
    }
}

pub fn valid_branch(branch: &str) -> bool {
    !branch.is_empty() && branch.len() <= 128 && !branch.starts_with('-') && !branch.contains('\0')
}

fn valid_path(path: &str) -> bool {
    // The server is Linux even for a management client running on Windows.
    path.starts_with('/') && path.len() <= 4096 && !path.contains('\0')
}

fn valid_revision(revision: &str) -> bool {
    revision.len() == 43
        && revision
            .bytes()
            .last()
            .is_some_and(|last| b"AEIMQUYcgkosw048".contains(&last))
        && revision
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_'))
}

pub async fn preview<Io: AsyncRead + AsyncWrite + Unpin>(
    socket: &mut Socket<Io>,
    source: Location,
    branch: &str,
    deadline: Instant,
) -> Result<Preview, CallError> {
    if !source.valid() || !valid_branch(branch) {
        return Err(CallError::Unsent);
    }
    let mut params = json!(source);
    params["branch"] = json!(branch);
    let reply = socket
        .call(Method::AgentForkWorktreePreview, params, deadline)
        .await?;
    Preview::decode(reply).ok_or(CallError::InvalidReply)
}

pub async fn suggest<Io: AsyncRead + AsyncWrite + Unpin>(
    socket: &mut Socket<Io>,
    source: Location,
    deadline: Instant,
) -> Result<Suggestion, CallError> {
    if !source.valid() {
        return Err(CallError::Unsent);
    }
    let reply = socket
        .call(Method::AgentForkWorktreePreview, json!(source), deadline)
        .await?;
    Suggestion::decode_with(reply, |_| true).ok_or(CallError::InvalidReply)
}

pub struct StartOptions {
    pub first_notice: bool,
    pub send_by: Instant,
    pub reply_by: Instant,
}

pub async fn start<Io: AsyncRead + AsyncWrite + Unpin>(
    socket: &mut Socket<Io>,
    source: Location,
    branch: &str,
    preview_id: Uuid,
    git: GitPreview,
    options: StartOptions,
) -> Result<Receipt, CallError> {
    if !source.valid()
        || !valid_branch(branch)
        || preview_id.is_nil()
        || git.branch_exists
        || git.target_occupied
    {
        return Err(CallError::Unsent);
    }
    socket.check_before_send()?;
    let mut params = json!(source);
    params["branch"] = json!(branch);
    params["preview_id"] = json!(preview_id);
    params["checkout_revision"] = json!(git.checkout_revision);
    if options.first_notice {
        params["first_notice"] = json!(true);
    }
    let reply = socket
        .call_with_start(
            Method::AgentForkWorktreeStart,
            params,
            options.send_by,
            options.reply_by,
        )
        .await?
        .ok_or(CallError::Unsent)?;
    Receipt::decode(reply, source, &git.target_path).ok_or(CallError::InvalidReply)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_paths_revision_and_all_worktree_child_ids() {
        let id = Uuid::from_u128;
        let origin = Location::new(id(1), id(2), id(3)).unwrap();
        let path = "/instance/worktrees/repo/branch";
        let mut preview = json!({
            "status":"available","session_head":"1234abcd","preview_id":id(7),
            "git":{
                "repo_root":"/repo","repo_name":"repo","suggested_branch":"worktree/idea",
                "branch_exists":false,"target_path":path,"target_occupied":false,"dirty_count":null,
                "checkout_revision":"A".repeat(43),
            },
        });
        assert!(Preview::decode(preview.clone()).is_some());
        assert!(Suggestion::decode_with(preview.clone(), |_| true).is_none());
        let mut suggestion = preview.clone();
        for field in [
            "branch_exists",
            "target_path",
            "target_occupied",
            "checkout_revision",
        ] {
            suggestion["git"][field] = Value::Null;
        }
        assert!(Suggestion::decode_with(suggestion.clone(), |_| true).is_some());
        assert!(Preview::decode(suggestion.clone()).is_none());
        suggestion["git"]
            .as_object_mut()
            .unwrap()
            .remove("target_path");
        assert!(Suggestion::decode_with(suggestion, |_| true).is_none());
        preview["git"]["checkout_revision"] = json!("B".repeat(43));
        assert!(Preview::decode(preview).is_none());
        for reason in ["git_unavailable", "reported_agent_changed"] {
            assert!(Preview::decode(json!({"status":"unavailable","reason":reason})).is_some());
        }
        for reason in [
            "changed",
            "branch_exists",
            "target_occupied",
            "repository_busy",
        ] {
            assert!(Preview::decode(json!({"status":"unavailable","reason":reason})).is_none());
            assert!(
                Receipt::decode(
                    json!({"status":"checkout_rejected","reason":reason}),
                    origin,
                    path,
                )
                .is_some()
            );
        }
        assert!(
            Preview::decode(json!({
                "status":"unavailable", "reason": {"git_unavailable":null}
            }))
            .is_none()
        );
        let child = Location::new(id(4), id(5), id(6)).unwrap();
        let mut receipt = json!({
            "status":"checkout_created","operation_id":id(8),"worktree_path":path,
            "fork":{"status":"launched","operation_id":id(8),"child":child},
        });
        assert!(Receipt::decode(receipt.clone(), origin, path).is_some());
        assert!(Receipt::decode(receipt.clone(), origin, "/another/worktree").is_none());
        receipt["fork"]["child"]["workspace_id"] = json!(id(1));
        assert!(Receipt::decode(receipt.clone(), origin, path).is_none());
        receipt["fork"]["child"]["workspace_id"] = json!(id(4));
        receipt["fork"]["operation_id"] = json!(id(9));
        assert!(Receipt::decode(receipt, origin, path).is_none());
        for status in ["checkout_not_started", "checkout_unconfirmed"] {
            assert!(
                Receipt::decode(
                    json!({
                        "status":status,"operation_id":id(8),"worktree_path":path,
                    }),
                    origin,
                    path
                )
                .is_some()
            );
        }
    }
}
