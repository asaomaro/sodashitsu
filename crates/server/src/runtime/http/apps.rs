//! App UI reads use the actual websocket connection capability.
use super::*;
pub(super) async fn catalog(
    State(shared): State<Arc<Shared>>,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    let (secret, grant) = match displays::grant(&headers, &shared) {
        Ok(v) => v,
        Err(e) => return operation_error(e),
    };
    let workspace = (|| {
        if single(&headers, "content-type").and_then(|v| v.split(';').next())
            != Some("application/json")
        {
            return Err(super::super::Error::InvalidInput);
        }
        let value = sodashitsu_protocol::json::parse(
            &body,
            sodashitsu_protocol::json::Limits {
                input_bytes: 1024,
                output_bytes: 1024,
                max_depth: 2,
                max_nodes: 4,
            },
        )
        .map_err(|_| super::super::Error::InvalidInput)?;
        let object = value.as_object().ok_or(super::super::Error::InvalidInput)?;
        if object.len() != 1 {
            return Err(super::super::Error::InvalidInput);
        }
        sodashitsu_apps::Id::parse(
            object
                .get("workspace_id")
                .and_then(serde_json::Value::as_str)
                .ok_or(super::super::Error::InvalidInput)?,
        )
        .map_err(|_| super::super::Error::InvalidInput)
    })();
    let workspace = match workspace {
        Ok(id) => id,
        Err(_) => return operation_error(super::super::Error::InvalidInput),
    };
    let caller = match shared.apps.caller(secret) {
        Ok(c) => c,
        Err(e) => return operation_error(e),
    };
    match shared.apps.catalog(&caller, &grant, workspace) {
        Ok(value) => Json(value).into_response(),
        Err(e) => operation_error(e),
    }
}
pub(super) async fn change(
    State(shared): State<Arc<Shared>>,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    let result = (|| {
        let (secret, grant) = displays::grant(&headers, &shared)?;
        if single(&headers, "content-type").and_then(|v| v.split(';').next())
            != Some("application/json")
        {
            return Err(super::super::Error::InvalidInput);
        }
        let request = sodashitsu_apps::ConfigRequest::parse(&body).map_err(|e| {
            if e == sodashitsu_apps::Error::Limit {
                super::super::Error::ObservationLimit
            } else {
                super::super::Error::InvalidInput
            }
        })?;
        shared
            .apps
            .change(shared.apps.caller(secret)?, grant, request)
    })();
    match result {
        Ok(value) => (StatusCode::ACCEPTED, Json(value)).into_response(),
        Err(e) => operation_error(e),
    }
}
pub(super) async fn operation(
    State(shared): State<Arc<Shared>>,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    let result = (|| {
        let (secret, grant) = displays::grant(&headers, &shared)?;
        if single(&headers, "content-type").and_then(|v| v.split(';').next())
            != Some("application/json")
        {
            return Err(super::super::Error::InvalidInput);
        }
        let value = sodashitsu_protocol::json::parse(
            &body,
            sodashitsu_protocol::json::Limits {
                input_bytes: 1024,
                output_bytes: 1024,
                max_depth: 2,
                max_nodes: 4,
            },
        )
        .map_err(|_| super::super::Error::InvalidInput)?;
        let object = value.as_object().ok_or(super::super::Error::InvalidInput)?;
        if object.len() != 1 {
            return Err(super::super::Error::InvalidInput);
        }
        let id = sodashitsu_apps::Id::parse(
            object
                .get("operation_id")
                .and_then(serde_json::Value::as_str)
                .ok_or(super::super::Error::InvalidInput)?,
        )
        .map_err(|_| super::super::Error::InvalidInput)?;
        shared
            .apps
            .config_operation(&shared.apps.caller(secret)?, &grant, id)
    })();
    match result {
        Ok(value) => Json(value).into_response(),
        Err(e) => operation_error(e),
    }
}
pub(super) async fn plugin(
    State(shared): State<Arc<Shared>>,
    headers: HeaderMap,
    Path(method): Path<String>,
    body: Bytes,
) -> Response {
    let result = (|| {
        if !authenticated(&headers, &shared) {
            return Err(super::super::Error::Unauthorized);
        }
        let caller = shared
            .apps
            .caller(session(&headers, &shared).ok_or(super::super::Error::Unauthorized)?)?;
        if single(&headers, "content-type").and_then(|v| v.split(';').next())
            != Some("application/json")
        {
            return Err(super::super::Error::InvalidInput);
        }
        if method == "call" {
            let request = sodashitsu_apps::CallRequest::parse(&body).map_err(|e| {
                if e == sodashitsu_apps::Error::Limit {
                    super::super::Error::ObservationLimit
                } else {
                    super::super::Error::InvalidInput
                }
            })?;
            return shared.apps.semantic_call(caller, request);
        }
        let value = sodashitsu_protocol::json::parse(
            &body,
            sodashitsu_protocol::json::Limits {
                input_bytes: 6144,
                output_bytes: 6144,
                max_depth: 3,
                max_nodes: 32,
            },
        )
        .map_err(|_| super::super::Error::InvalidInput)?;
        let object = value.as_object().ok_or(super::super::Error::InvalidInput)?;
        match method.as_str() {
            "list" => {
                if object.len() != 2 {
                    return Err(super::super::Error::InvalidInput);
                }
                let key = sodashitsu_apps::ExtensionKey::parse(
                    object
                        .get("extension_key")
                        .and_then(serde_json::Value::as_str)
                        .ok_or(super::super::Error::InvalidInput)?,
                )
                .map_err(|_| super::super::Error::InvalidInput)?;
                let target = sodashitsu_apps::Selector::from_value(
                    object
                        .get("target")
                        .cloned()
                        .ok_or(super::super::Error::InvalidInput)?,
                )
                .map_err(|_| super::super::Error::InvalidInput)?;
                shared.apps.list_operations(&caller, &key, &target)
            }
            "operation" => {
                if object.len() != 1 {
                    return Err(super::super::Error::InvalidInput);
                }
                let id = sodashitsu_apps::Id::parse(
                    object
                        .get("operation_id")
                        .and_then(serde_json::Value::as_str)
                        .ok_or(super::super::Error::InvalidInput)?,
                )
                .map_err(|_| super::super::Error::InvalidInput)?;
                shared.apps.call_operation(&caller, id)
            }
            _ => Err(super::super::Error::NotFound),
        }
    })();
    match result {
        Ok(value) => (
            if method == "call" {
                StatusCode::ACCEPTED
            } else {
                StatusCode::OK
            },
            Json(value),
        )
            .into_response(),
        Err(e) => operation_error(e),
    }
}
