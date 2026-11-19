//! Operator requests use the native login and a current, same-login screen.
use super::{Failure, input, response};
use crate::runtime::{
    http::{Shared, single},
    operator_requests as broker,
};
use axum::{
    body::Bytes,
    extract::State,
    http::{HeaderMap, header},
    response::{IntoResponse, Response},
};
use sodashitsu_tasks::{
    Id,
    operator::{BODY_BYTES, Request},
};
use std::sync::Arc;

pub(super) const PATH: &str = "/api/v1/work/operator-request";
pub(super) const MAX_BODY_BYTES: usize = BODY_BYTES;

pub(super) async fn execute(
    State(shared): State<Arc<Shared>>,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    let deadline = broker::deadline();
    response(
        async {
            if shared.actor.is_some() {
                return Err(Failure::NotFound);
            }
            let caller = input(&headers, &shared)?;
            let request = Request::parse(&body).map_err(|_| Failure::Invalid)?;
            let connection = match &request {
                Request::Create(_) | Request::List { .. } => None,
                _ => {
                    let text =
                        single(&headers, "soda-connection-id").ok_or(Failure::Unauthorized)?;
                    Some(Id::parse(text).map_err(|_| Failure::Invalid)?.as_uuid())
                }
            };
            let reply = match request {
                Request::Launch { request, claim } => shared.operator_requests.submit_launch(
                    caller,
                    connection.ok_or(Failure::Unauthorized)?,
                    request,
                    claim,
                    deadline,
                ),
                request => {
                    shared
                        .operator_requests
                        .handle(caller, connection, request, deadline)
                        .await
                }
            }
            .map_err(failure)?;
            let body = reply.encode().map_err(|_| Failure::Internal)?;
            Ok(([(header::CONTENT_TYPE, "application/json")], body).into_response())
        }
        .await,
    )
}

pub(super) fn failure(error: broker::Failure) -> Failure {
    match error {
        broker::Failure::Invalid => Failure::Invalid,
        broker::Failure::Unauthorized => Failure::Unauthorized,
        broker::Failure::NotFound => Failure::NotFound,
        broker::Failure::Changed => Failure::Changed,
        broker::Failure::Busy => Failure::Busy,
        broker::Failure::Cancelled => Failure::Cancelled,
        broker::Failure::Unavailable => Failure::Io,
        broker::Failure::Internal => Failure::Internal,
    }
}

#[cfg(test)]
mod tests;
