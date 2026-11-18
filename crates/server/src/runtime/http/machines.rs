//! Machine management and scope admission for authenticated local callers.
use super::*;
use crate::runtime::{
    Error,
    caller::CallerGrant,
    machines::{self, manager::Phase},
};
use sodashitsu_machines::{ChangeRequest, OperationRef, Record};
use std::time::{SystemTime, UNIX_EPOCH};
use tokio::time::Instant;
use uuid::Uuid;

mod relay;
pub(super) use relay::{body_limit, preflight};

const LIST_LIMIT: usize = 128 * 1024;

pub(super) fn routes() -> Router<Arc<Shared>> {
    relay::routes()
        .route("/api/v1/machines", get(list))
        .route("/api/v1/machines/change", post(change))
        .route("/api/v1/machines/operation", post(operation))
        .route("/api/v1/machines/cancel", post(cancel))
        .route("/api/v1/machines/open", post(open))
}

#[derive(Clone, Copy)]
struct Failure(Error);
impl Failure {
    fn response(self) -> Response {
        let (status, code) = match self.0 {
            Error::InvalidInput => (StatusCode::BAD_REQUEST, "machine_invalid"),
            Error::Unauthorized => (StatusCode::UNAUTHORIZED, "authentication_required"),
            Error::NotFound => (StatusCode::NOT_FOUND, "machine_not_found"),
            Error::Conflict => (StatusCode::CONFLICT, "machine_changed"),
            Error::Busy => (StatusCode::TOO_MANY_REQUESTS, "machine_busy"),
            Error::OutcomeUnknown => (StatusCode::SERVICE_UNAVAILABLE, "machine_outcome_unknown"),
            _ => (StatusCode::SERVICE_UNAVAILABLE, "machine_unavailable"),
        };
        let mut response = (status, Json(json!({"error":{"code":code}}))).into_response();
        response.extensions_mut().insert(self);
        response
    }
}
pub(super) fn sanitize(response: &Response) -> Option<Response> {
    response
        .extensions()
        .get::<Failure>()
        .copied()
        .map(Failure::response)
        .or_else(|| relay::sanitize(response))
}

fn authenticate<'a>(
    headers: &HeaderMap,
    shared: &'a Shared,
) -> Result<(CallerGrant, &'a machines::Handle), Error> {
    if shared.actor.is_some() {
        return Err(Error::Unauthorized);
    }
    let secret = session(headers, shared).ok_or(Error::Unauthorized)?;
    let caller = CallerGrant::new(shared.auth.clone(), shared.clients.clone(), secret)?;
    Ok((caller, shared.machines.get().ok_or(Error::Unavailable)?))
}

fn json_input(headers: &HeaderMap) -> Result<(), Error> {
    let media_type = single(headers, "content-type").and_then(|value| value.split(';').next());
    if media_type == Some("application/json") {
        Ok(())
    } else {
        Err(Error::InvalidInput)
    }
}
fn complete(result: Result<Response, Error>) -> Response {
    result.unwrap_or_else(|error| Failure(error).response())
}
fn encoded(status: StatusCode, bytes: Vec<u8>) -> Response {
    (status, [(header::CONTENT_TYPE, "application/json")], bytes).into_response()
}
fn record(status: StatusCode, value: Record) -> Result<Response, Error> {
    Ok(encoded(
        status,
        value.encode().map_err(|_| Error::Internal)?,
    ))
}

async fn list(State(shared): State<Arc<Shared>>, headers: HeaderMap, body: Bytes) -> Response {
    complete((|| {
        let (caller, service) = authenticate(&headers, &shared)?;
        if !body.is_empty() {
            return Err(Error::InvalidInput);
        }
        service.store.check_known()?;
        let (revision, profiles) = service.manager.registry()?;
        let now = Instant::now();
        let wall = SystemTime::now();
        let rows: Vec<_> = profiles.into_iter().map(|row| {
            let (status, connection, peer, error) = match row.phase {
                Phase::Disabled => ("disabled", None, None, None),
                Phase::Waiting => ("waiting", None, None, None),
                Phase::Connecting => ("connecting", None, None, None),
                Phase::Online { connection, peer } => ("online", Some(connection), Some(peer), None),
                Phase::Backoff { error, .. } => ("backoff", None, None, Some(connection_error(error))),
                Phase::Pausing => ("pausing", None, None, None),
                Phase::Paused => ("paused", None, None, None),
                Phase::Stopping => ("stopping", None, None, None),
                Phase::Stopped => ("stopped", None, None, None),
            };
            let last_response_ms = row.last_response.and_then(|last| {
                wall.checked_sub(now.saturating_duration_since(last))?
                    .duration_since(UNIX_EPOCH).ok().and_then(|duration| u64::try_from(duration.as_millis()).ok())
            });
            json!({
                "id": row.profile.id(), "label": row.profile.label(),
                "target": row.profile.target().as_str(), "remote_state_dir": row.profile.remote_state_dir().as_str(),
                "enabled": row.profile.enabled(),
                "profile_generation": row.epoch.generation(), "status": status,
                "connection_id": connection, "peer_instance_id": peer, "error": error,
                "last_response_ms": last_response_ms,
            })
        }).collect();
        let bytes = serde_json::to_vec(
            &json!({"runtime_id":service.runtime,"revision":revision,"machines":rows}),
        )
        .map_err(|_| Error::Internal)?;
        if bytes.len() > LIST_LIMIT {
            return Err(Error::ObservationLimit);
        }
        caller.check()?;
        service.store.check_known()?;
        Ok(encoded(StatusCode::OK, bytes))
    })())
}

fn connection_error(error: Error) -> &'static str {
    match error {
        Error::SpawnFailed => "ssh_spawn_failed",
        Error::InvalidInput | Error::Unauthorized => "bridge_rejected",
        Error::ShutdownIncomplete => "cleanup_incomplete",
        _ => "connection_unavailable",
    }
}

async fn change(State(shared): State<Arc<Shared>>, headers: HeaderMap, body: Bytes) -> Response {
    complete((|| {
        let (caller, service) = authenticate(&headers, &shared)?;
        json_input(&headers)?;
        let request = ChangeRequest::parse(&body).map_err(|_| Error::InvalidInput)?;
        record(
            StatusCode::ACCEPTED,
            service.operations.submit(caller, request)?,
        )
    })())
}
async fn operation(State(shared): State<Arc<Shared>>, headers: HeaderMap, body: Bytes) -> Response {
    reference_response(&shared, &headers, &body, false)
}
async fn cancel(State(shared): State<Arc<Shared>>, headers: HeaderMap, body: Bytes) -> Response {
    reference_response(&shared, &headers, &body, true)
}
fn reference_response(shared: &Shared, headers: &HeaderMap, body: &[u8], cancel: bool) -> Response {
    complete((|| {
        let (caller, service) = authenticate(headers, shared)?;
        json_input(headers)?;
        let reference = OperationRef::parse(body).map_err(|_| Error::InvalidInput)?;
        let value = if cancel {
            service.operations.cancel(&caller, reference)?
        } else {
            service.operations.observe(&caller, reference)?
        };
        record(StatusCode::OK, value)
    })())
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Open {
    machine_id: String,
    expected_generation: String,
}
fn canonical_uuid(value: &str) -> Result<Uuid, Error> {
    let id = Uuid::parse_str(value).map_err(|_| Error::InvalidInput)?;
    if id.is_nil() || id.to_string() != value {
        return Err(Error::InvalidInput);
    }
    Ok(id)
}
async fn open(State(shared): State<Arc<Shared>>, headers: HeaderMap, body: Bytes) -> Response {
    complete(
        async {
            let (caller, service) = authenticate(&headers, &shared)?;
            json_input(&headers)?;
            if body
                .iter()
                .copied()
                .find(|byte| !byte.is_ascii_whitespace())
                != Some(b'{')
            {
                return Err(Error::InvalidInput);
            }
            let request: Open = serde_json::from_slice(&body).map_err(|_| Error::InvalidInput)?;
            let machine = canonical_uuid(&request.machine_id)?;
            let generation = canonical_uuid(&request.expected_generation)?;
            service.store.check_known()?;
            let (epoch, link) = service.manager.online(machine, generation)?;
            let pin = service.scopes.open(&caller, &epoch, link).await?;
            pin.check(&caller)?;
            service.store.check_known()?;
            Ok(Json(json!({
                "scope_id":pin.id(), "runtime_id":pin.runtime(), "machine_id":pin.machine(),
                "profile_generation":pin.generation(), "peer_instance_id":pin.peer(),
                "connection_id":pin.connection(), "capabilities":pin.capabilities(),
            }))
            .into_response())
        }
        .await,
    )
}

#[cfg(test)]
mod tests;
