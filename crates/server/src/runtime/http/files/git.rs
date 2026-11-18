use super::*;
use crate::runtime::git_history::{self, Failure as GitFailure};

pub(super) const PATH: &str = "/api/v1/files/git-history";
pub(super) const BODY_BYTES: usize = 1024;

pub(super) fn grant(headers: &HeaderMap, shared: &Shared) -> Result<CallerGrant, Failure> {
    if shared.actor.is_some() {
        return Err(Failure::NotFound);
    }
    let caller = caller(headers, shared)?;
    if caller.session().is_bridge() {
        return Err(Failure::Unauthorized);
    }
    Ok(caller)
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

pub(super) async fn history(
    State(shared): State<Arc<Shared>>,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    let deadline = git_history::deadline();
    let result = async {
        let caller = grant(&headers, &shared).map_err(GitFailure::Scope)?;
        json_input(&headers).map_err(GitFailure::Scope)?;
        let request =
            core::ScopeRequest::parse(&body).map_err(|_| GitFailure::Scope(Failure::Invalid))?;
        let reply = shared
            .git_history
            .execute(caller, request, deadline)
            .await?;
        Ok(([(header::CONTENT_TYPE, "application/json")], reply).into_response())
    }
    .await;
    result.unwrap_or_else(git_error)
}

#[cfg(test)]
mod tests;
