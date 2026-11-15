use super::{Shared, lifecycle::Status, ws};
use crate::auth::{Command, Reply, Secret};
use axum::{
    Json, Router,
    body::{Body, Bytes, to_bytes},
    extract::{Request, State, WebSocketUpgrade},
    http::{HeaderMap, StatusCode, header},
    middleware::{self, Next},
    response::{IntoResponse, Response},
    routing::{get, post},
};
use serde::Deserialize;
use serde_json::json;
use std::{sync::Arc, time::Duration};

pub(super) fn failure(status: StatusCode) -> Response {
    let code = match status {
        StatusCode::UNAUTHORIZED => "authentication_required",
        StatusCode::FORBIDDEN => "origin_or_host_rejected",
        StatusCode::NOT_FOUND => "not_found",
        StatusCode::METHOD_NOT_ALLOWED => "method_not_allowed",
        StatusCode::PAYLOAD_TOO_LARGE => "input_limit",
        StatusCode::TOO_MANY_REQUESTS => "rate_limit",
        StatusCode::SERVICE_UNAVAILABLE => "unavailable",
        StatusCode::GATEWAY_TIMEOUT => "deadline",
        _ => "invalid_request",
    };
    (status, Json(json!({"error":{"code":code}}))).into_response()
}
fn single<'a>(headers: &'a HeaderMap, name: &str) -> Option<&'a str> {
    let mut values = headers.get_all(name).iter();
    let value = values.next()?.to_str().ok()?;
    if values.next().is_some() {
        return None;
    }
    Some(value)
}
fn valid_origin(request: &Request, shared: &Shared) -> bool {
    if !single(request.headers(), "host")
        .is_some_and(|host| shared.access.authorities.iter().any(|v| v == host))
    {
        return false;
    }
    if request.headers().contains_key("origin")
        && !single(request.headers(), "origin")
            .is_some_and(|origin| shared.access.origins.iter().any(|v| v == origin))
    {
        return false;
    }
    if request.uri().query().is_some() {
        return false;
    }
    if let Some(authority) = request.uri().authority()
        && (!shared
            .access
            .authorities
            .iter()
            .any(|v| v == authority.as_str())
            || request.uri().scheme_str() != Some(shared.access.scheme()))
    {
        return false;
    }
    true
}
pub(super) fn session(headers: &HeaderMap, shared: &Shared) -> Option<Secret> {
    shared.auth.cookies().parse(single(headers, "cookie"))
}
fn authenticated(headers: &HeaderMap, shared: &Shared) -> bool {
    shared.clients.status() == Status::Running
        && shared
            .auth
            .verify_session(session(headers, shared).as_ref())
}
async fn admit(State(shared): State<Arc<Shared>>, request: Request, next: Next) -> Response {
    let response = if shared.clients.status() != Status::Running {
        failure(StatusCode::SERVICE_UNAVAILABLE)
    } else if !valid_origin(&request, &shared) {
        failure(StatusCode::FORBIDDEN)
    } else {
        let (parts, body) = request.into_parts();
        match tokio::time::timeout(Duration::from_secs(5), to_bytes(body, 8192)).await {
            Err(_) => failure(StatusCode::GATEWAY_TIMEOUT),
            Ok(Err(_)) => failure(StatusCode::PAYLOAD_TOO_LARGE),
            Ok(Ok(bytes)) => {
                let request = Request::from_parts(parts, Body::from(bytes));
                match tokio::time::timeout(Duration::from_secs(10), next.run(request)).await {
                    Ok(response) => response,
                    Err(_) => failure(StatusCode::GATEWAY_TIMEOUT),
                }
            }
        }
    };
    let status = response.status();
    let allow = response.headers().get(header::ALLOW).cloned();
    let mut response = if status.is_client_error() || status.is_server_error() {
        failure(status)
    } else {
        response
    };
    if let Some(allow) = allow {
        response.headers_mut().insert(header::ALLOW, allow);
    }
    response
        .headers_mut()
        .insert(header::CACHE_CONTROL, "no-store".parse().unwrap());
    if status != StatusCode::SWITCHING_PROTOCOLS {
        response
            .headers_mut()
            .insert(header::CONNECTION, "close".parse().unwrap());
    }
    if status == StatusCode::TOO_MANY_REQUESTS {
        response
            .headers_mut()
            .insert(header::RETRY_AFTER, "1".parse().unwrap());
    }
    response
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Login {
    token: String,
}
async fn login(State(shared): State<Arc<Shared>>, headers: HeaderMap, body: Bytes) -> Response {
    if !shared.clients.login_allowed() {
        return failure(StatusCode::TOO_MANY_REQUESTS);
    }
    let content_type = single(&headers, "content-type").and_then(|value| value.split(';').next());
    if content_type != Some("application/json") {
        return failure(StatusCode::BAD_REQUEST);
    }
    let Ok(login) = serde_json::from_slice::<Login>(&body) else {
        return failure(StatusCode::BAD_REQUEST);
    };
    let Ok(token) = Secret::parse(&login.token) else {
        return failure(StatusCode::UNAUTHORIZED);
    };
    let Ok(mut operation) = shared.auth.submit(Command::Login { token }) else {
        return failure(StatusCode::SERVICE_UNAVAILABLE);
    };
    match operation.wait().await {
        Ok(Reply::Login {
            session_id: Some(id),
        }) if shared.clients.status() == Status::Running => {
            let Ok(cookie) = shared.auth.cookies().build_set(&id, shared.access.secure) else {
                return failure(StatusCode::SERVICE_UNAVAILABLE);
            };
            let Ok(cookie) = cookie.parse::<axum::http::HeaderValue>() else {
                return failure(StatusCode::SERVICE_UNAVAILABLE);
            };
            let mut response = Json(json!({"authenticated":true})).into_response();
            response.headers_mut().insert(header::SET_COOKIE, cookie);
            response
        }
        Ok(Reply::Login { session_id: None }) => failure(StatusCode::UNAUTHORIZED),
        _ => failure(StatusCode::SERVICE_UNAVAILABLE),
    }
}
async fn logout(State(shared): State<Arc<Shared>>, headers: HeaderMap, body: Bytes) -> Response {
    if !body.is_empty() {
        return failure(StatusCode::BAD_REQUEST);
    }
    let Some(session_id) =
        session(&headers, &shared).filter(|id| shared.auth.verify_session(Some(id)))
    else {
        return failure(StatusCode::UNAUTHORIZED);
    };
    let Ok(mut operation) = shared.auth.submit(Command::Logout { session_id }) else {
        return failure(StatusCode::SERVICE_UNAVAILABLE);
    };
    match operation.wait().await {
        Ok(Reply::Unit) if shared.clients.status() == Status::Running => {
            let Ok(cookie) = shared
                .auth
                .cookies()
                .build_clear(shared.access.secure)
                .and_then(|text| text.parse().map_err(|_| crate::auth::Error::Internal))
            else {
                return failure(StatusCode::SERVICE_UNAVAILABLE);
            };
            let mut response = Json(json!({"authenticated":false})).into_response();
            response.headers_mut().insert(header::SET_COOKIE, cookie);
            response
        }
        _ => failure(StatusCode::SERVICE_UNAVAILABLE),
    }
}
async fn get_session(State(shared): State<Arc<Shared>>, headers: HeaderMap) -> Response {
    if !authenticated(&headers, &shared) {
        return failure(StatusCode::UNAUTHORIZED);
    }
    Json(json!({"authenticated":true})).into_response()
}
async fn state(State(shared): State<Arc<Shared>>, headers: HeaderMap) -> Response {
    if !authenticated(&headers, &shared) {
        return failure(StatusCode::UNAUTHORIZED);
    }
    Json(shared.document.as_ref()).into_response()
}
async fn websocket(
    State(shared): State<Arc<Shared>>,
    headers: HeaderMap,
    upgrade: WebSocketUpgrade,
) -> Response {
    let Some(secret) = session(&headers, &shared) else {
        return failure(StatusCode::UNAUTHORIZED);
    };
    let lease = match shared.clients.register(&shared.auth, secret) {
        Ok(lease) => lease,
        Err(super::Error::Unauthorized) => return failure(StatusCode::UNAUTHORIZED),
        Err(_) => return failure(StatusCode::SERVICE_UNAVAILABLE),
    };
    let upgrade = upgrade
        .protocols(["soda.v1"])
        .read_buffer_size(4096)
        .write_buffer_size(0)
        .max_message_size(1024)
        .max_frame_size(1024)
        .max_write_buffer_size(4 * 1024 * 1024 + 8192);
    if upgrade.selected_protocol().map(|v| v.as_bytes()) != Some(b"soda.v1") {
        return failure(StatusCode::BAD_REQUEST);
    }
    upgrade.on_upgrade(move |socket| ws::run(socket, shared, lease))
}
pub(super) fn router(shared: Arc<Shared>) -> Router {
    Router::new()
        .route(
            "/health",
            get(|| async { Json(json!({"product":"sodashitsu","api_version":1,"ready":true})) }),
        )
        .route("/api/v1/login", post(login))
        .route("/api/v1/logout", post(logout))
        .route("/api/v1/session", get(get_session))
        .route("/api/v1/state", get(state))
        .route("/api/v1/ws", get(websocket))
        .layer(middleware::from_fn_with_state(shared.clone(), admit))
        .with_state(shared)
}
