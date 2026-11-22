use super::*;
use crate::runtime::{lifecycle::ConnectionGrant, panes::PreviewTestPoint, ws::PreviewLocalRpc};
use base64::{Engine, engine::general_purpose::STANDARD};
use futures_util::StreamExt;
use sodashitsu_preview_helper::{CallError, PreviewMethod, Rpc};
use sodashitsu_protocol::web_preview::{app_socket, helper::Attached};
use std::{
    sync::{Arc, atomic::Ordering},
    time::Duration,
};
use tokio::{
    net::TcpListener,
    time::{Instant, sleep_until, timeout},
};
use tokio_tungstenite::{accept_async, tungstenite::Message};

const WAIT: Duration = Duration::from_secs(3);

async fn connect(
    f: &AgentHttpFixture,
    viewer: &mut Socket,
    cookie: &str,
) -> (PreviewLocalRpc, Uuid, ConnectionGrant, Arc<ClientLease>) {
    let response = viewer.call("preview_watch", Some(watch(f))).await;
    let viewer_id = response["result"]["viewer_id"]
        .as_str()
        .unwrap()
        .parse()
        .unwrap();
    let shared = f.server.shared.clone();
    let secret = shared.auth.cookies().parse(Some(cookie)).unwrap();
    let owner = shared
        .clients
        .connection(&shared.auth, secret.clone(), viewer.id.parse().unwrap())
        .unwrap();
    let binding = shared
        .panes
        .managed_preview_viewer(viewer_id, owner.clone())
        .await
        .unwrap();
    let lease = Arc::new(shared.clients.register(&shared.auth, secret).unwrap());
    let control = PreviewLocalRpc::new(shared, lease.clone(), binding).unwrap();
    (control, viewer_id, owner, lease)
}

async fn call(rpc: &mut PreviewLocalRpc, method: PreviewMethod, params: Value) -> Value {
    let deadline = Instant::now() + WAIT;
    rpc.call_with_start(method, params, deadline, deadline)
        .await
        .unwrap()
        .unwrap()
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn preview_managed_local_treats_a_start_cutoff_separately_from_the_reply() {
    let f = AgentHttpFixture::new().await;
    let mut viewer = Socket::open(&f, &f.cookie).await;
    let (mut rpc, id, _, lease) = connect(&f, &mut viewer, &f.cookie).await;
    let gate = f
        .server
        .shared
        .panes
        .preview_fixture(PreviewTestPoint::BeforeCommit);
    let params = json!({"viewer_id":id});
    let reply_by = Instant::now() + WAIT;
    assert_eq!(
        rpc.call_with_start(
            PreviewMethod::Attach,
            json!({"viewer_id":id,"oversized":"x".repeat(512)}),
            reply_by,
            reply_by,
        )
        .await,
        Err(CallError::Unsent)
    );
    assert_eq!(
        rpc.call_with_start(
            PreviewMethod::Attach,
            params.clone(),
            Instant::now(),
            Instant::now() + WAIT
        )
        .await,
        Ok(None)
    );
    assert!(
        timeout(Duration::from_millis(50), gate.ready.notified())
            .await
            .is_err()
    );

    let start_by = Instant::now() + Duration::from_millis(500);
    let (result, _) = tokio::join!(
        rpc.call_with_start(PreviewMethod::Attach, params, start_by, start_by + WAIT),
        async {
            timeout(WAIT, gate.ready.notified()).await.unwrap();
            assert!(Instant::now() < start_by);
            sleep_until(start_by).await;
            gate.resume.notify_one();
        }
    );
    let ready = Attached::parse(result.unwrap().unwrap()).unwrap();
    assert_eq!((ready.lease.viewer_id, ready.origin), (id, f.server.url()));
    drop(rpc);
    drop(lease);
    viewer.close().await;
    f.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn preview_managed_local_cancellation_retires_a_started_call() {
    let f = AgentHttpFixture::new().await;
    let mut viewer = Socket::open(&f, &f.cookie).await;
    let (mut rpc, id, _, lease) = connect(&f, &mut viewer, &f.cookie).await;
    let shared = &f.server.shared;
    let connection = lease.grant(&shared.auth).unwrap();
    let gate = shared.panes.preview_fixture(PreviewTestPoint::BeforeCommit);
    let deadline = Instant::now() + WAIT;
    tokio::select! {
        unexpected = rpc.call_with_start(PreviewMethod::Attach, json!({"viewer_id":id}), deadline, deadline) => {
            panic!("attachment completed before it was cancelled: {unexpected:?}");
        }
        state = timeout(WAIT, gate.ready.notified()) => state.unwrap(),
    }
    assert!(gate.admission.get().unwrap().lock_open().is_none());
    timeout(WAIT, connection.preview_ended()).await.unwrap();
    gate.resume.notify_one();
    assert_eq!(
        rpc.call_with_start(
            PreviewMethod::Attach,
            json!({"viewer_id":id}),
            deadline,
            deadline
        )
        .await,
        Err(CallError::Transport)
    );
    drop(rpc);
    drop(lease);
    viewer.close().await;
    f.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn preview_managed_local_withholds_a_committed_attach_when_its_viewer_or_run_ends() {
    for lose_run in [false, true] {
        let f = AgentHttpFixture::new().await;
        let mut viewer = Socket::open(&f, &f.cookie).await;
        let cookie = f.cookie.clone();
        let (mut rpc, id, owner, lease) = connect(&f, &mut viewer, &cookie).await;
        let shared = f.server.shared.clone();
        let gate = shared
            .panes
            .preview_fixture(PreviewTestPoint::BeforePublication);
        let deadline = Instant::now() + WAIT;
        let (result, _) = tokio::join!(
            rpc.call_with_start(
                PreviewMethod::Attach,
                json!({"viewer_id":id}),
                deadline,
                deadline
            ),
            async {
                timeout(WAIT, gate.ready.notified()).await.unwrap();
                assert_eq!(gate.helper_lease.get().unwrap().viewer_id, id);
                if lose_run {
                    shared
                        .panes
                        .call(f.secret(), Operation::Stop(f.pane, f.run, owner))
                        .await
                        .unwrap();
                } else {
                    super::super::transfer_ws::logout(&f, &cookie).await;
                }
                gate.resume.notify_one();
            }
        );
        assert_eq!(result, Err(CallError::Transport));
        assert_eq!(
            rpc.call_with_start(
                PreviewMethod::Attach,
                json!({"viewer_id":id}),
                deadline,
                deadline
            )
            .await,
            Err(CallError::Transport)
        );
        drop(rpc);
        drop(lease);
        drop(viewer);
        f.finish().await;
    }
}

async fn open_app_stream(
    rpc: &mut PreviewLocalRpc,
    owner: &mut Socket,
    id: Uuid,
    port: u16,
) -> Value {
    let attached =
        Attached::parse(call(rpc, PreviewMethod::Attach, json!({"viewer_id":id})).await).unwrap();
    let target = json!(attached.target);
    let mut registration = target.clone();
    registration["port"] = json!(port);
    registration["name"] = json!("local managed socket");
    let app = owner.call("preview_register", Some(registration)).await;
    let mut prepare = target;
    prepare["id"] = app["result"]["app"]["id"].clone();
    prepare["expected_generation"] = app["result"]["app"]["generation"].clone();
    prepare["viewer_id"] = json!(id);
    let prepared = owner.call("preview_prepare", Some(prepare)).await;
    let request_id = prepared["result"]["request_id"].clone();
    let assignment = json!(attached.lease);
    assert_eq!(
        call(rpc, PreviewMethod::Work, assignment.clone()).await["job"]["request_id"],
        request_id
    );
    let host = "http://p0123456789abcdef0123456789abcdef.localhost:54000";
    let mut ready = assignment.clone();
    ready["request_id"] = request_id.clone();
    ready["origin"] = json!(host);
    ready["url"] = json!(format!("{host}/.soda-preview/bootstrap#{}", "c".repeat(43)));
    ready["expires_at_ms"] = json!(agents::now().unwrap() + 45_000);
    assert_eq!(
        call(rpc, PreviewMethod::Ready, ready).await,
        json!({"ready":true})
    );

    let mut begin = assignment;
    begin["request_id"] = request_id;
    begin["path"] = json!("/echo");
    begin["protocols"] = json!([]);
    begin["headers"] = json!({});
    call(
        rpc,
        PreviewMethod::AppSocket(app_socket::Method::Begin),
        begin,
    )
    .await
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn preview_managed_local_does_not_repeat_an_upstream_write_with_a_lost_result() {
    let f = AgentHttpFixture::new().await;
    let mut viewer = Socket::open(&f, &f.cookie).await;
    let mut owner = Socket::open(&f, &f.cookie).await;
    let (mut rpc, id, _, lease) = connect(&f, &mut viewer, &f.cookie).await;
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let (received, saw_write) = tokio::sync::oneshot::channel();
    let app = tokio::spawn(async move {
        let (tcp, _) = listener.accept().await.unwrap();
        let mut websocket = accept_async(tcp).await.unwrap();
        assert_eq!(
            websocket.next().await.unwrap().unwrap(),
            Message::Binary(vec![0, 255, 1].into())
        );
        received.send(()).unwrap();
        assert!(websocket.next().await.is_none_or(|event| event.is_err() || event.is_ok_and(|message| message.is_close())));
    });
    let stream = open_app_stream(&mut rpc, &mut owner, id, port).await;
    let params =
        json!({"stream_id":stream["stream_id"],"data":STANDARD.encode([0,255,1]),"binary":true});
    let gate = f
        .server
        .shared
        .panes
        .preview_fixture(PreviewTestPoint::BeforePublication);
    let method = PreviewMethod::AppSocket(app_socket::Method::Write);
    let deadline = Instant::now() + WAIT;
    let (result, _) = tokio::join!(
        rpc.call_with_start(method, params.clone(), deadline, deadline),
        async {
            timeout(WAIT, saw_write).await.unwrap().unwrap();
            timeout(WAIT, gate.ready.notified()).await.unwrap();
            gate.suppress_response.store(true, Ordering::Release);
            gate.resume.notify_one();
        }
    );
    assert_eq!(result, Err(CallError::Transport));
    assert_eq!(
        rpc.call_with_start(method, params, deadline, deadline)
            .await,
        Err(CallError::Transport)
    );
    timeout(WAIT, app).await.unwrap().unwrap();
    drop(rpc);
    drop(lease);
    viewer.close().await;
    owner.close().await;
    f.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn preview_managed_local_does_not_publish_a_cancel_receipt_for_an_ended_run() {
    let f = AgentHttpFixture::new().await;
    let mut viewer = Socket::open(&f, &f.cookie).await;
    let mut owner = Socket::open(&f, &f.cookie).await;
    let (mut rpc, id, grant, lease) = connect(&f, &mut viewer, &f.cookie).await;
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let app =
        tokio::spawn(async move {
            let (tcp, _) = listener.accept().await.unwrap();
            let mut ws = accept_async(tcp).await.unwrap();
            assert!(ws.next().await.is_none_or(
                |message| message.is_err() || message.is_ok_and(|frame| frame.is_close())
            ));
        });
    let stream = open_app_stream(&mut rpc, &mut owner, id, port).await;
    let params = json!({"stream_id":stream["stream_id"]});
    let gate = f
        .server
        .shared
        .panes
        .preview_fixture(PreviewTestPoint::BeforePublication);
    let deadline = Instant::now() + WAIT;
    let cancel = PreviewMethod::AppSocket(app_socket::Method::Cancel);
    let (result, _) = tokio::join!(
        rpc.call_with_start(cancel, params.clone(), deadline, deadline),
        async {
            timeout(WAIT, gate.ready.notified()).await.unwrap();
            // The actual upstream already closed. Its cancellation receipt is held.
            timeout(WAIT, app).await.unwrap().unwrap();
            f.server
                .shared
                .panes
                .call(f.secret(), Operation::Stop(f.pane, f.run, grant))
                .await
                .unwrap();
            gate.resume.notify_one();
        }
    );
    assert_eq!(result, Err(CallError::Transport));
    assert_eq!(
        rpc.call_with_start(cancel, params, deadline, deadline)
            .await,
        Err(CallError::Transport)
    );
    drop(rpc);
    drop(lease);
    viewer.close().await;
    owner.close().await;
    f.finish().await;
}
