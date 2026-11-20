use super::*;
use crate::runtime::{
    Error, Result, caller::CallerGrant, schedules::Change, schedules::core_error,
};
use axum::{http::Method, routing::put};
use sodashitsu_schedules::{Draft, Id, MAX_DRAFT_BYTES};

const PATH: &str = "/api/v1/schedules";

pub(super) fn namespace(request: &Request) -> bool {
    let path = request.uri().path();
    path == PATH
        || path
            .strip_prefix(PATH)
            .is_some_and(|suffix| suffix.starts_with('/'))
}

pub(super) fn routes() -> Router<Arc<Shared>> {
    Router::new()
        .route(PATH, get(list).post(create))
        .route("/api/v1/schedules/{id}", put(update).delete(remove))
        .route("/api/v1/schedules/{id}/run", post(run))
}

fn caller(headers: &HeaderMap, shared: &Shared) -> Result<CallerGrant> {
    if shared.actor.is_some() {
        return Err(Error::Unauthorized);
    }
    let secret = shared
        .auth
        .cookies()
        .parse(single(headers, "cookie"))
        .ok_or(Error::Unauthorized)?;
    CallerGrant::new(shared.auth.clone(), shared.clients.clone(), secret)
}

pub(super) async fn admit(request: Request, shared: &Shared, next: Next) -> Response {
    if let Err(error) = caller(request.headers(), shared) {
        return operation_error(error);
    }
    let draft = *request.method() == Method::PUT
        || (*request.method() == Method::POST && request.uri().path() == PATH);
    if draft {
        let Ok(_slot) = shared.schedules.bodies.clone().try_acquire_owned() else {
            return operation_error(Error::Busy);
        };
        bounded_body(request, next, MAX_DRAFT_BYTES).await
    } else {
        bounded_body(request, next, 0).await
    }
}

async fn list(State(shared): State<Arc<Shared>>, headers: HeaderMap) -> Response {
    let data = caller(&headers, &shared).and_then(|caller| {
        let snapshot = caller
            .with_held_login(|| Some(shared.schedules.snapshot()))
            .ok_or(Error::Unauthorized)?;
        snapshot.to_json().map_err(core_error)
    });
    match data {
        Ok(bytes) => ([(header::CONTENT_TYPE, "application/json")], bytes).into_response(),
        Err(error) => operation_error(error),
    }
}

fn parse_draft(headers: &HeaderMap, body: &[u8]) -> Result<Draft> {
    if single(headers, "content-type").and_then(|header| header.split(';').next())
        != Some("application/json")
    {
        return Err(Error::InvalidInput);
    }
    Draft::parse(body).map_err(core_error)
}

async fn change(
    shared: &Shared,
    headers: &HeaderMap,
    change: Result<Change>,
    reply_status: StatusCode,
) -> Response {
    let caller = match caller(headers, shared) {
        Ok(caller) => caller,
        Err(error) => return operation_error(error),
    };
    let result = match change {
        Ok(change) => shared.schedules.change(caller, change).await,
        Err(error) => Err(error),
    };
    match result {
        Ok(receipt) => (
            reply_status,
            Json(json!({"id":receipt.id,"revision":receipt.revision})),
        )
            .into_response(),
        Err(Error::ResourceLimit) => operation_error(Error::ObservationLimit),
        Err(error) => operation_error(error),
    }
}

async fn create(State(shared): State<Arc<Shared>>, headers: HeaderMap, body: Bytes) -> Response {
    let request = parse_draft(&headers, &body).map(|draft| Change::Save(None, draft));
    change(&shared, &headers, request, StatusCode::CREATED).await
}

async fn update(
    State(shared): State<Arc<Shared>>,
    headers: HeaderMap,
    Path(id): Path<String>,
    body: Bytes,
) -> Response {
    let request = Id::parse(&id)
        .map_err(core_error)
        .and_then(|id| parse_draft(&headers, &body).map(|draft| Change::Save(Some(id), draft)));
    change(&shared, &headers, request, StatusCode::OK).await
}

async fn remove(
    State(shared): State<Arc<Shared>>,
    headers: HeaderMap,
    Path(id): Path<String>,
) -> Response {
    change(
        &shared,
        &headers,
        Id::parse(&id).map(Change::Remove).map_err(core_error),
        StatusCode::OK,
    )
    .await
}

async fn run(
    State(shared): State<Arc<Shared>>,
    headers: HeaderMap,
    Path(id): Path<String>,
) -> Response {
    change(
        &shared,
        &headers,
        Id::parse(&id).map(Change::Run).map_err(core_error),
        StatusCode::ACCEPTED,
    )
    .await
}

#[cfg(test)]
mod tests;
