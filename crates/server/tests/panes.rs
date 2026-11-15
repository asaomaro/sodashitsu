#![cfg(all(feature = "runtime", target_os = "linux"))]
use futures_util::{SinkExt, StreamExt};
use reqwest::{Client, StatusCode};
use serde_json::{Value, json};
use sodashitsu_server::runtime::{Config, Server, ServerHandle};
use std::{path::PathBuf, time::Duration};
use tokio_tungstenite::tungstenite::{Message, client::IntoClientRequest};
struct Temp(PathBuf);
impl Temp {
    fn new() -> Self {
        use std::os::unix::fs::DirBuilderExt;
        let path = std::env::temp_dir().join(format!(
            "soda-server-panes-{}",
            sodashitsu_domain::new_id().unwrap()
        ));
        std::fs::DirBuilder::new()
            .mode(0o700)
            .create(&path)
            .unwrap();
        Self(path)
    }
    fn config(&self) -> Config {
        Config {
            state_dir: self.0.join("state"),
            listen: "127.0.0.1:0".parse().unwrap(),
            tls: None,
        }
    }
    fn program(&self) -> String {
        use std::os::unix::fs::PermissionsExt;
        let path = self.0.join("child.py");
        let fixture = include_str!("../../../fixtures/pty/live_terminal.py");
        std::fs::write(&path, format!("#!/usr/bin/python3\n{fixture}")).unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o700)).unwrap();
        path.to_str().unwrap().into()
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
        .retry(reqwest::retry::never())
        .redirect(reqwest::redirect::Policy::none())
        .timeout(Duration::from_secs(8))
        .build()
        .unwrap()
}
async fn login(server: &mut ServerHandle) -> String {
    let token = server.take_initial_token().unwrap();
    let response = client()
        .post(format!("{}/api/v1/login", server.url()))
        .json(&json!({"token":token.expose()}))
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
async fn get(server: &ServerHandle, cookie: &str, path: &str) -> Value {
    let response = client()
        .get(format!("{}{path}", server.url()))
        .header("cookie", cookie)
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), 200, "{path}");
    response.json().await.unwrap()
}
async fn wait_title(server: &ServerHandle, cookie: &str, pane: &str, title: &str) -> Value {
    tokio::time::timeout(Duration::from_secs(6), async {
        loop {
            let value = get(server, cookie, &format!("/api/v1/panes/{pane}")).await;
            if value["terminal"]["title"] == title {
                return value;
            }
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    })
    .await
    .unwrap()
}
async fn input(server: &ServerHandle, cookie: &str, pane: &str, bytes: &[u8]) {
    let response = client()
        .post(format!("{}/api/v1/panes/{pane}/input", server.url()))
        .header("cookie", cookie)
        .header("content-type", "application/octet-stream")
        .body(bytes.to_vec())
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), 202);
    assert_eq!(
        response.json::<Value>().await.unwrap()["accepted_bytes"],
        bytes.len()
    );
}
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn real_workspace_pty_queries_resize_input_exit_start_remove_and_dynamic_state() {
    let temp = Temp::new();
    let mut server = Server::start(temp.config()).await.unwrap();
    let cookie = login(&mut server).await;
    let mut request = format!("ws://{}/api/v1/ws", server.address())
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
    let (mut websocket, _) = tokio_tungstenite::connect_async(request).await.unwrap();
    let response = client()
        .post(format!("{}/api/v1/workspaces", server.url()))
        .header("cookie", &cookie)
        .json(&json!({"cwd":temp.0.to_str().unwrap(),"shell":temp.program()}))
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::CREATED);
    let ids: Value = response.json().await.unwrap();
    let pane = ids["pane_id"].as_str().unwrap();
    let workspace = ids["workspace_id"].as_str().unwrap();
    let state = get(&server, &cookie, "/api/v1/state").await;
    assert_eq!(state["snapshot"]["workspaces"][0]["id"], workspace);
    assert_eq!(state["snapshot"]["focus"]["pane_id"], pane);
    websocket
        .send(Message::Text(r#"{"id":1,"method":"state_read"}"#.into()))
        .await
        .unwrap();
    let reply = websocket
        .next()
        .await
        .unwrap()
        .unwrap()
        .into_text()
        .unwrap();
    assert_eq!(
        serde_json::from_str::<Value>(&reply).unwrap()["result"],
        state
    );
    wait_title(&server, &cookie, pane, "ready-resize").await;
    let response = client()
        .post(format!("{}/api/v1/panes/{pane}/resize", server.url()))
        .header("cookie", &cookie)
        .json(&json!({"cols":17,"rows":5,"pixel_width":153,"pixel_height":85}))
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), 200);
    input(&server, &cookie, pane, b"R").await;
    wait_title(&server, &cookie, pane, "ready-bulk").await;
    input(&server, &cookie, pane, b"B").await;
    let info = wait_title(&server, &cookie, pane, "done").await;
    assert!(
        info["terminal"]["screen"][0]
            .as_str()
            .unwrap()
            .starts_with("SYNC")
    );
    let response = client()
        .post(format!("{}/api/v1/panes/{pane}/stop", server.url()))
        .header("cookie", &cookie)
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), 200);
    let stopped: Value = response.json().await.unwrap();
    assert_eq!(stopped["exit"]["code"], 23);
    assert_eq!(stopped["exit"]["leader_reaped"], true);
    assert_eq!(
        get(&server, &cookie, &format!("/api/v1/panes/{pane}")).await["status"],
        "exited"
    );
    let response = client()
        .post(format!("{}/api/v1/panes/{pane}/start", server.url()))
        .header("cookie", &cookie)
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), 200);
    wait_title(&server, &cookie, pane, "ready-resize").await;
    let response = client()
        .delete(format!("{}/api/v1/workspaces/{workspace}", server.url()))
        .header("cookie", &cookie)
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), 200);
    assert_eq!(
        get(&server, &cookie, "/api/v1/state").await["snapshot"]["workspaces"],
        json!([])
    );
    websocket
        .send(Message::Text(r#"{"id":2,"method":"state_read"}"#.into()))
        .await
        .unwrap();
    let reply = websocket
        .next()
        .await
        .unwrap()
        .unwrap()
        .into_text()
        .unwrap();
    assert_eq!(
        serde_json::from_str::<Value>(&reply).unwrap()["result"]["snapshot"]["workspaces"],
        json!([])
    );
    websocket.close(None).await.unwrap();
    assert!(server.shutdown().await.unwrap().complete);
}
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn native_domain_restart_preserves_uuid_and_explicit_start_without_importing_processes() {
    let temp = Temp::new();
    let config = temp.config();
    let mut server = Server::start(config.clone()).await.unwrap();
    let cookie = login(&mut server).await;
    let response = client()
        .post(format!("{}/api/v1/workspaces", server.url()))
        .header("cookie", &cookie)
        .json(&json!({"cwd":temp.0.to_str().unwrap(),"shell":"/bin/sh"}))
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), 201);
    let ids: Value = response.json().await.unwrap();
    let pane = ids["pane_id"].as_str().unwrap();
    let before = get(&server, &cookie, "/api/v1/state").await;
    server.shutdown().await.unwrap();
    let mut server = Server::start(config).await.unwrap();
    assert!(server.take_initial_token().is_none());
    assert_eq!(get(&server, &cookie, "/api/v1/state").await, before);
    assert_eq!(
        get(&server, &cookie, &format!("/api/v1/panes/{pane}")).await["status"],
        "not_running"
    );
    let response = client()
        .post(format!("{}/api/v1/panes/{pane}/start", server.url()))
        .header("cookie", &cookie)
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), 200);
    input(&server, &cookie, pane, "printf 'NATIVEあ\\n'\n".as_bytes()).await;
    tokio::time::timeout(Duration::from_secs(3), async {
        loop {
            let value = get(&server, &cookie, &format!("/api/v1/panes/{pane}")).await;
            if value["terminal"]["screen"]
                .as_array()
                .unwrap()
                .iter()
                .any(|line| line.as_str().unwrap().contains("NATIVEあ"))
            {
                break;
            }
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    })
    .await
    .unwrap();
    server.shutdown().await.unwrap();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn immediate_child_eof_flushes_pending_synchronized_output_into_final_screen() {
    use std::os::unix::fs::PermissionsExt;
    let temp = Temp::new();
    let program = temp.0.join("eof-sync.sh");
    std::fs::write(&program, "#!/bin/sh\nprintf '\\033[?2026hFINAL_EOF'\n").unwrap();
    std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o700)).unwrap();
    let mut server = Server::start(temp.config()).await.unwrap();
    let cookie = login(&mut server).await;
    let response = client()
        .post(format!("{}/api/v1/workspaces", server.url()))
        .header("cookie", &cookie)
        .json(&json!({"cwd":temp.0.to_str().unwrap(),"shell":program.to_str().unwrap()}))
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), 201);
    let ids: Value = response.json().await.unwrap();
    let pane = ids["pane_id"].as_str().unwrap();
    let info = tokio::time::timeout(Duration::from_secs(3), async {
        loop {
            let info = get(&server, &cookie, &format!("/api/v1/panes/{pane}")).await;
            if info["status"] == "exited" {
                break info;
            }
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    })
    .await
    .unwrap();
    let output = info["terminal"]["screen"][0].as_str().unwrap().to_owned();
    server.shutdown().await.unwrap();
    assert!(
        output.starts_with("FINAL_EOF"),
        "completed child lost pending synchronized output: {output:?}"
    );
}
