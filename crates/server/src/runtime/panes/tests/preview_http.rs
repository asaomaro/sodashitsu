use super::{
    pane_question_ws::{Socket, another_cookie},
    preview_offers::offer,
    preview_preparations::run,
    transfer_ws::logout,
    *,
};
use crate::runtime::{panes::PreviewHttpJob, preview_http::ResultReply};
use sodashitsu_protocol::web_preview::{
    Failure as PreviewFailure, Selection, Target, helper, http,
    offers::{Endpoint, Reply as OfferReply, Request as OfferRequest, ViewRequest},
    preparations::{Prepare, Reply as PreparationReply, Request as PreparationRequest},
};
use std::{
    sync::Arc,
    time::{Duration, Instant},
};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::{TcpListener, TcpStream},
    sync::oneshot,
    time::{sleep, timeout},
};

const WAIT: Duration = Duration::from_secs(3);
const ORIGIN: &str = "http://p0123456789abcdef0123456789abcdef.localhost:54000";

async fn control(
    f: &AgentHttpFixture,
    socket: &Socket,
    cookie: &str,
    method: http::Method,
    params: Value,
) -> ResultReply {
    let shared = &f.server.shared;
    let secret = shared.auth.cookies().parse(Some(cookie)).unwrap();
    let grant = shared
        .clients
        .connection(&shared.auth, secret, socket.id.parse().unwrap())
        .unwrap();
    shared
        .panes
        .preview_http(PreviewHttpJob {
            request: http::Request::parse(method, params).unwrap(),
            admission: Arc::default(),
            connection: grant,
            attachment: None,
            deadline: Instant::now() + WAIT,
        })
        .await
}

async fn read_ready(
    f: &AgentHttpFixture,
    socket: &Socket,
    cookie: &str,
    stream: Uuid,
) -> http::Reply {
    timeout(WAIT, async {
        loop {
            let reply = control(
                f,
                socket,
                cookie,
                http::Method::Read,
                json!({"stream_id":stream}),
            )
            .await;
            let Ok(Ok((reply, proof))) = reply else {
                panic!("expected current bound HTTP read");
            };
            proof.unwrap().publish(|| ()).unwrap();
            if !matches!(reply, http::Reply::Wait) {
                return reply;
            }
            sleep(Duration::from_millis(5)).await;
        }
    })
    .await
    .unwrap()
}

async fn read_head(io: &mut TcpStream) -> String {
    let mut raw = Vec::new();
    while !raw.ends_with(b"\r\n\r\n") {
        assert!(raw.len() < 4096);
        raw.push(io.read_u8().await.unwrap());
    }
    String::from_utf8(raw).unwrap().to_ascii_lowercase()
}

async fn app(listen: Arc<TcpListener>, continue_after_ack: oneshot::Receiver<()>) {
    let (mut io, _) = listen.accept().await.unwrap();
    let head = read_head(&mut io).await;
    let port = listen.local_addr().unwrap().port();
    assert!(
        head.starts_with("post /echo?fixture=1 http/1.1\r\n"),
        "{head}"
    );
    assert!(
        head.contains(&format!("\r\nhost: 127.0.0.1:{port}\r\n")),
        "{head}"
    );
    assert!(head.contains("\r\nx-preview-test: fixture\r\n"), "{head}");
    assert!(
        head.contains(&format!(
            "\r\nx-forwarded-host: {}\r\n",
            ORIGIN.strip_prefix("http://").unwrap()
        )),
        "{head}"
    );
    assert!(head.contains("\r\nx-forwarded-proto: http\r\n"), "{head}");
    assert!(
        !head.contains("untrusted") && !head.contains("x-hop:"),
        "{head}"
    );
    let mut text = [0; 7];
    io.read_exact(&mut text).await.unwrap();
    assert_eq!(&text, b"native ");
    let response = format!(
        "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nTransfer-Encoding: chunked\r\nLocation: http://localhost:{port}/next?q=1#read\r\nSet-Cookie: a=b\r\nSet-Cookie: c=d\r\n\r\nD\r\ndata: first\n\n\r\n"
    );
    io.write_all(response.as_bytes()).await.unwrap();
    continue_after_ack.await.unwrap();
    let mut text = [0; 7];
    io.read_exact(&mut text).await.unwrap();
    assert_eq!(&text, b"preview");
    io.write_all(b"E\r\ndata: second\n\n\r\n0\r\n\r\n")
        .await
        .unwrap();
    let mut latest = [0; 1];
    assert_eq!(io.read(&mut latest).await.unwrap(), 0);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn preview_http_loopback_post_reads_early_sse_and_survives_acknowledged_requester_exit() {
    let f = AgentHttpFixture::new().await;
    let requester_cookie = another_cookie(&f).await;
    let helper_cookie = another_cookie(&f).await;
    let mut requester = Socket::open(&f, &requester_cookie).await;
    let mut viewer = Socket::open(&f, &f.cookie).await;
    let mut helper_ws = Socket::open(&f, &helper_cookie).await;
    let outsider = Socket::open(&f, &helper_cookie).await;
    let loopback = Arc::new(TcpListener::bind("127.0.0.1:0").await.unwrap());
    let port = loopback.local_addr().unwrap().port();
    let target = Target {
        workspace_id: f.workspace,
        pane_id: f.pane,
        run_id: f.run,
    };
    let mut register = json!(target);
    register["name"] = json!("loopback HTTP fixture");
    register["port"] = json!(port);
    let created = requester.call("preview_register", Some(register)).await;
    let app_row = &created["result"]["app"];
    let uuid = |value: &Value| value.as_str().unwrap().parse::<Uuid>().unwrap();
    let selection = Selection {
        id: uuid(&app_row["id"]),
        expected_generation: uuid(&app_row["generation"]),
    };
    let mut watch = json!(target);
    watch["view_id"] = json!(Uuid::new_v4());
    let watched = viewer.call("preview_watch", Some(watch)).await;
    let viewer_id = uuid(&watched["result"]["viewer_id"]);
    let attached = helper_ws
        .call(helper::ATTACH, Some(json!({"viewer_id":viewer_id})))
        .await;
    let lease = helper::Lease {
        viewer_id,
        helper_id: uuid(&attached["result"]["helper_id"]),
    };
    let Ok(Ok((PreparationReply::Prepared(id), _))) = run(
        &f,
        &requester,
        &requester_cookie,
        PreparationRequest::Prepare(Prepare {
            target,
            app: selection,
            viewer_id: Some(viewer_id),
        }),
    )
    .await
    else {
        panic!("expected preparation");
    };
    let begin = json!({
        "viewer_id":viewer_id, "helper_id":lease.helper_id,"request_id":id,
        "method":"POST","path":"/echo?fixture=1","headers":{
            "Content-Length":"14","X-Preview-Test":"fixture",
            "Host":"untrusted.test","Forwarded":"untrusted","X-Forwarded-Override":"untrusted",
            "Connection":"x-hop","x-hop":"untrusted"
        }
    });
    assert!(matches!(
        control(
            &f,
            &helper_ws,
            &helper_cookie,
            http::Method::Begin,
            begin.clone()
        )
        .await,
        Ok(Err(PreviewFailure::NotFound))
    ));
    assert!(matches!(
        run(
            &f,
            &helper_ws,
            &helper_cookie,
            PreparationRequest::Work(lease)
        )
        .await,
        Ok(Ok((PreparationReply::Work(Some(_)), _)))
    ));
    assert!(matches!(
        offer(
            &f,
            &helper_ws,
            &helper_cookie,
            OfferRequest::Ready {
                lease,
                request_id: id,
                endpoint: Endpoint::new(
                    ORIGIN.into(),
                    format!("{ORIGIN}/.soda-preview/bootstrap#{}", "x".repeat(43)),
                    agents::now().unwrap() + 60_000,
                )
                .unwrap(),
            }
        )
        .await,
        Ok(Ok((OfferReply::Ready, _)))
    ));
    assert!(matches!(
        control(
            &f,
            &outsider,
            &helper_cookie,
            http::Method::Begin,
            begin.clone()
        )
        .await,
        Ok(Err(PreviewFailure::NotFound))
    ));
    assert!(
        timeout(Duration::from_millis(25), loopback.accept())
            .await
            .is_err()
    );
    let (continue_after_ack, released) = oneshot::channel();
    let upstream = tokio::spawn(app(loopback.clone(), released));
    let Ok(Ok((http::Reply::Begun(stream), Some(publication)))) =
        control(&f, &helper_ws, &helper_cookie, http::Method::Begin, begin).await
    else {
        panic!("authorized current transfer did not begin");
    };
    publication.publish(|| ()).unwrap();
    let transfers = &f.server.shared.panes.preview_http;
    let earlier = transfers.idle_boundary(stream);
    assert!(matches!(
        control(
            &f,
            &helper_ws,
            &helper_cookie,
            http::Method::Read,
            json!({"stream_id":stream})
        )
        .await,
        Ok(Ok((http::Reply::Wait, _)))
    ));
    assert!(transfers.idle_deadline(stream) > earlier + Duration::from_secs(20));

    let write = |data, end| json!({"stream_id":stream,"data":data,"end":end});
    assert!(matches!(
        control(
            &f,
            &helper_ws,
            &helper_cookie,
            http::Method::Write,
            write("bmF0aXZlIA==", false)
        )
        .await,
        Ok(Ok((http::Reply::Written, _)))
    ));
    let head = read_ready(&f, &helper_ws, &helper_cookie, stream)
        .await
        .value();
    assert_eq!(head["kind"], "head");
    assert_eq!(head["status"], 200);
    assert_eq!(
        head["headers"]["location"],
        format!("{ORIGIN}/next?q=1#read")
    );
    assert_eq!(head["headers"]["set-cookie"], json!(["a=b", "c=d"]));
    let http::Reply::Data(first) = read_ready(&f, &helper_ws, &helper_cookie, stream).await else {
        panic!("the first SSE data must precede upload end");
    };
    assert_eq!(first.into_bytes(), b"data: first\n\n");
    assert!(matches!(
        offer(
            &f,
            &viewer,
            &f.cookie,
            OfferRequest::Accept(ViewRequest {
                viewer_id,
                request_id: id
            })
        )
        .await,
        Ok(Ok((OfferReply::Accepted(_), _)))
    ));
    logout(&f, &requester_cookie).await;
    publication.publish(|| ()).unwrap();
    assert!(matches!(
        control(
            &f,
            &helper_ws,
            &helper_cookie,
            http::Method::Write,
            write("cHJldmlldw==", true)
        )
        .await,
        Ok(Ok((http::Reply::Written, _)))
    ));
    continue_after_ack.send(()).unwrap();
    let http::Reply::Data(second) = read_ready(&f, &helper_ws, &helper_cookie, stream).await else {
        panic!("the same stream must survive acknowledgement and requester logout");
    };
    assert_eq!(second.into_bytes(), b"data: second\n\n");
    assert_eq!(transfers.count(), 1, "not yet observed EOF holds its slot");
    assert!(matches!(
        read_ready(&f, &helper_ws, &helper_cookie, stream).await,
        http::Reply::End
    ));
    timeout(WAIT, upstream).await.unwrap().unwrap();
    timeout(WAIT, async {
        while f.server.shared.panes.preview_http.count() != 0 {
            tokio::task::yield_now().await;
        }
    })
    .await
    .unwrap();
    let idle = json!({
        "viewer_id":viewer_id,"helper_id":lease.helper_id,"request_id":id,
        "method":"GET","path":"/idle","headers":{}
    });
    let Ok(Ok((http::Reply::Begun(_), _))) =
        control(&f, &helper_ws, &helper_cookie, http::Method::Begin, idle).await
    else {
        panic!("accepted display must allow a second stream");
    };
    let (mut idle_app, _) = timeout(WAIT, loopback.accept()).await.unwrap().unwrap();
    let head = timeout(WAIT, read_head(&mut idle_app)).await.unwrap();
    assert!(head.starts_with("get /idle http/1.1\r\n"));
    let (saving, release) = f.server.shared.files.pause_next_auth_save();
    tokio::join!(logout(&f, &helper_cookie), async {
        timeout(WAIT, saving).await.unwrap().unwrap();
        assert!(f.server.shared.clients.is_live_connection(&helper_ws.id));
        let mut remaining = [0; 1];
        let ended = timeout(WAIT, idle_app.read(&mut remaining))
            .await
            .expect("idle upstream was retained while saving logout")
            .unwrap();
        assert_eq!(ended, 0);
        timeout(WAIT, async {
            while transfers.count() != 0 {
                tokio::task::yield_now().await;
            }
        })
        .await
        .unwrap();
        release.send(()).unwrap();
    });

    drop(requester);
    drop(outsider);
    viewer.close().await;
    drop(helper_ws);
    f.finish().await;
}
