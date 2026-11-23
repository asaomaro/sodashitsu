use super::{Shared, failure, header, session, single, target};
use crate::runtime::{dropped_files::Failure, transport::HttpDeadline};
use axum::{
    Extension, Json, Router,
    body::Body,
    extract::{Path, Request, State},
    http::{HeaderMap, Method, StatusCode},
    response::{IntoResponse, Response},
    routing::post,
};
use serde_json::json;
use sodashitsu_protocol::dropped_file::{FileName, Invalid, declared_length};
use std::sync::Arc;

#[cfg(test)]
mod tests;

pub(super) fn routes() -> Router<Arc<Shared>> {
    Router::new().route("/api/v1/panes/{id}/dropped-file", post(upload))
}

pub(super) fn direct_body(request: &Request) -> bool {
    request.method() == Method::POST
        && request
            .uri()
            .path()
            .strip_prefix("/api/v1/panes/")
            .and_then(|suffix| suffix.split_once('/'))
            .is_some_and(|(pane, action)| !pane.is_empty() && action == "dropped-file")
}

pub(super) fn sanitize(response: &Response) -> Option<Response> {
    response
        .extensions()
        .get::<Failure>()
        .copied()
        .map(rejection)
}

fn rejection(error: Failure) -> Response {
    let (status, code) = match error {
        Failure::Invalid => (StatusCode::BAD_REQUEST, "dropped_file_invalid"),
        Failure::Limit => (StatusCode::PAYLOAD_TOO_LARGE, "dropped_file_limit"),
        Failure::Unauthorized => (StatusCode::UNAUTHORIZED, "authentication_required"),
        Failure::Changed => (StatusCode::CONFLICT, "run_changed"),
        Failure::Busy => (StatusCode::TOO_MANY_REQUESTS, "dropped_file_busy"),
        Failure::Timeout => (StatusCode::REQUEST_TIMEOUT, "dropped_file_timeout"),
        Failure::Storage => (StatusCode::SERVICE_UNAVAILABLE, "dropped_file_storage"),
        Failure::Unknown => (StatusCode::SERVICE_UNAVAILABLE, "outcome_unknown"),
    };
    (status, Json(json!({ "error": { "code": code } }))).into_response()
}

async fn upload(
    State(shared): State<Arc<Shared>>,
    Path(pane): Path<String>,
    headers: HeaderMap,
    deadline: Option<Extension<HttpDeadline>>,
    body: Body,
) -> Response {
    if shared.actor.is_some() {
        return failure(StatusCode::NOT_FOUND);
    }
    match receive(
        shared,
        pane,
        headers,
        deadline.map(|Extension(deadline)| deadline),
        body,
    )
    .await
    {
        Ok(response) => response,
        Err(error) => {
            let mut response = rejection(error);
            response.extensions_mut().insert(error);
            response
        }
    }
}

fn length(headers: &HeaderMap) -> Result<u64, Failure> {
    let raw = single(headers, "soda-file-length").ok_or(Failure::Invalid)?;
    let bytes = declared_length(raw).map_err(|error| {
        if error == Invalid::Limit {
            Failure::Limit
        } else {
            Failure::Invalid
        }
    })?;
    match single(headers, "content-length") {
        Some(value) if declared_length(value) == Ok(bytes) => {}
        None if !headers.contains_key(header::CONTENT_LENGTH) => {}
        _ => return Err(Failure::Invalid),
    }
    Ok(bytes)
}

async fn receive(
    shared: Arc<Shared>,
    pane: String,
    headers: HeaderMap,
    deadline: Option<HttpDeadline>,
    body: Body,
) -> Result<Response, Failure> {
    let secret = session(&headers, &shared).ok_or(Failure::Unauthorized)?;
    let connection_id = single(&headers, "soda-connection-id").ok_or(Failure::Unauthorized)?;
    let connection_id = target(connection_id).map_err(|_| Failure::Invalid)?;
    let connection = shared
        .clients
        .connection(&shared.auth, secret.clone(), connection_id)
        .map_err(|_| Failure::Unauthorized)?;
    let pane = target(&pane).map_err(|_| Failure::Invalid)?;
    let run = single(&headers, "soda-run-id").ok_or(Failure::Invalid)?;
    let run = target(run).map_err(|_| Failure::Invalid)?;
    let name = single(&headers, "soda-file-name").ok_or(Failure::Invalid)?;
    let name = FileName::from_header(name).map_err(|_| Failure::Invalid)?;
    let length = length(&headers)?;
    let completed = shared
        .dropped_files
        .receive(secret, connection, pane, run, name, length, body, deadline)
        .await?;
    completed.response(|path| (StatusCode::CREATED, Json(json!({ "path": path }))).into_response())
}
