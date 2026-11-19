use super::{Shared, failure, header, session, single, target};
use crate::runtime::clipboard_images::Failure;
use axum::{
    Json, Router,
    body::Body,
    extract::{Path, Request, State},
    http::{HeaderMap, Method, StatusCode},
    response::{IntoResponse, Response},
    routing::post,
};
use futures_util::StreamExt;
use serde_json::json;
use sodashitsu_protocol::clipboard_image::{Format, MAX_IMAGE_BYTES};
use std::{sync::Arc, time::Duration};

const RECEIVE_TIME: Duration = Duration::from_secs(12);

pub(super) fn routes() -> Router<Arc<Shared>> {
    Router::new().route("/api/v1/panes/{id}/clipboard-image", post(upload))
}

pub(super) fn direct_body(request: &Request) -> bool {
    request.method() == Method::POST
        && request
            .uri()
            .path()
            .strip_prefix("/api/v1/panes/")
            .and_then(|path| path.split_once('/'))
            .is_some_and(|(pane, action)| !pane.is_empty() && action == "clipboard-image")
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
        Failure::Invalid => (StatusCode::BAD_REQUEST, "clipboard_image_invalid"),
        Failure::Limit => (StatusCode::PAYLOAD_TOO_LARGE, "clipboard_image_limit"),
        Failure::Unauthorized => (StatusCode::UNAUTHORIZED, "authentication_required"),
        Failure::Changed => (StatusCode::CONFLICT, "run_changed"),
        Failure::Busy => (StatusCode::TOO_MANY_REQUESTS, "clipboard_image_busy"),
        Failure::Timeout => (StatusCode::REQUEST_TIMEOUT, "clipboard_image_timeout"),
        Failure::Storage => (StatusCode::SERVICE_UNAVAILABLE, "clipboard_image_storage"),
        Failure::Unknown => (StatusCode::SERVICE_UNAVAILABLE, "outcome_unknown"),
    };
    (status, Json(json!({ "error": { "code": code } }))).into_response()
}

async fn upload(
    State(shared): State<Arc<Shared>>,
    Path(pane): Path<String>,
    headers: HeaderMap,
    body: Body,
) -> Response {
    if shared.actor.is_some() {
        return failure(StatusCode::NOT_FOUND);
    }
    match receive(shared, pane, headers, body).await {
        Ok(path) => (StatusCode::CREATED, Json(json!({ "path": path }))).into_response(),
        Err(error) => {
            let mut response = rejection(error);
            response.extensions_mut().insert(error);
            response
        }
    }
}

async fn receive(
    shared: Arc<Shared>,
    pane: String,
    headers: HeaderMap,
    body: Body,
) -> Result<String, Failure> {
    let secret = session(&headers, &shared).ok_or(Failure::Unauthorized)?;
    let connection = single(&headers, "soda-connection-id").ok_or(Failure::Unauthorized)?;
    let connection = target(connection).map_err(|_| Failure::Invalid)?;
    let connection = shared
        .clients
        .connection(&shared.auth, secret.clone(), connection)
        .map_err(|_| Failure::Unauthorized)?;
    let pane = target(&pane).map_err(|_| Failure::Invalid)?;
    let run = single(&headers, "soda-run-id").ok_or(Failure::Invalid)?;
    let run = target(run).map_err(|_| Failure::Invalid)?;
    let format = single(&headers, "content-type").ok_or(Failure::Invalid)?;
    let format = Format::from_content_type(format).map_err(|_| Failure::Invalid)?;
    let length = match single(&headers, "content-length") {
        Some(raw) => Some(raw.parse::<usize>().map_err(|_| Failure::Invalid)?),
        None if headers.contains_key(header::CONTENT_LENGTH) => return Err(Failure::Invalid),
        None => None,
    };
    if length.is_some_and(|size| size > MAX_IMAGE_BYTES) {
        return Err(Failure::Limit);
    }
    let upload = shared
        .clipboard_images
        .admit(secret, connection, pane, run)
        .await?;
    #[cfg(test)]
    let observe = shared.clipboard_images.take_body_observer_for_test();
    let read = image_bytes(
        body,
        length,
        #[cfg(test)]
        observe,
    );
    let bytes = tokio::select! { biased;
        error = upload.invalidated() => Err(error),
        result = tokio::time::timeout(RECEIVE_TIME, read) => result.map_err(|_| Failure::Timeout)?,
    }?;
    shared.clipboard_images.save(upload, format, bytes).await
}

async fn image_bytes(
    body: Body,
    length: Option<usize>,
    #[cfg(test)] mut observe: Option<tokio::sync::oneshot::Sender<()>>,
) -> Result<Vec<u8>, Failure> {
    let mut chunks = body.into_data_stream();
    let mut bytes = Vec::new();
    if let Some(length) = length {
        bytes
            .try_reserve_exact(length)
            .map_err(|_| Failure::Limit)?;
    }
    while let Some(chunk) = chunks.next().await {
        let chunk = chunk.map_err(|_| Failure::Invalid)?;
        let needed = bytes.len().checked_add(chunk.len()).ok_or(Failure::Limit)?;
        if needed > MAX_IMAGE_BYTES {
            return Err(Failure::Limit);
        }
        if length.is_some_and(|length| needed > length) {
            return Err(Failure::Invalid);
        }
        if needed > bytes.capacity() {
            let reserve = bytes
                .capacity()
                .saturating_mul(2)
                .clamp(needed, MAX_IMAGE_BYTES);
            bytes
                .try_reserve_exact(reserve - bytes.len())
                .map_err(|_| Failure::Limit)?;
        }
        bytes.extend_from_slice(&chunk);
        #[cfg(test)]
        if !bytes.is_empty()
            && let Some(observer) = observe.take()
        {
            let _ = observer.send(());
        }
    }
    if length.is_some_and(|length| length != bytes.len()) {
        return Err(Failure::Invalid);
    }
    Ok(bytes)
}

#[cfg(test)]
mod tests;
