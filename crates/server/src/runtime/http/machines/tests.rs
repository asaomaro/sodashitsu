use super::*;
use crate::runtime::http::AgentHttpFixture;
use serde_json::Value;
use sodashitsu_machines::{Catalog, Profile, RemoteDirectory, Target};

fn id() -> Uuid {
    sodashitsu_domain::new_id().unwrap()
}

fn url(f: &AgentHttpFixture, suffix: &str) -> String {
    format!("{}/api/v1/machines{suffix}", f.server.url())
}

async fn read(f: &AgentHttpFixture) -> Value {
    let reply = f
        .client
        .get(url(f, ""))
        .header("cookie", &f.cookie)
        .send()
        .await
        .unwrap();
    assert_eq!(reply.status(), StatusCode::OK);
    assert_eq!(reply.headers()["cache-control"], "no-store");
    reply.json().await.unwrap()
}

async fn post(
    f: &AgentHttpFixture,
    suffix: &str,
    value: &Value,
    cookie: &str,
) -> (StatusCode, Value) {
    let reply = f
        .client
        .post(url(f, suffix))
        .header("cookie", cookie)
        .json(value)
        .send()
        .await
        .unwrap();
    (reply.status(), reply.json().await.unwrap())
}

async fn disabled_fixture(f: &AgentHttpFixture) -> Profile {
    let shared = &f.server.shared;
    let mut headers = HeaderMap::new();
    headers.insert(header::COOKIE, f.cookie.parse().unwrap());
    let (caller, service) = authenticate(&headers, shared).unwrap();
    let before = service.store.current().unwrap();
    let profile = Profile::new(
        id(),
        "private",
        Target::parse("fixture").unwrap(),
        RemoteDirectory::parse("/fixture state").unwrap(),
        false,
    )
    .unwrap();
    let catalog = Catalog::new(id(), vec![profile.clone()]).unwrap();
    let mut ticket = service
        .store
        .save(
            caller,
            before.revision(),
            catalog.clone(),
            Arc::new(|| Ok(())),
        )
        .unwrap();
    let report = ticket.wait().await.unwrap();
    assert!(report.known);
    service
        .manager
        .publish(before.revision(), catalog, None)
        .unwrap()
        .wait()
        .await
        .unwrap();
    profile
}

#[tokio::test]
async fn stopping_a_distinguishes_unsent_scoped_changes_from_generic_unavailability() {
    use hyper::service::Service;
    use hyper_util::service::TowerToHyperService;

    let fixture = AgentHttpFixture::new().await;
    let shared = fixture.server.shared.clone();
    let http = TowerToHyperService::new(super::super::router(shared.clone()));
    shared.clients.stop();
    let scoped = format!("/api/v1/machine-channels/{}/api/v1/workspaces", id());
    let mut outcomes = Vec::new();
    for path in [scoped.as_str(), "/api/v1/workspaces"] {
        let request = Request::post(path).body(Body::empty()).unwrap();
        let reply = http.call(request).await.unwrap();
        let status = reply.status();
        let body = axum::body::to_bytes(reply.into_body(), 512).await.unwrap();
        outcomes.push((status, serde_json::from_slice::<Value>(&body).unwrap()));
    }
    fixture.finish().await;
    assert_eq!(
        outcomes,
        [
            (
                StatusCode::SERVICE_UNAVAILABLE,
                json!({"error":{"code":"machine_unavailable"}})
            ),
            (
                StatusCode::SERVICE_UNAVAILABLE,
                json!({"error":{"code":"unavailable"}})
            ),
        ]
    );
}

#[tokio::test]
async fn machine_management_uses_normal_http_auth_host_origin_and_private_current_data() {
    let f = AgentHttpFixture::new().await;
    let p = disabled_fixture(&f).await;
    let read = read(&f).await;
    let actual_boot = std::fs::read(f.config.state_dir.join("bridge.json")).unwrap();
    let actual_boot: Value = serde_json::from_slice(&actual_boot).unwrap();
    assert_eq!(read["runtime_id"], actual_boot["server_instance_id"]);
    let row = &read["machines"][0];
    assert_eq!(row["id"], p.id().to_string());
    assert_eq!(row["status"], "disabled");
    assert!(row["connection_id"].is_null() && row["peer_instance_id"].is_null());
    assert!(row["last_response_ms"].is_null() && row["profile_generation"].is_string());
    let mut keys: Vec<_> = row
        .as_object()
        .unwrap()
        .keys()
        .map(String::as_str)
        .collect();
    keys.sort_unstable();
    assert_eq!(
        keys,
        [
            "connection_id",
            "enabled",
            "error",
            "id",
            "label",
            "last_response_ms",
            "peer_instance_id",
            "profile_generation",
            "remote_state_dir",
            "status",
            "target"
        ]
    );
    let denied = f.client.get(url(&f, "")).send().await.unwrap();
    assert_eq!(denied.status(), StatusCode::UNAUTHORIZED);
    for (key, value) in [
        ("origin", "https://invalid.example"),
        ("host", "invalid.example"),
    ] {
        let denied = f
            .client
            .get(url(&f, ""))
            .header("cookie", &f.cookie)
            .header(key, value)
            .send()
            .await
            .unwrap();
        assert_eq!(denied.status(), StatusCode::FORBIDDEN);
    }
    let reject = post(
        &f,
        "/open",
        &json!({"machine_id":p.id(),"expected_generation":id()}),
        &f.cookie,
    )
    .await;
    assert_eq!(reject.0, StatusCode::CONFLICT);
    assert_eq!(reject.1["error"]["code"], "machine_changed");
    let reject = post(
        &f,
        "/open",
        &json!({"machine_id":p.id(),"expected_generation":row["profile_generation"]}),
        &f.cookie,
    )
    .await;
    assert_eq!(reject.0, StatusCode::SERVICE_UNAVAILABLE);
    let reject = post(&f, "/open", &json!({"machine_id":p.id(),"expected_generation":row["profile_generation"],"realm_id":id()}), &f.cookie).await;
    assert_eq!(reject.0, StatusCode::BAD_REQUEST);
    let positional = json!([p.id(), row["profile_generation"]]);
    assert_eq!(
        post(&f, "/open", &positional, &f.cookie).await.0,
        StatusCode::BAD_REQUEST
    );
    let duplicate = format!(
        r#"{{"machine_id":"{}","machine_id":"{}","expected_generation":"{}"}}"#,
        p.id(),
        p.id(),
        row["profile_generation"].as_str().unwrap()
    );
    let response = f
        .client
        .post(url(&f, "/open"))
        .header("cookie", &f.cookie)
        .header("content-type", "application/json")
        .body(duplicate)
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::BAD_REQUEST);
    f.finish().await;
}

#[tokio::test]
async fn machine_http_receipts_pin_runtime_intent_owner_and_revision() {
    let f = AgentHttpFixture::new().await;
    let p = disabled_fixture(&f).await;
    let before = read(&f).await;
    let operation = id();
    let mut command = json!({
        "runtime_id": before["runtime_id"], "operation_id": operation,
        "expected_revision": before["revision"],
        "change":{"kind":"rename","machine_id":p.id(),"label":"new label"}
    });
    let other = f
        .client
        .post(format!("{}/api/v1/login", f.server.url()))
        .json(&json!({"token":f.token.expose()}))
        .send()
        .await
        .unwrap();
    let other = other.headers()["set-cookie"]
        .to_str()
        .unwrap()
        .split(';')
        .next()
        .unwrap()
        .to_owned();
    let reference = json!({"runtime_id":before["runtime_id"],"operation_id":operation});
    let (status, first) = post(&f, "/change", &command, &f.cookie).await;
    assert_eq!(status, StatusCode::ACCEPTED, "{first}");
    assert_eq!(first["operation_id"], operation.to_string());
    assert_eq!(
        post(&f, "/change", &command, &f.cookie).await.0,
        StatusCode::ACCEPTED
    );
    for action in ["/operation", "/cancel"] {
        let denied = post(&f, action, &reference, &other).await;
        assert_eq!(denied.0, StatusCode::CONFLICT);
        assert!(denied.1.get("operation_id").is_none());
    }
    let done = tokio::time::timeout(Duration::from_secs(3), async {
        loop {
            let (status, current) = post(&f, "/operation", &reference, &f.cookie).await;
            assert_eq!(status, StatusCode::OK);
            if current["status"] == "succeeded" {
                break current;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .unwrap();
    assert_eq!(done["save_effect"], "replaced");
    assert_eq!(
        post(&f, "/cancel", &reference, &f.cookie).await.0,
        StatusCode::CONFLICT
    );
    command["change"]["label"] = json!("different intent");
    assert_eq!(
        post(&f, "/change", &command, &f.cookie).await.0,
        StatusCode::CONFLICT
    );
    command["runtime_id"] = json!(id());
    assert_eq!(
        post(&f, "/change", &command, &f.cookie).await.0,
        StatusCode::CONFLICT
    );
    let after = read(&f).await;
    assert_ne!(before["revision"], after["revision"]);
    assert_eq!(
        before["machines"][0]["profile_generation"],
        after["machines"][0]["profile_generation"]
    );
    assert_eq!(after["machines"][0]["label"], "new label");
    let duplicate = format!(
        r#"{{"runtime_id":"{}","operation_id":"{operation}","operation_id":"{operation}"}}"#,
        before["runtime_id"].as_str().unwrap()
    );
    let rejected = f
        .client
        .post(url(&f, "/operation"))
        .header("cookie", &f.cookie)
        .header("content-type", "application/json")
        .body(duplicate)
        .send()
        .await
        .unwrap();
    assert_eq!(rejected.status(), StatusCode::BAD_REQUEST);
    f.server.shared.machines.get().unwrap().manager.seal();
    command["runtime_id"] = before["runtime_id"].clone();
    command["change"]["label"] = json!("new label");
    let duplicate_known = post(&f, "/change", &command, &f.cookie).await.0;
    let existing_receipt = post(&f, "/operation", &reference, &f.cookie).await.0;
    command["operation_id"] = json!(id());
    let fresh_denied = post(&f, "/change", &command, &f.cookie).await.0;
    let root = f.root.clone();
    let shutdown = f.server.shutdown().await;
    std::fs::remove_dir_all(root).unwrap();
    assert!(matches!(shutdown, Err(Error::ShutdownIncomplete)));
    assert_eq!(duplicate_known, StatusCode::ACCEPTED);
    assert_eq!(existing_receipt, StatusCode::OK);
    assert_eq!(fresh_denied, StatusCode::SERVICE_UNAVAILABLE);
}
