use super::{
    pane_question_ws::{Socket, another_cookie},
    transfer_ws::logout,
    *,
};
use crate::runtime::panes::PreviewTestPoint;
use sodashitsu_protocol::web_preview::{
    helper::ATTACH,
    preparations::{CANCEL, PREPARE, WORK},
};
use std::time::Duration;
use tokio::time::timeout;

const WAIT: Duration = Duration::from_secs(3);

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn preview_preparations_ws_close_before_commit_and_revoke_after_commit() {
    let f = AgentHttpFixture::new().await;
    let shared = &f.server.shared;
    let owner_cookie = another_cookie(&f).await;
    let mut viewer = Socket::open(&f, &f.cookie).await;
    let mut helper = Socket::open(&f, &f.cookie).await;
    let pane = json!({"workspace_id":f.workspace,"pane_id":f.pane,"run_id":f.run});
    let port = if f.server.address().port() == 5173 {
        5174
    } else {
        5173
    };
    let mut register = pane.clone();
    register["name"] = json!("still offline");
    register["port"] = json!(port);
    let registered = viewer.call("preview_register", Some(register)).await;
    let app = &registered["result"]["app"];
    assert!(app["id"].is_string(), "{registered}");
    let mut watch = pane.clone();
    watch["view_id"] = json!(Uuid::new_v4());
    let watched = viewer.call("preview_watch", Some(watch)).await;
    let viewer_id = &watched["result"]["viewer_id"];
    let attached = helper
        .call(ATTACH, Some(json!({"viewer_id":viewer_id})))
        .await;
    let helper_id = &attached["result"]["helper_id"];
    assert!(helper_id.is_string(), "{attached}");
    let lease = json!({"viewer_id":viewer_id,"helper_id":helper_id});
    let mut request = pane;
    request["id"] = app["id"].clone();
    request["expected_generation"] = app["generation"].clone();

    let mut original = Socket::open(&f, &owner_cookie).await;
    let mut stale = request.clone();
    stale["run_id"] = json!(Uuid::new_v4());
    assert_eq!(
        original.call(PREPARE, Some(stale.clone())).await["error"],
        json!({"code":"preview_changed"}),
    );
    stale["workspace_id"] = json!(Uuid::new_v4());
    assert_eq!(
        original.call(PREPARE, Some(stale)).await["error"],
        json!({"code":"preview_not_found"}),
    );
    let before = shared.panes.preview_fixture(PreviewTestPoint::BeforeCommit);
    let id = original.send_call(PREPARE, Some(request.clone())).await;
    timeout(WAIT, before.ready.notified()).await.unwrap();
    let closing = shared.questions.gate_screen_close();
    original.send_close().await;
    timeout(WAIT, closing.entered.notified()).await.unwrap();
    assert!(before.admission.get().unwrap().lock_open().is_none());
    before.resume.notify_one();
    assert_eq!(
        helper.call(WORK, Some(lease.clone())).await["result"],
        json!({"job":null}),
    );
    closing.resume.notify_one();
    original.closed_without_reply(id).await;

    let mut owner = Socket::open(&f, &owner_cookie).await;
    let after = shared
        .panes
        .preview_fixture(PreviewTestPoint::BeforePublication);
    let id = owner.send_call(PREPARE, Some(request.clone())).await;
    timeout(WAIT, after.ready.notified()).await.unwrap();
    let work = helper.call(WORK, Some(lease.clone())).await;
    let request_id = work["result"]["job"]["request_id"].clone();
    assert!(request_id.is_string(), "{work}");
    assert_eq!(work["result"]["job"]["app"], *app);
    assert_eq!(
        helper.call(WORK, Some(lease.clone())).await["result"],
        json!({"job":null}),
    );
    assert_eq!(
        viewer
            .call(CANCEL, Some(json!({"request_id":request_id})))
            .await["result"],
        json!({"removed":false}),
    );
    logout(&f, &owner_cookie).await;
    after.resume.notify_one();
    owner.closed_without_reply(id).await;

    let mut requester = Socket::open(&f, &f.cookie).await;
    let prepared = requester.call(PREPARE, Some(request.clone())).await;
    let lost_id = &prepared["result"]["request_id"];
    assert!(lost_id.is_string(), "{prepared}");
    let output = shared
        .panes
        .preview_fixture(PreviewTestPoint::BeforePublication);
    let lost_response = helper.send_call(WORK, Some(lease.clone())).await;
    timeout(WAIT, output.ready.notified()).await.unwrap();
    output
        .suppress_response
        .store(true, std::sync::atomic::Ordering::Release);
    let next_response = helper.send_call(WORK, Some(lease.clone())).await;
    output.resume.notify_one();
    timeout(WAIT, async {
        loop {
            let frame = helper.value().await;
            assert_ne!(
                frame["id"], lost_response,
                "received suppressed response: {frame}"
            );
            if frame["id"] == next_response {
                assert_eq!(frame["result"], json!({"job":null}));
                break;
            }
        }
    })
    .await
    .unwrap();

    let prepared = requester.call(PREPARE, Some(request.clone())).await;
    let fresh_id = &prepared["result"]["request_id"];
    assert!(fresh_id.is_string() && fresh_id != lost_id, "{prepared}");
    assert_eq!(
        helper.call(WORK, Some(lease.clone())).await["result"],
        json!({"job":{"request_id":fresh_id,"app":app}}),
    );

    let prepared = requester.call(PREPARE, Some(request)).await;
    let id = prepared["result"]["request_id"].clone();
    assert!(id.is_string() && id != request_id, "{prepared}");
    let picked_up = shared
        .panes
        .preview_fixture(PreviewTestPoint::BeforePublication);
    let work_call = helper.send_call(WORK, Some(lease)).await;
    timeout(WAIT, picked_up.ready.notified()).await.unwrap();
    assert_eq!(
        requester.call(CANCEL, Some(json!({"request_id":id}))).await["result"],
        json!({"removed":true}),
    );
    picked_up.resume.notify_one();
    helper.closed_without_reply(work_call).await;
    let mut replacement = Socket::open(&f, &f.cookie).await;
    let ready = replacement
        .call(ATTACH, Some(json!({"viewer_id":viewer_id})))
        .await;
    let replacement_id = &ready["result"]["helper_id"];
    assert!(
        replacement_id.is_string() && replacement_id != helper_id,
        "{ready}"
    );
    let replacement_lease = json!({"viewer_id":viewer_id,"helper_id":replacement_id});
    assert_eq!(
        replacement.call(WORK, Some(replacement_lease)).await["result"],
        json!({"job":null}),
    );
    replacement.close().await;
    requester.close().await;
    viewer.close().await;
    f.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn preview_preparations_ws_rechecks_generation_viewer_and_helper_before_sending() {
    enum Retire {
        Generation,
        Viewer,
        Helper,
    }

    let f = AgentHttpFixture::new().await;
    let shared = &f.server.shared;
    let mut survivor = Socket::open(&f, &f.cookie).await;
    let mut survivor_helper = Socket::open(&f, &f.cookie).await;
    let pane = json!({"workspace_id":f.workspace,"pane_id":f.pane,"run_id":f.run});
    let port = if f.server.address().port() == 5173 {
        5174
    } else {
        5173
    };
    let registration = |name: &str| {
        let mut registration = pane.clone();
        registration["name"] = json!(name);
        registration["port"] = json!(port);
        registration
    };
    let watch = || {
        let mut watch = pane.clone();
        watch["view_id"] = json!(Uuid::new_v4());
        watch
    };
    let request = |app: &Value, viewer_id: &Value| {
        let mut request = pane.clone();
        request["id"] = app["id"].clone();
        request["expected_generation"] = app["generation"].clone();
        request["viewer_id"] = viewer_id.clone();
        request
    };
    let survivor_scope = watch();
    let ready = survivor.call("preview_watch", Some(survivor_scope)).await;
    let survivor_view = &ready["result"]["viewer_id"];
    let ready = survivor_helper
        .call(ATTACH, Some(json!({"viewer_id":survivor_view})))
        .await;
    let survivor_lease =
        json!({"viewer_id":survivor_view,"helper_id":ready["result"]["helper_id"]});
    let survivor_app = survivor
        .call("preview_register", Some(registration("surviving app")))
        .await;
    let survivor_app = &survivor_app["result"]["app"];
    let mut candidate = survivor
        .call("preview_register", Some(registration("retiring app")))
        .await["result"]["app"]
        .clone();

    for kind in [Retire::Generation, Retire::Viewer, Retire::Helper] {
        let mut requester = Socket::open(&f, &f.cookie).await;
        let mut viewer = Socket::open(&f, &f.cookie).await;
        let mut helper = Socket::open(&f, &f.cookie).await;
        let scope = watch();
        let watched = viewer.call("preview_watch", Some(scope.clone())).await;
        let viewer_id = &watched["result"]["viewer_id"];
        let attached = helper
            .call(ATTACH, Some(json!({"viewer_id":viewer_id})))
            .await;
        assert!(attached["result"]["helper_id"].is_string(), "{attached}");

        let unaffected = survivor
            .call(PREPARE, Some(request(survivor_app, survivor_view)))
            .await;
        let unaffected = &unaffected["result"]["request_id"];
        assert!(unaffected.is_string());
        let output = shared
            .panes
            .preview_fixture(PreviewTestPoint::BeforePublication);
        let pending = requester
            .send_call(PREPARE, Some(request(&candidate, viewer_id)))
            .await;
        timeout(WAIT, output.ready.notified()).await.unwrap();
        let closing_helper = match kind {
            Retire::Generation => {
                let mut update = registration("retiring app");
                update["replace"] = json!(true);
                let reply = survivor.call("preview_register", Some(update)).await;
                let next = &reply["result"]["app"];
                assert_eq!(next["id"], candidate["id"]);
                assert_ne!(next["generation"], candidate["generation"]);
                candidate = next.clone();
                None
            }
            Retire::Viewer => {
                let reply = viewer.call("preview_unwatch", Some(scope)).await;
                assert_eq!(reply["result"], json!({"removed":true}));
                None
            }
            Retire::Helper => {
                let closing = shared.questions.gate_screen_close();
                helper.send_close().await;
                timeout(WAIT, closing.entered.notified()).await.unwrap();
                Some(closing)
            }
        };
        output.resume.notify_one();
        requester.closed_without_reply(pending).await;
        assert_eq!(
            survivor_helper
                .call(WORK, Some(survivor_lease.clone()))
                .await["result"],
            json!({"job":{"request_id":unaffected,"app":survivor_app}}),
        );
        if let Some(closing) = closing_helper {
            closing.resume.notify_one();
            helper.closed_without(|_| false).await;
        } else {
            helper.close().await;
        }
        viewer.close().await;
    }
    survivor_helper.close().await;
    survivor.close().await;
    f.finish().await;
}
