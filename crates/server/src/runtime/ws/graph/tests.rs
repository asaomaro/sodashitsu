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
    let message = timeout(WAIT, socket.next())
        .await
        .unwrap()
        .unwrap()
        .unwrap();
    serde_json::from_str(message.to_text().unwrap()).unwrap()
}

async fn send(socket: &mut Socket, packet: Value) {
    socket
        .send(Message::Text(packet.to_string().into()))
        .await
        .unwrap();
}

async fn rpc(socket: &mut Socket, id: u32, params: Option<Value>) -> Value {
    let mut packet = json!({"id":id,"method":"graph_read"});
    if let Some(params) = params {
        packet["params"] = params;
    }
    send(socket, packet).await;
    loop {
        let value = receive(socket).await;
        if value["id"] == id {
            return value;
        }
    }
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
