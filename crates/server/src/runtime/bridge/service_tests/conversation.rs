use super::{Fixture, Role, id};
use crate::runtime::{
    bridge::dispatch, http, pane_invocation::test_reporter::prompt_reporter, transport,
};
use futures_util::{SinkExt, StreamExt};
use serde_json::{Value, json};
use sodashitsu_agent_usage::Sources;
use sodashitsu_protocol::agent_report::{Engine, Event, SessionId, Source};
use std::time::Duration;
use tokio::{net::UnixStream, time::timeout};
use tokio_tungstenite::tungstenite::{Message, client::IntoClientRequest};

const WAIT: Duration = Duration::from_secs(3);

#[tokio::test]
async fn conversation_publication_rejects_detached_b_peer_before_transport_acceptance() {
    let fixture = Fixture::new().await;
    let f = &fixture.f;
    let shared = fixture.shared();
    let peer = fixture.peer().await;
    let link = id();
    let realm = fixture
        .realms
        .open(&peer.proof, link, Role::TerminalClient)
        .unwrap();
    let actor = fixture.realms.actor(link, realm.realm_id).unwrap();
    let secret = actor.secret().unwrap();
    let home = f.root.join("direct-b-conversation");
    let records = home.join(".claude/projects/current");
    std::fs::create_dir_all(&records).unwrap();
    std::fs::write(
        records.join("current-b.jsonl"),
        b"{\"message\":{\"role\":\"user\",\"content\":\"B prepared body\"}}\n",
    )
    .unwrap();
    shared
        .agent_usage
        .fixture_sources(Sources::new(Some(home), None, None));
    prompt_reporter(f, f.pane, f.run)
        .await
        .send(Event::Start {
            engine: Engine::Claude,
            session: SessionId::parse("current-b").unwrap(),
            source: Source::Startup,
        })
        .await;

    // Keep the direct B WebSocket transport live independently of the
    // physical peer. An upstream A fence cannot hide a B acceptance mistake.
    let (server, client) = UnixStream::pair().unwrap();
    let view = dispatch::view(&shared, actor);
    let router = http::router(view.clone());
    let connection = tokio::spawn(transport::serve(server, view, router, true));
    let mut upgrade = format!("ws://{}/api/v1/ws", f.server.address())
        .into_client_request()
        .unwrap();
    upgrade
        .headers_mut()
        .insert("sec-websocket-protocol", "soda.v1".parse().unwrap());
    let (mut socket, response) = tokio_tungstenite::client_async(upgrade, client)
        .await
        .unwrap();
    assert_eq!(response.status(), 101);
    let welcome: Value = serde_json::from_str(
        timeout(WAIT, socket.next())
            .await
            .unwrap()
            .unwrap()
            .unwrap()
            .to_text()
            .unwrap(),
    )
    .unwrap();
    assert_eq!(welcome["event"], "welcome");
    let client_id = welcome["connection_id"].as_str().unwrap();

    let prepared = shared.agent_usage.publication_fixture();
    let request = json!({"id":1,"method":"agent_conversation","params":{
        "workspace_id":f.workspace,"pane_id":f.pane,"run_id":f.run,"kind":"claude","session_id":"current-b",
    }});
    socket
        .send(Message::Text(request.to_string().into()))
        .await
        .unwrap();
    timeout(WAIT, prepared.ready.notified()).await.unwrap();
    peer.lifetime.close();
    assert!(!peer.proof.current());
    assert!(shared.auth.verify_session(Some(&secret)));
    assert!(shared.clients.is_live_connection(client_id));
    prepared.resume.notify_one();

    let reply = timeout(WAIT, async {
        loop {
            let frame = socket.next().await.unwrap().unwrap();
            let value: Value = serde_json::from_str(frame.to_text().unwrap()).unwrap();
            if value["id"] == 1 {
                break value;
            }
        }
    })
    .await
    .unwrap();
    assert_eq!(reply["error"]["code"], "authentication_required");
    assert!(reply.get("result").is_none());
    drop(socket);
    timeout(WAIT, connection).await.unwrap().unwrap();
    fixture.realms.close(link, realm.realm_id).unwrap();
    fixture.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn copilot_usage_routes_to_the_real_terminal_client_and_retires_with_its_realm() {
    use sodashitsu_machines::control::{ChannelKind, Control};
    use sodashitsu_protocol::agent_report::CopilotSessionId;
    const SESSION: &str = "f273b50f-f048-4947-81e0-68c86d4f239d";
    let fixture = Fixture::new().await;
    let f = &fixture.f;
    let engine = &fixture.shared().agent_usage;
    const NEW_SESSION: &str = "f273b50f-f048-4947-81e0-68c86d4f239e";
    for (session, input) in [(SESSION, 90), (NEW_SESSION, 36)] {
        let directory = f.root.join(".copilot/session-state").join(session);
        std::fs::create_dir_all(&directory).unwrap();
        let first = json!({"type":"session.start","data":{"sessionId":session}});
        let event = json!({"type":"session.usage_record","data":{"usage":{"inputTokens":input,"outputTokens":7}}});
        std::fs::write(
            directory.join("events.jsonl"),
            format!("{first}\n{event}\n"),
        )
        .unwrap();
    }
    engine.fixture_sources(Sources::new(Some(f.root.clone()), None, None));
    prompt_reporter(f, f.pane, f.run)
        .await
        .send(Event::CopilotStart {
            session: CopilotSessionId::parse(SESSION).unwrap(),
        })
        .await;

    let mut connection = fixture.connection().await;
    let summary = connection.realm(Role::Summary).await;
    assert!(
        connection
            .try_open(summary.realm_id, ChannelKind::Ws)
            .await
            .is_err()
    );
    let terminal = connection.realm(Role::TerminalClient).await;
    let params = serde_json::to_value(f.target()).unwrap();
    let http = connection
        .http(
            terminal.realm_id,
            &super::json_post("/api/v1/agents/usage", &params.to_string()),
        )
        .await;
    assert!(http.starts_with(b"HTTP/1.1 404"));
    assert!(!http.windows(7).any(|bytes| bytes == b"\"usage\""));
    let (mut socket, current_lease) = connection.open_websocket(terminal.realm_id).await;
    let request = |id| {
        Message::Text(
            json!({"id":id,"method":"agent_usage","params":params})
                .to_string()
                .into(),
        )
    };
    socket.send(request(1)).await.unwrap();
    let observed = timeout(WAIT, async {
        loop {
            let frame = socket.next().await.unwrap().unwrap();
            if let Message::Text(text) = frame {
                let value: Value = serde_json::from_str(&text).unwrap();
                if value["id"] == 1 {
                    return value;
                }
            }
        }
    })
    .await
    .unwrap();
    assert_eq!(observed["result"]["usage"]["engine"], "copilot");
    assert_eq!(observed["result"]["usage"]["tokens"]["total"], 97);
    let queued = engine.flush_fixture();
    socket.send(request(2)).await.unwrap();
    timeout(WAIT, queued.ready.notified()).await.unwrap();
    fixture
        .shared()
        .clients
        .cancel_connection_for_test(current_lease);
    queued.resume.notify_one();
    no_usage_reply(&mut socket, 2).await;
    drop(socket);

    let (mut socket, _) = connection.open_websocket(terminal.realm_id).await;
    let (at_writer, send_data) = fixture.shared().ws_output_test.pause();
    socket.send(request(3)).await.unwrap();
    timeout(WAIT, at_writer).await.unwrap().unwrap();
    prompt_reporter(f, f.pane, f.run)
        .await
        .send(Event::CopilotStart {
            session: CopilotSessionId::parse(NEW_SESSION).unwrap(),
        })
        .await;
    send_data.send(()).unwrap();
    no_usage_reply(&mut socket, 3).await;
    drop(socket);

    let (mut socket, _) = connection.open_websocket(terminal.realm_id).await;
    socket.send(request(4)).await.unwrap();
    let current = timeout(WAIT, async {
        loop {
            let frame = socket.next().await.unwrap().unwrap();
            if let Message::Text(text) = frame {
                let value: Value = serde_json::from_str(&text).unwrap();
                if value["id"] == 4 {
                    break value;
                }
            }
        }
    })
    .await
    .unwrap();
    assert_eq!(current["result"]["usage"]["tokens"]["total"], 43);
    let publication = engine.publication_fixture();
    socket.send(request(5)).await.unwrap();
    timeout(WAIT, publication.ready.notified()).await.unwrap();
    let close = id();
    connection
        .handle
        .send_link(&Control::RealmClose {
            request_id: close,
            realm_id: terminal.realm_id,
        })
        .unwrap();
    let event = connection.event().await;
    assert!(
        matches!(event.control, Control::RealmClosed { request_id, realm_id } if request_id == close && realm_id == terminal.realm_id)
    );
    event.completion.finish(Ok(()));
    publication.resume.notify_one();
    no_usage_reply(&mut socket, 5).await;
    assert!(
        connection
            .try_open(terminal.realm_id, ChannelKind::Ws)
            .await
            .is_err()
    );
    drop(socket);
    drop(connection);
    fixture.finish().await;
}

async fn no_usage_reply(
    socket: &mut tokio_tungstenite::WebSocketStream<crate::runtime::bridge::stream::MuxStream>,
    id: u32,
) {
    timeout(WAIT, async {
        while let Some(Ok(frame)) = socket.next().await {
            match frame {
                Message::Text(text) => {
                    let reply: Value = serde_json::from_str(&text).unwrap();
                    assert_ne!(
                        reply["id"], id,
                        "a retired B socket sent a protected usage result"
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
