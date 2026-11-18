//! Readonly inspection over the actual native session.
use super::*;
use crate::runtime::{caller::CallerGrant, files::Failure};
use axum::{extract::DefaultBodyLimit, http::Method};
use sodashitsu_work_inspection::{self as core, limits};

pub(super) fn routes() -> Router<Arc<Shared>> {
    Router::new()
        .route("/api/v1/work/inspect", post(inspect))
        .route("/api/v1/work/read", post(read))
        .layer(DefaultBodyLimit::max(limits::SMALL_BYTES))
}
fn known(path: &str) -> bool {
    matches!(path, "/api/v1/work/inspect" | "/api/v1/work/read")
}
fn namespace(path: &str) -> bool {
    path == "/api/v1/work" || path.starts_with("/api/v1/work/")
}
fn caller(headers: &HeaderMap, shared: &Shared) -> Result<CallerGrant, Failure> {
    shared
        .work
        .caller(session(headers, shared).ok_or(Failure::Unauthorized)?)
}
pub(super) fn preflight(request: &Request, shared: &Shared) -> Option<Response> {
    if !namespace(request.uri().path()) {
        return None;
    }
    if let Err(failure) = caller(request.headers(), shared) {
        return Some(error(failure));
    }
    if !known(request.uri().path()) {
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
    known(request.uri().path()).then_some(limits::SMALL_BYTES)
}
fn input(headers: &HeaderMap, shared: &Shared) -> Result<CallerGrant, Failure> {
    let caller = caller(headers, shared)?;
    if single(headers, "content-type").and_then(|v| v.split(';').next()) != Some("application/json")
    {
        return Err(Failure::Invalid);
    }
    Ok(caller)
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
#[derive(Clone, Copy)]
struct WorkFailure(Failure);
pub(super) fn sanitize(response: &Response) -> Option<Response> {
    response
        .extensions()
        .get::<WorkFailure>()
        .map(|failure| error(failure.0))
}
fn error_parts(reason: Failure) -> (StatusCode, &'static str) {
    match reason {
        Failure::Unauthorized => (StatusCode::UNAUTHORIZED, "authentication_required"),
        Failure::NotFound => (StatusCode::NOT_FOUND, "work_not_found"),
        Failure::Invalid => (StatusCode::BAD_REQUEST, "work_invalid"),
        Failure::Stale => (StatusCode::CONFLICT, "work_stale"),
        Failure::Busy => (StatusCode::TOO_MANY_REQUESTS, "work_busy"),
        Failure::Timeout => (StatusCode::GATEWAY_TIMEOUT, "work_timeout"),
        Failure::Cancelled => (StatusCode::SERVICE_UNAVAILABLE, "work_cancelled"),
        Failure::Changed => (StatusCode::CONFLICT, "work_changed"),
        Failure::Unsupported => (StatusCode::CONFLICT, "work_unsupported"),
        Failure::Io => (StatusCode::SERVICE_UNAVAILABLE, "work_io"),
        Failure::Internal => (StatusCode::SERVICE_UNAVAILABLE, "work_internal"),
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
    response.extensions_mut().insert(WorkFailure(reason));
    response
}
async fn inspect(State(shared): State<Arc<Shared>>, headers: HeaderMap, body: Bytes) -> Response {
    response(
        async {
            let caller = input(&headers, &shared)?;
            let request = core::InspectRequest::parse(&body).map_err(invalid)?;
            let result = shared.work.inspect(caller, request).await?;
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
            let result = shared.work.read(caller, request).await?;
            encoded(result.encode())
        }
        .await,
    )
}
#[cfg(all(test, target_os = "linux"))]
mod tests;
