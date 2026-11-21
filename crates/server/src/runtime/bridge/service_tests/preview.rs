use super::{Connection, Fixture};
use crate::runtime::{bridge::stream::MuxStream, panes::PreviewTestPoint};
use futures_util::{SinkExt, StreamExt};
use serde_json::{Value, json};
use sodashitsu_machines::control::{ChannelKind, Role};
use std::time::Duration;
use tokio::time::timeout;
use tokio_tungstenite::{
    WebSocketStream,
    tungstenite::{Message, client::IntoClientRequest},
};
use uuid::Uuid;

const WAIT: Duration = Duration::from_secs(3);

async fn open(connection: &mut Connection, realm: Uuid) -> (WebSocketStream<MuxStream>, Uuid) {
    let stream = connection.open(realm, ChannelKind::Ws).await;
    let mut request = "ws://machine.invalid/api/v1/ws"
        .into_client_request()
        .unwrap();
    request
        .headers_mut()
        .insert("sec-websocket-protocol", "soda.v1".parse().unwrap());
    let (mut socket, upgrade) = tokio_tungstenite::client_async(request, stream)
        .await
        .unwrap();
    assert_eq!(upgrade.status(), 101);
    let frame = timeout(WAIT, socket.next())
        .await
        .unwrap()
        .unwrap()
        .unwrap();
    let welcome: Value = serde_json::from_str(frame.to_text().unwrap()).unwrap();
    assert_eq!(welcome["event"], "welcome");
    let id = welcome["connection_id"].as_str().unwrap().parse().unwrap();
    (socket, id)
}

#[tokio::test]
async fn preview_revoked_b_lease_does_not_flush_a_buffered_body() {
    let fixture = Fixture::new().await;
    let shared = fixture.shared();
    let mut connection = fixture.connection().await;
    let summary = connection.realm(Role::Summary).await;
    assert!(
        connection
            .try_open(summary.realm_id, ChannelKind::Ws)
            .await
            .is_err()
    );
    let realm = connection.realm(Role::TerminalClient).await;
    let (mut socket, lease) = open(&mut connection, realm.realm_id).await;
    let f = &fixture.f;
    let port = if f.server.address().port() == 5173 {
        5174
    } else {
        5173
    };
    let gate = shared.panes.preview_fixture(PreviewTestPoint::BeforeFlush);
    let request = json!({
        "id": 1, "method": "preview_register",
        "params": {
            "workspace_id": f.workspace, "pane_id": f.pane, "run_id": f.run,
            "name": "already committed", "port": port,
        }
    });
    socket
        .send(Message::Text(request.to_string().into()))
        .await
        .unwrap();
    timeout(WAIT, gate.ready.notified()).await.unwrap();
    shared.clients.cancel_connection_for_test(lease);
    gate.resume.notify_one();

    timeout(WAIT, async {
        while let Some(Ok(frame)) = socket.next().await {
            match frame {
                Message::Text(text) => {
                    let value: Value = serde_json::from_str(&text).unwrap();
                    assert_ne!(
                        value["id"], 1,
                        "queued preview reached its revoked B socket"
                    );
                }
                Message::Close(_) => break,
                _ => {}
            }
        }
    })
    .await
    .unwrap();

    // Keep the same machine realm and physical connection after closing a WS.
    let (mut witness, _) = open(&mut connection, realm.realm_id).await;
    let list = json!({
        "id": 2, "method": "preview_list",
        "params": {
            "workspace_id": f.workspace, "pane_id": f.pane, "run_id": f.run,
        }
    });
    witness
        .send(Message::Text(list.to_string().into()))
        .await
        .unwrap();
    let listed = timeout(WAIT, async {
        loop {
            let message = witness.next().await.unwrap().unwrap();
            if let Message::Text(text) = message {
                let value: Value = serde_json::from_str(&text).unwrap();
                if value["id"] == 2 {
                    return value;
                }
            }
        }
    })
    .await
    .unwrap();
    let apps = listed["result"]["apps"].as_array().unwrap();
    assert_eq!(apps.len(), 1);
    assert_eq!(apps[0]["name"], "already committed");
    witness.close(None).await.unwrap();
    drop(witness);
    drop(socket);
    drop(connection);
    fixture.finish().await;
}
