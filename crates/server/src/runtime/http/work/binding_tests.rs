use super::binding_storage::{assign_project, report, target_project};
use super::*;
use std::{fs, os::unix::fs::MetadataExt, path::Path};
use uuid::Uuid;

const PATH: &str = "/api/v1/work/binding";

fn post(f: &AgentHttpFixture, route: &str) -> reqwest::RequestBuilder {
    f.client
        .post(format!("{}{route}", f.server.url()))
        .header("cookie", &f.cookie)
}

fn request(f: &AgentHttpFixture, action: &str) -> Value {
    json!({"action":action, "workspace_id":f.workspace, "pane_id":f.pane, "run_id":f.run, "connection_id":null})
}

async fn query(f: &AgentHttpFixture, request: &Value, status: StatusCode) -> Value {
    let response = post(f, PATH).json(request).send().await.unwrap();
    assert_eq!(response.status(), status);
    assert_eq!(response.headers()["Cache-Control"], "no-store");
    let bytes = response.bytes().await.unwrap();
    let limit = if request["action"] == "prepare" && request["intent"] != "clear" {
        64 * 1024
    } else {
        sodashitsu_protocol::work_binding::HTTP_BYTES
    };
    assert!(bytes.len() <= limit);
    serde_json::from_slice(&bytes).unwrap()
}

async fn prepare(
    f: &AgentHttpFixture,
    intent: &str,
    target: Option<Uuid>,
    revision: Value,
) -> Value {
    let mut body = request(f, "prepare");
    body["intent"] = json!(intent);
    body["expected_revision"] = revision;
    if let Some(target) = target {
        body["target_workspace_id"] = json!(target);
    }
    query(f, &body, StatusCode::OK).await
}

#[tokio::test(flavor = "multi_thread", worker_threads = 3)]
async fn prepare_reply_reports_remaining_registered_lifetime_after_delay() {
    let f = AgentHttpFixture::new().await;
    let (target, _) = target_project(&f).await;
    report(&f, start(Engine::Claude, A_SESSION)).await;
    let mut body = request(&f, "prepare");
    body["intent"] = json!("set");
    body["target_workspace_id"] = json!(target);
    body["expected_revision"] = Value::Null;
    let (entered, release) = f.server.shared.work_binding.pause_commit_for_test(true);
    let pending = post(&f, PATH).json(&body);
    let pending = tokio::spawn(async move { pending.send().await.unwrap() });
    tokio::time::timeout(Duration::from_secs(2), entered)
        .await
        .unwrap()
        .unwrap();
    tokio::time::sleep(Duration::from_millis(75)).await;
    let before = std::time::Instant::now();
    release.send(()).unwrap();
    let response = pending.await.unwrap();
    let after = std::time::Instant::now();
    assert_eq!(response.status(), StatusCode::OK);
    let result: Value = response.json().await.unwrap();
    let remaining = result["expires_in_ms"].as_u64().unwrap();
    assert!((1..300_000).contains(&remaining));
    let id = Uuid::parse_str(result["context_id"].as_str().unwrap()).unwrap();
    let deadline = f
        .server
        .shared
        .work_binding
        .context_expiry_for_test(id)
        .unwrap();
    assert!(u128::from(remaining) <= deadline.saturating_duration_since(before).as_millis());
    assert!(u128::from(remaining) + 1 >= deadline.saturating_duration_since(after).as_millis());
    f.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 3)]
async fn actual_http_work_binding_accepts_current_cookie_scope_and_expected_revision() {
    let f = AgentHttpFixture::new().await;
    let (target, project) = target_project(&f).await;
    let read = request(&f, "read");
    let unauthenticated = f
        .client
        .post(format!("{}{PATH}", f.server.url()))
        .json(&read)
        .send()
        .await
        .unwrap();
    assert_eq!(unauthenticated.status(), StatusCode::UNAUTHORIZED);
    assert_eq!(
        post(&f, PATH).body("{}").send().await.unwrap().status(),
        StatusCode::BAD_REQUEST
    );
    let mut wrong_workspace = read.clone();
    wrong_workspace["workspace_id"] = json!(target);
    query(&f, &wrong_workspace, StatusCode::NOT_FOUND).await;
    let mut wrong_run = read.clone();
    wrong_run["run_id"] = json!(sodashitsu_domain::new_id().unwrap());
    query(&f, &wrong_run, StatusCode::CONFLICT).await;
    let mut forged = read.clone();
    forged["session_id"] = json!(A_SESSION);
    query(&f, &forged, StatusCode::BAD_REQUEST).await;
    let mut too_long = serde_json::to_vec(&read).unwrap();
    too_long.resize(sodashitsu_protocol::work_binding::HTTP_BYTES + 1, b' ');
    assert_eq!(
        post(&f, PATH)
            .header("content-type", "application/json")
            .body(too_long)
            .send()
            .await
            .unwrap()
            .status(),
        StatusCode::PAYLOAD_TOO_LARGE
    );
    assert_eq!(query(&f, &read, StatusCode::OK).await["status"], "unbound");
    let mut old = request(&f, "set");
    old["target_workspace_id"] = json!(target);
    old["expected_revision"] = Value::Null;
    query(&f, &old, StatusCode::BAD_REQUEST).await;
    report(&f, start(Engine::Claude, A_SESSION)).await;
    assign_project(&f, target, Some(Path::new("/proc")));
    let mut unsupported = request(&f, "prepare");
    unsupported["intent"] = json!("set");
    unsupported["target_workspace_id"] = json!(target);
    unsupported["expected_revision"] = Value::Null;
    assert_eq!(
        query(&f, &unsupported, StatusCode::CONFLICT).await,
        json!({"error":{"code":"work_unsupported"}})
    );
    assign_project(&f, target, Some(&project));
    let prepared = prepare(&f, "set", Some(target), Value::Null).await;
    assert_eq!(prepared["project"]["path"], json!(project));
    old["context_id"] = prepared["context_id"].clone();
    let mut wrong = old.clone();
    wrong["target_workspace_id"] = json!(f.workspace);
    query(&f, &wrong, StatusCode::CONFLICT).await;
    let bound = query(&f, &old, StatusCode::OK).await;
    assert_eq!(bound["target_workspace_id"], json!(target));
    query(&f, &old, StatusCode::NOT_FOUND).await;
    assign_project(&f, target, Some(Path::new("/proc")));
    let saved = f.config.state_dir.join("work-bindings.json");
    let original = fs::read(&saved).unwrap();
    let mut stored: Value = serde_json::from_slice(&original).unwrap();
    let data = fs::metadata("/proc").unwrap();
    stored["bindings"][0]["project_dir"] = json!("/proc");
    stored["bindings"][0]["device"] = json!(data.dev());
    stored["bindings"][0]["inode"] = json!(data.ino());
    fs::write(&saved, serde_json::to_vec(&stored).unwrap()).unwrap();
    assert_eq!(query(&f, &read, StatusCode::OK).await["status"], "stale");
    fs::write(saved, original).unwrap();
    assign_project(&f, target, Some(&project));
    report(&f, start(Engine::Codex, B_SESSION)).await;
    assert_eq!(query(&f, &read, StatusCode::OK).await["status"], "stale");
    let prepared = prepare(&f, "clear", None, bound["revision"].clone()).await;
    let mut clear = request(&f, "clear");
    clear["context_id"] = prepared["context_id"].clone();
    clear["expected_revision"] = bound["revision"].clone();
    assert_eq!(query(&f, &clear, StatusCode::OK).await["status"], "unbound");
    f.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 3)]
async fn prepared_set_rejects_same_run_report_aba_without_writing() {
    let f = AgentHttpFixture::new().await;
    let (target, _) = target_project(&f).await;
    report(&f, start(Engine::Claude, A_SESSION)).await;
    let prepared = prepare(&f, "set", Some(target), Value::Null).await;
    report(&f, start(Engine::Claude, B_SESSION)).await;
    report(&f, start(Engine::Claude, A_SESSION)).await;
    let mut set = request(&f, "set");
    set["context_id"] = prepared["context_id"].clone();
    set["target_workspace_id"] = json!(target);
    set["expected_revision"] = Value::Null;
    query(&f, &set, StatusCode::CONFLICT).await;
    assert!(!f.config.state_dir.join("work-bindings.json").exists());
    f.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 3)]
async fn prepared_context_session_capacity_and_single_consumption() {
    let f = AgentHttpFixture::new().await;
    let (target, _) = target_project(&f).await;
    report(&f, start(Engine::Claude, A_SESSION)).await;
    let mut contexts = Vec::new();
    for _ in 0..16 {
        contexts.push(prepare(&f, "set", Some(target), Value::Null).await["context_id"].clone());
    }
    let mut preparation = request(&f, "prepare");
    preparation["intent"] = json!("set");
    preparation["target_workspace_id"] = json!(target);
    preparation["expected_revision"] = Value::Null;
    query(&f, &preparation, StatusCode::TOO_MANY_REQUESTS).await;
    let mut set = request(&f, "set");
    set["context_id"] = contexts[0].clone();
    set["target_workspace_id"] = json!(target);
    set["expected_revision"] = Value::Null;
    let first = post(&f, PATH).json(&set).send();
    let second = post(&f, PATH).json(&set).send();
    let (first, second) = tokio::join!(first, second);
    let statuses = [first.unwrap().status(), second.unwrap().status()];
    assert_eq!(
        statuses
            .iter()
            .filter(|&&status| status == StatusCode::OK)
            .count(),
        1
    );
    assert_eq!(
        statuses
            .iter()
            .filter(|&&status| status == StatusCode::NOT_FOUND)
            .count(),
        1
    );
    f.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 3)]
async fn expired_preparation_is_pruned_before_lookup() {
    let f = AgentHttpFixture::new().await;
    let (target, _) = target_project(&f).await;
    report(&f, start(Engine::Claude, A_SESSION)).await;
    let prepared = prepare(&f, "set", Some(target), Value::Null).await;
    let id = Uuid::parse_str(prepared["context_id"].as_str().unwrap()).unwrap();
    f.server.shared.work_binding.expire_context_for_test(id);
    let mut set = request(&f, "set");
    set["context_id"] = json!(id);
    set["target_workspace_id"] = json!(target);
    set["expected_revision"] = Value::Null;
    query(&f, &set, StatusCode::NOT_FOUND).await;
    f.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 3)]
async fn prepared_target_rejects_project_configuration_aba() {
    let f = AgentHttpFixture::new().await;
    let (target, project) = target_project(&f).await;
    report(&f, start(Engine::Claude, A_SESSION)).await;
    let prepared = prepare(&f, "set", Some(target), Value::Null).await;
    assign_project(&f, target, Some(Path::new("/proc")));
    assign_project(&f, target, Some(&project));
    let mut set = request(&f, "set");
    set["context_id"] = prepared["context_id"].clone();
    set["target_workspace_id"] = json!(target);
    set["expected_revision"] = Value::Null;
    query(&f, &set, StatusCode::CONFLICT).await;
    assert!(!f.config.state_dir.join("work-bindings.json").exists());
    f.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 3)]
async fn actual_http_work_binding_preserves_unknown_effect_code_for_owned_commit() {
    let f = AgentHttpFixture::new().await;
    let (target, _) = target_project(&f).await;
    report(&f, start(Engine::Claude, A_SESSION)).await;
    let mut set = request(&f, "set");
    set["target_workspace_id"] = json!(target);
    set["expected_revision"] = Value::Null;
    set["context_id"] = prepare(&f, "set", Some(target), Value::Null).await["context_id"].clone();
    let (entered, release) = f.server.shared.work_binding.pause_commit_for_test(true);
    let request = post(&f, PATH).json(&set);
    let submitted = tokio::spawn(async move { request.send().await.unwrap() });
    tokio::time::timeout(Duration::from_secs(2), entered)
        .await
        .unwrap()
        .unwrap();
    let response = submitted.await.unwrap();
    assert_eq!(response.status(), StatusCode::SERVICE_UNAVAILABLE);
    assert_eq!(response.headers()["cache-control"], "no-store");
    assert_eq!(
        response.json::<Value>().await.unwrap(),
        json!({"error":{"code":"work_binding_outcome_unknown"}})
    );
    release.send(()).unwrap();
    let read = query(&f, &self::request(&f, "read"), StatusCode::OK).await;
    assert_eq!(read["target_workspace_id"], json!(target));
    f.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 3)]
async fn actual_http_disconnect_cancels_before_work_binding_publishes() {
    use tokio::{io::AsyncWriteExt, net::TcpStream};

    let f = AgentHttpFixture::new().await;
    let (target, _) = target_project(&f).await;
    report(&f, start(Engine::Claude, A_SESSION)).await;
    let broker = &f.server.shared.work_binding;
    let file = f.config.state_dir.join("work-bindings.json");
    let mut set = request(&f, "set");
    set["target_workspace_id"] = json!(target);
    set["expected_revision"] = Value::Null;
    set["context_id"] = prepare(&f, "set", Some(target), Value::Null).await["context_id"].clone();
    let body = serde_json::to_string(&set).unwrap();
    let headers = format!(
        "POST {PATH} HTTP/1.1\r\nHost: {}\r\nCookie: {}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        f.server.address(),
        f.cookie,
        body.len()
    );
    let (entered, release) = broker.pause_commit_for_test(false);
    let mut socket = TcpStream::connect(f.server.address()).await.unwrap();
    socket.write_all(headers.as_bytes()).await.unwrap();
    socket.write_all(body.as_bytes()).await.unwrap();
    tokio::time::timeout(Duration::from_secs(2), entered)
        .await
        .unwrap()
        .unwrap();
    let transport = &f.server.shared.transport_slots;
    let while_connected = transport.available_permits();
    drop(socket);
    tokio::time::timeout(Duration::from_secs(2), async {
        while transport.available_permits() <= while_connected {
            tokio::task::yield_now().await;
        }
    })
    .await
    .unwrap();
    assert_eq!(broker.in_flight_for_test(), 1);
    release.send(()).unwrap();
    tokio::time::timeout(Duration::from_secs(2), async {
        while broker.in_flight_for_test() != 0 {
            tokio::task::yield_now().await;
        }
    })
    .await
    .unwrap();
    assert!(!file.exists());
    assert_eq!(
        query(&f, &request(&f, "read"), StatusCode::OK).await["status"],
        "unbound"
    );
    f.finish().await;
}

async fn binding_confirmation_login(f: &AgentHttpFixture) -> String {
    // Login rate limiting is separate from mutation retry. Keep setup bounded.
    tokio::time::timeout(Duration::from_secs(30), async {
        loop {
            let response = f
                .client
                .post(format!("{}/api/v1/login", f.server.url()))
                .json(&json!({"token": f.token.expose()}))
                .send()
                .await
                .unwrap();
            if response.status() == StatusCode::TOO_MANY_REQUESTS {
                tokio::time::sleep(Duration::from_millis(250)).await;
                continue;
            }
            assert_eq!(response.status(), StatusCode::OK);
            break response.headers()["set-cookie"]
                .to_str()
                .unwrap()
                .split(';')
                .next()
                .unwrap()
                .to_owned();
        }
    })
    .await
    .unwrap()
}

async fn binding_confirmation_socket(
    f: &AgentHttpFixture,
    cookie: &str,
) -> (
    tokio_tungstenite::WebSocketStream<tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>>,
    String,
) {
    use futures_util::StreamExt;
    use tokio_tungstenite::tungstenite::client::IntoClientRequest;
    let mut request = format!("ws://{}/api/v1/ws", f.server.address())
        .into_client_request()
        .unwrap();
    for (name, value) in [
        ("cookie", cookie),
        ("origin", &f.server.url()),
        ("sec-websocket-protocol", "soda.v1"),
    ] {
        request.headers_mut().insert(name, value.parse().unwrap());
    }
    let (mut socket, _) = tokio_tungstenite::connect_async(request).await.unwrap();
    let message = tokio::time::timeout(Duration::from_secs(4), socket.next())
        .await
        .unwrap()
        .unwrap()
        .unwrap();
    let welcome: Value = serde_json::from_str(message.to_text().unwrap()).unwrap();
    assert_eq!(welcome["event"], "welcome");
    (
        socket,
        welcome["connection_id"].as_str().unwrap().to_owned(),
    )
}

async fn binding_confirmation_wait_closed(f: &AgentHttpFixture, connection: &str) {
    tokio::time::timeout(Duration::from_secs(4), async {
        while f.server.shared.clients.is_live_connection(connection) {
            tokio::task::yield_now().await;
        }
    })
    .await
    .unwrap();
}

async fn binding_confirmation_cookie_call(
    f: &AgentHttpFixture,
    cookie: &str,
    body: &Value,
    status: StatusCode,
) -> Value {
    let response = f
        .client
        .post(format!("{}{PATH}", f.server.url()))
        .header("cookie", cookie)
        .json(body)
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), status);
    response.json().await.unwrap()
}

async fn binding_confirmation_set(f: &AgentHttpFixture, target: Uuid) -> Value {
    let prepared = prepare(f, "set", Some(target), Value::Null).await;
    let mut set = request(f, "set");
    set["target_workspace_id"] = json!(target);
    set["expected_revision"] = Value::Null;
    set["context_id"] = prepared["context_id"].clone();
    query(f, &set, StatusCode::OK).await["revision"].clone()
}

#[tokio::test(flavor = "multi_thread", worker_threads = 3)]
async fn binding_confirmation_other_owner_cannot_consume_preparation() {
    let f = AgentHttpFixture::new().await;
    let (target, _) = target_project(&f).await;
    report(&f, start(Engine::Claude, A_SESSION)).await;
    let other = binding_confirmation_login(&f).await;
    let prepared = prepare(&f, "set", Some(target), Value::Null).await;
    let mut set = request(&f, "set");
    set["target_workspace_id"] = json!(target);
    set["expected_revision"] = Value::Null;
    set["context_id"] = prepared["context_id"].clone();
    binding_confirmation_cookie_call(&f, &other, &set, StatusCode::NOT_FOUND).await;
    assert_eq!(query(&f, &set, StatusCode::OK).await["status"], "bound");
    f.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 3)]
async fn binding_confirmation_closed_actual_websocket_prunes_preparation() {
    let f = AgentHttpFixture::new().await;
    let (target, _) = target_project(&f).await;
    report(&f, start(Engine::Claude, A_SESSION)).await;
    let (mut socket, connection) = binding_confirmation_socket(&f, &f.cookie).await;
    let mut prep = request(&f, "prepare");
    prep["connection_id"] = json!(connection);
    prep["intent"] = json!("set");
    prep["target_workspace_id"] = json!(target);
    prep["expected_revision"] = Value::Null;
    let prepared = query(&f, &prep, StatusCode::OK).await;
    socket.close(None).await.unwrap();
    drop(socket);
    binding_confirmation_wait_closed(&f, &connection).await;
    let mut set = request(&f, "set");
    set["connection_id"] = json!(connection);
    set["context_id"] = prepared["context_id"].clone();
    set["target_workspace_id"] = json!(target);
    set["expected_revision"] = Value::Null;
    query(&f, &set, StatusCode::NOT_FOUND).await;
    assert!(!f.config.state_dir.join("work-bindings.json").exists());
    f.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 3)]
async fn binding_confirmation_ended_clear_and_report_change_fence() {
    let f = AgentHttpFixture::new().await;
    let (target, _) = target_project(&f).await;
    report(&f, start(Engine::Claude, A_SESSION)).await;
    let revision = binding_confirmation_set(&f, target).await;
    report(&f, end(Engine::Claude, A_SESSION)).await;
    let prepared = prepare(&f, "clear", None, revision.clone()).await;
    assert_eq!(prepared["report_state"], "ended");
    let mut clear = request(&f, "clear");
    clear["context_id"] = prepared["context_id"].clone();
    clear["expected_revision"] = revision;
    report(&f, start(Engine::Claude, B_SESSION)).await;
    let file = f.config.state_dir.join("work-bindings.json");
    let before = fs::read(&file).unwrap();
    query(&f, &clear, StatusCode::CONFLICT).await;
    assert_eq!(fs::read(&file).unwrap(), before);
    report(&f, end(Engine::Claude, B_SESSION)).await;
    let prepared = prepare(&f, "clear", None, clear["expected_revision"].clone()).await;
    assert_eq!(prepared["report_state"], "ended");
    clear["context_id"] = prepared["context_id"].clone();
    assert_eq!(query(&f, &clear, StatusCode::OK).await["status"], "unbound");
    f.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 3)]
async fn binding_confirmation_unreported_clear_uses_current_run_and_report() {
    let mut f = AgentHttpFixture::new().await;
    let (target, _) = target_project(&f).await;
    report(&f, start(Engine::Claude, A_SESSION)).await;
    let revision = binding_confirmation_set(&f, target).await;
    let (mut socket, connection) = binding_confirmation_socket(&f, &f.cookie).await;
    let stopped = f
        .client
        .post(format!("{}/api/v1/panes/{}/stop", f.server.url(), f.pane))
        .header("cookie", &f.cookie)
        .header("soda-connection-id", &connection)
        .header("soda-run-id", f.run.to_string())
        .send()
        .await
        .unwrap();
    assert_eq!(stopped.status(), StatusCode::OK);
    assert_eq!(
        f.client
            .post(format!("{}/api/v1/panes/{}/start", f.server.url(), f.pane))
            .header("cookie", &f.cookie)
            .send()
            .await
            .unwrap()
            .status(),
        StatusCode::OK
    );
    let state: Value = f
        .client
        .get(format!("{}/api/v1/panes/{}/status", f.server.url(), f.pane))
        .header("cookie", &f.cookie)
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    let old_run = f.run;
    f.run = Uuid::parse_str(state["run_id"].as_str().unwrap()).unwrap();
    assert_ne!(f.run, old_run);
    let prepared = prepare(&f, "clear", None, revision.clone()).await;
    assert_eq!(prepared["report_state"], "awaiting_report");
    let mut clear = request(&f, "clear");
    clear["context_id"] = prepared["context_id"].clone();
    clear["expected_revision"] = revision;
    assert_eq!(query(&f, &clear, StatusCode::OK).await["status"], "unbound");
    socket.close(None).await.unwrap();
    drop(socket);
    f.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 3)]
async fn binding_confirmation_global_capacity_prunes_logged_out_owner() {
    let f = AgentHttpFixture::new().await;
    let (target, _) = target_project(&f).await;
    report(&f, start(Engine::Claude, A_SESSION)).await;
    let mut owners = vec![f.cookie.clone()];
    for _ in 0..8 {
        owners.push(binding_confirmation_login(&f).await);
    }
    let mut prep = request(&f, "prepare");
    prep["intent"] = json!("set");
    prep["target_workspace_id"] = json!(target);
    prep["expected_revision"] = Value::Null;
    for owner in &owners[..8] {
        for _ in 0..16 {
            binding_confirmation_cookie_call(&f, owner, &prep, StatusCode::OK).await;
        }
    }
    binding_confirmation_cookie_call(&f, &owners[8], &prep, StatusCode::TOO_MANY_REQUESTS).await;
    let response = f
        .client
        .post(format!("{}/api/v1/logout", f.server.url()))
        .header("cookie", &owners[1])
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    binding_confirmation_cookie_call(&f, &owners[8], &prep, StatusCode::OK).await;
    f.finish().await;
}
