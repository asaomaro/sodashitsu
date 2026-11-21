use super::*;
use std::cell::Cell;
use std::future::Future;
use tokio::net::{TcpListener, TcpStream};
use tokio_tungstenite::{
    accept_hdr_async,
    tungstenite::handshake::server::{Request, Response},
};

const ID: &str = "11111111-1111-4111-8111-111111111111";

pub(crate) async fn pair<Fut: Future<Output = ()> + Send + 'static>(
    protocol: bool,
    welcome: Value,
    body: impl FnOnce(WebSocketStream<TcpStream>) -> Fut + Send + 'static,
) -> (Result<Socket, Failure>, tokio::task::JoinHandle<()>) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let origin = format!("http://{}", listener.local_addr().unwrap());
    let expected_origin = origin.clone();
    let server = tokio::spawn(async move {
        let (tcp, _) = listener.accept().await.unwrap();
        let mut ws = accept_hdr_async(tcp, move |request: &Request, mut response: Response| {
            assert_eq!(request.uri().path(), "/api/v1/ws");
            assert_eq!(request.headers()[header::ORIGIN], expected_origin);
            assert_eq!(
                request.headers()[header::COOKIE],
                "soda_rust_session=fixture"
            );
            assert_eq!(request.headers()[header::SEC_WEBSOCKET_PROTOCOL], PROTOCOL);
            if protocol {
                response.headers_mut().insert(
                    header::SEC_WEBSOCKET_PROTOCOL,
                    header::HeaderValue::from_static(PROTOCOL),
                );
            }
            Ok(response)
        })
        .await
        .unwrap();
        ws.send(Message::Text(welcome.to_string().into()))
            .await
            .ok();
        body(ws).await;
    });
    let request = crate::handoff::fixture_http()
        .await
        .get(format!("{origin}/api/v1/ws"))
        .header(header::COOKIE, "soda_rust_session=fixture");
    (Socket::connect(request, &origin).await, server)
}

pub(crate) fn welcome() -> Value {
    json!({"event":"welcome","connection_id":ID})
}

#[tokio::test]
async fn actual_http_upgrade_negotiates_the_existing_protocol_and_validates_welcome() {
    for (protocol, first) in [
        (false, welcome()),
        (true, json!({"event":"welcome","connection_id":"invalid"})),
    ] {
        let (result, server) = pair(protocol, first, async |_| {}).await;
        assert!(result.is_err());
        server.await.unwrap();
    }
    let (result, server) = pair(true, welcome(), async |mut ws| {
        let sent: Value =
            serde_json::from_str(&ws.next().await.unwrap().unwrap().into_text().unwrap()).unwrap();
        assert_eq!(
            sent,
            json!({"id":1,"method":"work_import_finish","params":{"id":ID}})
        );
        ws.send(Message::Text(
            json!({"event":"state_changed","state":{}})
                .to_string()
                .into(),
        ))
        .await
        .unwrap();
        ws.send(Message::Ping(vec![3].into())).await.unwrap();
        assert_eq!(
            ws.next().await.unwrap().unwrap(),
            Message::Pong(vec![3].into())
        );
        ws.send(Message::Text(
            json!({"id":1,"result":{"directory":"verified"}})
                .to_string()
                .into(),
        ))
        .await
        .unwrap();
    })
    .await;
    let mut socket = result.unwrap();
    assert_eq!(
        socket
            .call(
                Method::ImportFinish,
                json!({"id":ID}),
                Instant::now() + Duration::from_secs(2)
            )
            .await
            .unwrap(),
        json!({"directory":"verified"})
    );
    server.await.unwrap();
}

#[tokio::test]
async fn terminal_close_has_no_definitive_reply_and_expired_requests_are_unsent() {
    let (result, server) = pair(true, welcome(), async |mut ws| {
        let message = ws.next().await.unwrap().unwrap();
        let request: Value = serde_json::from_str(&message.into_text().unwrap()).unwrap();
        assert_eq!(request["id"], 1);
        assert_eq!(request["method"], "work_import_install");
        ws.close(None).await.unwrap();
    })
    .await;
    let mut socket = result.unwrap();
    assert_eq!(
        socket
            .call(Method::ExportStart, json!({}), Instant::now())
            .await,
        Err(CallError::Unsent)
    );
    assert_eq!(
        socket
            .call(
                Method::ImportInstall,
                json!({}),
                Instant::now() + Duration::from_secs(2)
            )
            .await,
        Err(CallError::Transport)
    );
    server.await.unwrap();
}

#[test]
fn rpc_envelopes_enforce_id_size_and_fixed_error_shape() {
    let good = r#"{"id":1,"result":{"x":true}}"#;
    assert_eq!(
        parse_reply(good, 1, good.len(), DEFAULT_NODES).unwrap(),
        Some(json!({"x":true}))
    );
    assert_eq!(
        parse_reply(good, 1, good.len() - 1, DEFAULT_NODES),
        Err(CallError::InvalidReply)
    );
    assert_eq!(
        parse_reply(good, 2, good.len(), DEFAULT_NODES),
        Err(CallError::InvalidReply)
    );
    assert_eq!(
        parse_reply(
            r#"{"id":1,"error":{"code":"transfer_sync_unknown"}}"#,
            1,
            512,
            DEFAULT_NODES
        ),
        Err(CallError::Rejected("transfer_sync_unknown".to_owned()))
    );
    for bad in [
        r#"{"id":1,"id":1,"result":{}}"#,
        r#"{"id":1,"event":"state_changed","result":{}}"#,
        r#"{"id":1,"result":{},"error":{"code":"transfer_result_unknown"}}"#,
        r#"{"id":1,"error":{"code":"transport failure"}}"#,
    ] {
        assert_eq!(
            parse_reply(bad, 1, 512, DEFAULT_NODES),
            Err(CallError::InvalidReply),
            "{bad}"
        );
    }
}

#[tokio::test(start_paused = true)]
async fn expired_deadline_precedes_ready_transport_on_the_same_poll() {
    let sent = Cell::new(false);
    let deadline = Instant::now() + Duration::from_secs(1);
    tokio::time::advance(Duration::from_secs(1)).await;
    assert_eq!(
        before_deadline(deadline, async {
            sent.set(true);
            "ready"
        })
        .await,
        None
    );
    assert!(!sent.get(), "deadline must precede the ready operation");
    let pending = Instant::now() + Duration::from_secs(1);
    assert_eq!(
        before_deadline(pending, async {
            sent.set(true);
            "ready"
        })
        .await,
        Some("ready")
    );
    assert!(sent.get());
}

#[tokio::test(start_paused = true)]
async fn pending_transport_is_not_repolled_when_readiness_arrives_after_deadline() {
    let ready = Cell::new(false);
    let polls = Cell::new(0);
    let future = before_deadline(
        Instant::now() + Duration::from_millis(1),
        poll_fn(|_| {
            polls.set(polls.get() + 1);
            if ready.get() {
                Poll::Ready("transport")
            } else {
                Poll::Pending
            }
        }),
    );
    tokio::pin!(future);
    assert_eq!(futures_util::poll!(future.as_mut()), Poll::Pending);
    assert_eq!(polls.get(), 1);
    tokio::time::advance(Duration::from_millis(1)).await;
    ready.set(true);
    assert_eq!(futures_util::poll!(future.as_mut()), Poll::Ready(None));
    assert_eq!(polls.get(), 1);
}

#[tokio::test]
async fn buffered_begin_cannot_make_its_first_physical_write_after_the_start_deadline() {
    use tokio::sync::oneshot;
    let (wire_seen, mut seen) = oneshot::channel();
    let (socket, peer) = pair(true, welcome(), move |mut ws| async move {
        let first = ws.next().await;
        let _ = wire_seen.send(matches!(first, Some(Ok(Message::Text(_)))));
    })
    .await;
    let mut socket = socket.unwrap();
    let (will_flush, entered) = oneshot::channel();
    let (release, resume) = oneshot::channel();
    socket.flush_pause = Some((will_flush, resume));
    let now = Instant::now();
    let send_by = now + Duration::from_millis(100);
    let calling = tokio::spawn(async move {
        socket
            .call_with_start(
                Method::PreviewHttp(sodashitsu_protocol::web_preview::http::Method::Begin),
                json!({}),
                send_by,
                now + Duration::from_secs(2),
            )
            .await
    });
    entered.await.unwrap();
    assert!(matches!(
        seen.try_recv(),
        Err(oneshot::error::TryRecvError::Empty)
    ));
    sleep_until(send_by + Duration::from_millis(10)).await;
    let _ = release.send(());
    assert_eq!(calling.await.unwrap(), Err(CallError::Transport));
    assert!(!seen.await.unwrap());
    peer.await.unwrap();
}
