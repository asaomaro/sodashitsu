use super::*;
use crate::fixture::{pair, welcome};
use std::sync::Arc;
use tokio::{net::TcpStream, sync::Notify};

type FakeSocket = WebSocketStream<TcpStream>;

async fn receive(ws: &mut FakeSocket) -> Value {
    let message = ws.next().await.unwrap().unwrap();
    serde_json::from_str(&message.into_text().unwrap()).unwrap()
}

async fn reply(ws: &mut FakeSocket, operation: &Value, field: &str, body: Value) {
    ws.send(Message::Text(
        json!({"id":operation["id"],field:body}).to_string().into(),
    ))
    .await
    .unwrap();
}

#[tokio::test]
async fn abandoned_begin_cancels_its_late_id_on_the_same_socket() {
    let began = Arc::new(Notify::new());
    let release = Arc::new(Notify::new());
    let stream_id = Uuid::from_u128(15);
    let fixture_began = began.clone();
    let fixture_release = release.clone();
    let (ws, fake) = pair(welcome(), async move |mut ws| {
        let begin = receive(&mut ws).await;
        assert_eq!(begin["method"], "preview_ws_begin");
        fixture_began.notify_one();
        fixture_release.notified().await;
        reply(
            &mut ws,
            &begin,
            "result",
            json!({"stream_id":stream_id, "protocol":"selected"}),
        )
        .await;
        let cancel = receive(&mut ws).await;
        assert_eq!(cancel["method"], "preview_ws_cancel");
        assert_eq!(cancel["params"], json!({"stream_id":stream_id}));
        reply(&mut ws, &cancel, "result", json!({"removed":true})).await;
    })
    .await;
    let (control, task) = Control::start(ws.unwrap());
    let client = control.clone();
    let browser = tokio::spawn(async move { client.begin(Kind::WebSocket, json!({}), None).await });
    began.notified().await;
    browser.abort();
    assert!(browser.await.err().unwrap().is_cancelled());
    release.notify_one();
    tokio::time::timeout(Duration::from_secs(3), fake)
        .await
        .unwrap()
        .unwrap();
    control.stop();
    task.await.unwrap().unwrap();
}

async fn write(control: &Control) -> Result<Answer, CallError> {
    let op = Operation::SocketWrite(Uuid::from_u128(7), STANDARD.encode([0, 255, 1]), true);
    control.call_on(op, &control.data).await
}

#[tokio::test]
async fn only_definitive_capacity_retries_once_and_control_overtakes_data() {
    let refused = Arc::new(Notify::new());
    let fixture_refused = refused.clone();
    let (ws, fake) = pair(welcome(), async move |mut ws| {
        let first = receive(&mut ws).await;
        assert_eq!(first["method"], "preview_ws_write");
        reply(&mut ws, &first, "error", json!({"code":"capacity"})).await;
        let denied_at = Instant::now();
        fixture_refused.notify_one();
        for expected in [
            "preview_helper_renew",
            "preview_helper_active",
            "preview_http_cancel",
        ] {
            let next = receive(&mut ws).await;
            assert_eq!(next["method"], expected);
            assert!(denied_at.elapsed() < Duration::from_secs(1));
            reply(&mut ws, &next, "result", json!({"removed":true})).await;
        }
        let retry = receive(&mut ws).await;
        assert!(denied_at.elapsed() >= Duration::from_millis(990));
        assert_eq!(retry["method"], first["method"]);
        assert_eq!(retry["params"], first["params"]);
        reply(&mut ws, &retry, "error", json!({"code":"capacity"})).await;

        let last = receive(&mut ws).await;
        assert_eq!(last["method"], first["method"]);
        ws.close(None).await.unwrap();
        assert!(
            tokio::time::timeout(Duration::from_secs(1), ws.next())
                .await
                .is_ok()
        );
    })
    .await;
    let (control, owner) = Control::start(ws.unwrap());
    let client = control.clone();
    let writing = tokio::spawn(async move { write(&client).await.err().unwrap() });
    refused.notified().await;
    control.call(PreviewMethod::Renew, json!({})).await.unwrap();
    control
        .call(PreviewMethod::Active, json!({}))
        .await
        .unwrap();
    control
        .call_on(
            Operation::Cancel(Kind::Http, Uuid::from_u128(8)),
            &control.priority,
        )
        .await
        .unwrap();
    assert_eq!(
        writing.await.unwrap(),
        CallError::Rejected("capacity".to_owned())
    );
    assert_eq!(write(&control).await.err().unwrap(), CallError::Transport);
    assert_eq!(owner.await.unwrap(), Err(CallError::Transport));
    fake.await.unwrap();
}

#[tokio::test]
async fn http_and_websocket_data_share_the_same_64_operations_per_second() {
    let id = Uuid::from_u128(7);
    let (ws, fake) = pair(welcome(), async move |mut ws| {
        let start = Instant::now();
        let mut first = start;
        for index in 0..68 {
            let operation = receive(&mut ws).await;
            let expected = match index % 4 {
                0 => "preview_http_read",
                1 => "preview_ws_read",
                2 => "preview_http_write",
                _ => "preview_ws_write",
            };
            assert_eq!(operation["method"], expected);
            assert_eq!(operation["params"]["stream_id"], json!(id));
            if index == 0 {
                first = Instant::now();
            }
            if index == 64 {
                assert!(
                    first.elapsed() >= Duration::from_millis(990),
                    "{:?}",
                    first.elapsed()
                );
            }
            reply(&mut ws, &operation, "result", json!({})).await;
        }
    })
    .await;
    let (control, owner) = Control::start(ws.unwrap());
    for index in 0..68 {
        let operation = match index % 4 {
            0 => Operation::HttpRead(id),
            1 => Operation::SocketRead(id),
            2 => Operation::HttpWrite(id, String::new(), true),
            _ => Operation::SocketWrite(id, String::new(), false),
        };
        control.call_on(operation, &control.data).await.unwrap();
    }
    control.stop();
    owner.await.unwrap().unwrap();
    fake.await.unwrap();
}

#[tokio::test]
async fn an_expired_queued_http_begin_is_never_written_and_the_owner_remains_live() {
    let blocked = Arc::new(Notify::new());
    let release = Arc::new(Notify::new());
    let fixture_blocked = blocked.clone();
    let fixture_release = release.clone();
    let (ws, fake) = pair(welcome(), async move |mut ws| {
        let in_flight = receive(&mut ws).await;
        assert_eq!(in_flight["method"], "preview_helper_active");
        fixture_blocked.notify_one();
        fixture_release.notified().await;
        reply(&mut ws, &in_flight, "result", json!({})).await;
        let after = receive(&mut ws).await;
        assert_eq!(after["method"], "preview_helper_renew");
        reply(&mut ws, &after, "result", json!({})).await;
    })
    .await;
    let (control, owner) = Control::start(ws.unwrap());
    let client = control.clone();
    let running = tokio::spawn(async move { client.call(PreviewMethod::Active, json!({})).await });
    blocked.notified().await;
    let client = control.clone();
    let deadline = Instant::now() + Duration::from_millis(25);
    let begin =
        tokio::spawn(async move { client.begin(Kind::Http, json!({}), Some(deadline)).await });
    sleep_until(deadline).await;
    release.notify_one();
    running.await.unwrap().unwrap();
    assert_eq!(begin.await.unwrap().err().unwrap(), CallError::Unsent);
    control.call(PreviewMethod::Renew, json!({})).await.unwrap();
    control.stop();
    owner.await.unwrap().unwrap();
    fake.await.unwrap();
}

#[tokio::test]
async fn a_burst_of_stream_closures_cannot_close_the_healthy_display() {
    const BURST: usize = CONTROL_QUEUE + 1;
    let hold = Arc::new(Notify::new());
    let release = Arc::new(Notify::new());
    let holding = hold.clone();
    let released = release.clone();
    let (ws, fake) = pair(welcome(), async move |mut ws| {
        // The peer keeps the same fixed per-second allowance as the real
        // management WS, even with more unretired handles than active sockets.
        let mut window = (Instant::now(), 0);
        let charge = |window: &mut (Instant, u32)| {
            if window.0.elapsed() >= Duration::from_secs(1) {
                *window = (Instant::now(), 0);
            }
            assert!(
                window.1 < MANAGEMENT_REQUESTS_PER_SECOND,
                "server control budget exceeded"
            );
            window.1 += 1;
        };
        for index in 0..=BURST {
            let begin = receive(&mut ws).await;
            charge(&mut window);
            assert_eq!(begin["method"], "preview_ws_begin");
            reply(
                &mut ws,
                &begin,
                "result",
                json!({
                    "stream_id":Uuid::from_u128(index as u128 + 1), "protocol":""
                }),
            )
            .await;
        }
        let blocked = receive(&mut ws).await;
        charge(&mut window);
        assert_eq!(blocked["method"], "preview_helper_renew");
        holding.notify_one();
        released.notified().await;
        reply(&mut ws, &blocked, "result", json!({})).await;
        let mut cancelled = Vec::new();
        let mut healthy = false;
        while cancelled.len() < BURST || !healthy {
            let call = receive(&mut ws).await;
            match call["method"].as_str().unwrap() {
                "preview_ws_cancel" => {
                    charge(&mut window);
                    let id = call["params"]["stream_id"]
                        .as_str()
                        .and_then(parse_id)
                        .unwrap();
                    assert!(id.as_u128() <= BURST as u128 && !cancelled.contains(&id));
                    cancelled.push(id);
                    reply(&mut ws, &call, "result", json!({"removed":true})).await;
                }
                "preview_ws_read" => {
                    assert!(!healthy);
                    assert_eq!(
                        call["params"]["stream_id"],
                        json!(Uuid::from_u128(BURST as u128 + 1))
                    );
                    assert!(
                        cancelled.len() < BURST,
                        "healthy display waited for every cancellation"
                    );
                    healthy = true;
                    reply(&mut ws, &call, "result", json!({"kind":"wait"})).await;
                }
                unexpected => panic!("unexpected management RPC {unexpected}"),
            }
        }
        let waiting = receive(&mut ws).await;
        charge(&mut window);
        assert_eq!(waiting["method"], "preview_ws_begin");
        assert_eq!(waiting["params"]["test"], "queued during cleanup");
        reply(
            &mut ws,
            &waiting,
            "result",
            json!({
                "stream_id":Uuid::from_u128(BURST as u128 + 2), "protocol":""
            }),
        )
        .await;
    })
    .await;
    let (control, owner) = Control::start(ws.unwrap());
    let mut closing = Vec::new();
    for _ in 0..BURST {
        closing.push(
            control
                .begin(Kind::WebSocket, json!({}), None)
                .await
                .unwrap()
                .0,
        );
    }
    let mut healthy = control
        .begin(Kind::WebSocket, json!({}), None)
        .await
        .unwrap()
        .0;
    let notifier = control.clone();
    let renewal = tokio::spawn(async move { notifier.call(PreviewMethod::Renew, json!({})).await });
    hold.notified().await;
    drop(closing);
    let waiting = control.begin(
        Kind::WebSocket,
        json!({"test":"queued during cleanup"}),
        None,
    );
    tokio::pin!(waiting);
    assert!(futures_util::poll!(waiting.as_mut()).is_pending());
    release.notify_one();
    renewal.await.unwrap().unwrap();
    assert_eq!(healthy.read().await.unwrap()["kind"], "wait");
    healthy.finish();
    waiting.await.unwrap().0.finish();
    fake.await.unwrap();
    control.stop();
    owner.await.unwrap().unwrap();
}

#[tokio::test(start_paused = true)]
async fn a_written_preview_request_with_a_lost_reply_never_replays() {
    let (written, received) = oneshot::channel();
    let (ws, peer) = pair(welcome(), async move |mut ws| {
        let first = receive(&mut ws).await;
        assert_eq!(
            first,
            json!({
                "id":1, "method":"preview_ws_write",
                "params":{"stream_id":Uuid::from_u128(7),"data":STANDARD.encode([0,255,1]),"binary":true},
            })
        );
        written.send(()).unwrap();
        assert!(!matches!(ws.next().await, Some(Ok(Message::Text(_)))));
    })
    .await;
    let (control, owner) = Control::start(ws.unwrap());
    let client = control.clone();
    let pending = tokio::spawn(async move { write(&client).await.map(|_| ()) });
    received.await.unwrap();
    tokio::time::advance(RPC_LIMIT).await;
    assert_eq!(pending.await.unwrap(), Err(CallError::Transport));
    assert_eq!(owner.await.unwrap(), Err(CallError::Transport));
    assert!(matches!(write(&control).await, Err(CallError::Transport)));
    peer.await.unwrap();
}
