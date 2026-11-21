use super::{
    pane_question_ws::{Socket, another_cookie},
    preview_offers_ws::Wire,
    *,
};
use crate::runtime::{
    panes::{PreviewHttpJob, PreviewSocketJob},
    preview_socket::ResultReply,
};
use base64::{Engine as _, engine::general_purpose::STANDARD};
use futures_util::{SinkExt, StreamExt};
use sodashitsu_protocol::web_preview::{Failure as PreviewFailure, app_socket as protocol, http};
use std::{
    sync::Arc,
    time::{Duration, Instant},
};
use tokio::{
    net::TcpListener,
    time::{sleep, timeout},
};
use tokio_tungstenite::{
    accept_hdr_async,
    tungstenite::{
        Message,
        handshake::server::{Request, Response},
    },
};

const WAIT: Duration = Duration::from_secs(3);

async fn control(wire: &Wire, method: protocol::Method, params: Value) -> ResultReply {
    socket_call(&wire.f, &wire.helper, &wire.helper_cookie, method, params).await
}

fn connection(
    f: &AgentHttpFixture,
    socket: &Socket,
    cookie: &str,
) -> crate::runtime::lifecycle::ConnectionGrant {
    let shared = &f.server.shared;
    let secret = shared.auth.cookies().parse(Some(cookie)).unwrap();
    shared
        .clients
        .connection(&shared.auth, secret, socket.id.parse().unwrap())
        .unwrap()
}

async fn socket_call(
    f: &AgentHttpFixture,
    socket: &Socket,
    cookie: &str,
    method: protocol::Method,
    params: Value,
) -> ResultReply {
    let connection = connection(f, socket, cookie);
    f.server
        .shared
        .panes
        .preview_socket(PreviewSocketJob {
            request: protocol::Request::parse(method, params).unwrap(),
            admission: Arc::default(),
            connection,
            attachment: None,
            deadline: Instant::now() + WAIT,
        })
        .await
}

pub(super) fn begin(wire: &Wire) -> Value {
    let mut request = wire.lease.clone();
    request["request_id"] = wire.request_id.clone();
    request["path"] = json!("/hmr?fixture=1");
    request["protocols"] = json!(["first", "selected"]);
    request["headers"] = json!({
        "host":"other.invalid",
        "x-forwarded-host":"untrusted.invalid",
        "connection":"X-Discard",
        "x-discard":"untrusted",
        "sec-websocket-extensions":"untrusted",
        "x-preview-test":"fixture"
    });
    request
}

async fn relay_read(wire: &Wire, stream_id: Uuid) -> Value {
    timeout(WAIT, async {
        loop {
            let (reply, proof) =
                control(wire, protocol::Method::Read, json!({"stream_id":stream_id}))
                    .await
                    .unwrap()
                    .unwrap();
            proof.unwrap().publish(|| ()).unwrap();
            if !matches!(reply, protocol::Reply::Wait) {
                return reply.value();
            }
            sleep(Duration::from_millis(5)).await;
        }
    })
    .await
    .unwrap()
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn preview_app_socket_negotiates_and_preserves_full_text_and_binary_messages() {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let mut wire = Wire::for_port(AgentHttpFixture::new().await, port).await;
    let app = tokio::spawn(async move {
        let (socket, _) = listener.accept().await.unwrap();
        let mut peer = accept_hdr_async(socket, |request: &Request, mut response: Response| {
            assert_eq!(request.uri().to_string(), "/hmr?fixture=1");
            let headers = request.headers();
            assert_eq!(headers["host"], format!("127.0.0.1:{port}"));
            assert_eq!(headers["x-preview-test"], "fixture");
            assert_eq!(headers["sec-websocket-protocol"], "first, selected");
            for header in ["x-forwarded-host", "x-discard", "sec-websocket-extensions"] {
                assert!(!headers.contains_key(header));
            }
            response
                .headers_mut()
                .insert("sec-websocket-protocol", "selected".parse().unwrap());
            Ok(response)
        })
        .await
        .unwrap();
        for fixture in [
            Message::Text("preview 日本語".into()),
            Message::Binary(vec![0, 255, 1].into()),
            Message::Binary(vec![42; protocol::MESSAGE_BYTES].into()),
            Message::Text("kept after acceptance".into()),
        ] {
            let received = peer.next().await.unwrap().unwrap();
            assert_eq!(received, fixture);
            peer.send(received).await.unwrap();
        }
        assert!(peer.next().await.is_none_or(|frame| frame.is_err()));
    });

    let (reply, proof) = control(&wire, protocol::Method::Begin, begin(&wire))
        .await
        .unwrap()
        .unwrap();
    let protocol::Reply::Begun {
        stream_id,
        protocol,
    } = reply
    else {
        panic!("expected an actual upgraded stream");
    };
    assert_eq!(protocol, "selected");
    proof.unwrap().publish(|| ()).unwrap();
    let lifetime = wire
        .f
        .server
        .shared
        .panes
        .preview_socket
        .lifetime_for_test(stream_id);
    let boundary = lifetime.idle_boundary();
    let unrelated = Socket::open(&wire.f, &wire.f.cookie).await;
    assert!(matches!(
        socket_call(
            &wire.f,
            &unrelated,
            &wire.f.cookie,
            protocol::Method::Read,
            json!({"stream_id":stream_id})
        )
        .await,
        Ok(Err(PreviewFailure::NotFound))
    ));
    assert_eq!(
        lifetime.idle_deadline(),
        boundary,
        "rejected operation renewed the stream"
    );
    unrelated.close().await;
    let (wait, proof) = control(
        &wire,
        protocol::Method::Read,
        json!({"stream_id":stream_id}),
    )
    .await
    .unwrap()
    .unwrap();
    assert!(matches!(wait, protocol::Reply::Wait));
    proof.unwrap().publish(|| ()).unwrap();
    assert!(
        lifetime.idle_deadline() > boundary + Duration::from_secs(20),
        "valid app read did not renew the idle deadline"
    );

    for (index, (bytes, binary)) in [
        ("preview 日本語".as_bytes().to_vec(), false),
        (vec![0, 255, 1], true),
        (vec![42; protocol::MESSAGE_BYTES], true),
        (b"kept after acceptance".to_vec(), false),
    ]
    .into_iter()
    .enumerate()
    {
        if index == 3 {
            let accepted = wire
                .viewer
                .call("preview_view_accept", Some(wire.view.clone()))
                .await;
            assert_eq!(accepted["result"]["status"], "view_opened");
            wire.owner.send_close().await;
        }
        let data = STANDARD.encode(bytes);
        let before_write = lifetime.idle_boundary();
        let (reply, proof) = control(
            &wire,
            protocol::Method::Write,
            json!({
                "stream_id":stream_id, "binary":binary, "data":data
            }),
        )
        .await
        .unwrap()
        .unwrap();
        assert_eq!(reply.value(), json!({"written":true}));
        proof.unwrap().publish(|| ()).unwrap();
        assert!(
            lifetime.idle_deadline() > before_write + Duration::from_secs(20),
            "successful app write did not renew the idle deadline"
        );
        assert_eq!(
            relay_read(&wire, stream_id).await,
            json!({"kind":"data","data":data,"binary":binary})
        );
    }
    let (reply, _) = control(
        &wire,
        protocol::Method::Cancel,
        json!({"stream_id":stream_id}),
    )
    .await
    .unwrap()
    .unwrap();
    assert_eq!(reply.value(), json!({"removed":true}));
    timeout(WAIT, app).await.unwrap().unwrap();
    wire.helper.close().await;
    wire.viewer.close().await;
    drop(wire.owner);
    wire.f.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn preview_app_socket_drops_invalid_upstream_negotiation_without_publishing_an_id() {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let wire = Wire::for_port(AgentHttpFixture::new().await, port).await;
    let fixture = tokio::spawn(async move {
        for (field, value) in [
            ("sec-websocket-protocol", "outside"),
            ("sec-websocket-extensions", "permessage-deflate"),
        ] {
            let (socket, _) = listener.accept().await.unwrap();
            let mut peer = accept_hdr_async(socket, |_: &Request, mut response: Response| {
                response
                    .headers_mut()
                    .insert("sec-websocket-protocol", "selected".parse().unwrap());
                response.headers_mut().insert(field, value.parse().unwrap());
                Ok(response)
            })
            .await
            .unwrap();
            assert!(peer.next().await.is_none_or(|frame| frame.is_err()));
        }
    });
    for _ in 0..2 {
        assert!(matches!(
            control(&wire, protocol::Method::Begin, begin(&wire)).await,
            Ok(Err(PreviewFailure::Unavailable))
        ));
    }
    timeout(WAIT, fixture).await.unwrap().unwrap();
    wire.helper.close().await;
    wire.viewer.close().await;
    wire.owner.close().await;
    wire.f.finish().await;
}

struct Owner {
    helper: Socket,
    viewer: Socket,
    cookie: String,
    begin: Value,
}

async fn add_owner(wire: &mut Wire, app: &Value) -> Owner {
    let f = &wire.f;
    let watch = json!({"workspace_id":f.workspace,"pane_id":f.pane,"run_id":f.run,"view_id":Uuid::new_v4()});
    let cookie = another_cookie(f).await;
    let mut viewer = Socket::open(f, &f.cookie).await;
    let mut helper = Socket::open(f, &cookie).await;
    let watched = viewer.call("preview_watch", Some(watch.clone())).await;
    let viewer_id = &watched["result"]["viewer_id"];
    let attached = helper
        .call(
            "preview_helper_attach",
            Some(json!({"viewer_id":viewer_id})),
        )
        .await;
    let helper_id = &attached["result"]["helper_id"];
    let lease = json!({"viewer_id":viewer_id,"helper_id":helper_id});
    let mut target = watch;
    target.as_object_mut().unwrap().remove("view_id");
    target["id"] = app["id"].clone();
    target["expected_generation"] = app["generation"].clone();
    target["viewer_id"] = viewer_id.clone();
    let prepared = wire.owner.call("preview_prepare", Some(target)).await;
    let request_id = &prepared["result"]["request_id"];
    assert!(request_id.is_string(), "{prepared}");
    assert_eq!(
        helper
            .call("preview_helper_work", Some(lease.clone()))
            .await["result"],
        json!({"job":{"request_id":request_id,"app":app}})
    );
    let origin = "http://p0123456789abcdef0123456789abcdef.localhost:54000";
    let mut endpoint = lease.clone();
    endpoint["request_id"] = request_id.clone();
    endpoint["origin"] = json!(origin);
    endpoint["url"] = json!(format!(
        "{origin}/.soda-preview/bootstrap#{}",
        "x".repeat(43)
    ));
    endpoint["expires_at_ms"] = json!(agents::now().unwrap() + 45_000);
    assert_eq!(
        helper.call("preview_helper_ready", Some(endpoint)).await["result"],
        json!({"ready":true})
    );
    let mut begin = lease;
    begin["request_id"] = request_id.clone();
    begin["path"] = json!("/hold");
    begin["headers"] = json!({});
    begin["protocols"] = json!([]);
    Owner {
        helper,
        viewer,
        cookie,
        begin,
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn preview_app_socket_and_http_share_the_actual_owner_and_global_slots() {
    let listener = Arc::new(TcpListener::bind("127.0.0.1:0").await.unwrap());
    let port = listener.local_addr().unwrap().port();
    let mut wire = Wire::for_port(AgentHttpFixture::new().await, port).await;
    let f = &wire.f;
    let list = wire
        .owner
        .call(
            "preview_list",
            Some(json!({
                "workspace_id":f.workspace,"pane_id":f.pane,"run_id":f.run
            })),
        )
        .await;
    let app = &list["result"]["apps"][0];
    let second = add_owner(&mut wire, app).await;
    let third = add_owner(&mut wire, app).await;
    let mut first = begin(&wire);
    first["protocols"] = json!([]);
    let owners = [
        (&wire.helper, wire.helper_cookie.as_str(), &first, 24),
        (&second.helper, second.cookie.as_str(), &second.begin, 24),
        (&third.helper, third.cookie.as_str(), &third.begin, 16),
    ];
    let mut app_sockets = Vec::new();
    let mut http_sockets = Vec::new();
    for (index, (helper, cookie, request, limit)) in owners.into_iter().enumerate() {
        let waiting = listener.clone();
        let app = tokio::spawn(async move {
            let (socket, _) = waiting.accept().await.unwrap();
            accept_hdr_async(socket, |_: &Request, response: Response| Ok(response))
                .await
                .unwrap()
        });
        let (opened, proof) = socket_call(
            &wire.f,
            helper,
            cookie,
            protocol::Method::Begin,
            request.clone(),
        )
        .await
        .unwrap()
        .unwrap();
        let protocol::Reply::Begun {
            stream_id,
            protocol,
        } = opened
        else {
            panic!("expected an app socket");
        };
        assert!(protocol.is_empty());
        proof.unwrap().publish(|| ()).unwrap();
        app_sockets.push((stream_id, timeout(WAIT, app).await.unwrap().unwrap()));
        for _ in 1..limit {
            let params = json!({
                "viewer_id":request["viewer_id"], "helper_id":request["helper_id"],
                "request_id":request["request_id"], "method":"GET", "path":"/hold", "headers":{}
            });
            let http = wire
                .f
                .server
                .shared
                .panes
                .preview_http(PreviewHttpJob {
                    request: http::Request::parse(http::Method::Begin, params).unwrap(),
                    admission: Arc::default(),
                    connection: connection(&wire.f, helper, cookie),
                    attachment: None,
                    deadline: Instant::now() + WAIT,
                })
                .await
                .unwrap()
                .unwrap();
            assert!(matches!(http.0, http::Reply::Begun(_)));
            http_sockets.push(timeout(WAIT, listener.accept()).await.unwrap().unwrap().0);
        }
        if index == 0 || index == 2 {
            assert!(matches!(
                socket_call(
                    &wire.f,
                    helper,
                    cookie,
                    protocol::Method::Begin,
                    request.clone()
                )
                .await,
                Ok(Err(PreviewFailure::Capacity))
            ));
            assert!(
                timeout(Duration::from_millis(25), listener.accept())
                    .await
                    .is_err()
            );
        }
    }
    assert_eq!(app_sockets.len() + http_sockets.len(), 64);
    let (stream_id, mut peer) = app_sockets.swap_remove(0);
    let gate = Arc::new(crate::runtime::lifecycle::RunSendGate::default());
    let (attempt, entered) = crate::runtime::preview_stream::io::Operation::hold_write_for_test(
        gate.clone(),
        Instant::now() + Duration::from_secs(5),
    );
    let held = protocol::Request::parse(
        protocol::Method::Write,
        json!({
            "stream_id":stream_id,"data":STANDARD.encode(b"must stay unwritten"),"binary":true
        }),
    )
    .unwrap();
    let caller = connection(&wire.f, &wire.helper, &wire.helper_cookie);
    let (written, ()) = tokio::join!(
        wire.f
            .server
            .shared
            .panes
            .preview_socket
            .existing(held, &caller, None, attempt),
        async {
            timeout(WAIT, entered.notified()).await.unwrap();
            gate.close();
        }
    );
    assert!(matches!(written, Ok(Err(PreviewFailure::Unavailable))));
    assert!(
        timeout(WAIT, peer.next())
            .await
            .unwrap()
            .is_none_or(|frame| frame.is_err())
    );
    timeout(WAIT, async {
        while wire
            .f
            .server
            .shared
            .panes
            .preview_socket
            .slot_for_test(stream_id)
        {
            tokio::task::yield_now().await;
        }
    })
    .await
    .expect("interrupted physical write retained its shared slot");

    let waiting = listener.clone();
    let incoming = tokio::spawn(async move {
        let (socket, _) = waiting.accept().await.unwrap();
        accept_hdr_async(socket, |_: &Request, response: Response| Ok(response))
            .await
            .unwrap()
    });
    let replacement = socket_call(
        &wire.f,
        &third.helper,
        &third.cookie,
        protocol::Method::Begin,
        third.begin.clone(),
    )
    .await
    .unwrap()
    .unwrap();
    let protocol::Reply::Begun {
        stream_id: replacement,
        ..
    } = replacement.0
    else {
        panic!("expected a reused physical slot");
    };
    assert_ne!(replacement, stream_id);
    drop(timeout(WAIT, incoming).await.unwrap().unwrap());
    for owner in [second, third] {
        owner.helper.close().await;
        owner.viewer.close().await;
    }
    wire.helper.close().await;
    wire.viewer.close().await;
    wire.owner.close().await;
    drop(app_sockets);
    drop(http_sockets);
    wire.f.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn preview_app_socket_orderly_close_keeps_buffered_data_during_an_unfinished_write() {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let wire = Wire::for_port(
        AgentHttpFixture::new().await,
        listener.local_addr().unwrap().port(),
    )
    .await;
    let (release, requested) = tokio::sync::oneshot::channel();
    let app = tokio::spawn(async move {
        let (socket, _) = listener.accept().await.unwrap();
        let mut peer = accept_hdr_async(socket, |_: &Request, mut response: Response| {
            response
                .headers_mut()
                .insert("sec-websocket-protocol", "selected".parse().unwrap());
            Ok(response)
        })
        .await
        .unwrap();
        requested.await.unwrap();
        peer.send(Message::Text("app final data".into()))
            .await
            .unwrap();
        peer.close(None).await.unwrap();
        assert!(peer.next().await.is_none_or(|frame| frame.is_err()));
    });
    let opened = control(&wire, protocol::Method::Begin, begin(&wire))
        .await
        .unwrap()
        .unwrap();
    let protocol::Reply::Begun { stream_id, .. } = opened.0 else {
        panic!("expected an app socket");
    };
    let gate = Arc::new(crate::runtime::lifecycle::RunSendGate::default());
    let (attempt, entered) = crate::runtime::preview_stream::io::Operation::hold_write_for_test(
        gate.clone(),
        Instant::now() + Duration::from_secs(5),
    );
    let outgoing = protocol::Request::parse(
        protocol::Method::Write,
        json!({
            "stream_id":stream_id,"data":"AQ==","binary":true
        }),
    )
    .unwrap();
    let caller = connection(&wire.f, &wire.helper, &wire.helper_cookie);
    let (written, ()) = tokio::join!(
        wire.f
            .server
            .shared
            .panes
            .preview_socket
            .existing(outgoing, &caller, None, attempt),
        async {
            timeout(WAIT, entered.notified()).await.unwrap();
            release.send(()).unwrap();
        }
    );
    assert!(matches!(written, Ok(Err(PreviewFailure::Unavailable))));
    gate.close();
    timeout(WAIT, app).await.unwrap().unwrap();
    assert!(
        wire.f
            .server
            .shared
            .panes
            .preview_socket
            .slot_for_test(stream_id),
        "orderly app close lost its buffered data"
    );
    assert_eq!(
        relay_read(&wire, stream_id).await,
        json!({
            "kind":"data","data":STANDARD.encode(b"app final data"),"binary":false
        })
    );
    assert_eq!(relay_read(&wire, stream_id).await, json!({"kind":"end"}));

    wire.helper.close().await;
    wire.viewer.close().await;
    wire.owner.close().await;
    wire.f.finish().await;
}
