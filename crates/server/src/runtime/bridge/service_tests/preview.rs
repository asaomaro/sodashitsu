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
