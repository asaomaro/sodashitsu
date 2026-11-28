//! Authenticated, bounded Git observations. Dropping a future cancels its read.
use super::{Endpoint, Error};
use http_body_util::{BodyExt, Full};
use hyper::{StatusCode, body::Bytes, header};
use serde_json::{Value, json};
use sodashitsu_protocol::{
    git_diff::CommitDiff,
    git_history::{History, REPLY_BYTES},
    json::{self as wire, Limits},
};
use sodashitsu_workspace_files::{
    FilePath, GitDiffMode, GitObjectId, Id,
    git_worktree::{Changes, WorktreeDiff},
};
use std::time::Duration;

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum GitError {
    Unavailable,
    Protocol,
    Rejected(String),
}

fn parse(
    bytes: &[u8],
    workspace: Id,
    extra: Option<(&str, &str)>,
    depth: usize,
    nodes: usize,
) -> Result<Value, GitError> {
    let mut value = wire::parse(
        bytes,
        Limits {
            input_bytes: REPLY_BYTES,
            output_bytes: REPLY_BYTES,
            max_depth: depth,
            max_nodes: nodes,
        },
    )
    .map_err(|_| GitError::Protocol)?;
    let map = value.as_object_mut().ok_or(GitError::Protocol)?;
    if map.remove("version") != Some(json!(1))
        || map.remove("workspace_id") != Some(json!(workspace))
    {
        return Err(GitError::Protocol);
    }
    if let Some((key, expected)) = extra {
        if map.remove(key) != Some(json!(expected)) {
            return Err(GitError::Protocol);
        }
    }
    Ok(value)
}
fn rejection(status: StatusCode, bytes: &[u8]) -> Result<GitError, GitError> {
    let v = wire::parse(
        bytes,
        Limits {
            input_bytes: 16384,
            output_bytes: 16384,
            max_depth: 3,
            max_nodes: 16,
        },
    )
    .map_err(|_| GitError::Protocol)?;
    let map = v
        .as_object()
        .filter(|v| v.len() == 1)
        .ok_or(GitError::Protocol)?;
    let e = map
        .get("error")
        .and_then(Value::as_object)
        .filter(|v| v.len() == 1)
        .ok_or(GitError::Protocol)?;
    let code = e
        .get("code")
        .and_then(Value::as_str)
        .ok_or(GitError::Protocol)?;
    let allowed = match status.as_u16() {
        400 => &["file_invalid"][..],
        401 => &["authentication_required"],
        403 => &["origin_or_host_rejected"],
        404 => &["file_not_found", "not_found"],
        405 => &["method_not_allowed"],
        409 => &[
            "file_stale",
            "file_changed",
            "file_unsupported",
            "git_path_not_file",
            "git_unsupported",
            "git_changed",
        ],
        413 => &["input_limit", "git_limit"],
        429 => &["file_busy"],
        503 => &[
            "file_cancelled",
            "file_io",
            "file_internal",
            "unavailable",
            "git_cancelled",
            "git_failed",
            "git_unavailable",
        ],
        504 => &["file_timeout", "deadline"],
        _ => &[],
    };
    if !allowed.contains(&code) {
        return Err(GitError::Protocol);
    }
    Ok(GitError::Rejected(code.to_owned()))
}
fn same_git_run(
    expected: Option<sodashitsu_protocol::pane_invocation::Target>,
    current: Result<sodashitsu_protocol::pane_invocation::Target, Error>,
) -> Result<bool, Error> {
    match current {
        Ok(current) => Ok(Some(current) == expected),
        Err(Error::PaneUnavailable) => Ok(expected.is_none()),
        Err(error) => Err(error),
    }
}
impl Endpoint {
    async fn current_git_run(
        &self,
        pane: uuid::Uuid,
        session: &str,
    ) -> Result<super::Target, Error> {
        let request = self
            .request(&format!("/api/v1/panes/{pane}/status"), session)
            .body(Full::new(Bytes::new()))
            .map_err(|_| Error::Protocol)?;
        let response = self.send(request).await?;
        match response.status() {
            StatusCode::OK => {}
            StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN => return Err(Error::Unauthorized),
            StatusCode::NOT_FOUND => return Err(Error::TabUnavailable),
            _ => return Err(Error::Protocol),
        }
        let bytes = super::bounded_body(response).await?;
        let status: super::Status<'_> = super::decode(&bytes)?;
        if super::parse_id(status.pane_id) != Some(pane) || status._terminal.get() != "null" {
            return Err(Error::Protocol);
        }
        if !matches!(status.status, super::PaneState::Running) {
            return Err(Error::PaneUnavailable);
        }
        let run_id = status
            .run_id
            .and_then(super::parse_id)
            .ok_or(Error::Protocol)?;
        if status.pid.is_none_or(|value| value == 0) {
            return Err(Error::Protocol);
        }
        Ok(super::Target {
            pane_id: pane,
            run_id,
        })
    }
    pub(crate) async fn verify_git_run(
        &self,
        session: &str,
        pane: uuid::Uuid,
        expected: Option<sodashitsu_protocol::pane_invocation::Target>,
    ) -> Result<bool, Error> {
        let current =
            tokio::time::timeout(Duration::from_secs(12), self.current_git_run(pane, session))
                .await
                .map_err(|_| Error::Transport)?;
        same_git_run(expected, current)
    }
    async fn git_read(&self, session: &str, path: &str, body: Value) -> Result<Vec<u8>, GitError> {
        let request = self
            .request(path, session)
            .method(hyper::Method::POST)
            .header(header::CONTENT_TYPE, "application/json")
            .body(Full::new(Bytes::from(body.to_string())))
            .map_err(|_| GitError::Protocol)?;
        tokio::time::timeout(Duration::from_secs(12), async {
            let response = self
                .send(request)
                .await
                .map_err(|_: Error| GitError::Unavailable)?;
            let status = response.status();
            if response
                .headers()
                .get(header::CONTENT_TYPE)
                .and_then(|v| v.to_str().ok())
                .and_then(|v| v.split(';').next())
                != Some("application/json")
            {
                return Err(GitError::Protocol);
            }
            let maximum = if status == StatusCode::OK {
                REPLY_BYTES
            } else {
                16384
            };
            if let Some(length) = response.headers().get(header::CONTENT_LENGTH) {
                if length
                    .to_str()
                    .ok()
                    .and_then(|v| v.parse::<usize>().ok())
                    .is_none_or(|n| n > maximum)
                {
                    return Err(GitError::Protocol);
                }
            }
            let mut body = response.into_body();
            let mut bytes = Vec::new();
            while let Some(frame) = body.frame().await {
                let frame = frame.map_err(|_| GitError::Unavailable)?;
                let data = frame.into_data().map_err(|_| GitError::Protocol)?;
                if bytes.len().saturating_add(data.len()) > maximum {
                    return Err(GitError::Protocol);
                }
                bytes.extend_from_slice(&data);
            }
            if status != StatusCode::OK {
                return Err(rejection(status, &bytes)?);
            }
            Ok(bytes)
        })
        .await
        .map_err(|_| GitError::Unavailable)?
    }
    pub(crate) async fn git_history(
        &self,
        session: &str,
        workspace: Id,
    ) -> Result<History, GitError> {
        let b = self
            .git_read(
                session,
                "/api/v1/files/git-history",
                json!({"workspace_id":workspace}),
            )
            .await?;
        History::from_value(&parse(&b, workspace, None, 6, 65536)?).map_err(|_| GitError::Protocol)
    }
    pub(crate) async fn git_changes(
        &self,
        session: &str,
        workspace: Id,
    ) -> Result<Changes, GitError> {
        let b = self
            .git_read(
                session,
                "/api/v1/files/git-status",
                json!({"workspace_id":workspace}),
            )
            .await?;
        Changes::from_value(&parse(&b, workspace, None, 4, 6016)?).map_err(|_| GitError::Protocol)
    }
    pub(crate) async fn git_commit_diff(
        &self,
        session: &str,
        workspace: Id,
        commit: &GitObjectId,
        path: Option<&FilePath>,
    ) -> Result<CommitDiff, GitError> {
        let b = self
            .git_read(
                session,
                "/api/v1/files/git-commit-diff",
                json!({"workspace_id":workspace,"commit_id":commit,"path":path}),
            )
            .await?;
        CommitDiff::from_value(&parse(
            &b,
            workspace,
            Some(("commit_id", commit.as_str())),
            3,
            16,
        )?)
        .map_err(|_| GitError::Protocol)
    }
    pub(crate) async fn git_worktree_diff(
        &self,
        session: &str,
        workspace: Id,
        mode: GitDiffMode,
        path: Option<&FilePath>,
    ) -> Result<WorktreeDiff, GitError> {
        let b = self
            .git_read(
                session,
                "/api/v1/files/git-worktree-diff",
                json!({"workspace_id":workspace,"mode":mode,"path":path}),
            )
            .await?;
        let name = match mode {
            GitDiffMode::Staged => "staged",
            GitDiffMode::Unstaged => "unstaged",
        };
        let result =
            WorktreeDiff::from_value(&parse(&b, workspace, Some(("mode", name)), 4, 6016)?)
                .map_err(|_| GitError::Protocol)?;
        if !result.valid_for(mode, path) {
            return Err(GitError::Protocol);
        }
        Ok(result)
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn run_identity_and_unavailable_errors_fail_closed() {
        use super::*;
        use sodashitsu_protocol::pane_invocation::Target;
        let pane_id = uuid::Uuid::from_u128(1);
        let old = Target {
            pane_id,
            run_id: uuid::Uuid::from_u128(2),
        };
        let new = Target {
            pane_id,
            run_id: uuid::Uuid::from_u128(3),
        };
        assert!(same_git_run(Some(old), Ok(old)).unwrap());
        assert!(!same_git_run(Some(old), Ok(new)).unwrap());
        assert!(!same_git_run(Some(old), Err(Error::PaneUnavailable)).unwrap());
        assert!(same_git_run(None, Err(Error::PaneUnavailable)).unwrap());
        assert!(!same_git_run(None, Ok(new)).unwrap());
        assert!(same_git_run(None, Err(Error::Unauthorized)).is_err());
        assert!(same_git_run(None, Err(Error::Protocol)).is_err());
        assert!(same_git_run(None, Err(Error::TabUnavailable)).is_err());
        assert!(same_git_run(Some(old), Err(Error::Transport)).is_err());
    }

    use super::*;
    #[test]
    fn envelopes_and_payloads_are_correlated_and_bounded() {
        let workspace = Id::parse("0452ef55-ed70-4f22-9fd7-0c2b457f8f2e").unwrap();
        let commit = "a".repeat(40);
        let body=json!({"version":1,"workspace_id":workspace,"commit_id":commit,"status":"diff","patch":""}).to_string();
        let inner = parse(
            body.as_bytes(),
            workspace,
            Some(("commit_id", &commit)),
            3,
            16,
        )
        .unwrap();
        assert!(matches!(
            CommitDiff::from_value(&inner),
            Ok(CommitDiff::Diff(_))
        ));
        assert!(
            parse(
                body.as_bytes(),
                workspace,
                Some(("commit_id", &"b".repeat(40))),
                3,
                16
            )
            .is_err()
        );
        assert!(
            parse(
                body.replace("\"version\":1", "\"version\":2").as_bytes(),
                workspace,
                Some(("commit_id", &commit)),
                3,
                16
            )
            .is_err()
        );
        assert!(parse(br#"{"version":1,"version":1}"#, workspace, None, 6, 65536).is_err());
        assert!(parse(&vec![b' '; REPLY_BYTES + 1], workspace, None, 6, 65536).is_err());
        let changes=json!({"version":1,"workspace_id":workspace,"status":"changes","files":[{"path":"a","status":"D "},{"path":"a","status":"??"}]}).to_string();
        assert!(
            Changes::from_value(&parse(changes.as_bytes(), workspace, None, 4, 6016).unwrap())
                .is_ok()
        );
        let untracked =
            WorktreeDiff::from_value(&json!({"status":"untracked","patch":"text"})).unwrap();
        assert!(!untracked.valid_for(GitDiffMode::Staged, Some(&FilePath::parse("a").unwrap())));
        assert!(!untracked.valid_for(GitDiffMode::Unstaged, None));
    }
}
