use super::binding_storage::{report, target_project};
use super::*;
use sodashitsu_protocol::work_memory as core;
use std::{fs, path::PathBuf};
use tokio::{io::AsyncWriteExt, net::TcpStream};

const PATH: &str = "/api/v1/work/memory";

fn post(f: &AgentHttpFixture, route: &str) -> reqwest::RequestBuilder {
    f.client
        .post(format!("{}{route}", f.server.url()))
        .header("cookie", &f.cookie)
}

async fn setup(f: &AgentHttpFixture) -> (Value, PathBuf) {
    let (target, project) = target_project(f).await;
    report(f, start(Engine::Claude, A_SESSION)).await;
    let scope = json!({"workspace_id":f.workspace, "pane_id":f.pane, "run_id":f.run});
    let mut binding = scope.clone();
    binding["action"] = json!("set");
    binding["target_workspace_id"] = json!(target);
    binding["expected_revision"] = Value::Null;
    let reply = post(f, "/api/v1/work/binding")
        .json(&binding)
        .send()
        .await
        .unwrap();
    assert_eq!(reply.status(), StatusCode::OK);
    let bound: Value = reply.json().await.unwrap();
    assert_eq!(bound["status"], "bound");
    let mut request = scope;
    request["binding_revision"] = bound["revision"].clone();
    request["action"] = json!("list");
    (
        request,
        project.join(".soda/agent-memory").join(f.pane.to_string()),
    )
}

async fn call(f: &AgentHttpFixture, request: &Value, status: StatusCode) -> Value {
    let response = post(f, PATH).json(request).send().await.unwrap();
    assert_eq!(response.status(), status);
    assert_eq!(response.headers()["cache-control"], "no-store");
    let bytes = response.bytes().await.unwrap();
    assert!(bytes.len() <= core::HTTP_BYTES);
    serde_json::from_slice(&bytes).unwrap()
}

#[tokio::test]
async fn actual_http_work_memory_checks_authority_and_round_trips_maximum_escaping() {
    let f = AgentHttpFixture::new().await;
    let (list, directory) = setup(&f).await;
    assert_eq!(call(&f, &list, StatusCode::OK).await["entries"], json!([]));
    assert!(!directory.exists());
    let unauthorized = f
        .client
        .post(format!("{}{PATH}", f.server.url()))
        .json(&list)
        .send()
        .await
        .unwrap();
    assert_eq!(unauthorized.status(), StatusCode::UNAUTHORIZED);

    let mut write = list.clone();
    write["action"] = json!("write");
    write["name"] = json!("MEMORY.md");
    write["expected_version"] = Value::Null;
    let expected = "\u{0001}".repeat(core::TEXT_BYTES);
    write["text"] = json!(&expected);
    let saved = call(&f, &write, StatusCode::OK).await;
    assert_eq!(saved["action"], "write");
    assert_eq!(saved["binding_revision"], list["binding_revision"]);
    let version = saved["content_version"].as_str().unwrap();
    assert_eq!(version.len(), 64);
    assert!(saved.get("text").is_none());
    assert_eq!(
        fs::read(directory.join("MEMORY.md")).unwrap(),
        expected.as_bytes()
    );

    let mut read = list.clone();
    read["action"] = json!("read");
    read["name"] = json!("MEMORY.md");
    let received = call(&f, &read, StatusCode::OK).await;
    assert_eq!(received["text"], expected);
    assert_eq!(received["content_version"], version);
    assert!(received.get("directory").is_none() && received.get("session_id").is_none());
    assert_eq!(
        call(&f, &list, StatusCode::OK).await["entries"],
        json!(["MEMORY.md"])
    );
    assert_eq!(
        call(&f, &write, StatusCode::CONFLICT).await,
        json!({"error":{"code":"work_changed"}})
    );

    write["text"] = json!(format!("{expected}x"));
    assert_eq!(
        call(&f, &write, StatusCode::PAYLOAD_TOO_LARGE).await,
        json!({"error":{"code":"work_memory_limit"}})
    );
    let over = post(&f, PATH)
        .header("content-type", "application/json")
        .body(vec![b' '; core::HTTP_BYTES + 1])
        .send()
        .await
        .unwrap();
    assert_eq!(over.status(), StatusCode::PAYLOAD_TOO_LARGE);
    assert_eq!(over.headers()["cache-control"], "no-store");
    let mut forged = read.clone();
    forged["target_workspace_id"] = json!(f.workspace);
    assert_eq!(
        call(&f, &forged, StatusCode::BAD_REQUEST).await,
        json!({"error":{"code":"work_invalid"}})
    );
    let response = post(&f, PATH).body("{}").send().await.unwrap();
    assert_eq!(response.status(), StatusCode::BAD_REQUEST);
    report(&f, start(Engine::Claude, B_SESSION)).await;
    assert_eq!(
        call(&f, &read, StatusCode::CONFLICT).await,
        json!({"error":{"code":"work_changed"}})
    );
    let logout = post(&f, "/api/v1/logout").send().await.unwrap();
    assert_eq!(logout.status(), StatusCode::OK);
    let revoked = call(&f, &list, StatusCode::UNAUTHORIZED).await;
    assert_eq!(revoked, json!({"error":{"code":"authentication_required"}}));
    f.finish().await;
}

async fn partial(f: &AgentHttpFixture, cookie: Option<&str>) -> TcpStream {
    let mut peer = TcpStream::connect(f.server.address()).await.unwrap();
    let cookie = cookie
        .map(|value| format!("Cookie: {value}\r\n"))
        .unwrap_or_default();
    let request = format!(
        "POST {PATH} HTTP/1.1\r\nHost: {}\r\n{cookie}Content-Type: application/json\r\nContent-Length: 90\r\n\r\n{{",
        f.server.address()
    );
    peer.write_all(request.as_bytes()).await.unwrap();
    peer
}

async fn slots(f: &AgentHttpFixture, expected: usize) {
    tokio::time::timeout(Duration::from_secs(2), async {
        while f.server.shared.work_memory_body.available_permits() != expected {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    })
    .await
    .unwrap();
}

#[tokio::test]
async fn actual_http_work_memory_binds_body_slots_before_read_and_recovers_on_disconnect() {
    use tokio::io::AsyncReadExt;
    let f = AgentHttpFixture::new().await;
    let (list, _) = setup(&f).await;
    let mut anonymous = partial(&f, None).await;
    let mut reply = [0u8; 256];
    let size = tokio::time::timeout(Duration::from_secs(1), anonymous.read(&mut reply))
        .await
        .unwrap()
        .unwrap();
    assert!(reply[..size].starts_with(b"HTTP/1.1 401"));
    slots(&f, 4).await;
    let mut peers = Vec::new();
    for _ in 0..4 {
        peers.push(partial(&f, Some(&f.cookie)).await);
    }
    slots(&f, 0).await;
    let busy = post(&f, PATH).json(&list).send().await.unwrap();
    assert_eq!(busy.status(), StatusCode::TOO_MANY_REQUESTS);
    assert_eq!(busy.headers()["retry-after"], "1");
    let state = f
        .client
        .get(format!("{}/api/v1/state", f.server.url()))
        .header("cookie", &f.cookie)
        .send()
        .await
        .unwrap();
    assert_eq!(state.status(), StatusCode::OK);
    drop(peers.pop());
    slots(&f, 1).await;
    assert_eq!(call(&f, &list, StatusCode::OK).await["entries"], json!([]));
    drop(peers);
    slots(&f, 4).await;
    f.finish().await;
}

#[tokio::test]
async fn actual_http_work_memory_revoked_after_rename_reveals_no_effect_until_new_login() {
    let f = AgentHttpFixture::new().await;
    let (mut write, directory) = setup(&f).await;
    write["action"] = json!("write");
    write["name"] = json!("saved");
    write["expected_version"] = Value::Null;
    write["text"] = json!("stored data");
    let (entered, release) = f.server.shared.work_binding.pause_commit_for_test(true);
    let request = post(&f, PATH).json(&write);
    let pending = tokio::spawn(async move { request.send().await.unwrap() });
    tokio::time::timeout(Duration::from_secs(2), entered)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(fs::read(directory.join("saved")).unwrap(), b"stored data");

    let logout = post(&f, "/api/v1/logout").send().await.unwrap();
    assert_eq!(logout.status(), StatusCode::OK);
    release.send(()).unwrap();
    let response = pending.await.unwrap();
    assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
    assert_eq!(response.headers()["cache-control"], "no-store");
    assert_eq!(
        response.json::<Value>().await.unwrap(),
        json!({"error":{"code":"authentication_required"}})
    );

    let reauth = f
        .client
        .post(format!("{}/api/v1/login", f.server.url()))
        .json(&json!({"token": f.token.expose()}))
        .send()
        .await
        .unwrap();
    assert_eq!(reauth.status(), StatusCode::OK);
    let cookie = reauth.headers()["set-cookie"]
        .to_str()
        .unwrap()
        .split(';')
        .next()
        .unwrap();
    let read = json!({"workspace_id":f.workspace,"pane_id":f.pane,"run_id":f.run,
        "binding_revision":write["binding_revision"],"action":"read","name":"saved"});
    let response = f
        .client
        .post(format!("{}{PATH}", f.server.url()))
        .header("cookie", cookie)
        .json(&read)
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(
        response.json::<Value>().await.unwrap()["text"],
        "stored data"
    );
    f.finish().await;
}
