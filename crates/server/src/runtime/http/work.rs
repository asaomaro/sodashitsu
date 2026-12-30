//! Readonly inspection over the actual native session.
use super::*;
#[cfg(target_os = "linux")]
use crate::runtime::Error;
use crate::runtime::{caller::CallerGrant, files::Failure};
use axum::{extract::DefaultBodyLimit, http::Method};
#[cfg(target_os = "linux")]
use sodashitsu_protocol::work_binding as bindings;
use sodashitsu_work_inspection::{self as core, limits};

#[cfg(target_os = "linux")]
mod extension_operator;
#[cfg(target_os = "linux")]
mod machine_launch;
#[cfg(target_os = "linux")]
mod machine_operator;
#[cfg(target_os = "linux")]
mod memory;
#[cfg(target_os = "linux")]
mod operator;

#[cfg(target_os = "linux")]
const BINDING: &str = "/api/v1/work/binding";

pub(super) fn routes() -> Router<Arc<Shared>> {
    let router = Router::new()
        .route("/api/v1/work/inspect", post(inspect))
        .route("/api/v1/work/read", post(read))
        .layer(DefaultBodyLimit::max(limits::SMALL_BYTES));
    #[cfg(target_os = "linux")]
    let router = router
        .route(
            BINDING,
            post(binding).layer(DefaultBodyLimit::max(bindings::HTTP_BYTES)),
        )
        .route(
            memory::PATH,
            post(memory::execute).layer(DefaultBodyLimit::max(memory::BODY_BYTES)),
        )
        .route(
            operator::PATH,
            post(operator::execute).layer(DefaultBodyLimit::max(operator::MAX_BODY_BYTES)),
        )
        .route(
            extension_operator::PATH,
            post(extension_operator::execute)
                .layer(DefaultBodyLimit::max(extension_operator::BODY_BYTES)),
        )
        .route(
            machine_operator::PATH,
            post(machine_operator::list).layer(DefaultBodyLimit::max(machine_operator::BODY_BYTES)),
        )
        .route(
            machine_launch::PATH,
            post(machine_launch::execute).layer(DefaultBodyLimit::max(machine_launch::BODY_BYTES)),
        );
    router
}
fn known(path: &str) -> bool {
    #[cfg(target_os = "linux")]
    if matches!(
        path,
        BINDING
            | memory::PATH
            | operator::PATH
            | extension_operator::PATH
            | machine_operator::PATH
            | machine_launch::PATH
    ) {
        return true;
    }
    matches!(path, "/api/v1/work/inspect" | "/api/v1/work/read")
}
fn namespace(path: &str) -> bool {
    if matches!(
        path,
        "/api/v1/work/export/start"
            | "/api/v1/work/import/start"
            | "/api/v1/work/import/chunk"
            | "/api/v1/work/import/finish"
            | "/api/v1/work/agent-requests"
            | "/api/v1/work/agent-launch"
            | "/api/v1/work/agent-reject"
            | "/api/v1/work/agent/claim"
            | "/api/v1/work/agent/poll"
            | "/api/v1/work/agent/finish"
            | "/api/v1/work/file-transfer"
            | "/api/v1/work/agent-terminal"
    ) || path.starts_with("/api/v1/work/export/read/")
    {
        return false;
    }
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
    #[cfg(target_os = "linux")]
    if matches!(
        request.uri().path(),
        BINDING
            | memory::PATH
            | operator::PATH
            | extension_operator::PATH
            | machine_operator::PATH
            | machine_launch::PATH
    ) && shared.actor.is_some()
    {
        return Some(error(Failure::NotFound));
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
    #[cfg(target_os = "linux")]
    if request.uri().path() == memory::PATH {
        if let Err(reason) = input(request.headers(), shared).and_then(|caller| {
            if caller.session().is_bridge() {
                Err(Failure::Unauthorized)
            } else {
                Ok(caller)
            }
        }) {
            return Some(error(reason));
        }
    }
    None
}
pub(super) fn reserve_body(
    _request: &Request,
    _shared: &Shared,
) -> Result<Option<tokio::sync::OwnedSemaphorePermit>, Response> {
    #[cfg(target_os = "linux")]
    if _request.uri().path() == memory::PATH {
        return _shared
            .work_memory_body
            .clone()
            .try_acquire_owned()
            .map(Some)
            .map_err(|_| error(Failure::Busy));
    }
    Ok(None)
}
pub(super) fn body_limit(request: &Request) -> Option<usize> {
    #[cfg(target_os = "linux")]
    if request.uri().path() == BINDING {
        return Some(bindings::HTTP_BYTES);
    }
    #[cfg(target_os = "linux")]
    if request.uri().path() == memory::PATH {
        return Some(memory::BODY_BYTES);
    }
    #[cfg(target_os = "linux")]
    if request.uri().path() == operator::PATH {
        return Some(operator::MAX_BODY_BYTES);
    }
    #[cfg(target_os = "linux")]
    if request.uri().path() == extension_operator::PATH {
        return Some(extension_operator::BODY_BYTES);
    }
    #[cfg(target_os = "linux")]
    if request.uri().path() == machine_operator::PATH {
        return Some(machine_operator::BODY_BYTES);
    }
    #[cfg(target_os = "linux")]
    if request.uri().path() == machine_launch::PATH {
        return Some(machine_launch::BODY_BYTES);
    }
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
    #[cfg(target_os = "linux")]
    if response
        .extensions()
        .get::<memory::LimitResponse>()
        .is_some()
    {
        return Some(memory::limit());
    }
    #[cfg(target_os = "linux")]
    if response
        .extensions()
        .get::<BindingOutcomeUnknown>()
        .is_some()
    {
        return Some(binding_error(Error::OutcomeUnknown));
    }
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

#[cfg(target_os = "linux")]
#[derive(Clone, Copy)]
struct BindingOutcomeUnknown;

#[cfg(target_os = "linux")]
fn binding_error(reason: Error) -> Response {
    let failure = match reason {
        Error::Unauthorized => Failure::Unauthorized,
        Error::NotFound => Failure::NotFound,
        Error::InvalidInput => Failure::Invalid,
        Error::Conflict => Failure::Changed,
        Error::Busy => Failure::Busy,
        Error::Closed => Failure::Cancelled,
        Error::Unsupported => Failure::Unsupported,
        Error::Unavailable => Failure::Timeout,
        Error::InvalidState | Error::Persistence | Error::StateInUse => Failure::Io,
        Error::OutcomeUnknown => {
            let mut response = (
                StatusCode::SERVICE_UNAVAILABLE,
                Json(json!({"error":{"code":"work_binding_outcome_unknown"}})),
            )
                .into_response();
            response.extensions_mut().insert(BindingOutcomeUnknown);
            return response;
        }
        _ => Failure::Internal,
    };
    error(failure)
}

#[cfg(target_os = "linux")]
async fn binding(State(shared): State<Arc<Shared>>, headers: HeaderMap, body: Bytes) -> Response {
    if shared.actor.is_some() {
        return error(Failure::NotFound);
    }
    let caller = match input(&headers, &shared) {
        Ok(caller) => caller,
        Err(reason) => return error(reason),
    };
    let Some(request) = bindings::NormalRequest::parse(&body) else {
        return error(Failure::Invalid);
    };
    match shared.work_binding.execute_normal(caller, request).await {
        Ok(body) => (
            [
                (header::CONTENT_TYPE, "application/json"),
                (header::CACHE_CONTROL, "no-store"),
            ],
            body,
        )
            .into_response(),
        Err(reason) => binding_error(reason),
    }
}
#[cfg(all(test, target_os = "linux"))]
mod tests;
