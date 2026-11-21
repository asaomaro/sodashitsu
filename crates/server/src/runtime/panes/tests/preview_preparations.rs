use super::{
    pane_question_ws::{Socket, another_cookie},
    *,
};
use crate::runtime::{
    lifecycle::RunSendGate,
    panes::{PreviewPreparationJob, PreviewPreparationResult},
};
use sodashitsu_protocol::web_preview::{
    Failure as PreviewFailure, Selection, Target, helper,
    preparations::{Prepare, Reply as PreparationReply, Request},
};
use std::{
    sync::Arc,
    time::{Duration, Instant},
};

pub(super) async fn run(
    f: &AgentHttpFixture,
    socket: &Socket,
    cookie: &str,
    request: Request,
) -> PreviewPreparationResult {
    let shared = &f.server.shared;
    let secret = shared.auth.cookies().parse(Some(cookie)).unwrap();
    let grant = shared
        .clients
        .connection(&shared.auth, secret, socket.id.parse().unwrap())
        .unwrap();
    shared
        .panes
        .preview_preparation(PreviewPreparationJob {
            request,
            admission: Arc::new(RunSendGate::default()),
            connection: grant,
            attachment: None,
            deadline: Instant::now() + Duration::from_secs(4),
        })
        .await
}

fn uuid(value: &Value) -> Uuid {
    value.as_str().unwrap().parse().unwrap()
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn preview_preparations_hub_binds_a_named_view_to_three_actual_current_ws_owners() {
    let f = AgentHttpFixture::new().await;
    let another = another_cookie(&f).await;
    let helper_cookie = another_cookie(&f).await;
    let mut requester = Socket::open(&f, &f.cookie).await;
    let mut viewer = Socket::open(&f, &another).await;
    let mut helper = Socket::open(&f, &helper_cookie).await;
    let mut alternate = Socket::open(&f, &another).await;
    let target = Target {
        workspace_id: f.workspace,
        pane_id: f.pane,
        run_id: f.run,
    };
    let pane = json!(target);
    let mut register = pane.clone();
    register["name"] = json!("isolated app");
    register["port"] = json!(if f.server.address().port() == 5173 {
        5174
    } else {
        5173
    });
    let app = requester
        .call("preview_register", Some(register.clone()))
        .await["result"]["app"]
        .clone();
    let selection = Selection {
        id: uuid(&app["id"]),
        expected_generation: uuid(&app["generation"]),
    };
    let mut watch = pane.clone();
    watch["view_id"] = json!(Uuid::new_v4());
    let viewer_id =
        uuid(&viewer.call("preview_watch", Some(watch.clone())).await["result"]["viewer_id"]);
    let alternate_id =
        uuid(&alternate.call("preview_watch", Some(watch)).await["result"]["viewer_id"]);
    let bound = helper
        .call(helper::ATTACH, Some(json!({"viewer_id":viewer_id})))
        .await;
    let lease = helper::Lease {
        viewer_id,
        helper_id: uuid(&bound["result"]["helper_id"]),
    };
    let request = |viewer_id| {
        Request::Prepare(Prepare {
            target,
            app: selection,
            viewer_id,
        })
    };
    let rejected = |actual: PreviewPreparationResult, expected| match actual {
        Ok(Err(error)) => assert_eq!(error, expected),
        _ => panic!("expected a preview preparation rejection"),
    };
    rejected(
        run(&f, &requester, &f.cookie, request(None)).await,
        PreviewFailure::ViewerRequired,
    );
    rejected(
        run(&f, &requester, &f.cookie, request(Some(alternate_id))).await,
        PreviewFailure::GatewayUnavailable,
    );
    let Ok(Ok((PreparationReply::Prepared(request_id), Some(reserved)))) =
        run(&f, &requester, &f.cookie, request(Some(viewer_id))).await
    else {
        panic!("preparation denied")
    };
    assert!(reserved.publish(|| Ok(())).is_ok());
    reserved.assert_expiry_after_gates_are_held();
    let old_deadline = Instant::now() + Duration::from_secs(5);
    reserved.shorten_assignment_deadline_for_test(old_deadline);
    let Ok(Ok((PreparationReply::Prepared(extra), Some(across_renewal)))) =
        run(&f, &requester, &f.cookie, request(Some(viewer_id))).await
    else {
        panic!("second prepared reply denied")
    };
    assert!(!across_renewal.can_publish_at(old_deadline));
    let renewed = helper.call(helper::RENEW, Some(json!(lease))).await;
    assert_eq!(renewed["result"], json!(lease));
    assert!(across_renewal.can_publish_at(old_deadline));
    across_renewal.assert_expiry_after_gates_are_held();
    assert!(matches!(
        run(
            &f,
            &requester,
            &f.cookie,
            Request::Cancel { request_id: extra }
        )
        .await,
        Ok(Ok((PreparationReply::Cancelled(true), None)))
    ));
    rejected(
        run(&f, &alternate, &another, Request::Work(lease)).await,
        PreviewFailure::NotFound,
    );
    let Ok(Ok((PreparationReply::Work(Some(job)), Some(egress)))) =
        run(&f, &helper, &helper_cookie, Request::Work(lease)).await
    else {
        panic!("assigned work denied")
    };
    assert_eq!(job.request_id, request_id);
    assert_eq!(json!(job.app), app);
    assert!(matches!(
        run(&f, &helper, &helper_cookie, Request::Work(lease)).await,
        Ok(Ok((PreparationReply::Work(None), Some(_))))
    ));
    assert!(matches!(
        run(&f, &helper, &helper_cookie, Request::Cancel { request_id }).await,
        Ok(Ok((PreparationReply::Cancelled(false), None)))
    ));
    assert!(egress.publish(|| Ok(())).is_ok());
    assert!(matches!(
        run(&f, &requester, &f.cookie, Request::Cancel { request_id }).await,
        Ok(Ok((PreparationReply::Cancelled(true), None)))
    ));
    assert!(egress.publish(|| Ok(())).is_err());

    let Ok(Ok((PreparationReply::Prepared(_), Some(previous)))) =
        run(&f, &requester, &f.cookie, request(Some(viewer_id))).await
    else {
        panic!("second preparation denied")
    };
    register["replace"] = json!(true);
    let newer = requester.call("preview_register", Some(register)).await;
    assert_ne!(newer["result"]["app"]["generation"], app["generation"]);
    assert!(previous.publish(|| Ok(())).is_err());
    assert!(matches!(
        run(&f, &helper, &helper_cookie, Request::Work(lease)).await,
        Ok(Ok((PreparationReply::Work(None), Some(_))))
    ));
    rejected(
        run(&f, &requester, &f.cookie, request(Some(viewer_id))).await,
        PreviewFailure::Changed,
    );
    alternate.close().await;
    viewer.close().await;
    helper.close().await;
    requester.close().await;
    f.finish().await;
}
