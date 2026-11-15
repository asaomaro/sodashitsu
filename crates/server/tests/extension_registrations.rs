#![cfg(all(
    feature = "runtime",
    feature = "test-support",
    target_os = "linux",
    target_env = "gnu"
))]
mod extension_common;
use extension_common::*;
use serde_json::{Value, json};
use sodashitsu_server::runtime::{Server, ServerHandle};
use std::{os::unix::fs::PermissionsExt, time::Duration};
fn entry(id: &str) -> Value {
    json!({"id":id,"enabled":false,"execution":{"kind":"native","program":"/fixture"}})
}
async fn call(
    server: &ServerHandle,
    cookie: &str,
    connection: Option<&str>,
    action: &str,
    body: Value,
) -> reqwest::Response {
    let mut request = client()
        .post(format!(
            "{}/api/v1/extension-registrations/{action}",
            server.url()
        ))
        .header("cookie", cookie)
        .json(&body);
    if let Some(connection) = connection {
        request = request.header("soda-connection-id", connection);
    }
    request.send().await.unwrap()
}
async fn read(server: &ServerHandle, cookie: &str, target: Value) -> Value {
    tokio::time::timeout(Duration::from_secs(6), async {
        loop {
            let response = call(server, cookie, None, "read", json!({"target":target})).await;
            if matches!(response.status().as_u16(), 429 | 503) {
                tokio::time::sleep(Duration::from_millis(10)).await;
                continue;
            }
            assert_eq!(response.status(), 200);
            assert_eq!(response.headers()["cache-control"], "no-store");
            return response.json().await.unwrap();
        }
    })
    .await
    .unwrap()
}
fn intent(target: &Value, version: &Value, edit: Value) -> Value {
    json!({"operation_id":sodashitsu_domain::new_id().unwrap(),"target":target,"version":version,"edit":edit})
}
async fn terminal(server: &ServerHandle, cookie: &str, id: &Value) -> Value {
    tokio::time::timeout(Duration::from_secs(6), async {
        loop {
            let response = call(
                server,
                cookie,
                None,
                "operation",
                json!({"operation_id":id}),
            )
            .await;
            assert_eq!(response.status(), 200);
            let value: Value = response.json().await.unwrap();
            if !matches!(
                value["status"].as_str(),
                Some("queued" | "running" | "uncertain")
            ) {
                break value;
            }
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    })
    .await
    .unwrap()
}
async fn save(
    server: &ServerHandle,
    cookie: &str,
    connection: &str,
    target: &Value,
    version: &Value,
    edit: Value,
) -> Value {
    tokio::time::timeout(Duration::from_secs(6), async {
        loop {
            let body = intent(target, version, edit.clone());
            let response = call(server, cookie, Some(connection), "edit", body.clone()).await;
            if response.status() == 429 {
                tokio::time::sleep(Duration::from_millis(10)).await;
                continue;
            }
            assert_eq!(response.status(), 200);
            let value = terminal(server, cookie, &body["operation_id"]).await;
            // Only a known pre-write Busy rejection becomes a fresh test intent.
            // Never replay an accepted timeout, unknown record or uncertain result.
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
async fn authenticated_current_read_edit_conflicts_and_restart_preserve_other_entries() {
    let root = Temp::new();
    let mut server = Server::start(root.config()).await.unwrap();
    let cookie = login(&mut server).await;
    ready(&server, &cookie).await;
    let target = json!({"scope":"user"});
    let first = read(&server, &cookie, target.clone()).await;
    assert_eq!(first.as_object().unwrap().len(), 8);
    assert_eq!(first["root"], Value::Null);
    assert_eq!(first["status"], "ready");
    assert_eq!(first["exists"], false);
    assert_eq!(
        first["document"],
        json!({"schema_version":1,"extensions":[]})
    );
    assert_eq!(first["version"].as_str().unwrap().len(), 64);
    assert!(!root.config().state_dir.join("extensions.json").exists());
    let (socket, connection) = screen(&server, &cookie).await;
    let saved = save(
        &server,
        &cookie,
        &connection,
        &target,
        &first["version"],
        json!({"kind":"add","id":"first","entry":entry("first")}),
    )
    .await;
    assert_eq!(saved["status"], "succeeded");
    assert_eq!(saved["effect"], "replaced");
    assert_eq!(saved["change"]["may_stop_run"], false);
    assert_eq!(saved.as_object().unwrap().len(), 10);
    assert_eq!(
        operation(
            &server,
            &cookie,
            "operation",
            Some(json!({"operation_id":saved["operation_id"]}))
        )
        .await
        .status(),
        404
    );
    let current = read(&server, &cookie, target.clone()).await;
    let stale = save(
        &server,
        &cookie,
        &connection,
        &target,
        &first["version"],
        json!({"kind":"add","id":"other","entry":entry("other")}),
    )
    .await;
    assert_eq!(stale["status"], "failed");
    assert_eq!(stale["error"], "configuration_changed");
    assert_eq!(stale["effect"], "none");
    assert_eq!(
        read(&server, &cookie, target.clone()).await["version"],
        current["version"]
    );
    save(
        &server,
        &cookie,
        &connection,
        &target,
        &current["version"],
        json!({"kind":"add","id":"second","entry":entry("second")}),
    )
    .await;
    let current = read(&server, &cookie, target.clone()).await;
    let mut replacement = current["document"]["extensions"][0].clone();
    replacement["description"] = json!("操舵室😀");
    assert_eq!(
        save(
            &server,
            &cookie,
            &connection,
            &target,
            &current["version"],
            json!({"kind":"replace","id":"first","entry":replacement})
        )
        .await["status"],
        "succeeded"
    );
    let current = read(&server, &cookie, target.clone()).await;
    assert_eq!(
        current["document"]["extensions"][0]["description"],
        "操舵室😀"
    );
    assert_eq!(current["document"]["extensions"][1]["id"], "second");
    let unchanged = save(
        &server,
        &cookie,
        &connection,
        &target,
        &current["version"],
        json!({"kind":"replace","id":"first","entry":current["document"]["extensions"][0]}),
    )
    .await;
    assert_eq!(unchanged["changed"], false);
    assert_eq!(unchanged["effect"], "none");
    assert_eq!(
        save(
            &server,
            &cookie,
            &connection,
            &target,
            &current["version"],
            json!({"kind":"remove","id":"first"})
        )
        .await["status"],
        "succeeded"
    );
    let expected = read(&server, &cookie, target.clone()).await;
    assert_eq!(
        expected["document"]["extensions"].as_array().unwrap().len(),
        1
    );
    assert_eq!(expected["document"]["extensions"][0]["id"], "second");
    drop(socket);
    assert!(server.shutdown().await.unwrap().complete);
    let server = Server::start(root.config()).await.unwrap();
    ready(&server, &cookie).await;
    assert_eq!(
        read(&server, &cookie, target).await["document"],
        expected["document"]
    );
    assert_eq!(
        call(
            &server,
            &cookie,
            None,
            "operation",
            json!({"operation_id":saved["operation_id"]})
        )
        .await
        .status(),
        404,
        "missing after restart is not evidence the write was never executed"
    );
    assert!(server.shutdown().await.unwrap().complete);
}
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn raw_current_json_and_target_shapes_are_rejected_without_saving() {
    let root = Temp::new();
    let mut server = Server::start(root.config()).await.unwrap();
    let cookie = login(&mut server).await;
    ready(&server, &cookie).await;
    let (socket, connection) = screen(&server, &cookie).await;
    let current = read(&server, &cookie, json!({"scope":"user"})).await;
    for target in [
        json!({"scope":"user","path":"/escape"}),
        json!({"scope":"user","root":"/escape"}),
        json!({"scope":"project","workspace_id":uuid::Uuid::nil()}),
        json!({"scope":"project","root":"/escape"}),
        json!({"scope":"legacy"}),
        json!({"scope":"project","workspace_id":"00000000000040008000000000000001"}),
        json!({"scope":"project","workspace_id":"urn:uuid:00000000-0000-4000-8000-000000000001"}),
        json!({"scope":"project","workspace_id":"00000000-0000-4000-8000-0000000000AA"}),
    ] {
        assert_eq!(
            call(&server, &cookie, None, "read", json!({"target":target}))
                .await
                .status(),
            400
        );
    }
    assert_eq!(call(&server,&cookie,None,"read",json!({"target":{"scope":"project","workspace_id":sodashitsu_domain::new_id().unwrap()}})).await.status(),404);
    let base = intent(
        &json!({"scope":"user"}),
        &current["version"],
        json!({"kind":"add","id":"first","entry":entry("first")}),
    );
    let mut shapes = Vec::new();
    for field in ["operation_id", "target", "version", "edit"] {
        let mut v = base.clone();
        v.as_object_mut().unwrap().remove(field);
        shapes.push(v);
    }
    let mut v = base.clone();
    v["path"] = json!("/escape");
    shapes.push(v);
    let mut v = base.clone();
    v["version"] = json!("A".repeat(64));
    shapes.push(v);
    let mut v = base.clone();
    v["edit"]["id"] = json!("mismatch");
    shapes.push(v);
    let mut v = base.clone();
    v["edit"]["entry"]["command"] = json!("node old.js");
    shapes.push(v);
    let mut v = base.clone();
    v["edit"] = json!({"kind":"remove","id":"BAD"});
    shapes.push(v);
    let mut v = base.clone();
    v["edit"] = json!({"kind":"remove","id":"first","entry":entry("first")});
    shapes.push(v);
    for body in shapes {
        assert_eq!(
            call(&server, &cookie, Some(&connection), "edit", body.clone())
                .await
                .status(),
            400,
            "{body}"
        );
        assert_eq!(
            call(
                &server,
                &cookie,
                None,
                "operation",
                json!({"operation_id":base["operation_id"]})
            )
            .await
            .status(),
            404
        );
    }
    let raw = base.to_string();
    let nested = raw.replace(
        "\"program\":\"/fixture\"",
        "\"program\":\"/fixture\",\"program\":\"/changed\"",
    );
    assert_ne!(nested, raw);
    for body in [
        nested,
        raw.replace("\"first\"", "\"\\ud800\""),
        raw.replace("\"enabled\":false", "\"enabled\":NaN"),
    ] {
        let response = client()
            .post(format!(
                "{}/api/v1/extension-registrations/edit",
                server.url()
            ))
            .header("cookie", &cookie)
            .header("soda-connection-id", &connection)
            .header("content-type", "application/json")
            .body(body)
            .send()
            .await
            .unwrap();
        assert_eq!(response.status(), 400);
    }
    let mut deep = base.clone();
    let mut nested = Value::Null;
    for _ in 0..12 {
        nested = json!([nested]);
    }
    deep["edit"]["entry"]["extra"] = nested;
    assert_eq!(
        call(&server, &cookie, Some(&connection), "edit", deep)
            .await
            .status(),
        413
    );
    let mut many = base.clone();
    many["edit"]["entry"]["extra"] = json!(vec![0; 4097]);
    assert_eq!(
        call(&server, &cookie, Some(&connection), "edit", many)
            .await
            .status(),
        413
    );
    assert!(!root.config().state_dir.join("extensions.json").exists());
    drop(socket);
    server.shutdown().await.unwrap();
}
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn only_explicit_edit_accepts_large_input_and_read_response_has_its_own_budget() {
    let root = Temp::new();
    let mut server = Server::start(root.config()).await.unwrap();
    let cookie = login(&mut server).await;
    ready(&server, &cookie).await;
    let (socket, connection) = screen(&server, &cookie).await;
    let target = json!({"scope":"user"});
    let current = read(&server, &cookie, target.clone()).await;
    let mut large = entry("large");
    large["execution"]["args"] = json!(vec!["x".repeat(400); 25]);
    let body = intent(
        &target,
        &current["version"],
        json!({"kind":"add","id":"large","entry":large}),
    );
    assert!(body.to_string().len() > 8192);
    let result = save(
        &server,
        &cookie,
        &connection,
        &target,
        &current["version"],
        body["edit"].clone(),
    )
    .await;
    assert_eq!(result["status"], "succeeded");
    for action in ["read", "operation"] {
        let response = client()
            .post(format!(
                "{}/api/v1/extension-registrations/{action}",
                server.url()
            ))
            .header("cookie", &cookie)
            .header("content-type", "application/json")
            .body(" ".repeat(8193))
            .send()
            .await
            .unwrap();
        assert_eq!(response.status(), 413);
    }
    assert_eq!(
        client()
            .post(format!("{}/api/v1/extensions/change", server.url()))
            .header("cookie", &cookie)
            .header("content-type", "application/json")
            .body(" ".repeat(8193))
            .send()
            .await
            .unwrap()
            .status(),
        413
    );
    assert_eq!(
        client()
            .post(format!(
                "{}/api/v1/extension-registrations/edit",
                server.url()
            ))
            .header("cookie", &cookie)
            .header("soda-connection-id", &connection)
            .header("content-type", "application/json")
            .body(" ".repeat(128 * 1024 + 1))
            .send()
            .await
            .unwrap()
            .status(),
        413
    );
    // Populate a valid current document at exactly 64 KiB canonical size. The
    // response envelope must fit the separate 128 KiB read budget.
    let mut entries = vec![entry("a"), entry("b"), entry("c")];
    for item in &mut entries {
        item["execution"]["args"] =
            json!(["x".repeat(7000), "x".repeat(7000), "x".repeat(7000), ""]);
    }
    let mut document = json!({"schema_version":1,"extensions":entries});
    use sodashitsu_extension_host::registration::{Document, Scope};
    let size = Document::parse(document.to_string().as_bytes(), Scope::User)
        .unwrap()
        .to_json()
        .unwrap()
        .len();
    assert!(size < 65536);
    document["extensions"][0]["execution"]["args"][3] = json!("x".repeat(65536 - size));
    let canonical = Document::parse(document.to_string().as_bytes(), Scope::User)
        .unwrap()
        .to_json()
        .unwrap();
    assert_eq!(canonical.len(), 65536);
    let file = root.config().state_dir.join("extensions.json");
    std::fs::write(&file, canonical).unwrap();
    std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o600)).unwrap();
    let response = call(&server, &cookie, None, "read", json!({"target":target})).await;
    assert_eq!(response.status(), 200);
    let bytes = response.bytes().await.unwrap();
    assert!(bytes.len() > 65536 && bytes.len() <= 128 * 1024);
    assert_eq!(
        serde_json::from_slice::<Value>(&bytes).unwrap()["document"]["extensions"]
            .as_array()
            .unwrap()
            .len(),
        3
    );
    drop(socket);
    server.shutdown().await.unwrap();
}

async fn login_again(server: &ServerHandle, token: &str) -> String {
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
        .to_owned()
}
async fn header_only_status(server: &ServerHandle, headers: &str) -> u16 {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let url = server.url();
    let authority = url.strip_prefix("http://").unwrap();
    let mut socket = tokio::net::TcpStream::connect(authority).await.unwrap();
    socket.write_all(format!("POST /api/v1/extension-registrations/edit HTTP/1.1\r\nHost: {authority}\r\nContent-Type: application/json\r\nContent-Length: 131072\r\nConnection: close\r\n{headers}\r\n").as_bytes()).await.unwrap();
    let bytes = tokio::time::timeout(Duration::from_secs(2), async {
        let mut bytes = Vec::new();
        let mut chunk = [0; 512];
        loop {
            let n = socket.read(&mut chunk).await.unwrap();
            assert!(n > 0);
            bytes.extend_from_slice(&chunk[..n]);
            if bytes.windows(2).any(|p| p == b"\r\n") {
                break bytes;
            }
            assert!(bytes.len() < 4096);
        }
    })
    .await
    .expect("rejection must precede reading the missing body (5s deadline)");
    std::str::from_utf8(&bytes)
        .unwrap()
        .lines()
        .next()
        .unwrap()
        .split_whitespace()
        .nth(1)
        .unwrap()
        .parse()
        .unwrap()
}
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn large_body_authentication_and_live_same_session_grant_are_checked_before_collection() {
    let root = Temp::new();
    let mut server = Server::start(root.config()).await.unwrap();
    let token = server.take_initial_token().unwrap();
    let a = login_again(&server, token.expose()).await;
    let b = login_again(&server, token.expose()).await;
    ready(&server, &a).await;
    let (mut socket_a, connection_a) = screen(&server, &a).await;
    let (socket_b, connection_b) = screen(&server, &b).await;
    assert_eq!(header_only_status(&server, "").await, 401);
    assert_eq!(
        header_only_status(&server, &format!("Cookie: {a}\r\n")).await,
        400
    );
    assert_eq!(
        header_only_status(
            &server,
            &format!(
                "Cookie: {a}\r\nSoda-Connection-Id: {}\r\n",
                sodashitsu_domain::new_id().unwrap()
            )
        )
        .await,
        401
    );
    assert_eq!(
        header_only_status(
            &server,
            &format!("Cookie: {a}\r\nSoda-Connection-Id: {connection_b}\r\n")
        )
        .await,
        401
    );
    assert_eq!(
        header_only_status(
            &server,
            &format!("Cookie: {a}\r\nSoda-Connection-Id: nope\r\n")
        )
        .await,
        400
    );
    assert_eq!(header_only_status(&server,&format!("Cookie: {a}\r\nSoda-Connection-Id: {connection_a}\r\nSoda-Connection-Id: {connection_a}\r\n")).await,400);
    for (header, value) in [("origin", "https://bad.invalid"), ("host", "bad.invalid")] {
        assert_eq!(
            client()
                .post(format!(
                    "{}/api/v1/extension-registrations/edit",
                    server.url()
                ))
                .header("cookie", &a)
                .header("soda-connection-id", &connection_a)
                .header(header, value)
                .json(&json!({}))
                .send()
                .await
                .unwrap()
                .status(),
            403
        );
    }
    assert_eq!(
        client()
            .post(format!(
                "{}/api/v1/extension-registrations/edit?target=user",
                server.url()
            ))
            .header("cookie", &a)
            .header("soda-connection-id", &connection_a)
            .json(&json!({}))
            .send()
            .await
            .unwrap()
            .status(),
        403
    );
    let current = read(&server, &a, json!({"scope":"user"})).await;
    let result = save(
        &server,
        &a,
        &connection_a,
        &json!({"scope":"user"}),
        &current["version"],
        json!({"kind":"add","id":"owned","entry":entry("owned")}),
    )
    .await;
    assert_eq!(result["status"], "succeeded");
    assert_eq!(
        call(
            &server,
            &b,
            None,
            "operation",
            json!({"operation_id":result["operation_id"]})
        )
        .await
        .status(),
        404
    );
    socket_a.close(None).await.unwrap();
    tokio::time::timeout(Duration::from_secs(3), async {
        loop {
            let response = call(&server, &a, Some(&connection_a), "edit", json!({})).await;
            if response.status() == 401 {
                break;
            }
            assert_eq!(response.status(), 400);
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    })
    .await
    .unwrap();
    assert_eq!(
        header_only_status(
            &server,
            &format!("Cookie: {a}\r\nSoda-Connection-Id: {connection_a}\r\n")
        )
        .await,
        401
    );
    let preserved = std::fs::read(root.config().state_dir.join("extensions.json")).unwrap();
    assert_eq!(
        read(&server, &a, json!({"scope":"user"})).await["document"]["extensions"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
    assert_eq!(
        std::fs::read(root.config().state_dir.join("extensions.json")).unwrap(),
        preserved
    );
    drop(socket_a);
    drop(socket_b);
    server.shutdown().await.unwrap();
}
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn current_file_diagnostics_never_infer_a_repair_or_overwrite_invalid_sources() {
    let root = Temp::new();
    let mut server = Server::start(root.config()).await.unwrap();
    let cookie = login(&mut server).await;
    ready(&server, &cookie).await;
    let (socket, connection) = screen(&server, &cookie).await;
    let target = json!({"scope":"user"});
    let initial = read(&server, &cookie, target.clone()).await;
    let file = root.config().state_dir.join("extensions.json");
    for (bytes, status, problem) in [
        (
            br#"{"schema_version":99,"extensions":[]}"#.as_slice(),
            "invalid",
            "configuration_invalid",
        ),
        (b"not JSON".as_slice(), "invalid", "configuration_invalid"),
    ] {
        std::fs::write(&file, bytes).unwrap();
        std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o600)).unwrap();
        let value = read(&server, &cookie, target.clone()).await;
        assert_eq!(value["status"], status);
        assert_eq!(value["problem"], problem);
        for field in ["exists", "version", "document"] {
            assert!(value[field].is_null());
        }
        let result = save(
            &server,
            &cookie,
            &connection,
            &target,
            &initial["version"],
            json!({"kind":"add","id":"repair","entry":entry("repair")}),
        )
        .await;
        assert_eq!(result["status"], "failed");
        assert_eq!(result["error"], problem);
        assert_eq!(result["effect"], "none");
        assert_eq!(std::fs::read(&file).unwrap(), bytes);
    }
    std::fs::write(&file, br#"{"schema_version":1,"extensions":[]}"#).unwrap();
    std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o620)).unwrap();
    assert_eq!(
        read(&server, &cookie, target.clone()).await["status"],
        "unsafe"
    );
    std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o600)).unwrap();
    std::fs::remove_file(&file).unwrap();
    let outside = root.0.join("unmodified.json");
    let bytes = br#"{"schema_version":1,"extensions":[]}"#;
    std::fs::write(&outside, bytes).unwrap();
    std::os::unix::fs::symlink(&outside, &file).unwrap();
    assert_eq!(
        read(&server, &cookie, target.clone()).await["status"],
        "unsafe"
    );
    let result = save(
        &server,
        &cookie,
        &connection,
        &target,
        &initial["version"],
        json!({"kind":"add","id":"repair","entry":entry("repair")}),
    )
    .await;
    assert_eq!(result["error"], "configuration_unsafe");
    assert!(
        std::fs::symlink_metadata(&file)
            .unwrap()
            .file_type()
            .is_symlink()
    );
    assert_eq!(std::fs::read(&outside).unwrap(), bytes);
    drop(socket);
    server.shutdown().await.unwrap();
}

fn rust_peer(id: &str) -> Value {
    let path = std::path::PathBuf::from(
        std::env::var_os("SODA_TEST_EXTENSION_BIN")
            .expect("run scripts/smoke --extensions to build the real Rust fixture"),
    );
    assert!(path.is_absolute() && path.is_file());
    json!({"id":id,"execution":{"kind":"native","program":path,"args":["server"]}})
}
fn node_peer(id: &str) -> Value {
    let node = std::env::var_os("SODA_TEST_NODE")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| {
            std::env::split_paths(&std::env::var_os("PATH").unwrap())
                .map(|p| p.join("node"))
                .find(|p| p.is_absolute() && p.is_file())
                .expect("Node is required for this explicit extension test")
        });
    let script = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures/process/server-extension.mjs")
        .canonicalize()
        .unwrap();
    json!({"id":id,"execution":{"kind":"javascript","script":script,"node":node}})
}
async fn verified(server: &ServerHandle, cookie: &str, key: &str) -> String {
    tokio::time::timeout(Duration::from_secs(6), async {
        loop {
            let response = operation(server, cookie, "log", Some(json!({"key":key}))).await;
            if response.status() == 404 {
                tokio::time::sleep(Duration::from_millis(10)).await;
                continue;
            }
            assert_eq!(response.status(), 200);
            let log: Value = response.json().await.unwrap();
            let verified = log["lines"]
                .as_array()
                .unwrap()
                .iter()
                .filter_map(|line| serde_json::from_str::<Value>(line.as_str().unwrap()).ok())
                .any(|event| event["event"] == "verified");
            if verified {
                let view = list(server, cookie).await;
                if let Some(run) = view["extensions"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .find(|v| v["key"] == key)
                    .and_then(|v| v["run_id"].as_str())
                {
                    return run.to_owned();
                }
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .unwrap()
}
async fn catalog_entry(server: &ServerHandle, cookie: &str, id: &str, root: Option<&str>) -> Value {
    tokio::time::timeout(Duration::from_secs(6), async {
        loop {
            let view = list(server, cookie).await;
            for row in view["extensions"].as_array().unwrap() {
                if row["id"] == id {
                    let response =
                        operation(server, cookie, "candidate", Some(json!({"key":row["key"]})))
                            .await;
                    if response.status() != 200 {
                        continue;
                    }
                    let candidate: Value = response.json().await.unwrap();
                    if candidate["root"].as_str() == root {
                        return row.clone();
                    }
                }
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .unwrap()
}
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn real_rust_and_node_registrations_can_be_saved_replaced_restarted_and_removed() {
    let root = Temp::new();
    let mut server = Server::start(root.config()).await.unwrap();
    let cookie = login(&mut server).await;
    ready(&server, &cookie).await;
    let (socket, connection) = screen(&server, &cookie).await;
    let target = json!({"scope":"user"});
    for value in [rust_peer("rust"), node_peer("node")] {
        let current = read(&server, &cookie, target.clone()).await;
        assert_eq!(
            save(
                &server,
                &cookie,
                &connection,
                &target,
                &current["version"],
                json!({"kind":"add","id":value["id"],"entry":value})
            )
            .await["status"],
            "succeeded"
        );
    }
    let rust_run = verified(&server, &cookie, "user:rust").await;
    let node_run = verified(&server, &cookie, "user:node").await;
    let current = read(&server, &cookie, target.clone()).await;
    let mut rust = current["document"]["extensions"][0].clone();
    rust["description"] = json!("new native entry");
    assert_eq!(
        save(
            &server,
            &cookie,
            &connection,
            &target,
            &current["version"],
            json!({"kind":"replace","id":"rust","entry":rust})
        )
        .await["status"],
        "succeeded"
    );
    tokio::time::timeout(Duration::from_secs(6), async {
        loop {
            let next = verified(&server, &cookie, "user:rust").await;
            if next != rust_run {
                break;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .unwrap();
    assert_eq!(verified(&server, &cookie, "user:node").await, node_run);
    drop(socket);
    server.shutdown().await.unwrap();
    let server = Server::start(root.config()).await.unwrap();
    ready(&server, &cookie).await;
    assert_ne!(verified(&server, &cookie, "user:node").await, node_run);
    verified(&server, &cookie, "user:rust").await;
    let (socket, connection) = screen(&server, &cookie).await;
    let current = read(&server, &cookie, target.clone()).await;
    let node_run = verified(&server, &cookie, "user:node").await;
    assert_eq!(
        save(
            &server,
            &cookie,
            &connection,
            &target,
            &current["version"],
            json!({"kind":"remove","id":"rust"})
        )
        .await["status"],
        "succeeded"
    );
    tokio::time::timeout(Duration::from_secs(6), async {
        while list(&server, &cookie).await["extensions"]
            .as_array()
            .unwrap()
            .iter()
            .any(|v| v["id"] == "rust")
        {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .unwrap();
    assert_eq!(verified(&server, &cookie, "user:node").await, node_run);
    drop(socket);
    server.shutdown().await.unwrap();
}
async fn approve(
    server: &ServerHandle,
    cookie: &str,
    connection: &str,
    key: &Value,
    digest: &Value,
) -> Value {
    tokio::time::timeout(Duration::from_secs(6), async {
        loop {
            let body = json!({"operation_id":sodashitsu_domain::new_id().unwrap(),"key":key,"digest":digest,"change":{"kind":"approve"}});
            let response = client()
                .post(format!("{}/api/v1/extensions/change", server.url()))
                .header("cookie", cookie)
                .header("soda-connection-id", connection)
                .json(&body)
                .send().await.unwrap();
            assert_eq!(response.status(), 200);
            loop {
                let response = operation(server, cookie, "operation", Some(json!({"operation_id":body["operation_id"]}))).await;
                assert_eq!(response.status(), 200);
                let value: Value = response.json().await.unwrap();
                if matches!(value["status"].as_str(), Some("queued" | "running" | "uncertain")) {
                    tokio::time::sleep(Duration::from_millis(5)).await;
                    continue;
                }
                if value["status"] == "rejected" && value["error"] == "busy" {
                    break;
                }
                return value;
            }
        }
    }).await.unwrap()
}
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn known_project_targets_need_approval_after_content_changes_and_keep_other_roots_running() {
    let root = Temp::new();
    let mut server = Server::start(root.config()).await.unwrap();
    let cookie = login(&mut server).await;
    ready(&server, &cookie).await;
    let (socket, connection) = screen(&server, &cookie).await;
    let mut targets = Vec::new();
    let mut roots = Vec::new();
    for name in ["a", "b"] {
        let path = root.0.join(name);
        std::fs::create_dir(&path).unwrap();
        std::fs::create_dir(path.join(".git")).unwrap();
        std::fs::write(path.join(".git/HEAD"), b"ref: refs/heads/main\n").unwrap();
        let response = client()
            .post(format!("{}/api/v1/workspaces", server.url()))
            .header("cookie", &cookie)
            .json(&json!({"cwd":path,"shell":"/bin/sh"}))
            .send()
            .await
            .unwrap();
        assert_eq!(response.status(), 201);
        let workspace: Value = response.json().await.unwrap();
        let id = workspace["workspace_id"].clone();
        assert!(id.is_string(), "{workspace}");
        targets.push(json!({"scope":"project","workspace_id":id}));
        roots.push(path);
    }
    for (target, path) in targets.iter().zip(&roots) {
        let current = read(&server, &cookie, target.clone()).await;
        assert_eq!(current["exists"], false);
        assert_eq!(current["root"], path.to_str().unwrap());
        assert!(!path.join(".soda").exists());
        assert_eq!(
            save(
                &server,
                &cookie,
                &connection,
                target,
                &current["version"],
                json!({"kind":"add","id":"project","entry":rust_peer("project")})
            )
            .await["status"],
            "succeeded"
        );
        let pending = catalog_entry(&server, &cookie, "project", path.to_str()).await;
        assert_eq!(pending["decision"], "pending");
        assert!(pending["run_id"].is_null());
        assert_eq!(
            approve(
                &server,
                &cookie,
                &connection,
                &pending["key"],
                &pending["digest"]
            )
            .await["status"],
            "succeeded"
        );
        verified(&server, &cookie, pending["key"].as_str().unwrap()).await;
    }
    let a = catalog_entry(&server, &cookie, "project", roots[0].to_str()).await;
    let b = catalog_entry(&server, &cookie, "project", roots[1].to_str()).await;
    let b_run = verified(&server, &cookie, b["key"].as_str().unwrap()).await;
    let b_bytes = std::fs::read(roots[1].join(".soda/extensions.json")).unwrap();
    let approvals =
        std::fs::read(root.config().state_dir.join("extension-approvals.json")).unwrap();
    let current = read(&server, &cookie, targets[0].clone()).await;
    let mut replacement = current["document"]["extensions"][0].clone();
    replacement["description"] = json!("new project digest");
    assert_eq!(
        save(
            &server,
            &cookie,
            &connection,
            &targets[0],
            &current["version"],
            json!({"kind":"replace","id":"project","entry":replacement})
        )
        .await["status"],
        "succeeded"
    );
    tokio::time::timeout(Duration::from_secs(6), async {
        loop {
            let value = catalog_entry(&server, &cookie, "project", roots[0].to_str()).await;
            if value["decision"] == "pending" && value["run_id"].is_null() {
                break;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .unwrap();
    assert_eq!(
        verified(&server, &cookie, b["key"].as_str().unwrap()).await,
        b_run
    );
    let current = read(&server, &cookie, targets[0].clone()).await;
    assert_eq!(
        save(
            &server,
            &cookie,
            &connection,
            &targets[0],
            &current["version"],
            json!({"kind":"remove","id":"project"})
        )
        .await["status"],
        "succeeded"
    );
    tokio::time::timeout(Duration::from_secs(6), async {
        while list(&server, &cookie).await["extensions"]
            .as_array()
            .unwrap()
            .iter()
            .any(|v| v["key"] == a["key"])
        {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .unwrap();
    assert_eq!(
        verified(&server, &cookie, b["key"].as_str().unwrap()).await,
        b_run
    );
    assert_eq!(
        std::fs::read(roots[1].join(".soda/extensions.json")).unwrap(),
        b_bytes
    );
    assert_eq!(
        std::fs::read(root.config().state_dir.join("extension-approvals.json")).unwrap(),
        approvals
    );
    drop(socket);
    server.shutdown().await.unwrap();
}

struct HeldRegistration {
    release: std::sync::mpsc::Sender<()>,
    operation: sodashitsu_persist::operation::Operation<()>,
}
impl HeldRegistration {
    async fn release(self) {
        self.release.send(()).unwrap();
        assert!(matches!(
            self.operation.wait().await,
            sodashitsu_persist::operation::Outcome::Finished(Ok(()))
        ));
    }
}
async fn hold_registration(path: std::path::PathBuf) -> HeldRegistration {
    use sodashitsu_persist::{
        file::ParentDir,
        lock::{LockLease, LockOptions},
        operation::OperationPool,
    };
    let (entered, ready) = tokio::sync::oneshot::channel();
    let (release, blocked) = std::sync::mpsc::channel();
    let operation = OperationPool::new()
        .start(Duration::from_secs(10), move |ctx| {
            let parent = ParentDir::open(ctx, &path)?;
            let lease = LockLease::acquire(
                ctx,
                &parent,
                std::path::Path::new("extensions.json"),
                LockOptions::default(),
            )?;
            entered.send(()).unwrap();
            let _ = blocked.recv_timeout(Duration::from_secs(6));
            lease.release()
        })
        .unwrap();
    tokio::time::timeout(Duration::from_secs(3), ready)
        .await
        .unwrap()
        .unwrap();
    HeldRegistration { release, operation }
}
async fn raw_started(
    server: &ServerHandle,
    cookie: &str,
    connection: &str,
    version: &Value,
) -> (tokio::net::TcpStream, Value) {
    use tokio::io::AsyncWriteExt;
    tokio::time::timeout(Duration::from_secs(2),async{loop{
        let body=intent(&json!({"scope":"user"}),version,json!({"kind":"add","id":"saved","entry":entry("saved")}));let bytes=serde_json::to_vec(&body).unwrap();
        let mut stream=tokio::net::TcpStream::connect(server.address()).await.unwrap();
        let headers=format!("POST /api/v1/extension-registrations/edit HTTP/1.1\r\nHost: {}\r\nCookie: {}\r\nSoda-Connection-Id: {}\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n",server.address(),cookie,connection,bytes.len());
        stream.write_all(headers.as_bytes()).await.unwrap();stream.write_all(&bytes).await.unwrap();stream.flush().await.unwrap();
        loop {let response=call(server,cookie,None,"operation",json!({"operation_id":body["operation_id"]})).await;if response.status()==404{tokio::task::yield_now().await;continue;}assert_eq!(response.status(),200);let value:Value=response.json().await.unwrap();
            if value["status"]=="rejected"&&value["error"]=="busy"{break;}
            assert_ne!(value["status"],"rejected");if value["write_id"].is_string(){return (stream,value);}tokio::task::yield_now().await;
        }
        // An explicitly rejected Busy intent is known not to own a write.
        // The previous socket is dropped unread before a new test intent.
    }}).await.unwrap()
}
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn accepted_registration_survives_an_unread_reply_and_closed_screen_until_io_finishes() {
    let root = Temp::new();
    root.registration(json!([entry("keep")]));
    let mut server = Server::start(root.config()).await.unwrap();
    let cookie = login(&mut server).await;
    ready(&server, &cookie).await;
    let (mut socket, connection) = screen(&server, &cookie).await;
    let before = read(&server, &cookie, json!({"scope":"user"})).await;
    let file = root.config().state_dir.join("extensions.json");
    let original = std::fs::read(&file).unwrap();
    let held = hold_registration(root.config().state_dir).await;
    let (request, accepted) = raw_started(&server, &cookie, &connection, &before["version"]).await;
    assert_eq!(accepted["status"], "running");
    assert_eq!(accepted["effect"], "unknown");
    let other = intent(
        &json!({"scope":"user"}),
        &before["version"],
        json!({"kind":"remove","id":"keep"}),
    );
    let response = call(&server, &cookie, Some(&connection), "edit", other).await;
    assert_eq!(response.status(), 200);
    let rejected: Value = response.json().await.unwrap();
    assert_eq!(rejected["status"], "rejected");
    assert_eq!(rejected["error"], "busy");
    assert!(rejected["write_id"].is_null());
    drop(request);
    socket.close(None).await.unwrap();
    drop(socket);
    assert_eq!(std::fs::read(&file).unwrap(), original);
    held.release().await;
    let result = terminal(&server, &cookie, &accepted["operation_id"]).await;
    assert_eq!(result["status"], "succeeded");
    assert_eq!(result["effect"], "replaced");
    assert_eq!(result["operation_id"], accepted["operation_id"]);
    let current = read(&server, &cookie, json!({"scope":"user"})).await;
    assert_eq!(current["document"]["extensions"][0]["id"], "keep");
    assert_eq!(current["document"]["extensions"][1]["id"], "saved");
    let (socket, connection) = screen(&server, &cookie).await;
    let duplicate = json!({"operation_id":accepted["operation_id"],"target":{"scope":"user"},"version":before["version"],"edit":{"kind":"remove","id":"keep"}});
    assert_eq!(
        call(&server, &cookie, Some(&connection), "edit", duplicate)
            .await
            .status(),
        409
    );
    drop(socket);
    server.shutdown().await.unwrap();
}
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn registration_lock_deadline_settles_without_deleting_the_foreign_lock_or_replaying() {
    let root = Temp::new();
    root.registration(json!([entry("keep")]));
    let mut server = Server::start(root.config()).await.unwrap();
    let cookie = login(&mut server).await;
    ready(&server, &cookie).await;
    let (socket, connection) = screen(&server, &cookie).await;
    let before = read(&server, &cookie, json!({"scope":"user"})).await;
    let original = std::fs::read(root.config().state_dir.join("extensions.json")).unwrap();
    let held = hold_registration(root.config().state_dir).await;
    let lock = root.config().state_dir.join("extensions.json.lock");
    let lock_bytes = std::fs::read(&lock).unwrap();
    let (request, accepted) = raw_started(&server, &cookie, &connection, &before["version"]).await;
    drop(request);
    let timed_out = terminal(&server, &cookie, &accepted["operation_id"]).await;
    assert_eq!(timed_out["status"], "timed_out");
    assert_eq!(timed_out["effect"], "none");
    assert_eq!(timed_out["cleanup_incomplete"], false);
    assert_eq!(std::fs::read(&lock).unwrap(), lock_bytes);
    assert_eq!(
        std::fs::read(root.config().state_dir.join("extensions.json")).unwrap(),
        original
    );
    held.release().await;
    assert_eq!(
        read(&server, &cookie, json!({"scope":"user"})).await["version"],
        before["version"]
    );
    assert_eq!(
        terminal(&server, &cookie, &accepted["operation_id"]).await,
        timed_out
    );
    let duplicate = json!({"operation_id":accepted["operation_id"],"target":{"scope":"user"},"version":before["version"],"edit":{"kind":"add","id":"saved","entry":entry("saved")}});
    assert_eq!(
        call(&server, &cookie, Some(&connection), "edit", duplicate)
            .await
            .status(),
        409
    );
    drop(socket);
    server.shutdown().await.unwrap();
}
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn stop_cancels_a_pending_registration_before_lease_reuse_and_restart_never_replays_it() {
    let root = Temp::new();
    root.registration(json!([entry("keep")]));
    let mut server = Server::start(root.config()).await.unwrap();
    let cookie = login(&mut server).await;
    ready(&server, &cookie).await;
    let (socket, connection) = screen(&server, &cookie).await;
    let before = read(&server, &cookie, json!({"scope":"user"})).await;
    let file = root.config().state_dir.join("extensions.json");
    let original = std::fs::read(&file).unwrap();
    let held = hold_registration(root.config().state_dir).await;
    let (request, accepted) = raw_started(&server, &cookie, &connection, &before["version"]).await;
    assert!(matches!(
        Server::start(root.config()).await,
        Err(sodashitsu_server::runtime::Error::StateInUse)
    ));
    drop(request);
    drop(socket);
    assert_eq!(
        server.shutdown().await,
        Err(sodashitsu_server::runtime::Error::ShutdownIncomplete)
    );
    let server = Server::start(root.config()).await.unwrap();
    ready(&server, &cookie).await;
    assert_eq!(std::fs::read(&file).unwrap(), original);
    assert_eq!(
        read(&server, &cookie, json!({"scope":"user"})).await["document"],
        before["document"]
    );
    assert_eq!(
        call(
            &server,
            &cookie,
            None,
            "operation",
            json!({"operation_id":accepted["operation_id"]})
        )
        .await
        .status(),
        404
    );
    held.release().await;
    server.shutdown().await.unwrap();
}
