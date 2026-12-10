use super::{Shared, session, single};
use axum::{
    Json,
    body::Bytes,
    extract::State,
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Response},
};
use sodashitsu_protocol::workspace_organization::{Rejection, Reply, Request};
use std::sync::Arc;

#[derive(Clone, Copy)]
enum Failure {
    Rejected(Rejection),
    Unknown,
}
fn failure(f: Failure) -> Response {
    let (status, reply) = match f {
        Failure::Unknown => (StatusCode::SERVICE_UNAVAILABLE, Reply::OutcomeUnknown {}),
        Failure::Rejected(code) => (
            match code {
                Rejection::InvalidInput => StatusCode::BAD_REQUEST,
                Rejection::Unauthorized => StatusCode::UNAUTHORIZED,
                Rejection::TargetChanged => StatusCode::CONFLICT,
                Rejection::Busy => StatusCode::TOO_MANY_REQUESTS,
                Rejection::SaveFailed => StatusCode::SERVICE_UNAVAILABLE,
            },
            Reply::Rejected { code },
        ),
    };
    let mut response = (status, Json(reply)).into_response();
    response.extensions_mut().insert(f);
    response
}
pub(super) fn sanitize(response: &Response) -> Option<Response> {
    response.extensions().get::<Failure>().copied().map(failure)
}
fn normal(headers: &HeaderMap, shared: &Shared) -> Option<crate::auth::Secret> {
    let secret = session(headers, shared)?;
    (!secret.is_bridge() && super::authenticated(headers, shared)).then_some(secret)
}
pub(super) async fn available(State(shared): State<Arc<Shared>>, headers: HeaderMap) -> Response {
    if normal(&headers, &shared).is_some() {
        StatusCode::NO_CONTENT.into_response()
    } else {
        super::failure(StatusCode::UNAUTHORIZED)
    }
}
pub(super) async fn items(State(shared): State<Arc<Shared>>, headers: HeaderMap) -> Response {
    let Some(secret) = normal(&headers, &shared) else {
        return super::failure(StatusCode::UNAUTHORIZED);
    };
    let Ok((_, grant)) = super::displays::grant(&headers, &shared) else {
        return super::failure(StatusCode::UNAUTHORIZED);
    };
    if !shared.auth.verify_normal_session(&secret)
        || shared.actor.is_some()
        || !grant.is_normal_for(&shared.clients)
    {
        return super::failure(StatusCode::UNAUTHORIZED);
    }
    match shared
        .panes
        .call(
            secret,
            super::super::panes::Operation::WorkspaceOrganizationItems(grant),
        )
        .await
    {
        Ok(value) => Json(value).into_response(),
        Err(super::super::Error::Unauthorized) => super::failure(StatusCode::UNAUTHORIZED),
        Err(_) => super::failure(StatusCode::SERVICE_UNAVAILABLE),
    }
}
pub(super) async fn manage(
    State(shared): State<Arc<Shared>>,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    let Some(secret) = normal(&headers, &shared) else {
        return super::failure(StatusCode::UNAUTHORIZED);
    };
    if single(&headers, "content-type") != Some("application/json") {
        return failure(Failure::Rejected(Rejection::InvalidInput));
    }
    let Ok(request) = serde_json::from_slice::<Request>(&body) else {
        return failure(Failure::Rejected(Rejection::InvalidInput));
    };
    let operation = if matches!(
        request,
        Request::CreateGroupForItem { .. }
            | Request::SetItemMembership { .. }
            | Request::MoveItemBefore { .. }
    ) {
        let Ok((_, grant)) = super::displays::grant(&headers, &shared) else {
            return failure(Failure::Rejected(Rejection::Unauthorized));
        };
        if !shared.auth.verify_normal_session(&secret)
            || shared.actor.is_some()
            || !grant.is_normal_for(&shared.clients)
        {
            return failure(Failure::Rejected(Rejection::Unauthorized));
        }
        super::super::panes::Operation::WorkspaceOrganizationItem(request, grant)
    } else {
        super::super::panes::Operation::WorkspaceOrganization(request)
    };
    match shared.panes.call(secret, operation).await {
        Ok(value) => match serde_json::from_value::<Reply>(value) {
            Ok(reply @ Reply::Ok { .. }) => Json(reply).into_response(),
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
