use super::*;
use crate::runtime::git_history::{self, Failure as GitFailure};

pub(super) const PATH: &str = "/api/v1/files/git-history";
pub(super) const GRAPH_PATH: &str = "/api/v1/files/git-graph";
pub(super) const DIFF_PATH: &str = "/api/v1/files/git-commit-diff";
pub(super) const STATUS_PATH: &str = "/api/v1/files/git-status";
pub(super) const WORKTREE_DIFF_PATH: &str = "/api/v1/files/git-worktree-diff";

pub(in crate::runtime) fn body_limit(path: &str) -> Option<usize> {
    match path {
        PATH | GRAPH_PATH | STATUS_PATH => Some(1024),
        DIFF_PATH | WORKTREE_DIFF_PATH => Some(limits::SMALL_BYTES),
        _ => None,
    }
}

pub(super) fn grant(headers: &HeaderMap, shared: &Shared) -> Result<git_history::Owner, Failure> {
    let caller = caller(headers, shared)?;
    match &shared.actor {
        Some(actor)
            if caller.session().is_bridge()
                && actor.downgrade().owns_terminal_session(&caller.session())
                && actor.current() =>
        {
            Ok(git_history::Owner::Bridge {
                caller,
                actor: actor.downgrade(),
            })
        }
        None if !caller.session().is_bridge() => Ok(git_history::Owner::Local(caller)),
        _ => Err(Failure::Unauthorized),
    }
}

fn git_error(reason: GitFailure) -> Response {
    let (status, code) = match reason {
        GitFailure::Scope(reason) => return error(reason),
        GitFailure::NotFile => (StatusCode::CONFLICT, "git_path_not_file"),
        GitFailure::Unsupported => (StatusCode::CONFLICT, "git_unsupported"),
        GitFailure::Changed => (StatusCode::CONFLICT, "git_changed"),
        GitFailure::Limit => (StatusCode::PAYLOAD_TOO_LARGE, "git_limit"),
        GitFailure::Cancelled => (StatusCode::SERVICE_UNAVAILABLE, "git_cancelled"),
        GitFailure::Failed => (StatusCode::SERVICE_UNAVAILABLE, "git_failed"),
        GitFailure::MissingGit => (StatusCode::SERVICE_UNAVAILABLE, "git_unavailable"),
        GitFailure::Cleanup => (StatusCode::SERVICE_UNAVAILABLE, "git_failed"),
    };
    let mut reply = (status, Json(json!({ "error": { "code": code } }))).into_response();
    reply.extensions_mut().insert(reason);
    reply
}

pub(super) fn sanitize(reply: &Response) -> Option<Response> {
    reply
        .extensions()
        .get::<GitFailure>()
        .map(|reason| git_error(*reason))
}

fn request_owner(headers: &HeaderMap, shared: &Shared) -> Result<git_history::Owner, GitFailure> {
    let caller = grant(headers, shared).map_err(GitFailure::Scope)?;
    json_input(headers).map_err(GitFailure::Scope)?;
    Ok(caller)
}

fn output(result: Result<String, GitFailure>) -> Response {
    match result {
        Ok(body) => ([(header::CONTENT_TYPE, "application/json")], body).into_response(),
        Err(reason) => git_error(reason),
    }
}

pub(super) async fn history(
    State(shared): State<Arc<Shared>>,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    let deadline = git_history::deadline();
    output(
        async {
            let caller = request_owner(&headers, &shared)?;
            let request = core::ScopeRequest::parse(&body)
                .map_err(|_| GitFailure::Scope(Failure::Invalid))?;
            shared.git_history.execute(caller, request, deadline).await
        }
        .await,
    )
}

pub(super) async fn graph(
    State(shared): State<Arc<Shared>>,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    let deadline = git_history::deadline();
    output(
        async {
            let caller = request_owner(&headers, &shared)?;
            let request = core::ScopeRequest::parse(&body)
                .map_err(|_| GitFailure::Scope(Failure::Invalid))?;
            shared.git_history.graph(caller, request, deadline).await
        }
        .await,
    )
}

pub(super) async fn commit_diff(
    State(shared): State<Arc<Shared>>,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    let deadline = git_history::deadline();
    output(
        async {
            let caller = request_owner(&headers, &shared)?;
            let request = core::GitCommitDiffRequest::parse(&body)
                .map_err(|_| GitFailure::Scope(Failure::Invalid))?;
            shared
                .git_history
                .commit_diff(caller, request, deadline)
                .await
        }
        .await,
    )
}

pub(super) async fn changes(
    State(shared): State<Arc<Shared>>,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    let deadline = git_history::deadline();
    output(
        async {
            let caller = request_owner(&headers, &shared)?;
            let request = core::ScopeRequest::parse(&body)
                .map_err(|_| GitFailure::Scope(Failure::Invalid))?;
            shared.git_history.changes(caller, request, deadline).await
        }
        .await,
    )
}

pub(super) async fn worktree_diff(
    State(shared): State<Arc<Shared>>,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    let deadline = git_history::deadline();
    output(
        async {
            let caller = request_owner(&headers, &shared)?;
            let request = core::GitWorktreeDiffRequest::parse(&body)
                .map_err(|_| GitFailure::Scope(Failure::Invalid))?;
            shared
                .git_history
                .worktree_diff(caller, request, deadline)
                .await
        }
        .await,
    )
}

#[cfg(test)]
mod tests;

// Shared by the bridge response validator; exact status/code pairs only.
pub(in crate::runtime) fn known_git_error(status: StatusCode, code: &str) -> bool {
    matches!(
        (status, code),
        (
            StatusCode::CONFLICT,
            "git_path_not_file" | "git_unsupported" | "git_changed"
        ) | (StatusCode::PAYLOAD_TOO_LARGE, "git_limit")
            | (
                StatusCode::SERVICE_UNAVAILABLE,
                "git_cancelled" | "git_failed" | "git_unavailable"
            )
    )
}
