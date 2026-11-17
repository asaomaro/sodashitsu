//! Current app HTTP surface. Policy describes endpoints, never a capability;
//! actual session/connection factories run before bounded body collection and
//! each handler rechecks them after collection.
use super::*;
use crate::runtime::{Error, Result, caller::CallerGrant, lifecycle::ConnectionGrant};
use serde_json::{Map, Value};
use sodashitsu_apps::{CallRequest, ConfigRequest, ExtensionKey, Id, Selector, limits};
use sodashitsu_protocol::json::{self as native, Limits};
#[derive(Clone, Copy)]
enum Access {
    View,
    Session,
}
fn policy(request: &Request) -> Option<(Access, usize)> {
    if request.method() != axum::http::Method::POST {
        return None;
    }
    match request.uri().path() {
        "/api/v1/apps/catalog" | "/api/v1/apps/operation" => Some((Access::View, 1024)),
        "/api/v1/apps/change" => Some((Access::View, limits::CONFIG_BYTES)),
        "/api/v1/plugin-operations/list" => Some((Access::Session, 6144)),
        "/api/v1/plugin-operations/call" => Some((Access::Session, limits::API_CALL_BYTES)),
        "/api/v1/plugin-operations/operation" => Some((Access::Session, 1024)),
        _ => None,
    }
}
pub(super) fn body_limit(request: &Request) -> Option<usize> {
    policy(request).map(|(_, bytes)| bytes)
}
fn caller(headers: &HeaderMap, shared: &Shared) -> Result<CallerGrant> {
    if !authenticated(headers, shared) {
        return Err(Error::Unauthorized);
    }
    shared
        .apps
        .caller(session(headers, shared).ok_or(Error::Unauthorized)?)
}
fn viewer(headers: &HeaderMap, shared: &Shared) -> Result<(CallerGrant, ConnectionGrant)> {
    let (secret, grant) = displays::grant(headers, shared)?;
    Ok((shared.apps.caller(secret)?, grant))
}
pub(super) fn preflight(request: &Request, shared: &Shared) -> Result<()> {
    match policy(request) {
        Some((Access::View, _)) => viewer(request.headers(), shared).map(|_| ()),
        Some((Access::Session, _)) => caller(request.headers(), shared).map(|_| ()),
        None if request.method() == axum::http::Method::POST
            && ["/api/v1/apps/", "/api/v1/plugin-operations/"]
                .iter()
                .any(|prefix| request.uri().path().starts_with(prefix)) =>
        {
            Err(Error::NotFound)
        }
        None => Ok(()),
    }
}
fn content_type(headers: &HeaderMap) -> Result<()> {
    if single(headers, "content-type").and_then(|value| value.split(';').next())
        == Some("application/json")
    {
        Ok(())
    } else {
        Err(Error::InvalidInput)
    }
}
fn core_error(error: sodashitsu_apps::Error) -> Error {
    if error == sodashitsu_apps::Error::Limit {
        Error::ObservationLimit
    } else {
        Error::InvalidInput
    }
}
fn json(
    headers: &HeaderMap,
    body: &[u8],
    bytes: usize,
    depth: usize,
    nodes: usize,
) -> Result<Value> {
    content_type(headers)?;
    native::parse(
        body,
        Limits {
            input_bytes: bytes,
            output_bytes: bytes,
            max_depth: depth,
            max_nodes: nodes,
        },
    )
    .map_err(|error| match error {
        native::Error::InputLimit
        | native::Error::OutputLimit
        | native::Error::DepthLimit
        | native::Error::NodeLimit
        | native::Error::Allocation => Error::ObservationLimit,
        _ => Error::InvalidInput,
    })
}
fn fields<'a>(value: &'a Value, keys: &[&str]) -> Result<&'a Map<String, Value>> {
    let object = value.as_object().ok_or(Error::InvalidInput)?;
    if object.len() != keys.len() || keys.iter().any(|key| !object.contains_key(*key)) {
        return Err(Error::InvalidInput);
    }
    Ok(object)
}
fn id(headers: &HeaderMap, body: &[u8], key: &str) -> Result<Id> {
    let value = json(headers, body, 1024, 2, 4)?;
    let object = fields(&value, &[key])?;
    Id::parse(object[key].as_str().ok_or(Error::InvalidInput)?).map_err(core_error)
}
fn response(result: Result<Value>, accepted: bool) -> Response {
    match result {
        Ok(value) => (
            if accepted {
                StatusCode::ACCEPTED
            } else {
                StatusCode::OK
            },
            Json(value),
        )
            .into_response(),
        Err(error) => operation_error(error),
    }
}
pub(super) async fn catalog(
    State(shared): State<Arc<Shared>>,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    response(
        (|| {
            let (caller, grant) = viewer(&headers, &shared)?;
            shared
                .apps
                .catalog(&caller, &grant, id(&headers, &body, "workspace_id")?)
        })(),
        false,
    )
}
pub(super) async fn change(
    State(shared): State<Arc<Shared>>,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    response(
        (|| {
            let (caller, grant) = viewer(&headers, &shared)?;
            content_type(&headers)?;
            shared.apps.change(
                caller,
                grant,
                ConfigRequest::parse(&body).map_err(core_error)?,
            )
        })(),
        true,
    )
}
pub(super) async fn operation(
    State(shared): State<Arc<Shared>>,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    response(
        (|| {
            let (caller, grant) = viewer(&headers, &shared)?;
            shared
                .apps
                .config_operation(&caller, &grant, id(&headers, &body, "operation_id")?)
        })(),
        false,
    )
}
#[derive(Clone, Copy, PartialEq, Eq)]
enum PluginMethod {
    List,
    Call,
    Operation,
}
pub(super) async fn plugin_list(
    State(shared): State<Arc<Shared>>,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    plugin(shared, headers, body, PluginMethod::List)
}
pub(super) async fn plugin_call(
    State(shared): State<Arc<Shared>>,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    plugin(shared, headers, body, PluginMethod::Call)
}
pub(super) async fn plugin_operation(
    State(shared): State<Arc<Shared>>,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    plugin(shared, headers, body, PluginMethod::Operation)
}
fn plugin(shared: Arc<Shared>, headers: HeaderMap, body: Bytes, method: PluginMethod) -> Response {
    response(
        (|| {
            let caller = caller(&headers, &shared)?;
            match method {
                PluginMethod::Call => {
                    content_type(&headers)?;
                    shared
                        .apps
                        .semantic_call(caller, CallRequest::parse(&body).map_err(core_error)?)
                }
                PluginMethod::Operation => shared
                    .apps
                    .call_operation(&caller, id(&headers, &body, "operation_id")?),
                PluginMethod::List => {
                    let value = json(&headers, &body, 6144, 3, 32)?;
                    let object = fields(&value, &["extension_key", "target"])?;
                    let key = ExtensionKey::parse(
                        object["extension_key"]
                            .as_str()
                            .ok_or(Error::InvalidInput)?,
                    )
                    .map_err(core_error)?;
                    let target =
                        Selector::from_value(object["target"].clone()).map_err(core_error)?;
                    shared.apps.list_operations(&caller, &key, &target)
                }
            }
        })(),
        method == PluginMethod::Call,
    )
}
