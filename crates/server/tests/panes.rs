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
type Socket =
    tokio_tungstenite::WebSocketStream<tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>>;
async fn connect(server: &ServerHandle, cookie: &str) -> (Socket, String) {
    let mut request = format!("ws://{}/api/v1/ws", server.address())
        .into_client_request()
        .unwrap();
    for (key, value) in [
        ("cookie", cookie.to_owned()),
        ("origin", server.url()),
        ("sec-websocket-protocol", "soda.v1".into()),
    ] {
        request.headers_mut().insert(key, value.parse().unwrap());
    }
    let (mut socket, _) = tokio_tungstenite::connect_async(request).await.unwrap();
    let welcome = socket.next().await.unwrap().unwrap().into_text().unwrap();
    let welcome: Value = serde_json::from_str(&welcome).unwrap();
    assert_eq!(welcome["event"], "welcome");
    (socket, welcome["connection_id"].as_str().unwrap().into())
}
async fn reply(socket: &mut Socket, id: u32) -> Value {
    loop {
        let text = socket.next().await.unwrap().unwrap().into_text().unwrap();
        let value: Value = serde_json::from_str(&text).unwrap();
        if value["id"] == id {
            return value;
        }
    }
}
async fn active_run(server: &ServerHandle, cookie: &str, pane: &str) -> String {
    get(server, cookie, &format!("/api/v1/panes/{pane}")).await["run_id"]
        .as_str()
        .unwrap()
        .into()
}
async fn input(server: &ServerHandle, cookie: &str, pane: &str, bytes: &[u8]) {
    let (mut connection_socket, connection) = connect(server, cookie).await;
    let run = active_run(server, cookie, pane).await;
    let response = client()
        .post(format!("{}/api/v1/panes/{pane}/input", server.url()))
        .header("cookie", cookie)
        .header("soda-connection-id", &connection)
        .header("soda-run-id", &run)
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
    connection_socket.close(None).await.unwrap();
}
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn real_workspace_pty_queries_resize_input_exit_start_remove_and_dynamic_state() {
    let temp = Temp::new();
    let mut server = Server::start(temp.config()).await.unwrap();
    let cookie = login(&mut server).await;
    let (mut websocket, connection) = connect(&server, &cookie).await;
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
    let run = active_run(&server, &cookie, pane).await;
    let workspace = ids["workspace_id"].as_str().unwrap();
    let state = get(&server, &cookie, "/api/v1/state").await;
    assert_eq!(state["snapshot"]["workspaces"][0]["id"], workspace);
    assert_eq!(state["snapshot"]["focus"]["pane_id"], pane);
    websocket
        .send(Message::Text(r#"{"id":1,"method":"state_read"}"#.into()))
        .await
        .unwrap();
    assert_eq!(reply(&mut websocket, 1).await["result"], state);
    wait_title(&server, &cookie, pane, "ready-resize").await;
    let response = client()
        .post(format!("{}/api/v1/panes/{pane}/resize", server.url()))
        .header("cookie", &cookie)
        .header("soda-connection-id", &connection)
        .header("soda-run-id", &run)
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
        .header("soda-connection-id", &connection)
        .header("soda-run-id", &run)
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
        .header("soda-connection-id", &connection)
        .header("soda-run-id", &run)
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), 200);
    wait_title(&server, &cookie, pane, "ready-resize").await;
    let response = client()
        .delete(format!("{}/api/v1/workspaces/{workspace}", server.url()))
        .header("cookie", &cookie)
        .header("soda-connection-id", &connection)
        .header("soda-run-id", &run)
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
    assert_eq!(
        reply(&mut websocket, 2).await["result"]["snapshot"]["workspaces"],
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

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn operation_auth_schema_geometry_and_spawn_failures_do_not_mutate_current_domain() {
    let temp = Temp::new();
    let mut server = Server::start(temp.config()).await.unwrap();
    let cookie = login(&mut server).await;
    let base = server.url();
    let before = get(&server, &cookie, "/api/v1/state").await;
    let unknown = sodashitsu_domain::new_id().unwrap();
    for path in [
        "/api/v1/workspaces".to_owned(),
        format!("/api/v1/panes/{unknown}/input"),
    ] {
        assert_eq!(
            client()
                .post(format!("{base}{path}"))
                .body("bad")
                .send()
                .await
                .unwrap()
                .status(),
            401
        );
    }
    for (input, status) in [
        (json!({"cwd":"relative","shell":"/bin/sh"}), 400),
        (json!({"cwd":"/tmp","shell":"sh"}), 400),
        (
            json!({"cwd":"/tmp","shell":"/bin/sh","old_field":true}),
            400,
        ),
        (
            json!({"cwd":"/tmp","shell":"/nonexistent-soda-owned-test-program"}),
            503,
        ),
    ] {
        let response = client()
            .post(format!("{base}/api/v1/workspaces"))
            .header("cookie", &cookie)
            .json(&input)
            .send()
            .await
            .unwrap();
        assert_eq!(response.status(), status);
        assert_eq!(get(&server, &cookie, "/api/v1/state").await, before);
    }
    assert_eq!(
        client()
            .get(format!(
                "{base}/api/v1/panes/00000000-0000-0000-0000-000000000000"
            ))
            .header("cookie", &cookie)
            .send()
            .await
            .unwrap()
            .status(),
        400
    );
    assert_eq!(
        client()
            .get(format!("{base}/api/v1/panes/{unknown}"))
            .header("cookie", &cookie)
            .send()
            .await
            .unwrap()
            .status(),
        404
    );
    assert_eq!(
        client()
            .post(format!("{base}/api/v1/workspaces"))
            .header("cookie", &cookie)
            .header("origin", "https://foreign.invalid")
            .json(&json!({"cwd":"/tmp","shell":"/bin/sh"}))
            .send()
            .await
            .unwrap()
            .status(),
        403
    );
    let response = client()
        .post(format!("{base}/api/v1/workspaces"))
        .header("cookie", &cookie)
        .json(&json!({"cwd":temp.0.to_str().unwrap(),"shell":"/bin/sh"}))
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), 201);
    let ids: Value = response.json().await.unwrap();
    let pane = ids["pane_id"].as_str().unwrap();
    let run = active_run(&server, &cookie, pane).await;
    let (_connection_socket, connection) = connect(&server, &cookie).await;
    assert_eq!(
        client()
            .post(format!("{base}/api/v1/panes/{pane}/start"))
            .header("cookie", &cookie)
            .header("soda-connection-id", &connection)
            .header("soda-run-id", &run)
            .send()
            .await
            .unwrap()
            .status(),
        409
    );
    assert_eq!(
        client()
            .post(format!("{base}/api/v1/panes/{pane}/input"))
            .header("cookie", &cookie)
            .header("soda-connection-id", &connection)
            .header("soda-run-id", &run)
            .body("missing type")
            .send()
            .await
            .unwrap()
            .status(),
        400
    );
    assert_eq!(
        client()
            .post(format!("{base}/api/v1/panes/{pane}/input"))
            .header("cookie", &cookie)
            .header("soda-connection-id", &connection)
            .header("soda-run-id", &run)
            .header("content-type", "application/octet-stream")
            .body(vec![b'x'; 8193])
            .send()
            .await
            .unwrap()
            .status(),
        413
    );
    for geometry in [
        json!({"cols":0,"rows":5,"pixel_width":0,"pixel_height":0}),
        json!({"cols":1,"rows":5,"pixel_width":0,"pixel_height":0}),
        json!({"cols":20,"rows":5,"pixel_width":180,"pixel_height":0}),
        json!({"cols":20,"rows":5,"pixel_width":180,"pixel_height":85,"extra":true}),
    ] {
        assert_eq!(
            client()
                .post(format!("{base}/api/v1/panes/{pane}/resize"))
                .header("cookie", &cookie)
                .header("soda-connection-id", &connection)
                .header("soda-run-id", &run)
                .json(&geometry)
                .send()
                .await
                .unwrap()
                .status(),
            400
        );
    }
    let response = client()
        .post(format!("{base}/api/v1/panes/{pane}/resize"))
        .header("cookie", &cookie)
        .header("soda-connection-id", &connection)
        .header("soda-run-id", &run)
        .json(&json!({"cols":20,"rows":5,"pixel_width":180,"pixel_height":85}))
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), 200);
    let info = get(&server, &cookie, &format!("/api/v1/panes/{pane}")).await;
    assert_eq!(info["terminal"]["cols"], 20);
    assert_eq!(info["terminal"]["rows"], 5);
    server.shutdown().await.unwrap();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn oversized_text_observation_is_bounded_without_faulting_the_pane_or_runtime() {
    use std::os::unix::fs::PermissionsExt;
    let temp = Temp::new();
    let program = temp.0.join("large-screen.py");
    let source = r#"#!/usr/bin/python3
import os,tty
tty.setraw(0)
os.write(1,b'\x1b]2;waiting\x07')
assert os.read(0,1)==b'G'
data=('x\u0301'*200000).encode()
while data:data=data[os.write(1,data):]
os.read(0,1)
"#;
    std::fs::write(&program, source).unwrap();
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
    let run = active_run(&server, &cookie, pane).await;
    let (_connection_socket, connection) = connect(&server, &cookie).await;
    wait_title(&server, &cookie, pane, "waiting").await;
    let response = client()
        .post(format!("{}/api/v1/panes/{pane}/resize", server.url()))
        .header("cookie", &cookie)
        .header("soda-connection-id", &connection)
        .header("soda-run-id", &run)
        .json(&json!({"cols":200,"rows":1000,"pixel_width":0,"pixel_height":0}))
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), 200);
    input(&server, &cookie, pane, b"G").await;
    let limited = tokio::time::timeout(Duration::from_secs(6), async {
        loop {
            let response = client()
                .get(format!("{}/api/v1/panes/{pane}", server.url()))
                .header("cookie", &cookie)
                .header("soda-connection-id", &connection)
                .header("soda-run-id", &run)
                .send()
                .await
                .unwrap();
            if response.status() == 413 {
                break true;
            }
            assert_eq!(response.status(), 200);
            tokio::time::sleep(Duration::from_millis(30)).await;
        }
    })
    .await
    .unwrap();
    assert!(limited);
    let status = get(&server, &cookie, &format!("/api/v1/panes/{pane}/status")).await;
    assert_eq!(status["run_id"], run);
    assert_eq!(status["status"], "running");
    assert!(status["terminal"].is_null());
    assert_eq!(
        get(&server, &cookie, "/api/v1/session").await["authenticated"],
        true
    );
    assert_eq!(
        client()
            .post(format!("{}/api/v1/panes/{pane}/stop", server.url()))
            .header("cookie", &cookie)
            .header("soda-connection-id", &connection)
            .header("soda-run-id", &run)
            .send()
            .await
            .unwrap()
            .status(),
        200
    );
    server.shutdown().await.unwrap();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn configured_slot_capacity_and_overcapacity_preflight_are_non_overwriting() {
    use sodashitsu_domain::{SessionDocument, Snapshot, Workspace};
    use std::os::unix::fs::{DirBuilderExt, PermissionsExt};
    for count in [64, 65] {
        let temp = Temp::new();
        let state = temp.0.join("state");
        std::fs::DirBuilder::new()
            .mode(0o700)
            .create(&state)
            .unwrap();
        let mut snapshot = Snapshot::empty(0);
        for _ in 0..count {
            snapshot
                .workspaces
                .push(Workspace::single("/tmp".into(), "/bin/sh".into()).unwrap());
        }
        let bytes = if count == 65 {
            // The typed constructor already enforces MAX_PANES. Build invalid
            // wire input from a valid native document to exercise server rejection.
            let extra = snapshot.workspaces.pop().unwrap();
            let mut wire: Value =
                serde_json::from_slice(&SessionDocument::new(snapshot).unwrap().to_json().unwrap())
                    .unwrap();
            wire["snapshot"]["workspaces"]
                .as_array_mut()
                .unwrap()
                .push(serde_json::to_value(extra).unwrap());
            serde_json::to_vec(&wire).unwrap()
        } else {
            SessionDocument::new(snapshot).unwrap().to_json().unwrap()
        };
        let path = state.join("session.json");
        std::fs::write(&path, &bytes).unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600)).unwrap();
        if count == 65 {
            assert!(matches!(
                Server::start(temp.config()).await,
                Err(sodashitsu_server::runtime::Error::InvalidState)
            ));
            assert!(!state.join("auth.json").exists());
        } else {
            let mut server = Server::start(temp.config()).await.unwrap();
            let cookie = login(&mut server).await;
            assert_eq!(
                client()
                    .post(format!("{}/api/v1/workspaces", server.url()))
                    .header("cookie", &cookie)
                    .json(&json!({"cwd":"/tmp","shell":"/bin/sh"}))
                    .send()
                    .await
                    .unwrap()
                    .status(),
                429
            );
            server.shutdown().await.unwrap();
        }
        assert_eq!(std::fs::read(path).unwrap(), bytes);
    }
}
