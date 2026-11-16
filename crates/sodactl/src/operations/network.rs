use super::*;
use serde_json::Map;
use sodashitsu_apps::{CallTarget, Register, SelectorKind, limits};
use sodashitsu_protocol::json::{self as native, Limits};
const RESPONSE_BYTES: usize = 512 * 1024 + 4096;
fn budget(bytes: usize, depth: usize, nodes: usize) -> Limits {
    Limits {
        input_bytes: bytes,
        output_bytes: bytes,
        max_depth: depth,
        max_nodes: nodes,
    }
}
fn fields<'a>(value: &'a Value, keys: &[&str]) -> Result<&'a Map<String, Value>, Failure> {
    let object = value.as_object().ok_or_else(client::network)?;
    if object.len() != keys.len() || keys.iter().any(|key| !object.contains_key(*key)) {
        return Err(client::network());
    }
    Ok(object)
}
fn selected(target: &CallTarget, key: &str, selector: &Selector) -> bool {
    let id = match selector.kind() {
        SelectorKind::Workspace => target.workspace_id(),
        SelectorKind::Tab => target.tab_id(),
        SelectorKind::Pane => target.pane_id(),
        SelectorKind::Instance => target.instance_id(),
    };
    target.extension_key().as_str() == key
        && selector.id().matches(id)
        && selector
            .instance_id()
            .is_none_or(|id| id.matches(target.instance_id()))
}
fn list(value: &Value, key: &str, selector: &Selector) -> Result<(), Failure> {
    let object = fields(value, &["target", "operations"])?;
    let target = CallTarget::from_value(object["target"].clone()).map_err(|_| client::network())?;
    if !selected(&target, key, selector) {
        return Err(client::network());
    }
    let operations = object["operations"]
        .as_array()
        .filter(|v| v.len() <= limits::OPERATIONS)
        .ok_or_else(client::network)?;
    let mut converted = Vec::with_capacity(operations.len());
    let mut bytes = 0usize;
    for operation in operations {
        let op = fields(operation, &["name", "description", "input_schema_json"])?;
        let text = op["input_schema_json"]
            .as_str()
            .ok_or_else(client::network)?;
        bytes = bytes.checked_add(text.len()).ok_or_else(client::network)?;
        if bytes > limits::SCHEMAS_BYTES {
            return Err(client::network());
        }
        let schema = native::parse(
            text.as_bytes(),
            budget(
                limits::SCHEMA_BYTES,
                limits::REGISTER_DEPTH,
                limits::REGISTER_NODES,
            ),
        )
        .map_err(|_| client::network())?;
        converted
            .push(json!({"name":op["name"],"description":op["description"],"input_schema":schema}));
    }
    Register::from_value(json!({"operations":converted})).map_err(|_| client::network())?;
    Ok(())
}
fn record(value: &Value, id: Id) -> Result<(), Failure> {
    let object = fields(
        value,
        &[
            "operation_id",
            "domain",
            "status",
            "effect",
            "delivery",
            "cleanup_incomplete",
            "error",
            "result_json",
            "author_error",
        ],
    )?;
    if object["operation_id"] != json!(id)
        || object["domain"] != "call"
        || object["cleanup_incomplete"] != false
    {
        return Err(client::network());
    }
    let status = object["status"].as_str().ok_or_else(client::network)?;
    let effect = object["effect"].as_str().ok_or_else(client::network)?;
    let delivery = object["delivery"].as_str().ok_or_else(client::network)?;
    let error = match &object["error"] {
        Value::Null => None,
        Value::String(s)
            if !s.is_empty()
                && s.len() <= 64
                && s.bytes().all(|b| b.is_ascii_lowercase() || b == b'_') =>
        {
            Some(s.as_str())
        }
        _ => return Err(client::network()),
    };
    let result = match &object["result_json"] {
        Value::Null => None,
        Value::String(s) => {
            native::parse(
                s.as_bytes(),
                budget(
                    limits::RESULT_BYTES,
                    limits::RESULT_DEPTH,
                    limits::RESULT_NODES,
                ),
            )
            .map_err(|_| client::network())?;
            Some(s)
        }
        _ => return Err(client::network()),
    };
    let author = match &object["author_error"] {
        Value::Null => None,
        Value::String(s)
            if !s.is_empty()
                && s.len() <= limits::DESCRIPTION_BYTES
                && s.chars().count() <= limits::DESCRIPTION_SCALARS =>
        {
            Some(s)
        }
        _ => return Err(client::network()),
    };
    let valid = match (status, effect, delivery) {
        ("queued", "none", "queued") | ("running", "enqueued", "enqueued") => {
            error.is_none() && result.is_none() && author.is_none()
        }
        ("succeeded", "enqueued", "enqueued") => {
            error.is_none() && result.is_some() && author.is_none()
        }
        ("rejected", "none", "not_sent") => error.is_some() && result.is_none() && author.is_none(),
        ("rejected", "enqueued", "enqueued") => {
            error == Some("author_error") && result.is_none() && author.is_some()
        }
        ("uncertain", "enqueued", "enqueued") | ("uncertain", "unknown", "unknown") => {
            error.is_some() && result.is_none() && author.is_none()
        }
        _ => false,
    };
    if !valid {
        return Err(client::network());
    }
    Ok(())
}
pub(super) async fn execute(parsed: &Parsed) -> Result<Value, Failed> {
    let known_read = matches!(parsed.request, Request::Known(_));
    let before = |error| Failed {
        error,
        unknown: known_read,
        candidates: None,
    };
    let http = client::http(parsed.ca.clone()).await.map_err(before)?;
    let session = client::secret("SODA_SESSION").map_err(before)?;
    let is_call = matches!(parsed.request, Request::Call(_));
    let uncertain = |error| Failed {
        error,
        unknown: is_call || known_read,
        candidates: None,
    };
    let endpoint = parsed
        .url
        .join(&format!(
            "api/v1/plugin-operations/{}",
            parsed.request.route()
        ))
        .map_err(|_| before(client::network()))?;
    // No retry, WS registration or automatic mutation/poll on any outcome.
    let response = http
        .post(endpoint)
        .header(
            reqwest::header::COOKIE,
            format!("soda_rust_session={session}"),
        )
        .json(&parsed.request.value())
        .send()
        .await
        .map_err(|_| uncertain(client::network()))?;
    if !response.status().is_success() {
        let code = if response.status() == 401 { 3 } else { 1 };
        let rejected = matches!(
            response.status().as_u16(),
            400 | 401 | 403 | 404 | 409 | 413 | 429
        );
        return Err(Failed {
            candidates: if response.status() == 409 {
                candidates(parsed, &http, &session).await
            } else {
                None
            },
            unknown: known_read || is_call && !rejected,
            error: Failure {
                name: if code == 3 {
                    "AuthenticationError"
                } else {
                    "RequestRejected"
                },
                message: "operation request rejected".into(),
                code,
            },
        });
    }
    let expected = if is_call { 202 } else { 200 };
    let mut types = response
        .headers()
        .get_all(reqwest::header::CONTENT_TYPE)
        .iter();
    let content = types
        .next()
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.split(';').next());
    if response.status().as_u16() != expected
        || content != Some("application/json")
        || types.next().is_some()
    {
        return Err(uncertain(client::network()));
    }
    let bytes = client::bounded_body(response, RESPONSE_BYTES)
        .await
        .map_err(uncertain)?;
    let value = native::parse(&bytes, budget(RESPONSE_BYTES, 16, 16384))
        .map_err(|_| uncertain(client::network()))?;
    match &parsed.request {
        Request::List { key, target } => list(&value, key, target),
        Request::Call(request) => record(&value, request.call_id()),
        Request::Known(id) => record(&value, *id),
    }
    .map_err(uncertain)?;
    Ok(value)
}

// Current-state hints after a conflict are read-only, never a new call target.
async fn candidates(parsed: &Parsed, http: &reqwest::Client, session: &str) -> Option<Vec<Id>> {
    let (key, selector) = match &parsed.request {
        Request::List { key, target } => (key.as_str(), target),
        Request::Call(r) => (r.extension_key().as_str(), r.target()),
        Request::Known(_) => return None,
    };
    if selector.kind() == SelectorKind::Instance || selector.instance_id().is_some() {
        return None;
    }
    let endpoint = parsed.url.join("api/v1/state").ok()?;
    let response = http
        .get(endpoint)
        .header(
            reqwest::header::COOKIE,
            format!("soda_rust_session={session}"),
        )
        .send()
        .await
        .ok()?;
    let bytes = client::bounded_body(response, 4 * 1024 * 1024 + 8192)
        .await
        .ok()?;
    let document = sodashitsu_domain::SessionDocument::parse(&bytes).ok()?;
    let mut ids = Vec::new();
    for workspace in &document.snapshot().workspaces {
        for tab in &workspace.tabs {
            for pane in &tab.panes {
                let scope = match selector.kind() {
                    SelectorKind::Workspace => workspace.id,
                    SelectorKind::Tab => tab.id,
                    SelectorKind::Pane => pane.id,
                    SelectorKind::Instance => return None,
                };
                if !selector.id().matches(Id::parse(&scope.to_string()).ok()?) {
                    continue;
                }
                if let sodashitsu_domain::PaneContent::App { binding } = &pane.content
                    && binding.extension_key == key
                {
                    ids.push(Id::parse(&binding.id.to_string()).ok()?);
                }
                for view in &tab.views {
                    if view.pane_id == pane.id && view.extension_key == key {
                        ids.push(Id::parse(&view.id.to_string()).ok()?);
                    }
                }
            }
        }
    }
    ids.sort();
    ids.dedup();
    if ids.len() > 1 && ids.len() <= 128 {
        Some(ids)
    } else {
        None
    }
}
