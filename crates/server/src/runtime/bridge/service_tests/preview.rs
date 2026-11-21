mod offers_ws;
mod preparations_ws;

use super::Fixture;
use crate::runtime::panes::PreviewTestPoint;
use futures_util::{SinkExt, StreamExt};
use serde_json::{Value, json};
use sodashitsu_machines::control::{ChannelKind, Role};
use std::time::Duration;
use tokio::net::UnixStream;
use tokio::time::timeout;
use tokio_tungstenite::tungstenite::Message;
use uuid::Uuid;

const WAIT: Duration = Duration::from_secs(3);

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
    let (mut socket, lease) = connection.open_websocket(realm.realm_id).await;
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
    let (mut witness, _) = connection.open_websocket(realm.realm_id).await;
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

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn preview_b_discards_queued_mux_data_after_the_target_run_stops() {
    let fixture = Fixture::new().await;
    let f = &fixture.f;
    let shared = fixture.shared();
    let ordinary = shared.clients.register(&shared.auth, f.secret()).unwrap();
    let mut connection = fixture.connection().await;
    let realm = connection.realm(Role::TerminalClient).await;
    let (mut socket, _) = connection.open_websocket(realm.realm_id).await;
    let (ready, resume) = shared.ws_output_test.pause();
    let request = json!({
        "id": 7, "method": "preview_list",
        "params": { "workspace_id": f.workspace, "pane_id": f.pane, "run_id": f.run }
    });
    socket
        .send(Message::Text(request.to_string().into()))
        .await
        .unwrap();
    timeout(WAIT, ready).await.unwrap().unwrap();

    let stopped = f
        .client
        .post(format!("{}/api/v1/panes/{}/stop", f.server.url(), f.pane))
        .header("cookie", &f.cookie)
        .header("soda-connection-id", ordinary.id().to_string())
        .header("soda-run-id", f.run.to_string())
        .send()
        .await
        .unwrap();
    assert_eq!(stopped.status(), reqwest::StatusCode::OK);
    resume.send(()).unwrap();

    timeout(WAIT, async {
        while let Some(Ok(frame)) = socket.next().await {
            match frame {
                Message::Text(text) => {
                    let reply: Value = serde_json::from_str(&text).unwrap();
                    assert_ne!(
                        reply["id"], 7,
                        "retired run reply reached the physical B stream"
                    );
                }
                Message::Close(_) => break,
                _ => {}
            }
        }
    })
    .await
    .unwrap();

    let (mut witness, _) = connection.open_websocket(realm.realm_id).await;
    witness
        .send(Message::Text(request.to_string().into()))
        .await
        .unwrap();
    let rejected = timeout(WAIT, async {
        loop {
            let frame = witness.next().await.unwrap().unwrap();
            if let Message::Text(text) = frame {
                let reply: Value = serde_json::from_str(&text).unwrap();
                if reply["id"] == 7 {
                    break reply;
                }
            }
        }
    })
    .await
    .unwrap();
    assert_eq!(rejected["error"], json!({"code":"preview_changed"}));
    assert!(rejected.get("result").is_none());
    witness.close(None).await.unwrap();
    drop(witness);
    drop(socket);
    drop(connection);
    drop(ordinary);
    fixture.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn preview_viewers_b_loses_its_committed_view_when_only_the_owner_ws_retires() {
    use crate::runtime::pane_invocation::test_reporter::prompt_reporter;
    use sodashitsu_protocol::{
        pane_invocation::{Capability, Operation, Request},
        web_preview::{Command, PANE_REPLY_BYTES, parse_pane_reply},
    };
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    let fixture = Fixture::new().await;
    let f = &fixture.f;
    let shared = fixture.shared();
    let pane = prompt_reporter(f, f.pane, f.run).await;
    let list = || async {
        let mut read = Request::status(pane.target, Capability::new(*pane.capability.bytes()));
        read.operation = Operation::Preview(Command::Viewers);
        let mut socket = UnixStream::connect_addr(&pane.socket).await.unwrap();
        socket.write_all(&read.encode()).await.unwrap();
        let mut line = Vec::new();
        timeout(
            WAIT,
            socket
                .take(PANE_REPLY_BYTES as u64 + 1)
                .read_to_end(&mut line),
        )
        .await
        .unwrap()
        .unwrap();
        parse_pane_reply(&line, pane.target).unwrap().unwrap()
    };

    let mut connection = fixture.connection().await;
    let realm = connection.realm(Role::TerminalClient).await;
    let (mut socket, lease) = connection.open_websocket(realm.realm_id).await;
    let (ready, resume) = shared.ws_output_test.pause();
    let params = json!({
        "workspace_id": f.workspace, "pane_id": f.pane, "run_id": f.run, "view_id": Uuid::new_v4(),
    });
    let request = |id| {
        Message::Text(
            json!({"id":id,"method":"preview_watch","params":params})
                .to_string()
                .into(),
        )
    };
    socket.send(request(21)).await.unwrap();
    timeout(WAIT, ready).await.unwrap().unwrap();
    let committed = list().await;
    let original = committed["viewers"][0]["id"].clone();
    assert!(original.is_string());
    assert_eq!(committed["viewers"].as_array().unwrap().len(), 1);
    shared.clients.cancel_connection_for_test(lease);
    resume.send(()).unwrap();

    timeout(WAIT, async {
        while let Some(Ok(frame)) = socket.next().await {
            match frame {
                Message::Text(text) => {
                    let reply: Value = serde_json::from_str(&text).unwrap();
                    assert_ne!(
                        reply["id"], 21,
                        "revoked viewer success reached the original B socket"
                    );
                }
                Message::Close(_) => break,
                _ => {}
            }
        }
    })
    .await
    .unwrap();
    assert_eq!(list().await, json!({"viewers":[]}));

    let (mut witness, _) = connection.open_websocket(realm.realm_id).await;
    witness.send(request(22)).await.unwrap();
    let current = timeout(WAIT, async {
        loop {
            let frame = witness.next().await.unwrap().unwrap();
            if let Message::Text(text) = frame {
                let reply: Value = serde_json::from_str(&text).unwrap();
                if reply["id"] == 22 {
                    break reply["result"]["viewer_id"].clone();
                }
            }
        }
    })
    .await
    .unwrap();
    assert!(current.is_string() && current != original);
    assert_eq!(list().await, json!({"viewers":[{"id":current}]}));
    witness.close(None).await.unwrap();
    drop(witness);
    drop(socket);
    drop(connection);
    fixture.finish().await;
}

type BridgeWs = tokio_tungstenite::WebSocketStream<super::super::stream::MuxStream>;

async fn send(socket: &mut BridgeWs, id: u32, method: &str, params: &Value) {
    socket
        .send(Message::Text(
            json!({"id":id,"method":method,"params":params})
                .to_string()
                .into(),
        ))
        .await
        .unwrap();
}

async fn received(socket: &mut BridgeWs, id: u32) -> Value {
    timeout(WAIT, async {
        loop {
            if let Message::Text(text) = socket.next().await.unwrap().unwrap() {
                let value: Value = serde_json::from_str(&text).unwrap();
                if value["id"] == id {
                    return value;
                }
            }
        }
    })
    .await
    .unwrap()
}

async fn closed_without(socket: &mut BridgeWs, id: u32) {
    timeout(WAIT, async {
        while let Some(Ok(frame)) = socket.next().await {
            match frame {
                Message::Text(text) => {
                    let reply: Value = serde_json::from_str(&text).unwrap();
                    assert_ne!(reply["id"], id, "old connection received {reply}");
                }
                Message::Close(_) => break,
                _ => {}
            }
        }
    })
    .await
    .unwrap();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn preview_helper_b_uses_two_realms_on_one_peer_and_fences_physical_egress() {
    use sodashitsu_protocol::web_preview::helper::{ATTACH, RENEW};
    let fixture = Fixture::new().await;
    let shared = fixture.shared();
    let f = &fixture.f;
    let origin = "https://controller.test";
    let mut connection = fixture.connection().await;
    let view_realm = connection.realm(Role::TerminalClient).await;
    let helper_realm = connection.realm(Role::TerminalClient).await;
    let mut foreign = fixture.connection().await;
    let foreign_realm = foreign.realm(Role::TerminalClient).await;
    let (mut browser, _) = connection
        .open_websocket_with_origin(view_realm.realm_id, Some(origin))
        .await;
    let (mut helper, _) = connection.open_websocket(helper_realm.realm_id).await;
    let (mut witness, _) = foreign
        .open_websocket_with_origin(foreign_realm.realm_id, Some("https://separate.test"))
        .await;
    let mut scope = json!({"workspace_id":f.workspace,"pane_id":f.pane,"run_id":f.run,"view_id":Uuid::new_v4()});
    send(&mut browser, 1, "preview_watch", &scope).await;
    let viewer = received(&mut browser, 1).await["result"]["viewer_id"].clone();
    assert!(viewer.is_string());
    send(&mut witness, 1, "preview_watch", &scope).await;
    let other = received(&mut witness, 1).await["result"]["viewer_id"].clone();
    assert!(other.is_string() && other != viewer);
    let attach = json!({"viewer_id":viewer});
    let (mut same_origin_foreign, _) = foreign
        .open_websocket_with_origin(foreign_realm.realm_id, Some(origin))
        .await;
    send(&mut same_origin_foreign, 2, ATTACH, &attach).await;
    assert_eq!(
        received(&mut same_origin_foreign, 2).await["error"],
        json!({"code":"preview_not_found"})
    );
    drop(same_origin_foreign);
    send(&mut helper, 2, ATTACH, &attach).await;
    let ready = received(&mut helper, 2).await["result"].clone();
    assert_eq!(ready["viewer_id"], viewer);
    assert_eq!(ready["origin"], origin);
    assert!(ready["helper_id"].is_string());
    let renew = json!({"viewer_id":viewer,"helper_id":ready["helper_id"]});

    let encoded = shared
        .panes
        .preview_fixture(PreviewTestPoint::BeforePublication);
    send(&mut helper, 3, RENEW, &renew).await;
    timeout(WAIT, encoded.ready.notified()).await.unwrap();
    scope["expected_viewer"] = viewer.clone();
    send(&mut browser, 3, "preview_watch", &scope).await;
    assert_eq!(
        received(&mut browser, 3).await["result"]["helper_connected"],
        true
    );
    let (physical, resume) = shared.ws_output_test.pause();
    encoded.resume.notify_one();
    timeout(WAIT, physical).await.unwrap().unwrap();
    connection.handle.stop();
    assert!(connection.owner.wait().await.physical_joined);
    timeout(WAIT, encoded.actor.get().unwrap().ended())
        .await
        .unwrap();
    resume.send(()).unwrap();
    closed_without(&mut helper, 3).await;
    assert!(
        foreign
            .try_open(helper_realm.realm_id, ChannelKind::Ws)
            .await
            .is_err()
    );
    send(&mut witness, 3, RENEW, &renew).await;
    assert_eq!(
        received(&mut witness, 3).await["error"],
        json!({"code":"preview_not_found"})
    );
    scope["expected_viewer"] = other.clone();
    send(&mut witness, 4, "preview_watch", &scope).await;
    assert_eq!(
        received(&mut witness, 4).await["result"]["viewer_id"],
        other
    );
    let (mut next, _) = foreign.open_websocket(foreign_realm.realm_id).await;
    send(&mut next, 1, ATTACH, &json!({"viewer_id":other})).await;
    let replacement = received(&mut next, 1).await["result"].clone();
    assert!(replacement["helper_id"].is_string());
    assert_ne!(replacement["helper_id"], ready["helper_id"]);
    assert_eq!(replacement["origin"], "https://separate.test");
    drop(next);
    drop(witness);
    drop(browser);
    drop(helper);
    drop(foreign);
    drop(connection);
    fixture.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn preview_preparations_group_checks_three_current_actual_bridge_owners() {
    use crate::runtime::lifecycle::ConnectionGrant;
    let fixture = Fixture::new().await;
    let peer = fixture.peer().await;
    let foreign_peer = fixture.peer().await;
    let shared = fixture.shared();
    let link = Uuid::new_v4();
    let ids: [Uuid; 3] = std::array::from_fn(|_| {
        fixture
            .realms
            .open(&peer.proof, link, Role::TerminalClient)
            .unwrap()
            .realm_id
    });
    let foreign_link = Uuid::new_v4();
    let foreign_id = fixture
        .realms
        .open(&foreign_peer.proof, foreign_link, Role::TerminalClient)
        .unwrap()
        .realm_id;
    let mut actors: Vec<_> = ids
        .into_iter()
        .map(|id| fixture.realms.actor(link, id).unwrap())
        .collect();
    actors.push(fixture.realms.actor(foreign_link, foreign_id).unwrap());
    let leases: Vec<_> = actors
        .iter()
        .map(|actor| {
            shared
                .clients
                .register(&shared.auth, actor.secret().unwrap())
                .unwrap()
        })
        .collect();
    let owners: Vec<_> = actors
        .iter()
        .zip(&leases)
        .map(|(actor, lease)| (lease.grant(&shared.auth).unwrap(), actor.downgrade()))
        .collect();
    let member = |index: usize| (&owners[index].0, Some(&owners[index].1));
    assert_eq!(
        ConnectionGrant::publish_preview_owners(&[member(0), member(1), member(2)], || 42).unwrap(),
        42
    );
    assert!(
        ConnectionGrant::publish_preview_owners(&[member(0), member(1), member(1)], || ()).is_ok()
    );
    assert!(
        ConnectionGrant::publish_preview_owners(&[member(0), member(1), member(3)], || ()).is_err()
    );
    assert!(
        ConnectionGrant::publish_preview_owners(
            &[member(0), member(1), (&owners[2].0, Some(&owners[1].1))],
            || ()
        )
        .is_err()
    );
    fixture.realms.close(link, ids[2]).unwrap();
    assert!(
        ConnectionGrant::publish_preview_owners(&[member(0), member(1), member(2)], || ()).is_err()
    );
    assert!(ConnectionGrant::publish_preview_owners(&[member(0), member(1)], || ()).is_ok());
    drop(leases);
    fixture.finish().await;
}
