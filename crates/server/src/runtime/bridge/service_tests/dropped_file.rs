use super::{Fixture, Role, id};
use crate::runtime::bridge::stream::MuxStream;
use base64::{
    Engine,
    engine::general_purpose::{STANDARD, URL_SAFE_NO_PAD},
};
use futures_util::{SinkExt, StreamExt};
use serde_json::{Value, json};
use std::{fs, path::Path, time::Duration};
use tokio::time::timeout;
use tokio_tungstenite::{WebSocketStream, tungstenite::Message};

async fn send(socket: &mut WebSocketStream<MuxStream>, id: u32, action: &str, params: Value) {
    socket
        .send(Message::Text(
            json!({"id":id,"method":format!("dropped_file_{action}"),"params":params})
                .to_string()
                .into(),
        ))
        .await
        .unwrap();
}
async fn response(socket: &mut WebSocketStream<MuxStream>, id: u32) -> Value {
    let frame = timeout(Duration::from_secs(5), socket.next())
        .await
        .unwrap()
        .unwrap()
        .unwrap();
    let value: Value = serde_json::from_str(frame.to_text().unwrap()).unwrap();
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
fn begin(f: &Fixture, transfer: uuid::Uuid, size: usize) -> Value {
    json!({"transfer_id":transfer,"workspace_id":f.f.workspace,"pane_id":f.f.pane,"run_id":f.f.run,"name_base64":URL_SAFE_NO_PAD.encode("資料.txt"),"size":size,"hold_ms":20000})
}
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn remote_file_real_actor_saves_empty_and_multiple_parts() {
    let f = Fixture::new().await;
    let mut c = f.connection().await;
    let realm = c.realm(Role::TerminalClient).await;
    let (mut ws, _) = c.open_websocket(realm.realm_id).await;
    for (n, data) in [Vec::new(), vec![42u8; 300_000]].into_iter().enumerate() {
        let transfer = id();
        let base = 10 * n as u32 + 1;
        let b = rpc(&mut ws, base, "begin", begin(&f, transfer, data.len())).await;
        assert_eq!(b["result"]["transfer_id"], transfer.to_string(), "{b}");
        for (i, part) in data.chunks(150_000).enumerate() {
            let a = rpc(
                &mut ws,
                base + 1 + i as u32,
                "chunk",
                json!({"transfer_id":transfer,"offset":i*150_000,"data":STANDARD.encode(part)}),
            )
            .await;
            assert_eq!(
                a["result"]["next_offset"],
                (i * 150_000 + part.len()) as u64,
                "{a}"
            );
        }
        let result = rpc(&mut ws, base + 4, "commit", json!({"transfer_id":transfer})).await;
        let path = Path::new(result["result"]["path"].as_str().expect("saved path"));
        assert!(path.starts_with(f.f.config.state_dir.join("dropped-files")));
        assert_eq!(fs::read(path).unwrap(), data);
    }
    drop((ws, c));
    f.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn remote_file_path_is_fenced_at_physical_write() {
    let f = Fixture::new().await;
    let shared = f.shared();
    let mut c = f.connection().await;
    let realm = c.realm(Role::TerminalClient).await;
    let (mut ws, lease) = c.open_websocket(realm.realm_id).await;
    let transfer = id();
    let b = rpc(&mut ws, 1, "begin", begin(&f, transfer, 0)).await;
    assert_eq!(b["result"]["transfer_id"], transfer.to_string());
    let (writing, release) = shared.ws_output_test.pause_for(lease);
    send(&mut ws, 2, "commit", json!({"transfer_id":transfer})).await;
    timeout(Duration::from_secs(5), writing)
        .await
        .unwrap()
        .unwrap();
    shared.clients.cancel_connection_for_test(lease);
    release.send(()).unwrap();
    timeout(Duration::from_secs(5), async {
        while let Some(Ok(frame)) = ws.next().await {
            if let Message::Text(text) = frame {
                let value: Value = serde_json::from_str(&text).unwrap();
                assert!(value["result"]["path"].is_null());
            }
        }
    })
    .await
    .unwrap();
    drop((ws, c));
    f.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn remote_file_cancel_and_invalid_offset_keep_other_ids_isolated() {
    let f = Fixture::new().await;
    let mut c = f.connection().await;
    let realm = c.realm(Role::TerminalClient).await;
    let (mut ws, _) = c.open_websocket(realm.realm_id).await;
    let transfer = id();
    assert!(rpc(&mut ws, 1, "begin", begin(&f, transfer, 1)).await["result"].is_object());
    let other = id();
    let wrong = rpc(
        &mut ws,
        2,
        "chunk",
        json!({"transfer_id":other,"offset":0,"data":"eA=="}),
    )
    .await;
    assert_eq!(wrong["error"]["code"], "run_changed");
    let invalid = rpc(
        &mut ws,
        3,
        "chunk",
        json!({"transfer_id":transfer,"offset":1,"data":"eA=="}),
    )
    .await;
    assert_eq!(invalid["error"]["code"], "dropped_file_invalid");
    drop((ws, c));
    f.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn cancel_and_ping_are_served_while_the_worker_is_paused() {
    use crate::runtime::dropped_files::PauseAt;
    let f = Fixture::new().await;
    let shared = f.shared();
    let mut c = f.connection().await;
    let realm = c.realm(Role::TerminalClient).await;
    let (mut ws, _) = c.open_websocket(realm.realm_id).await;
    let transfer = id();
    assert!(rpc(&mut ws, 1, "begin", begin(&f, transfer, 0)).await["result"].is_object());
    let (paused, release) = shared.dropped_files.pause_next(PauseAt::BeforeRename);
    // Pause must be installed before admission, so use a fresh transfer.
    rpc(&mut ws, 2, "cancel", json!({"transfer_id":transfer})).await;
    timeout(Duration::from_secs(5), async {
        while shared.dropped_files.receiving() {
            tokio::task::yield_now().await;
        }
    })
    .await
    .unwrap();
    let next = id();
    loop {
        let b = rpc(&mut ws, 3, "begin", begin(&f, next, 0)).await;
        if b["result"].is_object() {
            break;
        }
        assert_eq!(b["error"]["code"], "dropped_file_busy");
        tokio::task::yield_now().await;
    }
    send(&mut ws, 4, "commit", json!({"transfer_id":next})).await;
    timeout(Duration::from_secs(5), paused)
        .await
        .unwrap()
        .unwrap();
    ws.send(Message::Text(
        json!({"id":5,"method":"ping"}).to_string().into(),
    ))
    .await
    .unwrap();
    assert_eq!(response(&mut ws, 5).await["result"]["pong"], true);
    assert!(rpc(&mut ws, 6, "cancel", json!({"transfer_id":next})).await["result"].is_object());
    release.send(()).unwrap();
    let committed = response(&mut ws, 4).await;
    assert!(committed["result"]["path"].is_null());
    drop((ws, c));
    f.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn begin_can_be_cancelled_without_waiting_for_ack() {
    let f = Fixture::new().await;
    let mut c = f.connection().await;
    let realm = c.realm(Role::TerminalClient).await;
    let (mut ws, _) = c.open_websocket(realm.realm_id).await;
    let transfer = id();
    send(&mut ws, 1, "begin", begin(&f, transfer, 1)).await;
    send(&mut ws, 2, "cancel", json!({"transfer_id":transfer})).await;
    let mut ids = Vec::new();
    for _ in 0..2 {
        let frame = timeout(Duration::from_secs(5), ws.next())
            .await
            .unwrap()
            .unwrap()
            .unwrap();
        let value: Value = serde_json::from_str(frame.to_text().unwrap()).unwrap();
        let id = value["id"].as_u64().unwrap();
        if id == 2 {
            assert!(value["result"].is_object(), "{value}");
        }
        ids.push(id);
    }
    ids.sort();
    assert_eq!(ids, [1, 2]);
    drop((ws, c));
    f.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn four_in_flight_chunks_are_acknowledged_in_order() {
    let f = Fixture::new().await;
    let mut c = f.connection().await;
    let realm = c.realm(Role::TerminalClient).await;
    let (mut ws, _) = c.open_websocket(realm.realm_id).await;
    let transfer = id();
    assert!(rpc(&mut ws, 1, "begin", begin(&f, transfer, 4)).await["result"].is_object());
    for i in 0..4 {
        send(
            &mut ws,
            i + 2,
            "chunk",
            json!({"transfer_id":transfer,"offset":i,"data":"eA=="}),
        )
        .await;
    }
    for i in 0..4 {
        let ack = response(&mut ws, i + 2).await;
        assert_eq!(ack["result"]["next_offset"], i + 1);
    }
    let result = rpc(&mut ws, 6, "commit", json!({"transfer_id":transfer})).await;
    assert_eq!(
        fs::read(result["result"]["path"].as_str().unwrap()).unwrap(),
        b"xxxx"
    );
    drop((ws, c));
    f.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn closed_remote_worker_reports_deadline_or_storage_for_part_and_finish() {
    use crate::runtime::dropped_files::{Failure, Stop};
    use axum::body::Bytes;
    use sodashitsu_protocol::dropped_file::remote::Begin;
    use std::time::Instant;

    let f = Fixture::new().await;
    let peer = f.peer().await;
    let link = id();
    let realm = f
        .realms
        .open(&peer.proof, link, Role::TerminalClient)
        .unwrap();
    let actor = f.realms.actor(link, realm.realm_id).unwrap();
    let secret = actor.secret().unwrap();
    let shared = f.shared();
    let lease = shared
        .clients
        .register(&shared.auth, secret.clone())
        .unwrap();
    let grant = lease.grant(&shared.auth).unwrap();
    for expired in [true, false] {
        for finish in [false, true] {
            shared.dropped_files.override_worker_deadlines(
                if expired {
                    Duration::from_secs(5)
                } else {
                    Duration::from_millis(50)
                },
                Duration::from_secs(2),
            );
            let deadline = Instant::now()
                + if expired {
                    Duration::from_millis(100)
                } else {
                    Duration::from_secs(5)
                };
            let request = Begin::parse(begin(&f, id(), if finish { 0 } else { 1 })).unwrap();
            let mut save = shared
                .dropped_files
                .admit_remote(
                    secret.clone(),
                    grant.clone(),
                    &actor,
                    &shared.agents,
                    request,
                    deadline,
                    Stop::new(),
                )
                .await
                .unwrap();
            let mut input = save.take_input().unwrap();
            let mut completion = save.completion();
            timeout(Duration::from_secs(4), completion.settled())
                .await
                .unwrap()
                .unwrap();
            let result = if finish {
                input.finish().await
            } else {
                input.part(Bytes::from_static(b"x")).await
            };
            assert_eq!(
                result,
                Err(if expired {
                    Failure::Timeout
                } else {
                    Failure::Storage
                }),
                "expired={expired} finish={finish}"
            );
            drop((input, save));
        }
    }
    f.realms.close(link, realm.realm_id).unwrap();
    drop((lease, actor, shared, peer));
    f.finish().await;
}
