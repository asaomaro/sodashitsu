mod agents;
mod login_settings;
#[cfg(target_os = "linux")]
mod pane_arrangement;
#[cfg(target_os = "linux")]
#[path = "http/pane_management.rs"]
mod pane_management;
#[cfg(target_os = "linux")]
mod pane_transfer;
#[cfg(target_os = "linux")]
#[path = "http/tab_management.rs"]
mod tab_management;
#[cfg(target_os = "linux")]
mod web_management;
#[cfg(target_os = "linux")]
#[path = "http/workspace_management.rs"]
mod workspace_management;
#[cfg(target_os = "linux")]
#[path = "http/workspace_organization.rs"]
mod workspace_organization;
#[cfg(target_os = "linux")]
mod worktree_management;
#[cfg(all(test, target_os = "linux"))]
pub(in crate::runtime) use agents::tests::Fixture as AgentHttpFixture;
mod apps;
mod artifacts;
mod browser_context;
#[cfg(target_os = "linux")]
mod clipboard_image;
mod displays;
#[cfg(target_os = "linux")]
mod dropped_file;
mod files;
#[cfg(target_os = "linux")]
mod machines;
pub(in crate::runtime) mod preview_origin;
mod registrations;
#[cfg(target_os = "linux")]
mod reminders;
#[cfg(target_os = "linux")]
mod schedules;
#[cfg(target_os = "linux")]
mod terminal_files;
mod terminal_launch;
mod work;
use super::{Shared, lifecycle::Status, ws};
use crate::auth::{Command, Reply, Secret};
use axum::{
    Json, Router,
    body::{Body, Bytes, to_bytes},
    extract::{Path, Request, State, WebSocketUpgrade},
    http::{HeaderMap, StatusCode, header},
    middleware::{self, Next},
    response::{IntoResponse, Response},
    routing::{any, get, post},
};
use serde::Deserialize;
use serde_json::json;
use std::{sync::Arc, time::Duration};

fn fixed_http_error_code(status: StatusCode) -> &'static str {
    match status {
        StatusCode::UNAUTHORIZED => "authentication_required",
        StatusCode::FORBIDDEN => "origin_or_host_rejected",
        StatusCode::NOT_FOUND => "not_found",
        StatusCode::METHOD_NOT_ALLOWED => "method_not_allowed",
        StatusCode::CONFLICT => "conflict",
        StatusCode::PAYLOAD_TOO_LARGE => "input_limit",
        StatusCode::TOO_MANY_REQUESTS => "rate_limit",
        StatusCode::SERVICE_UNAVAILABLE => "unavailable",
        StatusCode::GATEWAY_TIMEOUT => "deadline",
        _ => "invalid_request",
    }
}
#[cfg(target_os = "linux")]
pub(super) fn known_bridge_http_error(path: &str, status: StatusCode, code: &str) -> bool {
    if code == fixed_http_error_code(status) {
        return true;
    }
    if path.starts_with("/api/v1/desktop-reminders/")
        && status == StatusCode::SERVICE_UNAVAILABLE
        && code == "outcome_unknown"
    {
        true
    } else if path.starts_with("/api/v1/terminal-files/") {
        terminal_files::known_bridge_error(status, code)
    } else if path.starts_with("/api/v1/files/") {
        files::known_bridge_error(status, code)
            || (git_body_limit(path).is_some() && files::git::known_git_error(status, code))
    } else if path.starts_with("/api/v1/work/") {
        work::known_bridge_error(status, code)
    } else if path.starts_with("/api/v1/agents/") {
        agents::known_bridge_error(status, code)
    } else {
        false
    }
}
pub(super) fn failure(status: StatusCode) -> Response {
    let code = fixed_http_error_code(status);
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
    if !single(request.headers(), "host").is_some_and(|host| shared.access.allows_authority(host)) {
        return false;
    }
    if request.headers().contains_key("origin")
        && !single(request.headers(), "origin")
            .is_some_and(|origin| shared.access.allows_origin(origin))
    {
        return false;
    }
    if request.uri().query().is_some()
        && !(cfg!(target_os = "linux")
            && request.method() == axum::http::Method::GET
            && request.uri().path() == "/desktop-cdp"
            && request.uri().query() == Some("role=bridge"))
    {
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
    #[cfg(target_os = "linux")]
    if let Some(actor) = &shared.actor {
        return actor.secret();
    }
    shared.auth.cookies().parse(single(headers, "cookie"))
}
fn authenticated(headers: &HeaderMap, shared: &Shared) -> bool {
    shared.clients.status() == Status::Running
        && shared
            .auth
            .verify_session(session(headers, shared).as_ref())
}
#[cfg(target_os = "linux")]
pub(in crate::runtime) fn git_body_limit(path: &str) -> Option<usize> {
    files::git::body_limit(path)
}

fn machine_preflight(_request: &Request, _shared: &Shared) -> Option<Response> {
    #[cfg(target_os = "linux")]
    {
        machines::preflight(_request, _shared)
    }
    #[cfg(not(target_os = "linux"))]
    {
        None
    }
}
fn machine_body_limit(_request: &Request) -> Option<usize> {
    #[cfg(target_os = "linux")]
    {
        machines::body_limit(_request)
    }
    #[cfg(not(target_os = "linux"))]
    {
        None
    }
}
fn terminal_file_preflight(request: &Request, shared: &Shared) -> Option<Response> {
    #[cfg(target_os = "linux")]
    {
        terminal_files::preflight(request, shared)
    }
    #[cfg(not(target_os = "linux"))]
    {
        let _ = (request, shared);
        None
    }
}
fn terminal_file_body_limit(request: &Request) -> Option<usize> {
    #[cfg(target_os = "linux")]
    {
        terminal_files::body_limit(request)
    }
    #[cfg(not(target_os = "linux"))]
    {
        let _ = request;
        None
    }
}
fn streamed_pane_upload(request: &Request) -> bool {
    #[cfg(target_os = "linux")]
    {
        clipboard_image::direct_body(request) || dropped_file::direct_body(request)
    }
    #[cfg(not(target_os = "linux"))]
    {
        let _ = request;
        false
    }
}

fn reminder_namespace(_request: &Request) -> bool {
    #[cfg(target_os = "linux")]
    {
        reminders::namespace(_request)
    }
    #[cfg(not(target_os = "linux"))]
    {
        false
    }
}
fn schedule_namespace(_request: &Request) -> bool {
    #[cfg(target_os = "linux")]
    {
        schedules::namespace(_request)
    }
    #[cfg(not(target_os = "linux"))]
    {
        false
    }
}

async fn admit(State(shared): State<Arc<Shared>>, request: Request, next: Next) -> Response {
    let artifact = artifacts::namespace(request.uri().path());
    let response = if shared.clients.status() != Status::Running {
        #[cfg(target_os = "linux")]
        let scoped = machines::admission_unavailable(&request);
        #[cfg(not(target_os = "linux"))]
        let scoped: Option<Response> = None;
        scoped.unwrap_or_else(|| failure(StatusCode::SERVICE_UNAVAILABLE))
    } else if !valid_origin(&request, &shared) {
        failure(StatusCode::FORBIDDEN)
    } else if streamed_pane_upload(&request) {
        // These routes acquire a qualified upload permit before polling Body.
        next.run(request).await
    } else if let Some(response) = artifacts::preflight(&request, &shared) {
        response
    } else if registrations::large_edit(&request)
        && let Err(error) = registrations::edit_grant(request.headers(), &shared)
    {
        operation_error(error)
    } else if displays::large_action(&request)
        && let Err(error) = displays::grant(request.headers(), &shared)
    {
        operation_error(error)
    } else if let Some(response) = files::preflight(&request, &shared) {
        response
    } else if let Some(response) = work::preflight(&request, &shared) {
        response
    } else if let Some(response) = agents::preflight(&request, &shared) {
        response
    } else if let Some(response) = terminal_file_preflight(&request, &shared) {
        response
    } else if let Some(response) = machine_preflight(&request, &shared) {
        response
    } else if cfg!(target_os = "linux") && reminder_namespace(&request) {
        #[cfg(target_os = "linux")]
        {
            reminders::admit(request, &shared, next).await
        }
        #[cfg(not(target_os = "linux"))]
        unreachable!()
    } else if schedule_namespace(&request) {
        #[cfg(target_os = "linux")]
        {
            schedules::admit(request, &shared, next).await
        }
        #[cfg(not(target_os = "linux"))]
        unreachable!()
    } else if let Err(error) = apps::preflight(&request, &shared) {
        operation_error(error)
    } else {
        match work::reserve_body(&request, &shared) {
            Ok(_slot) => receive_body(request, next).await,
            Err(response) => response,
        }
    };
    let status = response.status();
    let allow = response.headers().get(header::ALLOW).cloned();
    let retry_after = response.headers().get(header::RETRY_AFTER).cloned();
    let mut response = if status.is_client_error() || status.is_server_error() {
        #[cfg(target_os = "linux")]
        let machine = workspace_organization::sanitize(&response)
            .or_else(|| worktree_management::sanitize(&response))
            .or_else(|| tab_management::sanitize(&response))
            .or_else(|| pane_transfer::sanitize(&response))
            .or_else(|| machines::sanitize(&response))
            .or_else(|| reminders::sanitize(&response))
            .or_else(|| clipboard_image::sanitize(&response))
            .or_else(|| dropped_file::sanitize(&response))
            .or_else(|| terminal_files::sanitize(&response));
        #[cfg(not(target_os = "linux"))]
        let machine: Option<Response> = None;
        machine
            .or_else(|| agents::sanitize(&response))
            .or_else(|| work::sanitize(&response))
            .or_else(|| files::sanitize(&response))
            .unwrap_or_else(|| failure(status))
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
        response.headers_mut().insert(
            header::RETRY_AFTER,
            retry_after.unwrap_or_else(|| "1".parse().unwrap()),
        );
    }
    if artifact {
        artifacts::secure_headers(&mut response);
    }
    response
}
async fn receive_body(request: Request, next: Next) -> Response {
    let limit = if cfg!(target_os = "linux")
        && request.method() == axum::http::Method::GET
        && matches!(
            request.uri().path(),
            "/api/v1/desktop-share" | "/api/v1/cdp-view" | "/desktop-cdp"
        ) {
        0
    } else if cfg!(target_os = "linux")
        && request.method() == axum::http::Method::POST
        && request.uri().path() == sodashitsu_protocol::worktree_management::PATH
    {
        sodashitsu_protocol::worktree_management::MAX_BODY_BYTES
    } else if cfg!(target_os = "linux")
        && request.method() == axum::http::Method::POST
        && request.uri().path() == "/api/v1/workspace-organization"
    {
        512 * 1024
    } else if cfg!(target_os = "linux")
        && request.method() == axum::http::Method::POST
        && request.uri().path() == "/api/v1/terminal/move-pane/screen"
    {
        1024
    } else if cfg!(target_os = "linux")
        && request.method() == axum::http::Method::POST
        && request.uri().path() == "/api/v1/pane-management"
    {
        sodashitsu_protocol::local_tui::MANAGE_PANE_BODY_BYTES
    } else if cfg!(target_os = "linux")
        && request.method() == axum::http::Method::POST
        && request.uri().path() == "/api/v1/workspace-management"
    {
        sodashitsu_protocol::local_tui::MANAGE_WORKSPACE_BODY_BYTES
    } else if cfg!(target_os = "linux")
        && request.method() == axum::http::Method::POST
        && request.uri().path() == "/api/v1/tab-management"
    {
        sodashitsu_protocol::local_tui::MANAGE_TAB_BODY_BYTES
    } else if cfg!(target_os = "linux")
        && request.method() == axum::http::Method::POST
        && (request.uri().path() == sodashitsu_protocol::local_tui::MANAGE_TAB_PATH
            || request.uri().path() == sodashitsu_protocol::local_tui::MANAGE_WORKSPACE_PATH
            || request.uri().path() == sodashitsu_protocol::local_tui::MANAGE_PANE_PATH
            || request.uri().path() == sodashitsu_protocol::local_tui::ARRANGE_PANE_PATH
            || request.uri().path() == sodashitsu_protocol::local_tui::MOVE_PANE_PATH)
    {
        sodashitsu_protocol::local_tui::MANAGE_TAB_BODY_BYTES
    } else if artifacts::namespace(request.uri().path()) {
        0
    } else if let Some(bytes) = files::body_limit(&request) {
        bytes
    } else if let Some(bytes) = work::body_limit(&request) {
        bytes
    } else if let Some(bytes) = agents::body_limit(&request) {
        bytes
    } else if let Some(bytes) = terminal_file_body_limit(&request) {
        bytes
    } else if let Some(bytes) = machine_body_limit(&request) {
        bytes
    } else if let Some(bytes) = apps::body_limit(&request) {
        bytes
    } else if displays::large_action(&request) {
        displays::ACTION_BYTES
    } else if registrations::large_edit(&request) {
        registrations::EDIT_BYTES
    } else if matches!(
        request.uri().path(),
        "/api/v1/assistant/audio/chunk" | "/api/v1/work/import/chunk"
    ) {
        2 * 1024 * 1024
    } else if request.uri().path().starts_with("/api/v1/panes/")
        && (request.uri().path().ends_with("/history")
            || request.uri().path().ends_with("/input-raw"))
    {
        256 * 1024
    } else if request.uri().path().starts_with("/api/v1/desktop/agent/")
        || request.uri().path().starts_with("/api/v1/assistant/app/")
        || request
            .uri()
            .path()
            .starts_with("/api/v1/machines/delegations/")
        || matches!(
            request.uri().path(),
            "/api/v1/desktop/audio/stream"
                | "/api/v1/desktop/folder-checkpoints"
                | "/api/v1/desktop/folder-checkpoints/sync"
                | "/api/v1/viewer-tabs"
                | "/api/v1/mermaid/render-text"
                | "/api/v1/assistant/chat"
                | "/api/v1/assistant/ensure"
                | "/api/v1/assistant/reminders"
                | "/api/v1/desktop/monitor-restore"
                | "/api/v1/desktop/monitor-restore/apply"
                | "/api/v1/machines/reverse-connections"
                | "/api/v1/metadata/report"
                | "/api/v1/state/edit"
        )
    {
        128 * 1024
    } else {
        8192
    };
    bounded_body(request, next, limit).await
}
async fn bounded_body(request: Request, next: Next, limit: usize) -> Response {
    #[cfg(target_os = "linux")]
    let terminal_file = terminal_files::body_limit(&request).is_some();
    let (parts, body) = request.into_parts();
    match tokio::time::timeout(Duration::from_secs(5), to_bytes(body, limit)).await {
        Err(_) => {
            #[cfg(target_os = "linux")]
            if terminal_file {
                return terminal_files::limit_error("timeout");
            }
            failure(StatusCode::GATEWAY_TIMEOUT)
        }
        Ok(Err(_)) => {
            #[cfg(target_os = "linux")]
            if terminal_file {
                return terminal_files::limit_error("size_limit");
            }
            failure(StatusCode::PAYLOAD_TOO_LARGE)
        }
        Ok(Ok(bytes)) => {
            let request = Request::from_parts(parts, Body::from(bytes));
            match tokio::time::timeout(Duration::from_secs(10), next.run(request)).await {
                Ok(response) => response,
                Err(_) => failure(StatusCode::GATEWAY_TIMEOUT),
            }
        }
    }
}
pub(super) use login_settings::LoginAttempts;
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
    match shared.panes.current() {
        Ok(document) => Json(document.as_ref()).into_response(),
        Err(_) => failure(StatusCode::SERVICE_UNAVAILABLE),
    }
}

async fn extensions(
    State(shared): State<Arc<Shared>>,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    if !authenticated(&headers, &shared) {
        return failure(StatusCode::UNAUTHORIZED);
    }
    if !body.is_empty() {
        return failure(StatusCode::BAD_REQUEST);
    }
    extension_response(shared.extensions.bounded_view())
}
async fn extension_notices_list(
    State(shared): State<Arc<Shared>>,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    if !authenticated(&headers, &shared) {
        return failure(StatusCode::UNAUTHORIZED);
    }
    if !body.is_empty() {
        return failure(StatusCode::BAD_REQUEST);
    }
    Json(shared.extensions.notices().list_json()).into_response()
}
async fn extension_notices_confirm_open(
    State(shared): State<Arc<Shared>>,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    if !authenticated(&headers, &shared) {
        return failure(StatusCode::UNAUTHORIZED);
    }
    if body.len() > 2048 {
        return failure(StatusCode::PAYLOAD_TOO_LARGE);
    }
    #[derive(serde::Deserialize)]
    #[serde(deny_unknown_fields)]
    struct ConfirmBody {
        notice_id: String,
        extension_key: String,
        run_id: String,
    }
    let Ok(req) = serde_json::from_slice::<ConfirmBody>(&body) else {
        return failure(StatusCode::BAD_REQUEST);
    };
    let Ok(notice_id) = uuid::Uuid::parse_str(&req.notice_id) else {
        return failure(StatusCode::BAD_REQUEST);
    };
    if notice_id.is_nil() || notice_id.to_string() != req.notice_id {
        return failure(StatusCode::BAD_REQUEST);
    }
    Json(
        shared
            .extensions
            .notices()
            .confirm_open_json(notice_id, &req.extension_key, &req.run_id),
    )
    .into_response()
}
async fn extension_package_candidates(
    State(shared): State<Arc<Shared>>,
    headers: HeaderMap,
    uri: axum::http::Uri,
    body: Bytes,
) -> Response {
    if !authenticated(&headers, &shared) {
        return failure(StatusCode::UNAUTHORIZED);
    }
    let Some(secret) = session(&headers, &shared) else {
        return failure(StatusCode::UNAUTHORIZED);
    };
    if !shared.auth.verify_normal_session(&secret) {
        return failure(StatusCode::UNAUTHORIZED);
    }
    if !body.is_empty() || uri.query().is_some() {
        return failure(StatusCode::BAD_REQUEST);
    }
    extension_response(
        shared
            .extensions
            .call(secret, super::extensions::Operation::PackageDiscover)
            .await,
    )
}
async fn extension_approvals(
    State(shared): State<Arc<Shared>>,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    if !authenticated(&headers, &shared) {
        return failure(StatusCode::UNAUTHORIZED);
    }
    if !body.is_empty() {
        return failure(StatusCode::BAD_REQUEST);
    }
    extension_response(shared.extensions.approvals())
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ExtensionKey {
    key: String,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ExtensionOperationId {
    operation_id: String,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ExtensionPackageWrite {
    operation_id: String,
    key: String,
    digest: String,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ExtensionChange {
    operation_id: String,
    key: String,
    digest: String,
    change: super::extensions::Change,
}
fn extension_json<T: serde::de::DeserializeOwned>(
    headers: &HeaderMap,
    body: &[u8],
) -> super::Result<T> {
    if single(headers, "content-type").and_then(|value| value.split(';').next())
        != Some("application/json")
    {
        return Err(super::Error::InvalidInput);
    }
    serde_json::from_slice(body).map_err(|_| super::Error::InvalidInput)
}
fn extension_key(value: &str) -> super::Result<()> {
    if value.is_empty()
        || value.len() > 640
        || !value.is_ascii()
        || value.bytes().any(|b| b.is_ascii_control())
    {
        return Err(super::Error::InvalidInput);
    }
    Ok(())
}
fn extension_response(result: super::Result<serde_json::Value>) -> Response {
    match result {
        Ok(value) => Json(value).into_response(),
        Err(error) => operation_error(error),
    }
}
async fn extension_operation(
    State(shared): State<Arc<Shared>>,
    headers: HeaderMap,
    Path(action): Path<String>,
    body: Bytes,
) -> Response {
    if !authenticated(&headers, &shared) {
        return failure(StatusCode::UNAUTHORIZED);
    }
    let Some(secret) = session(&headers, &shared) else {
        return failure(StatusCode::UNAUTHORIZED);
    };
    let operation = match action.as_str() {
        "reload" if body.is_empty() => super::extensions::Operation::Reload,
        "reload" => return failure(StatusCode::BAD_REQUEST),
        "log" | "restart" | "candidate" => {
            let input = match extension_json::<ExtensionKey>(&headers, &body) {
                Ok(input) => input,
                Err(error) => return operation_error(error),
            };
            if let Err(error) = extension_key(&input.key) {
                return operation_error(error);
            }
            match action.as_str() {
                "candidate" => return extension_response(shared.extensions.candidate(&input.key)),
                "log" => super::extensions::Operation::Log(input.key),
                _ => super::extensions::Operation::Restart(input.key),
            }
        }
        "operation" => {
            let input = match extension_json::<ExtensionOperationId>(&headers, &body) {
                Ok(input) => input,
                Err(error) => return operation_error(error),
            };
            let id = match target(&input.operation_id) {
                Ok(id) => id,
                Err(error) => return operation_error(error),
            };
            return extension_response(shared.extensions.operation(&secret, id));
        }
        "package-install" | "package-enable" => {
            let input = match extension_json::<ExtensionPackageWrite>(&headers, &body) {
                Ok(input) => input,
                Err(error) => return operation_error(error),
            };
            let request = (|| -> super::Result<super::extensions::PackageRequest> {
                extension_key(&input.key)?;
                let operation_id = target(&input.operation_id)?;
                let digest = sodashitsu_extension_host::trust::Digest::from_hex(&input.digest)
                    .ok_or(super::Error::InvalidInput)?;
                let connection = target(
                    single(&headers, "soda-connection-id").ok_or(super::Error::InvalidInput)?,
                )?;
                let grant = shared
                    .clients
                    .connection(&shared.auth, secret.clone(), connection)?;
                if !grant.normal_session() {
                    return Err(super::Error::Unauthorized);
                }
                Ok(super::extensions::PackageRequest {
                    operation_id,
                    key: input.key,
                    digest,
                    grant,
                    enable: action == "package-enable",
                    binding: None,
                })
            })();
            match request {
                Ok(request) => super::extensions::Operation::Package(request),
                Err(error) => return operation_error(error),
            }
        }
        "change" => {
            let input = match extension_json::<ExtensionChange>(&headers, &body) {
                Ok(input) => input,
                Err(error) => return operation_error(error),
            };
            let request = (|| -> super::Result<super::extensions::ChangeRequest> {
                extension_key(&input.key)?;
                let operation_id = target(&input.operation_id)?;
                let digest = sodashitsu_extension_host::trust::Digest::from_hex(&input.digest)
                    .ok_or(super::Error::InvalidInput)?;
                let connection = target(
                    single(&headers, "soda-connection-id").ok_or(super::Error::InvalidInput)?,
                )?;
                let grant = shared
                    .clients
                    .connection(&shared.auth, secret.clone(), connection)?;
                Ok(super::extensions::ChangeRequest {
                    operation_id,
                    key: input.key,
                    digest,
                    change: input.change,
                    grant,
                })
            })();
            match request {
                Ok(request) => super::extensions::Operation::Change(request),
                Err(error) => return operation_error(error),
            }
        }
        _ => return failure(StatusCode::NOT_FOUND),
    };
    extension_response(shared.extensions.call(secret, operation).await)
}

fn operation_error(error: super::Error) -> Response {
    use super::Error;
    failure(match error {
        Error::InvalidInput => StatusCode::BAD_REQUEST,
        Error::NotFound => StatusCode::NOT_FOUND,
        Error::Conflict => StatusCode::CONFLICT,
        Error::Unauthorized => StatusCode::UNAUTHORIZED,
        Error::Busy => StatusCode::TOO_MANY_REQUESTS,
        Error::ObservationLimit => StatusCode::PAYLOAD_TOO_LARGE,
        _ => StatusCode::SERVICE_UNAVAILABLE,
    })
}
fn target(value: &str) -> super::Result<uuid::Uuid> {
    let id = uuid::Uuid::parse_str(value).map_err(|_| super::Error::InvalidInput)?;
    if id.is_nil() || id.to_string() != value {
        return Err(super::Error::InvalidInput);
    }
    Ok(id)
}
async fn operate(
    shared: &Shared,
    headers: &HeaderMap,
    operation: super::panes::Operation,
    status: StatusCode,
) -> Response {
    let Some(secret) = session(headers, shared) else {
        return failure(StatusCode::UNAUTHORIZED);
    };
    match shared.panes.call(secret, operation).await {
        Ok(result) => (status, Json(result)).into_response(),
        Err(error) => operation_error(error),
    }
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct WorkspaceInput {
    cwd: String,
    shell: String,
}
async fn create_workspace(
    State(shared): State<Arc<Shared>>,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    workspace_input(&shared, headers, body, StatusCode::CREATED, |input| {
        super::panes::Operation::Create {
            cwd: input.cwd,
            shell: input.shell,
        }
    })
    .await
}
#[cfg(target_os = "linux")]
async fn initial_terminal_tab(
    State(shared): State<Arc<Shared>>,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    workspace_input(&shared, headers, body, StatusCode::OK, |input| {
        super::panes::Operation::InitialTerminalTab {
            cwd: input.cwd,
            shell: input.shell,
        }
    })
    .await
}
#[cfg(target_os = "linux")]
async fn focus_terminal_tab(
    State(shared): State<Arc<Shared>>,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    edit_displayed_terminal_tab(&shared, headers, body, super::panes::TerminalTabEdit::Focus).await
}
#[cfg(target_os = "linux")]
async fn zoom_terminal_tab(
    State(shared): State<Arc<Shared>>,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    edit_displayed_terminal_tab(
        &shared,
        headers,
        body,
        super::panes::TerminalTabEdit::ToggleZoom,
    )
    .await
}
#[cfg(target_os = "linux")]
async fn split_terminal_tab(
    State(shared): State<Arc<Shared>>,
    Path(direction): Path<sodashitsu_domain::Direction>,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    edit_displayed_terminal_tab(
        &shared,
        headers,
        body,
        super::panes::TerminalTabEdit::Split(direction),
    )
    .await
}
#[cfg(target_os = "linux")]
async fn edit_displayed_terminal_tab(
    shared: &Shared,
    headers: HeaderMap,
    body: Bytes,
    edit: super::panes::TerminalTabEdit,
) -> Response {
    let operation = async {
        let secret = session(&headers, shared).ok_or(super::Error::Unauthorized)?;
        let connection =
            target(single(&headers, "soda-connection-id").ok_or(super::Error::InvalidInput)?)?;
        let grant = shared
            .clients
            .connection(&shared.auth, secret.clone(), connection)?;
        if single(&headers, "content-type") != Some("application/json") {
            return Err(super::Error::InvalidInput);
        }
        let focus = serde_json::from_slice::<sodashitsu_protocol::local_tui::TabFocus>(&body)
            .map_err(|_| super::Error::InvalidInput)?;
        if focus
            .waiting_notice_id
            .is_some_and(|id| id.is_nil() || !matches!(edit, super::panes::TerminalTabEdit::Focus))
        {
            return Err(super::Error::InvalidInput);
        }
        let confirmed = if let Some(notice_id) = focus.waiting_notice_id {
            let run_id = focus
                .runs
                .iter()
                .find(|run| run.pane_id == focus.pane_id)
                .ok_or(super::Error::InvalidInput)?
                .run_id;
            let target = sodashitsu_protocol::notifications::Target {
                workspace_id: focus.workspace_id,
                pane_id: focus.pane_id,
                run_id,
            };
            let request = super::panes::NotificationRequest {
                target,
                connection: grant.clone(),
                session: secret.clone(),
                actor: None,
                expected: Some(notice_id),
                deadline: std::time::Instant::now() + Duration::from_secs(3),
                admission: Arc::new(super::lifecycle::RunSendGate::default()),
            };
            Some(
                shared
                    .panes
                    .notification(request)
                    .await
                    .map_err(|_| super::Error::Conflict)?,
            )
        } else {
            None
        };
        shared
            .panes
            .call(
                secret,
                super::panes::Operation::EditTerminalTab(edit, focus, grant, confirmed),
            )
            .await
    }
    .await;
    match operation {
        Ok(result) => Json(result).into_response(),
        Err(error) => operation_error(error),
    }
}
async fn workspace_input(
    shared: &Shared,
    headers: HeaderMap,
    body: Bytes,
    status: StatusCode,
    operation: impl FnOnce(WorkspaceInput) -> super::panes::Operation,
) -> Response {
    if !authenticated(&headers, shared) {
        return failure(StatusCode::UNAUTHORIZED);
    }
    if single(&headers, "content-type").and_then(|value| value.split(';').next())
        != Some("application/json")
    {
        return failure(StatusCode::BAD_REQUEST);
    }
    let Ok(input) = serde_json::from_slice::<WorkspaceInput>(&body) else {
        return failure(StatusCode::BAD_REQUEST);
    };
    operate(shared, &headers, operation(input), status).await
}
async fn workspace_operation(
    State(shared): State<Arc<Shared>>,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    if !authenticated(&headers, &shared) {
        return failure(StatusCode::UNAUTHORIZED);
    }
    if single(&headers, "content-type").and_then(|value| value.split(';').next())
        != Some("application/json")
    {
        return failure(StatusCode::BAD_REQUEST);
    }
    let Ok(edit) = serde_json::from_slice::<sodashitsu_domain::Edit>(&body) else {
        return failure(StatusCode::BAD_REQUEST);
    };
    operate(
        &shared,
        &headers,
        super::panes::Operation::Edit(edit),
        StatusCode::OK,
    )
    .await
}
async fn remove_workspace(
    State(shared): State<Arc<Shared>>,
    headers: HeaderMap,
    Path(id): Path<String>,
    body: Bytes,
) -> Response {
    if !authenticated(&headers, &shared) {
        return failure(StatusCode::UNAUTHORIZED);
    }
    if !body.is_empty() {
        return failure(StatusCode::BAD_REQUEST);
    }
    let id = match target(&id) {
        Ok(id) => id,
        Err(error) => return operation_error(error),
    };
    operate(
        &shared,
        &headers,
        super::panes::Operation::Remove(id),
        StatusCode::OK,
    )
    .await
}
async fn pane_info(
    State(shared): State<Arc<Shared>>,
    headers: HeaderMap,
    Path(id): Path<String>,
    body: Bytes,
) -> Response {
    if !authenticated(&headers, &shared) {
        return failure(StatusCode::UNAUTHORIZED);
    }
    if !body.is_empty() {
        return failure(StatusCode::BAD_REQUEST);
    }
    let id = match target(&id) {
        Ok(id) => id,
        Err(error) => return operation_error(error),
    };
    operate(
        &shared,
        &headers,
        super::panes::Operation::Info(id),
        StatusCode::OK,
    )
    .await
}
async fn pane_status(
    State(shared): State<Arc<Shared>>,
    headers: HeaderMap,
    Path(id): Path<String>,
    body: Bytes,
) -> Response {
    if !authenticated(&headers, &shared) {
        return failure(StatusCode::UNAUTHORIZED);
    }
    if !body.is_empty() {
        return failure(StatusCode::BAD_REQUEST);
    }
    let id = match target(&id) {
        Ok(id) => id,
        Err(error) => return operation_error(error),
    };
    operate(
        &shared,
        &headers,
        super::panes::Operation::Status(id),
        StatusCode::OK,
    )
    .await
}
async fn pane_action(
    State(shared): State<Arc<Shared>>,
    headers: HeaderMap,
    Path((id, action)): Path<(String, String)>,
    body: Bytes,
) -> Response {
    if !authenticated(&headers, &shared) {
        return failure(StatusCode::UNAUTHORIZED);
    }
    use super::panes::Operation;
    let id = match target(&id) {
        Ok(id) => id,
        Err(error) => return operation_error(error),
    };
    let fence = || -> super::Result<(uuid::Uuid, super::lifecycle::ConnectionGrant)> {
        let run = target(single(&headers, "soda-run-id").ok_or(super::Error::InvalidInput)?)?;
        let connection =
            target(single(&headers, "soda-connection-id").ok_or(super::Error::InvalidInput)?)?;
        let secret = session(&headers, &shared).ok_or(super::Error::Unauthorized)?;
        let grant = shared
            .clients
            .connection(&shared.auth, secret, connection)?;
        Ok((run, grant))
    };
    let fenced = if matches!(action.as_str(), "input" | "resize" | "stop") {
        match fence() {
            Ok(value) => Some(value),
            Err(error) => return operation_error(error),
        }
    } else {
        None
    };
    let (operation, status) = match action.as_str() {
        "start" if body.is_empty() => (Operation::Start(id), StatusCode::OK),
        "stop" if body.is_empty() => {
            let (run, grant) = fenced.unwrap();
            (Operation::Stop(id, run, grant), StatusCode::OK)
        }
        "input"
            if single(&headers, "content-type") == Some("application/octet-stream")
                && !body.is_empty() =>
        {
            let (run, grant) = fenced.unwrap();
            (
                Operation::Input(id, run, grant, body.to_vec()),
                StatusCode::ACCEPTED,
            )
        }
        "resize"
            if single(&headers, "content-type").and_then(|value| value.split(';').next())
                == Some("application/json") =>
        {
            #[derive(Deserialize)]
            #[serde(deny_unknown_fields)]
            struct Resize {
                cols: u16,
                rows: u16,
                pixel_width: u16,
                pixel_height: u16,
            }
            let Ok(value) = serde_json::from_slice::<Resize>(&body) else {
                return failure(StatusCode::BAD_REQUEST);
            };
            let (run, grant) = fenced.unwrap();
            (
                Operation::Resize(
                    id,
                    run,
                    grant,
                    sodashitsu_pty::Geometry {
                        cols: value.cols,
                        rows: value.rows,
                        pixel_width: value.pixel_width,
                        pixel_height: value.pixel_height,
                    },
                ),
                StatusCode::OK,
            )
        }
        "start" | "stop" | "input" | "resize" => return failure(StatusCode::BAD_REQUEST),
        _ => return failure(StatusCode::NOT_FOUND),
    };
    operate(&shared, &headers, operation, status).await
}
async fn websocket(
    State(shared): State<Arc<Shared>>,
    headers: HeaderMap,
    transferred: Option<axum::Extension<preview_origin::PreviewOrigin>>,
    #[cfg(target_os = "linux")] peer: Option<axum::Extension<preview_origin::AcceptedPeer>>,
    #[cfg(target_os = "linux")] managed: Option<axum::Extension<preview_origin::ManagedChannel>>,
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
    let input_bytes = ws::client_message_bytes(&shared);
    #[cfg(target_os = "linux")]
    let write_buffer = if shared.actor.is_some() {
        // Protected replies call start_send under the
        // session and peer guards. Keep one bounded text frame until flush;
        // OwnedIo must be able to recheck the actor during each physical poll.
        ws::FRAME_BYTES + 16
    } else {
        0
    };
    #[cfg(not(target_os = "linux"))]
    let write_buffer = 0;
    let upgrade = upgrade
        .protocols(["soda.v1"])
        .read_buffer_size(4096)
        .write_buffer_size(write_buffer)
        .max_message_size(input_bytes)
        .max_frame_size(input_bytes)
        .max_write_buffer_size(4 * 1024 * 1024 + 8192);
    if upgrade.selected_protocol().map(|v| v.as_bytes()) != Some(b"soda.v1") {
        return failure(StatusCode::BAD_REQUEST);
    }
    let origin = transferred
        .map(|axum::Extension(origin)| origin)
        .or_else(|| preview_origin::PreviewOrigin::from_public(&headers, &shared));
    #[cfg(target_os = "linux")]
    let direct_preview = shared.actor.is_none()
        && peer.is_some_and(|axum::Extension(peer)| peer.qualifies(&headers, origin.as_ref()));
    #[cfg(target_os = "linux")]
    let desktop_local =
        shared.actor.is_none() && peer.is_some_and(|axum::Extension(peer)| peer.is_loopback());
    upgrade.on_upgrade(move |socket| async move {
        #[cfg(target_os = "linux")]
        if let Some(axum::Extension(mode)) = managed {
            ws::serve_managed_preview(socket, shared, lease, origin, mode).await;
            return;
        }
        ws::run(
            socket,
            shared,
            lease,
            origin,
            #[cfg(target_os = "linux")]
            direct_preview,
            #[cfg(target_os = "linux")]
            desktop_local,
        )
        .await;
    })
}
pub(super) fn router(shared: Arc<Shared>) -> Router {
    #[cfg(target_os = "linux")]
    let router = Router::new()
        .route(
            sodashitsu_protocol::worktree_management::PATH,
            post(worktree_management::manage),
        )
        .route(web_management::PANE_PATH, post(web_management::pane))
        .route(
            web_management::WORKSPACE_PATH,
            post(web_management::workspace),
        )
        .route(web_management::TAB_PATH, post(web_management::tab))
        .route(
            sodashitsu_protocol::workspace_organization::PATH,
            get(workspace_organization::available).post(workspace_organization::manage),
        )
        .route(
            "/api/v1/workspace-organization/items",
            get(workspace_organization::items),
        )
        .route(
            sodashitsu_protocol::local_tui::ARRANGE_PANE_PATH,
            post(pane_arrangement::manage),
        )
        .route(
            sodashitsu_protocol::local_tui::MOVE_PANE_PATH,
            post(pane_transfer::manage),
        )
        .route(
            "/api/v1/terminal/move-pane/screen",
            post(pane_transfer::capture),
        );
    #[cfg(not(target_os = "linux"))]
    let router = Router::new();
    complete_router(router, shared)
}

#[cfg(target_os = "linux")]
pub(in crate::runtime) fn local_terminal_router(shared: Arc<Shared>) -> Router {
    complete_router(
        Router::new()
            .route(
                sodashitsu_protocol::workspace_organization::PATH,
                get(workspace_organization::available).post(workspace_organization::manage),
            )
            .route(
                "/api/v1/workspace-organization/items",
                get(workspace_organization::items),
            )
            .route(
                sodashitsu_protocol::local_tui::MOVE_PANE_PATH,
                post(pane_transfer::manage),
            )
            .route(
                sodashitsu_protocol::local_tui::ARRANGE_PANE_PATH,
                post(pane_arrangement::manage),
            )
            .route(
                sodashitsu_protocol::local_tui::MANAGE_PANE_PATH,
                post(pane_management::manage),
            )
            .route(
                sodashitsu_protocol::local_tui::MANAGE_WORKSPACE_PATH,
                post(workspace_management::manage),
            )
            .route(
                sodashitsu_protocol::local_tui::MANAGE_TAB_PATH,
                post(tab_management::manage),
            )
            .route(
                sodashitsu_protocol::local_tui::INITIAL_TAB_PATH,
                post(initial_terminal_tab),
            )
            .route(
                sodashitsu_protocol::local_tui::FOCUS_TAB_PATH,
                post(focus_terminal_tab),
            )
            .route(
                sodashitsu_protocol::local_tui::ZOOM_TAB_PATH,
                post(zoom_terminal_tab),
            )
            .route(
                &format!(
                    "{}/{{direction}}",
                    sodashitsu_protocol::local_tui::SPLIT_TAB_PATH
                ),
                post(split_terminal_tab),
            ),
        shared,
    )
}

fn complete_router(router: Router<Arc<Shared>>, shared: Arc<Shared>) -> Router {
    #[cfg(target_os = "linux")]
    let router = router
        .route("/api/v1/cdp-view", get(super::cdp_share::viewer))
        .route("/desktop-cdp", get(super::cdp_share::bridge))
        .route(
            "/api/v1/desktop-share",
            get(super::desktop_share::websocket),
        )
        .route(
            "/api/v1/desktop-settings",
            get(super::desktop_share::get_settings)
                .post(super::desktop_share::set_settings)
                .layer(axum::extract::DefaultBodyLimit::max(8192)),
        )
        .route(
            "/api/v1/assistant/settings",
            get(super::assistant_settings::get)
                .post(super::assistant_settings::set)
                .layer(axum::extract::DefaultBodyLimit::max(8192)),
        )
        .merge(terminal_files::routes())
        .merge(machines::routes())
        .merge(clipboard_image::routes())
        .merge(dropped_file::routes())
        .merge(schedules::routes())
        .merge(reminders::routes())
        .merge(super::web_extras::routes());
    router
        .merge(files::routes())
        .merge(work::routes())
        .merge(agents::routes())
        .route("/", get(super::assets::serve))
        .route("/desktop-view", get(super::assets::serve))
        .route("/desktop-host", get(super::assets::serve))
        .route("/display-artifacts", any(artifacts::serve))
        .route("/display-artifacts/{*rest}", any(artifacts::serve))
        .route("/assets/app.js", get(super::assets::serve))
        .route("/assets/app.css", get(super::assets::serve))
        .route("/assets/microphoneWorklet.js", get(super::assets::serve))
        .route("/theme-boot.js", get(super::assets::serve))
        .route("/logo.svg", get(super::assets::serve))
        .route("/favicon.ico", get(super::assets::serve))
        .route("/display/static.html", get(super::assets::serve))
        .route("/display/script.html", get(super::assets::serve))
        .route("/ask-view/{*path}", get(super::assets::serve))
        .route("/fonts/nerd-symbols.ttf", get(super::assets::serve))
        .route(
            "/fonts/nerd-symbols/SymbolsNerdFontMono-Regular.ttf",
            get(super::assets::serve),
        )
        .route("/licenses/web.txt", get(super::assets::serve))
        .route(
            "/health",
            get(|| async { Json(json!({"product":"sodashitsu","api_version":1,"ready":true})) }),
        )
        .route("/api/v1/login", post(login_settings::login))
        .route(
            "/api/v1/login-settings",
            get(login_settings::get).post(login_settings::post),
        )
        .route("/api/v1/logout", post(logout))
        .route("/api/v1/session", get(get_session))
        .route(
            sodashitsu_protocol::browser_context::PATH,
            get(browser_context::get),
        )
        .route("/api/v1/state", get(state))
        .route("/api/v1/apps/catalog", post(apps::catalog))
        .route("/api/v1/apps/change", post(apps::change))
        .route("/api/v1/apps/operation", post(apps::operation))
        .route("/api/v1/plugin-operations/list", post(apps::plugin_list))
        .route("/api/v1/plugin-operations/call", post(apps::plugin_call))
        .route(
            "/api/v1/plugin-operations/operation",
            post(apps::plugin_operation),
        )
        .route("/api/v1/extensions", get(extensions))
        .route("/api/v1/extension-notices", get(extension_notices_list))
        .route(
            "/api/v1/extension-notices/confirm-open",
            post(extension_notices_confirm_open),
        )
        .route("/api/v1/extensions/approvals", get(extension_approvals))
        .route(
            "/api/v1/extensions/package-candidates",
            get(extension_package_candidates),
        )
        .route("/api/v1/extensions/{action}", post(extension_operation))
        .route(
            "/api/v1/extension-registrations/{action}",
            post(registrations::handle),
        )
        .route("/api/v1/displays/{action}", post(displays::display))
        .route(
            "/api/v1/display-settings/{action}",
            post(displays::preferences),
        )
        .route("/api/v1/ws", get(websocket))
        .route(
            sodashitsu_protocol::terminal_launch::PATH,
            post(terminal_launch::create).layer(axum::extract::DefaultBodyLimit::max(
                sodashitsu_protocol::terminal_launch::MAX_BODY,
            )),
        )
        .route("/api/v1/workspaces", post(create_workspace))
        .route("/api/v1/workspace-operations", post(workspace_operation))
        .route(
            "/api/v1/workspaces/{id}",
            axum::routing::delete(remove_workspace),
        )
        .route("/api/v1/panes/{id}", get(pane_info))
        .route("/api/v1/panes/{id}/status", get(pane_status))
        .route("/api/v1/panes/{id}/{action}", post(pane_action))
        .layer(middleware::from_fn_with_state(shared.clone(), admit))
        .with_state(shared)
}
