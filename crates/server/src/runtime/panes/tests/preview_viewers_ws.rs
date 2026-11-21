use super::{
    pane_question_ws::{Socket, another_cookie},
    transfer_ws::logout,
    *,
};
use crate::runtime::panes::PreviewTestPoint;
use sodashitsu_protocol::{
    pane_invocation::Failure as PaneFailure,
    web_preview::{Command, parse_pane_reply},
};
use std::time::Duration;
use tokio::time::timeout;

const WAIT: Duration = Duration::from_secs(3);

fn scope(f: &AgentHttpFixture, view: Uuid) -> Value {
    json!({"workspace_id":f.workspace,"pane_id":f.pane,"run_id":f.run,"view_id":view})
}

async fn list(f: &AgentHttpFixture) -> Value {
    list_at(f, f.pane).await
}

async fn list_at(f: &AgentHttpFixture, pane_id: Uuid) -> Value {
    let (address, mut request) = child_scope(&f.server, &f.secret(), pane_id).await;
    request.operation = Invocation::Preview(Command::Viewers);
    let mut pane = send_invocation(&address, &request.encode()).await;
    parse_pane_reply(&reply(&mut pane).await, request.target)
        .unwrap()
        .unwrap()
}

fn rejected(reply: Value, code: &str) {
    assert_eq!(reply["error"], json!({"code":code}), "{reply}");
    assert!(reply.get("result").is_none());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn preview_viewers_ws_owners_share_the_current_pane_list_without_sharing_permissions() {
    let f = AgentHttpFixture::new().await;
    let mut one = Socket::open(&f, &f.cookie).await;
    let mut two = Socket::open(&f, &f.cookie).await;
    let target = scope(&f, Uuid::new_v4());
    assert_eq!(list(&f).await, json!({"viewers":[]}));
    let first =
        one.call("preview_watch", Some(target.clone())).await["result"]["viewer_id"].clone();
    let second =
        two.call("preview_watch", Some(target.clone())).await["result"]["viewer_id"].clone();
    assert!(first.is_string() && second.is_string() && first != second);
    assert_eq!(
        list(&f).await,
        json!({"viewers":[{"id":first},{"id":second}]})
    );

    let other = f
        .server
        .shared
        .panes
        .call(
            f.secret(),
            Operation::Create {
                cwd: f.root.to_str().unwrap().to_owned(),
                shell: "/bin/cat".to_owned(),
            },
        )
        .await
        .unwrap();
    let other_pane: Uuid = other["pane_id"].as_str().unwrap().parse().unwrap();
    assert_eq!(list_at(&f, other_pane).await, json!({"viewers":[]}));
    let (address, mut request) = child_scope(&f.server, &f.secret(), other_pane).await;
    request.operation = Invocation::Preview(Command::Viewers);
    let mut extra: Value = serde_json::from_slice(&request.encode()).unwrap();
    extra["params"] = json!({"run_id":f.run});
    let mut encoded = serde_json::to_vec(&extra).unwrap();
    encoded.push(b'\n');
    let mut forged = send_invocation(&address, &encoded).await;
    assert_eq!(
        Reply::parse(&reply(&mut forged).await),
        Some(Reply::Rejected(PaneFailure::InvalidRequest))
    );

    let mut expected = target.clone();
    expected["expected_viewer"] = first.clone();
    for method in ["preview_watch", "preview_unwatch"] {
        rejected(
            two.call(method, Some(expected.clone())).await,
            "preview_not_found",
        );
    }
    assert_eq!(
        one.call("preview_watch", Some(expected.clone())).await["result"],
        json!({"viewer_id":first,"helper_connected":false})
    );
    assert_eq!(
        list(&f).await,
        json!({"viewers":[{"id":first},{"id":second}]})
    );
    assert_eq!(
        one.call("preview_unwatch", Some(expected)).await["result"],
        json!({"removed":true})
    );
    assert_eq!(list(&f).await, json!({"viewers":[{"id":second}]}));

    let mut invalid = target.clone();
    invalid["run_id"] = json!(Uuid::new_v4());
    rejected(
        two.call("preview_watch", Some(invalid)).await,
        "preview_changed",
    );
    assert_eq!(list(&f).await, json!({"viewers":[{"id":second}]}));
    two.close().await;
    timeout(WAIT, async {
        loop {
            if list(&f).await == json!({"viewers":[]}) {
                break;
            }
            tokio::task::yield_now().await;
        }
    })
    .await
    .unwrap();
    one.close().await;
    f.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn preview_viewers_ws_close_before_commit_and_revocation_after_commit_reclaim_the_view() {
    let f = AgentHttpFixture::new().await;
    let panes = &f.server.shared.panes;
    let mut socket = Socket::open(&f, &f.cookie).await;
    let target = scope(&f, Uuid::new_v4());
    let attempt = panes.preview_fixture(PreviewTestPoint::BeforeCommit);
    socket
        .send_call("preview_watch", Some(target.clone()))
        .await;
    timeout(WAIT, attempt.ready.notified()).await.unwrap();
    let closing = f.server.shared.questions.gate_screen_close();
    socket.send_close().await;
    timeout(WAIT, closing.entered.notified()).await.unwrap();
    attempt.resume.notify_one();
    assert_eq!(list(&f).await, json!({"viewers":[]}));
    closing.resume.notify_one();
    drop(socket);

    let other = another_cookie(&f).await;
    let mut socket = Socket::open(&f, &other).await;
    let sent = panes.preview_fixture(PreviewTestPoint::BeforePublication);
    let pending = socket.send_call("preview_watch", Some(target)).await;
    timeout(WAIT, sent.ready.notified()).await.unwrap();
    let registered = list(&f).await;
    assert_eq!(registered["viewers"].as_array().unwrap().len(), 1);
    assert!(registered["viewers"][0]["id"].is_string());
    logout(&f, &other).await;
    sent.resume.notify_one();
    socket.closed_without_reply(pending).await;
    assert_eq!(list(&f).await, json!({"viewers":[]}));
    f.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn preview_viewers_ws_restarting_the_run_retires_a_committed_but_unpublished_view() {
    let f = AgentHttpFixture::new().await;
    let shared = &f.server.shared;
    let secret = f.secret();
    let lease = shared
        .clients
        .register(&shared.auth, secret.clone())
        .unwrap();
    let grant = lease.grant(&shared.auth).unwrap();
    let sent = shared
        .panes
        .preview_fixture(PreviewTestPoint::BeforePublication);
    let mut socket = Socket::open(&f, &f.cookie).await;
    let pending = socket
        .send_call("preview_watch", Some(scope(&f, Uuid::new_v4())))
        .await;
    timeout(WAIT, sent.ready.notified()).await.unwrap();
    let registered = list(&f).await;
    assert_eq!(registered["viewers"].as_array().unwrap().len(), 1);
    assert!(registered["viewers"][0]["id"].is_string());
    shared
        .panes
        .call(secret.clone(), Operation::Stop(f.pane, f.run, grant))
        .await
        .unwrap();
    shared
        .panes
        .call(secret, Operation::Start(f.pane))
        .await
        .unwrap();
    let (_, fresh) = child_scope(&f.server, &f.secret(), f.pane).await;
    assert_ne!(fresh.target.run_id, f.run);
    sent.resume.notify_one();
    rejected(socket.reply(pending).await, "preview_changed");
    assert_eq!(list(&f).await, json!({"viewers":[]}));
    socket.close().await;
    drop(lease);
    f.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn preview_viewers_ws_list_drops_the_revoked_session_while_logout_is_saving() {
    let f = AgentHttpFixture::new().await;
    let other = another_cookie(&f).await;
    let mut survivor = Socket::open(&f, &f.cookie).await;
    let mut retiring = Socket::open(&f, &other).await;
    let request = scope(&f, Uuid::new_v4());
    let remaining =
        survivor.call("preview_watch", Some(request.clone())).await["result"]["viewer_id"].clone();
    let revoked =
        retiring.call("preview_watch", Some(request)).await["result"]["viewer_id"].clone();
    assert!(remaining.is_string() && revoked.is_string() && remaining != revoked);
    assert_eq!(
        list(&f).await,
        json!({"viewers":[{"id":remaining},{"id":revoked}]})
    );

    let (entered, release) = f.server.shared.files.pause_next_auth_save();
    let ((), while_saving) = tokio::join!(logout(&f, &other), async {
        timeout(WAIT, entered).await.unwrap().unwrap();
        // The victim's authentication is already gone, but its revocation
        // notification is sent only after this real save has been released.
        let current = list(&f).await;
        release.send(()).unwrap();
        current
    });
    assert_eq!(while_saving, json!({"viewers":[{"id":remaining}]}));
    assert_eq!(list(&f).await, while_saving);
    survivor.close().await;
    drop(retiring);
    f.finish().await;
}
