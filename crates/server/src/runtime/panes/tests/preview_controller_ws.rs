//! Public controller requests through the actual authenticated WebSocket.
use super::*;
use serde_json::json;
use sodashitsu_protocol::web_preview::probe::Locator;
use std::net::Ipv4Addr;
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    sync::oneshot,
};

const PROBE: &str = "preview_helper_probe";
const START: &str = "preview_helper_start";
const STOP: &str = "preview_helper_stop";

pub(super) async fn physical_proof(locator: &Locator) -> Value {
    let host = locator.origin().strip_prefix("http://").unwrap();
    let port = host.rsplit_once(':').unwrap().1.parse::<u16>().unwrap();
    let mut socket = TcpStream::connect((Ipv4Addr::LOCALHOST, port))
        .await
        .unwrap();
    socket
        .write_all(format!("GET /probe HTTP/1.1\r\nHost: {host}\r\n\r\n").as_bytes())
        .await
        .unwrap();
    let mut response = String::new();
    timeout(WAIT, socket.read_to_string(&mut response))
        .await
        .unwrap()
        .unwrap();
    assert!(response.starts_with("HTTP/1.1 200 "));
    let object = response
        .split_once("parent.postMessage(")
        .unwrap()
        .1
        .split_once("},")
        .unwrap()
        .0;
    let message: Value = serde_json::from_str(&format!("{object}}}")).unwrap();
    json!({"id":message["id"],"secret":message["secret"]})
}

fn error(reply: &Value, code: &str) {
    assert_eq!(
        reply["error"],
        json!({"code":code}),
        "unexpected controller result"
    );
    assert!(reply.get("result").is_none());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn preview_controller_ws_uses_the_real_tcp_for_direct_start_or_a_single_bound_proof() {
    let f = AgentHttpFixture::new().await;
    let mut direct = Socket::open(&f, &f.cookie).await;
    let mut forwarded =
        Socket::open_with_headers(&f, &f.cookie, &[("forwarded", "for=127.0.0.1")]).await;
    let secret = f.secret();
    let (direct_id, _, _) = grant_viewer(&f, &mut direct, secret.clone()).await;
    let (proof_id, _, selection) = grant_viewer(&f, &mut forwarded, secret.clone()).await;
    let (wrong_id, _, _) = grant_viewer(&f, &mut forwarded, secret).await;
    let direct_params = json!({"viewer_id":direct_id});
    let proof_params = json!({"viewer_id":proof_id});

    assert_eq!(
        direct.call(START, Some(direct_params.clone())).await["result"],
        json!({})
    );
    error(
        &forwarded.call(START, Some(proof_params.clone())).await,
        "authentication_required",
    );
    let result = forwarded.call(PROBE, Some(proof_params.clone())).await;
    let locator = Locator::parse(result["result"].clone()).unwrap();
    assert_eq!(
        forwarded.call("preview_watch", Some(selection)).await["result"]["helper_connected"],
        false
    );
    let proof = physical_proof(&locator).await;
    let certified = json!({"viewer_id":proof_id,"proof":proof});
    error(
        &direct.call(START, Some(certified.clone())).await,
        "preview_not_found",
    );
    error(
        &forwarded
            .call(START, Some(json!({"viewer_id":wrong_id,"proof":proof})))
            .await,
        "authentication_required",
    );
    let first = forwarded.send_call(START, Some(certified.clone())).await;
    let next = forwarded.send_call(START, Some(certified)).await;
    let mut responses = [false; 2];
    let mut admissions = 0;
    while !responses.iter().all(|response| *response) {
        let packet = forwarded.value().await;
        let Some(index) = [first, next].iter().position(|id| packet["id"] == *id) else {
            continue;
        };
        assert!(!responses[index]);
        responses[index] = true;
        if packet["result"] == json!({}) {
            admissions += 1;
        } else {
            error(&packet, "authentication_required");
        }
    }
    assert_eq!(admissions, 1);
    assert_eq!(
        forwarded.call(STOP, Some(proof_params)).await["result"],
        json!({})
    );
    assert_eq!(
        direct.call(STOP, Some(direct_params)).await["result"],
        json!({})
    );
    forwarded.close().await;
    direct.close().await;
    f.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn preview_controller_ws_rejects_unauthenticated_unknown_and_oversized_commands() {
    let f = AgentHttpFixture::new().await;
    use tokio_tungstenite::tungstenite::client::IntoClientRequest;
    let mut request = format!("ws://{}/api/v1/ws", f.server.address())
        .into_client_request()
        .unwrap();
    request
        .headers_mut()
        .insert("origin", f.server.url().parse().unwrap());
    request
        .headers_mut()
        .insert("sec-websocket-protocol", "soda.v1".parse().unwrap());
    assert!(
        matches!(tokio_tungstenite::connect_async(request).await, Err(tokio_tungstenite::tungstenite::Error::Http(response)) if response.status() == 401)
    );
    let mut viewer = Socket::open(&f, &f.cookie).await;
    let (id, _, _) = grant_viewer(&f, &mut viewer, f.secret()).await;
    error(
        &viewer
            .call(PROBE, Some(json!({"viewer_id":id, "extra":true})))
            .await,
        "invalid_request",
    );
    let too_large = viewer
        .send_call(
            START,
            Some(json!({"viewer_id":id,"extra":"x".repeat(1024)})),
        )
        .await;
    viewer.closed_without_reply(too_large).await;
    f.finish().await;
}

#[derive(Clone, Copy)]
enum End {
    Stop,
    Unwatch,
    Socket,
    Logout,
}

async fn lose_readiness(end: End) {
    let f = AgentHttpFixture::new().await;
    let shared = f.server.shared.clone();
    let independent_cookie = another_cookie(&f).await;
    let mut independent = Socket::open(&f, &independent_cookie).await;
    let before = shared.clients.count();
    let mut viewer = Socket::open(&f, &f.cookie).await;
    let (viewer_id, _, selection) = grant_viewer(&f, &mut viewer, f.secret()).await;
    let (reached, ready) = oneshot::channel();
    let (release, resume) = std::sync::mpsc::channel();
    shared.preview_controller.pause_helper(
        viewer_id,
        ManagedPreviewPauses {
            listener: None,
            before_ready: Some(ManagedPreviewReadyPause {
                reached,
                release: resume,
            }),
        },
    );
    let params = json!({"viewer_id":viewer_id});
    let starting = viewer.send_call(START, Some(params.clone())).await;
    timeout(WAIT, ready).await.unwrap().unwrap();
    assert_eq!(shared.clients.count(), before + 2);

    if matches!(end, End::Socket | End::Logout) {
        if matches!(end, End::Socket) {
            viewer.send_close().await;
        } else {
            assert!(
                f.client
                    .post(format!("{}/api/v1/logout", f.server.url()))
                    .header("cookie", &f.cookie)
                    .send()
                    .await
                    .unwrap()
                    .status()
                    .is_success()
            );
        }
        viewer.closed_without_reply(starting).await;
        release.send(()).unwrap();
    } else {
        let ending = match end {
            End::Stop => viewer.send_call(STOP, Some(params)).await,
            End::Unwatch => viewer.send_call("preview_unwatch", Some(selection)).await,
            _ => unreachable!(),
        };
        let ping = viewer.send_call("ping", None).await;
        let mut cancelled = false;
        let mut ended = false;
        let mut pinged = false;
        while !ended || !cancelled || !pinged {
            let packet = viewer.value().await;
            match packet["id"].as_u64() {
                Some(id) if id == u64::from(starting) => {
                    assert!(
                        packet.get("result").is_none(),
                        "cancelled start returned ready"
                    );
                    cancelled = true;
                }
                Some(id) if id == u64::from(ending) => {
                    assert!(packet.get("result").is_some());
                    if matches!(end, End::Stop) {
                        assert!(
                            pinged,
                            "stop replied before physical retirement was released"
                        );
                    }
                    ended = true;
                }
                Some(id) if id == u64::from(ping) => {
                    assert_eq!(packet["result"], json!({"pong":true}));
                    release.send(()).unwrap();
                    pinged = true;
                }
                _ => {}
            }
        }
        viewer.close().await;
    }
    timeout(WAIT, async {
        while shared.clients.count() != before {
            sleep(Duration::from_millis(5)).await;
        }
    })
    .await
    .unwrap();
    assert_eq!(
        independent.call("ping", None).await["result"],
        json!({"pong":true})
    );
    independent.close().await;
    f.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn preview_controller_ws_reads_stop_while_the_start_is_pending() {
    lose_readiness(End::Stop).await;
}
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn preview_controller_ws_suppresses_readiness_after_unwatch() {
    lose_readiness(End::Unwatch).await;
}
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn preview_controller_ws_suppresses_readiness_after_owner_close() {
    lose_readiness(End::Socket).await;
}
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn preview_controller_ws_suppresses_readiness_after_logout() {
    lose_readiness(End::Logout).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn preview_controller_ws_reads_stop_while_the_first_physical_byte_is_blocked() {
    end_while_physical_write_is_blocked(End::Stop).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn preview_controller_ws_reads_unwatch_while_the_first_physical_byte_is_blocked() {
    end_while_physical_write_is_blocked(End::Unwatch).await;
}

async fn end_while_physical_write_is_blocked(end: End) {
    let f = AgentHttpFixture::new().await;
    let shared = &f.server.shared;
    let mut viewer = Socket::open(&f, &f.cookie).await;
    let mut independent = Socket::open(&f, &f.cookie).await;
    let (viewer_id, _, selection) = grant_viewer(&f, &mut viewer, f.secret()).await;
    let params = json!({"viewer_id":viewer_id});
    let (write, release) = shared.preview_controller.pause_write(2);
    let start = viewer.send_call(START, Some(params.clone())).await;
    assert_eq!(start, 2);
    // This witness is fired at the accepted TCP transport's first poll_write,
    // after withstanding controller readiness, encoding and WebSocket framing.
    timeout(WAIT, write).await.unwrap().unwrap();
    match end {
        End::Stop => viewer.send_call(STOP, Some(params)).await,
        End::Unwatch => viewer.send_call("preview_unwatch", Some(selection)).await,
        _ => unreachable!(),
    };
    // No part of that frame can be retracted from the socket library after
    // queuing, so retire it and drop the connection before its write timeout.
    timeout(
        Duration::from_millis(900),
        viewer.closed_without_reply(start),
    )
    .await
    .expect("same-WS revocation was not processed while physical output was blocked");
    let _ = release.send(());
    assert_eq!(
        independent.call("ping", None).await["result"],
        json!({"pong":true})
    );
    independent.close().await;
    f.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn preview_controller_ws_rejects_duplicate_host_and_origin_on_real_tcp() {
    let f = AgentHttpFixture::new().await;
    let address = f.server.address();
    let origin = f.server.url();
    let host = format!("Host: {address}\r\n");
    let origin = format!("Origin: {origin}\r\n");
    for (headers, success) in [
        (format!("{host}{origin}"), true),
        (format!("{host}{host}{origin}"), false),
        (format!("{host}{origin}{origin}"), false),
    ] {
        let mut socket = TcpStream::connect(address).await.unwrap();
        socket.write_all(format!(
            "GET /api/v1/ws HTTP/1.1\r\n{headers}Cookie: {}\r\nConnection: Upgrade\r\nUpgrade: websocket\r\nSec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\nSec-WebSocket-Version: 13\r\nSec-WebSocket-Protocol: soda.v1\r\n\r\n", f.cookie
        ).as_bytes()).await.unwrap();
        let response = timeout(WAIT, async {
            let mut line = Vec::new();
            while !line.ends_with(b"\r\n") {
                assert!(line.len() <= 256);
                line.push(socket.read_u8().await.unwrap());
            }
            line
        })
        .await
        .unwrap();
        assert_eq!(
            response.starts_with(b"HTTP/1.1 101 "),
            success,
            "unexpected HTTP upgrade status {:?}",
            String::from_utf8_lossy(&response)
        );
    }
    f.finish().await;
}
