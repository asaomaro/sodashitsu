//! Approve a selected B request on A and observe its A-local activation.
use super::{Failure, Shared, input, operator::failure, response, single};
use axum::{
    body::Bytes,
    extract::State,
    http::{HeaderMap, StatusCode, header},
    response::{IntoResponse, Response},
};
use sodashitsu_tasks::{Id, machine_launch::Request};
use std::sync::Arc;

pub(super) use sodashitsu_tasks::machine_launch::{BODY_BYTES, PATH};

pub(super) async fn execute(
    State(shared): State<Arc<Shared>>,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    response((|| {
        if shared.actor.is_some() {
            return Err(Failure::NotFound);
        }
        let caller = input(&headers, &shared)?;
        let screen = single(&headers, "soda-connection-id").ok_or(Failure::Unauthorized)?;
        let screen = Id::parse(screen).map_err(|_| Failure::Invalid)?;
        let request = Request::parse(&body).map_err(|_| Failure::Invalid)?;
        let machines = shared.machines.get().ok_or(Failure::Unsupported)?;
        let receipt = shared
            .operator_requests
            .machine_launch(caller, screen, request, machines, &shared.files)
            .map_err(failure)?;
        let body = receipt.encode().map_err(|_| Failure::Internal)?;
        let status = match request {
            Request::Launch { .. } => StatusCode::ACCEPTED,
            Request::Status { .. } => StatusCode::OK,
        };
        Ok((status, [(header::CONTENT_TYPE, "application/json")], body).into_response())
    })())
}
