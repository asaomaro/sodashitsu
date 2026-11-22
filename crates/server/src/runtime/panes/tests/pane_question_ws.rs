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
pub(super) struct Socket {
    ws: WebSocketStream<MaybeTlsStream<TcpStream>>,
    pub(super) id: String,
    next: u32,
}

impl Socket {
    pub(super) async fn open(f: &AgentHttpFixture, cookie: &str) -> Self {
        Self::open_with_headers(f, cookie, &[]).await
    }

    pub(super) async fn open_with_headers(
        f: &AgentHttpFixture,
        cookie: &str,
        headers: &[(&'static str, &str)],
    ) -> Self {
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
        for (name, value) in headers {
            request.headers_mut().insert(*name, value.parse().unwrap());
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

    pub(super) async fn value(&mut self) -> Value {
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

    pub(super) async fn call(&mut self, method: &str, params: Option<Value>) -> Value {
        let id = self.send_call(method, params).await;
        self.reply(id).await
    }

    pub(super) async fn send_call(&mut self, method: &str, params: Option<Value>) -> u32 {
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
        id
    }

    pub(super) async fn reply(&mut self, id: u32) -> Value {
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

    pub(super) async fn close(mut self) {
        self.send_close().await;
    }

    pub(super) async fn send_invalid_json(&mut self) {
        self.ws.send(Message::Text("{".into())).await.unwrap();
    }

    pub(super) async fn send_close(&mut self) {
        self.ws.close(None).await.unwrap();
    }

    pub(super) async fn closed_without_reply(self, id: u32) {
        self.closed_without(|value| value["id"] == id).await;
    }

    pub(super) async fn closed_without(mut self, unexpected: impl Fn(&Value) -> bool) {
        tokio::time::timeout(WAIT, async {
            while let Some(Ok(message)) = self.ws.next().await {
                match message {
                    Message::Text(text) => {
                        let value: Value = serde_json::from_str(&text).unwrap();
                        assert!(
                            !unexpected(&value),
                            "unexpected frame before close: {value}"
                        );
                    }
                    Message::Close(_) => break,
                    _ => {}
                }
            }
        })
        .await
        .unwrap();
    }
}

pub(super) async fn another_cookie(f: &AgentHttpFixture) -> String {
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
async fn media_read_is_current_and_its_references_keep_capacity_until_the_final_drop() {
    use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
    use sodashitsu_protocol::pane_question::MEDIA_CHUNK_BYTES;

    let f = AgentHttpFixture::new().await;
    let mut screen = Socket::open(&f, &f.cookie).await;
    let mut unrelated = Socket::open(&f, &f.cookie).await;
    let _ = screen.call("question_subscribe", None).await;
    let shared = &f.server.shared;
    let size = MEDIA_CHUNK_BYTES + 3;
    let path = f.root.join("only-at-source.png");
    let mut body = vec![17; size];
    body[..8].copy_from_slice(b"\x89PNG\r\n\x1a\n");
    std::fs::write(&path, &body).unwrap();
    let definition = json!({
        "timeout_ms": 10000, "form": {"title": "With image","questions":[
            {"id":"q","label":"Q","type":"single","required":true,
             "options":[{"value":"p","label":"P","image":path}]}
        ]}
    });
    let capacity = shared.questions.media.available_bytes();
    let peer = ask(&f, f.pane, format!("{definition}\n").as_bytes(), true).await;
    screen.changed().await;
    let listed = screen.call("question_list", None).await;
    let question = &listed["result"]["questions"][0];
    let id = question["id"].clone();
    let info = screen.call("question_read", Some(json!({"id":id}))).await;
    assert_eq!(
        info["result"]["presentation"]["media"],
        json!([{"mime":"image/png","bytes":size}])
    );
    assert!(!info.to_string().contains("only-at-source.png"));
    assert_eq!(shared.questions.media.available_bytes(), capacity - size);

    let params =
        |media, offset| json!({"question_id":id,"run_id":f.run,"media_id":media,"offset":offset});
    for (mut arguments, attribute, replacement, expected) in [
        (
            params(0, 0),
            "run_id",
            json!(uuid::Uuid::max()),
            "not_found",
        ),
        (
            params(0, 0),
            "question_id",
            json!(uuid::Uuid::max()),
            "not_found",
        ),
        (params(1, 0), "media_id", json!(1), "not_found"),
        (params(0, size), "offset", json!(size), "invalid_request"),
    ] {
        arguments[attribute] = replacement;
        assert_eq!(
            screen.call("question_media_read", Some(arguments)).await["error"]["code"],
            expected
        );
    }
    assert_eq!(
        unrelated
            .call("question_media_read", Some(params(0, 0)))
            .await["error"]["code"],
        "authentication_required"
    );
    for offset in [0, MEDIA_CHUNK_BYTES] {
        let response = screen
            .call("question_media_read", Some(params(0, offset)))
            .await;
        let result = &response["result"];
        assert_eq!(result["question_id"], id);
        assert_eq!(result["run_id"], f.run.to_string());
        assert_eq!(result["offset"], offset);
        assert_eq!(result["total"], size);
        let bytes = URL_SAFE_NO_PAD
            .decode(result["data_base64"].as_str().unwrap())
            .unwrap();
        assert_eq!(bytes, body[offset..size.min(offset + MEDIA_CHUNK_BYTES)]);
    }

    let _ = unrelated.call("question_subscribe", None).await;
    let gate = shared.questions.gate_media_send();
    let arguments = params(0, 0);
    let late = tokio::spawn(async move {
        let reply = screen.call("question_media_read", Some(arguments)).await;
        (screen, reply)
    });
    tokio::time::timeout(WAIT, gate.entered.notified())
        .await
        .unwrap();
    assert_eq!(
        unrelated
            .call(
                "question_respond",
                Some(json!({"id":id,"run_id":f.run,"action":"cancel"}))
            )
            .await["result"]["accepted"],
        true
    );
    assert_eq!(
        unrelated
            .call("question_media_read", Some(params(0, 0)))
            .await["error"]["code"],
        "not_found"
    );
    assert_eq!(shared.questions.media.available_bytes(), capacity - size);
    gate.resume.notify_one();
    let (screen, reply) = late.await.unwrap();
    assert_eq!(reply["error"]["code"], "not_found");
    assert!(reply.get("result").is_none());
    assert_eq!(shared.questions.media.available_bytes(), capacity);
    assert_eq!(
        serde_json::from_slice::<Value>(&read(peer).await).unwrap(),
        json!({"status":"cancelled","reason":"screen_cancelled"})
    );
    screen.close().await;
    unrelated.close().await;
    f.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn actual_question_returns_attachment_capacity_for_each_terminal_outcome() {
    use sodashitsu_protocol::pane_question::MEDIA_FILE_BYTES;

    let f = AgentHttpFixture::new().await;
    let mut screen = Socket::open(&f, &f.cookie).await;
    let _ = screen.call("question_subscribe", None).await;
    let capacity = &f.server.shared.questions.media;
    let available = capacity.available_bytes();
    let path = f.root.join("limit.png");
    let mut image = vec![0; MEDIA_FILE_BYTES];
    image[..8].copy_from_slice(b"\x89PNG\r\n\x1a\n");
    std::fs::write(&path, image).unwrap();

    for finish in ["answer", "cancel", "timeout", "disconnect", "stop"] {
        let timeout = if finish == "timeout" { 1500 } else { 10_000 };
        let definition = json!({"timeout_ms":timeout,"form":{
            "title":"At the file limit", "questions":[{
                "id":"q","label":"Q","type":"single","required":true,
                "options":[{"value":"p","label":"P","image":path}]
            }]
        }});
        let peer = ask(&f, f.pane, format!("{definition}\n").as_bytes(), true).await;
        let id = tokio::time::timeout(WAIT, async {
            loop {
                let list = screen.call("question_list", None).await;
                if let Some(entry) = list["result"]["questions"].get(0) {
                    break entry["id"].clone();
                }
                tokio::time::sleep(Duration::from_millis(5)).await;
            }
        })
        .await
        .unwrap();
        assert_eq!(capacity.available_bytes(), available - MEDIA_FILE_BYTES);
        let detail = screen.call("question_read", Some(json!({"id":id}))).await;
        assert_eq!(
            detail["result"]["presentation"]["media"][0]["bytes"],
            MEDIA_FILE_BYTES
        );

        let expected = match finish {
            "answer" | "cancel" => {
                let mut input = json!({"id":id,"run_id":f.run,"action":finish});
                if finish == "answer" {
                    input["answers"] = json!({"q":"p"});
                }
                let reply = screen.call("question_respond", Some(input)).await;
                assert_eq!(reply["result"]["accepted"], true);
                if finish == "answer" {
                    json!({"status":"answered","answers":{"q":"p"}})
                } else {
                    json!({"status":"cancelled","reason":"screen_cancelled"})
                }
            }
            "timeout" => json!({"status":"timeout"}),
            "disconnect" => Value::Null,
            "stop" => {
                let reply = f
                    .client
                    .post(format!("{}/api/v1/panes/{}/stop", f.server.url(), f.pane))
                    .header("cookie", &f.cookie)
                    .header("soda-connection-id", &screen.id)
                    .header("soda-run-id", f.run.to_string())
                    .send()
                    .await
                    .unwrap();
                assert_eq!(reply.status(), StatusCode::OK);
                json!({"status":"cancelled","reason":"pane_ended"})
            }
            _ => unreachable!(),
        };
        if expected.is_null() {
            drop(peer);
        } else {
            assert_eq!(
                serde_json::from_slice::<Value>(&read(peer).await).unwrap(),
                expected
            );
        }
        tokio::time::timeout(WAIT, async {
            while capacity.available_bytes() != available {
                tokio::time::sleep(Duration::from_millis(5)).await;
            }
        })
        .await
        .unwrap();
        let expired = screen
            .call(
                "question_media_read",
                Some(json!({
                    "question_id":id,"run_id":f.run,"media_id":0,"offset":0
                })),
            )
            .await;
        assert_eq!(expired["error"]["code"], "not_found", "{finish}");
    }
    screen.close().await;
    f.finish().await;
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

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn pane_question_structured_forms_use_the_large_scoped_socket_frames() {
    use sodashitsu_protocol::pane_question::{Form, Open, Outcome};
    use tokio_tungstenite::tungstenite::protocol::frame::coding::CloseCode;

    let f = AgentHttpFixture::new().await;
    let mut screen = Socket::open(&f, &f.cookie).await;
    let subscribed = screen.call("question_subscribe", None).await;
    assert_eq!(subscribed["result"]["questions"], json!([]));

    let initial = "🗾".repeat(10_000);
    let changed = "🚢".repeat(9_998);
    let choices = json!([{"value":"a","label":"A"},{"value":"b","label":"B"}]);
    let definition = json!({
        "title":"Structured form",
        "questions":[
            {"id":"edit","type":"edit","label":"Draft","required":true,"text":initial,"rows":4},
            {"id":"rank","type":"rank","label":"Order","required":true,"options":choices},
            {"id":"table","type":"table","label":"Plan","required":true,"options":choices,
             "rows":[{"value":"top","label":"Top"},{"value":"bottom","label":"Bottom","default":"b"}]},
            {"id":"plain","type":"text","label":"Plain","required":false}
        ]
    });
    let form = Form::parse(definition.to_string().as_bytes()).unwrap();
    let line = Open::new(30_000, form).unwrap().encode().unwrap();
    assert!(line.len() > 16 * 1024);
    let peer = ask(&f, f.pane, &line, true).await;
    screen.changed().await;
    let listed = screen.call("question_list", None).await;
    let question = &listed["result"]["questions"][0];
    let id = &question["id"];
    let run = &question["origin"]["run_id"];
    let read_form = screen.call("question_read", Some(json!({"id":id}))).await;
    assert_eq!(read_form["result"]["form"], definition);
    let mut response = json!({"id":id,"run_id":run,"action":"answer","answers":{
        "edit": format!("{changed}\t　"),
        "rank":["b","a"],
        "table":{"top":"b"},
        "plain":"same frame"
    }});
    let denied = screen
        .call("question_respond", Some(response.clone()))
        .await;
    assert_eq!(denied["error"]["code"], "invalid_request");
    response["answers"]["table"]["bottom"] = json!("a");
    let accepted = screen
        .call("question_respond", Some(response.clone()))
        .await;
    assert_eq!(accepted["result"]["accepted"], true);
    let reply = read(peer).await;
    let result = Outcome::parse(&reply).unwrap();
    let form = Form::parse(definition.to_string().as_bytes()).unwrap();
    form.check_outcome(&result).unwrap();
    response["answers"]["edit"] = json!(changed);
    assert_eq!(
        serde_json::from_slice::<Value>(&reply).unwrap(),
        json!({"status":"answered","edited":["edit"], "answers":response["answers"]})
    );

    let oversized_ordinary = json!({
        "id":99, "method":"state_read", "params":{"unused":"a".repeat(17 * 1024)}
    });
    screen
        .ws
        .send(Message::Text(oversized_ordinary.to_string().into()))
        .await
        .unwrap();
    let closed = tokio::time::timeout(WAIT, async {
        loop {
            if let Message::Close(frame) = screen.ws.next().await.unwrap().unwrap() {
                return frame.unwrap().code;
            }
        }
    })
    .await
    .unwrap();
    assert_eq!(closed, CloseCode::Policy);
    drop(screen);
    f.finish().await;
}
