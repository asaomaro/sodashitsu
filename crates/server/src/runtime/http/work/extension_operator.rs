use super::{Failure, Shared, input, response, single};
use crate::runtime::Error;
use axum::{
    Json,
    body::Bytes,
    extract::State,
    http::HeaderMap,
    response::{IntoResponse, Response},
};
use serde_json::json;
use sodashitsu_tasks::{
    Id,
    extension_operator::{HTTP_BODY_BYTES, HttpRequest},
};
use std::sync::Arc;

pub(super) const PATH: &str = "/api/v1/work/extension-operator-request";
pub(super) const BODY_BYTES: usize = HTTP_BODY_BYTES;

pub(super) async fn execute(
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
            let request = HttpRequest::parse(&body).map_err(|_| Failure::Invalid)?;
            let tasks = shared.extensions.tasks().ok_or(Failure::Unsupported)?;
            let payload = match request {
                HttpRequest::List {
                    workspace_id,
                    after_request_id,
                } => tasks
                    .list_operator_requests(&caller, workspace_id, after_request_id)
                    .await
                    .map_err(failure)?,
                HttpRequest::Reject(request) => {
                    let connection =
                        single(&headers, "soda-connection-id").ok_or(Failure::Unauthorized)?;
                    let connection = Id::parse(connection).map_err(|_| Failure::Invalid)?;
                    let grant = caller.connection(connection.as_uuid()).map_err(failure)?;
                    let summary = tasks
                        .reject_operator_request(&caller, &grant, request.request_id)
                        .await
                        .map_err(failure)?;
                    json!({"request": summary.to_value()})
                }
            };
            Ok(Json(payload).into_response())
        }
        .await,
    )
}

fn failure(error: Error) -> Failure {
    match error {
        Error::Unauthorized => Failure::Unauthorized,
        Error::NotFound => Failure::NotFound,
        Error::Conflict => Failure::Changed,
        Error::Busy => Failure::Busy,
        Error::InvalidInput => Failure::Invalid,
        Error::Closed => Failure::Cancelled,
        Error::Unavailable => Failure::Io,
        _ => Failure::Internal,
    }
}

#[cfg(test)]
mod tests;
