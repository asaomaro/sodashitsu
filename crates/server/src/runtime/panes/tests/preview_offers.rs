use super::{
    pane_question_ws::{Socket, another_cookie},
    preview_preparations::run,
    transfer_ws::logout,
    *,
};
use crate::runtime::{
    lifecycle::RunSendGate,
    panes::{PreviewOfferJob, PreviewOfferResult},
};
use sodashitsu_protocol::web_preview::{
    Failure as PreviewFailure, Selection, Target, helper,
    offers::{Endpoint, Reply as OfferReply, Request as OfferRequest, ViewRequest},
    preparations::{Prepare, Reply as PreparationReply, Request as PreparationRequest},
};
use std::{
    sync::Arc,
    time::{Duration, Instant},
};

pub(super) async fn offer(
    f: &AgentHttpFixture,
    socket: &Socket,
    cookie: &str,
    request: OfferRequest,
) -> PreviewOfferResult {
    let shared = &f.server.shared;
    let secret = shared.auth.cookies().parse(Some(cookie)).unwrap();
    let grant = shared
        .clients
        .connection(&shared.auth, secret, socket.id.parse().unwrap())
        .unwrap();
    shared
        .panes
        .preview_offer(PreviewOfferJob {
            request,
            admission: Arc::new(RunSendGate::default()),
            connection: grant,
            attachment: None,
            deadline: Instant::now() + Duration::from_secs(4),
        })
        .await
}

fn rejected(actual: PreviewOfferResult, expected: PreviewFailure) {
    match actual {
        Ok(Err(error)) => assert_eq!(error, expected),
        _ => panic!("expected a preview offer rejection"),
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn preview_offers_hub_accepts_only_a_live_owner_then_releases_the_requester() {
    let f = AgentHttpFixture::new().await;
    let requester_cookie = another_cookie(&f).await;
    let helper_cookie = another_cookie(&f).await;
    let mut requester = Socket::open(&f, &requester_cookie).await;
    let mut viewer = Socket::open(&f, &f.cookie).await;
    let mut helper = Socket::open(&f, &helper_cookie).await;
    let stranger = Socket::open(&f, &f.cookie).await;
    let target = Target {
        workspace_id: f.workspace,
        pane_id: f.pane,
        run_id: f.run,
    };
    let mut registration = json!(target);
    registration["name"] = json!("offered app");
    registration["port"] = json!(if f.server.address().port() == 5173 {
        5174
    } else {
        5173
    });
    let registered = requester.call("preview_register", Some(registration)).await;
    let app = &registered["result"]["app"];
    let uuid = |value: &Value| value.as_str().unwrap().parse::<Uuid>().unwrap();
    let selection = Selection {
        id: uuid(&app["id"]),
        expected_generation: uuid(&app["generation"]),
    };
    let mut watch = json!(target);
    watch["view_id"] = json!(Uuid::new_v4());
    let watched = viewer.call("preview_watch", Some(watch)).await;
    let viewer_id = uuid(&watched["result"]["viewer_id"]);
    let attached = helper
        .call(helper::ATTACH, Some(json!({"viewer_id":viewer_id})))
        .await;
    let lease = helper::Lease {
        viewer_id,
        helper_id: uuid(&attached["result"]["helper_id"]),
    };
    let prepare = || {
        PreparationRequest::Prepare(Prepare {
            target,
            app: selection,
            viewer_id: Some(viewer_id),
        })
    };
    let prepare_one = || async {
        let Ok(Ok((PreparationReply::Prepared(id), Some(_)))) =
            run(&f, &requester, &requester_cookie, prepare()).await
        else {
            panic!("failed to prepare");
        };
        id
    };
    let request_id = prepare_one().await;
    let unaccepted_id = prepare_one().await;
    let view = ViewRequest {
        viewer_id,
        request_id,
    };

    let origin = "http://p0123456789abcdef0123456789abcdef.localhost:54000";
    let url = format!("{origin}/.soda-preview/bootstrap#{}", "a".repeat(43));
    let expires_ms = agents::now().unwrap() + 70_000;
    let body = |id, expiry| OfferRequest::Ready {
        lease,
        request_id: id,
        endpoint: Endpoint::new(origin.into(), url.clone(), expiry).unwrap(),
    };
    let status = || OfferRequest::Status { request_id };
    rejected(
        offer(&f, &helper, &helper_cookie, body(request_id, expires_ms)).await,
        PreviewFailure::NotFound,
    );
    let Ok(Ok((
        OfferReply::Status {
            request_id: observed,
            accepted: false,
        },
        _,
    ))) = offer(&f, &requester, &requester_cookie, status()).await
    else {
        panic!("the queued state must be pending");
    };
    assert_eq!(observed, request_id);
    for expected in [request_id, unaccepted_id] {
        let Ok(Ok((PreparationReply::Work(Some(job)), _))) =
            run(&f, &helper, &helper_cookie, PreparationRequest::Work(lease)).await
        else {
            panic!("the current helper must take its jobs");
        };
        assert_eq!(job.request_id, expected);
    }
    rejected(
        offer(
            &f,
            &helper,
            &helper_cookie,
            body(request_id, agents::now().unwrap() - 1),
        )
        .await,
        PreviewFailure::Invalid,
    );
    rejected(
        offer(&f, &stranger, &f.cookie, body(request_id, expires_ms)).await,
        PreviewFailure::NotFound,
    );
    for id in [request_id, unaccepted_id] {
        let Ok(Ok((OfferReply::Ready, Some(proof)))) =
            offer(&f, &helper, &helper_cookie, body(id, expires_ms)).await
        else {
            panic!("current helper could not offer");
        };
        assert!(proof.publish(|| Ok(())).is_ok());
    }
    rejected(
        offer(&f, &helper, &helper_cookie, body(request_id, expires_ms)).await,
        PreviewFailure::NotFound,
    );
    for action in [
        OfferRequest::List { viewer_id },
        OfferRequest::Get(view),
        OfferRequest::Accept(view),
        status(),
        OfferRequest::Close(view),
    ] {
        rejected(
            offer(&f, &stranger, &f.cookie, action).await,
            PreviewFailure::NotFound,
        );
    }
    let Ok(Ok((list @ OfferReply::List(_), None))) =
        offer(&f, &viewer, &f.cookie, OfferRequest::List { viewer_id }).await
    else {
        panic!("current viewer couldn't observe its metadata");
    };
    assert_eq!(
        list.value(),
        json!({"offers":[
            {"request_id":request_id, "app":app, "status":"ready"},
            {"request_id":unaccepted_id, "app":app, "status":"ready"}
        ]})
    );
    let Ok(Ok((reply @ OfferReply::Offer { .. }, Some(before_accept)))) =
        offer(&f, &viewer, &f.cookie, OfferRequest::Get(view)).await
    else {
        panic!("current viewer couldn't get its offer");
    };
    assert_eq!(
        reply.value(),
        json!({"request_id":request_id,"origin":origin,"url":url,"expires_at_ms":expires_ms})
    );
    before_accept.shorten_assignment_deadline_for_test(Instant::now());
    let Ok(Ok((OfferReply::List(expired), None))) =
        offer(&f, &viewer, &f.cookie, OfferRequest::List { viewer_id }).await
    else {
        panic!("the admitted viewer should still receive an empty list");
    };
    assert!(
        expired.is_empty(),
        "a ready row was past its helper deadline"
    );
    let renewed = helper.call(helper::RENEW, Some(json!(lease))).await;
    assert_eq!(renewed["result"], json!(lease));

    let Ok(Ok((OfferReply::Accepted(observed), Some(after_accept)))) =
        offer(&f, &viewer, &f.cookie, OfferRequest::Accept(view)).await
    else {
        panic!("current viewer couldn't accept its offer");
    };
    assert_eq!(observed, request_id);
    let Ok(Ok((reply @ OfferReply::Status { accepted: true, .. }, _))) =
        offer(&f, &requester, &requester_cookie, status()).await
    else {
        panic!("original requester couldn't see accepted state");
    };
    assert_eq!(
        reply.value(),
        json!({"request_id":request_id,"status":"view_opened"})
    );
    assert!(matches!(
        run(
            &f,
            &requester,
            &requester_cookie,
            PreparationRequest::Cancel { request_id }
        )
        .await,
        Ok(Ok((PreparationReply::Cancelled(false), None)))
    ));

    logout(&f, &requester_cookie).await;
    assert!(before_accept.publish(|| Ok(())).is_err());
    assert!(after_accept.publish(|| Ok(())).is_ok());
    rejected(
        offer(
            &f,
            &viewer,
            &f.cookie,
            OfferRequest::Get(ViewRequest {
                viewer_id,
                request_id: unaccepted_id,
            }),
        )
        .await,
        PreviewFailure::NotFound,
    );
    let Ok(Ok((OfferReply::List(remaining), None))) =
        offer(&f, &viewer, &f.cookie, OfferRequest::List { viewer_id }).await
    else {
        panic!("current viewer couldn't list its active display");
    };
    assert_eq!(remaining.len(), 1);
    assert_eq!(remaining[0].request_id, request_id);
    assert!(matches!(
        offer(&f, &viewer, &f.cookie, OfferRequest::Close(view)).await,
        Ok(Ok((OfferReply::Closed, None)))
    ));
    assert!(after_accept.publish(|| Ok(())).is_err());

    drop(requester);
    stranger.close().await;
    viewer.close().await;
    helper.close().await;
    f.finish().await;
}
