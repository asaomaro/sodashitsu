use super::*;
use crate::ws_client::tests::{pair, welcome};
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
    let (ws, fake) = pair(true, welcome(), async move |mut ws| {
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
    let (ws, fake) = pair(true, welcome(), async move |mut ws| {
        let first = receive(&mut ws).await;
        assert_eq!(first["method"], "preview_ws_write");
        reply(&mut ws, &first, "error", json!({"code":"capacity"})).await;
        let denied_at = Instant::now();
        fixture_refused.notify_one();
        for expected in [
            "preview_helper_renew",
            "work_export_start",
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
    control.call(Method::PreviewRenew, json!({})).await.unwrap();
    control.call(Method::ExportStart, json!({})).await.unwrap();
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
    let (ws, fake) = pair(true, welcome(), async move |mut ws| {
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
    let (ws, fake) = pair(true, welcome(), async move |mut ws| {
        let in_flight = receive(&mut ws).await;
        assert_eq!(in_flight["method"], "work_export_start");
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
    let running = tokio::spawn(async move { client.call(Method::ExportStart, json!({})).await });
    blocked.notified().await;
    let client = control.clone();
    let deadline = Instant::now() + Duration::from_millis(25);
    let begin =
        tokio::spawn(async move { client.begin(Kind::Http, json!({}), Some(deadline)).await });
    sleep_until(deadline).await;
    release.notify_one();
    running.await.unwrap().unwrap();
    assert_eq!(begin.await.unwrap().err().unwrap(), CallError::Unsent);
    control.call(Method::PreviewRenew, json!({})).await.unwrap();
    control.stop();
    owner.await.unwrap().unwrap();
    fake.await.unwrap();
}
