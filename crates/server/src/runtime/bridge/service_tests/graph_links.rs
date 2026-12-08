use super::{Fixture, Role, id};
use crate::runtime::{bridge::dispatch, http, transport};
use futures_util::{SinkExt, StreamExt};
use serde_json::{Value, json};
use std::time::Duration;
use tokio::{net::UnixStream, time::timeout};
use tokio_tungstenite::tungstenite::{Message, client::IntoClientRequest};

#[tokio::test]
async fn active_terminal_bridge_actor_cannot_read_or_replace_local_graph_settings() {
    const WAIT: Duration = Duration::from_secs(5);
    let fixture = Fixture::new().await;
    let shared = fixture.shared();
    let peer = fixture.peer().await;
    let link = id();
    let realm = fixture
        .realms
        .open(&peer.proof, link, Role::TerminalClient)
        .unwrap();
    let actor = fixture.realms.actor(link, realm.realm_id).unwrap();
    assert!(shared.auth.verify_session(Some(&actor.secret().unwrap())));
    let (server, client) = UnixStream::pair().unwrap();
    let view = dispatch::view(&shared, actor);
    let router = http::router(view.clone());
    let served = tokio::spawn(transport::serve(server, view, router, true));
    let mut upgrade = format!("ws://{}/api/v1/ws", fixture.f.server.address())
        .into_client_request()
        .unwrap();
    upgrade
        .headers_mut()
        .insert("sec-websocket-protocol", "soda.v1".parse().unwrap());
    let (mut socket, response) = tokio_tungstenite::client_async(upgrade, client)
        .await
        .unwrap();
    assert_eq!(response.status(), 101);
    let packet = timeout(WAIT, socket.next())
        .await
        .unwrap()
        .unwrap()
        .unwrap();
    let welcome: Value = serde_json::from_str(packet.to_text().unwrap()).unwrap();
    assert_eq!(welcome["event"], "welcome");

    for request in [
        json!({"id":1,"method":"graph_links_get"}),
        json!({"id":14,"method":"graph_remote_catalog_get"}),
        json!({"id":2,"method":"graph_links_update","params":{"base_revision":0,"operations":[
            {"op":"pause_all","paused":true},
        ]}}),
        json!({"id":3,"method":"graph_history"}),
        json!({"id":4,"method":"graph_history_watch"}),
        json!({"id":5,"method":"graph_history_unwatch","params":{"subscription_id":id()}}),
        json!({"id":6,"method":"graph_limit_watch"}),
        json!({"id":7,"method":"graph_limit_unwatch","params":{"subscription_id":id()}}),
        json!({"id":8,"method":"graph_layout_get"}),
        json!({"id":12,"method":"graph_settings_watch"}),
        json!({"id":13,"method":"graph_settings_unwatch","params":{"subscription_id":id()}}),
        json!({"id":10,"method":"graph_arrangement_get"}),
        json!({"id":11,"method":"graph_arrangement_move","params":{"base_revision":0,"moves":[{"pane_id":id(),"x":50.0,"y":60.0}]}}),
        json!({"id":9,"method":"graph_links_update","params":{"base_revision":0,"operations":[
            {"op":"move_node","pane_id":id(),"x":2.5,"y":16.75},
        ]}}),
    ] {
        socket
            .send(Message::Text(request.to_string().into()))
            .await
            .unwrap();
        let reply = timeout(WAIT, async {
            loop {
                let frame = socket.next().await.unwrap().unwrap();
                let packet: Value = serde_json::from_str(frame.to_text().unwrap()).unwrap();
                if packet["id"] == request["id"] {
                    break packet;
                }
            }
        })
        .await
        .unwrap();
        assert_eq!(reply["error"]["code"], "authentication_required");
        assert!(reply.get("result").is_none());
    }

    assert!(!fixture.f.config.state_dir.join("graph-links.json").exists());
    drop(socket);
    timeout(WAIT, served).await.unwrap().unwrap();
    fixture.realms.close(link, realm.realm_id).unwrap();
    fixture.finish().await;
}
