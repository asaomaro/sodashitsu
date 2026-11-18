//! Fixed, readonly agent snapshots over the actual native session and owned pane.
use super::*;
use crate::runtime::{agents::Failure, caller::CallerGrant};
use axum::{extract::DefaultBodyLimit, http::Method};
use sodashitsu_agent_observation::{self as core, limits};

const OBSERVE: &str = "/api/v1/agents/observe";
#[cfg(target_os = "linux")]
const REPORTED: &str = "/api/v1/agents/reported";

pub(super) fn routes() -> Router<Arc<Shared>> {
    let router = Router::new().route(OBSERVE, post(observe));
    #[cfg(target_os = "linux")]
    let router = router.route(REPORTED, post(reported));
    router.layer(DefaultBodyLimit::max(limits::REQUEST_BYTES))
}
fn known(path: &str) -> bool {
    #[cfg(target_os = "linux")]
    if path == REPORTED {
        return true;
    }
    path == OBSERVE
}
fn namespace(path: &str) -> bool {
    path == "/api/v1/agents" || path.starts_with("/api/v1/agents/")
}
fn caller(headers: &HeaderMap, shared: &Shared) -> Result<CallerGrant, Failure> {
    shared
        .agents
        .caller(session(headers, shared).ok_or(Failure::Unauthorized)?)
}
pub(super) fn preflight(request: &Request, shared: &Shared) -> Option<Response> {
    if !namespace(request.uri().path()) {
        return None;
    }
    #[cfg(target_os = "linux")]
    if request.uri().path() == REPORTED && shared.actor.is_some() {
        return Some(error(Failure::NotFound));
    }
    if let Err(reason) = caller(request.headers(), shared) {
        return Some(error(reason));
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
    known(request.uri().path()).then_some(limits::REQUEST_BYTES)
}
#[derive(Clone, Copy)]
struct AgentFailure(Failure);
pub(super) fn sanitize(response: &Response) -> Option<Response> {
    response
        .extensions()
        .get::<AgentFailure>()
        .map(|reason| error(reason.0))
}
fn error_parts(reason: Failure) -> (StatusCode, &'static str) {
    match reason {
        Failure::Unauthorized => (StatusCode::UNAUTHORIZED, "authentication_required"),
        Failure::Invalid => (StatusCode::BAD_REQUEST, "agent_invalid"),
        Failure::NotFound => (StatusCode::NOT_FOUND, "agent_not_found"),
        Failure::Changed => (StatusCode::CONFLICT, "agent_changed"),
        Failure::Busy => (StatusCode::TOO_MANY_REQUESTS, "agent_busy"),
        Failure::Cancelled => (StatusCode::SERVICE_UNAVAILABLE, "agent_cancelled"),
        Failure::Internal => (StatusCode::SERVICE_UNAVAILABLE, "agent_internal"),
    }
}
#[cfg(target_os = "linux")]
pub(super) fn known_bridge_error(status: StatusCode, code: &str) -> bool {
    [
        Failure::Unauthorized,
        Failure::Invalid,
        Failure::NotFound,
        Failure::Changed,
        Failure::Busy,
        Failure::Cancelled,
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
    response.extensions_mut().insert(AgentFailure(reason));
    response
}
fn bind_request(
    shared: &Shared,
    headers: &HeaderMap,
    body: &[u8],
) -> Result<crate::runtime::agents::Target, Failure> {
    let caller = caller(headers, shared)?;
    if single(headers, "content-type").and_then(|value| value.split(';').next())
        != Some("application/json")
    {
        return Err(Failure::Invalid);
    }
    let request = core::Request::parse(body).map_err(|_| Failure::Invalid)?;
    shared.agents.bind(caller, request)
}
async fn observe(State(shared): State<Arc<Shared>>, headers: HeaderMap, body: Bytes) -> Response {
    let result = async {
        let target = bind_request(&shared, &headers, &body)?;
        let admitted = shared.agents.admit(target)?;
        let reply = shared.panes.observe_agent(admitted).await?;
        let bytes = reply.encode().map_err(|_| Failure::Internal)?;
        Ok::<_, Failure>(([(header::CONTENT_TYPE, "application/json")], bytes).into_response())
    }
    .await;
    result.unwrap_or_else(error)
}

#[cfg(target_os = "linux")]
async fn reported(State(shared): State<Arc<Shared>>, headers: HeaderMap, body: Bytes) -> Response {
    use sodashitsu_protocol::agent_report::State as Report;

    let result = async {
        if shared.actor.is_some() {
            return Err(Failure::NotFound);
        }
        let target = bind_request(&shared, &headers, &body)?;
        let request = target.request();
        let report = shared.panes.reported_agent(target).await?;
        let (status, agent) = match report {
            Report::Unreported => ("unreported", serde_json::Value::Null),
            Report::Ended => ("ended", serde_json::Value::Null),
            Report::Reported { engine, session, source } => (
                "reported",
                json!({"engine":engine.as_str(), "session_id":session.as_str(), "source":source.as_str()}),
            ),
        };
        Ok(Json(json!({
            "version":1, "workspace_id":request.workspace_id(), "pane_id":request.pane_id(),
            "run_id":request.run_id(), "status":status, "agent":agent,
        })).into_response())
    }
    .await;
    result.unwrap_or_else(error)
}
#[cfg(all(test, target_os = "linux"))]
pub(super) mod tests;
