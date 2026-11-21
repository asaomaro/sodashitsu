use super::{
    pane_question_ws::Socket, preview_app_socket::begin, preview_offers_ws::Wire,
    transfer_ws::logout, *,
};
use crate::runtime::panes::PreviewTestPoint;
use base64::{Engine as _, engine::general_purpose::STANDARD};
use futures_util::{SinkExt, StreamExt};
use sodashitsu_protocol::web_preview::{app_socket, http};
use std::{sync::Arc, time::Duration};
use tokio::{
    net::{TcpListener, TcpStream},
    sync::oneshot,
    time::{sleep, timeout},
};
use tokio_tungstenite::{
    WebSocketStream, accept_hdr_async,
    tungstenite::{
        Message,
        handshake::server::{Request, Response},
    },
};

const WAIT: Duration = Duration::from_secs(3);

async fn peer(listener: &TcpListener) -> WebSocketStream<TcpStream> {
    let (stream, _) = listener.accept().await.unwrap();
    accept_hdr_async(stream, |_: &Request, mut response: Response| {
        response
            .headers_mut()
            .insert("sec-websocket-protocol", "selected".parse().unwrap());
        Ok(response)
    })
    .await
    .unwrap()
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn preview_app_socket_ws_fences_full_control_messages_and_pending_private_data() {
    enum Retire {
        Candidate,
        Viewer,
        Helper,
        View,
    }
    for retire in [
        Retire::Candidate,
        Retire::Viewer,
        Retire::Helper,
        Retire::View,
    ] {
        let listener = Arc::new(TcpListener::bind("127.0.0.1:0").await.unwrap());
        let mut wire = Wire::for_port(
            AgentHttpFixture::new().await,
            listener.local_addr().unwrap().port(),
        )
        .await;
        let mut survivor = Socket::open(&wire.f, &wire.f.cookie).await;
        let (release, started) = oneshot::channel();
        let original_app = listener.clone();
        let app = tokio::spawn(async move {
            let mut ws = peer(&original_app).await;
            let message = ws.next().await.unwrap().unwrap();
            assert_eq!(
                message,
                Message::Binary(vec![42; app_socket::MESSAGE_BYTES].into())
            );
            ws.send(message).await.unwrap();
            started.await.unwrap();
            ws.send(Message::Text("candidate-private".into()))
                .await
                .unwrap();
            assert!(ws.next().await.is_none_or(|frame| frame.is_err()));
        });
        let params = begin(&wire);
        let opened = wire.helper.call("preview_ws_begin", Some(params)).await;
        assert_eq!(opened["result"]["protocol"], "selected", "{opened}");
        let stream_id = opened["result"]["stream_id"].as_str().unwrap();
        let stream = json!({"stream_id":stream_id});
        let foreign = survivor.call("preview_ws_read", Some(stream.clone())).await;
        assert_eq!(foreign["error"], json!({"code":"preview_not_found"}));
        let invalid = wire.helper.call("preview_ws_write", Some(json!({
            "stream_id":stream_id,"data":STANDARD.encode(vec![42;app_socket::MESSAGE_BYTES+1]),"binary":true
        }))).await;
        assert_eq!(invalid["error"], json!({"code":"invalid_request"}));

        let data = STANDARD.encode(vec![42; app_socket::MESSAGE_BYTES]);
        let written = wire
            .helper
            .call(
                "preview_ws_write",
                Some(json!({
                    "stream_id":stream_id,"data":data,"binary":true
                })),
            )
            .await;
        assert_eq!(written["result"], json!({"written":true}), "{written}");
        timeout(WAIT, async {
            loop {
                let reply = wire
                    .helper
                    .call("preview_ws_read", Some(stream.clone()))
                    .await;
                if reply["result"]["kind"] == "data" {
                    assert_eq!(
                        reply["result"],
                        json!({"kind":"data","data":data,"binary":true})
                    );
                    break;
                }
                assert_eq!(reply["result"]["kind"], "wait", "{reply}");
                sleep(Duration::from_millis(10)).await;
            }
        })
        .await
        .unwrap();

        let retained = if matches!(retire, Retire::View) {
            let other = wire.another_offer().await;
            for view in [wire.view.clone(), other.clone()] {
                assert_eq!(
                    wire.viewer.call("preview_view_accept", Some(view)).await["result"]["status"],
                    "view_opened"
                );
            }
            let mut params = begin(&wire);
            params["request_id"] = other["request_id"].clone();
            let (opened, other_peer) = tokio::join!(
                wire.helper.call("preview_ws_begin", Some(params)),
                peer(&listener),
            );
            let other_stream = opened["result"]["stream_id"].clone();
            assert!(other_stream.is_string(), "{opened}");
            Some((other, json!({"stream_id":other_stream}), other_peer))
        } else {
            None
        };
        let output = wire
            .f
            .server
            .shared
            .panes
            .preview_fixture(PreviewTestPoint::BeforeAppSocketData);
        release.send(()).unwrap();
        let request = timeout(WAIT, async {
            loop {
                let request = wire
                    .helper
                    .send_call("preview_ws_read", Some(stream.clone()))
                    .await;
                tokio::select! {
                    biased;
                    _ = output.ready.notified() => break request,
                    response = wire.helper.reply(request) => {
                        assert_eq!(response["result"]["kind"], "wait", "{response}");
                    }
                }
                sleep(Duration::from_millis(10)).await;
            }
        })
        .await
        .unwrap();
        let evidence = output.stream_data.get().unwrap();
        assert_eq!(evidence.stream_id.to_string(), stream_id);
        assert_eq!(evidence.connection.to_string(), wire.helper.id);
        match retire {
            Retire::Candidate => {
                wire.register["replace"] = json!(true);
                let response = wire
                    .owner
                    .call("preview_register", Some(wire.register))
                    .await;
                assert!(response["result"]["app"]["generation"].is_string());
            }
            Retire::Viewer => {
                let response = wire.viewer.call("preview_unwatch", Some(wire.watch)).await;
                assert_eq!(response["result"], json!({"removed":true}));
            }
            Retire::Helper => logout(&wire.f, &wire.helper_cookie).await,
            Retire::View => {
                assert_eq!(
                    wire.viewer
                        .call("preview_view_close", Some(wire.view.clone()))
                        .await["result"],
                    json!({"removed":true})
                );
            }
        }
        output.resume.notify_one();
        if let Some((view, other_stream, mut other_peer)) = retained {
            let reply = wire.helper.reply(request).await;
            assert_eq!(reply["error"], json!({"code":"preview_changed"}));
            assert!(reply.get("result").is_none());
            assert_eq!(
                wire.helper
                    .call("preview_helper_active", Some(wire.lease.clone()))
                    .await["result"],
                json!({"active":[view["request_id"]]})
            );
            other_peer
                .send(Message::Text("surviving application".into()))
                .await
                .unwrap();
            timeout(WAIT, async {
                loop {
                    let reply = wire
                        .helper
                        .call("preview_ws_read", Some(other_stream.clone()))
                        .await;
                    if reply["result"]["kind"] == "data" {
                        assert_eq!(
                            reply["result"]["data"],
                            STANDARD.encode(b"surviving application")
                        );
                        break;
                    }
                    assert_eq!(reply["result"]["kind"], "wait", "{reply}");
                    sleep(Duration::from_millis(50)).await;
                }
            })
            .await
            .unwrap();
            wire.helper.close().await;
        } else {
            wire.helper.closed_without_reply(request).await;
        }
        timeout(WAIT, app).await.unwrap().unwrap();
        assert!(
            survivor
                .call("state_read", None)
                .await
                .get("result")
                .is_some()
        );
        survivor.close().await;
        drop(wire.owner);
        drop(wire.viewer);
        wire.f.finish().await;
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn preview_app_socket_ws_and_http_use_one_per_connection_data_rate() {
    let listener = Arc::new(TcpListener::bind("127.0.0.1:0").await.unwrap());
    let mut wire = Wire::for_port(
        AgentHttpFixture::new().await,
        listener.local_addr().unwrap().port(),
    )
    .await;
    let address = listener.clone();
    let app = tokio::spawn(async move { peer(&address).await });
    let params = begin(&wire);
    let opened = wire.helper.call("preview_ws_begin", Some(params)).await;
    let ws_id = opened["result"]["stream_id"].as_str().unwrap();
    let ws_peer = timeout(WAIT, app).await.unwrap().unwrap();
    let params = json!({
        "viewer_id":wire.lease["viewer_id"],"helper_id":wire.lease["helper_id"],
        "request_id":wire.request_id,"method":"POST","path":"/hold","headers":{"content-length":"1"}
    });
    let opened = wire.helper.call("preview_http_begin", Some(params)).await;
    let http_id = opened["result"]["stream_id"].as_str().unwrap();
    let (http_peer, _) = timeout(WAIT, listener.accept()).await.unwrap().unwrap();

    sleep(Duration::from_secs(1)).await;
    for (method, params) in [
        (
            "preview_ws_write",
            json!({"stream_id":ws_id,"data":"AQ==","binary":true}),
        ),
        (
            "preview_http_write",
            json!({"stream_id":http_id,"data":"AQ==","end":true}),
        ),
    ] {
        let written = wire.helper.call(method, Some(params)).await;
        assert_eq!(written["result"], json!({"written":true}), "{written}");
    }
    let reads = http::PARTS_PER_SECOND - 2;
    for index in 0..=reads {
        let (method, stream) = if index % 2 == 0 {
            ("preview_ws_read", ws_id)
        } else {
            ("preview_http_read", http_id)
        };
        let result = wire
            .helper
            .call(method, Some(json!({"stream_id":stream})))
            .await;
        if index == reads {
            assert_eq!(result["error"], json!({"code":"capacity"}), "{result}");
        } else {
            assert_eq!(result["result"], json!({"kind":"wait"}), "{result}");
        }
    }
    assert!(
        wire.helper
            .call("state_read", None)
            .await
            .get("result")
            .is_some()
    );
    sleep(Duration::from_secs(1)).await;
    for (method, stream) in [("preview_ws_read", ws_id), ("preview_http_read", http_id)] {
        let resumed = wire
            .helper
            .call(method, Some(json!({"stream_id":stream})))
            .await;
        assert_eq!(resumed["result"], json!({"kind":"wait"}), "{resumed}");
    }

    wire.helper.close().await;
    wire.viewer.close().await;
    wire.owner.close().await;
    drop(ws_peer);
    drop(http_peer);
    wire.f.finish().await;
}
