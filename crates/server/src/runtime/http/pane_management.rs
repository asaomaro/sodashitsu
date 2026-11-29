use super::tab_management::{Failure, failure};
use super::{Shared, session, single, target};
use axum::{
    Json,
    body::Bytes,
    extract::State,
    http::HeaderMap,
    response::{IntoResponse, Response},
};
use sodashitsu_protocol::local_tui::{
    PaneManagementReply as Reply, PaneManagementRequest, TabManagementRejection as Rejection,
};
use std::sync::Arc;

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
    let Ok(request) = serde_json::from_slice::<PaneManagementRequest>(&body) else {
        return failure(Failure::Rejected(Rejection::InvalidInput));
    };
    match shared
        .panes
        .call(
            secret,
            super::super::panes::Operation::ManageTerminalPane(request, grant),
        )
        .await
    {
        Ok(value) => match serde_json::from_value::<Reply>(value) {
            Ok(Reply::Ok { result }) => Json(Reply::Ok { result }).into_response(),
            Ok(Reply::Rejected { code }) => {
                let code = match code {
                    sodashitsu_protocol::local_tui::PaneManagementRejection::InvalidInput => {
                        Rejection::InvalidInput
                    }
                    sodashitsu_protocol::local_tui::PaneManagementRejection::Unauthorized => {
                        Rejection::Unauthorized
                    }
                    sodashitsu_protocol::local_tui::PaneManagementRejection::TargetChanged => {
                        Rejection::TargetChanged
                    }
                    sodashitsu_protocol::local_tui::PaneManagementRejection::Busy => {
                        Rejection::Busy
                    }
                };
                failure(Failure::Rejected(code))
            }
            _ => failure(Failure::Unknown),
        },
        Err(super::super::Error::Busy) => failure(Failure::Rejected(Rejection::Busy)),
        Err(super::super::Error::Unauthorized) => {
            failure(Failure::Rejected(Rejection::Unauthorized))
        }
        Err(_) => failure(Failure::Unknown),
    }
}
