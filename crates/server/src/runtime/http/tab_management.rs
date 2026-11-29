use super::{Shared, session, single, target};
use axum::{
    Json,
    body::Bytes,
    extract::State,
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Response},
};
use sodashitsu_protocol::local_tui::{
    TabManagementRejection as Rejection, TabManagementReply as Reply, TabManagementRequest,
};
use std::sync::Arc;

#[derive(Clone, Copy)]
pub(super) enum Failure {
    Rejected(Rejection),
    Unknown,
}

pub(super) fn sanitize(response: &Response) -> Option<Response> {
    response.extensions().get::<Failure>().copied().map(failure)
}
pub(super) fn failure(failure: Failure) -> Response {
    let (status, reply) = match failure {
        Failure::Unknown => (StatusCode::SERVICE_UNAVAILABLE, Reply::OutcomeUnknown {}),
        Failure::Rejected(code) => (
            match code {
                Rejection::InvalidInput => StatusCode::BAD_REQUEST,
                Rejection::Unauthorized => StatusCode::UNAUTHORIZED,
                Rejection::TargetChanged => StatusCode::CONFLICT,
                Rejection::Busy => StatusCode::TOO_MANY_REQUESTS,
                Rejection::SpawnFailed => StatusCode::SERVICE_UNAVAILABLE,
            },
            Reply::Rejected { code },
        ),
    };
    let mut response = (status, Json(reply)).into_response();
    response.extensions_mut().insert(failure);
    response
}
pub(super) async fn manage(
    State(shared): State<Arc<Shared>>,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    let Some(secret) = session(&headers, &shared) else {
        return failure(Failure::Rejected(Rejection::Unauthorized));
    };
    let Some(connection) = single(&headers, "soda-connection-id").and_then(|id| target(id).ok())
    else {
        return failure(Failure::Rejected(Rejection::InvalidInput));
    };
    let Ok(grant) = shared
        .clients
        .connection(&shared.auth, secret.clone(), connection)
    else {
        return failure(Failure::Rejected(Rejection::Unauthorized));
    };
    if single(&headers, "content-type") != Some("application/json") {
        return failure(Failure::Rejected(Rejection::InvalidInput));
    }
    let Ok(request) = serde_json::from_slice::<TabManagementRequest>(&body) else {
        return failure(Failure::Rejected(Rejection::InvalidInput));
    };
    match shared
        .panes
        .call(
            secret,
            super::super::panes::Operation::ManageTerminalTab(request, grant),
        )
        .await
    {
        Ok(value) => match serde_json::from_value::<Reply>(value) {
            Ok(Reply::Ok { result }) => Json(Reply::Ok { result }).into_response(),
            Ok(Reply::Rejected { code }) => failure(Failure::Rejected(code)),
            _ => failure(Failure::Unknown),
        },
        Err(super::super::Error::Busy) => failure(Failure::Rejected(Rejection::Busy)),
        Err(super::super::Error::Unauthorized) => {
            failure(Failure::Rejected(Rejection::Unauthorized))
        }
        Err(_) => failure(Failure::Unknown),
    }
}
