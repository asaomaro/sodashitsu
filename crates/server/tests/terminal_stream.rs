#![cfg(all(feature = "runtime", target_os = "linux"))]
use futures_util::{SinkExt, StreamExt};
use reqwest::Client;
use serde_json::{Value, json};
use sodashitsu_server::runtime::{Config, Server, ServerHandle};
use std::{
    collections::{HashMap, HashSet},
    path::PathBuf,
    time::Duration,
};
use tokio_tungstenite::{
    MaybeTlsStream, WebSocketStream,
    tungstenite::{Message, client::IntoClientRequest},
};
type Socket = WebSocketStream<MaybeTlsStream<tokio::net::TcpStream>>;
struct Fixture {
    root: Temp,
    server: ServerHandle,
    cookie: String,
    token: String,
    client: Client,
}
impl Fixture {
    async fn new() -> Self {
        use std::os::unix::fs::{DirBuilderExt, PermissionsExt};
        let root = std::env::temp_dir().join(format!(
            "soda-current-stream-{}",
            sodashitsu_domain::new_id().unwrap()
        ));
        std::fs::DirBuilder::new()
            .mode(0o700)
            .create(&root)
            .unwrap();
        let program = root.join("child.py");
        std::fs::write(
            &program,
            r#"#!/usr/bin/python3
import os,tty,time
gate=os.path.join(os.path.dirname(__file__),"hold-start")
while os.path.exists(gate):time.sleep(0.01)
tty.setraw(0)
os.write(1,b'\x1b[31mRED\x1b[0m\x1b]2;stream-ready\x07\xe7\x95')
while True:
 c=os.read(0,1)
 if c==b'C':os.write(1,b'\x8c\r\nCOMPLETE')
 elif c==b'S':os.write(1,b'\x1b[?2026h\r\nSYNC_IDLE')
 elif c==b'A':os.write(1,b'\x1b[?1049h\x1b[38;2;1;2;3mALT\x1b[?2004h')
 elif c==b'N':os.write(1,b'\x1b[?1049l\r\nNORMAL_AGAIN')
 elif c==b'R':os.write(1,b'\x1b[6n')
 elif c==b'\xff':os.write(1,b'\r\nRAW_FF')
 elif c==b'E':os.write(1,b'\x1b[?2026h\r\nFINAL_STREAM_EOF');break
 else:os.write(1,b'\r\nINPUT_'+c)
"#,
        )
        .unwrap();
        std::fs::set_permissions(program, std::fs::Permissions::from_mode(0o700)).unwrap();
        let mut server = Server::start(Config {
            state_dir: root.join("state"),
            listen: "127.0.0.1:0".parse().unwrap(),
            tls: None,
        })
        .await
        .unwrap();
        let _ = rustls::crypto::ring::default_provider().install_default();
        let client = Client::builder()
            .no_proxy()
            .timeout(Duration::from_secs(6))
            .build()
            .unwrap();
        let token = server.take_initial_token().unwrap().expose().to_owned();
        let response = client
            .post(format!("{}/api/v1/login", server.url()))
            .json(&json!({"token":token}))
            .send()
            .await
            .unwrap();
        assert_eq!(response.status(), 200);
        let cookie = response.headers()["set-cookie"]
            .to_str()
            .unwrap()
            .split(';')
            .next()
            .unwrap()
            .into();
        Self {
            root: Temp(root),
            server,
            cookie,
            token,
            client,
        }
    }
    async fn create(&self) -> (String, String, String) {
        let response=self.client.post(format!("{}/api/v1/workspaces",self.server.url())).header("cookie",&self.cookie)
            .json(&json!({"cwd":self.root.to_str().unwrap(),"shell":self.root.join("child.py").to_str().unwrap()})).send().await.unwrap();
        assert_eq!(response.status(), 201);
        let ids: Value = response.json().await.unwrap();
        let pane = ids["pane_id"].as_str().unwrap().to_owned();
        let info: Value = self
            .client
            .get(format!("{}/api/v1/panes/{pane}", self.server.url()))
            .header("cookie", &self.cookie)
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        (
            pane,
            ids["workspace_id"].as_str().unwrap().into(),
            info["run_id"].as_str().unwrap().into(),
        )
    }
    async fn post(
        &self,
        connection: &str,
        run: &str,
        pane: &str,
        action: &str,
        body: Vec<u8>,
        kind: Option<&str>,
    ) -> reqwest::Response {
        let mut request = self
            .client
            .post(format!(
                "{}/api/v1/panes/{pane}/{action}",
                self.server.url()
            ))
            .header("cookie", &self.cookie)
            .header("soda-connection-id", connection)
            .header("soda-run-id", run)
            .body(body);
        if let Some(kind) = kind {
            request = request.header("content-type", kind);
        }
        request.send().await.unwrap()
    }
    async fn input(&self, client: &Stream, run: &str, pane: &str, bytes: &[u8]) {
        assert_eq!(
            self.post(
                &client.connection,
                run,
                pane,
                "input",
                bytes.into(),
                Some("application/octet-stream")
            )
            .await
            .status(),
            202
        );
    }
}
struct Temp(PathBuf);
impl std::ops::Deref for Temp {
    type Target = std::path::Path;
    fn deref(&self) -> &Self::Target {
        &self.0
    }
}
impl Drop for Temp {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

struct Stream {
    socket: Socket,
    connection: String,
    header: Option<Value>,
    pending: HashMap<String, Value>,
    rows: HashMap<String, Value>,
    state: Option<Value>,
    sequence: Option<String>,
}
impl Stream {
    async fn connect(f: &Fixture) -> Self {
        Self::connect_cookie(f, &f.cookie).await
    }
    async fn connect_cookie(f: &Fixture, cookie: &str) -> Self {
        let mut request = format!("ws://{}/api/v1/ws", f.server.address())
            .into_client_request()
            .unwrap();
        for (key, value) in [
            ("cookie", cookie.to_owned()),
            ("origin", f.server.url()),
            ("sec-websocket-protocol", "soda.v1".into()),
        ] {
            request.headers_mut().insert(key, value.parse().unwrap());
        }
        let (mut socket, _) = tokio_tungstenite::connect_async(request).await.unwrap();
        let welcome: Value =
            serde_json::from_str(&socket.next().await.unwrap().unwrap().into_text().unwrap())
                .unwrap();
        assert_eq!(welcome["event"], "welcome");
        let connection = welcome["connection_id"].as_str().unwrap().into();
        Self {
            socket,
            connection,
            header: None,
            pending: HashMap::new(),
            rows: HashMap::new(),
            state: None,
            sequence: None,
        }
    }
    async fn next(&mut self) -> Value {
        let message = tokio::time::timeout(Duration::from_secs(6), self.socket.next())
            .await
            .expect("stream event timeout")
            .unwrap()
            .unwrap();
        let value: Value = serde_json::from_str(&message.into_text().unwrap()).unwrap();
        match value["event"].as_str() {
            Some("terminal_begin") => {
                assert!(self.header.is_none());
                assert_eq!(value["base_sequence"].as_str(), self.sequence.as_deref());
                self.pending.clear();
                self.header = Some(value.clone());
            }
            Some("terminal_rows") => {
                assert_eq!(self.header.as_ref().unwrap()["sequence"], value["sequence"]);
                for row in value["rows"].as_array().unwrap() {
                    self.pending
                        .insert(row["key"].as_str().unwrap().into(), row.clone());
                }
            }
            Some("terminal_commit") => {
                let header = self.header.take().unwrap();
                assert_eq!(header["sequence"], value["sequence"]);
                let mut keep = HashSet::new();
                for name in ["normal", "alternate"] {
                    for key in header[name]["lines"].as_array().unwrap() {
                        keep.insert(key.as_str().unwrap().to_owned());
                    }
                }
                self.rows.retain(|key, _| keep.contains(key));
                self.rows.extend(self.pending.drain());
                for key in keep {
                    assert!(self.rows.contains_key(&key), "missing snapshot row");
                }
                self.sequence = Some(value["sequence"].as_str().unwrap().into());
                self.state = Some(header);
                self.socket.send(Message::Text(json!({"id":0,"method":"pane_ack","params":{"pane_id":value["pane_id"],"run_id":value["run_id"],"sequence":value["sequence"]}}).to_string().into())).await.unwrap();
            }
            _ => {}
        }
        value
    }
    async fn request(&mut self, id: u32, method: &str, params: Option<Value>) -> Value {
        let mut request = json!({"id":id,"method":method});
        if let Some(params) = params {
            request["params"] = params;
        }
        self.socket
            .send(Message::Text(request.to_string().into()))
            .await
            .unwrap();
        loop {
            let event = self.next().await;
            if event["id"] == id {
                return event;
            }
        }
    }
    async fn subscribe(&mut self, pane: &str, run: &str) {
        let response = self
            .request(
                1,
                "pane_subscribe",
                Some(json!({"pane_id":pane,"run_id":run})),
            )
            .await;
        assert_eq!(response["result"]["subscribed"], true);
    }
    fn text(&self, buffer: &str) -> String {
        let Some(state) = &self.state else {
            return String::new();
        };
        state[buffer]["lines"]
            .as_array()
            .unwrap()
            .iter()
            .map(|key| self.rows[key.as_str().unwrap()]["text"].as_str().unwrap())
            .collect::<Vec<_>>()
            .join("\n")
    }
    async fn until(&mut self, buffer: &str, marker: &str) {
        while !self.text(buffer).contains(marker) {
            self.next().await;
        }
    }
}
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn continuous_native_snapshots_two_observers_partial_utf8_idle_sync_alt_resize_and_eof() {
    let f = Fixture::new().await;
    let mut a = Stream::connect(&f).await;
    let (pane, _workspace, run) = f.create().await;
    a.subscribe(&pane, &run).await;
    a.until("normal", "RED").await;
    let row = a
        .rows
        .values()
        .find(|row| row["text"].as_str().unwrap().contains("RED"))
        .unwrap();
    assert_eq!(
        row["styles"][0]["style"]["foreground"],
        json!({"indexed":1})
    );
    f.input(&a, &run, &pane, b"C").await;
    a.until("normal", "RED界").await;
    a.until("normal", "COMPLETE").await;
    let mut b = Stream::connect(&f).await;
    b.subscribe(&pane, &run).await;
    b.until("normal", "RED界").await;
    f.input(&a, &run, &pane, b"S").await;
    a.until("normal", "SYNC_IDLE").await;
    b.until("normal", "SYNC_IDLE").await;
    f.input(&a, &run, &pane, b"A").await;
    a.until("alternate", "ALT").await;
    assert_eq!(a.state.as_ref().unwrap()["alternate_active"], true);
    assert_eq!(a.state.as_ref().unwrap()["input"]["bracketed_paste"], true);
    let geometry = json!({"cols":23,"rows":6,"pixel_width":207,"pixel_height":102});
    assert_eq!(
        f.post(
            &a.connection,
            &run,
            &pane,
            "resize",
            serde_json::to_vec(&geometry).unwrap(),
            Some("application/json")
        )
        .await
        .status(),
        200
    );
    while a.state.as_ref().unwrap()["cols"] != 23 {
        a.next().await;
    }
    f.input(&a, &run, &pane, b"N").await;
    a.until("normal", "NORMAL_AGAIN").await;
    f.input(&a, &run, &pane, b"E").await;
    loop {
        let event = a.next().await;
        if event["event"] == "terminal_commit" && !event["exit"].is_null() {
            assert_eq!(event["exit"]["leader_reaped"], true);
            break;
        }
    }
    assert!(a.text("normal").contains("FINAL_STREAM_EOF"));
    a.socket.close(None).await.unwrap();
    b.socket.close(None).await.unwrap();
    assert!(f.server.shutdown().await.unwrap().complete);
}
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn reconnect_run_fences_missing_headers_and_revocation_do_not_restart_or_cross_runs() {
    let f = Fixture::new().await;
    let gate = f.root.join("hold-start");
    std::fs::write(&gate, b"hold").unwrap();
    let mut old = Stream::connect(&f).await;
    let (pane, _workspace, run) = f.create().await;
    old.subscribe(&pane, &run).await;
    // Registration and an empty initial snapshot do not mean the program has
    // switched the PTY to raw mode. Deliberately hold startup to exercise that gap.
    let release_start = tokio::spawn(async move {
        tokio::time::sleep(Duration::from_secs(1)).await;
        std::fs::remove_file(gate).unwrap();
    });
    old.until("normal", "RED").await;
    f.input(&old, &run, &pane, b"C").await;
    old.until("normal", "COMPLETE").await;
    release_start.await.unwrap();
    let old_connection = old.connection.clone();
    old.socket.close(None).await.unwrap();
    let mut current = Stream::connect(&f).await;
    assert_ne!(current.connection, old_connection);
    current.subscribe(&pane, &run).await;
    current.until("normal", "COMPLETE").await;
    let response = f
        .client
        .post(format!("{}/api/v1/panes/{pane}/input", f.server.url()))
        .header("cookie", &f.cookie)
        .header("content-type", "application/octet-stream")
        .body("X")
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), 400);
    // Process the close handshake before testing the old connection capability.
    let _ = tokio::time::timeout(Duration::from_secs(2), old.socket.next()).await;
    assert_eq!(
        f.post(
            &old_connection,
            &run,
            &pane,
            "input",
            b"X".to_vec(),
            Some("application/octet-stream")
        )
        .await
        .status(),
        401
    );
    let unrelated = sodashitsu_domain::new_id().unwrap().to_string();
    assert_eq!(
        f.post(
            &current.connection,
            &unrelated,
            &pane,
            "input",
            b"X".to_vec(),
            Some("application/octet-stream")
        )
        .await
        .status(),
        409
    );
    assert_eq!(
        f.post(&current.connection, &run, &pane, "stop", vec![], None)
            .await
            .status(),
        200
    );
    let response = f
        .client
        .post(format!("{}/api/v1/panes/{pane}/start", f.server.url()))
        .header("cookie", &f.cookie)
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), 200);
    assert_eq!(
        f.post(
            &current.connection,
            &run,
            &pane,
            "input",
            b"X".to_vec(),
            Some("application/octet-stream")
        )
        .await
        .status(),
        409
    );
    let reply = current
        .request(
            2,
            "pane_subscribe",
            Some(json!({"pane_id":pane,"run_id":run})),
        )
        .await;
    assert_eq!(reply["error"]["code"], "run_changed");
    let response = f
        .client
        .post(format!("{}/api/v1/logout", f.server.url()))
        .header("cookie", &f.cookie)
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), 200);
    let closed = tokio::time::timeout(Duration::from_secs(3), current.socket.next())
        .await
        .unwrap();
    assert!(matches!(closed, None | Some(Ok(Message::Close(_)))));
    assert!(f.server.shutdown().await.unwrap().complete);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn client_close_handshake_is_completed_before_connection_capability_is_released() {
    let f = Fixture::new().await;
    let mut client = Stream::connect(&f).await;
    client.socket.close(None).await.unwrap();
    let closed = tokio::time::timeout(Duration::from_secs(2), client.socket.next()).await;
    let complete = matches!(closed, Ok(Some(Ok(Message::Close(_)))));
    let shutdown = f.server.shutdown().await.unwrap();
    assert!(shutdown.complete);
    assert!(
        complete,
        "server did not complete websocket close handshake: {closed:?}"
    );
}
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn unacknowledged_display_is_bounded_and_closed_while_another_client_and_pty_continue() {
    let f = Fixture::new().await;
    let (pane, _workspace, run) = f.create().await;
    let mut fast = Stream::connect(&f).await;
    fast.subscribe(&pane, &run).await;
    fast.until("normal", "RED").await;
    let mut slow = Stream::connect(&f).await;
    slow.socket
        .send(Message::Text(
            json!({"id":1,"method":"pane_subscribe","params":{"pane_id":pane,"run_id":run}})
                .to_string()
                .into(),
        ))
        .await
        .unwrap();
    let mut commits = 0;
    loop {
        let frame = slow
            .socket
            .next()
            .await
            .unwrap()
            .unwrap()
            .into_text()
            .unwrap();
        let event: Value = serde_json::from_str(&frame).unwrap();
        if event["event"] == "terminal_commit" {
            commits += 1;
        }
        if event["id"] == 1 {
            break;
        }
    }
    // This client receives TCP data but deliberately does not acknowledge display application.
    f.input(&fast, &run, &pane, b"C").await;
    fast.until("normal", "COMPLETE").await;
    let closed = tokio::time::timeout(Duration::from_secs(4), async {
        loop {
            match slow.socket.next().await {
                Some(Ok(Message::Close(close))) => break close.unwrap().code,
                Some(Ok(Message::Text(text))) => {
                    let event: Value = serde_json::from_str(&text).unwrap();
                    if event["event"] == "terminal_commit" {
                        commits += 1;
                    }
                }
                value => panic!("unexpected slow stream result: {value:?}"),
            }
        }
    })
    .await
    .unwrap();
    assert_eq!(u16::from(closed), 1013);
    assert_eq!(commits, 1);
    f.input(&fast, &run, &pane, b"Q").await;
    fast.until("normal", "INPUT_Q").await;
    assert!(f.server.shutdown().await.unwrap().complete);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn native_restart_keeps_uuid_but_rejects_old_connection_and_run_without_adopting_a_child() {
    let mut f = Fixture::new().await;
    let (pane, _workspace, run) = f.create().await;
    let mut old = Stream::connect(&f).await;
    old.subscribe(&pane, &run).await;
    old.until("normal", "RED").await;
    f.input(&old, &run, &pane, b"C").await;
    old.until("normal", "COMPLETE").await;
    assert!(f.server.shutdown().await.unwrap().complete);
    f.server = Server::start(Config {
        state_dir: f.root.join("state"),
        listen: "127.0.0.1:0".parse().unwrap(),
        tls: None,
    })
    .await
    .unwrap();
    assert!(f.server.take_initial_token().is_none());
    let status: Value = f
        .client
        .get(format!("{}/api/v1/panes/{pane}/status", f.server.url()))
        .header("cookie", &f.cookie)
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(status["pane_id"], pane);
    assert_eq!(status["status"], "not_running");
    assert!(status["run_id"].is_null());
    assert_eq!(
        f.post(
            &old.connection,
            &run,
            &pane,
            "input",
            b"X".to_vec(),
            Some("application/octet-stream")
        )
        .await
        .status(),
        401
    );
    let mut current = Stream::connect(&f).await;
    assert_eq!(
        current
            .request(
                2,
                "pane_subscribe",
                Some(json!({"pane_id":pane,"run_id":run}))
            )
            .await["error"]["code"],
        "run_changed"
    );
    // Hold the replacement child before tty.setraw to exercise the readiness boundary.
    let gate = f.root.join("hold-start");
    std::fs::write(&gate, b"").unwrap();
    let release = tokio::spawn(async move {
        tokio::time::sleep(Duration::from_millis(500)).await;
        std::fs::remove_file(gate).unwrap();
    });
    assert_eq!(
        f.client
            .post(format!("{}/api/v1/panes/{pane}/start", f.server.url()))
            .header("cookie", &f.cookie)
            .send()
            .await
            .unwrap()
            .status(),
        200
    );
    let status: Value = f
        .client
        .get(format!("{}/api/v1/panes/{pane}/status", f.server.url()))
        .header("cookie", &f.cookie)
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    let new_run = status["run_id"].as_str().unwrap();
    assert_ne!(new_run, run);
    assert_eq!(
        f.post(
            &current.connection,
            &run,
            &pane,
            "input",
            b"X".to_vec(),
            Some("application/octet-stream")
        )
        .await
        .status(),
        409
    );
    current.subscribe(&pane, new_run).await;
    // A subscription may precede the child's tty.setraw, which flushes queued input.
    current.until("normal", "RED").await;
    f.input(&current, new_run, &pane, b"C").await;
    current.until("normal", "COMPLETE").await;
    release.await.unwrap();
    assert!(f.server.shutdown().await.unwrap().complete);
}
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_valid_session_cannot_use_another_sessions_live_connection_capability() {
    let f = Fixture::new().await;
    let (pane, _workspace, run) = f.create().await;
    let own = Stream::connect(&f).await;
    let login = f
        .client
        .post(format!("{}/api/v1/login", f.server.url()))
        .json(&json!({"token":f.token}))
        .send()
        .await
        .unwrap();
    assert_eq!(login.status(), 200);
    let other = login.headers()["set-cookie"]
        .to_str()
        .unwrap()
        .split(';')
        .next()
        .unwrap()
        .to_owned();
    assert_ne!(other, f.cookie);
    let other_client = Stream::connect_cookie(&f, &other).await;
    for (cookie, connection) in [
        (&other, &own.connection),
        (&f.cookie, &other_client.connection),
    ] {
        let result = f
            .client
            .post(format!("{}/api/v1/panes/{pane}/input", f.server.url()))
            .header("cookie", cookie)
            .header("soda-connection-id", connection)
            .header("soda-run-id", &run)
            .header("content-type", "application/octet-stream")
            .body("X")
            .send()
            .await
            .unwrap();
        assert_eq!(result.status(), 401);
    }
    f.input(&own, &run, &pane, b"C").await;
    assert!(f.server.shutdown().await.unwrap().complete);
}
async fn raw_request(socket: &mut Socket, id: u32, method: &str, params: Value) -> Value {
    raw_request_observing(socket, id, method, params, &mut HashSet::new()).await
}
async fn raw_request_observing(
    socket: &mut Socket,
    id: u32,
    method: &str,
    params: Value,
    committed: &mut HashSet<String>,
) -> Value {
    socket
        .send(Message::Text(
            json!({"id":id,"method":method,"params":params})
                .to_string()
                .into(),
        ))
        .await
        .unwrap();
    loop {
        let text = tokio::time::timeout(Duration::from_secs(5), socket.next())
            .await
            .unwrap()
            .unwrap()
            .unwrap()
            .into_text()
            .unwrap();
        let event: Value = serde_json::from_str(&text).unwrap();
        if event["event"] == "terminal_commit" {
            committed.insert(event["pane_id"].as_str().unwrap().to_owned());
            socket.send(Message::Text(json!({"id":0,"method":"pane_ack","params":{"pane_id":event["pane_id"],"run_id":event["run_id"],"sequence":event["sequence"]}}).to_string().into())).await.unwrap();
        }
        if event["id"] == id {
            return event;
        }
    }
}
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn subscription_capacity_unsubscribe_and_future_ack_are_explicit_and_do_not_stop_children() {
    let f = Fixture::new().await;
    let mut client = Stream::connect(&f).await;
    let mut panes = Vec::new();
    for _ in 0..64 {
        panes.push(f.create().await);
    }
    let mut committed = HashSet::new();
    for (index, (pane, _workspace, run)) in panes.iter().enumerate() {
        tokio::time::sleep(Duration::from_millis(80)).await;
        let response = raw_request_observing(
            &mut client.socket,
            10 + index as u32,
            "pane_subscribe",
            json!({"pane_id":pane,"run_id":run}),
            &mut committed,
        )
        .await;
        assert_eq!(
            response["result"]["subscribed"], true,
            "pane {index}: {response}"
        );
    }
    tokio::time::sleep(Duration::from_millis(80)).await;
    let overflow = raw_request_observing(&mut client.socket, 90, "pane_subscribe",
        json!({"pane_id":sodashitsu_domain::new_id().unwrap(),"run_id":sodashitsu_domain::new_id().unwrap()}), &mut committed).await;
    assert_eq!(overflow["error"]["code"], "capacity");
    // All 64 initial transactions, including the old 8/9 boundary, really reached
    // this observer and were ACKed before a connection-wide rendering backlog grew.
    assert_eq!(committed.len(), 64);
    tokio::time::sleep(Duration::from_millis(80)).await;
    let removed = raw_request(
        &mut client.socket,
        30,
        "pane_unsubscribe",
        json!({"pane_id":panes[0].0}),
    )
    .await;
    assert_eq!(removed["result"]["unsubscribed"], true);
    tokio::time::sleep(Duration::from_millis(80)).await;
    let subscribed = raw_request(
        &mut client.socket,
        91,
        "pane_subscribe",
        json!({"pane_id":panes[0].0,"run_id":panes[0].2}),
    )
    .await;
    assert_eq!(subscribed["result"]["subscribed"], true);
    client.socket.send(Message::Text(json!({"id":0,"method":"pane_ack","params":{"pane_id":panes[8].0,"run_id":panes[8].2,"sequence":"18446744073709551615"}}).to_string().into())).await.unwrap();
    let closed = tokio::time::timeout(Duration::from_secs(3), async {
        loop {
            match client.socket.next().await {
                Some(Ok(Message::Close(close))) => break close.unwrap().code,
                Some(Ok(Message::Text(_))) => {}
                value => panic!("unexpected ACK close result: {value:?}"),
            }
        }
    })
    .await
    .unwrap();
    assert_eq!(u16::from(closed), 1008);
    let survivor = Stream::connect(&f).await;
    f.input(&survivor, &panes[8].2, &panes[8].0, b"C").await;
    assert!(f.server.shutdown().await.unwrap().complete);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn current_ws_input_uses_the_live_connection_and_native_run_and_rejects_bad_payloads() {
    use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
    let f = Fixture::new().await;
    let (pane, _workspace, run) = f.create().await;
    let mut client = Stream::connect(&f).await;
    client.subscribe(&pane, &run).await;
    client.until("normal", "RED").await;
    let reply = client
        .request(
            4,
            "pane_input",
            Some(json!({"pane_id":pane,"run_id":run,"data_base64":URL_SAFE_NO_PAD.encode(b"C")})),
        )
        .await;
    assert_eq!(reply["result"]["accepted_bytes"], 1);
    client.until("normal", "COMPLETE").await;
    assert_eq!(
        client.state.as_ref().unwrap()["host_palette"]["foreground"],
        json!([248, 248, 242])
    );
    assert_eq!(
        client.state.as_ref().unwrap()["limits"]["allocated_cells"],
        2_000_000
    );
    assert_eq!(client.state.as_ref().unwrap()["limits"]["scrollback"], 5000);
    for (index, bad) in ["", "A", "Qw==", "Qw\n"].iter().enumerate() {
        let reply = client
            .request(
                10 + index as u32,
                "pane_input",
                Some(json!({"pane_id":pane,"run_id":run,"data_base64":bad})),
            )
            .await;
        assert_eq!(reply["error"]["code"], "invalid_request");
    }
    let wrong = sodashitsu_domain::new_id().unwrap();
    let reply = client
        .request(
            20,
            "pane_input",
            Some(json!({"pane_id":pane,"run_id":wrong,"data_base64":"UQ"})),
        )
        .await;
    assert_eq!(reply["error"]["code"], "run_changed");
    let reply = client
        .request(
            21,
            "pane_input",
            Some(json!({"pane_id":pane,"run_id":run,"data_base64":URL_SAFE_NO_PAD.encode(b"Q")})),
        )
        .await;
    assert_eq!(reply["result"]["accepted_bytes"], 1);
    client.until("normal", "INPUT_Q").await;
    let binary = client
        .request(
            22,
            "pane_input",
            Some(json!({"pane_id":pane,"run_id":run,"data_base64":"_w"})),
        )
        .await;
    assert_eq!(binary["result"]["accepted_bytes"], 1);
    client.until("normal", "RAW_FF").await;
    client
        .request(23, "pane_unsubscribe", Some(json!({"pane_id":pane})))
        .await;
    let maximum=client.request(24,"pane_input",Some(json!({"pane_id":pane,"run_id":run,"data_base64":URL_SAFE_NO_PAD.encode(vec![b'x';8192])}))).await;
    assert_eq!(maximum["result"]["accepted_bytes"], 8192);
    let over=client.request(25,"pane_input",Some(json!({"pane_id":pane,"run_id":run,"data_base64":URL_SAFE_NO_PAD.encode(vec![b'x';8193])}))).await;
    assert_eq!(over["error"]["code"], "invalid_request");
    // Repeated key events use the separate bounded input window, not the 20/s query window.
    for id in 100..132 {
        let key = client
            .request(
                id,
                "pane_input",
                Some(json!({"pane_id":pane,"run_id":run,"data_base64":"eA"})),
            )
            .await;
        assert_eq!(key["result"]["accepted_bytes"], 1);
    }
    assert!(f.server.shutdown().await.unwrap().complete);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn current_ws_controls_keep_their_small_limit_when_raw_input_has_a_larger_frame_budget() {
    let f = Fixture::new().await;
    let mut client = Stream::connect(&f).await;
    client
        .socket
        .send(Message::Text(
            json!({"id":1,"method":"ping","params":"x".repeat(2048)})
                .to_string()
                .into(),
        ))
        .await
        .unwrap();
    let closed = tokio::time::timeout(Duration::from_secs(2), client.socket.next())
        .await
        .unwrap();
    let expected =
        matches!(closed,Some(Ok(Message::Close(Some(ref close)))) if u16::from(close.code)==1008);
    let complete = f.server.shutdown().await.unwrap().complete;
    assert!(expected && complete);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn native_tui_transport_observes_live_pty_and_releases_only_its_authentication() {
    native_tui_transport_case(false).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "traverses the real 60-second socket inactivity deadline"]
async fn native_tui_transport_keeps_the_same_idle_run_past_the_lease() {
    native_tui_transport_case(true).await;
}

async fn native_tui_transport_case(check_idle_lease: bool) {
    use sodashitsu_tui::{
        connection::{Connection, Endpoint, Error as ConnectionError},
        projection::Projection,
        screen::{CursorMode, Size, paint},
    };

    async fn next_frame(viewer: &mut Connection, projection: &mut Projection) -> (u64, String) {
        tokio::time::timeout(Duration::from_secs(6), async {
            loop {
                let frame = viewer.reader.next().await.unwrap();
                if let Some(snapshot) = projection.receive(frame.as_bytes()).unwrap() {
                    let painted = paint(
                        snapshot,
                        Size {
                            columns: 132,
                            rows: 44,
                        },
                        "viewer",
                        CursorMode::Terminal,
                    )
                    .unwrap();
                    break (snapshot.sequence(), painted);
                }
            }
        })
        .await
        .expect("current terminal frame")
    }

    let f = Fixture::new().await;
    let (pane, workspace, run) = f.create().await;
    let pane_id = pane.parse().unwrap();
    let endpoint = Endpoint::parse(&f.server.url()).unwrap();
    assert!(matches!(
        endpoint.connect(pane_id, &"A".repeat(43)).await,
        Err(ConnectionError::Unauthorized)
    ));
    let mut operator = Stream::connect(&f).await;
    operator.subscribe(&pane, &run).await;
    operator.until("normal", "RED").await;

    let response = f
        .client
        .post(format!("{}/api/v1/login", f.server.url()))
        .json(&json!({"token": f.token}))
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), 200);
    let cookie = response.headers()["set-cookie"]
        .to_str()
        .unwrap()
        .split(';')
        .next()
        .unwrap();
    let session = cookie.strip_prefix("soda_rust_session=").unwrap();
    let mut viewer = endpoint.connect(pane_id, session).await.unwrap();
    assert_eq!(viewer.workspace_id.to_string(), workspace);
    assert_eq!(viewer.target.pane_id, pane_id);
    assert_eq!(viewer.target.run_id.to_string(), run);

    let mut projection = Projection::new(viewer.target);
    let (first, display) = next_frame(&mut viewer, &mut projection).await;
    assert!(display.contains("RED"), "{display:?}");
    f.input(&operator, &run, &pane, b"C").await;
    operator.until("normal", "COMPLETE").await;
    // The actual producer will not start another transaction for this viewer
    // while its first frame awaits acknowledgment.
    assert!(
        tokio::time::timeout(Duration::from_millis(150), viewer.reader.next())
            .await
            .is_err()
    );
    viewer.writer.ack(first).await.unwrap();
    assert_eq!(
        viewer.writer.ack(first).await,
        Err(ConnectionError::Protocol)
    );
    let (next, display) = next_frame(&mut viewer, &mut projection).await;
    assert!(next > first);
    assert!(display.contains("COMPLETE"));
    viewer.writer.ack(next).await.unwrap();
    if check_idle_lease {
        let mut silent = endpoint.connect(pane_id, session).await.unwrap();
        let mut silent_projection = Projection::new(silent.target);
        let (silent_first, _) = next_frame(&mut silent, &mut silent_projection).await;
        silent.writer.ack(silent_first).await.unwrap();
        let before = tokio::time::Instant::now();
        for _ in 0..3 {
            tokio::time::sleep(sodashitsu_tui::connection::KEEPALIVE_INTERVAL).await;
            viewer.writer.keepalive().await.unwrap();
        }
        tokio::time::sleep(Duration::from_secs(1)).await;
        assert!(before.elapsed() > Duration::from_secs(60));
        assert!(matches!(
            tokio::time::timeout(Duration::from_secs(6), silent.reader.next())
                .await
                .unwrap(),
            Err(ConnectionError::Transport)
        ));
        // The operator's deliberately idle connection has its own lease.
        operator = Stream::connect(&f).await;
        operator.subscribe(&pane, &run).await;
        operator.until("normal", "COMPLETE").await;
        f.input(&operator, &run, &pane, b"I").await;
        let (after_idle, display) = next_frame(&mut viewer, &mut projection).await;
        assert!(after_idle > next);
        assert!(display.contains("INPUT_I"));
        viewer.writer.ack(after_idle).await.unwrap();
    }

    let logout = f
        .client
        .post(format!("{}/api/v1/logout", f.server.url()))
        .header("cookie", cookie)
        .send()
        .await
        .unwrap();
    assert_eq!(logout.status(), 200);
    assert!(matches!(
        tokio::time::timeout(Duration::from_secs(6), viewer.reader.next())
            .await
            .unwrap(),
        Err(ConnectionError::Transport)
    ));
    f.input(&operator, &run, &pane, b"Q").await;
    operator.until("normal", "INPUT_Q").await;
    operator.socket.close(None).await.unwrap();
    assert!(f.server.shutdown().await.unwrap().complete);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn native_tui_transport_rejects_a_replaced_run_and_a_cut_subscription_reply() {
    use axum::{Json, Router, extract::ws, routing::get};
    use sodashitsu_tui::connection::{Endpoint, Error as ConnectionError};
    use std::sync::{Arc, Mutex};
    use tokio::{net::TcpListener, sync::Notify, time::timeout};

    let fixture = Fixture::new().await;
    let (pane, _, _) = fixture.create().await;
    let pane_id = pane.parse().unwrap();
    let operator = Stream::connect(&fixture).await;
    for cut_reply in [false, true] {
        let status: Value = fixture
            .client
            .get(format!(
                "{}/api/v1/panes/{pane}/status",
                fixture.server.url()
            ))
            .header("cookie", &fixture.cookie)
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        let old_run = status["run_id"].as_str().unwrap().to_owned();
        let requested = Arc::new(Notify::new());
        let release = Arc::new(Notify::new());
        let transcript = Arc::new(Mutex::new(Vec::new()));
        let subscription = Arc::new(Mutex::new(None));
        let target = format!("ws://{}/api/v1/ws", fixture.server.address());
        let origin = fixture.server.url();
        let cookie = fixture.cookie.clone();

        let app = Router::new().route(
            &format!("/api/v1/panes/{pane}/status"),
            get({
                let requested = requested.clone();
                let release = release.clone();
                move || {
                    let (requested, release, status) = (requested.clone(), release.clone(), status.clone());
                    async move {
                        requested.notify_one();
                        release.notified().await;
                        Json(status)
                    }
                }
            }),
        ).route("/api/v1/ws", get({
            let transcript = transcript.clone();
            let subscription = subscription.clone();
            move |upgrade: ws::WebSocketUpgrade| {
                let (target, origin, cookie) = (target.clone(), origin.clone(), cookie.clone());
                let (transcript, subscription) = (transcript.clone(), subscription.clone());
                async move {
                    upgrade.protocols(["soda.v1"]).on_upgrade(move |mut browser| async move {
                        let mut request = target.into_client_request().unwrap();
                        for (key, value) in [("cookie", cookie), ("origin", origin), ("sec-websocket-protocol", "soda.v1".into())] {
                            request.headers_mut().insert(key, value.parse().unwrap());
                        }
                        let (mut upstream, _) = tokio_tungstenite::connect_async(request).await.unwrap();
                        loop {
                            tokio::select! {
                                frame = browser.recv() => {
                                    let Some(Ok(ws::Message::Text(text))) = frame else { break; };
                                    let packet: Value = serde_json::from_str(text.as_str()).unwrap();
                                    transcript.lock().unwrap().push(packet);
                                    if upstream.send(Message::Text(text.as_str().into())).await.is_err() { break; }
                                }
                                frame = upstream.next() => {
                                    let Some(Ok(Message::Text(text))) = frame else { break; };
                                    let packet: Value = serde_json::from_str(text.as_str()).unwrap();
                                    if packet["id"] == 2 {
                                        let accepted = packet["result"]["subscribed"] == true;
                                        *subscription.lock().unwrap() = Some(accepted);
                                        if cut_reply { break; }
                                    }
                                    if browser.send(ws::Message::Text(text.as_str().into())).await.is_err() { break; }
                                }
                            }
                        }
                    })
                }
            }
        }));
        let listen = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let proxy_origin = format!("http://{}", listen.local_addr().unwrap());
        let proxy = tokio::spawn(async move {
            let _ = axum::serve(listen, app).await;
        });
        let cookie = fixture
            .cookie
            .strip_prefix("soda_rust_session=")
            .unwrap()
            .to_owned();
        let viewer = tokio::spawn(async move {
            Endpoint::parse(&proxy_origin)
                .unwrap()
                .connect(pane_id, &cookie)
                .await
        });
        timeout(Duration::from_secs(3), requested.notified())
            .await
            .unwrap();

        if !cut_reply {
            assert_eq!(
                fixture
                    .post(
                        &operator.connection,
                        &old_run,
                        &pane,
                        "stop",
                        Vec::new(),
                        None
                    )
                    .await
                    .status(),
                200
            );
            let started = fixture
                .client
                .post(format!(
                    "{}/api/v1/panes/{pane}/start",
                    fixture.server.url()
                ))
                .header("cookie", &fixture.cookie)
                .send()
                .await
                .unwrap();
            assert_eq!(started.status(), 200);
            let new_status: Value = started.json().await.unwrap();
            assert_ne!(new_status["run_id"], old_run);
        }
        release.notify_one();
        let result = timeout(Duration::from_secs(5), viewer)
            .await
            .unwrap()
            .unwrap();
        let expected = if cut_reply {
            ConnectionError::Transport
        } else {
            ConnectionError::PaneUnavailable
        };
        assert_eq!(
            result.err(),
            Some(expected),
            "cut subscribe reply: {cut_reply}"
        );
        assert_eq!(*subscription.lock().unwrap(), Some(cut_reply));
        let requests = transcript.lock().unwrap();
        assert_eq!(requests.len(), 2);
        assert_eq!(requests[0]["method"], "state_read");
        assert_eq!(requests[1]["method"], "pane_subscribe");
        assert_eq!(requests[1]["params"]["run_id"], old_run);
        proxy.abort();
    }
    assert!(fixture.server.shutdown().await.unwrap().complete);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn first_projection_confirmation_requires_the_same_live_subscription_and_sequence() {
    let f = Fixture::new().await;
    let (pane, workspace, run) = f.create().await;
    let mut viewer = Stream::connect(&f).await;
    viewer.subscribe(&pane, &run).await;
    let commit = tokio::time::timeout(Duration::from_secs(3), async {
        loop {
            let message = viewer.socket.next().await.unwrap().unwrap();
            let value: Value = serde_json::from_str(&message.into_text().unwrap()).unwrap();
            if value["event"] == "terminal_commit" {
                break value;
            }
        }
    })
    .await
    .unwrap();
    let params = json!({"pane_id":pane,"run_id":run,"sequence":commit["sequence"]});
    let mut other = Stream::connect(&f).await;
    let outside = raw_request(&mut other.socket, 3, "pane_confirm", params.clone()).await;
    assert_eq!(outside["error"]["code"], "invalid_request");
    let mut wrong = params.clone();
    wrong["sequence"] = json!("0");
    let mismatch = raw_request(&mut viewer.socket, 3, "pane_confirm", wrong).await;
    assert_eq!(mismatch["error"]["code"], "invalid_request");
    let reply = raw_request(&mut viewer.socket, 3, "pane_confirm", params.clone()).await;
    let document =
        sodashitsu_domain::SessionDocument::parse(&reply["result"].to_string().into_bytes())
            .unwrap();
    assert_eq!(document.snapshot().workspaces[0].id.to_string(), workspace);
    viewer
        .socket
        .send(Message::Text(
            json!({"id":0,"method":"pane_ack","params":params})
                .to_string()
                .into(),
        ))
        .await
        .unwrap();
    let old = raw_request(&mut viewer.socket, 4, "pane_confirm", params).await;
    assert_eq!(old["error"]["code"], "invalid_request");
    f.input(&other, &run, &pane, b"C").await;
    assert!(f.server.shutdown().await.unwrap().complete);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn native_tui_input_transport_requires_an_ack_and_writes_to_the_exact_opaque_pty() {
    use sodashitsu_tui::{
        connection::{Endpoint, Error as ConnectionError, IncomingFrame},
        projection::Projection,
    };

    let f = Fixture::new().await;
    let (pane, _, run) = f.create().await;
    let (other_pane, _, other_run) = f.create().await;
    let mut operator = Stream::connect(&f).await;
    operator.subscribe(&pane, &run).await;
    let mut other = Stream::connect(&f).await;
    other.subscribe(&other_pane, &other_run).await;
    other.until("normal", "RED").await;

    let endpoint = Endpoint::parse(&f.server.url()).unwrap();
    let session = f.cookie.strip_prefix("soda_rust_session=").unwrap();
    let mut viewer = endpoint
        .connect(pane.parse().unwrap(), session)
        .await
        .unwrap();
    assert!(matches!(
        viewer.writer.input(b"B").await,
        Err(ConnectionError::InputRejected)
    ));

    let mut projection = Projection::new(viewer.target);
    let first = tokio::time::timeout(Duration::from_secs(5), async {
        loop {
            let text = viewer.reader.next().await.unwrap();
            if let Some(snapshot) = projection.receive(text.as_bytes()).unwrap() {
                break snapshot.sequence();
            }
        }
    })
    .await
    .unwrap();
    viewer.writer.ack(first).await.unwrap();
    assert!(matches!(
        viewer.writer.input(&[42; 8193]).await,
        Err(ConnectionError::InputRejected)
    ));

    let pending = viewer.writer.input(b"\xff").await.unwrap();
    tokio::time::timeout(Duration::from_secs(5), async {
        loop {
            match viewer.reader.next_frame().await.unwrap() {
                IncomingFrame::Reply(text) => break pending.accept(&text).unwrap(),
                IncomingFrame::Terminal(text) => {
                    if let Some(snapshot) = projection.receive(text.as_bytes()).unwrap() {
                        viewer.writer.ack(snapshot.sequence()).await.unwrap();
                    }
                }
            }
        }
    })
    .await
    .unwrap();
    operator.until("normal", "RAW_FF").await;
    assert!(!operator.text("normal").contains("INPUT_B"));
    f.input(&other, &other_run, &other_pane, b"Y").await;
    other.until("normal", "INPUT_Y").await;
    assert!(!other.text("normal").contains("RAW_FF"));
    drop(viewer);
    assert!(f.server.shutdown().await.unwrap().complete);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn native_tui_tab_choice_requires_same_tab_and_exact_fallback_run() {
    use sodashitsu_tui::connection::{Endpoint, Error as ConnectionError};

    async fn edit(fixture: &Fixture, command: Value) -> Value {
        let response = fixture
            .client
            .post(format!(
                "{}/api/v1/workspace-operations",
                fixture.server.url()
            ))
            .header("cookie", &fixture.cookie)
            .json(&command)
            .send()
            .await
            .unwrap();
        assert_eq!(response.status(), 200);
        response.json().await.unwrap()
    }

    let fixture = Fixture::new().await;
    let (pane, workspace, run) = fixture.create().await;
    let cwd = fixture.root.to_str().unwrap();
    let shell = fixture.root.join("child.py");
    let split = edit(
        &fixture,
        json!({
            "op":"split_pane","pane_id":pane,"direction":"down","ratio":0.5,
            "cwd":cwd,"shell":shell
        }),
    )
    .await;
    let another = edit(
        &fixture,
        json!({
            "op":"add_tab","workspace_id":workspace,"cwd":cwd,"shell":shell
        }),
    )
    .await;
    let same_tab_pane = split["pane_id"].as_str().unwrap().parse().unwrap();
    let other_tab_pane = another["pane_id"].as_str().unwrap().parse().unwrap();

    let endpoint = Endpoint::parse(&fixture.server.url()).unwrap();
    let session = fixture.cookie.strip_prefix("soda_rust_session=").unwrap();
    let original = endpoint
        .connect(pane.parse().unwrap(), session)
        .await
        .unwrap();
    let tab = original.tab_scope();
    let other = endpoint.connect(other_tab_pane, session).await.unwrap();
    assert_eq!(original.workspace_id, other.workspace_id);
    assert_ne!(tab, other.tab_scope());
    assert!(matches!(
        endpoint
            .connect_in_tab(other_tab_pane, session, tab, None)
            .await,
        Err(ConnectionError::PaneUnavailable),
    ));

    let next = endpoint
        .connect_in_tab(same_tab_pane, session, tab, None)
        .await
        .unwrap();
    assert_eq!(next.target.pane_id, same_tab_pane);
    assert_eq!(next.tab_scope(), tab);
    assert_ne!(next.target.run_id, original.target.run_id);

    let old_pane = original.target.pane_id;
    let old_run = original.target.run_id;
    assert!(matches!(
        endpoint
            .connect_in_tab(old_pane, session, tab, Some(next.target.run_id))
            .await,
        Err(ConnectionError::PaneUnavailable),
    ));
    let recovered = endpoint
        .connect_in_tab(old_pane, session, tab, Some(old_run))
        .await
        .unwrap();
    assert_eq!(recovered.target, original.target);
    let mut observer = Stream::connect(&fixture).await;
    observer.subscribe(&pane, &run).await;
    fixture.input(&observer, &run, &pane, b"Z").await;
    observer.until("normal", "INPUT_Z").await;
    assert!(fixture.server.shutdown().await.unwrap().complete);
}
