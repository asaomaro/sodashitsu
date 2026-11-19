use super::{Error, Request, Response, Router, Shared, State, StatusCode, failure};
use axum::{
    body::to_bytes,
    http::{HeaderValue, header},
    response::IntoResponse,
    routing::post,
};
use sodashitsu_tasks::machine_operator::{self, PATH, REQUEST_BYTES};
use std::{sync::Arc, time::Instant};

pub(super) fn router(shared: Arc<Shared>) -> Router {
    Router::new().route(PATH, post(execute)).with_state(shared)
}

async fn execute(State(shared): State<Arc<Shared>>, request: Request) -> Response {
    match execute_request(&shared, request).await {
        Ok(encoded) => (
            [
                (
                    header::CONTENT_TYPE,
                    HeaderValue::from_static("application/json"),
                ),
                (header::CACHE_CONTROL, HeaderValue::from_static("no-store")),
                (header::CONNECTION, HeaderValue::from_static("close")),
            ],
            encoded,
        )
            .into_response(),
        Err(status) => failure(status),
    }
}

async fn execute_request(
    shared: &Shared,
    request: Request,
) -> std::result::Result<String, StatusCode> {
    let actor = shared.actor.as_ref().ok_or(StatusCode::UNAUTHORIZED)?;
    let tasks = shared.extensions.tasks().ok_or(StatusCode::NOT_FOUND)?;
    if request
        .headers()
        .get(header::CONTENT_TYPE)
        .and_then(|value| value.to_str().ok())
        != Some("application/json")
    {
        return Err(StatusCode::BAD_REQUEST);
    }
    let bytes = to_bytes(request.into_body(), REQUEST_BYTES)
        .await
        .map_err(|_| StatusCode::PAYLOAD_TOO_LARGE)?;
    let request = machine_operator::Request::parse(&bytes).map_err(|_| StatusCode::BAD_REQUEST)?;
    let deadline = matches!(
        request,
        machine_operator::Request::ProjectRead(_)
            | machine_operator::Request::ProjectList(_)
            | machine_operator::Request::ProjectSearch(_)
    )
    .then(|| Instant::now() + machine_operator::project_read::IO_TIMEOUT);
    let reply = tasks
        .machine_operator(actor, &request)
        .await
        .map_err(status)?;
    let encoded = reply
        .encode_for(&request)
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    if deadline.is_some_and(|deadline| Instant::now() >= deadline) {
        return Err(StatusCode::SERVICE_UNAVAILABLE);
    }
    Ok(encoded)
}

fn status(error: Error) -> StatusCode {
    match error {
        Error::NotFound => StatusCode::NOT_FOUND,
        Error::Unauthorized => StatusCode::UNAUTHORIZED,
        Error::Conflict => StatusCode::CONFLICT,
        Error::Busy => StatusCode::TOO_MANY_REQUESTS,
        Error::InvalidInput => StatusCode::BAD_REQUEST,
        Error::ResourceLimit => StatusCode::PAYLOAD_TOO_LARGE,
        Error::Closed | Error::Unavailable => StatusCode::SERVICE_UNAVAILABLE,
        _ => StatusCode::INTERNAL_SERVER_ERROR,
    }
}
