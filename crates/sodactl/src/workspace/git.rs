use super::*;
use sodashitsu_workspace_files as f;
use std::collections::BTreeMap;

pub(super) enum Action {
    Status(Id),
    History(Id),
    Show(Id, f::GitObjectId, Option<f::FilePath>),
    Diff(Id, f::GitDiffMode, Option<f::FilePath>),
}
impl Action {
    pub(super) fn workspace(&self) -> Id {
        match self {
            Self::Status(id) | Self::History(id) | Self::Show(id, ..) | Self::Diff(id, ..) => *id,
        }
    }
}
pub(super) fn parse(
    kind: &str,
    o: &mut BTreeMap<&str, &OsString>,
    flag: bool,
) -> Result<Action, Failure> {
    let id = parse_id(o.remove("--workspace").ok_or_else(syntax)?)?;
    let path = o
        .remove("--path")
        .map(|v| text(v).and_then(|s| f::FilePath::parse(&s).map_err(|_| syntax())))
        .transpose()?;
    Ok(match kind {
        "status" if path.is_none() => Action::Status(id),
        "history" if path.is_none() => Action::History(id),
        "show" => Action::Show(
            id,
            f::GitObjectId::parse(&text(o.remove("--commit").ok_or_else(syntax)?)?)
                .map_err(|_| syntax())?,
            path,
        ),
        "diff" => Action::Diff(
            id,
            if flag {
                f::GitDiffMode::Staged
            } else {
                f::GitDiffMode::Unstaged
            },
            path,
        ),
        _ => return Err(syntax()),
    })
}
fn invalid() -> Error {
    Error::new(
        "InvalidResponse",
        "Git response could not be verified",
        "unknown",
    )
}
fn checked<T>(v: f::Result<T>) -> Result<T, Error> {
    v.map_err(|_| syntax().into())
}
pub(super) async fn execute(server: &Server, action: Action) -> Result<Value, Error> {
    let id = action.workspace();
    execute_inner(server, action).await.map_err(|mut e| {
        e.workspace = Some(id);
        e
    })
}
async fn execute_inner(server: &Server, action: Action) -> Result<Value, Error> {
    let id = action.workspace();
    let file_id = f::Id::parse(&id.to_string()).map_err(|_| syntax())?;
    let (route, body) = match &action {
        Action::Status(_) => (
            "api/v1/files/git-status",
            checked(checked(f::ScopeRequest::new(file_id))?.encode())?,
        ),
        Action::History(_) => (
            "api/v1/files/git-history",
            checked(checked(f::ScopeRequest::new(file_id))?.encode())?,
        ),
        Action::Show(_, commit, path) => (
            "api/v1/files/git-commit-diff",
            checked(
                checked(f::GitCommitDiffRequest::new(
                    file_id,
                    commit.clone(),
                    path.clone(),
                ))?
                .encode(),
            )?,
        ),
        Action::Diff(_, mode, path) => (
            "api/v1/files/git-worktree-diff",
            checked(
                checked(f::GitWorktreeDiffRequest::new(file_id, *mode, path.clone()))?.encode(),
            )?,
        ),
    };
    let bytes = super::files::post(
        server,
        route,
        body,
        sodashitsu_protocol::git_history::REPLY_BYTES,
    )
    .await?;
    validate(&bytes, &action, file_id)
}
fn validate(bytes: &[u8], action: &Action, file_id: f::Id) -> Result<Value, Error> {
    let mut value = sodashitsu_protocol::json::parse(
        bytes,
        sodashitsu_protocol::json::Limits {
            input_bytes: sodashitsu_protocol::git_history::REPLY_BYTES,
            output_bytes: sodashitsu_protocol::git_history::REPLY_BYTES,
            max_depth: 6,
            max_nodes: 65536,
        },
    )
    .map_err(|_| invalid())?;
    let original = value.clone();
    let map = value.as_object_mut().ok_or_else(invalid)?;
    if map.remove("version") != Some(json!(1)) || map.remove("workspace_id") != Some(json!(file_id))
    {
        return Err(invalid());
    }
    match &action {
        Action::Status(_) => {
            f::git_worktree::Changes::from_value(&value).map_err(|_| invalid())?;
        }
        Action::History(_) => {
            sodashitsu_protocol::git_history::History::from_value(&value).map_err(|_| invalid())?;
        }
        Action::Show(_, commit, _) => {
            if map.remove("commit_id") != Some(json!(commit.as_str())) {
                return Err(invalid());
            }
            sodashitsu_protocol::git_diff::CommitDiff::from_value(&value).map_err(|_| invalid())?;
        }
        Action::Diff(_, mode, path) => {
            if map.remove("mode") != Some(json!(mode)) {
                return Err(invalid());
            }
            let diff = f::git_worktree::WorktreeDiff::from_value(&value).map_err(|_| invalid())?;
            if !diff.valid_for(*mode, path.as_ref()) {
                return Err(invalid());
            }
        }
    }
    Ok(original)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn replies_must_match_workspace_commit_and_mode() {
        let id = Id::parse("11111111-1111-4111-8111-111111111111").unwrap();
        let file_id = f::Id::parse(&id.to_string()).unwrap();
        let commit = f::GitObjectId::parse(&"a".repeat(40)).unwrap();
        let show = Action::Show(
            id,
            commit.clone(),
            Some(f::FilePath::parse("src/a").unwrap()),
        );
        let body = json!({"version":1,"workspace_id":file_id,"commit_id":commit.as_str(),"status":"diff","patch":""});
        assert!(validate(body.to_string().as_bytes(), &show, file_id).is_ok());
        let mut wrong = body.clone();
        wrong["commit_id"] = json!("b".repeat(40));
        assert!(validate(wrong.to_string().as_bytes(), &show, file_id).is_err());
        wrong = body.clone();
        wrong["workspace_id"] = json!("22222222-2222-4222-8222-222222222222");
        assert!(validate(wrong.to_string().as_bytes(), &show, file_id).is_err());
        let diff = Action::Diff(id, f::GitDiffMode::Staged, None);
        let body = json!({"version":1,"workspace_id":file_id,"mode":"staged","status":"untracked","patch":""});
        assert!(validate(body.to_string().as_bytes(), &diff, file_id).is_err());
    }
}
