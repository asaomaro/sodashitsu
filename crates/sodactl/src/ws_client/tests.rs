use super::*;
use futures_util::{SinkExt, StreamExt};
use serde_json::{Value, json};
use std::future::Future;
use tokio::{
    net::{TcpListener, TcpStream},
    time::sleep_until,
};
use tokio_tungstenite::{
    WebSocketStream, accept_hdr_async,
    tungstenite::{
        Message,
        handshake::server::{Request, Response},
    },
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

#[tokio::test]
async fn an_ambiguous_buffered_request_cannot_be_flushed_by_a_later_call() {
    use tokio::sync::oneshot;

    let mut flushed = Vec::new();
    for cancelled in [false, true] {
        let (wire_seen, mut seen) = oneshot::channel();
        let (socket, peer) = pair(true, welcome(), move |mut ws| async move {
            let first = ws.next().await;
            let _ = wire_seen.send(matches!(first, Some(Ok(Message::Text(_)))));
        })
        .await;
        let mut socket = socket.unwrap();
        let (entered, release) = socket.pause_before_flush();
        let now = Instant::now();
        let send_by = now + Duration::from_millis(100);
        let mut calling = Box::pin(socket.call_with_start(
            Method::Preview(sodashitsu_management_client::PreviewMethod::Http(
                sodashitsu_protocol::web_preview::http::Method::Begin,
            )),
            json!({}),
            send_by,
            now + Duration::from_secs(2),
        ));
        tokio::select! {
            result = &mut calling => panic!("the request never reached the flush barrier: {result:?}"),
            result = entered => result.unwrap(),
        }
        assert!(matches!(
            seen.try_recv(),
            Err(oneshot::error::TryRecvError::Empty)
        ));
        if cancelled {
            drop(calling);
            let _ = release.send(());
        } else {
            sleep_until(send_by + Duration::from_millis(10)).await;
            let _ = release.send(());
            assert_eq!(calling.await, Err(CallError::Transport));
        }

        let deadline = Instant::now() + Duration::from_secs(2);
        assert_eq!(
            socket
                .call(Method::ImportFinish, json!({"id":ID}), deadline)
                .await,
            Err(CallError::Transport),
        );
        drop(socket);
        flushed.push(seen.await.unwrap());
        peer.await.unwrap();
    }
    assert_eq!(
        flushed,
        [false, false],
        "a later call flushed the old request"
    );
}
