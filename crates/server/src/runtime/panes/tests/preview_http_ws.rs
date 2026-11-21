use super::{pane_question_ws::Socket, preview_offers_ws::Wire, transfer_ws::logout, *};
use crate::runtime::panes::PreviewTestPoint;
use base64::{Engine as _, engine::general_purpose::STANDARD};
use sodashitsu_protocol::web_preview::http::CHUNK_BYTES;
use std::time::Duration;
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::TcpListener,
    time::{sleep, timeout},
};

const WAIT: Duration = Duration::from_secs(3);

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn preview_http_ws_serves_full_writes_and_fences_a_queued_body_per_authority() {
    enum Retire {
        Candidate,
        Viewer,
        Helper,
    }
    for retire in [Retire::Candidate, Retire::Viewer, Retire::Helper] {
        let f = AgentHttpFixture::new().await;
        let upstream = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = upstream.local_addr().unwrap().port();
        let mut wire = Wire::for_port(f, port).await;
        let mut survivor = Socket::open(&wire.f, &wire.f.cookie).await;
        let mut begin = wire.lease.clone();
        begin["request_id"] = wire.request_id.clone();
        begin["method"] = json!("POST");
        begin["path"] = json!("/wire");
        begin["headers"] = json!({"Content-Length":CHUNK_BYTES.to_string()});
        let accepted = wire.helper.call("preview_http_begin", Some(begin)).await;
        let stream = &accepted["result"]["stream_id"];
        assert!(stream.is_string(), "{accepted}");
        let private = json!({"stream_id":stream});
        let unrelated = survivor
            .call("preview_http_read", Some(private.clone()))
            .await;
        assert_eq!(unrelated["error"], json!({"code":"preview_not_found"}));
        let rejected = wire.helper.call("preview_http_write", Some(json!({
            "stream_id":stream, "data":STANDARD.encode(vec![b'x';CHUNK_BYTES+1]), "end":true,
        }))).await;
        assert_eq!(rejected["error"], json!({"code":"invalid_request"}));

        let app = tokio::spawn(async move {
            let (mut socket, _) = upstream.accept().await.unwrap();
            let mut headers = Vec::new();
            while !headers.ends_with(b"\r\n\r\n") {
                assert!(headers.len() < 1024);
                headers.push(socket.read_u8().await.unwrap());
            }
            let mut bytes = vec![0; CHUNK_BYTES];
            socket.read_exact(&mut bytes).await.unwrap();
            assert!(bytes.iter().all(|byte| *byte == b'x'));
            socket
                .write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 15\r\n\r\nprivate-preview")
                .await
                .unwrap();
        });
        let written = wire
            .helper
            .call(
                "preview_http_write",
                Some(json!({
                    "stream_id":stream, "data":STANDARD.encode(vec![b'x';CHUNK_BYTES]), "end":true,
                })),
            )
            .await;
        assert_eq!(written["result"], json!({"written":true}), "{written}");
        timeout(WAIT, async {
            loop {
                let reply = wire
                    .helper
                    .call("preview_http_read", Some(private.clone()))
                    .await;
                match reply["result"]["kind"].as_str() {
                    Some("head") => break,
                    Some("wait") => sleep(Duration::from_millis(5)).await,
                    _ => panic!("expected the app head before body: {reply}"),
                }
            }
        })
        .await
        .unwrap();
        app.await.unwrap();

        let output = wire
            .f
            .server
            .shared
            .panes
            .preview_fixture(PreviewTestPoint::BeforeHttpData);
        let pending = timeout(WAIT, async {
            loop {
                let id = wire
                    .helper
                    .send_call("preview_http_read", Some(private.clone()))
                    .await;
                tokio::select! {
                    biased;
                    _ = output.ready.notified() => break id,
                    response = wire.helper.reply(id) => {
                        assert_eq!(response["result"]["kind"], "wait", "{response}");
                    }
                }
                sleep(Duration::from_millis(5)).await;
            }
        })
        .await
        .unwrap();
        let evidence = output.http_data.get().unwrap();
        assert_eq!(&evidence.stream_id.to_string(), stream.as_str().unwrap());
        assert!(
            wire.f
                .server
                .shared
                .clients
                .is_live_connection(&evidence.connection.to_string())
        );
        match retire {
            Retire::Candidate => {
                wire.register["replace"] = json!(true);
                let replaced = wire
                    .owner
                    .call("preview_register", Some(wire.register))
                    .await;
                assert!(
                    replaced["result"]["app"]["generation"].is_string(),
                    "{replaced}"
                );
            }
            Retire::Viewer => {
                let response = wire.viewer.call("preview_unwatch", Some(wire.watch)).await;
                assert_eq!(response["result"], json!({"removed":true}));
            }
            Retire::Helper => logout(&wire.f, &wire.helper_cookie).await,
        }
        output.resume.notify_one();
        wire.helper.closed_without_reply(pending).await;
        assert!(
            survivor
                .call("state_read", None)
                .await
                .get("result")
                .is_some()
        );
        survivor.close().await;
        drop(wire.viewer);
        drop(wire.owner);
        wire.f.finish().await;
    }
}
