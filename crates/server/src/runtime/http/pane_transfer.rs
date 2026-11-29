use super::{Shared, session, single, target};
use axum::{
    Json,
    body::Bytes,
    extract::State,
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Response},
};
use sodashitsu_protocol::local_tui::{
    TransferRejection as Rejection, TransferReply as Reply, TransferRequest,
};
use std::sync::Arc;

#[derive(Clone)]
enum Failure {
    Rejected(Rejection),
    Unknown,
}

pub(super) fn sanitize(response: &Response) -> Option<Response> {
    response.extensions().get::<Failure>().cloned().map(failure)
}
fn failure(value: Failure) -> Response {
    let (status, reply) = match &value {
        Failure::Rejected(code) => (
            match code {
                Rejection::InvalidInput => StatusCode::BAD_REQUEST,
                Rejection::Unauthorized => StatusCode::UNAUTHORIZED,
                Rejection::Busy => StatusCode::TOO_MANY_REQUESTS,
                _ => StatusCode::CONFLICT,
            },
            Reply::Rejected { code: code.clone() },
        ),
        Failure::Unknown => (StatusCode::SERVICE_UNAVAILABLE, Reply::OutcomeUnknown {}),
    };
    let mut response = (status, Json(reply)).into_response();
    response.extensions_mut().insert(value);
    response
}
fn rejected(code: Rejection) -> Response {
    failure(Failure::Rejected(code))
}
fn unknown() -> Response {
    failure(Failure::Unknown)
}
pub(super) async fn manage(
    State(shared): State<Arc<Shared>>,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    let Some(secret) = session(&headers, &shared) else {
        return rejected(Rejection::Unauthorized);
    };
    let Some(connection) = single(&headers, "soda-connection-id").and_then(|id| target(id).ok())
    else {
        return rejected(Rejection::InvalidInput);
    };
    let Ok(grant) = shared
        .clients
        .connection(&shared.auth, secret.clone(), connection)
    else {
        return rejected(Rejection::Unauthorized);
    };
    if !grant.is_normal_for(&shared.clients) {
        return rejected(Rejection::Unauthorized);
    }
    if single(&headers, "content-type") != Some("application/json") {
        return rejected(Rejection::InvalidInput);
    }
    let Ok(request) = serde_json::from_slice::<TransferRequest>(&body) else {
        return rejected(Rejection::InvalidInput);
    };
    match shared
        .panes
        .call(
            secret,
            super::super::panes::Operation::TransferTerminalPane(request, grant),
        )
        .await
    {
        Ok(value) => match serde_json::from_value::<Reply>(value) {
            Ok(Reply::Ok { result }) => Json(Reply::Ok { result }).into_response(),
            Ok(Reply::Rejected { code }) => rejected(code),
            _ => unknown(),
        },
        Err(super::super::Error::Busy) => rejected(Rejection::Busy),
        Err(super::super::Error::Unauthorized) => rejected(Rejection::Unauthorized),
        Err(_) => unknown(),
    }
}
