#![cfg(all(feature = "runtime", feature = "test-support", target_os = "linux"))]
mod extension_common;
use extension_common::*;
use futures_util::StreamExt;
use serde_json::{Value, json};
use sodashitsu_server::runtime::{Server, ServerHandle};
use std::{
    os::unix::fs::{DirBuilderExt, PermissionsExt},
    path::PathBuf,
    time::Duration,
};
use tokio_tungstenite::tungstenite::client::IntoClientRequest;
type Socket =
    tokio_tungstenite::WebSocketStream<tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>>;
fn entry(id: &str) -> Value {
    let program = PathBuf::from(
        std::env::var_os("SODA_TEST_EXTENSION_BIN").expect("run scripts/smoke --extensions"),
    );
    assert!(program.is_absolute() && program.is_file());
    json!({"id":id,"execution":{"kind":"native","program":program,"args":["server"]}})
}
async fn screen(server: &ServerHandle, cookie: &str) -> (Socket, String) {
    let mut request = format!("{}/api/v1/ws", server.url().replacen("http://", "ws://", 1))
        .into_client_request()
        .unwrap();
    request
        .headers_mut()
        .insert("cookie", cookie.parse().unwrap());
    request
        .headers_mut()
        .insert("origin", server.url().parse().unwrap());
    request
        .headers_mut()
        .insert("sec-websocket-protocol", "soda.v1".parse().unwrap());
    let (mut socket, _) = tokio_tungstenite::connect_async(request).await.unwrap();
    let welcome: Value =
        serde_json::from_str(socket.next().await.unwrap().unwrap().to_text().unwrap()).unwrap();
    assert_eq!(welcome["event"], "welcome");
    (socket, welcome["connection_id"].as_str().unwrap().into())
}
async fn candidate(server: &ServerHandle, cookie: &str, key: &str) -> Value {
    let response = operation(server, cookie, "candidate", Some(json!({"key":key}))).await;
    assert_eq!(response.status(), 200);
    response.json().await.unwrap()
}
fn intent(candidate: &Value, change: Value) -> Value {
    json!({"operation_id":sodashitsu_domain::new_id().unwrap(),"key":candidate["key"],"digest":candidate["digest"],"change":change})
}
async fn submit(
    server: &ServerHandle,
    cookie: &str,
    connection: &str,
    body: &Value,
) -> reqwest::Response {
    client()
        .post(format!("{}/api/v1/extensions/change", server.url()))
        .header("cookie", cookie)
        .header("soda-connection-id", connection)
        .json(body)
        .send()
        .await
        .unwrap()
}
async fn result(server: &ServerHandle, cookie: &str, id: &Value) -> Value {
    let response = operation(
        server,
        cookie,
        "operation",
        Some(json!({"operation_id":id})),
    )
    .await;
    assert_eq!(response.status(), 200);
    response.json().await.unwrap()
}
async fn terminal(server: &ServerHandle, cookie: &str, id: &Value) -> Value {
    tokio::time::timeout(Duration::from_secs(6), async {
        loop {
            let value = result(server, cookie, id).await;
            if !matches!(
                value["status"].as_str().unwrap(),
                "queued" | "running" | "uncertain"
            ) {
                return value;
            }
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    })
    .await
    .unwrap()
}
async fn decision(server: &ServerHandle, cookie: &str, key: &str, expected: &str) {
    tokio::time::timeout(Duration::from_secs(6), async {
        loop {
            let view = list(server, cookie).await;
            if view["extensions"]
                .as_array()
                .unwrap()
                .iter()
                .any(|v| v["key"] == key && v["decision"] == expected)
            {
                return;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .unwrap()
}
async fn change(
    server: &ServerHandle,
    cookie: &str,
    connection: &str,
    candidate: &Value,
    kind: Value,
) -> Value {
    // Only a retained core pre-write rejection is retried as a fresh explicit
    // test intent. An accepted unknown mutation is never replayed.
    tokio::time::timeout(Duration::from_secs(6), async {
        loop {
            let body = intent(candidate, kind.clone());
            let response = submit(server, cookie, connection, &body).await;
            assert_eq!(response.status(), 200);
            let value = terminal(server, cookie, &body["operation_id"]).await;
            if value["status"] == "rejected" && value["error"] == "busy" {
                tokio::time::sleep(Duration::from_millis(10)).await;
                continue;
            }
            return value;
        }
    })
    .await
    .unwrap()
}
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn live_screen_changes_are_session_bound_digest_checked_recorded_and_persistent() {
    let root = Temp::new();
    root.registration(json!([entry("native")]));
    let mut server = Server::start(root.config()).await.unwrap();
    let cookie = login(&mut server).await;
    let view = ready(&server, &cookie).await;
    let row = &view["extensions"][0];
    assert_eq!(row["id"], "native");
    assert_eq!(row["scope"], "user");
    assert_eq!(row["configured_enabled"], true);
    assert_eq!(row["disabled_by_user"], false);
    let c = candidate(&server, &cookie, "user:native").await;
    assert_eq!(c["entry"]["execution"], entry("native")["execution"]);
    assert!(c["root"].is_null());
    let (socket, connection) = screen(&server, &cookie).await;
    let body = intent(&c, json!({"kind":"enabled","enabled":false}));
    assert_eq!(
        submit(
            &server,
            &cookie,
            &sodashitsu_domain::new_id().unwrap().to_string(),
            &body
        )
        .await
        .status(),
        401
    );
    assert_eq!(
        operation(
            &server,
            &cookie,
            "operation",
            Some(json!({"operation_id":body["operation_id"]}))
        )
        .await
        .status(),
        404
    );
    let response = submit(&server, &cookie, &connection, &body).await;
    assert_eq!(response.status(), 200);
    let saved = terminal(&server, &cookie, &body["operation_id"]).await;
    assert_eq!(saved["status"], "succeeded");
    assert_eq!(saved["effect"], "replaced");
    assert_eq!(saved["digest"], c["digest"]);
    assert_eq!(saved["changed"], true);
    assert!(saved["write_id"].is_string());
    assert_eq!(
        submit(&server, &cookie, &connection, &body).await.status(),
        409
    );
    decision(&server, &cookie, "user:native", "disabled").await;
    drop(socket);
    assert!(server.shutdown().await.unwrap().complete);
    let server = Server::start(root.config()).await.unwrap();
    ready(&server, &cookie).await;
    let restored = candidate(&server, &cookie, "user:native").await;
    assert_eq!(restored["disabled_by_user"], true);
    assert_eq!(
        operation(
            &server,
            &cookie,
            "operation",
            Some(json!({"operation_id":body["operation_id"]}))
        )
        .await
        .status(),
        404,
        "restart does not claim an expired operation was not executed"
    );
    let (socket, connection) = screen(&server, &cookie).await;
    let mut stale = intent(&restored, json!({"kind":"enabled","enabled":true}));
    stale["digest"] = json!("0".repeat(64));
    assert_eq!(
        submit(&server, &cookie, &connection, &stale).await.status(),
        200
    );
    let rejected = terminal(&server, &cookie, &stale["operation_id"]).await;
    assert_eq!(rejected["status"], "rejected");
    assert_eq!(rejected["error"], "conflict");
    assert_eq!(rejected["effect"], "none");
    assert_eq!(
        candidate(&server, &cookie, "user:native").await["disabled_by_user"],
        true
    );
    let enabled = change(
        &server,
        &cookie,
        &connection,
        &restored,
        json!({"kind":"enabled","enabled":true}),
    )
    .await;
    assert_eq!(enabled["status"], "succeeded");
    decision(&server, &cookie, "user:native", "eligible").await;
    drop(socket);
    server.shutdown().await.unwrap();
}
async fn login_token(server: &ServerHandle, token: &str) -> String {
    let response = client()
        .post(format!("{}/api/v1/login", server.url()))
        .json(&json!({"token":token}))
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), 200);
    response.headers()["set-cookie"]
        .to_str()
        .unwrap()
        .split(';')
        .next()
        .unwrap()
        .into()
}
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn closed_foreign_and_forged_screens_cannot_write_or_read_other_sessions_results() {
    let root = Temp::new();
    root.registration(json!([entry("native")]));
    let mut server = Server::start(root.config()).await.unwrap();
    let token = server.take_initial_token().unwrap();
    let a = login_token(&server, token.expose()).await;
    let b = login_token(&server, token.expose()).await;
    ready(&server, &a).await;
    let c = candidate(&server, &a, "user:native").await;
    let (mut socket, id) = screen(&server, &a).await;
    let body = intent(&c, json!({"kind":"enabled","enabled":false}));
    assert_eq!(submit(&server, &b, &id, &body).await.status(), 401);
    assert_eq!(submit(&server, &a, "screen", &body).await.status(), 400);
    assert_eq!(submit(&server, &a, &id, &body).await.status(), 200);
    terminal(&server, &a, &body["operation_id"]).await;
    decision(&server, &a, "user:native", "disabled").await;
    assert_eq!(
        operation(
            &server,
            &b,
            "operation",
            Some(json!({"operation_id":body["operation_id"]}))
        )
        .await
        .status(),
        404
    );
    socket.close(None).await.unwrap();
    tokio::time::timeout(Duration::from_secs(2), async {
        loop {
            let mut probe = intent(&c, json!({"kind":"enabled","enabled":false}));
            probe["key"] = json!("user:not-registered");
            if submit(&server, &a, &id, &probe).await.status() == 401 {
                break;
            }
            tokio::task::yield_now().await;
        }
    })
    .await
    .unwrap();
    let enable = intent(&c, json!({"kind":"enabled","enabled":true}));
    assert_eq!(submit(&server, &a, &id, &enable).await.status(), 401);
    assert_eq!(
        candidate(&server, &a, "user:native").await["disabled_by_user"],
        true
    );
    server.shutdown().await.unwrap();
}
fn project(root: &Temp, name: &str) -> PathBuf {
    let path = root.0.join(name);
    std::fs::DirBuilder::new()
        .mode(0o700)
        .create(&path)
        .unwrap();
    std::fs::create_dir(path.join(".git")).unwrap();
    std::fs::write(path.join(".git/HEAD"), "ref: refs/heads/main\n").unwrap();
    std::fs::DirBuilder::new()
        .mode(0o700)
        .create(path.join(".soda"))
        .unwrap();
    let file = path.join(".soda/extensions.json");
    std::fs::write(
        &file,
        json!({"schema_version":1,"extensions":[entry(name)]}).to_string(),
    )
    .unwrap();
    std::fs::set_permissions(file, std::fs::Permissions::from_mode(0o600)).unwrap();
    path
}
async fn add_workspace(server: &ServerHandle, cookie: &str, path: &std::path::Path) {
    let response = client()
        .post(format!("{}/api/v1/workspaces", server.url()))
        .header("cookie", cookie)
        .json(&json!({"cwd":path,"shell":"/bin/cat"}))
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), 201);
}
async fn project_candidate(server: &ServerHandle, cookie: &str, id: &str) -> Value {
    tokio::time::timeout(Duration::from_secs(6), async {
        loop {
            let view = list(server, cookie).await;
            if let Some(row) = view["extensions"]
                .as_array()
                .unwrap()
                .iter()
                .find(|r| r["id"] == id)
            {
                return candidate(server, cookie, row["key"].as_str().unwrap()).await;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .unwrap()
}
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn project_approval_deny_revoke_and_enable_never_grant_another_root() {
    let root = Temp::new();
    let a = project(&root, "a");
    let b = project(&root, "b");
    let mut server = Server::start(root.config()).await.unwrap();
    let cookie = login(&mut server).await;
    ready(&server, &cookie).await;
    add_workspace(&server, &cookie, &a).await;
    add_workspace(&server, &cookie, &b).await;
    let ca = project_candidate(&server, &cookie, "a").await;
    let cb = project_candidate(&server, &cookie, "b").await;
    assert_eq!(ca["root"], a.to_str().unwrap());
    assert_eq!(cb["root"], b.to_str().unwrap());
    assert_ne!(ca["key"], cb["key"]);
    let (socket, id) = screen(&server, &cookie).await;
    let enabled = change(
        &server,
        &cookie,
        &id,
        &ca,
        json!({"kind":"enabled","enabled":true}),
    )
    .await;
    assert_eq!(enabled["status"], "succeeded");
    decision(&server, &cookie, ca["key"].as_str().unwrap(), "pending").await;
    let approved = change(&server, &cookie, &id, &ca, json!({"kind":"approve"})).await;
    assert_eq!(approved["status"], "succeeded");
    decision(&server, &cookie, ca["key"].as_str().unwrap(), "eligible").await;
    decision(&server, &cookie, cb["key"].as_str().unwrap(), "pending").await;
    let mut mismatch = intent(&cb, json!({"kind":"approve"}));
    mismatch["digest"] = ca["digest"].clone();
    assert_eq!(submit(&server, &cookie, &id, &mismatch).await.status(), 200);
    assert_eq!(
        terminal(&server, &cookie, &mismatch["operation_id"]).await["error"],
        "conflict"
    );
    assert_eq!(
        change(&server, &cookie, &id, &cb, json!({"kind":"deny"})).await["status"],
        "succeeded"
    );
    decision(&server, &cookie, cb["key"].as_str().unwrap(), "denied").await;
    assert_eq!(
        change(&server, &cookie, &id, &ca, json!({"kind":"revoke"})).await["status"],
        "succeeded"
    );
    decision(&server, &cookie, ca["key"].as_str().unwrap(), "pending").await;
    decision(&server, &cookie, cb["key"].as_str().unwrap(), "denied").await;
    drop(socket);
    server.shutdown().await.unwrap();
    let server = Server::start(root.config()).await.unwrap();
    ready(&server, &cookie).await;
    decision(&server, &cookie, ca["key"].as_str().unwrap(), "pending").await;
    decision(&server, &cookie, cb["key"].as_str().unwrap(), "denied").await;
    server.shutdown().await.unwrap();
}

struct HeldApproval {
    release: std::sync::mpsc::Sender<()>,
    settled: sodashitsu_persist::operation::Operation<()>,
    _pool: sodashitsu_persist::operation::OperationPool,
}
impl HeldApproval {
    async fn release(self) {
        let _ = self.release.send(());
        assert!(matches!(
            self.settled.wait().await,
            sodashitsu_persist::operation::Outcome::Finished(Ok(()))
        ));
    }
}
async fn hold_approval(path: PathBuf) -> HeldApproval {
    use sodashitsu_persist::{
        file::ParentDir,
        lock::{LockLease, LockOptions},
        operation::OperationPool,
    };
    let pool = OperationPool::new();
    let (entered, ready) = tokio::sync::oneshot::channel();
    let (release, blocked) = std::sync::mpsc::channel();
    let settled = pool
        .start(Duration::from_secs(10), move |ctx| {
            let parent = ParentDir::open(ctx, &path)?;
            let _lease = LockLease::acquire(
                ctx,
                &parent,
                std::path::Path::new("extension-approvals.json"),
                LockOptions::default(),
            )?;
            let _ = entered.send(());
            let _ = blocked.recv_timeout(Duration::from_secs(6));
            Ok(())
        })
        .unwrap();
    tokio::time::timeout(Duration::from_secs(3), ready)
        .await
        .unwrap()
        .unwrap();
    HeldApproval {
        release,
        settled,
        _pool: pool,
    }
}
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_known_operation_survives_an_unread_http_reply_and_a_closed_screen_until_real_io_finishes()
 {
    use tokio::io::AsyncWriteExt;
    let root = Temp::new();
    let path = project(&root, "owned");
    let mut server = Server::start(root.config()).await.unwrap();
    let cookie = login(&mut server).await;
    ready(&server, &cookie).await;
    add_workspace(&server, &cookie, &path).await;
    let c = project_candidate(&server, &cookie, "owned").await;
    let (mut socket, connection) = screen(&server, &cookie).await;
    let held = hold_approval(root.config().state_dir).await;
    let body = intent(&c, json!({"kind":"approve"}));
    let bytes = serde_json::to_vec(&body).unwrap();
    let mut request = tokio::net::TcpStream::connect(server.address())
        .await
        .unwrap();
    let header = format!(
        "POST /api/v1/extensions/change HTTP/1.1\r\nHost: {}\r\nCookie: {}\r\nSoda-Connection-Id: {}\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n",
        server.address(),
        cookie,
        connection,
        bytes.len()
    );
    request.write_all(header.as_bytes()).await.unwrap();
    request.write_all(&bytes).await.unwrap();
    request.flush().await.unwrap();
    let current = tokio::time::timeout(Duration::from_secs(1), async {
        loop {
            let response = operation(
                &server,
                &cookie,
                "operation",
                Some(json!({"operation_id":body["operation_id"]})),
            )
            .await;
            if response.status() == 404 {
                tokio::task::yield_now().await;
                continue;
            }
            assert_eq!(response.status(), 200);
            let value: Value = response.json().await.unwrap();
            if value["write_id"].is_string() {
                return value;
            }
            assert_ne!(value["status"], "rejected");
            tokio::task::yield_now().await;
        }
    })
    .await
    .unwrap();
    assert_eq!(current["status"], "running");
    assert_eq!(current["effect"], "unknown");
    // A different intent while the first write owns IO is a normal conflict.
    for _ in 0..3 {
        let other = intent(&c, json!({"kind":"deny"}));
        let response = submit(&server, &cookie, &connection, &other).await;
        assert_eq!(response.status(), 200);
        let rejected: Value = response.json().await.unwrap();
        assert_eq!(rejected["status"], "rejected");
        assert_eq!(rejected["error"], "busy");
        assert_eq!(rejected["effect"], "none");
        assert!(rejected["write_id"].is_null());
    }
    // The caller never reads an acknowledgement, and its screen also closes.
    drop(request);
    socket.close(None).await.unwrap();
    drop(socket);
    assert!(
        !root
            .config()
            .state_dir
            .join("extension-approvals.json")
            .exists()
    );
    held.release().await;
    let saved = terminal(&server, &cookie, &body["operation_id"]).await;
    assert_eq!(saved["status"], "succeeded");
    assert_eq!(saved["operation_id"], body["operation_id"]);
    assert_eq!(saved["effect"], "replaced");
    decision(&server, &cookie, c["key"].as_str().unwrap(), "eligible").await;
    server.shutdown().await.unwrap();
}
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn invalid_approval_truth_is_a_retained_failure_and_is_never_repaired() {
    let root = Temp::new();
    let path = project(&root, "corrupt");
    let mut server = Server::start(root.config()).await.unwrap();
    let cookie = login(&mut server).await;
    ready(&server, &cookie).await;
    add_workspace(&server, &cookie, &path).await;
    let c = project_candidate(&server, &cookie, "corrupt").await;
    let file = root.config().state_dir.join("extension-approvals.json");
    std::fs::write(&file, b"invalid current approvals").unwrap();
    std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o600)).unwrap();
    let (socket, connection) = screen(&server, &cookie).await;
    let failed = change(&server, &cookie, &connection, &c, json!({"kind":"approve"})).await;
    assert_eq!(failed["status"], "failed");
    assert_eq!(failed["error"], "approval_invalid");
    assert_eq!(failed["effect"], "none");
    assert_eq!(std::fs::read(&file).unwrap(), b"invalid current approvals");
    let again = result(&server, &cookie, &failed["operation_id"]).await;
    assert_eq!(again, failed);
    drop(socket);
    server.shutdown().await.unwrap();
}
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn administrative_change_rejects_invalid_shape_origin_and_missing_live_capability_before_admission()
 {
    let root = Temp::new();
    root.registration(json!([entry("strict")]));
    let mut server = Server::start(root.config()).await.unwrap();
    let cookie = login(&mut server).await;
    ready(&server, &cookie).await;
    let c = candidate(&server, &cookie, "user:strict").await;
    let (socket, connection) = screen(&server, &cookie).await;
    let original = intent(&c, json!({"kind":"enabled","enabled":false}));
    let response = operation(&server, &cookie, "change", Some(original.clone())).await;
    assert_eq!(response.status(), 400);
    for invalid in [
        "",
        "not-a-uuid",
        "00000000-0000-0000-0000-000000000000",
        "AAAAAAAA-AAAA-4AAA-8AAA-AAAAAAAAAAAA",
    ] {
        let mut body = original.clone();
        body["operation_id"] = json!(invalid);
        assert_eq!(
            submit(&server, &cookie, &connection, &body).await.status(),
            400
        );
    }
    let mut duplicate = serde_json::to_string(&original).unwrap();
    duplicate.pop();
    duplicate.push_str(&format!(
        ",\"operation_id\":\"{}\"}}",
        original["operation_id"].as_str().unwrap()
    ));
    let response = client()
        .post(format!("{}/api/v1/extensions/change", server.url()))
        .header("cookie", &cookie)
        .header("soda-connection-id", &connection)
        .header("content-type", "application/json")
        .body(duplicate)
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), 400);
    for (field, value) in [
        ("digest", json!("F".repeat(64))),
        ("key", json!("user:strict\n")),
        ("extra", json!(true)),
        ("change", json!({"kind":"approve","enabled":true})),
        ("change", json!({"kind":"unknown"})),
    ] {
        let mut body = original.clone();
        body[field] = value;
        assert_eq!(
            submit(&server, &cookie, &connection, &body).await.status(),
            400
        );
    }
    for (name, value) in [
        ("origin", "https://outside.invalid"),
        ("host", "outside.invalid"),
    ] {
        let response = client()
            .post(format!("{}/api/v1/extensions/change", server.url()))
            .header("cookie", &cookie)
            .header("soda-connection-id", &connection)
            .header(name, value)
            .json(&original)
            .send()
            .await
            .unwrap();
        assert_eq!(response.status(), 403);
    }
    let response = client()
        .post(format!("{}/api/v1/extensions/change", server.url()))
        .header("cookie", &cookie)
        .header("soda-connection-id", &connection)
        .header("content-type", "application/json")
        .body(" ".repeat(8193))
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), 413);
    let response = client()
        .post(format!("{}/api/v1/extensions/change", server.url()))
        .header("soda-connection-id", &connection)
        .json(&original)
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), 401);
    assert_eq!(
        operation(
            &server,
            &cookie,
            "operation",
            Some(json!({"operation_id":original["operation_id"]}))
        )
        .await
        .status(),
        404
    );
    assert_eq!(
        candidate(&server, &cookie, "user:strict").await["disabled_by_user"],
        false
    );
    drop(socket);
    server.shutdown().await.unwrap();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn shutdown_reports_a_pending_write_without_releasing_its_lease_early_or_replaying_it() {
    let root = Temp::new();
    let path = project(&root, "stopping");
    let mut server = Server::start(root.config()).await.unwrap();
    let cookie = login(&mut server).await;
    ready(&server, &cookie).await;
    add_workspace(&server, &cookie, &path).await;
    let c = project_candidate(&server, &cookie, "stopping").await;
    let (socket, connection) = screen(&server, &cookie).await;
    let held = hold_approval(root.config().state_dir).await;
    let accepted = change_started(&server, &cookie, &connection, &c).await;
    assert_eq!(accepted["status"], "running");
    assert_eq!(accepted["effect"], "unknown");
    drop(socket);
    assert_eq!(
        server.shutdown().await,
        Err(sodashitsu_server::runtime::Error::ShutdownIncomplete)
    );
    // The native core cancels its lock wait and settles before the lease can be reused.
    let server = Server::start(root.config()).await.unwrap();
    ready(&server, &cookie).await;
    decision(&server, &cookie, c["key"].as_str().unwrap(), "pending").await;
    assert!(
        !root
            .config()
            .state_dir
            .join("extension-approvals.json")
            .exists()
    );
    assert_eq!(
        operation(
            &server,
            &cookie,
            "operation",
            Some(json!({"operation_id":accepted["operation_id"]}))
        )
        .await
        .status(),
        404
    );
    held.release().await;
    server.shutdown().await.unwrap();
}
async fn change_started(server: &ServerHandle, cookie: &str, connection: &str, c: &Value) -> Value {
    tokio::time::timeout(Duration::from_secs(2), async {
        loop {
            let body = intent(c, json!({"kind":"approve"}));
            let response = submit(server, cookie, connection, &body).await;
            assert_eq!(response.status(), 200);
            let value = result(server, cookie, &body["operation_id"]).await;
            if value["status"] == "rejected" && value["error"] == "busy" {
                tokio::task::yield_now().await;
                continue;
            }
            return value;
        }
    })
    .await
    .unwrap()
}
