use super::{Fixture, Role, id};
use crate::runtime::bridge::stream::MuxStream;
use base64::{Engine, engine::general_purpose::STANDARD};
use futures_util::{SinkExt, StreamExt};
use serde_json::{Value, json};
use std::{fs, os::unix::fs::PermissionsExt, path::Path, time::Duration};
use tokio::time::timeout;
use tokio_tungstenite::{WebSocketStream, tungstenite::Message};

const WAIT: Duration = Duration::from_secs(5);
const PNG: &[u8] = b"\x89PNG\r\n\x1a\n\0\0\0\x0dIHDR";

async fn send(socket: &mut WebSocketStream<MuxStream>, id: u32, action: &str, params: Value) {
    socket
        .send(Message::Text(
            json!({"id":id,"method":format!("clipboard_image_{action}"),"params":params})
                .to_string()
                .into(),
        ))
        .await
        .unwrap();
}

async fn response(socket: &mut WebSocketStream<MuxStream>, id: u32) -> Value {
    let response = timeout(WAIT, socket.next())
        .await
        .unwrap()
        .unwrap()
        .unwrap();
    let value: Value = serde_json::from_str(response.to_text().unwrap()).unwrap();
    assert_eq!(value["id"], id);
    value
}

async fn rpc(
    socket: &mut WebSocketStream<MuxStream>,
    id: u32,
    action: &str,
    params: Value,
) -> Value {
    send(socket, id, action, params).await;
    response(socket, id).await
}

fn begin(fixture: &Fixture) -> Value {
    json!({
        "workspace_id":fixture.f.workspace,"pane_id":fixture.f.pane,"run_id":fixture.f.run,
        "mime":"image/png","size":PNG.len(),
    })
}

fn chunk(transfer: &Value, offset: usize, data: &[u8]) -> Value {
    json!({"transfer_id":transfer,"offset":offset,"data":STANDARD.encode(data)})
}

#[tokio::test(flavor = "multi_thread", worker_threads = 3)]
async fn remote_clipboard_owns_the_exact_screen_run_and_slot() {
    let fixture = Fixture::new().await;
    let mut connection = fixture.connection().await;
    let realm = connection.realm(Role::TerminalClient).await;
    let (mut screen, _) = connection.open_websocket(realm.realm_id).await;
    let (mut foreign, _) = connection.open_websocket(realm.realm_id).await;
    let mut wrong = begin(&fixture);
    wrong["run_id"] = json!(id());
    assert_eq!(
        rpc(&mut screen, 1, "begin", wrong).await["error"]["code"],
        "run_changed"
    );
    let begun = rpc(&mut screen, 2, "begin", begin(&fixture)).await;
    let transfer = &begun["result"]["transfer_id"];
    assert!(transfer.as_str().is_some(), "{begun}");
    assert_eq!(
        rpc(&mut foreign, 3, "begin", begin(&fixture)).await["error"]["code"],
        "capacity"
    );
    assert_eq!(
        rpc(&mut foreign, 4, "chunk", chunk(transfer, 0, PNG)).await["error"]["code"],
        "run_changed"
    );
    assert_eq!(
        rpc(&mut screen, 5, "chunk", chunk(transfer, 1, PNG)).await["error"]["code"],
        "invalid_input"
    );
    let begun = rpc(&mut foreign, 6, "begin", begin(&fixture)).await;
    let transfer = &begun["result"]["transfer_id"];
    assert!(transfer.as_str().is_some(), "{begun}");
    assert_eq!(
        rpc(&mut foreign, 7, "cancel", json!({"transfer_id":transfer})).await["result"]["cancelled"],
        true
    );
    let begun = rpc(&mut screen, 8, "begin", begin(&fixture)).await;
    let transfer = &begun["result"]["transfer_id"];
    assert!(transfer.as_str().is_some(), "{begun}");
    assert_eq!(
        rpc(&mut screen, 9, "chunk", chunk(transfer, 0, PNG)).await["result"]["next_offset"],
        PNG.len()
    );
    let committed = rpc(&mut screen, 10, "commit", json!({"transfer_id":transfer})).await;
    let path = Path::new(committed["result"]["path"].as_str().unwrap());
    assert_eq!(
        path.parent().unwrap(),
        fixture.f.config.state_dir.join("clipboard-images")
    );
    assert_eq!(fs::read(path).unwrap(), PNG);
    assert_eq!(
        fs::metadata(path).unwrap().permissions().mode() & 0o777,
        0o600
    );
    assert_eq!(
        rpc(&mut screen, 11, "commit", json!({"transfer_id":transfer})).await["error"]["code"],
        "run_changed"
    );
    drop((screen, foreign, connection));
    fixture.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn remote_clipboard_does_not_save_when_the_attachment_ends_before_publication() {
    let fixture = Fixture::new().await;
    let shared = fixture.shared();
    let mut connection = fixture.connection().await;
    let realm = connection.realm(Role::TerminalClient).await;
    let (mut screen, _) = connection.open_websocket(realm.realm_id).await;
    let begun = rpc(&mut screen, 1, "begin", begin(&fixture)).await;
    let transfer = &begun["result"]["transfer_id"];
    assert_eq!(
        rpc(&mut screen, 2, "chunk", chunk(transfer, 0, PNG)).await["result"]["next_offset"],
        PNG.len()
    );
    let (paused, release) = shared.clipboard_images.pause_next_commit_for_test();
    send(&mut screen, 3, "commit", json!({"transfer_id":transfer})).await;
    timeout(WAIT, paused).await.unwrap().unwrap();

    let close = id();
    connection
        .handle
        .send_link(&super::Control::RealmClose {
            request_id: close,
            realm_id: realm.realm_id,
        })
        .unwrap();
    let event = connection.event().await;
    assert!(
        matches!(event.control, super::Control::RealmClosed { request_id, .. } if request_id == close)
    );
    event.completion.finish(Ok(()));
    release.send(()).unwrap();
    timeout(WAIT, async {
        while !shared.clipboard_images.available_for_test() {
            tokio::task::yield_now().await;
        }
    })
    .await
    .unwrap();
    let path = fixture.f.config.state_dir.join("clipboard-images");
    assert_eq!(fs::read_dir(path).unwrap().count(), 0);
    let realm = connection.realm(Role::TerminalClient).await;
    let (mut replacement, _) = connection.open_websocket(realm.realm_id).await;
    let begun = rpc(&mut replacement, 4, "begin", begin(&fixture)).await;
    assert!(begun["result"]["transfer_id"].is_string(), "{begun}");
    drop((screen, replacement, connection));
    fixture.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn remote_clipboard_path_is_fenced_at_the_physical_reply() {
    let fixture = Fixture::new().await;
    let shared = fixture.shared();
    let mut connection = fixture.connection().await;
    let realm = connection.realm(Role::TerminalClient).await;
    let (mut screen, lease) = connection.open_websocket(realm.realm_id).await;
    let begun = rpc(&mut screen, 1, "begin", begin(&fixture)).await;
    let transfer = &begun["result"]["transfer_id"];
    assert_eq!(
        rpc(&mut screen, 2, "chunk", chunk(transfer, 0, PNG)).await["result"]["next_offset"],
        PNG.len()
    );
    let (writing, release) = shared.ws_output_test.pause_for(lease);
    send(&mut screen, 3, "commit", json!({"transfer_id":transfer})).await;
    timeout(WAIT, writing).await.unwrap().unwrap();
    let directory = fixture.f.config.state_dir.join("clipboard-images");
    let file = fs::read_dir(directory).unwrap().next().unwrap().unwrap();
    assert_eq!(fs::read(file.path()).unwrap(), PNG);
    shared.clients.cancel_connection_for_test(lease);
    release.send(()).unwrap();
    timeout(WAIT, async {
        while let Some(Ok(frame)) = screen.next().await {
            if let Message::Text(text) = frame {
                let value: Value = serde_json::from_str(&text).unwrap();
                assert!(value["result"]["path"].is_null());
            }
        }
    })
    .await
    .unwrap();
    drop((screen, connection));
    fixture.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn remote_clipboard_close_cancels_before_the_close_reply_can_flush() {
    let fixture = Fixture::new().await;
    let shared = fixture.shared();
    let mut connection = fixture.connection().await;
    let realm = connection.realm(Role::TerminalClient).await;
    let (mut screen, _) = connection.open_websocket(realm.realm_id).await;
    let begun = rpc(&mut screen, 1, "begin", begin(&fixture)).await;
    let transfer = &begun["result"]["transfer_id"];
    assert_eq!(
        rpc(&mut screen, 2, "chunk", chunk(transfer, 0, PNG)).await["result"]["next_offset"],
        PNG.len()
    );
    let (paused, release) = shared.clipboard_images.pause_next_commit_for_test();
    send(&mut screen, 3, "commit", json!({"transfer_id":transfer})).await;
    timeout(WAIT, paused).await.unwrap().unwrap();
    let closing = shared.questions.gate_screen_close();
    screen.send(Message::Close(None)).await.unwrap();
    timeout(WAIT, closing.entered.notified()).await.unwrap();
    release.send(()).unwrap();
    timeout(Duration::from_secs(2), async {
        while !shared.clipboard_images.available_for_test() {
            tokio::task::yield_now().await;
        }
    })
    .await
    .unwrap();
    let path = fixture.f.config.state_dir.join("clipboard-images");
    assert_eq!(fs::read_dir(path).unwrap().count(), 0);
    closing.resume.notify_one();
    drop((screen, connection));
    fixture.finish().await;
}

#[tokio::test]
async fn remote_clipboard_deadline_releases_the_slot_on_an_idle_terminal_socket() {
    let fixture = Fixture::new().await;
    let shared = fixture.shared();
    let mut connection = fixture.connection().await;
    let summary = connection.realm(Role::Summary).await;
    assert!(
        connection
            .try_open(summary.realm_id, super::ChannelKind::Ws)
            .await
            .is_err()
    );
    let terminal = connection.realm(Role::TerminalClient).await;
    let (mut screen, _) = connection.open_websocket(terminal.realm_id).await;
    shared
        .clipboard_images
        .set_remote_lifetime_for_test(Duration::from_millis(300));
    let begun = rpc(&mut screen, 1, "begin", begin(&fixture)).await;
    let transfer = &begun["result"]["transfer_id"];
    assert!(transfer.is_string(), "{begun}");
    assert!(!shared.clipboard_images.available_for_test());

    timeout(WAIT, async {
        while !shared.clipboard_images.available_for_test() {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .unwrap();
    assert_eq!(
        rpc(&mut screen, 2, "chunk", chunk(transfer, 0, PNG)).await["error"]["code"],
        "run_changed"
    );
    let begun = rpc(&mut screen, 3, "begin", begin(&fixture)).await;
    assert!(begun["result"]["transfer_id"].is_string(), "{begun}");
    assert!(!fixture.f.config.state_dir.join("clipboard-images").exists());
    drop((screen, connection));
    fixture.finish().await;
}
