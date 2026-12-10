use super::*;
use crate::runtime::{Server, http::AgentHttpFixture};
use futures_util::StreamExt;
use reqwest::StatusCode;
use serde_json::Value;
use sodashitsu_domain::{AppEdit, SessionDocument};
use sodashitsu_tasks::extension_operator::HTTP_REPLY_BYTES;
use std::{fs, os::unix::fs::PermissionsExt, path::PathBuf, time::Duration};
use tokio_tungstenite::tungstenite::client::IntoClientRequest;

const WAIT: Duration = Duration::from_secs(6);

async fn call(
    client: &reqwest::Client,
    server: &str,
    cookie: Option<&str>,
    connection: Option<&str>,
    request: Value,
    status: StatusCode,
) -> Value {
    let mut post = client.post(format!("{server}{PATH}")).json(&request);
    if let Some(cookie) = cookie {
        post = post.header("cookie", cookie);
    }
    if let Some(connection) = connection {
        post = post.header("soda-connection-id", connection);
    }
    let response = post.send().await.unwrap();
    assert_eq!(response.status(), status);
    assert_eq!(response.headers()["cache-control"], "no-store");
    let bytes = response.bytes().await.unwrap();
    assert!(bytes.len() <= HTTP_REPLY_BYTES);
    serde_json::from_slice(&bytes).unwrap()
}

async fn login(f: &reqwest::Client, url: &str, token: &str) -> String {
    let response = f
        .post(format!("{url}/api/v1/login"))
        .json(&json!({"token":token}))
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    response.headers()["set-cookie"]
        .to_str()
        .unwrap()
        .split(';')
        .next()
        .unwrap()
        .to_owned()
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn extension_operator_http_lists_rejects_and_paginates_a_live_extension() {
    run_extension_transport(Producer::Python).await;
}

enum Producer {
    Python,
    RustSdk(PathBuf),
    NodeSdk(PathBuf),
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "requires built SDK example configured with SODA_OPERATOR_RUST_EXAMPLE"]
async fn extension_operator_rust_sdk_uses_live_transport() {
    let rust = std::env::var_os("SODA_OPERATOR_RUST_EXAMPLE").expect("Rust example path");
    run_extension_transport(Producer::RustSdk(PathBuf::from(rust))).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "requires an absolute Node binary in SODA_OPERATOR_NODE"]
async fn extension_operator_node_sdk_uses_live_transport() {
    let node = std::env::var_os("SODA_OPERATOR_NODE").expect("Node binary path");
    run_extension_transport(Producer::NodeSdk(PathBuf::from(node))).await;
}

async fn run_extension_transport(producer: Producer) {
    let f = AgentHttpFixture::with_nested_project().await;
    assert!(f.server.shutdown().await.unwrap().complete);
    let receipt = f.root.join("requests.json");
    let arguments = json!(["user:fixture", "task.md", receipt]);
    let execution = match producer {
        Producer::Python => {
            let script = f.root.join("operator-fixture.py");
            fs::write(&script, include_str!("../extension_operator_fixture.py")).unwrap();
            json!({"kind":"native","program":"/usr/bin/python3","args":[script,"codex"]})
        }
        Producer::RustSdk(program) => json!({"kind":"native","program":program,"args":arguments}),
        Producer::NodeSdk(node) => {
            let script = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../../packages/extension-sdk/examples/operator-request.mjs")
                .canonicalize()
                .unwrap();
            json!({"kind":"javascript","script":script,"node":node,"args":arguments})
        }
    };
    let registration = f.config.state_dir.join("extensions.json");
    fs::write(
        &registration,
        json!({"schema_version":1, "extensions":[{
            "id":"fixture", "allow":["agent-start"],
            "execution":execution,
            "main_view":{"title":"Fixed task","display":"main","requires_project":true}
        }]})
        .to_string(),
    )
    .unwrap();
    fs::set_permissions(registration, fs::Permissions::from_mode(0o600)).unwrap();
    let project = f.root.join("project");
    fs::write(project.join("task.md"), "private fixture instruction").unwrap();
    let state = f.config.state_dir.join("session.json");
    let mut document = SessionDocument::parse(&fs::read(&state).unwrap()).unwrap();
    for _ in 0..5 {
        document = document
            .plan_app(
                AppEdit::Create {
                    workspace_id: f.workspace,
                    extension_key: "user:fixture".into(),
                    label: "App".into(),
                    cwd: "/tmp".into(),
                    shell: "/bin/sh".into(),
                },
                document.snapshot().saved_ms + 1,
            )
            .unwrap()
            .document;
    }
    let original = document.to_json().unwrap();
    fs::write(&state, &original).unwrap();
    let server = Server::start(f.config).await.unwrap();
    let requests = tokio::time::timeout(WAIT, async {
        loop {
            assert!(
                !f.root.join("fixture-failed").exists(),
                "extension producer failed before publishing requests"
            );
            if let Ok(bytes) = fs::read(f.root.join("requests.json")) {
                break serde_json::from_slice::<Vec<Value>>(&bytes).unwrap();
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .unwrap();
    assert_eq!(requests.len(), 5);
    assert!(requests.iter().all(|request| request["state"] == "pending"));
    let cookie = login(&f.client, &server.url(), f.token.expose()).await;
    let other_cookie = login(&f.client, &server.url(), f.token.expose()).await;
    let mut upgrade = format!("ws://{}/api/v1/ws", server.address())
        .into_client_request()
        .unwrap();
    let url = server.url();
    for (header, content) in [
        ("cookie", cookie.as_str()),
        ("origin", url.as_str()),
        ("sec-websocket-protocol", "soda.v1"),
    ] {
        upgrade
            .headers_mut()
            .insert(header, content.parse().unwrap());
    }
    let (mut socket, _) = tokio_tungstenite::connect_async(upgrade).await.unwrap();
    let welcome = tokio::time::timeout(WAIT, socket.next())
        .await
        .unwrap()
        .unwrap()
        .unwrap();
    let welcome: Value = serde_json::from_str(welcome.to_text().unwrap()).unwrap();
    let connection = welcome["connection_id"].as_str().unwrap();

    let list = json!({"action":"list", "workspace_id":f.workspace});
    assert_eq!(
        call(
            &f.client,
            &url,
            None,
            None,
            list.clone(),
            StatusCode::UNAUTHORIZED
        )
        .await["error"]["code"],
        "authentication_required"
    );
    let first = call(
        &f.client,
        &url,
        Some(&cookie),
        None,
        list.clone(),
        StatusCode::OK,
    )
    .await;
    let rows = first["requests"].as_array().unwrap();
    assert_eq!(rows.len(), 4);
    assert_eq!(rows[3]["request_id"], first["next_after_request_id"]);
    let last = call(&f.client, &url, Some(&cookie), None, json!({
        "action":"list","workspace_id":f.workspace,"after_request_id":first["next_after_request_id"]
    }), StatusCode::OK).await;
    assert!(last["next_after_request_id"].is_null());
    let id = last["requests"][0]["request_id"].clone();
    assert_eq!(last["requests"].as_array().unwrap().len(), 1);
    let mut expected = requests
        .iter()
        .map(|item| item["request_id"].as_str().unwrap())
        .collect::<Vec<_>>();
    expected.sort_unstable();
    let mut actual = rows
        .iter()
        .map(|item| item["request_id"].as_str().unwrap())
        .collect::<Vec<_>>();
    actual.push(id.as_str().unwrap());
    assert_eq!(actual, expected);
    assert!(!first.to_string().contains("private fixture instruction"));
    assert!(!first.to_string().contains(f.root.to_str().unwrap()));

    let reject = json!({"action":"reject","request_id":id});
    assert_eq!(
        call(
            &f.client,
            &url,
            Some(&other_cookie),
            Some(connection),
            reject.clone(),
            StatusCode::UNAUTHORIZED
        )
        .await["error"]["code"],
        "authentication_required"
    );
    let rejected = call(
        &f.client,
        &url,
        Some(&cookie),
        Some(connection),
        reject.clone(),
        StatusCode::OK,
    )
    .await;
    assert_eq!(rejected["request"]["state"], "rejected");
    assert_eq!(
        call(
            &f.client,
            &url,
            Some(&cookie),
            Some(connection),
            reject.clone(),
            StatusCode::OK
        )
        .await,
        rejected
    );
    fs::rename(&project, f.root.join("former-project")).unwrap();
    fs::create_dir(&project).unwrap();
    let reject_pending = json!({"action":"reject","request_id":rows[0]["request_id"]});
    assert_eq!(
        call(
            &f.client,
            &url,
            Some(&cookie),
            Some(connection),
            reject_pending.clone(),
            StatusCode::CONFLICT
        )
        .await["error"]["code"],
        "work_changed"
    );
    assert_eq!(
        call(
            &f.client,
            &url,
            Some(&cookie),
            None,
            list.clone(),
            StatusCode::OK
        )
        .await["requests"],
        json!([])
    );
    fs::remove_dir(&project).unwrap();
    fs::rename(f.root.join("former-project"), &project).unwrap();
    assert_eq!(
        call(&f.client, &url, Some(&cookie), None, list, StatusCode::OK).await["requests"],
        json!([])
    );
    assert_eq!(
        call(
            &f.client,
            &url,
            Some(&cookie),
            Some(connection),
            reject_pending,
            StatusCode::CONFLICT
        )
        .await["error"]["code"],
        "work_changed"
    );
    assert_eq!(
        call(
            &f.client,
            &url,
            Some(&cookie),
            Some(connection),
            reject,
            StatusCode::CONFLICT
        )
        .await["error"]["code"],
        "work_changed"
    );
    assert_eq!(fs::read(&state).unwrap(), original);
    socket.close(None).await.unwrap();
    assert!(server.shutdown().await.unwrap().complete);
    fs::remove_dir_all(f.root).unwrap();
}
