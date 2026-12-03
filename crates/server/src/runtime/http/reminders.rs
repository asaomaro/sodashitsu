use super::*;
use crate::runtime::{Error, Result, caller::CallerGrant, reminders::Change};
use axum::http::Method;
use sodashitsu_protocol::desktop_reminders::{CreateReservation, MAX_BODY_BYTES};
use uuid::Uuid;
const PATH: &str = "/api/v1/desktop-reminders";
pub(super) fn namespace(request: &Request) -> bool {
    let path = request.uri().path();
    path == PATH || path.strip_prefix(PATH).is_some_and(|s| s.starts_with('/'))
}
pub(super) fn routes() -> Router<Arc<Shared>> {
    Router::new()
        .route("/api/v1/desktop-reminders/{device}", get(list))
        .route(
            "/api/v1/desktop-reminders/{device}/reservations",
            post(create),
        )
        .route(
            "/api/v1/desktop-reminders/{device}/reservations/{id}",
            axum::routing::delete(remove),
        )
        .route(
            "/api/v1/desktop-reminders/{device}/inbox/{id}/ack",
            post(ack),
        )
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
        return reject(error);
    }
    let create =
        *request.method() == Method::POST && request.uri().path().ends_with("/reservations");
    if create {
        let Ok(_slot) = shared.reminders.bodies.clone().try_acquire_owned() else {
            return reject(Error::Busy);
        };
        bounded_body(request, next, MAX_BODY_BYTES).await
    } else {
        bounded_body(request, next, 0).await
    }
}
#[derive(Clone, Copy)]
struct Failure {
    status: StatusCode,
    code: &'static str,
}
fn rejection(f: Failure) -> Response {
    (f.status, Json(json!({"error":{"code":f.code}}))).into_response()
}
pub(super) fn sanitize(response: &Response) -> Option<Response> {
    response
        .extensions()
        .get::<Failure>()
        .copied()
        .map(rejection)
}
fn reject(error: Error) -> Response {
    let (status, code) = match error {
        Error::InvalidInput => (StatusCode::BAD_REQUEST, "invalid_request"),
        Error::Unauthorized => (StatusCode::UNAUTHORIZED, "authentication_required"),
        Error::NotFound => (StatusCode::NOT_FOUND, "not_found"),
        Error::Conflict => (StatusCode::CONFLICT, "conflict"),
        Error::ResourceLimit | Error::ObservationLimit => {
            (StatusCode::PAYLOAD_TOO_LARGE, "input_limit")
        }
        Error::Busy => (StatusCode::TOO_MANY_REQUESTS, "rate_limit"),
        Error::OutcomeUnknown => (StatusCode::SERVICE_UNAVAILABLE, "outcome_unknown"),
        _ => (StatusCode::SERVICE_UNAVAILABLE, "unavailable"),
    };
    let f = Failure { status, code };
    let mut response = rejection(f);
    response.extensions_mut().insert(f);
    response
}
fn identity(value: &str) -> Result<Uuid> {
    target(value)
}
async fn list(
    State(shared): State<Arc<Shared>>,
    Path(device): Path<String>,
    headers: HeaderMap,
) -> Response {
    match caller(&headers, &shared)
        .and_then(|c| identity(&device).and_then(|d| shared.reminders.snapshot(&c, d)))
    {
        Ok(value) => Json(value).into_response(),
        Err(error) => reject(error),
    }
}
async fn perform(
    shared: &Shared,
    headers: &HeaderMap,
    device: &str,
    change: Result<Change>,
    status: StatusCode,
) -> Response {
    let result = match caller(headers, shared).and_then(|c| identity(device).map(|d| (c, d))) {
        Ok((caller, device)) => match change {
            Ok(change) => shared.reminders.change(caller, device, change).await,
            Err(error) => Err(error),
        },
        Err(error) => Err(error),
    };
    match result {
        Ok(receipt) => (status, Json(receipt)).into_response(),
        Err(error) => reject(error),
    }
}
async fn create(
    State(shared): State<Arc<Shared>>,
    Path(device): Path<String>,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    let change = if single(&headers, "content-type").and_then(|v| v.split(';').next())
        == Some("application/json")
    {
        CreateReservation::parse(&body)
            .map(Change::Create)
            .map_err(|_| Error::InvalidInput)
    } else {
        Err(Error::InvalidInput)
    };
    perform(&shared, &headers, &device, change, StatusCode::CREATED).await
}
async fn remove(
    State(shared): State<Arc<Shared>>,
    Path((device, id)): Path<(String, String)>,
    headers: HeaderMap,
) -> Response {
    perform(
        &shared,
        &headers,
        &device,
        identity(&id).map(Change::Remove),
        StatusCode::OK,
    )
    .await
}
async fn ack(
    State(shared): State<Arc<Shared>>,
    Path((device, id)): Path<(String, String)>,
    headers: HeaderMap,
) -> Response {
    perform(
        &shared,
        &headers,
        &device,
        identity(&id).map(Change::Ack),
        StatusCode::OK,
    )
    .await
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::runtime::http::AgentHttpFixture;
    #[tokio::test]
    async fn authenticated_device_scope_strict_input_and_real_due() {
        let f = AgentHttpFixture::new().await;
        let a = sodashitsu_domain::new_id().unwrap();
        let b = sodashitsu_domain::new_id().unwrap();
        let id = sodashitsu_domain::new_id().unwrap();
        let base = format!("{}/api/v1/desktop-reminders/{a}", f.server.url());
        let other = format!("{}/api/v1/desktop-reminders/{b}", f.server.url());
        assert_eq!(
            f.client.get(&base).send().await.unwrap().status(),
            StatusCode::UNAUTHORIZED
        );
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_millis() as u64;
        let body = json!({"id":id,"due_at_ms":now+1500,"title":"予定","body":"本文"});
        let response = f
            .client
            .post(format!("{base}/reservations"))
            .header("cookie", &f.cookie)
            .json(&body)
            .send()
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::CREATED);
        let denied = f
            .client
            .delete(format!("{other}/reservations/{id}"))
            .header("cookie", &f.cookie)
            .send()
            .await
            .unwrap();
        assert_eq!(denied.status(), StatusCode::NOT_FOUND);
        let duplicate = f
            .client
            .post(format!("{base}/reservations"))
            .header("cookie", &f.cookie)
            .json(&body)
            .send()
            .await
            .unwrap();
        assert_eq!(duplicate.status(), StatusCode::CONFLICT);
        assert_eq!(
            duplicate.json::<serde_json::Value>().await.unwrap()["error"]["code"],
            "conflict"
        );
        let malformed = format!(
            r#"{{"id":"{id}","id":"{id}","due_at_ms":{},"title":"a","body":"b"}}"#,
            now + 3000
        );
        let duplicate_key = f
            .client
            .post(format!("{base}/reservations"))
            .header("cookie", &f.cookie)
            .header("content-type", "application/json")
            .body(malformed)
            .send()
            .await
            .unwrap();
        assert_eq!(duplicate_key.status(), StatusCode::BAD_REQUEST);
        tokio::time::timeout(Duration::from_secs(5), async {
            loop {
                let value = f
                    .client
                    .get(&base)
                    .header("cookie", &f.cookie)
                    .send()
                    .await
                    .unwrap()
                    .json::<serde_json::Value>()
                    .await
                    .unwrap();
                if value["inbox"].as_array().unwrap().len() == 1 {
                    break;
                }
                tokio::time::sleep(Duration::from_millis(50)).await;
            }
        })
        .await
        .unwrap();
        let response = f
            .client
            .post(format!("{base}/inbox/{id}/ack"))
            .header("cookie", &f.cookie)
            .send()
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        let value = f
            .client
            .get(&base)
            .header("cookie", &f.cookie)
            .send()
            .await
            .unwrap()
            .json::<serde_json::Value>()
            .await
            .unwrap();
        assert_eq!(value["inbox"].as_array().unwrap().len(), 0);
        assert_eq!(value["reservations"][0]["delivered"], true);
        f.finish().await;
    }
    #[tokio::test]
    async fn save_failure_is_local_and_unknown_is_distinguished_from_rejection() {
        let f = AgentHttpFixture::new().await;
        let device = sodashitsu_domain::new_id().unwrap();
        let base = format!("{}/api/v1/desktop-reminders/{device}", f.server.url());
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_millis() as u64;
        let id = sodashitsu_domain::new_id().unwrap();
        let body = json!({"id":id,"due_at_ms":now+60000,"title":"a","body":"b"});
        f.server.shared.files.fail_next_reminder_save(false);
        let rejected = f
            .client
            .post(format!("{base}/reservations"))
            .header("cookie", &f.cookie)
            .json(&body)
            .send()
            .await
            .unwrap();
        assert_eq!(rejected.status(), StatusCode::SERVICE_UNAVAILABLE);
        assert_eq!(
            rejected.json::<serde_json::Value>().await.unwrap()["error"]["code"],
            "unavailable"
        );
        let current = f
            .client
            .get(&base)
            .header("cookie", &f.cookie)
            .send()
            .await
            .unwrap()
            .json::<serde_json::Value>()
            .await
            .unwrap();
        assert!(current["reservations"].as_array().unwrap().is_empty());
        f.server.shared.files.fail_next_reminder_save(true);
        let unknown = f
            .client
            .post(format!("{base}/reservations"))
            .header("cookie", &f.cookie)
            .json(&body)
            .send()
            .await
            .unwrap();
        assert_eq!(unknown.status(), StatusCode::SERVICE_UNAVAILABLE);
        assert_eq!(
            unknown.json::<serde_json::Value>().await.unwrap()["error"]["code"],
            "outcome_unknown"
        );
        tokio::time::timeout(Duration::from_secs(4), async {
            loop {
                let response = f
                    .client
                    .get(&base)
                    .header("cookie", &f.cookie)
                    .send()
                    .await
                    .unwrap();
                if response.status() == StatusCode::OK {
                    let value = response.json::<serde_json::Value>().await.unwrap();
                    assert_eq!(value["reservations"][0]["id"], id.to_string());
                    break;
                }
                tokio::time::sleep(Duration::from_millis(40)).await;
            }
        })
        .await
        .unwrap();
        let schedules = f
            .client
            .get(format!("{}/api/v1/schedules", f.server.url()))
            .header("cookie", &f.cookie)
            .send()
            .await
            .unwrap();
        assert_eq!(schedules.status(), StatusCode::OK);
        f.finish().await;
    }
}
