use super::*;
use crate::runtime::{
    caller::CallerGrant,
    lifecycle::ConnectionGrant,
    panes::PreviewTestPoint,
    ws::{ManagedPreviewPauses, ManagedPreviewReadyPause, PreviewLocalRpc, start_managed_preview},
};
use base64::{Engine, engine::general_purpose::STANDARD};
use futures_util::StreamExt;
use sodashitsu_preview_helper::{CallError, PreviewMethod, Rpc};
use sodashitsu_protocol::web_preview::{Target, app_socket, helper::Attached};
use std::{sync::Arc, time::Duration};
use tokio::{
    net::{TcpListener, TcpStream},
    time::{Instant, sleep, sleep_until, timeout},
};
use tokio_tungstenite::{accept_async, tungstenite::Message};

#[path = "preview_controller_ws.rs"]
mod controller_ws;
#[path = "preview_managed_local_e2e.rs"]
mod e2e;

const WAIT: Duration = Duration::from_secs(3);

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn preview_controller_joins_direct_starts_and_physically_retires_only_the_stopped_owner() {
    use std::net::{Ipv4Addr, SocketAddr};

    let f = AgentHttpFixture::new().await;
    let shared = f.server.shared.clone();
    let controller = shared.preview_controller.clone();
    let secret = f.secret();
    let caller =
        CallerGrant::new(shared.auth.clone(), shared.clients.clone(), secret.clone()).unwrap();
    let mut viewer = Socket::open(&f, &f.cookie).await;
    let mut independent = Socket::open(&f, &f.cookie).await;
    let (id, owner, _) = grant_viewer(&f, &mut viewer, secret.clone()).await;
    let (other_id, other, _) = grant_viewer(&f, &mut independent, secret).await;
    let view = shared
        .panes
        .managed_preview_viewer(id, owner.clone())
        .await
        .unwrap();
    let other_view = shared
        .panes
        .managed_preview_viewer(other_id, other.clone())
        .await
        .unwrap();

    let probe = controller.probe(id, view.clone()).await.unwrap();
    let other_probe = controller
        .probe(other_id, other_view.clone())
        .await
        .unwrap();
    let address = |origin: &str| -> SocketAddr {
        let port = origin.rsplit_once(':').unwrap().1.parse::<u16>().unwrap();
        SocketAddr::from((Ipv4Addr::LOCALHOST, port))
    };
    let first_address = address(probe.value.origin());
    let second_address = address(other_probe.value.origin());
    assert_eq!(first_address.ip(), Ipv4Addr::LOCALHOST);
    assert!(TcpStream::connect(first_address).await.is_ok());
    assert!(TcpStream::connect(second_address).await.is_ok());

    let before = shared.clients.count();
    let (first, duplicate) = timeout(WAIT, async {
        tokio::join!(
            controller.start(shared.clone(), caller.clone(), id, view.clone(), true, None),
            controller.start(shared.clone(), caller, id, view.clone(), true, None),
        )
    })
    .await
    .unwrap();
    let first = first.unwrap();
    let duplicate = duplicate.unwrap();
    assert!(first.publish(|| ()).is_ok() && duplicate.publish(|| ()).is_ok());
    assert_eq!(shared.clients.count(), before + 1);

    controller.owner_left(owner.id());
    let stopped = timeout(WAIT, controller.stop(owner.id(), id))
        .await
        .unwrap();
    assert!(stopped.is_ok() || matches!(stopped, Err(crate::runtime::agents::Failure::NotFound)));
    assert!(first.publish(|| ()).is_err() && duplicate.publish(|| ()).is_err());
    assert!(probe.publish(|| ()).is_err());
    assert_eq!(shared.clients.count(), before);
    assert_eq!(
        TcpStream::connect(first_address).await.unwrap_err().kind(),
        std::io::ErrorKind::ConnectionRefused
    );
    assert!(TcpStream::connect(second_address).await.is_ok());
    assert!(other_probe.publish(|| ()).is_ok());

    timeout(WAIT, controller.drain()).await.unwrap().unwrap();
    assert_eq!(
        TcpStream::connect(second_address).await.unwrap_err().kind(),
        std::io::ErrorKind::ConnectionRefused
    );
    assert!(controller.probe(other_id, other_view).await.is_err());
    viewer.close().await;
    independent.close().await;
    f.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn preview_controller_keeps_capacity_until_the_actual_helper_listener_exits() {
    use sodashitsu_preview_helper::test_support::ListenerPause;
    use sodashitsu_protocol::web_preview::probe::Proof;
    use std::net::Ipv4Addr;
    use tokio::sync::oneshot;

    let f = AgentHttpFixture::new().await;
    let shared = f.server.shared.clone();
    let controller = shared.preview_controller.clone();
    let secret = f.secret();
    let caller =
        CallerGrant::new(shared.auth.clone(), shared.clients.clone(), secret.clone()).unwrap();
    let mut viewer = Socket::open(&f, &f.cookie).await;
    let mut requester = Socket::open(&f, &f.cookie).await;
    let mut views = Vec::new();
    for _ in 0..9 {
        let (id, owner, _) = grant_viewer(&f, &mut viewer, secret.clone()).await;
        views.push((
            id,
            shared
                .panes
                .managed_preview_viewer(id, owner)
                .await
                .unwrap(),
        ));
    }
    let (reached, closing) = oneshot::channel();
    let (release, resume) = oneshot::channel();
    let (first_id, first) = &views[0];
    controller.pause_helper(
        *first_id,
        ManagedPreviewPauses {
            listener: Some(ListenerPause {
                reached,
                release: resume,
            }),
            before_ready: None,
        },
    );
    for (id, view) in &views[..8] {
        timeout(
            WAIT,
            controller.start(
                shared.clone(),
                caller.clone(),
                *id,
                view.clone(),
                true,
                None,
            ),
        )
        .await
        .unwrap()
        .unwrap();
    }
    let upstream = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await.unwrap();
    let target = Target {
        workspace_id: f.workspace,
        pane_id: f.pane,
        run_id: f.run,
    };
    let request = prepare_app(
        &mut requester,
        target,
        *first_id,
        upstream.local_addr().unwrap().port(),
    )
    .await;
    let endpoint = wait_offer(&mut viewer, *first_id, request).await;
    let bound = (Ipv4Addr::LOCALHOST, offer_port(&endpoint));
    assert!(TcpStream::connect(bound).await.is_ok());

    let (next_id, next) = &views[8];
    let probe = controller.probe(*next_id, next.clone()).await.unwrap();
    let payload = controller_ws::physical_proof(&probe.value).await;
    let proof = || Proof::parse(payload.clone()).unwrap();

    let retiring = tokio::spawn({
        let controller = controller.clone();
        let (owner, id) = (first.owner().id(), *first_id);
        async move { controller.stop(owner, id).await }
    });
    timeout(WAIT, closing).await.unwrap().unwrap();
    assert!(!retiring.is_finished());
    assert!(TcpStream::connect(bound).await.is_ok());
    assert!(matches!(
        controller
            .start(
                shared.clone(),
                caller.clone(),
                *next_id,
                next.clone(),
                false,
                Some(proof())
            )
            .await,
        Err(crate::runtime::agents::Failure::Busy)
    ));

    release.send(()).unwrap();
    timeout(WAIT, retiring).await.unwrap().unwrap().unwrap();
    assert_eq!(
        TcpStream::connect(bound).await.unwrap_err().kind(),
        std::io::ErrorKind::ConnectionRefused
    );
    let started = timeout(
        WAIT,
        controller.start(
            shared.clone(),
            caller,
            *next_id,
            next.clone(),
            false,
            Some(proof()),
        ),
    )
    .await
    .unwrap()
    .unwrap();
    assert!(started.publish(|| ()).is_ok());
    viewer.close().await;
    requester.close().await;
    f.finish().await;
}

async fn connect(
    f: &AgentHttpFixture,
    viewer: &mut Socket,
    cookie: &str,
) -> (PreviewLocalRpc, Uuid, ConnectionGrant, Arc<ClientLease>) {
    let shared = f.server.shared.clone();
    let secret = shared.auth.cookies().parse(Some(cookie)).unwrap();
    let (viewer_id, owner, _) = grant_viewer(f, viewer, secret.clone()).await;
    let binding = shared
        .panes
        .managed_preview_viewer(viewer_id, owner.clone())
        .await
        .unwrap();
    let lease = Arc::new(shared.clients.register(&shared.auth, secret).unwrap());
    let control = PreviewLocalRpc::new(shared, lease.clone(), binding).unwrap();
    (control, viewer_id, owner, lease)
}

async fn grant_viewer(
    f: &AgentHttpFixture,
    viewer: &mut Socket,
    secret: crate::auth::Secret,
) -> (Uuid, ConnectionGrant, Value) {
    let watch = watch(f);
    let response = viewer.call("preview_watch", Some(watch.clone())).await;
    let viewer_id = response["result"]["viewer_id"]
        .as_str()
        .unwrap()
        .parse()
        .unwrap();
    let shared = &f.server.shared;
    let owner = shared
        .clients
        .connection(&shared.auth, secret, viewer.id.parse().unwrap())
        .unwrap();
    (viewer_id, owner, watch)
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
    let request_id = prepare_app(owner, attached.target, id, port).await;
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

async fn prepare_app(owner: &mut Socket, target: Target, id: Uuid, port: u16) -> Value {
    let target = json!(target);
    let mut registration = target.clone();
    registration["port"] = json!(port);
    registration["name"] = json!(format!("local managed socket {port}"));
    let app = owner.call("preview_register", Some(registration)).await;
    let mut prepare = target;
    prepare["id"] = app["result"]["app"]["id"].clone();
    prepare["expected_generation"] = app["result"]["app"]["generation"].clone();
    prepare["viewer_id"] = json!(id);
    let prepared = owner.call("preview_prepare", Some(prepare)).await;
    assert!(prepared["result"]["request_id"].is_string(), "{prepared}");
    prepared["result"]["request_id"].clone()
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn preview_managed_local_does_not_repeat_an_upstream_write_after_reply_expiry() {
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
    let deadline = Instant::now() + Duration::from_secs(1);
    let (result, _) = tokio::join!(
        rpc.call_with_start(method, params.clone(), deadline, deadline),
        async {
            timeout(WAIT, saw_write).await.unwrap().unwrap();
            timeout(WAIT, gate.ready.notified()).await.unwrap();
            assert!(Instant::now() < deadline);
        }
    );
    assert!(Instant::now() >= deadline);
    gate.resume.notify_one();
    assert_eq!(result, Err(CallError::Transport));
    let retry_deadline = Instant::now() + WAIT;
    assert_eq!(
        rpc.call_with_start(method, params, retry_deadline, retry_deadline)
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

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn preview_managed_local_runtime_drain_waits_for_the_bound_listener() {
    use sodashitsu_preview_helper::test_support::ListenerPause;
    use std::net::Ipv4Addr;
    use tokio::sync::oneshot;

    let mut f = AgentHttpFixture::new().await;
    let mut viewer = Socket::open(&f, &f.cookie).await;
    let mut requester = Socket::open(&f, &f.cookie).await;
    let secret = f.secret();
    let (id, owner, _) = grant_viewer(&f, &mut viewer, secret.clone()).await;
    let shared = f.server.shared.clone();
    let caller =
        CallerGrant::new(shared.auth.clone(), shared.clients.clone(), secret.clone()).unwrap();
    let before = shared.clients.count();
    let (reached, closing) = oneshot::channel();
    let (release, resume) = oneshot::channel();
    let mut helper = start_managed_preview(
        shared.clone(),
        caller,
        owner,
        id,
        ManagedPreviewPauses {
            listener: Some(ListenerPause {
                reached,
                release: resume,
            }),
            before_ready: None,
        },
    )
    .await
    .unwrap();
    let ready = timeout(WAIT, helper.ready()).await.unwrap().unwrap();
    assert_eq!((ready.lease.viewer_id, ready.origin), (id, f.server.url()));
    assert_eq!(shared.clients.count(), before + 1);
    assert!(
        shared
            .clients
            .is_live_connection(&helper.connection_id.to_string())
    );
    let upstream = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await.unwrap();
    let request = prepare_app(
        &mut requester,
        ready.target,
        id,
        upstream.local_addr().unwrap().port(),
    )
    .await;
    let endpoint = wait_offer(&mut viewer, id, request).await;
    let address = std::net::SocketAddr::from((Ipv4Addr::LOCALHOST, offer_port(&endpoint)));
    assert!(TcpStream::connect(address).await.is_ok());

    shared.clients.stop();
    timeout(WAIT, closing).await.unwrap().unwrap();
    let held = TcpStream::connect(address).await.unwrap();
    drop(viewer);
    drop(requester);
    timeout(WAIT, async {
        while shared.clients.count() != 1 {
            sleep(Duration::from_millis(5)).await;
        }
    })
    .await
    .unwrap();
    assert!(matches!(
        shared.clients.register(&shared.auth, secret),
        Err(crate::runtime::Error::Closed)
    ));
    assert!(
        timeout(Duration::from_millis(50), f.server.wait())
            .await
            .is_err()
    );
    release.send(()).unwrap();
    let _ = timeout(WAIT, helper.wait()).await.unwrap();
    assert!(
        timeout(WAIT, f.server.wait())
            .await
            .unwrap()
            .unwrap()
            .complete
    );
    assert_eq!(shared.clients.count(), 0);
    assert_eq!(
        TcpStream::connect(address).await.unwrap_err().kind(),
        std::io::ErrorKind::ConnectionRefused
    );
    drop(held);
    std::fs::remove_dir_all(f.root.clone()).unwrap();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn preview_managed_local_owned_run_stops_without_sending_pending_readiness() {
    let f = AgentHttpFixture::new().await;
    let shared = f.server.shared.clone();
    let secret = f.secret();
    let caller =
        CallerGrant::new(shared.auth.clone(), shared.clients.clone(), secret.clone()).unwrap();
    let mut original = Socket::open(&f, &f.cookie).await;
    let mut other = Socket::open(&f, &f.cookie).await;
    let (id, owner, _) = grant_viewer(&f, &mut original, secret.clone()).await;
    let (_, wrong_owner, _) = grant_viewer(&f, &mut other, secret).await;
    let before = shared.clients.count();
    assert!(matches!(
        start_managed_preview(
            shared.clone(),
            caller.clone(),
            wrong_owner,
            id,
            ManagedPreviewPauses::default()
        )
        .await,
        Err(agents::Failure::NotFound)
    ));
    assert_eq!(shared.clients.count(), before);

    let (reached, paused) = tokio::sync::oneshot::channel();
    let (release, receive) = std::sync::mpsc::channel();
    let mut managed = start_managed_preview(
        shared.clone(),
        caller,
        owner,
        id,
        ManagedPreviewPauses {
            listener: None,
            before_ready: Some(ManagedPreviewReadyPause {
                reached,
                release: receive,
            }),
        },
    )
    .await
    .unwrap();
    timeout(WAIT, paused).await.unwrap().unwrap();
    let connection = shared
        .clients
        .connection(&shared.auth, f.secret(), managed.connection_id)
        .unwrap();
    managed.request_stop();
    assert!(ConnectionGrant::publish_preview_owners(&[(&connection, None)], || ()).is_err());
    release.send(()).unwrap();
    assert!(matches!(
        timeout(WAIT, managed.wait()).await.unwrap(),
        Err(sodashitsu_preview_helper::Error::Io(_))
    ));
    assert!(timeout(WAIT, managed.ready()).await.unwrap().is_err());
    assert!(
        !shared
            .clients
            .is_live_connection(&managed.connection_id.to_string())
    );
    assert_eq!(shared.clients.count(), before);
    assert!(
        original.call("preview_watch", Some(watch(&f))).await["result"]["viewer_id"].is_string()
    );
    original.close().await;
    other.close().await;
    f.finish().await;
}

async fn wait_offer(viewer: &mut Socket, viewer_id: Uuid, request_id: Value) -> Value {
    let params = json!({"viewer_id":viewer_id,"request_id":request_id});
    timeout(WAIT, async {
        loop {
            let reply = viewer.call("preview_offer_get", Some(params.clone())).await;
            if reply["result"]["origin"].is_string() {
                return reply["result"].clone();
            }
            sleep(Duration::from_millis(100)).await;
        }
    })
    .await
    .unwrap()
}

fn offer_port(endpoint: &Value) -> u16 {
    endpoint["origin"]
        .as_str()
        .unwrap()
        .rsplit_once(':')
        .unwrap()
        .1
        .parse()
        .unwrap()
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn preview_managed_local_ready_rechecks_the_run_after_receiving_attach() {
    let f = AgentHttpFixture::new().await;
    let shared = f.server.shared.clone();
    let secret = f.secret();
    let caller =
        CallerGrant::new(shared.auth.clone(), shared.clients.clone(), secret.clone()).unwrap();
    let mut viewer = Socket::open(&f, &f.cookie).await;
    let (id, owner, _) = grant_viewer(&f, &mut viewer, secret.clone()).await;
    let (reached, paused) = tokio::sync::oneshot::channel();
    let (release, receive) = std::sync::mpsc::channel();
    let mut managed = start_managed_preview(
        shared.clone(),
        caller,
        owner.clone(),
        id,
        ManagedPreviewPauses {
            listener: None,
            before_ready: Some(ManagedPreviewReadyPause {
                reached,
                release: receive,
            }),
        },
    )
    .await
    .unwrap();
    timeout(WAIT, paused).await.unwrap().unwrap();
    assert!(
        shared
            .clients
            .is_live_connection(&managed.connection_id.to_string())
    );
    shared
        .panes
        .call(secret, Operation::Stop(f.pane, f.run, owner))
        .await
        .unwrap();
    release.send(()).unwrap();
    assert!(timeout(WAIT, managed.ready()).await.unwrap().is_err());
    assert!(matches!(
        timeout(WAIT, managed.wait()).await.unwrap(),
        Err(sodashitsu_preview_helper::Error::Io(_))
    ));
    viewer.close().await;
    f.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn preview_managed_local_unwatch_stops_the_helper_and_retains_the_manager() {
    use std::net::Ipv4Addr;

    let f = AgentHttpFixture::new().await;
    let shared = f.server.shared.clone();
    let secret = f.secret();
    let caller =
        CallerGrant::new(shared.auth.clone(), shared.clients.clone(), secret.clone()).unwrap();
    let mut viewer = Socket::open(&f, &f.cookie).await;
    let mut requester = Socket::open(&f, &f.cookie).await;
    let (id, owner, scope) = grant_viewer(&f, &mut viewer, secret.clone()).await;
    let mut managed = start_managed_preview(
        shared.clone(),
        caller,
        owner,
        id,
        ManagedPreviewPauses::default(),
    )
    .await
    .unwrap();
    let ready = timeout(WAIT, managed.ready()).await.unwrap().unwrap();
    let upstream = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await.unwrap();
    let request = prepare_app(
        &mut requester,
        ready.target,
        id,
        upstream.local_addr().unwrap().port(),
    )
    .await;
    let endpoint = wait_offer(&mut viewer, id, request).await;
    let address = (Ipv4Addr::LOCALHOST, offer_port(&endpoint));
    assert!(TcpStream::connect(address).await.is_ok());
    assert_eq!(
        viewer.call("preview_unwatch", Some(scope)).await["result"],
        json!({"removed":true})
    );
    timeout(WAIT, managed.wait()).await.unwrap().unwrap();
    assert_eq!(
        TcpStream::connect(address).await.unwrap_err().kind(),
        std::io::ErrorKind::ConnectionRefused
    );
    assert!(shared.clients.is_live_connection(&viewer.id));
    let pane = shared
        .panes
        .call(secret, Operation::Status(f.pane))
        .await
        .unwrap();
    assert_eq!(pane["run_id"], json!(f.run));
    viewer.close().await;
    requester.close().await;
    f.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn preview_controller_cannot_publish_a_helper_with_a_revoked_internal_lease() {
    use sodashitsu_preview_helper::test_support::ListenerPause;
    use std::net::Ipv4Addr;
    use tokio::sync::oneshot;

    let f = AgentHttpFixture::new().await;
    let shared = f.server.shared.clone();
    let mut viewer = Socket::open(&f, &f.cookie).await;
    let mut requester = Socket::open(&f, &f.cookie).await;
    let secret = f.secret();
    let caller =
        CallerGrant::new(shared.auth.clone(), shared.clients.clone(), secret.clone()).unwrap();
    let (id, owner, _) = grant_viewer(&f, &mut viewer, secret).await;
    let view = shared
        .panes
        .managed_preview_viewer(id, owner.clone())
        .await
        .unwrap();
    let controller = shared.preview_controller.clone();
    let (reached, closing) = oneshot::channel();
    let (release, resume) = oneshot::channel();
    controller.pause_helper(
        id,
        ManagedPreviewPauses {
            listener: Some(ListenerPause {
                reached,
                release: resume,
            }),
            before_ready: None,
        },
    );
    let ready = controller
        .start(shared.clone(), caller, id, view.clone(), true, None)
        .await
        .unwrap();
    let upstream = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await.unwrap();
    let target = Target {
        workspace_id: f.workspace,
        pane_id: f.pane,
        run_id: f.run,
    };
    let prepared = prepare_app(
        &mut requester,
        target,
        id,
        upstream.local_addr().unwrap().port(),
    )
    .await;
    let endpoint = wait_offer(&mut viewer, id, prepared).await;
    let address = (Ipv4Addr::LOCALHOST, offer_port(&endpoint));
    assert!(ready.publish(|| ()).is_ok());
    assert!(TcpStream::connect(address).await.is_ok());

    ready.close_helper_lease_for_test();
    timeout(WAIT, closing).await.unwrap().unwrap();
    assert!(
        TcpStream::connect(address).await.is_ok(),
        "retirement must still own the live listener"
    );
    assert!(
        view.publish(|| Ok(())).is_ok(),
        "the browser authority is still current"
    );
    assert!(
        ready.publish(|| ()).is_err(),
        "a revoked helper lease published start success"
    );
    release.send(()).unwrap();
    let _ = controller.stop(owner.id(), id).await;
    assert_eq!(
        TcpStream::connect(address).await.unwrap_err().kind(),
        std::io::ErrorKind::ConnectionRefused
    );
    viewer.close().await;
    requester.close().await;
    f.finish().await;
}
