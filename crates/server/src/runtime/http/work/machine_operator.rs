use super::{Failure, Shared, input, response};
use crate::runtime::{Error, machines::proxy::OperatorFailure};
use axum::{
    Json,
    body::Bytes,
    extract::State,
    http::HeaderMap,
    response::{IntoResponse, Response},
};
use serde_json::Value;
use sodashitsu_protocol::json::{self as bounded, Limits};
use sodashitsu_tasks::{
    Id,
    extension_operator::page,
    machine_operator::{Reply, Request},
};
use std::sync::Arc;
use uuid::Uuid;

pub(super) const PATH: &str = "/api/v1/work/machine-extension-operator-requests";
pub(super) const BODY_BYTES: usize = sodashitsu_tasks::machine_operator::REQUEST_BYTES;

struct Selection {
    scope_id: Uuid,
    connection_id: Uuid,
    request: Request,
}

fn id(value: &Value) -> Result<Id, Failure> {
    Id::parse(value.as_str().ok_or(Failure::Invalid)?).map_err(|_| Failure::Invalid)
}

impl Selection {
    fn parse(body: &[u8]) -> Result<Self, Failure> {
        let value = bounded::parse(
            body,
            Limits {
                input_bytes: BODY_BYTES,
                output_bytes: BODY_BYTES,
                max_depth: 2,
                max_nodes: 12,
            },
        )
        .map_err(|_| Failure::Invalid)?;
        let root = value.as_object().ok_or(Failure::Invalid)?;
        if root.keys().any(|item| {
            !matches!(
                item.as_str(),
                "scope_id" | "connection_id" | "workspace_id" | "after_request_id"
            )
        }) {
            return Err(Failure::Invalid);
        }
        Ok(Self {
            scope_id: id(&value["scope_id"])?.as_uuid(),
            connection_id: id(&value["connection_id"])?.as_uuid(),
            request: Request::List {
                workspace_id: id(&value["workspace_id"])?,
                after_request_id: root.get("after_request_id").map(id).transpose()?,
            },
        })
    }
}

pub(super) async fn list(
    State(shared): State<Arc<Shared>>,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    response(
        async {
            if shared.actor.is_some() {
                return Err(Failure::NotFound);
            }
            let caller = input(&headers, &shared)?;
            let selection = Selection::parse(&body)?;
            let service = shared.machines.get().ok_or(Failure::Unsupported)?;
            let scope = service
                .pin_current(&caller, selection.scope_id, selection.connection_id)
                .map_err(failure)?;
            let reply = service
                .relay
                .operator(&scope, &caller, &selection.request, None)
                .await
                .map_err(|error| match error {
                    OperatorFailure::Before(reason) | OperatorFailure::Refused(reason) => {
                        failure(reason)
                    }
                    OperatorFailure::Unconfirmed => Failure::Io,
                })?;
            let Reply::Listed {
                requests,
                next_after_request_id,
                ..
            } = reply
            else {
                return Err(Failure::Internal);
            };
            let page =
                page(&requests, next_after_request_id.is_some()).map_err(|_| Failure::Internal)?;
            Ok(Json(page).into_response())
        }
        .await,
    )
}

fn failure(error: Error) -> Failure {
    match error {
        Error::Unauthorized => Failure::Unauthorized,
        Error::InvalidInput => Failure::Invalid,
        Error::NotFound => Failure::NotFound,
        Error::Conflict | Error::Closed => Failure::Changed,
        Error::Busy => Failure::Busy,
        Error::Unsupported => Failure::Unsupported,
        Error::Unavailable => Failure::Io,
        _ => Failure::Internal,
    }
}
