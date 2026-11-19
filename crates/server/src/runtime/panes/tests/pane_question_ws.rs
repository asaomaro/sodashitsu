use super::{
    pane_question_socket::{ask, open_line, read},
    *,
};
use futures_util::{SinkExt, StreamExt};
use std::time::Duration;
use tokio::net::TcpStream;
use tokio_tungstenite::{
    MaybeTlsStream, WebSocketStream,
    tungstenite::{Message, client::IntoClientRequest},
};

const WAIT: Duration = Duration::from_secs(3);
struct Socket {
    ws: WebSocketStream<MaybeTlsStream<TcpStream>>,
    id: String,
    next: u32,
}

impl Socket {
    async fn open(f: &AgentHttpFixture, cookie: &str) -> Self {
        let mut request = format!("ws://{}/api/v1/ws", f.server.address())
            .into_client_request()
            .unwrap();
        for (name, value) in [
            ("cookie", cookie),
            ("origin", f.server.url().as_str()),
            ("sec-websocket-protocol", "soda.v1"),
        ] {
            request.headers_mut().insert(name, value.parse().unwrap());
        }
        let (ws, _) = tokio_tungstenite::connect_async(request).await.unwrap();
        let mut socket = Self {
            ws,
            id: String::new(),
            next: 1,
        };
        let welcome = socket.value().await;
        assert_eq!(welcome["event"], "welcome");
        socket.id = welcome["connection_id"].as_str().unwrap().to_owned();
        socket
    }

    async fn value(&mut self) -> Value {
        let message = tokio::time::timeout(WAIT, self.ws.next())
            .await
            .unwrap()
            .unwrap()
            .unwrap();
        serde_json::from_str(message.to_text().unwrap()).unwrap()
    }

    async fn changed(&mut self) {
        tokio::time::timeout(WAIT, async {
            loop {
                let event = self.value().await;
                if event["event"] == "questions_changed" {
                    assert_eq!(event, json!({"event":"questions_changed"}));
                    return;
                }
            }
        })
        .await
        .unwrap();
    }

    async fn call(&mut self, method: &str, params: Option<Value>) -> Value {
        let id = self.next;
        self.next += 1;
        let mut request = json!({"id":id,"method":method});
        if let Some(params) = params {
            request["params"] = params;
        }
        self.ws
            .send(Message::Text(request.to_string().into()))
            .await
            .unwrap();
        tokio::time::timeout(WAIT, async {
            loop {
                let reply = self.value().await;
                if reply["id"] == id {
                    return reply;
                }
            }
        })
        .await
        .unwrap()
    }

    async fn close(mut self) {
        self.ws.close(None).await.unwrap();
    }
}

async fn another_cookie(f: &AgentHttpFixture) -> String {
    let response = f
        .client
        .post(format!("{}/api/v1/login", f.server.url()))
        .json(&json!({"token":f.token.expose()}))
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
        .into()
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn actual_question_websockets_compete_without_leaking_to_unregistered_screens() {
    let f = AgentHttpFixture::new().await;
    let mut a = Socket::open(&f, &f.cookie).await;
    let cookie = another_cookie(&f).await;
    let mut b = Socket::open(&f, &cookie).await;
    let mut unrelated = Socket::open(&f, &f.cookie).await;

    assert_eq!(
        a.call("question_subscribe", None).await["result"]["questions"],
        json!([])
    );
    assert_eq!(
        b.call("question_subscribe", None).await["result"]["questions"],
        json!([])
    );
    let peer = ask(&f, f.pane, &open_line(), true).await;
    a.changed().await;
    b.changed().await;
    let reply = a.call("question_list", None).await;
    let questions = reply["result"]["questions"].as_array().unwrap();
    assert_eq!(questions.len(), 1);
    let id = &questions[0]["id"];
    assert_eq!(questions[0]["origin"]["pane_id"], f.pane.to_string());
    assert_eq!(questions[0]["origin"]["run_id"], f.run.to_string());
    assert!(!reply.to_string().contains("From PTY"));
    let read_params = json!({"id":id});
    assert_eq!(
        unrelated
            .call("question_read", Some(read_params.clone()))
            .await["error"]["code"],
        "authentication_required"
    );
    let read_reply = a.call("question_read", Some(read_params.clone())).await;
    assert_eq!(read_reply["result"]["form"]["title"], "From PTY");

    let response =
        |text| json!({"id":id, "run_id":f.run, "action":"answer", "answers":{"confirm":text}});
    let invalid = b.call("question_respond", Some(response(""))).await;
    assert_eq!(invalid["error"]["code"], "invalid_request");
    let a_answer = a.call("question_respond", Some(response("first")));
    let b_answer = b.call("question_respond", Some(response("second")));
    let (a_answer, b_answer) = tokio::join!(a_answer, b_answer);
    let first = a_answer["result"]["accepted"] == true;
    let second = b_answer["result"]["accepted"] == true;
    assert_ne!(first, second);
    let expired = if first { b_answer } else { a_answer };
    assert_eq!(expired["error"]["code"], "not_found");
    let accepted: Value = serde_json::from_slice(&read(peer).await).unwrap();
    assert_eq!(
        accepted,
        json!({"status":"answered","answers":{"confirm":if first {"first"} else {"second"}}})
    );
    assert_eq!(
        a.call("question_read", Some(read_params)).await["error"]["code"],
        "not_found"
    );
    assert_eq!(unrelated.call("ping", None).await["result"]["pong"], true);
    a.close().await;
    b.close().await;
    unrelated.close().await;
    f.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn actual_question_websocket_reconnect_registers_and_unsubscribe_blocks_resolution() {
    let f = AgentHttpFixture::new().await;
    let mut first = Socket::open(&f, &f.cookie).await;
    let _ = first.call("question_subscribe", None).await;
    let peer = ask(&f, f.pane, &open_line(), true).await;
    first.changed().await;
    let id = first.call("question_list", None).await["result"]["questions"][0]["id"].clone();
    let stale = first.id.clone();
    first.close().await;
    tokio::time::timeout(WAIT, async {
        while f.server.shared.clients.is_live_connection(&stale) {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    })
    .await
    .unwrap();

    let mut next = Socket::open(&f, &f.cookie).await;
    let params = json!({"id":id,"run_id":f.run,"action":"cancel"});
    assert_eq!(
        next.call("question_respond", Some(params.clone())).await["error"]["code"],
        "authentication_required"
    );
    assert_eq!(
        next.call("question_subscribe", None).await["result"]["questions"][0]["id"],
        id
    );
    assert_eq!(
        next.call("question_unsubscribe", None).await["result"]["unsubscribed"],
        true
    );
    assert_eq!(
        next.call("question_respond", Some(params.clone())).await["error"]["code"],
        "authentication_required"
    );
    let _ = next.call("question_subscribe", None).await;
    assert_eq!(
        next.call("question_respond", Some(params)).await["result"]["accepted"],
        true
    );
    let response: Value = serde_json::from_slice(&read(peer).await).unwrap();
    assert_eq!(
        response,
        json!({"status":"cancelled","reason":"screen_cancelled"})
    );
    next.close().await;
    f.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn websocket_close_releases_question_registration_before_flushing() {
    for message in [Message::Close(None), Message::Text("{".into())] {
        let f = AgentHttpFixture::new().await;
        let mut viewer = Socket::open(&f, &f.cookie).await;
        assert_eq!(
            viewer.call("question_subscribe", None).await["result"]["questions"],
            json!([])
        );
        let gate = f.server.shared.questions.gate_screen_close();
        viewer.ws.send(message).await.unwrap();
        tokio::time::timeout(WAIT, gate.entered.notified())
            .await
            .unwrap();
        assert!(f.server.shared.clients.is_live_connection(&viewer.id));

        let peer = ask(&f, f.pane, &open_line(), true).await;
        let outcome: Value = serde_json::from_slice(&read(peer).await).unwrap();
        assert_eq!(
            outcome,
            json!({"status":"unavailable","reason":"no_screen"})
        );
        gate.resume.notify_one();
        drop(viewer);
        f.finish().await;
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn full_question_list_fits_the_websocket_with_long_origin_labels() {
    let f = AgentHttpFixture::new().await;
    let mut panes = vec![f.pane];
    for _ in 1..8 {
        let created = f
            .client
            .post(format!("{}/api/v1/workspaces", f.server.url()))
            .header("cookie", &f.cookie)
            .json(&json!({"cwd": f.root, "shell":"/bin/cat"}))
            .send()
            .await
            .unwrap();
        assert_eq!(created.status(), StatusCode::CREATED);
        let created: Value = created.json().await.unwrap();
        panes.push(created["pane_id"].as_str().unwrap().parse().unwrap());
    }

    let source = f.server.shared.panes.source();
    let expected = source.current().unwrap();
    let mut snapshot = expected.snapshot().clone();
    let label = format!(
        "{}日{}",
        "\u{1}".repeat(252),
        "\u{1}".repeat(16 * 1024 - 255)
    );
    for workspace in &mut snapshot.workspaces {
        workspace.label = label.clone();
        for tab in &mut workspace.tabs {
            tab.label = label.clone();
            for pane in &mut tab.panes {
                pane.label = Some(label.clone());
            }
        }
    }
    source
        .publish_fixture(
            &expected,
            std::sync::Arc::new(sodashitsu_domain::SessionDocument::new(snapshot).unwrap()),
            &f.server.shared.clients,
        )
        .unwrap();

    let mut screen = Socket::open(&f, &f.cookie).await;
    assert_eq!(
        screen.call("question_subscribe", None).await["result"]["questions"],
        json!([])
    );
    let mut callers = Vec::new();
    for pane in &panes {
        callers.push(ask(&f, *pane, &open_line(), true).await);
        screen.changed().await;
    }
    let reply = screen.call("question_list", None).await;
    assert!(reply.to_string().len() < 64 * 1024);
    let rows = reply["result"]["questions"].as_array().unwrap();
    assert_eq!(rows.len(), panes.len());
    for row in rows {
        let origin = &row["origin"];
        assert!(
            panes
                .iter()
                .any(|pane| origin["pane_id"] == pane.to_string())
        );
        for field in ["workspace_label", "tab_label", "pane_label"] {
            let shown = origin[field].as_str().unwrap();
            assert_eq!(shown, format!("{}…", "\u{1}".repeat(252)));
        }
    }
    drop(callers);
    screen.close().await;
    f.finish().await;
}
