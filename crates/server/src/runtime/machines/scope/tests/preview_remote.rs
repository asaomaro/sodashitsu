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

async fn receive(wire: &mut Wire) -> Value {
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

async fn call(wire: &mut Wire, method: &str, params: Value) -> Value {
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
