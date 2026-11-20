use super::{Error, Request, Response, Router, Shared, State, StatusCode, failure};
use axum::{
    body::to_bytes,
    http::{HeaderValue, header},
    response::IntoResponse,
    routing::post,
};
use sodashitsu_tasks::machine_operator::{
    self, PATH, REQUEST_BYTES, project_edit, project_exec, project_git_commit_diff,
    project_git_history, project_git_status, project_git_worktree_diff, project_memory,
    project_skill,
};
use std::{sync::Arc, time::Instant};

pub(super) fn router(shared: Arc<Shared>) -> Router {
    use project_edit::Kind;
    Router::new()
        .route(PATH, post(execute))
        .route(Kind::Read.path(), post(edit))
        .route(Kind::Save.path(), post(edit))
        .route(Kind::Status.path(), post(edit))
        .route(project_exec::Kind::Start.path(), post(exec))
        .route(project_exec::Kind::Status.path(), post(exec))
        .route(project_exec::Kind::Cancel.path(), post(exec))
        .route(project_git_commit_diff::PATH, post(git_commit_diff))
        .route(project_git_history::PATH, post(git_history))
        .route(project_git_status::PATH, post(git_status))
        .route(project_git_worktree_diff::PATH, post(git_worktree_diff))
        .route(project_skill::PATH, post(skill))
        .route(project_memory::Kind::Observe.path(), post(memory))
        .route(project_memory::Kind::Write.path(), post(memory))
        .with_state(shared)
}

async fn execute(State(shared): State<Arc<Shared>>, request: Request) -> Response {
    response(execute_request(&shared, request).await)
}

async fn edit(State(shared): State<Arc<Shared>>, request: Request) -> Response {
    response(execute_edit(&shared, request).await)
}

async fn exec(State(shared): State<Arc<Shared>>, request: Request) -> Response {
    response(execute_exec(&shared, request).await)
}

async fn git_commit_diff(State(shared): State<Arc<Shared>>, request: Request) -> Response {
    response(execute_git_commit_diff(&shared, request).await)
}

async fn git_worktree_diff(State(shared): State<Arc<Shared>>, request: Request) -> Response {
    response(execute_git_worktree_diff(&shared, request).await)
}

async fn memory(State(shared): State<Arc<Shared>>, request: Request) -> Response {
    response(execute_memory(&shared, request).await)
}

async fn execute_memory(
    shared: &Shared,
    request: Request,
) -> std::result::Result<String, StatusCode> {
    let actor = shared.actor.as_ref().ok_or(StatusCode::UNAUTHORIZED)?;
    let tasks = shared.extensions.tasks().ok_or(StatusCode::NOT_FOUND)?;
    if !has_json_content(&request) {
        return Err(StatusCode::BAD_REQUEST);
    }
    let kind =
        project_memory::Kind::from_path(request.uri().path()).ok_or(StatusCode::NOT_FOUND)?;
    let _body_slot = if kind == project_memory::Kind::Write {
        Some(
            shared
                .operator_write_bodies
                .clone()
                .try_acquire_owned()
                .map_err(|_| StatusCode::TOO_MANY_REQUESTS)?,
        )
    } else {
        None
    };
    let bytes = tokio::time::timeout(
        machine_operator::project_read::IO_TIMEOUT,
        to_bytes(request.into_body(), kind.request_bytes()),
    )
    .await
    .map_err(|_| StatusCode::REQUEST_TIMEOUT)?
    .map_err(|_| StatusCode::PAYLOAD_TOO_LARGE)?;
    let request = project_memory::Request::parse(kind, &bytes).map_err(|error| match error {
        sodashitsu_tasks::Error::Limit => StatusCode::PAYLOAD_TOO_LARGE,
        _ => StatusCode::BAD_REQUEST,
    })?;
    drop(bytes);
    tasks
        .encoded_operator_memory(actor, &request)
        .await
        .map_err(status)
}

async fn skill(State(shared): State<Arc<Shared>>, request: Request) -> Response {
    response(execute_skill(&shared, request).await)
}

async fn git_history(State(shared): State<Arc<Shared>>, request: Request) -> Response {
    response(execute_git_history(&shared, request).await)
}

async fn git_status(State(shared): State<Arc<Shared>>, request: Request) -> Response {
    response(execute_git_status(&shared, request).await)
}

fn response(result: std::result::Result<String, StatusCode>) -> Response {
    match result {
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

fn has_json_content(request: &Request) -> bool {
    request
        .headers()
        .get(header::CONTENT_TYPE)
        .and_then(|value| value.to_str().ok())
        == Some("application/json")
}

async fn execute_request(
    shared: &Shared,
    request: Request,
) -> std::result::Result<String, StatusCode> {
    let actor = shared.actor.as_ref().ok_or(StatusCode::UNAUTHORIZED)?;
    let tasks = shared.extensions.tasks().ok_or(StatusCode::NOT_FOUND)?;
    if !has_json_content(&request) {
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

async fn execute_edit(
    shared: &Shared,
    request: Request,
) -> std::result::Result<String, StatusCode> {
    let actor = shared.actor.as_ref().ok_or(StatusCode::UNAUTHORIZED)?;
    let tasks = shared.extensions.tasks().ok_or(StatusCode::NOT_FOUND)?;
    if !has_json_content(&request) {
        return Err(StatusCode::BAD_REQUEST);
    }
    let kind = project_edit::Kind::from_path(request.uri().path()).ok_or(StatusCode::NOT_FOUND)?;
    let _body_slot = if kind == project_edit::Kind::Save {
        Some(
            shared
                .operator_write_bodies
                .clone()
                .try_acquire_owned()
                .map_err(|_| StatusCode::TOO_MANY_REQUESTS)?,
        )
    } else {
        None
    };
    let bytes = tokio::time::timeout(
        machine_operator::project_read::IO_TIMEOUT,
        to_bytes(request.into_body(), kind.request_bytes()),
    )
    .await
    .map_err(|_| StatusCode::REQUEST_TIMEOUT)?
    .map_err(|_| StatusCode::PAYLOAD_TOO_LARGE)?;
    let request = project_edit::Request::parse(kind, &bytes).map_err(|error| match error {
        sodashitsu_tasks::Error::Limit => StatusCode::PAYLOAD_TOO_LARGE,
        _ => StatusCode::BAD_REQUEST,
    })?;
    drop(bytes);
    let reply = tasks
        .machine_operator_edit(actor, &request)
        .await
        .map_err(status)?;
    reply
        .encode_for(&request)
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)
}

async fn execute_exec(
    shared: &Shared,
    request: Request,
) -> std::result::Result<String, StatusCode> {
    let actor = shared.actor.as_ref().ok_or(StatusCode::UNAUTHORIZED)?;
    let tasks = shared.extensions.tasks().ok_or(StatusCode::NOT_FOUND)?;
    if !has_json_content(&request) {
        return Err(StatusCode::BAD_REQUEST);
    }
    let kind = project_exec::Kind::from_path(request.uri().path()).ok_or(StatusCode::NOT_FOUND)?;
    let slot = if kind == project_exec::Kind::Start {
        Some(
            shared
                .operator_exec_bodies
                .clone()
                .try_acquire_owned()
                .map_err(|_| StatusCode::TOO_MANY_REQUESTS)?,
        )
    } else {
        None
    };
    let bytes = tokio::time::timeout(
        machine_operator::project_read::IO_TIMEOUT,
        to_bytes(request.into_body(), kind.request_bytes()),
    )
    .await
    .map_err(|_| StatusCode::REQUEST_TIMEOUT)?
    .map_err(|_| StatusCode::PAYLOAD_TOO_LARGE)?;
    let request = project_exec::Request::parse(kind, &bytes).map_err(|error| match error {
        sodashitsu_tasks::Error::Limit => StatusCode::PAYLOAD_TOO_LARGE,
        _ => StatusCode::BAD_REQUEST,
    })?;
    drop(bytes);
    drop(slot);
    let deadline = Instant::now() + machine_operator::project_read::IO_TIMEOUT;
    let reply = tasks
        .machine_operator_exec(actor, &request)
        .await
        .map_err(status)?;
    let encoded = reply
        .encode_for(&request)
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    tasks
        .confirm_operator_exec_reply(actor, &request, deadline)
        .await
        .map_err(status)?;
    if !actor.current() {
        return Err(StatusCode::UNAUTHORIZED);
    }
    Ok(encoded)
}

async fn execute_skill(
    shared: &Shared,
    request: Request,
) -> std::result::Result<String, StatusCode> {
    let actor = shared.actor.as_ref().ok_or(StatusCode::UNAUTHORIZED)?;
    let tasks = shared.extensions.tasks().ok_or(StatusCode::NOT_FOUND)?;
    if !has_json_content(&request) {
        return Err(StatusCode::BAD_REQUEST);
    }
    let io_time = machine_operator::project_read::IO_TIMEOUT;
    let bytes = tokio::time::timeout(
        io_time,
        to_bytes(request.into_body(), project_skill::REQUEST_BYTES),
    )
    .await
    .map_err(|_| StatusCode::REQUEST_TIMEOUT)?
    .map_err(|_| StatusCode::PAYLOAD_TOO_LARGE)?;
    let request = project_skill::Request::parse(&bytes).map_err(|error| match error {
        sodashitsu_tasks::Error::Limit => StatusCode::PAYLOAD_TOO_LARGE,
        _ => StatusCode::BAD_REQUEST,
    })?;
    tasks
        .encoded_operator_skill(actor, &request)
        .await
        .map_err(status)
}

async fn execute_git_history(
    shared: &Shared,
    request: Request,
) -> std::result::Result<String, StatusCode> {
    let actor = shared.actor.as_ref().ok_or(StatusCode::UNAUTHORIZED)?;
    let tasks = shared.extensions.tasks().ok_or(StatusCode::NOT_FOUND)?;
    if !has_json_content(&request) {
        return Err(StatusCode::BAD_REQUEST);
    }
    let io_time = machine_operator::project_read::IO_TIMEOUT;
    let bytes = tokio::time::timeout(io_time, to_bytes(request.into_body(), REQUEST_BYTES))
        .await
        .map_err(|_| StatusCode::REQUEST_TIMEOUT)?
        .map_err(|_| StatusCode::PAYLOAD_TOO_LARGE)?;
    let request = project_git_history::Request::parse(&bytes).map_err(|error| match error {
        sodashitsu_tasks::Error::Limit => StatusCode::PAYLOAD_TOO_LARGE,
        _ => StatusCode::BAD_REQUEST,
    })?;
    let deadline = Instant::now() + io_time;
    let reply = tasks
        .machine_project_git_history(actor, &shared.git_history, &request)
        .await
        .map_err(status)?;
    let encoded = reply.encode_for(&request).map_err(|error| match error {
        sodashitsu_tasks::Error::Limit => StatusCode::PAYLOAD_TOO_LARGE,
        _ => StatusCode::INTERNAL_SERVER_ERROR,
    })?;
    if Instant::now() >= deadline {
        return Err(StatusCode::SERVICE_UNAVAILABLE);
    }
    Ok(encoded)
}

async fn execute_git_status(
    shared: &Shared,
    request: Request,
) -> std::result::Result<String, StatusCode> {
    let actor = shared.actor.as_ref().ok_or(StatusCode::UNAUTHORIZED)?;
    let tasks = shared.extensions.tasks().ok_or(StatusCode::NOT_FOUND)?;
    if !has_json_content(&request) {
        return Err(StatusCode::BAD_REQUEST);
    }
    let io_time = machine_operator::project_read::IO_TIMEOUT;
    let bytes = tokio::time::timeout(io_time, to_bytes(request.into_body(), REQUEST_BYTES))
        .await
        .map_err(|_| StatusCode::REQUEST_TIMEOUT)?
        .map_err(|_| StatusCode::PAYLOAD_TOO_LARGE)?;
    let request = project_git_status::Request::parse(&bytes).map_err(|error| match error {
        sodashitsu_tasks::Error::Limit => StatusCode::PAYLOAD_TOO_LARGE,
        _ => StatusCode::BAD_REQUEST,
    })?;
    let deadline = Instant::now() + io_time;
    let reply = tasks
        .machine_project_git_status(actor, &shared.git_history, &request)
        .await
        .map_err(status)?;
    let encoded = reply.encode_for(&request).map_err(|error| match error {
        sodashitsu_tasks::Error::Limit => StatusCode::PAYLOAD_TOO_LARGE,
        _ => StatusCode::INTERNAL_SERVER_ERROR,
    })?;
    if Instant::now() >= deadline {
        return Err(StatusCode::SERVICE_UNAVAILABLE);
    }
    Ok(encoded)
}

async fn execute_git_commit_diff(
    shared: &Shared,
    request: Request,
) -> std::result::Result<String, StatusCode> {
    let actor = shared.actor.as_ref().ok_or(StatusCode::UNAUTHORIZED)?;
    let tasks = shared.extensions.tasks().ok_or(StatusCode::NOT_FOUND)?;
    if !has_json_content(&request) {
        return Err(StatusCode::BAD_REQUEST);
    }
    let io_time = machine_operator::project_read::IO_TIMEOUT;
    let bytes = tokio::time::timeout(
        io_time,
        to_bytes(request.into_body(), project_git_commit_diff::REQUEST_BYTES),
    )
    .await
    .map_err(|_| StatusCode::REQUEST_TIMEOUT)?
    .map_err(|_| StatusCode::PAYLOAD_TOO_LARGE)?;
    let request = project_git_commit_diff::Request::parse(&bytes).map_err(|error| match error {
        sodashitsu_tasks::Error::Limit => StatusCode::PAYLOAD_TOO_LARGE,
        _ => StatusCode::BAD_REQUEST,
    })?;
    let deadline = Instant::now() + io_time;
    let reply = tasks
        .machine_project_git_commit_diff(actor, &shared.git_history, &request)
        .await
        .map_err(status)?;
    let encoded = reply.encode_for(&request).map_err(|error| match error {
        sodashitsu_tasks::Error::Limit => StatusCode::PAYLOAD_TOO_LARGE,
        _ => StatusCode::INTERNAL_SERVER_ERROR,
    })?;
    if Instant::now() >= deadline {
        return Err(StatusCode::SERVICE_UNAVAILABLE);
    }
    Ok(encoded)
}
async fn execute_git_worktree_diff(
    shared: &Shared,
    request: Request,
) -> std::result::Result<String, StatusCode> {
    let actor = shared.actor.as_ref().ok_or(StatusCode::UNAUTHORIZED)?;
    let tasks = shared.extensions.tasks().ok_or(StatusCode::NOT_FOUND)?;
    if !has_json_content(&request) {
        return Err(StatusCode::BAD_REQUEST);
    }
    let io_time = machine_operator::project_read::IO_TIMEOUT;
    let bytes = tokio::time::timeout(
        io_time,
        to_bytes(
            request.into_body(),
            project_git_worktree_diff::REQUEST_BYTES,
        ),
    )
    .await
    .map_err(|_| StatusCode::REQUEST_TIMEOUT)?
    .map_err(|_| StatusCode::PAYLOAD_TOO_LARGE)?;
    let request =
        project_git_worktree_diff::Request::parse(&bytes).map_err(|error| match error {
            sodashitsu_tasks::Error::Limit => StatusCode::PAYLOAD_TOO_LARGE,
            _ => StatusCode::BAD_REQUEST,
        })?;
    let deadline = Instant::now() + io_time;
    let reply = tasks
        .machine_project_git_worktree_diff(actor, &shared.git_history, &request)
        .await
        .map_err(status)?;
    let encoded = reply.encode_for(&request).map_err(|error| match error {
        sodashitsu_tasks::Error::Limit => StatusCode::PAYLOAD_TOO_LARGE,
        _ => StatusCode::INTERNAL_SERVER_ERROR,
    })?;
    if Instant::now() >= deadline {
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
