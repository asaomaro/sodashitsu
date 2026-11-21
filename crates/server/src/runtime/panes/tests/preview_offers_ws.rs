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
