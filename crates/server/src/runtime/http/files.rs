//! Native session API. No synthetic GUI/WS grant; IDs are never authority.
use super::*;
use crate::runtime::{caller::CallerGrant, files::Failure};
use axum::{extract::DefaultBodyLimit, http::Method};
use sodashitsu_workspace_files::{self as core, limits};

#[cfg(target_os = "linux")]
pub(in crate::runtime) mod git;

pub(super) fn routes() -> Router<Arc<Shared>> {
    let routes = Router::new()
        .route("/api/v1/files/scope", post(scope))
        .route("/api/v1/files/list", post(list))
        .route("/api/v1/files/read", post(read))
        .route("/api/v1/files/search", post(search))
        .route("/api/v1/files/save", post(save))
        .route("/api/v1/files/status", post(status));
    #[cfg(target_os = "linux")]
    let routes = routes
        .route(git::PATH, post(git::history))
        .route(git::GRAPH_PATH, post(git::graph))
        .route(git::DIFF_PATH, post(git::commit_diff))
        .route(git::STATUS_PATH, post(git::changes))
        .route(git::WORKTREE_DIFF_PATH, post(git::worktree_diff));
    routes.layer(DefaultBodyLimit::max(limits::LARGE_BYTES))
}
fn known_file(path: &str) -> bool {
    matches!(
        path,
        "/api/v1/files/scope"
            | "/api/v1/files/list"
            | "/api/v1/files/read"
            | "/api/v1/files/search"
            | "/api/v1/files/save"
            | "/api/v1/files/status"
    )
}
fn namespace(path: &str) -> bool {
    path == "/api/v1/files" || path.starts_with("/api/v1/files/")
}
fn caller(headers: &HeaderMap, shared: &Shared) -> Result<CallerGrant, Failure> {
    shared
        .workspace_files
        .caller(session(headers, shared).ok_or(Failure::Unauthorized)?)
}
#[cfg(target_os = "linux")]
fn git_history_owner(caller: CallerGrant) -> crate::runtime::git_history::Owner {
    caller.into()
}
pub(super) fn preflight(request: &Request, shared: &Shared) -> Option<Response> {
    let path = request.uri().path();
    if !namespace(path) {
        return None;
    }
    #[cfg(target_os = "linux")]
    let (is_git, owner) = if git::body_limit(path).is_some() {
        (true, git::grant(request.headers(), shared))
    } else {
        (
            false,
            caller(request.headers(), shared).map(git_history_owner),
        )
    };
    #[cfg(not(target_os = "linux"))]
    let (is_git, owner) = (false, caller(request.headers(), shared));
    if let Err(failure) = owner {
        return Some(error(failure));
    }
    if !is_git && !known_file(path) {
        return Some(error(Failure::NotFound));
    }
    if request.method() != Method::POST {
        let mut response = failure(StatusCode::METHOD_NOT_ALLOWED);
        response
            .headers_mut()
            .insert(header::ALLOW, "POST".parse().unwrap());
        return Some(response);
    }
    None
}
pub(super) fn body_limit(request: &Request) -> Option<usize> {
    let path = request.uri().path();
    #[cfg(target_os = "linux")]
    if let Some(limit) = git::body_limit(path) {
        return Some(limit);
    }
    known_file(path).then_some(if path == "/api/v1/files/save" {
        limits::LARGE_BYTES
    } else {
        limits::SMALL_BYTES
    })
}
fn input(headers: &HeaderMap, shared: &Shared) -> Result<CallerGrant, Failure> {
    let caller = caller(headers, shared)?;
    json_input(headers)?;
    Ok(caller)
}
fn json_input(headers: &HeaderMap) -> Result<(), Failure> {
    if single(headers, "content-type").and_then(|v| v.split(';').next()) != Some("application/json")
    {
        return Err(Failure::Invalid);
    }
    Ok(())
}
fn invalid(_: core::Error) -> Failure {
    Failure::Invalid
}
fn encoded(bytes: core::Result<Vec<u8>>) -> Result<Response, Failure> {
    let bytes = bytes.map_err(|_| Failure::Internal)?;
    Ok(([(header::CONTENT_TYPE, "application/json")], bytes).into_response())
}
fn response(result: Result<Response, Failure>) -> Response {
    result.unwrap_or_else(error)
}
pub(super) fn sanitize(response: &Response) -> Option<Response> {
    #[cfg(target_os = "linux")]
    if let Some(reply) = git::sanitize(response) {
        return Some(reply);
    }
    response
        .extensions()
        .get::<Failure>()
        .map(|failure| error(*failure))
}
fn error_parts(reason: Failure) -> (StatusCode, &'static str) {
    match reason {
        Failure::Unauthorized => (StatusCode::UNAUTHORIZED, "authentication_required"),
        Failure::NotFound => (StatusCode::NOT_FOUND, "file_not_found"),
        Failure::Invalid => (StatusCode::BAD_REQUEST, "file_invalid"),
        Failure::Stale => (StatusCode::CONFLICT, "file_stale"),
        Failure::Busy => (StatusCode::TOO_MANY_REQUESTS, "file_busy"),
        Failure::Timeout => (StatusCode::GATEWAY_TIMEOUT, "file_timeout"),
        Failure::Cancelled => (StatusCode::SERVICE_UNAVAILABLE, "file_cancelled"),
        Failure::Changed => (StatusCode::CONFLICT, "file_changed"),
        Failure::Unsupported => (StatusCode::CONFLICT, "file_unsupported"),
        Failure::Io => (StatusCode::SERVICE_UNAVAILABLE, "file_io"),
        Failure::Internal => (StatusCode::SERVICE_UNAVAILABLE, "file_internal"),
    }
}
#[cfg(target_os = "linux")]
pub(super) fn known_bridge_error(status: StatusCode, code: &str) -> bool {
    [
        Failure::Unauthorized,
        Failure::NotFound,
        Failure::Invalid,
        Failure::Stale,
        Failure::Busy,
        Failure::Timeout,
        Failure::Cancelled,
        Failure::Changed,
        Failure::Unsupported,
        Failure::Io,
        Failure::Internal,
    ]
    .into_iter()
    .any(|reason| {
        let (expected_status, expected_code) = error_parts(reason);
        status == expected_status && code == expected_code
    })
}
fn error(reason: Failure) -> Response {
    let (status, code) = error_parts(reason);
    let mut response = (status, Json(json!({"error":{"code":code}}))).into_response();
    response.extensions_mut().insert(reason);
    response
}
async fn scope(State(shared): State<Arc<Shared>>, headers: HeaderMap, body: Bytes) -> Response {
    response(
        async {
            let caller = input(&headers, &shared)?;
            let request = core::ScopeRequest::parse(&body).map_err(invalid)?;
            let result = shared.workspace_files.scope(caller, request).await?;
            encoded(result.encode())
        }
        .await,
    )
}
async fn list(State(shared): State<Arc<Shared>>, headers: HeaderMap, body: Bytes) -> Response {
    response(
        async {
            let caller = input(&headers, &shared)?;
            let request = core::ListRequest::parse(&body).map_err(invalid)?;
            let result = shared.workspace_files.list(caller, request).await?;
            encoded(result.encode())
        }
        .await,
    )
}
async fn read(State(shared): State<Arc<Shared>>, headers: HeaderMap, body: Bytes) -> Response {
    response(
        async {
            let caller = input(&headers, &shared)?;
            let request = core::ReadRequest::parse(&body).map_err(invalid)?;
            let result = shared.workspace_files.read(caller, request).await?;
            encoded(result.encode())
        }
        .await,
    )
}
async fn search(State(shared): State<Arc<Shared>>, headers: HeaderMap, body: Bytes) -> Response {
    response(
        async {
            let caller = input(&headers, &shared)?;
            let request = core::SearchRequest::parse(&body).map_err(invalid)?;
            let result = shared.workspace_files.search(caller, request).await?;
            encoded(result.encode())
        }
        .await,
    )
}
async fn save(State(shared): State<Arc<Shared>>, headers: HeaderMap, body: Bytes) -> Response {
    response((|| {
        let caller = input(&headers, &shared)?;
        let request = core::SaveRequest::parse(&body).map_err(invalid)?;
        encoded(shared.workspace_files.save(caller, request)?.encode())
    })())
}
async fn status(State(shared): State<Arc<Shared>>, headers: HeaderMap, body: Bytes) -> Response {
    response((|| {
        let caller = input(&headers, &shared)?;
        let request = core::StatusRequest::parse(&body).map_err(invalid)?;
        encoded(shared.workspace_files.status(&caller, request)?.encode())
    })())
}

#[cfg(all(test, target_os = "linux"))]
mod tests;
