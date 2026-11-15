#![cfg(all(feature = "runtime", target_os = "linux"))]
use futures_util::StreamExt;
use reqwest::{Client, StatusCode};
use serde_json::{Value, json};
use sodashitsu_domain::{Edit, SessionDocument, Workspace};
use sodashitsu_server::runtime::{Config, Server, ServerHandle};
use std::{path::PathBuf, time::Duration};
use tokio_tungstenite::tungstenite::client::IntoClientRequest;
struct Temp(PathBuf);
impl Temp {
    fn new() -> Self {
        use std::os::unix::fs::DirBuilderExt;
        let path = std::env::temp_dir().join(format!(
            "soda-topology-http-{}",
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
        let path = self.0.join("terminal.py");
        std::fs::write(&path, "#!/usr/bin/python3\nimport os,tty\ntty.setraw(0)\nos.write(1,b'\\x1b]2;ready\\x07')\nwhile True:\n data=os.read(0,8192)\n if not data:break\n while data:data=data[os.write(1,data):]\n").unwrap();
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
async fn edit_response(server: &ServerHandle, cookie: &str, body: Value) -> reqwest::Response {
    client()
        .post(format!("{}/api/v1/workspace-operations", server.url()))
        .header("cookie", cookie)
        .json(&body)
        .send()
        .await
        .unwrap()
}
async fn edit(server: &ServerHandle, cookie: &str, body: Value) -> Value {
    let response = edit_response(server, cookie, body).await;
    assert_eq!(response.status(), 200);
    response.json().await.unwrap()
}
async fn create(server: &ServerHandle, cookie: &str, temp: &Temp, shell: &str) -> Value {
    let response = client()
        .post(format!("{}/api/v1/workspaces", server.url()))
        .header("cookie", cookie)
        .json(&json!({"cwd":temp.0,"shell":shell}))
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), 201);
    response.json().await.unwrap()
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
    let welcome: Value =
        serde_json::from_str(&socket.next().await.unwrap().unwrap().into_text().unwrap()).unwrap();
    assert_eq!(welcome["event"], "welcome");
    (socket, welcome["connection_id"].as_str().unwrap().into())
}
async fn notified(socket: &mut Socket, expected: &Value) {
    tokio::time::timeout(Duration::from_secs(3), async {
        loop {
            let frame = socket.next().await.unwrap().unwrap();
            if let Ok(text) = frame.into_text() {
                let v: Value = serde_json::from_str(&text).unwrap();
                if v["event"] == "state_changed" && &v["state"] == expected {
                    return;
                }
            }
        }
    })
    .await
    .unwrap();
}
async fn title(server: &ServerHandle, cookie: &str, pane: &Value, expected: &str) -> Value {
    tokio::time::timeout(Duration::from_secs(3), async {
        loop {
            let info = get(
                server,
                cookie,
                &format!("/api/v1/panes/{}", pane.as_str().unwrap()),
            )
            .await;
            if info["terminal"]["title"] == expected {
                return info;
            }
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    })
    .await
    .unwrap()
}
async fn input(server: &ServerHandle, cookie: &str, connection: &str, pane: &Value, text: &[u8]) {
    let pane = pane.as_str().unwrap();
    let status = get(server, cookie, &format!("/api/v1/panes/{pane}/status")).await;
    let response = client()
        .post(format!("{}/api/v1/panes/{pane}/input", server.url()))
        .header("cookie", cookie)
        .header("soda-connection-id", connection)
        .header("soda-run-id", status["run_id"].as_str().unwrap())
        .header("content-type", "application/octet-stream")
        .body(text.to_vec())
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), 202);
}
fn dead(pid: &Value) -> bool {
    !PathBuf::from(format!("/proc/{}", pid.as_u64().unwrap())).exists()
}
fn doc(temp: &Temp) -> Value {
    serde_json::from_slice(&std::fs::read(temp.config().state_dir.join("session.json")).unwrap())
        .unwrap()
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn actual_topology_io_notifications_reap_and_current_restart() {
    let temp = Temp::new();
    let shell = temp.program();
    let mut server = Server::start(temp.config()).await.unwrap();
    let cookie = login(&mut server).await;
    let (mut socket, connection) = connect(&server, &cookie).await;
    let first = create(&server, &cookie, &temp, &shell).await;
    let (wid, t1, p1) = (&first["workspace_id"], &first["tab_id"], &first["pane_id"]);
    let i1 = title(&server, &cookie, p1, "ready").await;
    let s1 = edit(&server,&cookie,json!({"op":"split_pane","pane_id":p1,"direction":"right","ratio":0.4,"cwd":temp.0,"shell":shell})).await;
    let p2 = &s1["pane_id"];
    let i2 = title(&server, &cookie, p2, "ready").await;
    let s2 = edit(&server,&cookie,json!({"op":"split_pane","pane_id":p2,"direction":"down","ratio":0.6,"cwd":temp.0,"shell":shell})).await;
    let p3 = &s2["pane_id"];
    let i3 = title(&server, &cookie, p3, "ready").await;
    for (p, text) in [(p1, "one"), (p2, "two"), (p3, "three")] {
        input(
            &server,
            &cookie,
            &connection,
            p,
            format!("\x1b]2;{text}\x07").as_bytes(),
        )
        .await;
        title(&server, &cookie, p, text).await;
    }
    let tab = edit(
        &server,
        &cookie,
        json!({"op":"add_tab","workspace_id":wid,"cwd":temp.0,"shell":shell}),
    )
    .await;
    let t2 = &tab["tab_id"];
    let p4 = &tab["pane_id"];
    let i4 = title(&server, &cookie, p4, "ready").await;
    edit(
        &server,
        &cookie,
        json!({"op":"rename_tab","tab_id":t1,"label":"作業😀"}),
    )
    .await;
    edit(
        &server,
        &cookie,
        json!({"op":"rename_pane","pane_id":p3,"label":"端末"}),
    )
    .await;
    edit(
        &server,
        &cookie,
        json!({"op":"move_tab","tab_id":t2,"before_id":t1}),
    )
    .await;
    edit(
        &server,
        &cookie,
        json!({"op":"resize_split","split_id":s1["split_id"],"ratio":0.7}),
    )
    .await;
    edit(
        &server,
        &cookie,
        json!({"op":"zoom_pane","pane_id":p3,"enabled":true}),
    )
    .await;
    edit(&server, &cookie, json!({"op":"focus_pane","pane_id":p1})).await;
    let state = get(&server, &cookie, "/api/v1/state").await;
    assert_eq!(state["snapshot"]["workspaces"][0]["tabs"][0]["id"], *t2);
    assert_eq!(
        state["snapshot"]["workspaces"][0]["tabs"][1]["label"],
        "作業😀"
    );
    assert_eq!(
        state["snapshot"]["workspaces"][0]["tabs"][1]["zoomed_pane_id"],
        Value::Null
    );
    assert_eq!(state["snapshot"]["focus"]["pane_id"], *p1);
    assert_eq!(state, doc(&temp));
    notified(&mut socket, &state).await;
    edit(&server, &cookie, json!({"op":"close_pane","pane_id":p2})).await;
    assert!(dead(&i2["pid"]));
    assert!(!dead(&i1["pid"]));
    assert!(!dead(&i3["pid"]));
    let state = get(&server, &cookie, "/api/v1/state").await;
    let layout = &state["snapshot"]["workspaces"][0]["tabs"][1]["layout"];
    assert_eq!(layout["id"], s1["split_id"]);
    assert_eq!(layout["ratio"], 0.7);
    assert_eq!(layout["second"]["pane_id"], *p3);
    edit(
        &server,
        &cookie,
        json!({"op":"close_tab","tab_id":t2,"expected_pane_ids":null}),
    )
    .await;
    assert!(dead(&i4["pid"]));
    let saved = get(&server, &cookie, "/api/v1/state").await;
    assert_eq!(saved["snapshot"]["focus"]["pane_id"], *p1);
    assert_eq!(saved, doc(&temp));
    notified(&mut socket, &saved).await;
    drop(socket);
    assert!(server.shutdown().await.unwrap().complete);
    assert!(dead(&i1["pid"]));
    assert!(dead(&i3["pid"]));
    let server = Server::start(temp.config()).await.unwrap();
    assert_eq!(get(&server, &cookie, "/api/v1/state").await, saved);
    for p in [p1, p3] {
        assert_eq!(
            get(
                &server,
                &cookie,
                &format!("/api/v1/panes/{}/status", p.as_str().unwrap())
            )
            .await["status"],
            "not_running"
        );
    }
    let response = client()
        .post(format!(
            "{}/api/v1/panes/{}/start",
            server.url(),
            p1.as_str().unwrap()
        ))
        .header("cookie", &cookie)
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), 200);
    let running = title(&server, &cookie, p1, "ready").await;
    assert_ne!(running["run_id"], i1["run_id"]);
    edit(
        &server,
        &cookie,
        json!({"op":"close_tab","tab_id":t1,"expected_pane_ids":null}),
    )
    .await;
    assert!(dead(&running["pid"]));
    let empty = get(&server, &cookie, "/api/v1/state").await;
    assert_eq!(empty["snapshot"]["workspaces"], json!([]));
    assert!(empty["snapshot"]["focus"].is_null());
    assert!(server.shutdown().await.unwrap().complete);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn strict_authenticated_intents_fail_before_topology_or_process_changes() {
    let temp = Temp::new();
    let shell = temp.program();
    let mut server = Server::start(temp.config()).await.unwrap();
    let cookie = login(&mut server).await;
    let first = create(&server, &cookie, &temp, &shell).await;
    let pane = &first["pane_id"];
    let info = title(&server, &cookie, pane, "ready").await;
    let before = doc(&temp);
    let base = json!({"op":"split_pane","pane_id":pane,"direction":"right","ratio":0.5,"cwd":temp.0,"shell":shell});
    assert_eq!(edit_response(&server, "", base.clone()).await.status(), 401);
    for (field, value) in [
        ("ratio", json!(0)),
        ("ratio", json!(1)),
        ("ratio", json!("0.5")),
        ("direction", json!("left")),
        ("pane_id", json!(pane.as_str().unwrap().to_uppercase())),
        ("pane_id", json!("00000000-0000-0000-0000-000000000000")),
        ("shell", json!("sh")),
        ("cwd", json!("relative")),
        ("extra", json!(true)),
    ] {
        let mut bad = base.clone();
        bad[field] = value;
        assert_eq!(
            edit_response(&server, &cookie, bad).await.status(),
            400,
            "{field}"
        );
    }
    let mut bad = base.clone();
    bad["shell"] = json!(temp.0.join("missing-program"));
    assert_eq!(edit_response(&server, &cookie, bad).await.status(), 503);
    let mut missing = base.clone();
    missing["pane_id"] = json!(sodashitsu_domain::new_id().unwrap());
    assert_eq!(edit_response(&server, &cookie, missing).await.status(), 404);
    let response = client()
        .post(format!("{}/api/v1/workspace-operations", server.url()))
        .header("cookie", &cookie)
        .header("origin", "http://invalid.example")
        .json(&base)
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::FORBIDDEN);
    let response = client()
        .post(format!("{}/api/v1/workspace-operations", server.url()))
        .header("cookie", &cookie)
        .header("content-type", "application/json")
        .body("x".repeat(8193))
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), 413);
    assert_eq!(doc(&temp), before);
    assert_eq!(get(&server, &cookie, "/api/v1/state").await, before);
    assert!(!dead(&info["pid"]));
    // Two simultaneous additions operate on the latest actor state; neither replaces the other.
    let make =
        json!({"op":"add_tab","workspace_id":first["workspace_id"],"cwd":temp.0,"shell":shell});
    let (a, b) = tokio::join!(
        edit(&server, &cookie, make.clone()),
        edit(&server, &cookie, make)
    );
    assert_ne!(a["pane_id"], b["pane_id"]);
    assert_eq!(
        get(&server, &cookie, "/api/v1/state").await["snapshot"]["workspaces"][0]["tabs"]
            .as_array()
            .unwrap()
            .len(),
        3
    );
    assert!(server.shutdown().await.unwrap().complete);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn full_configured_capacity_rejects_new_process_before_spawn() {
    let temp = Temp::new();
    let mut server = Server::start(temp.config()).await.unwrap();
    let cookie = login(&mut server).await;
    assert!(server.shutdown().await.unwrap().complete);
    let w = Workspace::single(temp.0.to_str().unwrap().into(), "/bin/cat".into()).unwrap();
    let mut s = sodashitsu_domain::Snapshot::empty(0);
    let wid = w.id;
    let pane_id = w.tabs[0].panes[0].id;
    s.workspaces.push(w);
    let mut current = SessionDocument::new(s).unwrap();
    // Balanced additions avoid confusing layout-depth rejection with runtime capacity.
    for _ in 1..64 {
        current = current
            .plan(
                Edit::AddTab {
                    workspace_id: wid,
                    cwd: temp.0.to_str().unwrap().into(),
                    shell: "/bin/cat".into(),
                },
                0,
            )
            .unwrap()
            .document;
    }
    std::fs::write(
        temp.config().state_dir.join("session.json"),
        current.to_json().unwrap(),
    )
    .unwrap();
    let server = Server::start(temp.config()).await.unwrap();
    let before = doc(&temp);
    for body in [
        json!({"op":"add_tab","workspace_id":wid,"cwd":temp.0,"shell":"/bin/cat"}),
        json!({"op":"split_pane","pane_id":pane_id,"direction":"right","ratio":0.5,"cwd":temp.0,"shell":"/bin/cat"}),
    ] {
        assert_eq!(edit_response(&server, &cookie, body).await.status(), 429);
    }
    assert_eq!(doc(&temp), before);
    assert_eq!(
        get(&server, &cookie, &format!("/api/v1/panes/{pane_id}/status")).await["status"],
        "not_running"
    );
    // Metadata edits and freeing a configured slot remain possible at the process cap.
    edit(
        &server,
        &cookie,
        json!({"op":"rename_pane","pane_id":pane_id,"label":"configured"}),
    )
    .await;
    edit(
        &server,
        &cookie,
        json!({"op":"close_pane","pane_id":pane_id}),
    )
    .await;
    edit(
        &server,
        &cookie,
        json!({"op":"add_tab","workspace_id":wid,"cwd":temp.0,"shell":"/bin/cat"}),
    )
    .await;
    assert!(server.shutdown().await.unwrap().complete);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn conditional_tab_close_rejects_changed_set_without_stopping_any_pane() {
    let temp = Temp::new();
    let shell = temp.program();
    let mut server = Server::start(temp.config()).await.unwrap();
    let cookie = login(&mut server).await;
    let created = create(&server, &cookie, &temp, &shell).await;
    let p1 = &created["pane_id"];
    let i1 = title(&server, &cookie, p1, "ready").await;
    let split=edit(&server,&cookie,json!({"op":"split_pane","pane_id":p1,"direction":"right","ratio":0.5,"cwd":temp.0,"shell":shell})).await;
    let p2 = &split["pane_id"];
    let i2 = title(&server, &cookie, p2, "ready").await;
    let before = doc(&temp);
    let response = edit_response(
        &server,
        &cookie,
        json!({"op":"close_tab","tab_id":created["tab_id"],"expected_pane_ids":[p1]}),
    )
    .await;
    assert_eq!(response.status(), 409);
    assert_eq!(doc(&temp), before);
    for (pane, info) in [(p1, i1), (p2, i2)] {
        assert!(!dead(&info["pid"]));
        assert_eq!(
            get(
                &server,
                &cookie,
                &format!("/api/v1/panes/{}/status", pane.as_str().unwrap())
            )
            .await["status"],
            "running"
        );
    }
    edit(
        &server,
        &cookie,
        json!({"op":"close_tab","tab_id":created["tab_id"],"expected_pane_ids":[p2,p1]}),
    )
    .await;
    assert_eq!(
        get(&server, &cookie, "/api/v1/state").await["snapshot"]["workspaces"],
        json!([])
    );
    assert!(server.shutdown().await.unwrap().complete);
}
