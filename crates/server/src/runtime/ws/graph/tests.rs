use super::*;
use crate::runtime::{http::AgentHttpFixture, pane_invocation::test_reporter::prompt_reporter};
use futures_util::{SinkExt, StreamExt};
use serde_json::Value;
use sodashitsu_protocol::{
    agent_report::{Engine, Event, SessionId, Source},
    subagent_report::{self, Id, Kind},
};
use tokio::{net::TcpStream, time::timeout};
use tokio_tungstenite::{
    MaybeTlsStream, WebSocketStream,
    tungstenite::{Message, client::IntoClientRequest},
};
use uuid::Uuid;

const WAIT: Duration = Duration::from_secs(5);
type Socket = WebSocketStream<MaybeTlsStream<TcpStream>>;

async fn socket(
    fixture: &AgentHttpFixture,
    authenticated: bool,
) -> tokio_tungstenite::tungstenite::Result<Socket> {
    let mut request = format!("ws://{}/api/v1/ws", fixture.server.address())
        .into_client_request()
        .unwrap();
    request
        .headers_mut()
        .insert("origin", fixture.server.url().parse().unwrap());
    request
        .headers_mut()
        .insert("sec-websocket-protocol", "soda.v1".parse().unwrap());
    if authenticated {
        request
            .headers_mut()
            .insert("cookie", fixture.cookie.parse().unwrap());
    }
    tokio_tungstenite::connect_async(request)
        .await
        .map(|(socket, _)| socket)
}

async fn receive(socket: &mut Socket) -> Value {
    timeout(WAIT, async {
        loop {
            match socket.next().await {
                Some(Ok(Message::Text(text))) => {
                    return serde_json::from_str(&text).unwrap_or_else(|error| {
                        panic!("invalid graph test message {text:?}: {error}")
                    });
                }
                Some(Ok(Message::Ping(_) | Message::Pong(_))) => continue,
                other => panic!("expected a graph test message, received {other:?}"),
            }
        }
    })
    .await
    .unwrap()
}

async fn send(socket: &mut Socket, packet: Value) {
    socket
        .send(Message::Text(packet.to_string().into()))
        .await
        .unwrap();
}

async fn rpc(socket: &mut Socket, id: u32, params: Option<Value>) -> Value {
    request(socket, id, "graph_read", params).await
}

async fn request(socket: &mut Socket, id: u32, method: &str, params: Option<Value>) -> Value {
    let mut packet = json!({"id":id,"method":method});
    if let Some(params) = params {
        packet["params"] = params;
    }
    send(socket, packet).await;
    reply(socket, id).await
}

fn pane(value: &Value) -> &Value {
    &value["result"]["workspaces"][0]["tabs"][0]["panes"][0]
}

#[tokio::test(flavor = "multi_thread", worker_threads = 3)]
async fn graph_read_uses_current_pty_reports_and_distinguishes_known_zero() {
    let fixture = AgentHttpFixture::new().await;
    assert!(matches!(socket(&fixture, false).await,
        Err(tokio_tungstenite::tungstenite::Error::Http(response)) if response.status() == 401
    ));
    let mut socket = socket(&fixture, true).await.unwrap();
    let _ = receive(&mut socket).await;
    assert_eq!(
        rpc(
            &mut socket,
            1,
            Some(json!({"workspace_id":fixture.workspace}))
        )
        .await["error"]["code"],
        "invalid_request"
    );
    let before = rpc(&mut socket, 2, None).await;
    assert_eq!(pane(&before)["run_id"], json!(fixture.run));
    assert!(pane(&before)["agent"].is_null());
    assert!(pane(&before)["subagents"].is_null());
    let reporter = prompt_reporter(&fixture, fixture.pane, fixture.run).await;
    let session = SessionId::parse("1c0100f1-ad0e-4e8e-96cc-d60c58eef572").unwrap();
    reporter
        .send(Event::Start {
            engine: Engine::Claude,
            session: session.clone(),
            source: Source::Startup,
        })
        .await;
    let parent = rpc(&mut socket, 3, None).await;
    assert_eq!(pane(&parent)["agent"], "claude");
    assert!(pane(&parent)["subagents"].is_null());
    let child = Id::parse("graph-child").unwrap();
    reporter
        .send(Event::Subagent {
            session: session.clone(),
            event: subagent_report::Event::Start {
                id: child.clone(),
                kind: Kind::parse("検証").unwrap(),
            },
        })
        .await;
    let active = rpc(&mut socket, 4, None).await;
    assert_eq!(
        pane(&active)["subagents"],
        json!({"count":1,"count_incomplete":false})
    );
    reporter
        .send(Event::Subagent {
            session,
            event: subagent_report::Event::Stop { id: child },
        })
        .await;
    let finished = rpc(&mut socket, 5, None).await;
    assert_eq!(
        pane(&finished)["subagents"],
        json!({"count":0,"count_incomplete":false})
    );
    drop(socket);
    fixture.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 3)]
async fn graph_screen_is_closed_parameterless_and_keeps_known_zero() {
    let fixture = AgentHttpFixture::new().await;
    let (mut socket, _) = connected(&fixture).await;
    assert_eq!(
        request(&mut socket, 1, "graph_screen_read", Some(json!({}))).await["error"]["code"],
        "invalid_request"
    );
    let first = request(&mut socket, 2, "graph_screen_read", None).await;
    let bytes = serde_json::to_vec(&first["result"]).unwrap();
    let screen = sodashitsu_protocol::graph::GraphScreen::decode(&bytes).unwrap();
    assert_eq!(screen.panes.len(), 1);
    assert_eq!(screen.panes[0].pane_id, fixture.pane);
    assert_eq!(screen.panes[0].run_id, Some(fixture.run));
    assert!(screen.panes[0].subagents.is_none());
    let reporter = prompt_reporter(&fixture, fixture.pane, fixture.run).await;
    let session = SessionId::parse("1c0100f1-ad0e-4e8e-96cc-d60c58eef572").unwrap();
    reporter
        .send(Event::Start {
            engine: Engine::Claude,
            session: session.clone(),
            source: Source::Startup,
        })
        .await;
    let child = Id::parse("graph-screen-child").unwrap();
    reporter
        .send(Event::Subagent {
            session: session.clone(),
            event: subagent_report::Event::Start {
                id: child.clone(),
                kind: Kind::parse("test").unwrap(),
            },
        })
        .await;
    reporter
        .send(Event::Subagent {
            session,
            event: subagent_report::Event::Stop { id: child },
        })
        .await;
    let zero = request(&mut socket, 3, "graph_screen_read", None).await;
    assert_eq!(
        zero["result"]["panes"][0]["subagents"],
        json!({"count":0,"count_incomplete":false})
    );
    drop(socket);
    fixture.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn graph_screen_does_not_publish_after_grant_revocation() {
    let fixture = AgentHttpFixture::new().await;
    let (mut reader, lease) = connected(&fixture).await;
    let shared = &fixture.server.shared;
    let (blocked, release) = shared.ws_output_test.pause_for(lease);
    send(&mut reader, json!({"id":1,"method":"graph_screen_read"})).await;
    timeout(WAIT, blocked).await.unwrap().unwrap();
    shared.clients.cancel_connection_for_test(lease);
    release.send(()).unwrap();
    timeout(WAIT, async {
        while let Some(Ok(frame)) = reader.next().await {
            if let Message::Text(text) = frame {
                let packet: Value = serde_json::from_str(&text).unwrap();
                assert_ne!(packet["id"], 1);
            }
        }
    })
    .await
    .unwrap();
    fixture.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn graph_read_drops_a_captured_response_on_connection_revocation() {
    let fixture = AgentHttpFixture::new().await;
    let mut socket = socket(&fixture, true).await.unwrap();
    let welcome = receive(&mut socket).await;
    let lease: Uuid = welcome["connection_id"].as_str().unwrap().parse().unwrap();
    let (before_publication, release) = fixture.server.shared.ws_output_test.pause_for(lease);
    send(&mut socket, json!({"id":1,"method":"graph_read"})).await;
    timeout(WAIT, before_publication).await.unwrap().unwrap();
    fixture
        .server
        .shared
        .clients
        .cancel_connection_for_test(lease);
    release.send(()).unwrap();
    timeout(WAIT, async {
        while let Some(Ok(frame)) = socket.next().await {
            if let Message::Text(text) = frame {
                let packet: Value = serde_json::from_str(&text).unwrap();
                assert_ne!(packet["id"], 1);
            }
        }
    })
    .await
    .unwrap();
    drop(socket);
    fixture.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn graph_history_requires_a_current_authenticated_management_connection() {
    let fixture = AgentHttpFixture::new().await;
    assert!(socket(&fixture, false).await.is_err());
    let (mut socket, lease) = connected(&fixture).await;
    assert_eq!(
        request(&mut socket, 1, "graph_history", Some(json!({"limit":0}))).await["error"]["code"],
        "invalid_request"
    );
    let (before_publication, release) = fixture.server.shared.ws_output_test.pause_for(lease);
    send(&mut socket, json!({"id":2,"method":"graph_history"})).await;
    timeout(WAIT, before_publication).await.unwrap().unwrap();
    fixture
        .server
        .shared
        .clients
        .cancel_connection_for_test(lease);
    release.send(()).unwrap();
    timeout(WAIT, async {
        while let Some(Ok(frame)) = socket.next().await {
            if let Message::Text(text) = frame {
                let packet: Value = serde_json::from_str(&text).unwrap();
                assert_ne!(packet["id"], 2);
            }
        }
    })
    .await
    .unwrap();
    fixture.finish().await;
}

fn edit(id: u32, revision: u64, operations: Vec<Value>) -> Value {
    json!({"id":id,"method":"graph_links_update","params":{
        "base_revision":revision,"operations":operations,
    }})
}

fn global_pause() -> Vec<Value> {
    vec![json!({"op":"pause_all","paused":true})]
}

async fn reply(socket: &mut Socket, id: u32) -> Value {
    loop {
        let packet = receive(socket).await;
        if packet["id"] == id {
            return packet;
        }
    }
}

async fn connected(fixture: &AgentHttpFixture) -> (Socket, Uuid) {
    let mut connection = socket(fixture, true).await.unwrap();
    let id = receive(&mut connection).await["connection_id"]
        .as_str()
        .unwrap()
        .parse()
        .unwrap();
    (connection, id)
}

async fn other_pane(fixture: &AgentHttpFixture, connection: &mut Socket) -> Uuid {
    let created = fixture
        .client
        .post(format!("{}/api/v1/workspaces", fixture.server.url()))
        .header("cookie", &fixture.cookie)
        .json(&json!({"cwd": fixture.root, "shell": "/bin/cat"}))
        .send()
        .await
        .unwrap();
    assert_eq!(created.status(), 201);
    let created: Value = created.json().await.unwrap();
    let graph = rpc(connection, 1, None).await;
    graph["result"]["workspaces"]
        .as_array()
        .unwrap()
        .iter()
        .find(|workspace| workspace["workspace_id"] == created["workspace_id"])
        .unwrap()["tabs"][0]["panes"][0]["pane_id"]
        .as_str()
        .unwrap()
        .parse()
        .unwrap()
}

async fn get(socket: &mut Socket, id: u32) -> Value {
    request(socket, id, "graph_links_get", None).await
}

async fn history(socket: &mut Socket, id: u32, params: Option<Value>) -> Vec<Value> {
    let response = request(socket, id, "graph_history", params).await;
    response["result"]["runs"]
        .as_array()
        .unwrap_or_else(|| panic!("invalid history response: {response}"))
        .clone()
}

async fn recorded_history(socket: &mut Socket, link: &Value) -> Vec<Value> {
    timeout(WAIT, async {
        loop {
            let runs = history(socket, 71, Some(json!({"link_id":link}))).await;
            if !runs.is_empty() {
                return runs;
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
    })
    .await
    .unwrap()
}

fn supervise(from: Uuid, to: Uuid) -> Value {
    json!({"op":"add","from":from,"to":to,"rule":{"kind":"supervise"},"limit":10})
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn local_graph_competing_writers_advance_once_and_failed_batches_do_not_replace() {
    let fixture = AgentHttpFixture::new().await;
    let (mut first, _) = connected(&fixture).await;
    let (mut second, _) = connected(&fixture).await;
    let other = other_pane(&fixture, &mut first).await;
    let empty = json!({"revision":0,"paused":false,"links":[]});
    assert_eq!(get(&mut first, 2).await["result"], empty);
    assert_eq!(get(&mut second, 2).await["result"], empty);

    let operation = edit(3, 0, vec![supervise(fixture.pane, other)]);
    let ((), ()) = tokio::join!(
        send(&mut first, operation.clone()),
        send(&mut second, operation),
    );
    let (left, right) = tokio::join!(reply(&mut first, 3), reply(&mut second, 3));
    let (commit, conflict) = if left.get("result").is_some() {
        (left, right)
    } else {
        (right, left)
    };
    assert_eq!(conflict["error"]["code"], "revision_conflict");
    assert_eq!(commit["result"]["revision"], 1);
    let path = fixture.config.state_dir.join("graph-links.json");
    let bytes = std::fs::read(&path).unwrap();
    send(
        &mut first,
        edit(
            4,
            1,
            vec![
                json!({"op":"pause_all","paused":true}),
                supervise(other, other),
            ],
        ),
    )
    .await;
    assert_eq!(
        reply(&mut first, 4).await["error"]["code"],
        "invalid_request"
    );
    assert_eq!(get(&mut second, 4).await["result"], commit["result"]);
    assert_eq!(std::fs::read(&path).unwrap(), bytes);

    // Escaping can place a valid 8 KiB prompt past the ordinary 16 KiB limit.
    let escaped = "\u{0001}".repeat(8 * 1024);
    let packet = edit(
        5,
        1,
        vec![
            json!({"op":"add","from":other,"to":fixture.pane,"limit":10,"rule":{
                "kind":"trigger","on":"done","prompt":escaped,"output_lines":null,"when_busy":"skip",
            }}),
        ],
    );
    assert!(packet.to_string().len() > 16 * 1024);
    send(&mut first, packet).await;
    assert_eq!(reply(&mut first, 5).await["result"]["revision"], 2);
    drop((first, second));
    fixture.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn local_graph_preserves_known_failure_and_reloads_an_uncertain_replacement() {
    let fixture = AgentHttpFixture::new().await;
    let (mut connection, _) = connected(&fixture).await;
    let files = &fixture.server.shared.files;
    files.reject_next_graph_save(false);
    send(&mut connection, edit(1, 0, global_pause())).await;
    assert_eq!(
        reply(&mut connection, 1).await["error"]["code"],
        "unavailable"
    );
    assert_eq!(get(&mut connection, 2).await["result"]["revision"], 0);
    assert!(!fixture.config.state_dir.join("graph-links.json").exists());

    files.reject_next_graph_save(true);
    send(&mut connection, edit(3, 0, global_pause())).await;
    assert_eq!(
        reply(&mut connection, 3).await["error"]["code"],
        "outcome_unknown"
    );
    assert_eq!(
        get(&mut connection, 4).await["result"],
        json!({"revision":1,"paused":true,"links":[]})
    );
    send(&mut connection, edit(5, 0, global_pause())).await;
    assert_eq!(
        reply(&mut connection, 5).await["error"]["code"],
        "revision_conflict"
    );
    drop(connection);
    fixture.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn local_graph_rejects_pre_admission_revocation_and_keeps_accepted_save_after_cutover() {
    let fixture = AgentHttpFixture::new().await;
    let (mut sender, sender_id) = connected(&fixture).await;
    let (mut other, other_id) = connected(&fixture).await;
    let shared = &fixture.server.shared;
    let secret = fixture.secret();
    let available = shared
        .clients
        .connection(&shared.auth, secret.clone(), other_id)
        .unwrap();
    let expired: sodashitsu_domain::graph_links::Patch =
        serde_json::from_value(edit(1, 0, global_pause())["params"].clone()).unwrap();
    assert_eq!(
        shared
            .panes
            .graph_settings(
                available.clone(),
                GraphSettingsRequest::Update {
                    patch: expired,
                    deadline: Instant::now()
                }
            )
            .await,
        Err(Error::Unavailable)
    );

    let (writing, release) = shared.files.pause_next_graph_save(false);
    send(&mut sender, edit(1, 0, global_pause())).await;
    timeout(WAIT, writing).await.unwrap().unwrap();
    shared.clients.cancel_connection_for_test(sender_id);
    let stale = shared
        .clients
        .connection(&shared.auth, secret.clone(), sender_id);
    assert!(stale.is_err());
    release.send(()).unwrap();
    timeout(WAIT, async {
        while let Some(Ok(frame)) = sender.next().await {
            if let Message::Text(text) = frame {
                let packet: Value = serde_json::from_str(&text).unwrap();
                assert_ne!(packet["id"], 1);
            }
        }
    })
    .await
    .unwrap();
    assert_eq!(get(&mut other, 2).await["result"]["revision"], 1);

    let before = std::fs::read(fixture.config.state_dir.join("graph-links.json")).unwrap();
    let revoked: sodashitsu_domain::graph_links::Patch =
        serde_json::from_value(edit(3, 1, global_pause())["params"].clone()).unwrap();
    shared.clients.cancel_connection_for_test(other_id);
    assert_eq!(
        shared
            .panes
            .graph_settings(
                available,
                GraphSettingsRequest::Update {
                    patch: revoked,
                    deadline: Instant::now() + WAIT
                }
            )
            .await,
        Err(Error::Unauthorized)
    );
    assert_eq!(
        std::fs::read(fixture.config.state_dir.join("graph-links.json")).unwrap(),
        before
    );
    drop((sender, other));
    fixture.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 3)]
async fn malformed_local_graph_fails_only_its_entry_points_and_is_preserved() {
    use std::os::unix::fs::PermissionsExt;
    let fixture = AgentHttpFixture::new().await;
    let path = fixture.config.state_dir.join("graph-links.json");
    std::fs::write(&path, b"{\"schema_version\":0}").unwrap();
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600)).unwrap();
    assert!(matches!(socket(&fixture, false).await,
        Err(tokio_tungstenite::tungstenite::Error::Http(response)) if response.status() == 401
    ));
    let (mut connection, _) = connected(&fixture).await;
    assert_eq!(
        get(&mut connection, 1).await["error"]["code"],
        "unavailable"
    );
    send(&mut connection, edit(2, 0, global_pause())).await;
    assert_eq!(
        reply(&mut connection, 2).await["error"]["code"],
        "unavailable"
    );
    assert_eq!(
        pane(&rpc(&mut connection, 3, None).await)["run_id"],
        json!(fixture.run)
    );
    assert_eq!(std::fs::read(&path).unwrap(), b"{\"schema_version\":0}");
    drop(connection);
    fixture.finish().await;
}

async fn terminal_commit(connection: &mut Socket) -> Value {
    loop {
        let packet = receive(connection).await;
        if packet["event"] == "terminal_commit" {
            return packet;
        }
    }
}

async fn acknowledge(connection: &mut Socket, commit: &Value) {
    send(
        connection,
        json!({"id":0,"method":"pane_ack","params":{
            "pane_id":commit["pane_id"],"run_id":commit["run_id"],"sequence":commit["sequence"],
        }}),
    )
    .await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn graph_save_keeps_same_socket_ack_and_other_socket_live_pty_input_working() {
    use base64::Engine as _;
    let fixture = AgentHttpFixture::new().await;
    let (mut viewing, _) = connected(&fixture).await;
    let (mut typing, _) = connected(&fixture).await;
    let target = json!({"pane_id":fixture.pane,"run_id":fixture.run});
    assert_eq!(
        request(&mut viewing, 1, "pane_subscribe", Some(target.clone())).await["result"]["subscribed"],
        true
    );
    let displayed = terminal_commit(&mut viewing).await;
    assert_eq!(displayed["run_id"], target["run_id"]);
    let (writing, release) = fixture.server.shared.files.pause_next_graph_save(false);
    send(&mut viewing, edit(2, 0, global_pause())).await;
    timeout(WAIT, writing).await.unwrap().unwrap();
    acknowledge(&mut viewing, &displayed).await;

    let mut input = target;
    input["data_base64"] =
        json!(base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(b"graph live input\n"));
    let result = timeout(
        Duration::from_secs(2),
        request(&mut typing, 1, "pane_input", Some(input)),
    )
    .await
    .expect("live input must be admitted before graph storage resumes");
    assert!(result.get("result").is_some(), "{result}");
    let projection = timeout(Duration::from_secs(1), rpc(&mut typing, 2, None))
        .await
        .expect("the existing graph read must observe the live topology during storage");
    assert_eq!(pane(&projection)["run_id"], json!(fixture.run));
    let next = terminal_commit(&mut viewing).await;
    assert_ne!(next["sequence"], displayed["sequence"]);
    acknowledge(&mut viewing, &next).await;
    assert!(!fixture.config.state_dir.join("graph-links.json").exists());

    // Hold past the first frame's usual ACK deadline while the socket stays active.
    tokio::time::sleep(Duration::from_millis(3250)).await;
    release.send(()).unwrap();
    assert_eq!(reply(&mut viewing, 2).await["result"]["revision"], 1);
    assert_eq!(get(&mut viewing, 3).await["result"]["paused"], true);
    drop((viewing, typing));
    fixture.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn graph_links_arm_current_owners_only_after_commit_and_recover_after_uncertainty() {
    let fixture = AgentHttpFixture::new().await;
    let (mut connection, connection_id) = connected(&fixture).await;
    let other = other_pane(&fixture, &mut connection).await;
    let supervisor = other_pane(&fixture, &mut connection).await;
    let unrelated = other_pane(&fixture, &mut connection).await;
    let shared = &fixture.server.shared;
    let first = shared
        .panes
        .graph_owner_for_test(fixture.pane)
        .await
        .unwrap();
    let second = shared.panes.graph_owner_for_test(other).await.unwrap();
    let supervising = shared.panes.graph_owner_for_test(supervisor).await.unwrap();
    let outsider = shared.panes.graph_owner_for_test(unrelated).await.unwrap();
    assert_eq!(first.selection(), (0, false));
    assert_eq!(second.selection(), (0, false));

    let operations = vec![
        json!({"op":"add","from":fixture.pane,"to":other,"limit":10,"rule":{
            "kind":"trigger","on":"done","prompt":"続けて","output_lines":null,"when_busy":"wait",
        }}),
        json!({"op":"add","from":fixture.pane,"to":other,"limit":10,"rule":{
            "kind":"approval","mode":"notify","output_lines":40,
        }}),
        supervise(fixture.pane, supervisor),
    ];
    let (prepared, commit) = shared.files.pause_next_graph_save(false);
    send(&mut connection, edit(2, 0, operations)).await;
    timeout(WAIT, prepared).await.unwrap().unwrap();
    assert_eq!(first.selection(), (0, false));
    assert_eq!(second.selection(), (0, false));
    assert_eq!(supervising.selection(), (0, false));
    assert_eq!(outsider.selection(), (0, false));
    commit.send(()).unwrap();
    let saved = reply(&mut connection, 2).await;
    assert_eq!(saved["result"]["revision"], 1);
    let trigger = saved["result"]["links"][0]["id"].clone();
    assert_eq!(first.selection(), (1, true));
    assert_eq!(second.selection(), (1, true));
    assert_eq!(supervising.selection(), (1, true));
    assert_eq!(outsider.selection(), (0, false));

    send(
        &mut connection,
        edit(
            3,
            1,
            vec![json!({"op":"pause_link","id":trigger,"paused":true})],
        ),
    )
    .await;
    assert_eq!(reply(&mut connection, 3).await["result"]["revision"], 2);
    assert_eq!(first.selection(), (1, true));
    assert_eq!(second.selection(), (1, true));

    shared.files.reject_next_graph_save(false);
    send(&mut connection, edit(4, 2, global_pause())).await;
    assert_eq!(
        reply(&mut connection, 4).await["error"]["code"],
        "unavailable"
    );
    assert_eq!(first.selection(), (1, true));
    assert_eq!(second.selection(), (1, true));

    shared.files.reject_next_graph_save(true);
    send(
        &mut connection,
        edit(
            5,
            2,
            vec![json!({"op":"pause_link","id":trigger,"paused":false})],
        ),
    )
    .await;
    assert_eq!(
        reply(&mut connection, 5).await["error"]["code"],
        "outcome_unknown"
    );
    assert_eq!(first.selection(), (2, false));
    assert_eq!(second.selection(), (2, false));
    assert_eq!(supervising.selection(), (2, false));
    assert_eq!(get(&mut connection, 6).await["result"]["revision"], 3);
    assert_eq!(first.selection(), (3, true));
    assert_eq!(second.selection(), (3, true));
    assert_eq!(supervising.selection(), (3, true));
    assert_eq!(outsider.selection(), (0, false));

    timeout(WAIT, async {
        loop {
            if let Some(state) = first.state().await {
                assert_eq!(state.run_id, fixture.run);
                break;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .unwrap();

    let stopped = fixture
        .client
        .post(format!(
            "{}/api/v1/panes/{}/stop",
            fixture.server.url(),
            fixture.pane
        ))
        .header("cookie", &fixture.cookie)
        .header("soda-connection-id", connection_id.to_string())
        .header("soda-run-id", fixture.run.to_string())
        .send()
        .await
        .unwrap();
    assert_eq!(stopped.status(), 200);
    assert!(!first.selection().1);
    assert_eq!(first.state().await, None);
    assert_eq!(second.selection(), (3, true));

    let started = fixture
        .client
        .post(format!(
            "{}/api/v1/panes/{}/start",
            fixture.server.url(),
            fixture.pane
        ))
        .header("cookie", &fixture.cookie)
        .send()
        .await
        .unwrap();
    assert_eq!(started.status(), 200);
    let restarted = shared
        .panes
        .graph_owner_for_test(fixture.pane)
        .await
        .unwrap();
    assert_ne!(restarted.run, first.run);
    assert_eq!(first.run, fixture.run);
    assert_eq!(restarted.selection(), (1, true));

    let deleted = fixture
        .client
        .post(format!(
            "{}/api/v1/workspace-operations",
            fixture.server.url()
        ))
        .header("cookie", &fixture.cookie)
        .json(&json!({"op":"close_pane","pane_id":other}))
        .send()
        .await
        .unwrap();
    assert_eq!(deleted.status(), 200);
    assert_eq!(restarted.selection(), (2, false));
    assert!(!second.selection().1);
    assert_eq!(outsider.selection(), (0, false));
    drop(connection);
    fixture.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn automatic_graph_observation_continues_without_a_viewer_or_session() {
    let fixture = AgentHttpFixture::new().await;
    let (mut connection, _) = connected(&fixture).await;
    let other = other_pane(&fixture, &mut connection).await;
    let unrelated = other_pane(&fixture, &mut connection).await;
    let shared = &fixture.server.shared;
    let context = shared.panes.agent_context();
    let selected = shared
        .panes
        .graph_owner_for_test(fixture.pane)
        .await
        .unwrap();
    let outsider = shared.panes.graph_owner_for_test(unrelated).await.unwrap();
    assert_eq!(context.physical_reads_for_test(), 0);
    send(&mut connection, edit(2, 0, vec![json!({
        "op":"add","from":fixture.pane,"to":other,"limit":10,"rule":{
            "kind":"trigger","on":"done","prompt":"続けて","output_lines":null,"when_busy":"wait",
        }
    })])).await;
    assert_eq!(reply(&mut connection, 2).await["result"]["revision"], 1);
    let initial = timeout(WAIT, async {
        loop {
            if let Some(state) = selected.state().await {
                break state;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .unwrap();
    drop(connection);
    let logout = fixture
        .client
        .post(format!("{}/api/v1/logout", fixture.server.url()))
        .header("cookie", &fixture.cookie)
        .send()
        .await
        .unwrap();
    assert_eq!(logout.status(), 200);
    assert!(!shared.auth.verify_session(Some(&fixture.secret())));
    let before = context.physical_reads_for_test();
    timeout(Duration::from_secs(5), async {
        loop {
            if let Some(state) = selected.state().await
                && state
                    .captured_at
                    .saturating_duration_since(initial.captured_at)
                    >= Duration::from_secs(3)
            {
                assert_eq!(state.run_id, initial.run_id);
                assert_eq!(state.agent_id, initial.agent_id);
                assert_eq!(state.completed, 0);
                assert!(context.physical_reads_for_test() > before);
                break;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    })
    .await
    .unwrap();
    assert_eq!(outsider.selection(), (0, false));
    assert_eq!(outsider.state().await, None);
    fixture.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn graph_completion_delivers_from_a_management_websocket_configuration() {
    let mut fixture = AgentHttpFixture::new().await;
    let (mut socket, _) = connected(&fixture).await;
    let ([(from, run), (to, _)], recorded) = graph_web_endpoints(&fixture, &mut socket).await;
    send(&mut socket, edit(2, 0, vec![json!({
        "op":"add","from":from,"to":to,"limit":1,
        "rule":{"kind":"trigger","on":"done","prompt":"WebSocket follow-up","output_lines":null,"when_busy":"wait"},
    })])).await;
    assert_eq!(reply(&mut socket, 2).await["result"]["revision"], 1);
    graph_web_completion(&fixture, &mut socket, from, run, to).await;
    drop(socket);

    let expected = b"\x1b[200~WebSocket follow-up\x1b[201~\r";
    timeout(WAIT, async {
        loop {
            let received = std::fs::read(&recorded).unwrap_or_default();
            assert!(expected.starts_with(&received), "{received:?}");
            if received == expected {
                break;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .unwrap();
    let (mut socket, _) = connected(&fixture).await;
    let status = get(&mut socket, 1).await;
    assert_eq!(status["result"]["revision"], 1);
    assert_eq!(status["result"]["links"][0]["paused"], true);
    let link = status["result"]["links"][0]["id"].clone();
    let runs = recorded_history(&mut socket, &link).await;
    assert_eq!(runs.len(), 1);
    assert_eq!(runs[0]["link_id"], link);
    assert_eq!(runs[0]["result"], "sent");
    assert_eq!(runs[0]["text"], "WebSocket follow-up");
    assert!(runs[0]["at_ms"].as_u64().unwrap() > 0);
    assert_eq!(
        history(&mut socket, 72, Some(json!({"limit":1}))).await,
        runs
    );
    drop(socket);
    fixture = restart_graph_fixture(fixture, [from, to]).await;
    let new_run = graph_current_run(&fixture, from).await;
    assert_ne!(new_run, run);
    let (mut socket, _) = connected(&fixture).await;
    assert_eq!(
        get(&mut socket, 1).await["result"]["links"][0]["paused"],
        true
    );
    assert!(history(&mut socket, 2, None).await.is_empty());
    graph_web_completion(&fixture, &mut socket, from, new_run, to).await;
    let source = fixture
        .server
        .shared
        .panes
        .graph_owner_for_test(from)
        .await
        .unwrap();
    timeout(WAIT, async {
        loop {
            if source
                .state()
                .await
                .is_some_and(|state| state.completed == 1)
            {
                break;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .unwrap();
    tokio::time::sleep(Duration::from_millis(1300)).await;
    assert!(std::fs::read(&recorded).unwrap().is_empty());
    let limited = recorded_history(&mut socket, &link).await;
    assert_eq!(limited.len(), 1);
    assert_eq!(limited[0]["result"], "skipped");
    assert_eq!(limited[0]["reason"], "limit");
    assert!(limited[0].get("text").is_none());
    send(
        &mut socket,
        edit(
            20,
            1,
            vec![json!({"op":"pause_link","id":link,"paused":false})],
        ),
    )
    .await;
    assert_eq!(reply(&mut socket, 20).await["result"]["revision"], 2);
    tokio::time::sleep(Duration::from_millis(400)).await;
    assert!(std::fs::read(&recorded).unwrap().is_empty());
    fixture
        .server
        .shared
        .panes
        .graph_owner_for_test(to)
        .await
        .unwrap()
        .omit_next_graph_receipt();
    graph_web_completion(&fixture, &mut socket, from, new_run, to).await;
    timeout(WAIT, async {
        loop {
            let received = std::fs::read(&recorded).unwrap();
            assert!(expected.starts_with(&received));
            if received == expected {
                break;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .unwrap();
    let runs = recorded_history(&mut socket, &link).await;
    assert_eq!(runs.len(), 2, "{runs:?}");
    assert_eq!(runs[0]["result"], "failed");
    assert_eq!(runs[0]["reason"], "write_unknown");
    assert!(runs[0].get("text").is_none());
    assert_eq!(&runs[1..], limited.as_slice());
    tokio::time::sleep(Duration::from_millis(350)).await;
    assert_eq!(history(&mut socket, 73, None).await, runs);
    let before_delete = get(&mut socket, 74).await;
    let revision = before_delete["result"]["revision"].as_u64().unwrap();
    send(
        &mut socket,
        edit(75, revision, vec![json!({"op":"remove","id":link})]),
    )
    .await;
    assert_eq!(reply(&mut socket, 75).await["result"]["links"], json!([]));
    assert!(
        history(&mut socket, 76, Some(json!({"link_id":link})))
            .await
            .is_empty()
    );
    drop(socket);
    fixture.finish().await;
}

async fn restart_graph_fixture(
    mut fixture: AgentHttpFixture,
    endpoints: [Uuid; 2],
) -> AgentHttpFixture {
    let report = fixture.server.shutdown().await.unwrap();
    assert!(report.complete);
    fixture.server = crate::runtime::Server::start(fixture.config.clone())
        .await
        .unwrap();
    let login = fixture
        .client
        .post(format!("{}/api/v1/login", fixture.server.url()))
        .json(&json!({"token":fixture.token.expose()}))
        .send()
        .await
        .unwrap();
    assert_eq!(login.status(), 200);
    fixture.cookie = login.headers()["set-cookie"]
        .to_str()
        .unwrap()
        .split(';')
        .next()
        .unwrap()
        .to_owned();
    for pane in endpoints {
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
    }
    fixture
}

async fn graph_current_run(fixture: &AgentHttpFixture, from: Uuid) -> Uuid {
    let status: Value = fixture
        .client
        .get(format!(
            "{}/api/v1/panes/{from}/status",
            fixture.server.url()
        ))
        .header("cookie", &fixture.cookie)
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    serde_json::from_value(status["run_id"].clone()).unwrap()
}

async fn graph_web_endpoints(
    fixture: &AgentHttpFixture,
    socket: &mut Socket,
) -> ([(Uuid, Uuid); 2], std::path::PathBuf) {
    let launched =
        crate::runtime::test_graph_pty::drawable_agent(&fixture.root.join("trigger-source"));
    let (receiver, recorded) =
        crate::runtime::test_graph_pty::recording_agent(&fixture.root.join("trigger-target"));
    let from = graph_web_start_pane(fixture, socket, launched).await;
    let to = graph_web_start_pane(fixture, socket, receiver).await;
    ([from, to], recorded)
}

async fn graph_web_start_pane(
    fixture: &AgentHttpFixture,
    socket: &mut Socket,
    program: std::path::PathBuf,
) -> (Uuid, Uuid) {
    let response = fixture
        .client
        .post(format!("{}/api/v1/workspaces", fixture.server.url()))
        .header("cookie", &fixture.cookie)
        .json(&json!({"cwd":fixture.root,"shell":program}))
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), 201);
    let workspace: Value = response.json().await.unwrap();
    let graph = rpc(socket, 1, None).await;
    let owner = graph["result"]["workspaces"]
        .as_array()
        .unwrap()
        .iter()
        .find(|entry| entry["workspace_id"] == workspace["workspace_id"])
        .unwrap();
    let terminal = &owner["tabs"][0]["panes"][0];
    let pane: Uuid = serde_json::from_value(terminal["pane_id"].clone()).unwrap();
    let run: Uuid = serde_json::from_value(terminal["run_id"].clone()).unwrap();
    (pane, run)
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn graph_approval_trigger_delivers_from_a_management_websocket() {
    assert_graph_web_approval(None).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn graph_approval_notice_delivers_from_a_management_websocket() {
    assert_graph_web_approval(Some("notify")).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn graph_approval_delegation_issues_after_the_full_pty_delivery() {
    assert_graph_web_approval(Some("delegate")).await;
}

async fn assert_graph_web_approval(mode: Option<&str>) {
    use crate::runtime::test_graph_pty::{CODEX_APPROVAL, CODEX_IDLE};
    use base64::Engine as _;
    use sodashitsu_agent_observation::Evidence;

    let mut fixture = AgentHttpFixture::new().await;
    let (mut socket, _) = connected(&fixture).await;
    let ([(from, run), (to, _)], recorded) = graph_web_endpoints(&fixture, &mut socket).await;
    let rule = if let Some(mode) = mode {
        json!({"kind":"approval","mode":mode,"output_lines":5})
    } else {
        json!({
            "kind":"trigger","on":"blocked","prompt":"Approval pending",
            "output_lines":null,"when_busy":"wait",
        })
    };
    send(
        &mut socket,
        edit(
            2,
            0,
            vec![json!({
                "op":"add","from":from,"to":to,"limit":1,"rule":rule,
            })],
        ),
    )
    .await;
    let saved = reply(&mut socket, 2).await;
    assert_eq!(saved["result"]["revision"], 1, "{saved}");
    let link = saved["result"]["links"][0]["id"].clone();
    let (mut limit_socket, _) = connected(&fixture).await;
    let limit_id = graph_limit_watch(&mut limit_socket, 1).await;
    let from_owner = fixture
        .server
        .shared
        .panes
        .graph_owner_for_test(from)
        .await
        .unwrap();
    let to_owner = fixture
        .server
        .shared
        .panes
        .graph_owner_for_test(to)
        .await
        .unwrap();
    let held_receipt = (mode == Some("delegate")).then(|| to_owner.pause_next_graph_receipt(false));
    let link_id: Uuid = serde_json::from_value(link.clone()).unwrap();
    let input = |bytes: &str| {
        json!({
            "pane_id": from,
            "run_id": run,
            "data_base64": base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(bytes),
        })
    };

    assert!(
        request(&mut socket, 3, "pane_input", Some(input(CODEX_IDLE)))
            .await
            .get("result")
            .is_some()
    );
    timeout(WAIT, async {
        loop {
            if from_owner
                .state()
                .await
                .is_some_and(|state| state.evidence == Evidence::ScreenIdle)
                && to_owner
                    .state()
                    .await
                    .is_some_and(|state| state.evidence == Evidence::ScreenIdle)
            {
                break;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .unwrap();

    for round in 1..=2 {
        assert!(
            request(&mut socket, 4, "pane_input", Some(input(CODEX_APPROVAL)))
                .await
                .get("result")
                .is_some()
        );
        timeout(WAIT, async {
            loop {
                if from_owner
                    .state()
                    .await
                    .is_some_and(|state| state.approval_round == Some(round))
                {
                    break;
                }
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
        })
        .await
        .unwrap();
        if round == 1 {
            assert!(
                request(&mut socket, 5, "pane_input", Some(input(CODEX_IDLE)))
                    .await
                    .get("result")
                    .is_some()
            );
            timeout(WAIT, async {
                loop {
                    if from_owner
                        .state()
                        .await
                        .is_some_and(|state| state.evidence == Evidence::ScreenIdle)
                    {
                        break;
                    }
                    tokio::time::sleep(Duration::from_millis(10)).await;
                }
            })
            .await
            .unwrap();
            tokio::time::sleep(Duration::from_millis(1050)).await;
            assert!(std::fs::read(&recorded).unwrap_or_default().is_empty());
            assert!(history(&mut socket, 6, None).await.is_empty());
            no_graph_limit(&mut limit_socket).await;
        }
    }

    let raw = timeout(WAIT, async {
        loop {
            let received = std::fs::read(&recorded).unwrap_or_default();
            if received.ends_with(b"\x1b[201~\r") {
                break received;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .unwrap();
    let text = std::str::from_utf8(&raw)
        .unwrap()
        .strip_prefix("\x1b[200~")
        .unwrap()
        .strip_suffix("\x1b[201~\r")
        .unwrap();
    let mut expected_history = text;
    let mut id = None;
    if mode.is_some() {
        assert!(text.starts_with("配下 "));
        assert!(text.contains(&format!("（{from}）が承認待ちです。画面の末尾（5 行）:")));
        assert!(text.contains("Would you like to run the following command?"));
        if let Some((receipt, release)) = held_receipt {
            timeout(WAIT, receipt).await.unwrap().unwrap();
            let prefix = "`sodactl agent reply-approval ";
            let (body, footer) = text.split_once(&format!("\n\n{prefix}")).unwrap();
            let (raw_id, _) = footer.split_once(" approve`").unwrap();
            let request = sodashitsu_protocol::pane_invocation::parse_id(raw_id).unwrap();
            assert!(text.contains(&format!("{prefix}{request} cancel`")));
            assert_eq!(
                fixture
                    .server
                    .shared
                    .panes
                    .graph_approval_for_test(link_id)
                    .await,
                None
            );
            assert!(history(&mut socket, 30, None).await.is_empty());
            release.send(()).unwrap();
            id = Some(request);
            expected_history = body;
        } else {
            assert!(text.ends_with("返答は利用者が行います（あなたは答えないでください）。"));
        }
    } else {
        assert_eq!(text, "Approval pending");
    }
    let runs = recorded_history(&mut socket, &link).await;
    assert_eq!(runs.len(), 1, "{runs:?}");
    assert_eq!(runs[0]["result"], "sent");
    assert_eq!(
        runs[0]["text"],
        expected_history.chars().take(200).collect::<String>()
    );
    assert_eq!(
        fixture
            .server
            .shared
            .panes
            .graph_approval_for_test(link_id)
            .await,
        id
    );
    assert_eq!(
        get(&mut socket, 7).await["result"]["links"][0]["paused"],
        true
    );
    tokio::time::sleep(Duration::from_millis(1050)).await;
    assert_eq!(std::fs::read(&recorded).unwrap(), raw);
    assert_eq!(history(&mut socket, 8, None).await, runs);
    assert_eq!(
        next_graph_limit(&mut limit_socket, "graph_limit_reached", &limit_id).await,
        limit_packet(&limit_id, &link),
    );
    no_graph_limit(&mut limit_socket).await;
    if id.is_some() {
        graph_screen_input(&mut socket, from, run, CODEX_IDLE).await;
        timeout(WAIT, async {
            while fixture
                .server
                .shared
                .panes
                .graph_approval_for_test(link_id)
                .await
                .is_some()
            {
                tokio::time::sleep(Duration::from_millis(15)).await;
            }
        })
        .await
        .unwrap();
    }
    drop(limit_socket);
    if mode == Some("notify") {
        send(
            &mut socket,
            edit(
                9,
                1,
                vec![json!({"op":"pause_link","id":link,"paused":false})],
            ),
        )
        .await;
        assert_eq!(reply(&mut socket, 9).await["result"]["revision"], 2);
        tokio::time::sleep(Duration::from_millis(1200)).await;
        assert_eq!(std::fs::read(&recorded).unwrap(), raw);
        assert_eq!(history(&mut socket, 10, None).await, runs);
        drop(socket);

        fixture = restart_graph_fixture(fixture, [from, to]).await;
        let restarted_run = graph_current_run(&fixture, from).await;
        assert_ne!(restarted_run, run);
        let (mut socket, _) = connected(&fixture).await;
        let mut blocked = input(CODEX_APPROVAL);
        blocked["run_id"] = json!(restarted_run);
        assert!(
            request(&mut socket, 11, "pane_input", Some(blocked))
                .await
                .get("result")
                .is_some()
        );
        let new_owner = fixture
            .server
            .shared
            .panes
            .graph_owner_for_test(from)
            .await
            .unwrap();
        timeout(WAIT, async {
            loop {
                if new_owner
                    .state()
                    .await
                    .is_some_and(|state| state.evidence == Evidence::ScreenBlocked)
                {
                    break;
                }
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
        })
        .await
        .unwrap();
        assert_eq!(new_owner.state().await.unwrap().approval_round, None);
        tokio::time::sleep(Duration::from_millis(1150)).await;
        assert!(std::fs::read(&recorded).unwrap().is_empty());
        assert!(history(&mut socket, 12, None).await.is_empty());
    } else {
        drop(socket);
    }
    fixture.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn graph_approval_delegation_needs_a_definitive_full_pty_receipt() {
    use crate::runtime::test_graph_pty::{CODEX_APPROVAL, CODEX_IDLE};
    use sodashitsu_agent_observation::Evidence;

    for reason in ["partial", "write_unknown", "unwritten"] {
        let fixture = AgentHttpFixture::new().await;
        let (mut socket, _) = connected(&fixture).await;
        let ([(from, run), (to, _)], recorded) = graph_web_endpoints(&fixture, &mut socket).await;
        send(
            &mut socket,
            edit(
                2,
                0,
                vec![json!({
                    "op":"add","from":from,"to":to,"limit":1,
                    "rule":{"kind":"approval","mode":"delegate","output_lines":5},
                })],
            ),
        )
        .await;
        let saved = reply(&mut socket, 2).await;
        let link = saved["result"]["links"][0]["id"].clone();
        let link_id = serde_json::from_value(link.clone()).unwrap();
        graph_screen_input(&mut socket, from, run, CODEX_IDLE).await;
        graph_screen_ready(&fixture, from, Evidence::ScreenIdle).await;
        graph_screen_ready(&fixture, to, Evidence::ScreenIdle).await;
        let owner = fixture
            .server
            .shared
            .panes
            .graph_owner_for_test(to)
            .await
            .unwrap();
        let before_input = (reason == "unwritten").then(|| owner.pause_next_graph_receipt(true));
        if reason == "write_unknown" {
            owner.omit_next_graph_receipt();
        }
        graph_screen_input(&mut socket, from, run, CODEX_APPROVAL).await;
        if let Some((ready, release)) = before_input {
            timeout(WAIT, ready).await.unwrap().unwrap();
            release.send(()).unwrap();
        } else if reason == "partial" {
            timeout(WAIT, async {
                loop {
                    let raw = std::fs::read(&recorded).unwrap_or_default();
                    if raw.ends_with(b"\x1b[201~") {
                        break;
                    }
                    assert!(
                        !raw.ends_with(b"\r"),
                        "submit arrived before partial was forced"
                    );
                    tokio::time::sleep(Duration::from_millis(10)).await;
                }
            })
            .await
            .unwrap();
            graph_screen_input(&mut socket, from, run, CODEX_IDLE).await;
        }
        let runs = recorded_history(&mut socket, &link).await;
        assert_eq!(runs.len(), 1, "{reason} {runs:?}");
        assert_eq!(runs[0]["result"], "failed", "{runs:?}");
        assert_eq!(runs[0]["reason"], reason, "{runs:?}");
        let raw = std::fs::read(&recorded).unwrap_or_default();
        if reason == "unwritten" {
            assert!(raw.is_empty());
        } else {
            assert!(String::from_utf8_lossy(&raw).contains("sodactl agent reply-approval"));
            assert!(raw.ends_with(if reason == "partial" {
                b"\x1b[201~".as_slice()
            } else {
                b"\x1b[201~\r".as_slice()
            }));
        }
        assert_eq!(
            fixture
                .server
                .shared
                .panes
                .graph_approval_for_test(link_id)
                .await,
            None
        );
        drop(socket);
        fixture.finish().await;
    }
}

async fn graph_web_completion(
    fixture: &AgentHttpFixture,
    socket: &mut Socket,
    from: Uuid,
    run: Uuid,
    to: Uuid,
) {
    use base64::Engine as _;
    use sodashitsu_agent_observation::Evidence;
    let from_owner = fixture
        .server
        .shared
        .panes
        .graph_owner_for_test(from)
        .await
        .unwrap();
    let to_owner = fixture
        .server
        .shared
        .panes
        .graph_owner_for_test(to)
        .await
        .unwrap();
    let idle = crate::runtime::test_graph_pty::CODEX_IDLE;
    let working = format!("{idle}\x1b[21;1H  ◦ Working (2s • esc to interrupt)\x1b[22;3H");
    let args = |bytes: &str| {
        json!({
            "pane_id":from,"run_id":run,
            "data_base64":base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(bytes),
        })
    };
    assert!(
        request(socket, 3, "pane_input", Some(args(idle)))
            .await
            .get("result")
            .is_some()
    );
    timeout(WAIT, async {
        loop {
            if from_owner
                .state()
                .await
                .is_some_and(|state| state.evidence == Evidence::ScreenIdle)
                && to_owner
                    .state()
                    .await
                    .is_some_and(|state| state.evidence == Evidence::ScreenIdle)
            {
                break;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .unwrap();
    assert!(
        request(socket, 4, "pane_input", Some(args(&working)))
            .await
            .get("result")
            .is_some()
    );
    timeout(WAIT, async {
        loop {
            if from_owner
                .state()
                .await
                .is_some_and(|state| state.evidence == Evidence::ScreenWorking)
            {
                break;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .unwrap();
    assert!(
        request(socket, 5, "pane_input", Some(args(idle)))
            .await
            .get("result")
            .is_some()
    );
}

async fn graph_result_watch(socket: &mut Socket, id: u32) -> Value {
    let packet = request(socket, id, "graph_history_watch", None).await;
    assert!(packet["result"]["subscription_id"].is_string(), "{packet}");
    packet["result"]["subscription_id"].clone()
}

async fn next_graph_result(socket: &mut Socket, expected: &str, subscription: &Value) -> Value {
    loop {
        let packet = receive(socket).await;
        if matches!(
            packet["event"].as_str(),
            Some("graph_fired" | "graph_history_gap")
        ) {
            assert_eq!(packet["event"], expected, "{packet}");
            assert_eq!(&packet["subscription_id"], subscription, "{packet}");
            return packet;
        }
    }
}

async fn no_graph_result(socket: &mut Socket) {
    assert!(
        timeout(Duration::from_millis(260), async {
            loop {
                let packet = receive(socket).await;
                if matches!(
                    packet["event"].as_str(),
                    Some("graph_fired" | "graph_history_gap")
                ) {
                    return packet;
                }
            }
        })
        .await
        .is_err(),
        "unexpected graph result"
    );
}

async fn graph_screen_input(socket: &mut Socket, pane: Uuid, run: Uuid, bytes: &str) {
    use base64::Engine as _;
    let reply = request(
        socket,
        40,
        "pane_input",
        Some(json!({
            "pane_id":pane,"run_id":run,
            "data_base64":base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(bytes),
        })),
    )
    .await;
    assert_eq!(reply["result"]["accepted_bytes"], bytes.len(), "{reply}");
}

async fn graph_screen_ready(
    fixture: &AgentHttpFixture,
    pane: Uuid,
    evidence: sodashitsu_agent_observation::Evidence,
) {
    let owner = fixture
        .server
        .shared
        .panes
        .graph_owner_for_test(pane)
        .await
        .unwrap();
    timeout(WAIT, async {
        loop {
            if owner
                .state()
                .await
                .is_some_and(|state| state.evidence == evidence)
            {
                break;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .unwrap();
}

async fn graph_result_test_log(fixture: &AgentHttpFixture, socket: &mut Socket) -> Uuid {
    let to = other_pane(fixture, socket).await;
    send(socket, edit(60, 0, vec![supervise(fixture.pane, to)])).await;
    let packet = reply(socket, 60).await;
    serde_json::from_value(packet["result"]["links"][0]["id"].clone()).unwrap()
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn graph_result_watch_ack_precedes_a_real_pty_completion_and_new_subscriptions_do_not_replay()
{
    use crate::runtime::test_graph_pty::CODEX_IDLE;
    use sodashitsu_agent_observation::Evidence;

    let fixture = AgentHttpFixture::new().await;
    let (mut control, _) = connected(&fixture).await;
    let ([(from, run), (to, _)], recorded) = graph_web_endpoints(&fixture, &mut control).await;
    send(&mut control, edit(2, 0, vec![json!({
        "op":"add","from":from,"to":to,"limit":1,
        "rule":{"kind":"trigger","on":"done","prompt":"watched completion","output_lines":null,"when_busy":"wait"}
    })])).await;
    let settings = reply(&mut control, 2).await;
    let link: Uuid = serde_json::from_value(settings["result"]["links"][0]["id"].clone()).unwrap();
    graph_screen_input(&mut control, from, run, CODEX_IDLE).await;
    graph_screen_ready(&fixture, from, Evidence::ScreenIdle).await;
    graph_screen_ready(&fixture, to, Evidence::ScreenIdle).await;

    let (mut second, _) = connected(&fixture).await;
    let second_id = graph_result_watch(&mut second, 4).await;
    let (mut spare, _) = connected(&fixture).await;
    let (mut first, lease) = connected(&fixture).await;
    let (paused, release) = fixture.server.shared.ws_output_test.pause_for(lease);
    send(&mut first, json!({"id":3,"method":"graph_history_watch"})).await;
    timeout(WAIT, paused).await.unwrap().unwrap();
    graph_web_completion(&fixture, &mut control, from, run, to).await;
    let sent = next_graph_result(&mut second, "graph_fired", &second_id).await;
    assert_eq!(sent["run"]["link_id"], json!(link));
    assert_eq!(sent["run"]["result"], "sent");
    assert_eq!(sent["run"]["text"], "watched completion");
    let expected = b"\x1b[200~watched completion\x1b[201~\r";
    timeout(WAIT, async {
        loop {
            let received = std::fs::read(&recorded).unwrap_or_default();
            assert!(expected.starts_with(&received), "{received:?}");
            if received == expected {
                break;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .unwrap();
    assert_eq!(
        history(&mut control, 5, None).await,
        vec![sent["run"].clone()]
    );
    release.send(()).unwrap();

    let first_id = loop {
        let packet = receive(&mut first).await;
        assert_ne!(packet["event"], "graph_fired", "{packet}");
        if packet["id"] == 3 {
            break packet["result"]["subscription_id"].clone();
        }
    };
    assert_ne!(first_id, second_id);
    let first_run = next_graph_result(&mut first, "graph_fired", &first_id).await;
    assert_eq!(first_run["sequence"], sent["sequence"]);
    assert_eq!(first_run["run"], sent["run"]);
    no_graph_result(&mut spare).await;

    assert_eq!(
        request(&mut first, 6, "graph_history_watch", None).await["error"]["code"],
        "capacity"
    );
    assert_eq!(
        request(&mut spare, 7, "graph_history_watch", Some(json!({}))).await["error"]["code"],
        "invalid_request"
    );
    assert_eq!(
        request(
            &mut first,
            8,
            "graph_history_unwatch",
            Some(json!({"subscription_id":second_id}))
        )
        .await["error"]["code"],
        "not_found"
    );
    assert_eq!(
        request(
            &mut first,
            9,
            "graph_history_unwatch",
            Some(json!({"subscription_id":first_id}))
        )
        .await["result"]["completed"],
        true
    );
    fixture
        .server
        .shared
        .panes
        .record_graph_result_for_test(link)
        .await;
    let after = next_graph_result(&mut second, "graph_fired", &second_id).await;
    assert_ne!(after["sequence"], sent["sequence"]);
    no_graph_result(&mut first).await;
    let changed = graph_result_watch(&mut first, 10).await;
    assert_ne!(changed, first_id);
    no_graph_result(&mut first).await;
    drop(first);
    let (mut replacement, new_lease) = connected(&fixture).await;
    assert_ne!(new_lease, lease);
    let latest = graph_result_watch(&mut replacement, 11).await;
    assert_ne!(latest, changed);
    no_graph_result(&mut replacement).await;
    assert_eq!(history(&mut replacement, 12, None).await.len(), 2);
    drop((control, second, spare, replacement));
    fixture.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn graph_result_watch_slow_subscriber_gets_one_gap_while_healthy_input_and_delivery_continue()
{
    let fixture = AgentHttpFixture::new().await;
    let (mut healthy, _) = connected(&fixture).await;
    let link = graph_result_test_log(&fixture, &mut healthy).await;
    let healthy_id = graph_result_watch(&mut healthy, 1).await;
    let (mut slow, slow_lease) = connected(&fixture).await;
    let (paused, release) = fixture.server.shared.ws_output_test.pause_for(slow_lease);
    send(&mut slow, json!({"id":2,"method":"graph_history_watch"})).await;
    timeout(WAIT, paused).await.unwrap().unwrap();
    for sequence in 0..65_u64 {
        fixture
            .server
            .shared
            .panes
            .record_graph_result_for_test(link)
            .await;
        let packet = next_graph_result(&mut healthy, "graph_fired", &healthy_id).await;
        assert_eq!(packet["sequence"], sequence.to_string());
    }
    graph_screen_input(&mut healthy, fixture.pane, fixture.run, "ordinary input\n").await;
    release.send(()).unwrap();
    let initial = loop {
        let packet = receive(&mut slow).await;
        assert_ne!(packet["event"], "graph_history_gap", "{packet}");
        if packet["id"] == 2 {
            break packet["result"]["subscription_id"].clone();
        }
    };
    next_graph_result(&mut slow, "graph_history_gap", &initial).await;
    fixture
        .server
        .shared
        .panes
        .record_graph_result_for_test(link)
        .await;
    next_graph_result(&mut healthy, "graph_fired", &healthy_id).await;
    no_graph_result(&mut slow).await;
    let new_id = graph_result_watch(&mut slow, 3).await;
    assert_ne!(initial, new_id);
    assert_eq!(
        history(&mut slow, 4, Some(json!({"link_id":link})))
            .await
            .len(),
        50
    );
    fixture
        .server
        .shared
        .panes
        .record_graph_result_for_test(link)
        .await;
    next_graph_result(&mut slow, "graph_fired", &new_id).await;
    drop((healthy, slow));
    fixture.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn graph_result_watch_orders_waiting_and_resolved_from_a_real_approval() {
    use crate::runtime::test_graph_pty::{CODEX_APPROVAL, CODEX_IDLE, drawable_agent};
    use sodashitsu_agent_observation::Evidence;

    let fixture = AgentHttpFixture::new().await;
    let (mut control, _) = connected(&fixture).await;
    let (from, from_run) = graph_web_start_pane(
        &fixture,
        &mut control,
        drawable_agent(&fixture.root.join("approval-watch-source")),
    )
    .await;
    let (to, to_run) = graph_web_start_pane(
        &fixture,
        &mut control,
        drawable_agent(&fixture.root.join("approval-watch-target")),
    )
    .await;
    send(
        &mut control,
        edit(
            2,
            0,
            vec![json!({
                "op":"add","from":from,"to":to,"limit":1,
                "rule":{"kind":"approval","mode":"notify","output_lines":5}
            })],
        ),
    )
    .await;
    let settings = reply(&mut control, 2).await;
    let link = settings["result"]["links"][0]["id"].clone();
    assert!(link.is_string());
    let (mut first, _) = connected(&fixture).await;
    let first_id = graph_result_watch(&mut first, 3).await;
    let (mut second, _) = connected(&fixture).await;
    let second_id = graph_result_watch(&mut second, 4).await;

    let working = format!("{CODEX_IDLE}\x1b[21;1H  ◦ Working (2s • esc to interrupt)\x1b[22;3H");
    graph_screen_input(&mut control, to, to_run, &working).await;
    graph_screen_input(&mut control, from, from_run, CODEX_IDLE).await;
    graph_screen_ready(&fixture, from, Evidence::ScreenIdle).await;
    graph_screen_ready(&fixture, to, Evidence::ScreenWorking).await;
    graph_screen_input(&mut control, from, from_run, CODEX_APPROVAL).await;
    let waiting = next_graph_result(&mut first, "graph_fired", &first_id).await;
    assert_eq!(waiting["run"]["link_id"], link);
    assert_eq!(waiting["run"]["result"], "waiting");
    let second_waiting = next_graph_result(&mut second, "graph_fired", &second_id).await;
    assert_eq!(second_waiting["run"], waiting["run"]);
    assert_eq!(second_waiting["sequence"], waiting["sequence"]);

    graph_screen_input(&mut control, from, from_run, CODEX_IDLE).await;
    graph_screen_ready(&fixture, from, Evidence::ScreenIdle).await;
    let skipped = next_graph_result(&mut first, "graph_fired", &first_id).await;
    assert_eq!(skipped["run"]["link_id"], link);
    assert_eq!(skipped["run"]["result"], "skipped");
    assert!(
        matches!(
            skipped["run"]["reason"].as_str(),
            Some("resolved" | "source_changed")
        ),
        "{skipped}"
    );
    assert_eq!(
        skipped["sequence"]
            .as_str()
            .unwrap()
            .parse::<u64>()
            .unwrap(),
        waiting["sequence"]
            .as_str()
            .unwrap()
            .parse::<u64>()
            .unwrap()
            + 1,
    );
    let second_skipped = next_graph_result(&mut second, "graph_fired", &second_id).await;
    assert_eq!(second_skipped["run"], skipped["run"]);
    assert_eq!(second_skipped["sequence"], skipped["sequence"]);
    assert_eq!(
        history(&mut control, 61, Some(json!({"link_id":link}))).await,
        vec![skipped["run"].clone(), waiting["run"].clone()],
    );
    drop((control, first, second));
    fixture.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn graph_result_watch_discards_a_held_result_after_a_line_is_deleted_or_connection_is_revoked()
 {
    for remove in [true, false] {
        let fixture = AgentHttpFixture::new().await;
        let (mut control, _) = connected(&fixture).await;
        let link = graph_result_test_log(&fixture, &mut control).await;
        let (mut socket, lease) = connected(&fixture).await;
        let old_id = graph_result_watch(&mut socket, 1).await;
        let (paused, release) = fixture.server.shared.ws_output_test.pause_for(lease);
        fixture
            .server
            .shared
            .panes
            .record_graph_result_for_test(link)
            .await;
        timeout(WAIT, paused).await.unwrap().unwrap();
        if remove {
            send(
                &mut control,
                edit(63, 1, vec![json!({"op":"remove","id":link})]),
            )
            .await;
            assert_eq!(reply(&mut control, 63).await["result"]["links"], json!([]));
            release.send(()).unwrap();
            no_graph_result(&mut socket).await;
            assert!(history(&mut socket, 64, None).await.is_empty());
            assert_eq!(
                request(
                    &mut socket,
                    65,
                    "graph_history_unwatch",
                    Some(json!({"subscription_id":old_id}))
                )
                .await["result"]["completed"],
                true,
            );
        } else {
            fixture
                .server
                .shared
                .clients
                .cancel_connection_for_test(lease);
            release.send(()).unwrap();
            timeout(WAIT, async {
                while let Some(Ok(frame)) = socket.next().await {
                    if let Message::Text(text) = frame {
                        let packet: Value = serde_json::from_str(&text).unwrap();
                        assert_ne!(packet["event"], "graph_fired");
                    }
                }
            })
            .await
            .unwrap();
            let (mut new, _) = connected(&fixture).await;
            let fresh_id = graph_result_watch(&mut new, 1).await;
            assert_ne!(fresh_id, old_id);
            no_graph_result(&mut new).await;
            assert_eq!(history(&mut new, 2, None).await.len(), 1);
        }
        drop((socket, control));
        fixture.finish().await;
    }
}

async fn graph_limit_watch(socket: &mut Socket, id: u32) -> Value {
    let packet = request(socket, id, "graph_limit_watch", None).await;
    assert!(packet["result"]["subscription_id"].is_string(), "{packet}");
    packet["result"]["subscription_id"].clone()
}

async fn next_graph_limit(socket: &mut Socket, expected: &str, subscription: &Value) -> Value {
    loop {
        let packet = receive(socket).await;
        if matches!(
            packet["event"].as_str(),
            Some("graph_limit_reached" | "graph_limit_gap")
        ) {
            assert_eq!(packet["event"], expected, "{packet}");
            assert_eq!(&packet["subscription_id"], subscription, "{packet}");
            return packet;
        }
    }
}

async fn no_graph_limit(socket: &mut Socket) {
    assert!(
        timeout(Duration::from_millis(260), async {
            loop {
                let packet = receive(socket).await;
                if matches!(
                    packet["event"].as_str(),
                    Some("graph_limit_reached" | "graph_limit_gap")
                ) {
                    return packet;
                }
            }
        })
        .await
        .is_err(),
        "unexpected graph limit notification",
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn graph_limit_watch_acknowledges_first_and_only_unwatches_its_own_id() {
    let fixture = AgentHttpFixture::new().await;
    let (mut socket, lease) = connected(&fixture).await;
    let source = Uuid::new_v4();
    let log = graph_result_watch(&mut socket, 1).await;
    let (paused, release) = fixture.server.shared.ws_output_test.pause_for(lease);
    send(&mut socket, json!({"id":2,"method":"graph_limit_watch"})).await;
    timeout(WAIT, paused).await.unwrap().unwrap();
    fixture
        .server
        .shared
        .panes
        .send_graph_limit_for_test(source, 1);
    release.send(()).unwrap();

    let registered = loop {
        let packet = receive(&mut socket).await;
        assert_ne!(packet["event"], "graph_limit_reached", "{packet}");
        if packet["id"] == 2 {
            break packet["result"]["subscription_id"].clone();
        }
    };
    assert!(registered.is_string());
    assert_ne!(registered, log);
    assert_eq!(
        next_graph_limit(&mut socket, "graph_limit_reached", &registered).await,
        json!({"event":"graph_limit_reached","subscription_id":registered,"link_id":source,"limit":1})
    );
    no_graph_limit(&mut socket).await;

    assert_eq!(
        request(&mut socket, 3, "graph_limit_watch", None).await["error"]["code"],
        "capacity",
    );
    assert_eq!(
        request(
            &mut socket,
            4,
            "graph_limit_unwatch",
            Some(json!({"subscription_id":log}))
        )
        .await["error"]["code"],
        "not_found",
    );
    assert_eq!(
        request(
            &mut socket,
            5,
            "graph_limit_unwatch",
            Some(json!({"subscription_id":registered}))
        )
        .await["result"],
        json!({"completed":true}),
    );
    let latest = graph_limit_watch(&mut socket, 6).await;
    assert_ne!(registered, latest);
    no_graph_limit(&mut socket).await;
    assert_eq!(
        request(
            &mut socket,
            7,
            "graph_history_unwatch",
            Some(json!({"subscription_id":log}))
        )
        .await["result"],
        json!({"completed":true}),
    );
    assert!(rpc(&mut socket, 8, None).await["result"]["workspaces"].is_array());
    drop(socket);
    fixture.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn graph_limit_watch_slow_subscription_gaps_without_stopping_history_or_another_client() {
    let fixture = AgentHttpFixture::new().await;
    let (mut healthy, _) = connected(&fixture).await;
    let link = graph_result_test_log(&fixture, &mut healthy).await;
    let healthy_limit = graph_limit_watch(&mut healthy, 2).await;
    let (mut slow, lease) = connected(&fixture).await;
    let history_id = graph_result_watch(&mut slow, 1).await;
    let (paused, release) = fixture.server.shared.ws_output_test.pause_for(lease);
    send(&mut slow, json!({"id":2,"method":"graph_limit_watch"})).await;
    timeout(WAIT, paused).await.unwrap().unwrap();
    for limit in 1..=65_u16 {
        fixture
            .server
            .shared
            .panes
            .send_graph_limit_for_test(link, limit);
        let event = next_graph_limit(&mut healthy, "graph_limit_reached", &healthy_limit).await;
        assert_eq!(event["limit"], limit);
    }
    release.send(()).unwrap();
    let prior = loop {
        let packet = receive(&mut slow).await;
        assert_ne!(packet["event"], "graph_limit_gap", "{packet}");
        assert_ne!(packet["event"], "graph_limit_reached", "{packet}");
        if packet["id"] == 2 {
            break packet["result"]["subscription_id"].clone();
        }
    };
    assert_eq!(
        next_graph_limit(&mut slow, "graph_limit_gap", &prior).await,
        json!({"event":"graph_limit_gap","subscription_id":prior})
    );
    fixture
        .server
        .shared
        .panes
        .send_graph_limit_for_test(link, 66);
    let live = next_graph_limit(&mut healthy, "graph_limit_reached", &healthy_limit).await;
    assert_eq!(live["limit"], 66);
    no_graph_limit(&mut slow).await;

    fixture
        .server
        .shared
        .panes
        .record_graph_result_for_test(link)
        .await;
    let event = next_graph_result(&mut slow, "graph_fired", &history_id).await;
    assert_eq!(event["run"]["link_id"], link.to_string());
    assert_eq!(
        history(&mut slow, 3, None).await,
        vec![event["run"].clone()]
    );
    let fresh = graph_limit_watch(&mut slow, 4).await;
    assert_ne!(fresh, prior);
    fixture
        .server
        .shared
        .panes
        .send_graph_limit_for_test(link, 67);
    let live = next_graph_limit(&mut slow, "graph_limit_reached", &fresh).await;
    assert_eq!(live["limit"], 67);
    drop((healthy, slow));
    fixture.finish().await;
}

async fn add_limit_trigger(
    socket: &mut Socket,
    from: Uuid,
    to: Uuid,
    limit: u16,
    text: &str,
) -> Value {
    send(socket, edit(20, 0, vec![json!({
        "op":"add","from":from,"to":to,"limit":limit,
        "rule":{"kind":"trigger","on":"done","prompt":text,"output_lines":null,"when_busy":"wait"},
    })])).await;
    let settings = reply(socket, 20).await;
    assert_eq!(settings["result"]["revision"], 1, "{settings}");
    settings["result"]["links"][0]["id"].clone()
}

async fn wait_for_graph_bytes(path: &std::path::Path, expected: &[u8]) {
    timeout(WAIT, async {
        loop {
            let actual = std::fs::read(path).unwrap_or_default();
            assert!(expected.starts_with(&actual), "{actual:?}");
            if actual == expected {
                break;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .unwrap();
}

fn limit_packet(subscription: &Value, link: &Value) -> Value {
    json!({"event":"graph_limit_reached","subscription_id":subscription,"link_id":link,"limit":1})
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn graph_limit_reaches_two_current_sockets_after_enter_and_again_only_after_reset() {
    let mut fixture = AgentHttpFixture::new().await;
    let (mut control, _) = connected(&fixture).await;
    let ([(from, run), (to, _)], recorded) = graph_web_endpoints(&fixture, &mut control).await;
    let link = add_limit_trigger(&mut control, from, to, 1, "durable limit").await;
    let (mut first, _) = connected(&fixture).await;
    let history_id = graph_result_watch(&mut first, 1).await;
    let first_id = graph_limit_watch(&mut first, 2).await;
    let (mut second, _) = connected(&fixture).await;
    let second_id = graph_limit_watch(&mut second, 1).await;
    let body = b"\x1b[200~durable limit\x1b[201~";
    let delivered = [body.as_slice(), b"\r"].concat();
    graph_web_completion(&fixture, &mut control, from, run, to).await;
    wait_for_graph_bytes(&recorded, body).await;
    assert_eq!(
        get(&mut control, 21).await["result"]["links"][0]["paused"],
        true,
        "the final slot is already reserved while Enter is pending",
    );
    no_graph_limit(&mut second).await;
    assert_eq!(std::fs::read(&recorded).unwrap(), body);

    let notice = next_graph_limit(&mut second, "graph_limit_reached", &second_id).await;
    assert_eq!(notice, limit_packet(&second_id, &link));
    wait_for_graph_bytes(&recorded, &delivered).await;
    let mut history_run = None;
    let mut limit_seen = false;
    while history_run.is_none() || !limit_seen {
        let packet = receive(&mut first).await;
        match packet["event"].as_str() {
            Some("graph_fired") => {
                assert!(history_run.is_none(), "{packet}");
                assert_eq!(packet["subscription_id"], history_id);
                history_run = Some(packet["run"].clone());
            }
            Some("graph_limit_reached") => {
                assert!(!limit_seen, "{packet}");
                assert_eq!(packet, limit_packet(&first_id, &link));
                limit_seen = true;
            }
            _ => {}
        }
    }
    let history_run = history_run.unwrap();
    assert_eq!(history_run["result"], "sent");
    assert_eq!(history_run["text"], "durable limit");
    assert_eq!(
        recorded_history(&mut control, &link).await,
        vec![history_run]
    );
    no_graph_limit(&mut second).await;

    send(
        &mut control,
        edit(
            22,
            1,
            vec![json!({
                "op":"pause_link","id":link,"paused":false,
            })],
        ),
    )
    .await;
    let reset = reply(&mut control, 22).await;
    assert_eq!(reset["result"]["links"][0]["paused"], false, "{reset}");
    // The recording PTY stays idle. Let this delivery's assumed busy window end.
    tokio::time::sleep(Duration::from_millis(5100)).await;
    graph_web_completion(&fixture, &mut control, from, run, to).await;
    let twice = [delivered.as_slice(), delivered.as_slice()].concat();
    wait_for_graph_bytes(&recorded, &twice).await;
    assert_eq!(
        next_graph_limit(&mut second, "graph_limit_reached", &second_id).await,
        limit_packet(&second_id, &link)
    );
    assert_eq!(recorded_history(&mut control, &link).await.len(), 2);
    no_graph_limit(&mut second).await;
    drop((control, first, second));

    fixture = restart_graph_fixture(fixture, [from, to]).await;
    let (mut resumed, _) = connected(&fixture).await;
    let fresh = graph_limit_watch(&mut resumed, 30).await;
    assert_ne!(fresh, second_id);
    let state = get(&mut resumed, 31).await;
    assert_eq!(state["result"]["links"][0]["paused"], true, "{state}");
    assert!(history(&mut resumed, 32, None).await.is_empty());
    no_graph_limit(&mut resumed).await;
    drop(resumed);
    fixture.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn graph_limit_reached_is_discarded_when_a_captured_notice_loses_its_line_or_session() {
    for action in ["edit", "delete", "logout"] {
        let fixture = AgentHttpFixture::new().await;
        let (mut control, _) = connected(&fixture).await;
        let ([(from, run), (to, _)], recorded) = graph_web_endpoints(&fixture, &mut control).await;
        let link = add_limit_trigger(&mut control, from, to, 1, "private notice").await;
        let (mut listener, connection) = connected(&fixture).await;
        let subscription = graph_limit_watch(&mut listener, 21).await;
        let (paused, release) = fixture.server.shared.ws_output_test.pause_for(connection);
        graph_web_completion(&fixture, &mut control, from, run, to).await;
        wait_for_graph_bytes(&recorded, b"\x1b[200~private notice\x1b[201~\r").await;
        timeout(WAIT, paused).await.unwrap().unwrap();
        if action == "logout" {
            let response = fixture
                .client
                .post(format!("{}/api/v1/logout", fixture.server.url()))
                .header("cookie", &fixture.cookie)
                .send()
                .await
                .unwrap();
            assert_eq!(response.status(), 200);
            release.send(()).unwrap();
            timeout(WAIT, async {
                while let Some(Ok(frame)) = listener.next().await {
                    if let Message::Text(text) = frame {
                        let packet: Value = serde_json::from_str(&text).unwrap();
                        assert_ne!(packet["event"], "graph_limit_reached", "{packet}");
                    }
                }
            })
            .await
            .unwrap();
        } else {
            let operation = if action == "delete" {
                json!({"op":"remove","id":link})
            } else {
                json!({
                    "op":"edit","id":link,"limit":2,
                    "rule":{"kind":"trigger","on":"done","prompt":"private notice",
                        "output_lines":null,"when_busy":"wait"}
                })
            };
            send(&mut control, edit(22, 1, vec![operation])).await;
            let result = reply(&mut control, 22).await;
            assert_eq!(result["result"]["revision"], 2, "{result}");
            release.send(()).unwrap();
            no_graph_limit(&mut listener).await;
            assert_eq!(
                request(
                    &mut listener,
                    23,
                    "graph_limit_unwatch",
                    Some(json!({"subscription_id":subscription})),
                )
                .await["result"],
                json!({"completed":true})
            );
            assert!(rpc(&mut listener, 24, None).await["result"]["workspaces"].is_array());
        }
        drop((control, listener));
        fixture.finish().await;
    }
}

fn edited_trigger_limit(link: &Value, limit: u16, text: &str) -> Value {
    json!({
        "op":"edit","id":link,"limit":limit,"rule":{
            "kind":"trigger","on":"done","prompt":text,"output_lines":null,"when_busy":"wait",
        },
    })
}

async fn limit_free_reply(socket: &mut Socket, id: u32) -> Value {
    loop {
        let packet = receive(socket).await;
        assert_ne!(packet["event"], "graph_limit_reached", "{packet}");
        if packet["id"] == id {
            return packet;
        }
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn lowered_graph_limit_follows_durable_save_and_excludes_its_physical_origin() {
    let mut fixture = AgentHttpFixture::new().await;
    let (mut editor, editor_connection) = connected(&fixture).await;
    let ([(from, run), (to, _)], recorded) = graph_web_endpoints(&fixture, &mut editor).await;
    let link = add_limit_trigger(&mut editor, from, to, 3, "manual cap").await;
    let (mut peer, peer_connection) = connected(&fixture).await;
    assert_ne!(peer_connection, editor_connection);
    let peer_id = graph_limit_watch(&mut peer, 21).await;
    let _editor_id = graph_limit_watch(&mut editor, 21).await;

    graph_web_completion(&fixture, &mut editor, from, run, to).await;
    wait_for_graph_bytes(&recorded, b"\x1b[200~manual cap\x1b[201~\r").await;
    assert_eq!(
        recorded_history(&mut editor, &link).await[0]["result"],
        "sent"
    );
    assert_eq!(
        get(&mut editor, 22).await["result"]["links"][0]["paused"],
        false
    );

    // The target remains idle and the delivery engine keeps an assumed busy period.
    tokio::time::sleep(Duration::from_millis(5100)).await;
    graph_web_completion(&fixture, &mut editor, from, run, to).await;
    let twice = [b"\x1b[200~manual cap\x1b[201~\r".as_slice(); 2].concat();
    wait_for_graph_bytes(&recorded, &twice).await;
    timeout(WAIT, async {
        while history(&mut editor, 30, None).await.len() != 2 {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .unwrap();

    let make_edit = |id, revision, limit| {
        edit(
            id,
            revision,
            vec![edited_trigger_limit(&link, limit, "manual cap")],
        )
    };
    for (id, revision, limit) in [(23, 1, 3), (24, 2, 4)] {
        send(&mut editor, make_edit(id, revision, limit)).await;
        let status = limit_free_reply(&mut editor, id).await;
        assert_eq!(status["result"]["revision"], revision + 1);
        assert_eq!(status["result"]["links"][0]["paused"], false);
    }
    send(&mut editor, make_edit(25, 1, 1)).await;
    assert_eq!(
        limit_free_reply(&mut editor, 25).await["error"]["code"],
        "revision_conflict"
    );
    fixture.server.shared.files.reject_next_graph_save(false);
    send(&mut editor, make_edit(26, 3, 1)).await;
    assert_eq!(
        limit_free_reply(&mut editor, 26).await["error"]["code"],
        "unavailable"
    );
    no_graph_limit(&mut peer).await;

    let (saving, finish_save) = fixture.server.shared.files.pause_next_graph_save(false);
    let mut global_then_lower = global_pause();
    global_then_lower.push(edited_trigger_limit(&link, 2, "manual cap"));
    send(&mut editor, edit(27, 3, global_then_lower)).await;
    timeout(WAIT, saving).await.unwrap().unwrap();
    no_graph_limit(&mut peer).await;
    finish_save.send(()).unwrap();
    let saved = limit_free_reply(&mut editor, 27).await;
    assert_eq!(saved["result"]["revision"], 4, "{saved}");
    assert_eq!(saved["result"]["paused"], true, "{saved}");
    assert_eq!(saved["result"]["links"][0]["paused"], true, "{saved}");
    let mut expected = limit_packet(&peer_id, &link);
    expected["limit"] = json!(2);
    assert_eq!(
        next_graph_limit(&mut peer, "graph_limit_reached", &peer_id).await,
        expected
    );
    assert_eq!(get(&mut peer, 22).await["result"], saved["result"]);
    no_graph_limit(&mut peer).await;
    no_graph_limit(&mut editor).await;
    // The same line was already stopped at its cap before the second lowering.
    send(&mut editor, make_edit(31, 4, 1)).await;
    let lowered_again = limit_free_reply(&mut editor, 31).await;
    assert_eq!(lowered_again["result"]["revision"], 5, "{lowered_again}");
    assert_eq!(lowered_again["result"]["links"][0]["paused"], true);
    assert_eq!(lowered_again["result"]["links"][0]["limit"], 1);
    no_graph_limit(&mut peer).await;
    drop((editor, peer));

    fixture = restart_graph_fixture(fixture, [from, to]).await;
    let (mut resumed, _) = connected(&fixture).await;
    let _fresh = graph_limit_watch(&mut resumed, 28).await;
    let settings = get(&mut resumed, 29).await;
    assert_eq!(settings["result"], lowered_again["result"]);
    no_graph_limit(&mut resumed).await;
    drop(resumed);
    fixture.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn lowered_graph_limit_pending_slot_notifies_everyone_only_after_a_possible_write() {
    for revoke_input in [false, true] {
        let fixture = AgentHttpFixture::new().await;
        let (mut editor, _) = connected(&fixture).await;
        let ([(from, run), (to, _)], recorded) = graph_web_endpoints(&fixture, &mut editor).await;
        let link = add_limit_trigger(&mut editor, from, to, 3, "pending cap").await;
        let (mut peer, _) = connected(&fixture).await;
        let editor_id = graph_limit_watch(&mut editor, 21).await;
        let peer_id = graph_limit_watch(&mut peer, 21).await;

        let owner = fixture
            .server
            .shared
            .panes
            .graph_owner_for_test(to)
            .await
            .unwrap();
        let (receipt, release) = owner.pause_next_graph_receipt(revoke_input);
        graph_web_completion(&fixture, &mut editor, from, run, to).await;
        timeout(WAIT, receipt).await.unwrap().unwrap();
        let expected = if revoke_input {
            b"".as_slice()
        } else {
            b"\x1b[200~pending cap\x1b[201~\r".as_slice()
        };
        wait_for_graph_bytes(&recorded, expected).await;
        assert!(history(&mut editor, 22, None).await.is_empty());

        send(
            &mut editor,
            edit(23, 1, vec![edited_trigger_limit(&link, 1, "pending cap")]),
        )
        .await;
        let saved = limit_free_reply(&mut editor, 23).await;
        assert_eq!(saved["result"]["revision"], 2, "{saved}");
        assert_eq!(saved["result"]["links"][0]["paused"], true, "{saved}");
        no_graph_limit(&mut peer).await;
        no_graph_limit(&mut editor).await;
        release.send(()).unwrap();
        if revoke_input {
            let runs = recorded_history(&mut editor, &link).await;
            assert_eq!(runs[0]["result"], "failed");
            assert_eq!(runs[0]["reason"], "unwritten");
            assert_eq!(
                get(&mut editor, 24).await["result"]["links"][0]["paused"],
                false
            );
        } else {
            for (socket, subscription) in [(&mut editor, &editor_id), (&mut peer, &peer_id)] {
                assert_eq!(
                    next_graph_limit(socket, "graph_limit_reached", subscription).await,
                    limit_packet(subscription, &link),
                );
            }
            let runs = recorded_history(&mut editor, &link).await;
            assert_eq!(runs[0]["result"], "sent");
            assert_eq!(
                get(&mut editor, 24).await["result"]["links"][0]["paused"],
                true
            );
        }
        no_graph_limit(&mut editor).await;
        no_graph_limit(&mut peer).await;
        assert_eq!(std::fs::read(&recorded).unwrap(), expected);
        drop((editor, peer));
        fixture.finish().await;
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn lowered_graph_limit_rechecks_the_current_rule_endpoints_and_recipient() {
    for action in ["other", "rule", "endpoint", "logout"] {
        let fixture = AgentHttpFixture::new().await;
        let (mut editor, _) = connected(&fixture).await;
        let ([(from, run), (to, _)], recorded) = graph_web_endpoints(&fixture, &mut editor).await;
        let link = add_limit_trigger(&mut editor, from, to, 3, "notice fence").await;
        send(
            &mut editor,
            edit(21, 1, vec![supervise(fixture.pane, from)]),
        )
        .await;
        let unrelated = reply(&mut editor, 21).await["result"]["links"][1]["id"].clone();
        assert!(unrelated.is_string());
        graph_web_completion(&fixture, &mut editor, from, run, to).await;
        wait_for_graph_bytes(&recorded, b"\x1b[200~notice fence\x1b[201~\r").await;
        assert_eq!(
            recorded_history(&mut editor, &link).await[0]["result"],
            "sent"
        );

        let (mut peer, peer_connection) = connected(&fixture).await;
        let peer_id = graph_limit_watch(&mut peer, 22).await;
        let (waiting, release) = fixture
            .server
            .shared
            .ws_output_test
            .pause_for(peer_connection);
        send(
            &mut editor,
            edit(23, 2, vec![edited_trigger_limit(&link, 1, "notice fence")]),
        )
        .await;
        assert_eq!(reply(&mut editor, 23).await["result"]["revision"], 3);
        timeout(WAIT, waiting).await.unwrap().unwrap();

        match action {
            "endpoint" => {
                let closed = fixture
                    .client
                    .post(format!(
                        "{}/api/v1/workspace-operations",
                        fixture.server.url()
                    ))
                    .header("cookie", &fixture.cookie)
                    .json(&json!({"op":"close_pane","pane_id":to}))
                    .send()
                    .await
                    .unwrap();
                assert!(closed.status().is_success(), "{}", closed.status());
                let links = get(&mut editor, 24).await;
                assert_eq!(links["result"]["links"][0]["id"], unrelated, "{links}");
                assert_eq!(
                    links["result"]["links"].as_array().unwrap().len(),
                    1,
                    "{links}"
                );
            }
            "logout" => {
                let result = fixture
                    .client
                    .post(format!("{}/api/v1/logout", fixture.server.url()))
                    .header("cookie", &fixture.cookie)
                    .send()
                    .await
                    .unwrap();
                assert_eq!(result.status(), 200);
            }
            "other" | "rule" => {
                let operation = if action == "other" {
                    json!({"op":"edit","id":unrelated,"limit":20,"rule":{"kind":"supervise"}})
                } else {
                    edited_trigger_limit(&link, 1, "new rule at the same limit")
                };
                send(&mut editor, edit(24, 3, vec![operation])).await;
                assert_eq!(reply(&mut editor, 24).await["result"]["revision"], 4);
            }
            _ => unreachable!(),
        }
        release.send(()).unwrap();
        if action == "logout" {
            timeout(WAIT, async {
                while let Some(Ok(frame)) = peer.next().await {
                    if let Message::Text(text) = frame {
                        let packet: Value = serde_json::from_str(&text).unwrap();
                        assert_ne!(packet["event"], "graph_limit_reached", "{packet}");
                    }
                }
            })
            .await
            .unwrap();
        } else {
            if action == "other" {
                assert_eq!(
                    next_graph_limit(&mut peer, "graph_limit_reached", &peer_id).await,
                    limit_packet(&peer_id, &link),
                );
            }
            no_graph_limit(&mut peer).await;
            let removed = request(
                &mut peer,
                25,
                "graph_limit_unwatch",
                Some(json!({"subscription_id":peer_id})),
            )
            .await;
            assert_eq!(removed["result"], json!({"completed":true}));
            assert!(rpc(&mut peer, 26, None).await["result"]["workspaces"].is_array());
        }
        drop((editor, peer));
        fixture.finish().await;
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn lowered_graph_limit_does_not_notify_on_uncertain_save_or_individual_pause() {
    for uncertain_save in [true, false] {
        let fixture = AgentHttpFixture::new().await;
        let (mut editor, _) = connected(&fixture).await;
        let ([(from, run), (to, _)], recorded) = graph_web_endpoints(&fixture, &mut editor).await;
        let link = add_limit_trigger(&mut editor, from, to, 3, "quiet edit").await;
        let (mut peer, _) = connected(&fixture).await;
        let _peer_id = graph_limit_watch(&mut peer, 21).await;
        let _editor_id = graph_limit_watch(&mut editor, 21).await;
        graph_web_completion(&fixture, &mut editor, from, run, to).await;
        wait_for_graph_bytes(&recorded, b"\x1b[200~quiet edit\x1b[201~\r").await;
        assert_eq!(
            recorded_history(&mut editor, &link).await[0]["result"],
            "sent"
        );

        let mut changes = vec![edited_trigger_limit(&link, 1, "quiet edit")];
        if uncertain_save {
            fixture.server.shared.files.reject_next_graph_save(true);
        } else {
            changes.push(json!({"op":"pause_link","id":link,"paused":true}));
        }
        send(&mut editor, edit(22, 1, changes)).await;
        let outcome = limit_free_reply(&mut editor, 22).await;
        if uncertain_save {
            assert_eq!(outcome["error"]["code"], "outcome_unknown");
        } else {
            assert_eq!(outcome["result"]["links"][0]["paused"], true);
        }
        let latest = get(&mut peer, 23).await;
        assert_eq!(latest["result"]["revision"], 2);
        assert_eq!(latest["result"]["links"][0]["paused"], true);
        no_graph_limit(&mut peer).await;
        let follow_up = if uncertain_save { 2 } else { 3 };
        send(
            &mut editor,
            edit(
                24,
                2,
                vec![edited_trigger_limit(&link, follow_up, "quiet edit")],
            ),
        )
        .await;
        assert_eq!(
            limit_free_reply(&mut editor, 24).await["result"]["revision"],
            3
        );
        if !uncertain_save {
            send(
                &mut editor,
                edit(25, 3, vec![edited_trigger_limit(&link, 1, "quiet edit")]),
            )
            .await;
            assert_eq!(
                limit_free_reply(&mut editor, 25).await["result"]["links"][0]["paused"],
                true
            );
        }
        no_graph_limit(&mut peer).await;
        no_graph_limit(&mut editor).await;
        drop((editor, peer));
        fixture.finish().await;
    }
}

mod agent_keys_tests;
mod approval_reply_tests;
mod arrangement_tests;
mod lineage_tests;
mod manual_placement_tests;
mod positions_tests;
mod revision_watch_tests;
mod supervision_tests;
mod worktree_topology_tests;

#[tokio::test(flavor = "multi_thread", worker_threads = 3)]
async fn graph_pane_owner_survives_socket_close_and_add_is_idempotent() {
    use sodashitsu_protocol::graph_pane::{self, Options, Phase, Receipt};
    let fixture = AgentHttpFixture::new().await;
    let tab = fixture
        .server
        .shared
        .panes
        .source()
        .current()
        .unwrap()
        .snapshot()
        .workspaces[0]
        .tabs[0]
        .id;
    let (mut first, _) = connected(&fixture).await;
    let options = request(
        &mut first,
        100,
        "graph_pane_options",
        Some(json!({"workspace_id":fixture.workspace,"tab_id":tab})),
    )
    .await;
    let options: Options =
        graph_pane::decode(&serde_json::to_vec(&options["result"]).unwrap()).unwrap();
    let add = json!({"boot_id":options.boot_id,"operation_id":options.operation_id,"workspace_id":fixture.workspace,"tab_id":tab,"anchor_pane_id":options.anchor_pane_id,"target_stamp":options.target_stamp,"name":"graph test","kind":"shell","agent_name":null,"supervisor":fixture.pane});
    let (spawn_admitted, release_spawn) = fixture
        .server
        .shared
        .panes
        .pause_next_operator_activation(false);
    send(
        &mut first,
        json!({"id":101,"method":"graph_pane_add","params":add.clone()}),
    )
    .await;
    // The acceptance reply, rather than socket lifetime, establishes ownership.
    let accepted = reply(&mut first, 101).await;
    let receipt: Receipt =
        graph_pane::decode(&serde_json::to_vec(&accepted["result"]).unwrap()).unwrap();
    assert_eq!(receipt.attempt, 1);
    timeout(WAIT, spawn_admitted).await.unwrap().unwrap();
    drop(first);
    release_spawn.send(()).unwrap();
    let (mut second, _) = connected(&fixture).await;
    let params = json!({"boot_id":options.boot_id,"operation_id":options.operation_id});
    let done: Receipt = timeout(WAIT, async {
        let mut id = 102;
        loop {
            let response =
                request(&mut second, id, "graph_pane_receipt", Some(params.clone())).await;
            let receipt: Receipt =
                graph_pane::decode(&serde_json::to_vec(&response["result"]).unwrap()).unwrap();
            if !matches!(
                receipt.phase,
                Phase::Creating | Phase::Starting | Phase::Supervising
            ) {
                break receipt;
            }
            id += 1;
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .unwrap();
    assert_eq!(done.phase, Phase::Ready);
    let location = done.location.unwrap();
    assert_eq!(location.workspace_id, fixture.workspace);
    assert_eq!(location.tab_id, tab);
    assert!(location.run_id.is_some());
    let snapshot = fixture.server.shared.panes.source().current().unwrap();
    let tab = &snapshot.snapshot().workspaces[0].tabs[0];
    assert_eq!(tab.panes.len(), 2);
    assert!(
        tab.panes
            .iter()
            .any(|p| p.id == location.pane_id && p.label.as_deref() == Some("graph test"))
    );
    let repeated = request(&mut second, 200, "graph_pane_add", Some(add.clone())).await;
    assert_eq!(repeated["result"]["phase"], "ready");
    let mut changed = add;
    changed["name"] = json!("different");
    assert!(
        request(&mut second, 201, "graph_pane_add", Some(changed))
            .await
            .get("error")
            .is_some()
    );
    let screen = request(&mut second, 202, "graph_screen_read", None).await;
    assert!(
        screen["result"]["links"]
            .as_array()
            .unwrap()
            .iter()
            .any(|link| link["from"] == json!(location.pane_id)
                && link["to"] == json!(fixture.pane)
                && link["kind"] == "supervise")
    );
    drop(second);
    fixture.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 3)]
async fn graph_name_binds_after_socket_close_and_auto_name_skips_occupied() {
    use sodashitsu_protocol::graph_pane::{self, NameReason, NameResult, Options, Phase, Receipt};
    use std::os::unix::fs::PermissionsExt;

    async fn add_params(
        socket: &mut Socket,
        id: u32,
        workspace: Uuid,
        tab: Uuid,
        label: &str,
        name: Option<&str>,
    ) -> (Value, Value) {
        let response = request(
            socket,
            id,
            "graph_pane_options",
            Some(json!({"workspace_id":workspace,"tab_id":tab})),
        )
        .await;
        let options: Options =
            graph_pane::decode(&serde_json::to_vec(&response["result"]).unwrap()).unwrap();
        assert_eq!(
            options.engines,
            [sodashitsu_protocol::agent_kind::AgentKind::Qwen]
        );
        let operation = json!({"boot_id":options.boot_id,"operation_id":options.operation_id});
        let mut add = operation.clone();
        let fields = add.as_object_mut().unwrap();
        fields.extend(
            json!({
                "workspace_id":workspace,"tab_id":tab,"kind":"qwen","name":label,
                "anchor_pane_id":options.anchor_pane_id,"target_stamp":options.target_stamp,
                "agent_name":name,"supervisor":null
            })
            .as_object()
            .unwrap()
            .clone(),
        );
        (add, operation)
    }

    async fn settled(socket: &mut Socket, mut id: u32, operation: Value) -> Receipt {
        timeout(WAIT, async {
            loop {
                let response =
                    request(socket, id, "graph_pane_receipt", Some(operation.clone())).await;
                let receipt: Receipt =
                    graph_pane::decode(&serde_json::to_vec(&response["result"]).unwrap()).unwrap();
                if receipt.settled() {
                    return receipt;
                }
                id += 1;
                tokio::time::sleep(Duration::from_millis(20)).await;
            }
        })
        .await
        .unwrap()
    }

    let fixture = AgentHttpFixture::new().await;
    let bin = fixture.root.join("graph-name-bin");
    std::fs::create_dir(&bin).unwrap();
    let engine = bin.join("qwen");
    std::fs::copy("/bin/cat", &engine).unwrap();
    std::fs::set_permissions(&engine, std::fs::Permissions::from_mode(0o700)).unwrap();
    fixture
        .server
        .shared
        .operator_requests
        .set_launch_path_for_test(bin.into_os_string());
    let panes = &fixture.server.shared.panes;
    let tab = panes.source().current().unwrap().snapshot().workspaces[0].tabs[0].id;
    let (admitted, resume) = panes.pause_next_operator_activation(false);
    let (mut first, _) = connected(&fixture).await;
    let (explicit, operation) = add_params(
        &mut first,
        1,
        fixture.workspace,
        tab,
        "named pane",
        Some("qwen-1"),
    )
    .await;
    let accepted = request(&mut first, 2, "graph_pane_add", Some(explicit)).await;
    assert_eq!(accepted["result"]["phase"], "creating");
    timeout(WAIT, admitted).await.unwrap().unwrap();
    let pending = request(&mut first, 3, "graph_pane_receipt", Some(operation.clone())).await;
    assert_eq!(pending["result"]["phase"], "starting");
    assert_eq!(
        pending["result"]["name_result"],
        json!({"status":"pending","name":"qwen-1"})
    );
    drop(first);
    resume.send(()).unwrap();

    let (mut next, _) = connected(&fixture).await;
    let named = settled(&mut next, 1, operation).await;
    assert_eq!(named.phase, Phase::Ready);
    let Some(NameResult::Bound { name, agent_id }) = named.name_result.as_ref() else {
        panic!("the graph start should adopt the observed agent: {named:?}");
    };
    assert_eq!(name.as_str(), "qwen-1");
    let location = named.location.unwrap();
    let graph = rpc(&mut next, 400, None).await;
    let rows = graph["result"]["workspaces"][0]["tabs"][0]["panes"]
        .as_array()
        .unwrap();
    let row = rows
        .iter()
        .find(|row| row["pane_id"] == json!(location.pane_id))
        .unwrap();
    assert_eq!(row["label"], "named pane");
    assert_eq!(row["named_agent"]["id"], json!(agent_id));
    assert_eq!(row["named_agent"]["name"], "qwen-1");

    let (conflict, operation) = add_params(
        &mut next,
        401,
        fixture.workspace,
        tab,
        "conflicting pane",
        Some("qwen-1"),
    )
    .await;
    request(&mut next, 402, "graph_pane_add", Some(conflict)).await;
    let denied = settled(&mut next, 403, operation).await;
    assert_eq!(denied.phase, Phase::Rejected);
    assert_eq!(denied.reason, Some(graph_pane::Reason::NameConflict));
    assert!(denied.location.is_none());
    assert!(matches!(
        denied.name_result,
        Some(NameResult::Failed {
            reason: NameReason::NameConflict,
            ..
        })
    ));

    let (automatic, operation) = add_params(
        &mut next,
        800,
        fixture.workspace,
        tab,
        "automatic name",
        None,
    )
    .await;
    request(&mut next, 801, "graph_pane_add", Some(automatic)).await;
    let automatic = settled(&mut next, 802, operation).await;
    assert_eq!(automatic.phase, Phase::Ready);
    assert!(
        matches!(automatic.name_result, Some(NameResult::Bound { name, .. }) if name.as_str() == "qwen-2")
    );
    assert_eq!(
        panes.source().current().unwrap().snapshot().workspaces[0].tabs[0]
            .panes
            .len(),
        3
    );
    drop(next);
    fixture.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 3)]
async fn graph_start_failure_continues_same_created_pane_once() {
    use sodashitsu_protocol::graph_pane::{self, Options, Phase, Receipt};
    use std::os::unix::fs::PermissionsExt;
    let fixture = AgentHttpFixture::new().await;
    let bin = fixture.root.join("graph-bin");
    std::fs::create_dir(&bin).unwrap();
    let engine = bin.join("codex");
    let write_engine = || {
        std::fs::write(&engine, "#!/bin/sh\nexec /bin/cat\n").unwrap();
        std::fs::set_permissions(&engine, std::fs::Permissions::from_mode(0o755)).unwrap();
    };
    write_engine();
    let cursor = bin.join("cursor-agent");
    std::fs::write(&cursor, "#!/bin/sh\nexec /bin/cat\n").unwrap();
    std::fs::set_permissions(&cursor, std::fs::Permissions::from_mode(0o755)).unwrap();
    fixture
        .server
        .shared
        .operator_requests
        .set_launch_path_for_test(bin.into_os_string());
    let tab = fixture
        .server
        .shared
        .panes
        .source()
        .current()
        .unwrap()
        .snapshot()
        .workspaces[0]
        .tabs[0]
        .id;
    let (mut socket, _) = connected(&fixture).await;
    let response = request(
        &mut socket,
        100,
        "graph_pane_options",
        Some(json!({"workspace_id":fixture.workspace,"tab_id":tab})),
    )
    .await;
    let options: Options =
        graph_pane::decode(&serde_json::to_vec(&response["result"]).unwrap()).unwrap();
    assert_eq!(
        options.engines,
        vec![
            sodashitsu_protocol::agent_kind::AgentKind::Codex,
            sodashitsu_protocol::agent_kind::AgentKind::Cursor
        ]
    );
    let add = json!({"boot_id":options.boot_id,"operation_id":options.operation_id,"workspace_id":fixture.workspace,"tab_id":tab,"anchor_pane_id":options.anchor_pane_id,"target_stamp":options.target_stamp,"name":"recover","kind":"codex","agent_name":null,"supervisor":null});
    let (published, release) = fixture.server.shared.files.pause_next_domain_publication();
    let accepted = request(&mut socket, 101, "graph_pane_add", Some(add)).await;
    assert_eq!(accepted["result"]["attempt"], 1);
    timeout(WAIT, published).await.unwrap().unwrap();
    std::fs::remove_file(&engine).unwrap();
    release.send(()).unwrap();
    let params = json!({"boot_id":options.boot_id,"operation_id":options.operation_id});
    let failed = timeout(WAIT, async {
        let mut id = 102;
        loop {
            let response =
                request(&mut socket, id, "graph_pane_receipt", Some(params.clone())).await;
            let result: Receipt =
                graph_pane::decode(&serde_json::to_vec(&response["result"]).unwrap()).unwrap();
            if !matches!(result.phase, Phase::Creating | Phase::Starting) {
                break result;
            }
            id += 1;
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .unwrap();
    assert_eq!(failed.phase, Phase::StartFailed);
    let pane = failed.location.unwrap().pane_id;
    write_engine();
    let resumed = request(&mut socket, 300, "graph_pane_continue", Some(json!({"boot_id":options.boot_id,"operation_id":options.operation_id,"expected_attempt":1}))).await;
    assert_eq!(resumed["result"]["attempt"], 2);
    let done = timeout(WAIT, async {
        let mut id = 301;
        loop {
            let response =
                request(&mut socket, id, "graph_pane_receipt", Some(params.clone())).await;
            let result: Receipt =
                graph_pane::decode(&serde_json::to_vec(&response["result"]).unwrap()).unwrap();
            if result.phase != Phase::Starting {
                break result;
            }
            id += 1;
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .unwrap();
    assert_eq!(done.phase, Phase::Ready);
    assert_eq!(done.location.unwrap().pane_id, pane);
    let current = fixture.server.shared.panes.source().current().unwrap();
    assert_eq!(current.snapshot().workspaces[0].tabs[0].panes.len(), 2);
    let old = request(&mut socket, 400, "graph_pane_continue", Some(json!({"boot_id":options.boot_id,"operation_id":options.operation_id,"expected_attempt":1}))).await;
    assert_eq!(old["result"]["attempt"], 2);
    drop(socket);
    fixture.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 3)]
async fn graph_supervision_failure_continues_without_restarting_pane() {
    use sodashitsu_protocol::graph_pane::{self, Options, Phase, Receipt};
    let fixture = AgentHttpFixture::new().await;
    let tab = fixture
        .server
        .shared
        .panes
        .source()
        .current()
        .unwrap()
        .snapshot()
        .workspaces[0]
        .tabs[0]
        .id;
    let (mut socket, _) = connected(&fixture).await;
    let response = request(
        &mut socket,
        100,
        "graph_pane_options",
        Some(json!({"workspace_id":fixture.workspace,"tab_id":tab})),
    )
    .await;
    let options: Options =
        graph_pane::decode(&serde_json::to_vec(&response["result"]).unwrap()).unwrap();
    fixture.server.shared.files.reject_next_graph_save(false);
    let add = json!({"boot_id":options.boot_id,"operation_id":options.operation_id,"workspace_id":fixture.workspace,"tab_id":tab,"anchor_pane_id":options.anchor_pane_id,"target_stamp":options.target_stamp,"name":"supervised","kind":"shell","agent_name":null,"supervisor":fixture.pane});
    assert!(
        request(&mut socket, 101, "graph_pane_add", Some(add))
            .await
            .get("result")
            .is_some()
    );
    let params = json!({"boot_id":options.boot_id,"operation_id":options.operation_id});
    let failed = timeout(WAIT, async {
        let mut id = 102;
        loop {
            let response =
                request(&mut socket, id, "graph_pane_receipt", Some(params.clone())).await;
            let result: Receipt =
                graph_pane::decode(&serde_json::to_vec(&response["result"]).unwrap()).unwrap();
            if !matches!(
                result.phase,
                Phase::Creating | Phase::Starting | Phase::Supervising
            ) {
                break result;
            }
            id += 1;
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .unwrap();
    assert_eq!(failed.phase, Phase::SupervisionFailed);
    let original = failed.location.unwrap();
    let continued = request(&mut socket, 300, "graph_pane_continue", Some(json!({"boot_id":options.boot_id,"operation_id":options.operation_id,"expected_attempt":1}))).await;
    assert_eq!(continued["result"]["attempt"], 2);
    let done = timeout(WAIT, async {
        let mut id = 301;
        loop {
            let response =
                request(&mut socket, id, "graph_pane_receipt", Some(params.clone())).await;
            let result: Receipt =
                graph_pane::decode(&serde_json::to_vec(&response["result"]).unwrap()).unwrap();
            if result.phase != Phase::Supervising {
                break result;
            }
            id += 1;
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .unwrap();
    assert_eq!(done.phase, Phase::Ready);
    assert_eq!(done.location.unwrap(), original);
    let current = fixture.server.shared.panes.source().current().unwrap();
    assert_eq!(current.snapshot().workspaces[0].tabs[0].panes.len(), 2);
    drop(socket);
    fixture.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 3)]
async fn graph_new_options_replace_only_unaccepted_candidate() {
    use sodashitsu_protocol::graph_pane::{self, Options, Phase, Receipt};

    let fixture = AgentHttpFixture::new().await;
    let original_tab = fixture
        .server
        .shared
        .panes
        .source()
        .current()
        .unwrap()
        .snapshot()
        .workspaces[0]
        .tabs[0]
        .id;
    let created: Value = fixture.client
        .post(format!("{}/api/v1/workspace-operations", fixture.server.url()))
        .header("cookie", &fixture.cookie)
        .json(&json!({"op":"add_tab","workspace_id":fixture.workspace,"cwd":fixture.root,"shell":"/bin/cat"}))
        .send().await.unwrap().json().await.unwrap();
    let other_tab = created["tab_id"].as_str().unwrap().parse::<Uuid>().unwrap();
    let (mut socket, _) = connected(&fixture).await;
    let first = request(
        &mut socket,
        1,
        "graph_pane_options",
        Some(json!({"workspace_id":fixture.workspace,"tab_id":original_tab})),
    )
    .await;
    let first: Options =
        graph_pane::decode(&serde_json::to_vec(&first["result"]).unwrap()).unwrap();
    let second = request(
        &mut socket,
        2,
        "graph_pane_options",
        Some(json!({"workspace_id":fixture.workspace,"tab_id":other_tab})),
    )
    .await;
    let second: Options =
        graph_pane::decode(&serde_json::to_vec(&second["result"]).unwrap()).unwrap();
    assert_ne!(first.operation_id, second.operation_id);
    let old_add = json!({"boot_id":first.boot_id,"operation_id":first.operation_id,"workspace_id":fixture.workspace,"tab_id":original_tab,"anchor_pane_id":first.anchor_pane_id,"target_stamp":first.target_stamp,"name":"old","kind":"shell","agent_name":null,"supervisor":null});
    assert!(
        request(&mut socket, 3, "graph_pane_add", Some(old_add))
            .await
            .get("error")
            .is_some()
    );
    let add = json!({"boot_id":second.boot_id,"operation_id":second.operation_id,"workspace_id":fixture.workspace,"tab_id":other_tab,"anchor_pane_id":second.anchor_pane_id,"target_stamp":second.target_stamp,"name":"new","kind":"shell","agent_name":null,"supervisor":null});
    assert!(
        request(&mut socket, 4, "graph_pane_add", Some(add.clone()))
            .await
            .get("result")
            .is_some()
    );
    let params = json!({"boot_id":second.boot_id,"operation_id":second.operation_id});
    let completed: Receipt = timeout(WAIT, async {
        let mut id = 5;
        loop {
            let response =
                request(&mut socket, id, "graph_pane_receipt", Some(params.clone())).await;
            let receipt: Receipt =
                graph_pane::decode(&serde_json::to_vec(&response["result"]).unwrap()).unwrap();
            if !matches!(
                receipt.phase,
                Phase::Creating | Phase::Starting | Phase::Supervising
            ) {
                break receipt;
            }
            id += 1;
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .unwrap();
    assert_eq!(completed.phase, Phase::Ready);
    assert_eq!(completed.location.unwrap().tab_id, other_tab);
    let reopened = request(
        &mut socket,
        200,
        "graph_pane_options",
        Some(json!({"workspace_id":fixture.workspace,"tab_id":original_tab})),
    )
    .await;
    assert!(reopened.get("result").is_some());
    let replay = request(&mut socket, 201, "graph_pane_add", Some(add)).await;
    assert_eq!(replay["result"]["phase"], "ready");
    drop(socket);
    fixture.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn integration_status_requires_current_grant_and_empty_params() {
    use crate::runtime::agent_integrations::RootSources;
    let fixture = AgentHttpFixture::new().await;
    let sources = RootSources {
        muse_anchor: None,
        path: Some(fixture.root.as_os_str().to_owned()),
        files: [
            Some(fixture.root.join("missing1")),
            Some(fixture.root.join("missing2")),
            Some(fixture.root.join("missing3")),
            None,
            None,
            None,
            None,
        ],
    };
    *fixture
        .server
        .shared
        .agent_integrations
        .override_sources
        .lock()
        .unwrap() = Some(sources);
    assert!(socket(&fixture, false).await.is_err());
    let (mut socket, lease) = connected(&fixture).await;
    assert_eq!(
        request(
            &mut socket,
            1,
            "agent_integrations_status",
            Some(json!({"path":"bad"}))
        )
        .await["error"]["code"],
        "invalid_request"
    );
    let reply = request(&mut socket, 2, "agent_integrations_status", Some(json!({}))).await;
    assert_eq!(reply["result"]["agents"]["claude"]["hook"], "not_installed");
    let (blocked, release) = fixture.server.shared.ws_output_test.pause_for(lease);
    send(
        &mut socket,
        json!({"id":3,"method":"agent_integrations_status","params":{}}),
    )
    .await;
    timeout(WAIT, blocked).await.unwrap().unwrap();
    fixture
        .server
        .shared
        .clients
        .cancel_connection_for_test(lease);
    release.send(()).unwrap();
    timeout(WAIT, async {
        while let Some(Ok(frame)) = socket.next().await {
            if let Message::Text(text) = frame {
                let packet: Value = serde_json::from_str(&text).unwrap();
                assert_ne!(packet["id"], 3);
            }
        }
    })
    .await
    .unwrap();
    fixture.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn statusline_initial_missing_parent_roundtrip_uses_normal_socket() {
    use crate::runtime::agent_integrations::RootSources;
    let fixture = AgentHttpFixture::new().await;
    let settings = fixture.root.join("new-claude-config").join("settings.json");
    *fixture
        .server
        .shared
        .agent_integrations
        .override_sources
        .lock()
        .unwrap() = Some(RootSources {
        muse_anchor: None,
        path: Some(fixture.root.as_os_str().to_owned()),
        files: [Some(settings.clone()), None, None, None, None, None, None],
    });
    let (mut socket, _) = connected(&fixture).await;
    assert_eq!(
        request(
            &mut socket,
            1,
            "agent_statusline_install",
            Some(json!({"path":"bad"}))
        )
        .await["error"]["code"],
        "invalid_request"
    );
    assert_eq!(
        request(&mut socket, 2, "agent_integrations_status", Some(json!({}))).await["result"]["status_line"],
        "none"
    );
    assert_eq!(
        request(&mut socket, 3, "agent_statusline_install", Some(json!({}))).await["result"]["outcome"],
        "committed"
    );
    assert!(settings.exists());
    assert_eq!(
        request(&mut socket, 4, "agent_integrations_status", Some(json!({}))).await["result"]["status_line"],
        "installed"
    );
    assert_eq!(
        request(
            &mut socket,
            5,
            "agent_statusline_uninstall",
            Some(json!({}))
        )
        .await["result"]["outcome"],
        "committed"
    );
    assert!(!settings.exists());
    assert_eq!(
        request(&mut socket, 6, "agent_integrations_status", Some(json!({}))).await["result"]["status_line"],
        "none"
    );
    drop(socket);
    fixture.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn statusline_install_rejects_settings_that_would_exceed_read_limit() {
    use crate::runtime::agent_integrations::RootSources;
    use std::os::unix::fs::PermissionsExt;
    let fixture = AgentHttpFixture::new().await;
    let config = fixture.root.join("near-limit-claude-config");
    std::fs::create_dir(&config).unwrap();
    let settings = config.join("settings.json");
    // Valid settings below the 256 KiB read limit, with less than one wrapper
    // command's worth of spare space.
    let original = format!("{{\"padding\":\"{}\"}}", "x".repeat(256 * 1024 - 40));
    assert!(original.len() < 256 * 1024);
    std::fs::write(&settings, original.as_bytes()).unwrap();
    std::fs::set_permissions(&settings, std::fs::Permissions::from_mode(0o600)).unwrap();
    *fixture
        .server
        .shared
        .agent_integrations
        .override_sources
        .lock()
        .unwrap() = Some(RootSources {
        muse_anchor: None,
        path: Some(fixture.root.as_os_str().to_owned()),
        files: [Some(settings.clone()), None, None, None, None, None, None],
    });
    let (mut socket, _) = connected(&fixture).await;
    let result = request(&mut socket, 1, "agent_statusline_install", Some(json!({}))).await;
    assert!(result.get("error").is_some(), "{result}");
    assert_eq!(std::fs::read(&settings).unwrap(), original.as_bytes());
    assert!(
        !config
            .join(".sodashitsu-statusline")
            .join("state.json")
            .exists()
    );
    assert_eq!(
        request(&mut socket, 2, "agent_integrations_status", Some(json!({}))).await["result"]["status_line"],
        "none"
    );
    // A large original command uses the sidecar. User edits can fill the
    // current document so restoring that command would exceed the same limit.
    let old = json!({"padding":"", "statusLine":{"type":"command", "command":"x".repeat(9000)}});
    std::fs::write(&settings, serde_json::to_vec(&old).unwrap()).unwrap();
    assert_eq!(
        request(&mut socket, 3, "agent_statusline_install", Some(json!({}))).await["result"]["outcome"],
        "committed"
    );
    let mut edited: Value = serde_json::from_slice(&std::fs::read(&settings).unwrap()).unwrap();
    edited["padding"] = json!("y".repeat(256 * 1024 - 1000));
    let bytes = serde_json::to_vec(&edited).unwrap();
    assert!(bytes.len() < 256 * 1024);
    std::fs::write(&settings, &bytes).unwrap();
    assert_eq!(
        request(
            &mut socket,
            4,
            "agent_statusline_uninstall",
            Some(json!({}))
        )
        .await["error"]["code"],
        "invalid_request"
    );
    assert_eq!(std::fs::read(&settings).unwrap(), bytes);
    assert!(
        config
            .join(".sodashitsu-statusline")
            .join("state.json")
            .exists()
    );
    edited["padding"] = json!("");
    std::fs::write(&settings, serde_json::to_vec(&edited).unwrap()).unwrap();
    assert_eq!(
        request(
            &mut socket,
            5,
            "agent_statusline_uninstall",
            Some(json!({}))
        )
        .await["result"]["outcome"],
        "committed"
    );
    assert_eq!(
        serde_json::from_slice::<Value>(&std::fs::read(&settings).unwrap()).unwrap(),
        old
    );
    drop(socket);
    fixture.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn grid_release_wakes_only_requesting_pane_subscriber() {
    let f = AgentHttpFixture::new().await;
    let (mut holder, _) = connected(&f).await;
    let (mut waiter, _) = connected(&f).await;
    let (mut passive, _) = connected(&f).await;
    let target = json!({"pane_id":f.pane,"run_id":f.run});
    for s in [&mut waiter, &mut passive] {
        assert_eq!(
            request(s, 1, "pane_subscribe", Some(target.clone())).await["result"]["subscribed"],
            true
        );
        let commit = terminal_commit(s).await;
        acknowledge(s, &commit).await;
    }
    let id = Uuid::new_v4();
    let wait_id = Uuid::new_v4();
    let geometry = json!({"cols":90,"rows":30,"pixel_width":0,"pixel_height":0});
    let make = |operation: &str, lease: Uuid| {
        let mut v = json!({"pane_id":f.pane,"run_id":f.run,"lease_id":lease,"operation":operation});
        if operation != "release" {
            v["geometry"] = geometry.clone();
        }
        v
    };
    let acquired = request(&mut holder, 1, "pane_grid", Some(make("acquire", id))).await;
    assert_eq!(acquired["result"]["status"], "acquired");
    // Clear and ACK the real resize before the waiter installs grid demand.
    for s in [&mut waiter, &mut passive] {
        let commit = terminal_commit(s).await;
        acknowledge(s, &commit).await;
    }
    let busy = request(&mut waiter, 2, "pane_grid", Some(make("acquire", wait_id))).await;
    assert_eq!(busy["result"]["status"], "busy");
    let previous = busy["result"]["generation"]
        .as_str()
        .unwrap()
        .parse::<u64>()
        .unwrap();
    let released = request(&mut holder, 2, "pane_grid", Some(make("release", id))).await;
    assert_eq!(released["result"]["status"], "released");
    let event = loop {
        let packet = receive(&mut waiter).await;
        if packet["event"] == "terminal_commit" {
            acknowledge(&mut waiter, &packet).await;
        }
        if packet["event"] == "pane_grid_changed" {
            break packet;
        }
    };
    assert_eq!(event["pane_id"], target["pane_id"]);
    assert_eq!(event["run_id"], target["run_id"]);
    assert!(
        event["generation"]
            .as_str()
            .unwrap()
            .parse::<u64>()
            .unwrap()
            > previous
    );
    // The ordinary subscriber must never receive the new event.
    let deadline = tokio::time::Instant::now() + Duration::from_millis(300);
    while let Ok(Some(Ok(message))) = tokio::time::timeout_at(deadline, passive.next()).await {
        if let Message::Text(text) = message {
            let packet: Value = serde_json::from_str(&text).unwrap();
            assert_ne!(packet["event"], "pane_grid_changed");
            if packet["event"] == "terminal_commit" {
                acknowledge(&mut passive, &packet).await;
            }
        }
    }
    drop(holder);
    drop(waiter);
    drop(passive);
    f.finish().await;
}
