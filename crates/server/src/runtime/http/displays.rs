//! Current screen endpoints. Opaque frame pages receive neither credential nor author body here.
use super::*;
use crate::runtime::{
    Error, Result,
    displays::{OperationDomain, settings},
    lifecycle::ConnectionGrant,
};
use serde_json::{Map, Value};
use sodashitsu_display::{Action, ClosedReason, Id, Target};
use sodashitsu_protocol::json::{self as native, Limits};
pub(super) const ACTION_BYTES: usize = 16 * 1024;
pub(super) fn large_action(request: &Request) -> bool {
    request.method() == axum::http::Method::POST
        && request.uri().path() == "/api/v1/displays/action"
}
pub(super) fn grant(headers: &HeaderMap, shared: &Shared) -> Result<(Secret, ConnectionGrant)> {
    if !authenticated(headers, shared) {
        return Err(Error::Unauthorized);
    }
    let secret = session(headers, shared).ok_or(Error::Unauthorized)?;
    let id = Id::parse(single(headers, "soda-connection-id").ok_or(Error::InvalidInput)?)
        .map_err(|_| Error::InvalidInput)?;
    let grant = shared
        .clients
        .connection(&shared.auth, secret.clone(), id.as_uuid())?;
    Ok((secret, grant))
}
fn parse(headers: &HeaderMap, bytes: &[u8], maximum: usize) -> Result<Value> {
    if single(headers, "content-type").and_then(|value| value.split(';').next())
        != Some("application/json")
    {
        return Err(Error::InvalidInput);
    }
    native::parse(
        bytes,
        Limits {
            input_bytes: maximum,
            output_bytes: maximum,
            max_depth: 8,
            max_nodes: 4096,
        },
    )
    .map_err(|error| match error {
        native::Error::InputLimit
        | native::Error::DepthLimit
        | native::Error::NodeLimit
        | native::Error::OutputLimit
        | native::Error::Allocation => Error::ObservationLimit,
        _ => Error::InvalidInput,
    })
}
fn fields<'a>(
    value: &'a Value,
    allowed: &[&str],
    required: &[&str],
) -> Result<&'a Map<String, Value>> {
    let object = value.as_object().ok_or(Error::InvalidInput)?;
    if object.keys().any(|key| !allowed.contains(&key.as_str()))
        || required.iter().any(|key| !object.contains_key(*key))
    {
        return Err(Error::InvalidInput);
    }
    Ok(object)
}
fn id(object: &Map<String, Value>, key: &str) -> Result<Id> {
    Id::parse(
        object
            .get(key)
            .and_then(Value::as_str)
            .ok_or(Error::InvalidInput)?,
    )
    .map_err(|_| Error::InvalidInput)
}
fn target(object: &Map<String, Value>) -> Result<Target> {
    Ok(Target::new(
        id(object, "pane_id")?,
        id(object, "id")?,
        id(object, "version")?,
    ))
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
pub(super) async fn display(
    State(shared): State<Arc<Shared>>,
    headers: HeaderMap,
    Path(method): Path<String>,
    body: Bytes,
) -> Response {
    let (secret, grant) = match grant(&headers, &shared) {
        Ok(value) => value,
        Err(error) => return operation_error(error),
    };
    let value = match parse(
        &headers,
        &body,
        if method == "action" {
            ACTION_BYTES
        } else {
            8192
        },
    ) {
        Ok(value) => value,
        Err(error) => return operation_error(error),
    };
    let result = (|| {
        if method == "operation" {
            let input = fields(&value, &["operation_id"], &["operation_id"])?;
            return Ok(response(
                shared.displays.operation(
                    &secret,
                    &grant,
                    id(input, "operation_id")?,
                    OperationDomain::Display,
                ),
                false,
            ));
        }
        if method == "content" {
            let input = fields(
                &value,
                &["pane_id", "id", "version"],
                &["pane_id", "id", "version"],
            )?;
            let content = shared.displays.content(grant, target(input)?)?;
            let len = content.len();
            let target = content.target();
            let mut response = content.into_body().into_response();
            for (name, value) in [
                ("content-type", "text/plain; charset=utf-8".to_owned()),
                ("content-length", len.to_string()),
                ("x-content-type-options", "nosniff".to_owned()),
                ("cache-control", "no-store".to_owned()),
                ("soda-display-id", target.id().to_string()),
                ("soda-display-version", target.version().to_string()),
                ("soda-display-bytes", len.to_string()),
            ] {
                response.headers_mut().insert(
                    axum::http::HeaderName::from_static(name),
                    value.parse().map_err(|_| Error::Internal)?,
                );
            }
            return Ok(response);
        }
        let (allowed, required) = match method.as_str() {
            "action" => (
                &["operation_id", "pane_id", "id", "version", "action", "data"][..],
                &["operation_id", "pane_id", "id", "version", "action"][..],
            ),
            "dismiss" => (
                &["operation_id", "pane_id", "id", "version"][..],
                &["operation_id", "pane_id", "id", "version"][..],
            ),
            "report" => (
                &["operation_id", "pane_id", "id", "version", "reason"][..],
                &["operation_id", "pane_id", "id", "version", "reason"][..],
            ),
            _ => return Err(Error::NotFound),
        };
        let input = fields(&value, allowed, required)?;
        let operation = id(input, "operation_id")?;
        let target = target(input)?;
        let result = if method == "action" {
            let mut action = Map::new();
            action.insert("action".into(), input["action"].clone());
            if let Some(data) = input.get("data") {
                action.insert("data".into(), data.clone());
            }
            let action = Action::from_value(&Value::Object(action)).map_err(|error| {
                if error == sodashitsu_display::Error::Limit {
                    Error::ObservationLimit
                } else {
                    Error::InvalidInput
                }
            })?;
            shared
                .displays
                .screen_action(&secret, grant, operation, target, action)
        } else {
            let reason = if method == "dismiss" {
                ClosedReason::Dismissed
            } else {
                match input["reason"].as_str() {
                    Some("navigated") => ClosedReason::Navigated,
                    Some("unresponsive") => ClosedReason::Unresponsive,
                    Some("focus_steal") => ClosedReason::FocusSteal,
                    Some("render_failed") => ClosedReason::RenderFailed,
                    _ => return Err(Error::InvalidInput),
                }
            };
            shared
                .displays
                .screen_close(&secret, grant, operation, target, reason)
        };
        Ok(response(result, true))
    })();
    match result {
        Ok(response) => response,
        Err(error) => operation_error(error),
    }
}
pub(super) async fn preferences(
    State(shared): State<Arc<Shared>>,
    headers: HeaderMap,
    Path(method): Path<String>,
    body: Bytes,
) -> Response {
    let (secret, grant) = match grant(&headers, &shared) {
        Ok(value) => value,
        Err(error) => return operation_error(error),
    };
    let value = match parse(&headers, &body, 8192) {
        Ok(value) => value,
        Err(error) => return operation_error(error),
    };
    let result = (|| match method.as_str() {
        "read" => {
            fields(&value, &[], &[])?;
            Ok(
                serde_json::to_value(shared.displays.read_preferences(&grant)?)
                    .map_err(|_| Error::Internal)?,
            )
        }
        "operation" => {
            let input = fields(&value, &["operation_id"], &["operation_id"])?;
            shared.displays.operation(
                &secret,
                &grant,
                id(input, "operation_id")?,
                OperationDomain::Settings,
            )
        }
        "change" => {
            let input = fields(
                &value,
                &["operation_id", "version", "script_html_enabled"],
                &["operation_id", "version", "script_html_enabled"],
            )?;
            shared.displays.settings_change(
                &secret,
                grant,
                id(input, "operation_id")?,
                settings::Change {
                    version: id(input, "version")?,
                    script_html_enabled: input["script_html_enabled"]
                        .as_bool()
                        .ok_or(Error::InvalidInput)?,
                },
            )
        }
        _ => Err(Error::NotFound),
    })();
    response(result, method == "change")
}
