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
