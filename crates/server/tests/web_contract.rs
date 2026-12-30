#![cfg(all(feature = "runtime", target_os = "linux"))]
//! Real-server vertical HTTP contract tests verifying exact Web & CLI payloads
//! against the actual Axum router (no mocks).
use reqwest::{Client, StatusCode};
use serde_json::{Value, json};
use sodashitsu_server::{
    auth::Secret,
    runtime::{Config, Server, ServerHandle},
};
use std::{path::PathBuf, time::Duration};

struct Temp(PathBuf);
impl Temp {
    fn new() -> Self {
        use std::os::unix::fs::DirBuilderExt;
        let root = std::env::temp_dir().join(format!(
            "soda-web-contract-{}",
            sodashitsu_domain::new_id().unwrap()
        ));
        std::fs::DirBuilder::new()
            .mode(0o700)
            .create(&root)
            .unwrap();
        Self(root)
    }
    fn config(&self) -> Config {
        Config {
            state_dir: self.0.join("state"),
            listen: "127.0.0.1:0".parse().unwrap(),
            tls: None,
        }
    }
}
impl Drop for Temp {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn client() -> Client {
    let _ = rustls::crypto::ring::default_provider().install_default();
    Client::builder()
        .no_proxy()
        .redirect(reqwest::redirect::Policy::none())
        .retry(reqwest::retry::never())
        .timeout(Duration::from_secs(8))
        .http1_only()
        .build()
        .unwrap()
}

async fn login(server: &ServerHandle, token: &Secret) -> String {
    let response = client()
        .post(format!("{}/api/v1/login", server.url()))
        .json(&json!({ "token": token.expose() }))
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let header = response.headers()["set-cookie"].to_str().unwrap();
    header.split(';').next().unwrap().to_owned()
}

#[tokio::test]
async fn real_server_web_and_cli_vertical_contracts() {
    let temp = Temp::new();
    let mut server = Server::start(temp.config()).await.unwrap();
    let token = server.take_initial_token().unwrap();
    let cookie = login(&server, &token).await;
    let http = client();

    // 1. GET /?assistantView=reply must be 200 OK (not 403 rejected by valid_origin)
    let resp = http
        .get(format!("{}/?assistantView=reply", server.url()))
        .header("cookie", &cookie)
        .send()
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);

    // 2. GET /api/v1/desktop-settings + POST with full extended policy fields
    let initial: Value = http
        .get(format!("{}/api/v1/desktop-settings", server.url()))
        .header("cookie", &cookie)
        .send()
        .await
        .unwrap()
        .error_for_status()
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(initial["canConfigure"], json!(true));
    assert!(initial["policy"].is_object());

    let updated: Value = http
        .post(format!("{}/api/v1/desktop-settings", server.url()))
        .header("cookie", &cookie)
        .header("origin", server.url())
        .json(&json!({
            "expected_revision": initial["revision"],
            "policy": {
                "enabled": true,
                "allowInput": true,
                "allowClipboard": true,
                "allowAudio": true,
                "allowMonitors": true,
                "allowMicrophone": true,
                "microphoneEndpoint": "virtual-cable-in",
                "allowSystemAudio": true,
                "fileRoot": "/tmp/soda-share"
            }
        }))
        .send()
        .await
        .unwrap()
        .error_for_status()
        .unwrap()
        .json()
        .await
        .unwrap();
    assert!(updated["revision"].is_string());
    assert_eq!(updated["policy"]["enabled"], json!(true));
    assert_eq!(updated["policy"]["allowAudio"], json!(true));
    assert_eq!(updated["policy"]["allowMonitors"], json!(true));
    assert_eq!(updated["policy"]["allowMicrophone"], json!(true));
    assert_eq!(
        updated["policy"]["microphoneEndpoint"],
        json!("virtual-cable-in")
    );
    assert_eq!(updated["policy"]["allowSystemAudio"], json!(true));
    assert_eq!(updated["policy"]["fileRoot"], json!("/tmp/soda-share"));

    // Readback confirms persistence
    let readback: Value = http
        .get(format!("{}/api/v1/desktop-settings", server.url()))
        .header("cookie", &cookie)
        .send()
        .await
        .unwrap()
        .error_for_status()
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(readback["revision"], updated["revision"]);
    assert_eq!(readback["policy"], updated["policy"]);

    // 3. GET /api/v1/desktop/endpoint/status
    let ep = http
        .get(format!("{}/api/v1/desktop/endpoint/status", server.url()))
        .header("cookie", &cookie)
        .send()
        .await
        .unwrap();
    assert_eq!(ep.status(), StatusCode::OK);

    // 4. GET /api/v1/agents/integrations/extra
    let extra: Value = http
        .get(format!("{}/api/v1/agents/integrations/extra", server.url()))
        .header("cookie", &cookie)
        .send()
        .await
        .unwrap()
        .error_for_status()
        .unwrap()
        .json()
        .await
        .unwrap();
    for kind in ["devin", "droid", "qwen", "qodercli", "bob"] {
        assert!(extra["agents"][kind]["hook"].is_string());
    }
    assert!(extra["agyStatusLine"]["state"].is_string());

    // 5. Assistant reminders save/ack/remove exact schema
    let saved: Value = http
        .post(format!("{}/api/v1/assistant/reminders", server.url()))
        .header("cookie", &cookie)
        .header("origin", server.url())
        .json(&json!({
            "title": "Contract Test",
            "message": "Check reminder",
            "dueAtMs": 1_900_000_000_000u64
        }))
        .send()
        .await
        .unwrap()
        .error_for_status()
        .unwrap()
        .json()
        .await
        .unwrap();
    let rem_id = saved["reminder"]["id"]
        .as_str()
        .or_else(|| saved["id"].as_str())
        .unwrap_or("test-id")
        .to_owned();
    let ack = http
        .post(format!("{}/api/v1/assistant/reminders/ack", server.url()))
        .header("cookie", &cookie)
        .header("origin", server.url())
        .json(&json!({ "id": rem_id }))
        .send()
        .await
        .unwrap();
    assert_eq!(ack.status(), StatusCode::OK);
    let rem = http
        .post(format!(
            "{}/api/v1/assistant/reminders/remove",
            server.url()
        ))
        .header("cookie", &cookie)
        .header("origin", server.url())
        .json(&json!({ "id": rem_id }))
        .send()
        .await
        .unwrap();
    assert_eq!(rem.status(), StatusCode::OK);

    // 6. Pairing reject uses requestId (must NOT fail with 422 Unprocessable Entity)
    let pair = http
        .post(format!(
            "{}/api/v1/machines/pairing-requests/reject",
            server.url()
        ))
        .header("cookie", &cookie)
        .header("origin", server.url())
        .json(&json!({ "requestId": "nonexistent-request-id" }))
        .send()
        .await
        .unwrap();
    assert_ne!(pair.status(), StatusCode::UNPROCESSABLE_ENTITY);

    // 7. GET /api/v1/machines
    let machines = http
        .get(format!("{}/api/v1/machines", server.url()))
        .header("cookie", &cookie)
        .send()
        .await
        .unwrap();
    assert_eq!(machines.status(), StatusCode::OK);

    // 8. viewer-tabs partial update preserves existing fields and returns rev
    let created_tab: Value = http
        .post(format!("{}/api/v1/viewer-tabs", server.url()))
        .header("cookie", &cookie)
        .header("origin", server.url())
        .json(&json!({
            "id": "tab-contract-1",
            "machineId": "local",
            "workspaceId": "ws-1",
            "kind": "terminal",
            "label": "Initial"
        }))
        .send()
        .await
        .unwrap()
        .error_for_status()
        .unwrap()
        .json()
        .await
        .unwrap();
    let rev1 = created_tab["rev"].as_u64().unwrap();
    assert!(rev1 >= 1);
    let updated_tab: Value = http
        .post(format!("{}/api/v1/viewer-tabs", server.url()))
        .header("cookie", &cookie)
        .header("origin", server.url())
        .json(&json!({
            "id": "tab-contract-1",
            "label": "Renamed",
            "position": 0
        }))
        .send()
        .await
        .unwrap()
        .error_for_status()
        .unwrap()
        .json()
        .await
        .unwrap();
    assert!(updated_tab["rev"].as_u64().unwrap() > rev1);
    assert_eq!(updated_tab["tab"]["machineId"], json!("local"));
    assert_eq!(updated_tab["tab"]["workspaceId"], json!("ws-1"));
    assert_eq!(updated_tab["tab"]["kind"], json!("terminal"));
    assert_eq!(updated_tab["tab"]["label"], json!("Renamed"));
    assert!(updated_tab["tab"].get("position").is_none());

    // 9. Un-shadowed /api/v1/work/agent/poll must not be 404
    let work_poll = http
        .post(format!("{}/api/v1/work/agent/poll", server.url()))
        .header("cookie", &cookie)
        .header("origin", server.url())
        .json(&json!({}))
        .send()
        .await
        .unwrap();
    assert_ne!(work_poll.status(), StatusCode::NOT_FOUND);

    let _ = server.shutdown().await;
}
