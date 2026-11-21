use super::{
    pane_question_ws::{Socket, another_cookie},
    transfer_ws::logout,
    *,
};
use crate::runtime::panes::PreviewTestPoint;
use std::time::Duration;
use tokio::time::timeout;

const WAIT: Duration = Duration::from_secs(3);

pub(super) struct Wire {
    pub(super) f: AgentHttpFixture,
    pub(super) owner: Socket,
    pub(super) viewer: Socket,
    pub(super) helper: Socket,
    pub(super) owner_cookie: String,
    pub(super) viewer_cookie: String,
    pub(super) helper_cookie: String,
    pub(super) register: Value,
    pub(super) watch: Value,
    pub(super) request_id: Value,
    pub(super) view: Value,
    endpoint: Value,
    pub(super) lease: Value,
}

impl Wire {
    pub(super) async fn another_offer(&mut self) -> Value {
        let target =
            json!({"workspace_id":self.f.workspace,"pane_id":self.f.pane,"run_id":self.f.run});
        let listed = self.owner.call("preview_list", Some(target.clone())).await;
        let app = &listed["result"]["apps"][0];
        let mut prepare = target;
        prepare["id"] = app["id"].clone();
        prepare["expected_generation"] = app["generation"].clone();
        prepare["viewer_id"] = self.lease["viewer_id"].clone();
        let reply = self.owner.call("preview_prepare", Some(prepare)).await;
        assert!(reply["result"]["request_id"].is_string(), "{reply}");
        let view = self.publish_next().await;
        assert_eq!(view["request_id"], reply["result"]["request_id"]);
        view
    }

    async fn publish_next(&mut self) -> Value {
        let reply = self
            .helper
            .call("preview_helper_work", Some(self.lease.clone()))
            .await;
        let request = reply["result"]["job"]["request_id"].clone();
        assert!(request.is_string(), "{reply}");
        let mut endpoint = self.endpoint.clone();
        endpoint["request_id"] = request.clone();
        endpoint["viewer_id"] = self.lease["viewer_id"].clone();
        endpoint["helper_id"] = self.lease["helper_id"].clone();
        assert_eq!(
            self.helper
                .call("preview_helper_ready", Some(endpoint))
                .await["result"],
            json!({"ready":true})
        );
        json!({"viewer_id":self.lease["viewer_id"],"request_id":request})
    }

    async fn new() -> Self {
        let f = AgentHttpFixture::new().await;
        let port = if f.server.address().port() == 5173 {
            5174
        } else {
            5173
        };
        Self::for_port(f, port).await
    }

    pub(super) async fn for_port(f: AgentHttpFixture, port: u16) -> Self {
        let owner_cookie = another_cookie(&f).await;
        let viewer_cookie = another_cookie(&f).await;
        let helper_cookie = another_cookie(&f).await;
        let mut owner = Socket::open(&f, &owner_cookie).await;
        let mut viewer = Socket::open(&f, &viewer_cookie).await;
        let mut helper = Socket::open(&f, &helper_cookie).await;
        let target = json!({"workspace_id":f.workspace,"pane_id":f.pane,"run_id":f.run});
        let mut register = target.clone();
        register["name"] = json!("wire offer");
        register["port"] = json!(port);
        let registration = owner.call("preview_register", Some(register.clone())).await;
        let app = &registration["result"]["app"];
        let mut watch = target.clone();
        watch["view_id"] = json!(Uuid::new_v4());
        let watched = viewer.call("preview_watch", Some(watch.clone())).await;
        let viewer_id = &watched["result"]["viewer_id"];
        let attach = helper
            .call(
                "preview_helper_attach",
                Some(json!({"viewer_id":viewer_id})),
            )
            .await;
        let helper_id = &attach["result"]["helper_id"];
        assert!(helper_id.is_string(), "{attach}");
        let mut prepare = target;
        prepare["id"] = app["id"].clone();
        prepare["expected_generation"] = app["generation"].clone();
        prepare["viewer_id"] = viewer_id.clone();
        let prepared = owner.call("preview_prepare", Some(prepare)).await;
        let request_id = prepared["result"]["request_id"].clone();
        assert!(request_id.is_string(), "{prepared}");
        let lease = json!({"viewer_id":viewer_id,"helper_id":helper_id});
        assert_eq!(
            helper
                .call("preview_helper_work", Some(lease.clone()))
                .await["result"],
            json!({"job":{"request_id":request_id,"app":app}}),
        );
        let origin = "http://p0123456789abcdef0123456789abcdef.localhost:54000";
        let endpoint = json!({
            "request_id":request_id, "origin":origin,
            "url":format!("{origin}/.soda-preview/bootstrap#{}", "c".repeat(43)),
            "expires_at_ms":agents::now().unwrap()+45_000
        });
        let mut ready = endpoint.clone();
        ready["viewer_id"] = viewer_id.clone();
        ready["helper_id"] = helper_id.clone();
        let reply = helper.call("preview_helper_ready", Some(ready)).await;
        assert_eq!(reply["result"], json!({"ready":true}), "{reply}");
        let view = json!({"viewer_id":viewer_id,"request_id":request_id});
        Self {
            f,
            owner,
            viewer,
            helper,
            owner_cookie,
            viewer_cookie,
            helper_cookie,
            register,
            watch,
            request_id,
            view,
            endpoint,
            lease,
        }
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn preview_offers_ws_withholds_the_bootstrap_when_any_current_authority_retires() {
    enum Retire {
        Owner,
        Viewer,
        Helper,
        Generation,
    }
    for retire in [
        Retire::Owner,
        Retire::Viewer,
        Retire::Helper,
        Retire::Generation,
    ] {
        let Wire {
            f,
            mut owner,
            mut viewer,
            helper,
            owner_cookie,
            viewer_cookie,
            helper_cookie,
            mut register,
            view,
            endpoint,
            ..
        } = Wire::new().await;
        let mut other = Socket::open(&f, &viewer_cookie).await;
        for method in [
            "preview_offer_get",
            "preview_view_accept",
            "preview_view_close",
        ] {
            let reply = other.call(method, Some(view.clone())).await;
            assert_eq!(
                reply["error"],
                json!({"code":"preview_not_found"}),
                "{reply}"
            );
            assert!(reply.get("result").is_none(), "{reply}");
        }
        assert_eq!(
            viewer.call("preview_offer_get", Some(view.clone())).await["result"],
            endpoint,
        );
        other.close().await;
        let gate = f
            .server
            .shared
            .panes
            .preview_fixture(PreviewTestPoint::BeforePublication);
        let pending = viewer.send_call("preview_offer_get", Some(view)).await;
        timeout(WAIT, gate.ready.notified()).await.unwrap();
        match retire {
            Retire::Owner => logout(&f, &owner_cookie).await,
            Retire::Viewer => logout(&f, &viewer_cookie).await,
            Retire::Helper => logout(&f, &helper_cookie).await,
            Retire::Generation => {
                register["replace"] = json!(true);
                let replacement = owner.call("preview_register", Some(register)).await;
                assert!(
                    replacement["result"]["app"]["generation"].is_string(),
                    "{replacement}"
                );
            }
        }
        gate.resume.notify_one();
        viewer.closed_without_reply(pending).await;
        drop(owner);
        drop(helper);
        f.finish().await;
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn preview_offers_ws_acceptance_survives_requester_logout_before_ack_egress() {
    let Wire {
        f,
        owner,
        mut viewer,
        helper,
        owner_cookie,
        request_id,
        view,
        endpoint,
        watch,
        ..
    } = Wire::new().await;
    assert_eq!(
        viewer.call("preview_offer_get", Some(view.clone())).await["result"],
        endpoint,
    );
    let gate = f
        .server
        .shared
        .panes
        .preview_fixture(PreviewTestPoint::BeforePublication);
    let pending = viewer
        .send_call("preview_view_accept", Some(view.clone()))
        .await;
    timeout(WAIT, gate.ready.notified()).await.unwrap();
    logout(&f, &owner_cookie).await;
    gate.resume.notify_one();
    assert_eq!(
        viewer.reply(pending).await["result"],
        json!({"request_id":request_id,"status":"view_opened"}),
    );
    assert_eq!(
        viewer.call("preview_offer_get", Some(view.clone())).await["result"],
        endpoint,
    );
    let caller = viewer
        .call(
            "preview_view_status",
            Some(json!({"request_id":request_id})),
        )
        .await;
    assert_eq!(caller["error"], json!({"code":"preview_not_found"}));
    let closed = viewer.call("preview_view_close", Some(view.clone())).await;
    assert_eq!(closed["result"], json!({"removed":true}), "{closed}");
    assert_eq!(
        viewer.call("preview_offer_get", Some(view)).await["error"],
        json!({"code":"preview_not_found"}),
    );
    assert_eq!(
        viewer.call("preview_unwatch", Some(watch)).await["result"],
        json!({"removed":true}),
    );
    viewer.close().await;
    helper.close().await;
    drop(owner);
    f.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn preview_helper_active_is_scoped_to_the_attached_socket_and_current_offer() {
    let Wire {
        f,
        mut owner,
        mut viewer,
        mut helper,
        request_id,
        view,
        watch,
        lease,
        helper_cookie,
        ..
    } = Wire::new().await;
    let lookup = "preview_helper_active";
    let mut impostor = Socket::open(&f, &helper_cookie).await;
    for denied in [
        impostor.call(lookup, Some(lease.clone())).await,
        viewer.call(lookup, Some(lease.clone())).await,
        owner.call(lookup, Some(lease.clone())).await,
    ] {
        assert_eq!(denied["error"], json!({"code":"preview_not_found"}));
        assert!(denied.get("result").is_none());
    }
    let mut invalid = lease.clone();
    invalid["request_id"] = request_id.clone();
    assert_eq!(
        helper.call(lookup, Some(invalid)).await["error"],
        json!({"code":"invalid_request"})
    );
    assert_eq!(
        helper.call(lookup, Some(lease.clone())).await["result"],
        json!({"active":[request_id]}),
    );
    assert_eq!(
        viewer.call("preview_view_accept", Some(view.clone())).await["result"]["status"],
        "view_opened"
    );
    owner.close().await;
    assert_eq!(
        helper.call(lookup, Some(lease.clone())).await["result"],
        json!({"active":[request_id]}),
    );
    assert_eq!(
        viewer.call("preview_view_close", Some(view)).await["result"],
        json!({"removed":true})
    );
    assert_eq!(
        helper.call(lookup, Some(lease.clone())).await["result"],
        json!({"active":[]})
    );
    assert_eq!(
        helper.call("preview_helper_renew", Some(lease)).await["result"]["helper_id"].is_string(),
        true
    );
    assert_eq!(
        viewer.call("preview_unwatch", Some(watch)).await["result"],
        json!({"removed":true})
    );
    impostor.close().await;
    viewer.close().await;
    helper.close().await;
    f.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn preview_helper_active_withholds_a_stale_candidate_at_publication() {
    let Wire {
        f,
        mut owner,
        viewer,
        mut helper,
        mut register,
        request_id,
        lease,
        ..
    } = Wire::new().await;
    assert_eq!(
        helper
            .call("preview_helper_active", Some(lease.clone()))
            .await["result"],
        json!({"active":[request_id]}),
    );
    let gate = f
        .server
        .shared
        .panes
        .preview_fixture(PreviewTestPoint::BeforePublication);
    let pending = helper
        .send_call("preview_helper_active", Some(lease.clone()))
        .await;
    timeout(WAIT, gate.ready.notified()).await.unwrap();
    register["replace"] = json!(true);
    assert!(
        owner.call("preview_register", Some(register)).await["result"]["app"]["generation"]
            .is_string()
    );
    gate.resume.notify_one();
    let denied = helper.reply(pending).await;
    assert_eq!(denied["error"], json!({"code":"preview_changed"}));
    assert!(denied.get("result").is_none());
    assert_eq!(
        helper.call("preview_helper_active", Some(lease)).await["result"],
        json!({"active":[]})
    );
    helper.close().await;
    viewer.close().await;
    owner.close().await;
    f.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn preview_readiness_keeps_one_expected_navigation_on_the_current_view_and_helper() {
    let Wire {
        f,
        mut owner,
        mut viewer,
        mut helper,
        request_id,
        view,
        lease,
        helper_cookie,
        ..
    } = Wire::new().await;
    let navigation_id = Uuid::new_v4();
    let other_id = Uuid::new_v4();
    let expected = json!({
        "viewer_id":view["viewer_id"], "request_id":request_id, "navigation_id":navigation_id,
    });
    let mut report = expected.clone();
    report["helper_id"] = lease["helper_id"].clone();
    let read = "preview_view_readiness";
    let record = "preview_helper_readiness";
    let denied = json!({"code":"preview_not_found"});
    assert_eq!(
        helper.call(record, Some(report.clone())).await["error"],
        denied
    );
    assert_eq!(
        owner.call(read, Some(expected.clone())).await["error"],
        denied
    );
    assert_eq!(
        viewer.call(read, Some(expected.clone())).await["result"],
        json!({"read":false})
    );
    assert_eq!(
        viewer.call("preview_view_accept", Some(view.clone())).await["error"],
        denied
    );
    let mut wrong = report.clone();
    wrong["navigation_id"] = json!(other_id);
    assert_eq!(helper.call(record, Some(wrong)).await["error"], denied);
    let mut other = Socket::open(&f, &helper_cookie).await;
    assert_eq!(
        other.call(record, Some(report.clone())).await["error"],
        denied
    );
    let mut wrong_view = expected.clone();
    wrong_view["navigation_id"] = json!(other_id);
    assert_eq!(viewer.call(read, Some(wrong_view)).await["error"], denied);
    assert_eq!(
        viewer.call(read, Some(expected.clone())).await["result"],
        json!({"read":false})
    );
    assert_eq!(
        helper.call(record, Some(report.clone())).await["result"],
        json!({"recorded":true})
    );
    assert_eq!(
        helper.call(record, Some(report)).await["result"],
        json!({"recorded":true})
    );
    assert_eq!(
        viewer.call(read, Some(expected)).await["result"],
        json!({"read":true})
    );
    assert_eq!(
        viewer.call("preview_view_accept", Some(view)).await["result"]["status"],
        "view_opened"
    );
    other.close().await;
    helper.close().await;
    viewer.close().await;
    owner.close().await;
    f.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn preview_readiness_loses_an_old_physical_reply_when_the_offer_is_replaced() {
    let Wire {
        f,
        mut owner,
        mut viewer,
        mut helper,
        view,
        lease,
        mut register,
        ..
    } = Wire::new().await;
    let mut expected = view.clone();
    expected["navigation_id"] = json!(Uuid::new_v4());
    let mut report = expected.clone();
    report["helper_id"] = lease["helper_id"].clone();
    assert_eq!(
        viewer
            .call("preview_view_readiness", Some(expected.clone()))
            .await["result"],
        json!({"read":false}),
    );
    assert_eq!(
        helper.call("preview_helper_readiness", Some(report)).await["result"],
        json!({"recorded":true}),
    );
    let gate = f
        .server
        .shared
        .panes
        .preview_fixture(PreviewTestPoint::BeforePublication);
    let pending = viewer
        .send_call("preview_view_readiness", Some(expected))
        .await;
    timeout(WAIT, gate.ready.notified()).await.unwrap();
    register["replace"] = json!(true);
    assert!(
        owner.call("preview_register", Some(register)).await["result"]["app"]["generation"]
            .is_string()
    );
    gate.resume.notify_one();
    viewer.closed_without_reply(pending).await;
    helper.close().await;
    owner.close().await;
    f.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn pane_preview_open_transfers_ownership_only_after_the_matching_navigation() {
    pane_preview_open_receipt(true).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn pane_preview_open_timeout_waits_for_an_admitted_acceptance() {
    pane_preview_open_receipt(false).await;
}

async fn pane_preview_open_receipt(stale_proof: bool) {
    use crate::runtime::{lifecycle::RunSendGate, pane_invocation::Authenticated};
    use sodashitsu_protocol::{
        pane_invocation,
        web_preview::{Failure, Selection, pane_open},
    };
    use std::{sync::Arc, time::Instant};

    let Wire {
        f,
        mut owner,
        mut viewer,
        mut helper,
        lease,
        request_id: other,
        endpoint,
        ..
    } = Wire::new().await;
    let target = json!({"workspace_id":f.workspace,"pane_id":f.pane,"run_id":f.run});
    let listed = owner.call("preview_list", Some(target)).await;
    let app = listed["result"]["apps"][0].clone();
    let id = |value: &Value| value.as_str().unwrap().parse::<Uuid>().unwrap();
    let args = pane_open::Request {
        app: Selection {
            id: id(&app["id"]),
            expected_generation: id(&app["generation"]),
        },
        viewer_id: Some(id(&lease["viewer_id"])),
    };
    let open = |request| async {
        let (_, mut invocation) = child_scope(&f.server, &f.secret(), f.pane).await;
        invocation.operation = pane_invocation::Operation::PreviewOpen(args);
        f.server
            .shared
            .panes
            .preview_open_invocation(
                Authenticated::for_test(invocation, (Instant::now() + WAIT).into()),
                request,
            )
            .await
            .unwrap()
            .unwrap_or_else(|failure| panic!("{}", failure.code()))
    };
    let withdrawn = Arc::new(RunSendGate::default());
    let waiting = open(withdrawn.clone()).await;
    withdrawn.close();
    assert!(matches!(
        timeout(WAIT, waiting.wait()).await.unwrap(),
        Err(Failure::Changed)
    ));
    assert_eq!(
        helper
            .call("preview_helper_work", Some(lease.clone()))
            .await["result"],
        json!({"job":null})
    );

    let caller = Arc::new(RunSendGate::default());
    let mut waiting = open(caller.clone()).await;
    let work = helper
        .call("preview_helper_work", Some(lease.clone()))
        .await;
    assert_eq!(work["result"]["job"]["app"], app);
    let request = work["result"]["job"]["request_id"].clone();
    assert!(request.is_string());
    assert_ne!(request, other);
    let mut ready = endpoint;
    ready["request_id"] = request.clone();
    ready["viewer_id"] = lease["viewer_id"].clone();
    ready["helper_id"] = lease["helper_id"].clone();
    assert_eq!(
        helper.call("preview_helper_ready", Some(ready)).await["result"],
        json!({"ready":true})
    );
    let view = json!({"viewer_id":lease["viewer_id"],"request_id":request});
    assert_eq!(
        viewer.call("preview_view_accept", Some(view.clone())).await["error"]["code"],
        "preview_not_found"
    );
    let mut expected = view.clone();
    expected["navigation_id"] = json!(Uuid::new_v4());
    assert_eq!(
        viewer
            .call("preview_view_readiness", Some(expected.clone()))
            .await["result"],
        json!({"read":false})
    );
    assert_eq!(
        viewer.call("preview_view_accept", Some(view.clone())).await["error"]["code"],
        "preview_not_found"
    );
    let mut wrong = expected.clone();
    wrong["helper_id"] = lease["helper_id"].clone();
    wrong["navigation_id"] = json!(Uuid::new_v4());
    assert_eq!(
        helper.call("preview_helper_readiness", Some(wrong)).await["error"]["code"],
        "preview_not_found"
    );
    assert_eq!(
        viewer.call("preview_view_accept", Some(view.clone())).await["error"]["code"],
        "preview_not_found"
    );
    expected["helper_id"] = lease["helper_id"].clone();
    assert_eq!(
        helper
            .call("preview_helper_readiness", Some(expected))
            .await["result"],
        json!({"recorded":true})
    );
    let accept_request = if stale_proof {
        Some(waiting.pause_before_pending_proof())
    } else {
        None
    };
    let (reply, receipt) = if let Some((checked_unaccepted, resume)) = accept_request {
        let receipt = tokio::spawn(waiting.wait());
        timeout(WAIT, checked_unaccepted).await.unwrap().unwrap();
        let reply = viewer.call("preview_view_accept", Some(view.clone())).await;
        resume.send(()).unwrap();
        (reply, receipt)
    } else {
        let cutoff = Instant::now() + Duration::from_millis(400);
        let (serializing_accept, release) = waiting.pause_acceptance_for_test(cutoff);
        let mut waiter = Box::pin(waiting.wait());
        assert!(futures_util::poll!(&mut waiter).is_pending());
        let mut receipt = tokio::spawn(waiter);
        let accept = viewer
            .send_call("preview_view_accept", Some(view.clone()))
            .await;
        timeout(WAIT, serializing_accept).await.unwrap().unwrap();
        assert!(Instant::now() < cutoff);
        tokio::time::sleep_until((cutoff + Duration::from_millis(50)).into()).await;
        let raced = timeout(Duration::from_millis(100), &mut receipt).await;
        release.send(()).unwrap();
        assert!(
            raced.is_err(),
            "the deadline beat an already admitted acceptance"
        );
        (viewer.reply(accept).await, receipt)
    };
    assert_eq!(
        reply["result"],
        json!({"request_id":request,"status":"view_opened"})
    );
    let receipt = timeout(WAIT, receipt)
        .await
        .unwrap()
        .unwrap()
        .unwrap_or_else(|failure| panic!("{}", failure.code()));
    assert_eq!(receipt.opened.0, id(&request));
    assert_eq!(receipt.publish(|| 12).unwrap(), 12);
    caller.close();
    assert!(
        receipt
            .publish(|| panic!("closed pane received its old receipt"))
            .is_err()
    );
    assert_eq!(
        helper.call("preview_helper_active", Some(lease)).await["result"],
        json!({"active":[other,request]})
    );
    assert_eq!(
        viewer.call("preview_offer_get", Some(view.clone())).await["result"]["request_id"],
        request
    );
    assert_eq!(
        viewer.call("preview_view_close", Some(view)).await["result"],
        json!({"removed":true})
    );
    helper.close().await;
    viewer.close().await;
    owner.close().await;
    f.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn pane_preview_open_cancelled_before_helper_queue_keeps_its_other_view_live() {
    use crate::runtime::{lifecycle::RunSendGate, pane_invocation::Authenticated};
    use sodashitsu_protocol::{
        pane_invocation,
        web_preview::{Failure, pane_open},
    };
    use std::{sync::Arc, time::Instant};

    let Wire {
        f,
        mut owner,
        mut viewer,
        mut helper,
        request_id: other,
        view,
        lease,
        ..
    } = Wire::new().await;
    assert_eq!(
        viewer.call("preview_view_accept", Some(view.clone())).await["result"]["status"],
        "view_opened"
    );
    let target = json!({"workspace_id":f.workspace,"pane_id":f.pane,"run_id":f.run});
    let listed = owner.call("preview_list", Some(target)).await;
    let app = &listed["result"]["apps"][0];
    let args = pane_open::Request::parse(json!({
        "id":app["id"],"expected_generation":app["generation"],"viewer_id":lease["viewer_id"],
    }))
    .unwrap();
    let (_, mut invocation) = child_scope(&f.server, &f.secret(), f.pane).await;
    invocation.operation = pane_invocation::Operation::PreviewOpen(args);
    let caller = Arc::new(RunSendGate::default());
    let panes = &f.server.shared.panes;
    let waiting = panes
        .preview_open_invocation(
            Authenticated::for_test(invocation, (Instant::now() + WAIT).into()),
            caller.clone(),
        )
        .await
        .unwrap()
        .unwrap_or_else(|failure| panic!("{}", failure.code()));

    let gate = panes.preview_fixture(PreviewTestPoint::BeforePublication);
    let issued = helper
        .send_call("preview_helper_work", Some(lease.clone()))
        .await;
    timeout(WAIT, gate.ready.notified()).await.unwrap();
    caller.close();
    gate.resume.notify_one();
    assert_eq!(
        helper.reply(issued).await["error"],
        json!({"code":"preview_changed"})
    );
    assert!(matches!(
        timeout(WAIT, waiting.wait()).await.unwrap(),
        Err(Failure::Changed)
    ));
    assert_eq!(
        helper.call("preview_helper_active", Some(lease)).await["result"],
        json!({"active":[other]})
    );
    assert_eq!(
        viewer.call("preview_offer_get", Some(view)).await["result"]["request_id"],
        other
    );
    helper.close().await;
    viewer.close().await;
    owner.close().await;
    f.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn pane_preview_open_physical_receipt_rechecks_the_live_scope() {
    use sodashitsu_protocol::{pane_invocation, web_preview};
    use tokio::io::AsyncReadExt;

    for point in [
        PreviewTestPoint::BeforePaneOpenPublication,
        PreviewTestPoint::AfterPaneOpenPrefix,
    ] {
        let Wire {
            f,
            mut owner,
            mut viewer,
            mut helper,
            lease,
            request_id: other,
            mut endpoint,
            ..
        } = Wire::new().await;
        let target = json!({"workspace_id":f.workspace,"pane_id":f.pane,"run_id":f.run});
        let listed = owner.call("preview_list", Some(target)).await;
        let app = &listed["result"]["apps"][0];
        let args = web_preview::pane_open::Request::parse(json!({
            "id":app["id"],"expected_generation":app["generation"],"viewer_id":lease["viewer_id"],
        }))
        .unwrap();
        let (address, mut invocation) = child_scope(&f.server, &f.secret(), f.pane).await;
        invocation.operation = pane_invocation::Operation::PreviewOpen(args);
        let gate = f.server.shared.panes.preview_fixture(point);
        let mut peer = send_invocation(&address, &invocation.encode()).await;
        let request = timeout(WAIT, async {
            loop {
                let work = helper
                    .call("preview_helper_work", Some(lease.clone()))
                    .await;
                assert!(work.get("error").is_none(), "{work}");
                if work["result"]["job"]["request_id"].is_string() {
                    assert_eq!(work["result"]["job"]["app"], *app);
                    break work["result"]["job"]["request_id"].clone();
                }
                tokio::time::sleep(Duration::from_millis(80)).await;
            }
        })
        .await
        .unwrap();
        endpoint["request_id"] = request.clone();
        endpoint["helper_id"] = lease["helper_id"].clone();
        endpoint["viewer_id"] = lease["viewer_id"].clone();
        assert_eq!(
            helper.call("preview_helper_ready", Some(endpoint)).await["result"],
            json!({"ready":true})
        );
        let view = json!({"request_id":request,"viewer_id":lease["viewer_id"]});
        let mut read = view.clone();
        read["navigation_id"] = json!(Uuid::new_v4());
        assert_eq!(
            viewer
                .call("preview_view_readiness", Some(read.clone()))
                .await["result"],
            json!({"read":false})
        );
        read["helper_id"] = lease["helper_id"].clone();
        assert_eq!(
            helper.call("preview_helper_readiness", Some(read)).await["result"],
            json!({"recorded":true})
        );
        assert_eq!(
            viewer.call("preview_view_accept", Some(view.clone())).await["result"],
            json!({"request_id":request,"status":"view_opened"})
        );
        timeout(WAIT, gate.ready.notified()).await.unwrap();
        if matches!(point, PreviewTestPoint::BeforePaneOpenPublication) {
            drop(peer);
            gate.resume.notify_one();
            assert_eq!(
                viewer.call("preview_offer_get", Some(view)).await["result"]["request_id"],
                request
            );
            assert_eq!(
                helper.call("preview_helper_active", Some(lease)).await["result"],
                json!({"active":[other,request]})
            );
        } else {
            let expected = web_preview::encode_pane_reply(
                invocation.target,
                Ok(web_preview::Reply::ViewOpened(
                    web_preview::pane_open::Opened(request.as_str().unwrap().parse().unwrap()),
                )),
            )
            .unwrap();
            let mut prefix = vec![0; expected.len() / 2];
            timeout(WAIT, peer.read_exact(&mut prefix))
                .await
                .unwrap()
                .unwrap();
            assert_eq!(prefix, expected[..prefix.len()]);
            assert_eq!(
                viewer.call("preview_view_close", Some(view)).await["result"],
                json!({"removed":true})
            );
            gate.resume.notify_one();
            let mut tail = Vec::new();
            timeout(WAIT, peer.read_to_end(&mut tail))
                .await
                .unwrap()
                .unwrap();
            assert!(
                tail.is_empty(),
                "closed view published the rest of the receipt"
            );
        }
        helper.close().await;
        viewer.close().await;
        owner.close().await;
        f.finish().await;
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn pane_preview_open_waiters_leave_the_short_intake_available_and_release_capacity() {
    use sodashitsu_protocol::{pane_invocation, web_preview};
    use tokio::io::AsyncReadExt;

    let Wire {
        f,
        mut owner,
        mut viewer,
        mut helper,
        lease,
        view,
        ..
    } = Wire::new().await;
    assert_eq!(
        viewer.call("preview_view_close", Some(view)).await["result"],
        json!({"removed":true})
    );
    let target = json!({"workspace_id":f.workspace,"pane_id":f.pane,"run_id":f.run});
    let listed = owner.call("preview_list", Some(target)).await;
    let app = &listed["result"]["apps"][0];
    let args = web_preview::pane_open::Request::parse(json!({
        "id":app["id"],"expected_generation":app["generation"],"viewer_id":lease["viewer_id"],
    }))
    .unwrap();
    let (address, mut invocation) = child_scope(&f.server, &f.secret(), f.pane).await;
    invocation.operation = pane_invocation::Operation::PreviewOpen(args);
    let line = invocation.encode();

    let mut waiting = Vec::new();
    let mut jobs = std::collections::HashSet::new();
    while waiting.len() < 16 {
        waiting.push(send_invocation(&address, &line).await);
        let work = timeout(WAIT, async {
            loop {
                tokio::time::sleep(Duration::from_millis(100)).await;
                let reply = helper
                    .call("preview_helper_work", Some(lease.clone()))
                    .await;
                assert!(reply.get("error").is_none(), "{reply}");
                if let Some(id) = reply["result"]["job"]["request_id"].as_str() {
                    return id.to_owned();
                }
            }
        })
        .await
        .unwrap();
        assert!(jobs.insert(work));
    }

    let mut excess = send_invocation(&address, &line).await;
    let mut rejection = Vec::new();
    timeout(WAIT, excess.read_to_end(&mut rejection))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(
        pane_invocation::Reply::parse(&rejection),
        Some(pane_invocation::Reply::Rejected(
            pane_invocation::Failure::Busy
        ))
    );
    assert_eq!(
        helper
            .call("preview_helper_work", Some(lease.clone()))
            .await["result"],
        json!({"job":null})
    );

    invocation.operation = pane_invocation::Operation::Preview(web_preview::Command::List);
    let mut short = send_invocation(&address, &invocation.encode()).await;
    let mut reply = Vec::new();
    timeout(WAIT, short.read_to_end(&mut reply))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(
        web_preview::parse_pane_reply(&reply, invocation.target)
            .unwrap()
            .unwrap()["apps"][0],
        *app,
    );

    drop(waiting.pop().unwrap());
    timeout(WAIT, async {
        loop {
            let retry = send_invocation(&address, &line).await;
            tokio::time::sleep(Duration::from_millis(100)).await;
            let reply = helper
                .call("preview_helper_work", Some(lease.clone()))
                .await;
            assert!(reply.get("error").is_none(), "{reply}");
            if let Some(id) = reply["result"]["job"]["request_id"].as_str() {
                assert!(jobs.insert(id.to_owned()));
                waiting.push(retry);
                break;
            }
            drop(retry);
        }
    })
    .await
    .unwrap();
    drop(waiting);
    helper.close().await;
    viewer.close().await;
    owner.close().await;
    f.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn pane_preview_close_overlapping_caller_exit_keeps_the_same_viewer_and_helper() {
    use sodashitsu_protocol::{pane_invocation, web_preview};

    let mut wire = Wire::new().await;
    assert_eq!(
        wire.viewer
            .call("preview_view_accept", Some(wire.view.clone()))
            .await["result"]["status"],
        "view_opened"
    );
    let f = &wire.f;
    let target = json!({"workspace_id":f.workspace,"pane_id":f.pane,"run_id":f.run});
    let listed = wire.owner.call("preview_list", Some(target)).await;
    let app = &listed["result"]["apps"][0];
    let args = web_preview::pane_open::Request::parse(json!({
        "id":app["id"],"expected_generation":app["generation"],"viewer_id":wire.lease["viewer_id"],
    }))
    .unwrap();
    let (address, mut invocation) = child_scope(&f.server, &f.secret(), f.pane).await;
    invocation.operation = pane_invocation::Operation::PreviewOpen(args);
    let gate = f
        .server
        .shared
        .panes
        .preview_fixture(PreviewTestPoint::BeforePaneOpenWait);
    let peer = send_invocation(&address, &invocation.encode()).await;
    timeout(WAIT, gate.ready.notified()).await.unwrap();
    let live = gate.admission.get().unwrap().clone();
    let close = gate.pane_close.lock().unwrap().take().unwrap();
    gate.resume.notify_one();
    let view = wire.publish_next().await;
    let closing = wire
        .viewer
        .send_call("preview_view_close", Some(view))
        .await;
    timeout(WAIT, close.reached).await.unwrap().unwrap();
    drop(peer);
    timeout(WAIT, live.ended()).await.unwrap();
    close.resume.send(()).unwrap();
    let rejected = wire.viewer.reply(closing).await;
    assert_eq!(rejected["error"], json!({"code":"preview_not_found"}));
    assert!(rejected.get("result").is_none());
    assert_eq!(
        wire.viewer
            .call("preview_offer_get", Some(wire.view.clone()))
            .await["result"]["request_id"],
        wire.request_id
    );
    assert_eq!(
        wire.helper
            .call("preview_helper_active", Some(wire.lease.clone()))
            .await["result"],
        json!({"active":[wire.request_id]})
    );
    wire.viewer.close().await;
    wire.helper.close().await;
    wire.owner.close().await;
    wire.f.finish().await;
}
