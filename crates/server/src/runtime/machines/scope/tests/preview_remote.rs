use super::*;
use crate::runtime::{
    bridge::stream::MuxStream,
    http::preview_origin::{MANAGED_HEADER, RELAY_HEADER},
};
use futures_util::SinkExt;
use serde_json::{Value, json};
use sodashitsu_protocol::web_preview::{controller::ViewerBinding, managed};
use tokio_tungstenite::tungstenite::Message;

const WAIT: Duration = Duration::from_secs(4);
type Wire = WebSocketStream<MuxStream>;

async fn channel(pin: &Pin, caller: &CallerGrant, origin: &str, purpose: Option<&str>) -> Wire {
    let stream = pin.open(caller, ChannelKind::Ws).await.unwrap();
    let mut request = "ws://machine.invalid/api/v1/ws"
        .into_client_request()
        .unwrap();
    request
        .headers_mut()
        .insert("sec-websocket-protocol", "soda.v1".parse().unwrap());
    request
        .headers_mut()
        .insert(RELAY_HEADER, origin.parse().unwrap());
    if let Some(purpose) = purpose {
        request
            .headers_mut()
            .insert(MANAGED_HEADER, purpose.parse().unwrap());
    }
    let (mut wire, response) =
        tokio::time::timeout(WAIT, tokio_tungstenite::client_async(request, stream))
            .await
            .unwrap()
            .unwrap();
    assert_eq!(response.headers()["sec-websocket-protocol"], "soda.v1");
    assert_eq!(receive(&mut wire).await["event"], "welcome");
    wire
}

async fn receive<Io: tokio::io::AsyncRead + tokio::io::AsyncWrite + Unpin>(
    wire: &mut WebSocketStream<Io>,
) -> Value {
    let message = tokio::time::timeout(WAIT, wire.next())
        .await
        .unwrap()
        .unwrap()
        .unwrap();
    let Message::Text(text) = message else {
        panic!("expected a JSON response, received {message:?}");
    };
    serde_json::from_str(&text).unwrap()
}

async fn call<Io: tokio::io::AsyncRead + tokio::io::AsyncWrite + Unpin>(
    wire: &mut WebSocketStream<Io>,
    method: &str,
    params: Value,
) -> Value {
    wire.send(Message::Text(
        json!({"id":1,"method":method,"params":params})
            .to_string()
            .into(),
    ))
    .await
    .unwrap();
    let reply = receive(wire).await;
    assert_eq!(reply["id"], 1);
    reply
}

fn rejected(value: Value, error: &str) {
    assert_eq!(value["error"], json!({"code":error}));
    assert!(value.get("result").is_none());
}

async fn ended(wire: &mut Wire) {
    let message = tokio::time::timeout(WAIT, wire.next()).await.unwrap();
    assert!(matches!(
        message,
        None | Some(Err(_) | Ok(Message::Close(_)))
    ));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn preview_remote_channel_uses_exact_realm_and_bound_view_then_closes_on_revocation() {
    for stop_run in [false, true] {
        let a = AgentHttpFixture::new().await;
        let b = AgentHttpFixture::new().await;
        let caller = caller(&a);
        let (link, mut wire) = attach(&b).await;
        let scopes = &a.server.shared.machines.get().unwrap().scopes;
        let pin = scopes
            .open(&caller, &Epoch::new(id()).unwrap(), link.clone())
            .await
            .unwrap();
        let origin = a.server.url();
        let target = json!({"workspace_id":b.workspace,"pane_id":b.pane,"run_id":b.run});
        let tab = id();
        let binding = ViewerBinding::new([9; 32]);
        let mut params = target.clone();
        params["view_id"] = json!(tab);
        params["binding"] = json!(binding.encode());

        let mut normal = channel(&pin, &caller, &origin, None).await;
        let watched = call(&mut normal, "preview_watch", params.clone()).await;
        assert_eq!(watched["result"]["helper_connected"], false, "{watched}");
        let viewer_id: Uuid = watched["result"]["viewer_id"]
            .as_str()
            .unwrap()
            .parse()
            .unwrap();
        let selection = managed::Select {
            view_id: tab,
            viewer_id,
            binding,
        };
        let mut different = params.clone();
        different["binding"] = json!(ViewerBinding::new([10; 32]).encode());
        rejected(
            call(&mut normal, "preview_watch", different).await,
            "preview_changed",
        );
        rejected(
            call(&mut normal, "preview_helper_select", selection.value()).await,
            "invalid_request",
        );

        if !stop_run {
            let mut duplicate = channel(&pin, &caller, &origin, None).await;
            let repeated = call(&mut duplicate, "preview_watch", params.clone()).await;
            let raw = call(
                &mut duplicate,
                "preview_helper_attach",
                json!({"viewer_id":viewer_id}),
            )
            .await;
            assert_eq!(
                (&repeated["error"]["code"], &raw["error"]["code"]),
                (&json!("preview_changed"), &json!("preview_not_found")),
                "duplicate viewer and UUID-only helper attach must both be refused",
            );
            let mut unbound = target.clone();
            unbound["view_id"] = json!(id());
            let plain = call(&mut normal, "preview_watch", unbound).await;
            let manual = call(
                &mut duplicate,
                "preview_helper_attach",
                json!({
                    "viewer_id":plain["result"]["viewer_id"],
                }),
            )
            .await;
            assert_eq!(
                manual["result"]["viewer_id"], plain["result"]["viewer_id"],
                "{manual}"
            );

            let other_origin = b.server.url();
            for (using, origin, request) in [
                (&pin, &other_origin, selection),
                (
                    &pin,
                    &origin,
                    managed::Select {
                        binding: ViewerBinding::new([1; 32]),
                        ..selection
                    },
                ),
                (
                    &pin,
                    &origin,
                    managed::Select {
                        view_id: id(),
                        ..selection
                    },
                ),
            ] {
                let mut wrong = channel(using, &caller, origin, Some("inspect-v1")).await;
                rejected(
                    call(&mut wrong, "preview_helper_select", request.value()).await,
                    "preview_not_found",
                );
            }
            let alias = scopes
                .open(&caller, &Epoch::new(id()).unwrap(), link.clone())
                .await
                .unwrap();
            let mut foreign = channel(&alias, &caller, &origin, Some("helper-v1")).await;
            rejected(
                call(&mut foreign, "preview_helper_select", selection.value()).await,
                "preview_not_found",
            );
        }

        let mut inspect = channel(&pin, &caller, &origin, Some("inspect-v1")).await;
        let observed = call(&mut inspect, "preview_helper_select", selection.value()).await;
        let description = managed::Description::parse(observed["result"].clone()).unwrap();
        assert_eq!(description.target.run_id, b.run);
        assert_eq!(description.viewer_id, viewer_id);
        assert_eq!(description.origin, origin);
        rejected(
            call(
                &mut inspect,
                "preview_helper_attach",
                json!({"viewer_id":viewer_id}),
            )
            .await,
            "invalid_request",
        );
        assert_eq!(
            call(&mut normal, "preview_watch", params.clone()).await["result"]["helper_connected"],
            false
        );

        let mut helper = channel(&pin, &caller, &origin, Some("helper-v1")).await;
        assert_eq!(
            call(&mut helper, "preview_helper_select", selection.value()).await["result"],
            observed["result"]
        );
        let attached = call(
            &mut helper,
            "preview_helper_attach",
            json!({"viewer_id":viewer_id}),
        )
        .await;
        let attached =
            sodashitsu_protocol::web_preview::helper::Attached::parse(attached["result"].clone())
                .unwrap_or_else(|_| panic!("{attached}"));
        assert_eq!(attached.lease.viewer_id, viewer_id);
        assert_eq!(
            call(&mut normal, "preview_watch", params.clone()).await["result"]["helper_connected"],
            true
        );

        let mut sibling = channel(&pin, &caller, &origin, None).await;
        if stop_run {
            let (_controller, authority) = screen(&b, &super::caller(&b)).await;
            let url = format!("{}/api/v1/panes/{}/stop", b.server.url(), b.pane);
            let result = b
                .client
                .post(url)
                .header("cookie", &b.cookie)
                .header("soda-connection-id", authority.id().to_string())
                .header("soda-run-id", b.run.to_string())
                .send()
                .await
                .unwrap();
            assert!(result.status().is_success(), "{}", result.status());
        } else {
            params.as_object_mut().unwrap().remove("binding");
            params["expected_viewer"] = json!(viewer_id);
            assert_eq!(
                call(&mut normal, "preview_unwatch", params).await["result"]["removed"],
                true
            );
        }

        ended(&mut inspect).await;
        ended(&mut helper).await;
        assert_eq!(
            call(&mut sibling, "ping", Value::Null).await["result"],
            json!({"pong":true})
        );
        if !stop_run {
            let mut replay = target.clone();
            replay["view_id"] = json!(tab);
            replay["binding"] = json!(binding.encode());
            rejected(
                call(&mut sibling, "preview_watch", replay).await,
                "preview_changed",
            );
        }
        let mut stale = channel(&pin, &caller, &origin, Some("helper-v1")).await;
        rejected(
            call(&mut stale, "preview_helper_select", selection.value()).await,
            managed::BINDING_RETIRED,
        );
        let mut unknown = channel(&pin, &caller, &origin, Some("inspect-v1")).await;
        rejected(
            call(
                &mut unknown,
                "preview_helper_select",
                managed::Select {
                    viewer_id: id(),
                    ..selection
                }
                .value(),
            )
            .await,
            "preview_not_found",
        );
        link.stop();
        let _ = wire.wait().await;
        a.finish().await;
        b.finish().await;
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn preview_remote_channel_closes_after_its_real_helper_assignment_expires() {
    let a = AgentHttpFixture::new().await;
    let b = AgentHttpFixture::new().await;
    let caller = caller(&a);
    let (link, mut wire) = attach(&b).await;
    let scopes = &a.server.shared.machines.get().unwrap().scopes;
    let pin = scopes
        .open(&caller, &Epoch::new(id()).unwrap(), link.clone())
        .await
        .unwrap();
    let origin = a.server.url();
    let view_id = id();
    let binding = ViewerBinding::new([17; 32]);
    let mut screen = channel(&pin, &caller, &origin, None).await;
    let request = json!({
        "workspace_id":b.workspace,"pane_id":b.pane,"run_id":b.run,
        "view_id":view_id,"binding":binding.encode(),
    });
    let watched = call(&mut screen, "preview_watch", request.clone()).await;
    let viewer_id = watched["result"]["viewer_id"]
        .as_str()
        .unwrap()
        .parse()
        .unwrap();
    let select = managed::Select {
        view_id,
        viewer_id,
        binding,
    };
    let mut helper = channel(&pin, &caller, &origin, Some("helper-v1")).await;
    assert!(call(&mut helper, "preview_helper_select", select.value()).await["result"].is_object());
    let attach_params = json!({"viewer_id":viewer_id});
    let attached = call(&mut helper, "preview_helper_attach", attach_params.clone()).await;
    assert_eq!(
        attached["result"]["viewer_id"],
        json!(viewer_id),
        "{attached}"
    );
    rejected(
        call(&mut helper, "preview_helper_attach", attach_params.clone()).await,
        "invalid_request",
    );
    let finished = tokio::time::timeout(Duration::from_secs(35), helper.next())
        .await
        .expect("dedicated channel outlived its real helper assignment");
    assert!(matches!(
        finished,
        None | Some(Err(_) | Ok(Message::Close(_)))
    ));
    let current = call(&mut screen, "preview_watch", request).await;
    assert_eq!(current["result"]["viewer_id"], json!(viewer_id));
    assert_eq!(current["result"]["helper_connected"], false);
    let mut replacement = channel(&pin, &caller, &origin, Some("helper-v1")).await;
    assert!(
        call(&mut replacement, "preview_helper_select", select.value()).await["result"].is_object()
    );
    let fresh = call(&mut replacement, "preview_helper_attach", attach_params).await;
    assert_ne!(
        fresh["result"]["helper_id"],
        attached["result"]["helper_id"]
    );
    link.stop();
    let _ = wire.wait().await;
    a.finish().await;
    b.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn preview_remote_channel_scopes_retired_bindings_to_their_realm() {
    let a = AgentHttpFixture::new().await;
    let b = AgentHttpFixture::new().await;
    let caller = caller(&a);
    let (link, mut wire) = attach(&b).await;
    let scopes = &a.server.shared.machines.get().unwrap().scopes;
    let first = scopes
        .open(&caller, &Epoch::new(id()).unwrap(), link.clone())
        .await
        .unwrap();
    let second = scopes
        .open(&caller, &Epoch::new(id()).unwrap(), link.clone())
        .await
        .unwrap();
    let origin = a.server.url();
    let mut busy = channel(&first, &caller, &origin, None).await;
    let mut other = channel(&second, &caller, &origin, None).await;
    let request = |serial| {
        json!({
            "workspace_id":b.workspace,"pane_id":b.pane,"run_id":b.run,
            "view_id":id(),"binding":ViewerBinding::new([serial;32]).encode(),
        })
    };

    let max = (sodashitsu_protocol::web_preview::viewers::MAX_VIEWERS * 2) as u8;
    for serial in 0..max {
        let params = request(serial);
        let watching = call(&mut busy, "preview_watch", params.clone()).await;
        let viewer_id = watching["result"]["viewer_id"]
            .as_str()
            .unwrap_or_else(|| panic!("watch {serial}: {watching}"));
        let mut remove = params;
        remove.as_object_mut().unwrap().remove("binding");
        remove["expected_viewer"] = json!(viewer_id);
        assert_eq!(
            call(&mut busy, "preview_unwatch", remove).await["result"]["removed"],
            true
        );
        if serial % 8 == 7 {
            tokio::time::sleep(Duration::from_millis(1050)).await;
        }
    }

    rejected(
        call(&mut busy, "preview_watch", request(max)).await,
        "capacity",
    );
    let adopted = call(&mut other, "preview_watch", request(0)).await;
    assert!(
        adopted["result"]["viewer_id"].is_string(),
        "independent realm: {adopted}"
    );
    link.close_realm(first.realm()).await.unwrap();
    ended(&mut busy).await;
    let adopted = call(&mut other, "preview_watch", request(1)).await;
    assert!(
        adopted["result"]["viewer_id"].is_string(),
        "surviving realm: {adopted}"
    );
    link.stop();
    let _ = wire.wait().await;
    a.finish().await;
    b.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn preview_remote_controller_uses_one_current_scope_until_b_unwatches() {
    let a = AgentHttpFixture::new().await;
    let b = AgentHttpFixture::new().await;
    let caller = caller(&a);
    let (link, mut wire) = attach(&b).await;
    let service = &a.server.shared.machines.get().unwrap();
    let pin = service
        .scopes
        .open(&caller, &Epoch::new(id()).unwrap(), link.clone())
        .await
        .unwrap();
    let origin = a.server.url();
    let (mut controller, _) = screen(&a, &caller).await;

    let view = id();
    let remote = json!({
        "machine_id":pin.machine(), "scope_id":pin.id(),
        "connection_id":pin.connection(), "view_id":view,
    });
    let issued = call(
        &mut controller,
        "preview_helper_bind",
        json!({"remote":remote}),
    )
    .await;
    let binding = issued["result"]["binding"]
        .as_str()
        .unwrap_or_else(|| panic!("bind: {issued}"));
    let mut normal = channel(&pin, &caller, &origin, None).await;
    let mut watching = json!({
        "workspace_id":b.workspace, "pane_id":b.pane, "run_id":b.run,
        "view_id":view, "binding":binding,
    });
    let selected = call(&mut normal, "preview_watch", watching.clone()).await;
    let viewer = selected["result"]["viewer_id"]
        .as_str()
        .unwrap_or_else(|| panic!("watch: {selected}"));
    let params = json!({"remote":remote,"viewer_id":viewer});
    let mut wrong = params.clone();
    wrong["viewer_id"] = json!(id());
    rejected(
        call(&mut controller, "preview_helper_probe", wrong).await,
        "preview_not_found",
    );
    let result = call(&mut controller, "preview_helper_probe", params.clone()).await;
    let probe = sodashitsu_protocol::web_preview::probe::Locator::parse(result["result"].clone())
        .unwrap_or_else(|_| panic!("probe: {result}"));
    let port = probe
        .origin()
        .rsplit_once(':')
        .unwrap()
        .1
        .parse::<u16>()
        .unwrap();
    assert!(
        tokio::net::TcpStream::connect(("127.0.0.1", port))
            .await
            .is_ok()
    );

    for _ in 0..2 {
        assert_eq!(
            call(&mut controller, "preview_helper_start", params.clone()).await["result"],
            json!({})
        );
    }
    assert_eq!(
        call(&mut normal, "preview_watch", watching.clone()).await["result"]["helper_connected"],
        true
    );

    watching.as_object_mut().unwrap().remove("binding");
    watching["expected_viewer"] = json!(viewer);
    assert_eq!(
        call(&mut normal, "preview_unwatch", watching).await["result"]["removed"],
        true
    );
    tokio::time::timeout(WAIT, async {
        while tokio::net::TcpStream::connect(("127.0.0.1", port))
            .await
            .is_ok()
        {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .unwrap();
    let stale = call(&mut controller, "preview_helper_start", params).await;
    assert!(stale.get("result").is_none(), "{stale}");
    assert_eq!(
        call(&mut controller, "ping", Value::Null).await["result"],
        json!({"pong":true})
    );
    assert_eq!(
        call(&mut normal, "ping", Value::Null).await["result"],
        json!({"pong":true})
    );
    link.stop();
    let _ = wire.wait().await;
    a.finish().await;
    b.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn preview_remote_controller_retires_a_direct_binding() {
    direct_retirement(false).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn preview_remote_controller_retires_the_exact_binding_before_first_use() {
    let a = AgentHttpFixture::new().await;
    let b = AgentHttpFixture::new().await;
    let caller = caller(&a);
    let (link, mut wire) = attach(&b).await;
    let pin = a
        .server
        .shared
        .machines
        .get()
        .unwrap()
        .scopes
        .open(&caller, &Epoch::new(id()).unwrap(), link.clone())
        .await
        .unwrap();
    let mut normal = channel(&pin, &caller, &a.server.url(), None).await;
    let (mut controller, _) = screen(&a, &caller).await;
    for (method, before_listen) in [
        ("preview_helper_probe", false),
        ("preview_helper_start", false),
        ("preview_helper_probe", true),
    ] {
        let view = id();
        let remote = json!({
            "machine_id":pin.machine(),"scope_id":pin.id(),
            "connection_id":pin.connection(),"view_id":view,
        });
        let request = json!({"remote":remote});
        let binding = call(&mut controller, "preview_helper_bind", request.clone()).await["result"]
            ["binding"]
            .clone();
        let watch = json!({
            "workspace_id":b.workspace,"pane_id":b.pane,"run_id":b.run,
            "view_id":view,
        });
        let mut adoption = watch.clone();
        adoption["binding"] = binding.clone();
        let watched = call(&mut normal, "preview_watch", adoption.clone()).await;
        let viewer = &watched["result"]["viewer_id"];
        let end = |mut args: Value| {
            args["expected_viewer"] = viewer.clone();
            args
        };
        if !before_listen {
            assert_eq!(
                call(&mut normal, "preview_unwatch", end(watch.clone())).await["result"]["removed"],
                true
            );
        }
        rejected(
            call(
                &mut controller,
                method,
                json!({"remote":remote,"viewer_id":id()}),
            )
            .await,
            "preview_not_found",
        );
        assert_eq!(
            call(&mut controller, "preview_helper_bind", request.clone()).await["result"]["binding"],
            binding,
        );
        let start = json!({"remote":remote,"viewer_id":viewer});
        if before_listen {
            let viewer = viewer.as_str().unwrap().parse().unwrap();
            let (observed, release) = a.server.shared.preview_controller.pause_probe_start(viewer);
            let request_id = 42;
            controller
                .send(Message::Text(
                    json!({
                        "id":request_id,"method":method,"params":start,
                    })
                    .to_string()
                    .into(),
                ))
                .await
                .unwrap();
            tokio::time::timeout(WAIT, observed).await.unwrap().unwrap();
            assert_eq!(
                call(&mut normal, "preview_unwatch", end(watch)).await["result"]["removed"],
                true
            );
            without_start_success(&mut controller, request_id, "before probe listen").await;
            let _ = release.send(());
        } else {
            rejected(
                call(&mut controller, method, start).await,
                "preview_changed",
            );
        }
        let renewed =
            call(&mut controller, "preview_helper_bind", request).await["result"]["binding"]
                .clone();
        assert!(renewed.is_string());
        assert_ne!(renewed, binding);
        adoption["binding"] = renewed;
        let renewed = call(&mut normal, "preview_watch", adoption).await;
        assert!(renewed["result"]["viewer_id"].is_string(), "{renewed}");
        assert_ne!(renewed["result"]["viewer_id"], *viewer);
    }
    link.stop();
    let _ = wire.wait().await;
    a.finish().await;
    b.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn preview_remote_controller_fences_queued_success_during_retirement() {
    direct_retirement(true).await;
}

async fn direct_retirement(pause: bool) {
    let a = AgentHttpFixture::new().await;
    let b = AgentHttpFixture::new().await;
    let caller = caller(&a);
    let (link, mut wire) = attach(&b).await;
    let service = &a.server.shared.machines.get().unwrap();
    let pin = service
        .scopes
        .open(&caller, &Epoch::new(id()).unwrap(), link.clone())
        .await
        .unwrap();
    let mut normal = channel(&pin, &caller, &a.server.url(), None).await;
    let (mut controller, _) = screen(&a, &caller).await;
    let controller_service = &a.server.shared.preview_controller;
    let view = id();
    let remote = json!({"machine_id":pin.machine(),"scope_id":pin.id(),"connection_id":pin.connection(),"view_id":view});
    let bind = json!({"remote":remote});
    let binding =
        call(&mut controller, "preview_helper_bind", bind.clone()).await["result"]["binding"]
            .clone();

    let mut watch = json!({
        "workspace_id":b.workspace,"pane_id":b.pane,"run_id":b.run,
        "view_id":view,"binding":binding,
    });
    let watched = call(&mut normal, "preview_watch", watch.clone()).await;
    let viewer = watched["result"]["viewer_id"]
        .as_str()
        .unwrap_or_else(|| panic!("watch: {watched}"))
        .parse::<Uuid>()
        .unwrap();
    let start = json!({"remote":remote,"viewer_id":viewer});
    let pending = if pause {
        let started = 42;
        let (write, allow) = controller_service.pause_write(started);
        let (retiring, recover) = controller_service.pause_remote_retirement(viewer);
        controller
            .send(Message::Text(
                json!({
                    "id":started,"method":"preview_helper_start","params":start,
                })
                .to_string()
                .into(),
            ))
            .await
            .unwrap();
        tokio::time::timeout(WAIT, write).await.unwrap().unwrap();
        Some((started, allow, retiring, recover))
    } else {
        assert_eq!(
            call(&mut controller, "preview_helper_start", start).await["result"],
            json!({})
        );
        None
    };

    watch.as_object_mut().unwrap().remove("binding");
    watch["expected_viewer"] = json!(viewer);
    assert_eq!(
        call(&mut normal, "preview_unwatch", watch).await["result"]["removed"],
        true
    );
    if let Some((started, allow, retiring, recover)) = pending {
        tokio::time::timeout(WAIT, retiring).await.unwrap().unwrap();
        let _ = allow.send(());
        without_start_success(&mut controller, started, "unwatch").await;
        recover.send(()).unwrap();
    } else {
        let replacement = tokio::time::timeout(WAIT, async {
            loop {
                let issued = call(&mut controller, "preview_helper_bind", bind.clone()).await;
                let next = issued["result"]["binding"].clone();
                if next.is_string() && next != binding {
                    break next;
                }
                tokio::time::sleep(Duration::from_millis(100)).await;
            }
        })
        .await
        .unwrap();
        assert_ne!(replacement, binding);
    }

    assert_eq!(
        call(&mut normal, "ping", Value::Null).await["result"],
        json!({"pong":true})
    );
    link.stop();
    let _ = wire.wait().await;
    a.finish().await;
    b.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn preview_remote_controller_shares_local_and_remote_slots_through_retirement() {
    let a = AgentHttpFixture::new().await;
    let b = AgentHttpFixture::new().await;
    let caller = caller(&a);
    let (link, mut wire) = attach(&b).await;
    let service = &a.server.shared.machines.get().unwrap();
    let pin = service
        .scopes
        .open(&caller, &Epoch::new(id()).unwrap(), link.clone())
        .await
        .unwrap();
    let mut normal = channel(&pin, &caller, &a.server.url(), None).await;
    let mut paused = None;
    let upstream = tokio::net::TcpListener::bind(("127.0.0.1", 0))
        .await
        .unwrap();
    let target = json!({"workspace_id":b.workspace,"pane_id":b.pane,"run_id":b.run});

    let local = || {
        json!({
            "workspace_id":a.workspace,"pane_id":a.pane,"run_id":a.run,"view_id":id(),
        })
    };
    let mut controllers = Vec::new();
    let mut ninth = None;
    for owner in 0..4 {
        let (mut controller, _) = screen(&a, &caller).await;
        for index in 0..8 {
            let params = if index % 2 != 0 || (owner == 3 && index == 6) {
                let watched = call(&mut controller, "preview_watch", local()).await;
                json!({"viewer_id":watched["result"]["viewer_id"]})
            } else {
                let remote = json!({
                    "machine_id":pin.machine(),"scope_id":pin.id(),
                    "connection_id":pin.connection(),"view_id":id(),
                });
                let binding = call(
                    &mut controller,
                    "preview_helper_bind",
                    json!({"remote":remote}),
                )
                .await["result"]["binding"]
                    .clone();
                let mut viewing = json!({
                    "workspace_id":b.workspace,"pane_id":b.pane,"run_id":b.run,
                    "view_id":remote["view_id"],"binding":binding,
                });
                let watched = call(&mut normal, "preview_watch", viewing.clone()).await;
                let remote_viewer: Uuid = watched["result"]["viewer_id"]
                    .as_str()
                    .unwrap_or_else(|| panic!("watch: {watched}"))
                    .parse()
                    .unwrap();
                if owner == 0 && index == 0 {
                    let (reached, observed) = tokio::sync::oneshot::channel();
                    let (release, resume) = tokio::sync::oneshot::channel();
                    a.server.shared.preview_controller.pause_helper(
                        remote_viewer,
                        crate::runtime::ws::ManagedPreviewPauses {
                            before_ready: None,
                            listener: Some(
                                sodashitsu_preview_helper::test_support::ListenerPause {
                                    reached,
                                    release: resume,
                                },
                            ),
                        },
                    );
                    viewing.as_object_mut().unwrap().remove("binding");
                    viewing["expected_viewer"] = json!(remote_viewer);
                    paused = Some((viewing, observed, release));
                }
                json!({"remote":remote,"viewer_id":remote_viewer})
            };
            let started = call(&mut controller, "preview_helper_start", params).await;
            assert_eq!(started["result"], json!({}), "{started}");
        }
        if owner == 0 {
            let watched = call(&mut controller, "preview_watch", local()).await;
            let candidate = json!({"viewer_id":watched["result"]["viewer_id"]});
            rejected(
                call(&mut controller, "preview_helper_start", candidate.clone()).await,
                "capacity",
            );
            ninth = Some(candidate);
        }
        controllers.push(controller);
    }
    let ninth = ninth.unwrap();
    let (mut another, _) = screen(&a, &caller).await;
    let watched = call(&mut another, "preview_watch", local()).await;
    let thirty_third = json!({"viewer_id":watched["result"]["viewer_id"]});
    rejected(
        call(&mut another, "preview_helper_start", thirty_third.clone()).await,
        "capacity",
    );

    let (viewing, observed, release) = paused.unwrap();
    // The fifteen B Watches share the normal management channel with
    // registration and offer polling. Give those requests a fresh rate window.
    tokio::time::sleep(Duration::from_millis(1050)).await;
    let mut registration = target.clone();
    registration["port"] = json!(upstream.local_addr().unwrap().port());
    registration["name"] = json!("mixed slot gateway");
    let registered = call(&mut normal, "preview_register", registration).await;
    let app = &registered["result"]["app"];
    assert!(app["id"].is_string(), "{registered}");
    let mut selection = target;
    selection["id"] = app["id"].clone();
    selection["expected_generation"] = app["generation"].clone();
    selection["viewer_id"] = viewing["expected_viewer"].clone();
    let prepared = call(&mut normal, "preview_prepare", selection).await;
    let offer = json!({"viewer_id":viewing["expected_viewer"],"request_id":prepared["result"]["request_id"]});
    let endpoint = tokio::time::timeout(WAIT, async {
        loop {
            let current = call(&mut normal, "preview_offer_get", offer.clone()).await;
            if let Some(offer) = current.get("result") {
                break offer.clone();
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
    })
    .await
    .unwrap();
    let origin = url::Url::parse(endpoint["origin"].as_str().unwrap()).unwrap();
    let address = ("127.0.0.1", origin.port().unwrap());
    assert!(tokio::net::TcpStream::connect(address).await.is_ok());
    assert_eq!(
        call(&mut normal, "preview_unwatch", viewing).await["result"],
        json!({"removed":true})
    );
    tokio::time::timeout(WAIT, observed).await.unwrap().unwrap();
    assert!(tokio::net::TcpStream::connect(address).await.is_ok());
    rejected(
        call(&mut controllers[0], "preview_helper_start", ninth).await,
        "capacity",
    );
    rejected(
        call(&mut another, "preview_helper_start", thirty_third.clone()).await,
        "capacity",
    );
    // The real management WebSocket admits twenty requests per second.
    tokio::time::sleep(Duration::from_millis(1050)).await;
    release.send(()).unwrap();
    tokio::time::timeout(WAIT, async {
        loop {
            let reply = call(&mut another, "preview_helper_start", thirty_third.clone()).await;
            if reply.get("result") == Some(&json!({})) {
                break;
            }
            rejected(reply, "capacity");
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
    })
    .await
    .unwrap();
    assert_eq!(
        tokio::net::TcpStream::connect(address)
            .await
            .unwrap_err()
            .kind(),
        std::io::ErrorKind::ConnectionRefused
    );
    assert_eq!(
        call(&mut normal, "ping", Value::Null).await["result"],
        json!({"pong":true})
    );
    drop(controllers);
    drop(another);
    link.stop();
    let _ = wire.wait().await;
    a.finish().await;
    b.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn preview_remote_controller_shares_real_probe_capacity_through_listener_retirement() {
    let a = AgentHttpFixture::new().await;
    let b = AgentHttpFixture::new().await;
    let caller = caller(&a);
    let (link, mut wire) = attach(&b).await;
    let pin = a
        .server
        .shared
        .machines
        .get()
        .unwrap()
        .scopes
        .open(&caller, &Epoch::new(id()).unwrap(), link.clone())
        .await
        .unwrap();
    let mut normal = channel(&pin, &caller, &a.server.url(), None).await;
    let local = || {
        json!({
            "workspace_id":a.workspace,"pane_id":a.pane,"run_id":a.run,"view_id":id(),
        })
    };
    let mut controllers = Vec::new();
    let mut held = None;
    for index in 0..16 {
        let (mut controller, _) = screen(&a, &caller).await;
        let own = call(&mut controller, "preview_watch", local()).await;
        let local_probe = call(
            &mut controller,
            "preview_helper_probe",
            json!({"viewer_id":own["result"]["viewer_id"]}),
        )
        .await;
        assert!(local_probe["result"]["origin"].is_string(), "{local_probe}");
        if index == 15 {
            // This physical link has sixteen channels and the B display
            // uses one. The final controller therefore contributes two
            // local probes, so the shared limit can be reached.
            let own = call(&mut controller, "preview_watch", local()).await;
            let local_probe = call(
                &mut controller,
                "preview_helper_probe",
                json!({"viewer_id":own["result"]["viewer_id"]}),
            )
            .await;
            assert!(local_probe["result"]["origin"].is_string(), "{local_probe}");
            controllers.push(controller);
            break;
        }

        let remote = json!({
            "machine_id":pin.machine(),"scope_id":pin.id(),
            "connection_id":pin.connection(),"view_id":id(),
        });
        let binding = call(
            &mut controller,
            "preview_helper_bind",
            json!({"remote":remote}),
        )
        .await;
        let watch = json!({
            "workspace_id":b.workspace,"pane_id":b.pane,"run_id":b.run,
            "view_id":remote["view_id"],
        });
        let mut adoption = watch.clone();
        adoption["binding"] = binding["result"]["binding"].clone();
        let watched = call(&mut normal, "preview_watch", adoption).await;
        let viewer: Uuid = watched["result"]["viewer_id"]
            .as_str()
            .unwrap_or_else(|| panic!("watch: {watched}"))
            .parse()
            .unwrap();
        let retiring = (index == 0).then(|| {
            let (reached, observed) = tokio::sync::oneshot::channel();
            let (release, resume) = tokio::sync::oneshot::channel();
            a.server.shared.preview_controller.pause_probe_listener(
                viewer,
                sodashitsu_preview_helper::test_support::ListenerPause {
                    reached,
                    release: resume,
                },
            );
            (observed, release)
        });
        let probed = call(
            &mut controller,
            "preview_helper_probe",
            json!({"remote":remote,"viewer_id":viewer}),
        )
        .await;
        let origin = probed["result"]["origin"]
            .as_str()
            .unwrap_or_else(|| panic!("probe: {probed}"));
        if let Some((observed, release)) = retiring {
            let port: u16 = origin.rsplit_once(':').unwrap().1.parse().unwrap();
            let mut end = watch;
            end["expected_viewer"] = json!(viewer);
            let extra = call(&mut controller, "preview_watch", local()).await;
            let third = json!({"viewer_id":extra["result"]["viewer_id"]});
            rejected(
                call(&mut controller, "preview_helper_probe", third.clone()).await,
                "capacity",
            );
            held = Some((end, observed, release, port, third));
        }
        controllers.push(controller);
    }

    let (mut another, _) = screen(&a, &caller).await;
    let extra = call(&mut another, "preview_watch", local()).await;
    let thirty_third = json!({"viewer_id":extra["result"]["viewer_id"]});
    rejected(
        call(&mut another, "preview_helper_probe", thirty_third.clone()).await,
        "capacity",
    );
    let (end, observed, release, port, third) = held.unwrap();
    assert_eq!(
        call(&mut normal, "preview_unwatch", end).await["result"]["removed"],
        true
    );
    tokio::time::timeout(WAIT, observed).await.unwrap().unwrap();
    let address = (std::net::Ipv4Addr::LOCALHOST, port);
    assert!(tokio::net::TcpStream::connect(address).await.is_ok());
    rejected(
        call(&mut another, "preview_helper_probe", thirty_third.clone()).await,
        "capacity",
    );
    rejected(
        call(&mut controllers[0], "preview_helper_probe", third).await,
        "capacity",
    );
    release.send(()).unwrap();
    let available = tokio::time::timeout(WAIT, async {
        loop {
            let probed = call(&mut another, "preview_helper_probe", thirty_third.clone()).await;
            if probed["error"]["code"] != "capacity" {
                break probed;
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
    })
    .await
    .unwrap();
    assert!(available["result"]["origin"].is_string(), "{available}");
    assert_eq!(
        tokio::net::TcpStream::connect(address)
            .await
            .unwrap_err()
            .kind(),
        std::io::ErrorKind::ConnectionRefused
    );
    drop(controllers);
    drop(another);
    link.stop();
    let _ = wire.wait().await;
    a.finish().await;
    b.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn preview_remote_controller_suppresses_queued_start_on_run_owner_or_link_loss() {
    for (end, before_b_attach) in [
        ("run", false),
        ("logout", false),
        ("owner", false),
        ("link", false),
        ("run", true),
    ] {
        let a = AgentHttpFixture::new().await;
        let b = AgentHttpFixture::new().await;
        let caller = caller(&a);
        let (link, mut wire) = attach(&b).await;
        let a_service = &a.server.shared.machines.get().unwrap();
        let pin = a_service
            .scopes
            .open(&caller, &Epoch::new(id()).unwrap(), link.clone())
            .await
            .unwrap();
        let mut normal = channel(&pin, &caller, &a.server.url(), None).await;
        let (mut operator, _) = screen(&a, &caller).await;
        let (mut peer, b_authority) = screen(&b, &super::caller(&b)).await;
        let view = id();
        let remote = json!({
            "machine_id":pin.machine(),"scope_id":pin.id(),
            "connection_id":pin.connection(),"view_id":view,
        });
        let issued = call(
            &mut operator,
            "preview_helper_bind",
            json!({"remote":remote}),
        )
        .await;
        let watching = json!({
            "workspace_id":b.workspace,"pane_id":b.pane,"run_id":b.run,
            "view_id":view,"binding":issued["result"]["binding"],
        });
        let watched = call(&mut normal, "preview_watch", watching.clone()).await;
        let viewer = watched["result"]["viewer_id"]
            .as_str()
            .unwrap_or_else(|| panic!("watch: {watched}"))
            .parse::<Uuid>()
            .unwrap();
        let request = 42;
        let (physical, release_write) = if before_b_attach {
            b.server
                .shared
                .preview_controller
                .pause_remote_attach(viewer)
        } else {
            a.server.shared.preview_controller.pause_write(request)
        };
        let retirement = (end == "run" && !before_b_attach).then(|| {
            a.server
                .shared
                .preview_controller
                .pause_remote_retirement(viewer)
        });
        operator
            .send(Message::Text(
                json!({
                    "id":request, "method":"preview_helper_start",
                    "params":{"remote":remote,"viewer_id":viewer},
                })
                .to_string()
                .into(),
            ))
            .await
            .unwrap();
        tokio::time::timeout(WAIT, physical).await.unwrap().unwrap();

        match end {
            "run" => {
                let response = b
                    .client
                    .post(format!("{}/api/v1/panes/{}/stop", b.server.url(), b.pane))
                    .header("cookie", &b.cookie)
                    .header("soda-connection-id", b_authority.id().to_string())
                    .header("soda-run-id", b.run.to_string())
                    .send()
                    .await
                    .unwrap();
                assert!(response.status().is_success(), "{}", response.status());
            }
            "logout" => {
                let response = a
                    .client
                    .post(format!("{}/api/v1/logout", a.server.url()))
                    .header("cookie", &a.cookie)
                    .send()
                    .await
                    .unwrap();
                assert!(response.status().is_success(), "{}", response.status());
            }
            "owner" => operator.send(Message::Close(None)).await.unwrap(),
            "link" => {
                link.stop();
                ended(&mut normal).await;
            }
            _ => unreachable!(),
        }
        let release_retirement = if let Some((observed, release)) = retirement {
            tokio::time::timeout(WAIT, observed).await.unwrap().unwrap();
            Some(release)
        } else {
            None
        };
        if end == "owner" || before_b_attach {
            // A Close interrupts the A send, while B run loss cancels its attach.
            without_start_success(&mut operator, request, end).await;
            let _ = release_write.send(());
        } else {
            let _ = release_write.send(());
            without_start_success(&mut operator, request, end).await;
        }
        if let Some(release) = release_retirement {
            release.send(()).unwrap();
        }
        if end == "owner" {
            tokio::time::timeout(WAIT, async {
                while call(&mut normal, "preview_watch", watching.clone()).await["result"]["helper_connected"] != false {
                    tokio::time::sleep(Duration::from_millis(100)).await;
                }
            }).await.unwrap();
        }
        assert_eq!(
            call(&mut peer, "ping", Value::Null).await["result"],
            json!({"pong":true})
        );
        link.stop();
        let _ = wire.wait().await;
        a.finish().await;
        b.finish().await;
    }
}

async fn without_start_success<Io: tokio::io::AsyncRead + tokio::io::AsyncWrite + Unpin>(
    controller: &mut WebSocketStream<Io>,
    request: u32,
    stage: &str,
) {
    tokio::time::timeout(WAIT, async {
        loop {
            match controller.next().await {
                Some(Ok(Message::Text(text))) => {
                    let frame: Value = serde_json::from_str(&text).unwrap();
                    if frame["id"] == request {
                        assert!(frame.get("result").is_none(), "{stage}: {frame}");
                        break;
                    }
                }
                None | Some(Err(_) | Ok(Message::Close(_))) => break,
                _ => {}
            }
        }
    })
    .await
    .unwrap_or_else(|_| panic!("retirement reached no terminal event: {stage}"));
}
