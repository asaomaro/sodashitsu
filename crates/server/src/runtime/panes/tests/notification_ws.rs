use super::{pane_question_ws::Socket, *};
use crate::runtime::{notifications::Point, pane_invocation::test_reporter::prompt_reporter};
use sodashitsu_protocol::notifications::{Decision, Status, Target};
use std::time::{Duration, Instant};
use tokio::time::timeout;

const WAIT: Duration = Duration::from_secs(3);

fn target(f: &AgentHttpFixture) -> Value {
    json!({"workspace_id":f.workspace,"pane_id":f.pane,"run_id":f.run})
}

async fn announce(f: &AgentHttpFixture) {
    let reporter = prompt_reporter(f, f.pane, f.run).await;
    let session = SessionId::parse(A_SESSION).unwrap();
    reporter
        .send(Event::Start {
            engine: Engine::Claude,
            session: session.clone(),
            source: Source::Startup,
        })
        .await;
    reporter
        .send(Event::InputActivity {
            engine: Engine::Claude,
            session,
            state: InputActivity::Waiting,
        })
        .await;
}

async fn observe(f: &AgentHttpFixture, socket: &mut Socket) -> Value {
    let reply = socket.call("notification_current", Some(target(f))).await;
    assert_eq!(reply["result"]["notice"]["kind"], "waiting", "{reply}");
    reply["result"]["notice"]["notice_id"].clone()
}

fn decision(f: &AgentHttpFixture, id: &Value, status: &str) -> Value {
    let mut body = target(f);
    body["notice_id"] = id.clone();
    body["status"] = json!(status);
    body
}

async fn changed(socket: &mut Socket, revision: &str) -> Value {
    timeout(WAIT, async {
        loop {
            let frame = socket.value().await;
            if frame["event"] == "notification_changed" && frame["revision"] == revision {
                return frame;
            }
        }
    })
    .await
    .unwrap()
}

async fn state(socket: &mut Socket) -> Value {
    socket.call("notification_state", Some(json!({}))).await["result"].clone()
}

fn rejected(reply: Value, code: &str) {
    assert_eq!(reply["error"], json!({"code":code}), "{reply}");
    assert!(reply.get("result").is_none());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 3)]
async fn notification_ws_preserves_the_durable_decision_across_clients_and_save_failure() {
    let f = AgentHttpFixture::new().await;
    let shared = &f.server.shared;
    let mut a = Socket::open(&f, &f.cookie).await;
    let mut b = Socket::open(&f, &f.cookie).await;
    let empty = json!({"revision":"0","notices":[]});
    assert_eq!(state(&mut a).await, empty);
    for _ in 0..2 {
        assert_eq!(
            b.call("notification_subscribe", Some(json!({}))).await["result"],
            empty
        );
    }
    announce(&f).await;
    let id = observe(&f, &mut a).await;
    assert_eq!(id, observe(&f, &mut b).await);
    let deferred = decision(&f, &id, "deferred");
    let resolved = decision(&f, &id, "resolved");
    let first = a.call("notification_update", Some(deferred.clone())).await["result"].clone();
    assert_eq!(first["revision"], "1");
    assert_eq!(first["record"]["status"], "deferred");
    assert_eq!(
        changed(&mut b, "1").await["notices"],
        json!([first["record"]])
    );
    let before = state(&mut b).await;
    assert_eq!(before, json!({"revision":"1","notices":[first["record"]]}));

    shared.files.fail_next_notification_replace();
    rejected(
        a.call("notification_update", Some(resolved.clone())).await,
        "persistence_failed",
    );
    assert!(
        timeout(Duration::from_millis(100), b.value())
            .await
            .is_err()
    );
    assert_eq!(state(&mut a).await, before);
    assert_eq!(
        shared
            .files
            .load_notifications()
            .await
            .unwrap()
            .state(agents::now().unwrap()),
        before
    );

    let (admitted, resume) = shared.notifications.pause(Point::AfterAdmission);
    let first = a.send_call("notification_update", Some(resolved)).await;
    timeout(WAIT, admitted).await.unwrap().unwrap();
    let late = b.send_call("notification_update", Some(deferred)).await;
    resume.send(()).unwrap();
    let (resolved, late) = tokio::join!(a.reply(first), b.reply(late));
    assert_eq!(resolved["result"]["revision"], "2");
    assert_eq!(late["result"]["revision"], "3");
    assert_eq!(late["result"]["record"]["status"], "resolved");
    let settled = json!({"revision":"3","notices":[late["result"]["record"]]});
    assert_eq!(state(&mut a).await, settled);
    b.close().await;
    let mut b = Socket::open(&f, &f.cookie).await;
    assert_eq!(
        b.call("notification_subscribe", Some(json!({}))).await["result"],
        settled
    );
    assert_eq!(
        shared
            .files
            .load_notifications()
            .await
            .unwrap()
            .state(agents::now().unwrap()),
        settled
    );
    a.close().await;
    b.close().await;
    f.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 3)]
async fn notification_ws_distinguishes_close_before_and_after_pane_admission() {
    let f = AgentHttpFixture::new().await;
    let shared = &f.server.shared;
    let mut reader = Socket::open(&f, &f.cookie).await;
    reader.call("notification_subscribe", Some(json!({}))).await;
    announce(&f).await;
    let id = observe(&f, &mut reader).await;

    for malformed_request in [false, true] {
        let mut owner = Socket::open(&f, &f.cookie).await;
        let (before, resume) = shared.notifications.pause(Point::BeforeAdmission);
        let (settled, finish) = shared.notifications.pause(Point::AfterAttempt);
        owner
            .send_call("notification_update", Some(decision(&f, &id, "deferred")))
            .await;
        timeout(WAIT, before).await.unwrap().unwrap();
        let closing = shared.questions.gate_screen_close();
        if malformed_request {
            owner.send_invalid_json().await;
        } else {
            owner.send_close().await;
        }
        timeout(WAIT, closing.entered.notified()).await.unwrap();
        resume.send(()).unwrap();
        timeout(WAIT, settled).await.unwrap().unwrap();
        let before = state(&mut reader).await;
        finish.send(()).unwrap();
        closing.resume.notify_one();
        drop(owner);
        assert_eq!(
            before,
            json!({"revision":"0","notices":[]}),
            "malformed request: {malformed_request}"
        );
        assert!(
            timeout(Duration::from_millis(100), reader.value())
                .await
                .is_err()
        );
    }

    let mut owner = Socket::open(&f, &f.cookie).await;
    let (after, resume) = shared.notifications.pause(Point::AfterAdmission);
    owner
        .send_call("notification_update", Some(decision(&f, &id, "resolved")))
        .await;
    timeout(WAIT, after).await.unwrap().unwrap();
    let closing = shared.questions.gate_screen_close();
    owner.send_close().await;
    timeout(WAIT, closing.entered.notified()).await.unwrap();
    closing.resume.notify_one();
    drop(owner);
    let secret = f.secret();
    let lease = shared
        .clients
        .register(&shared.auth, secret.clone())
        .unwrap();
    shared
        .panes
        .call(
            secret.clone(),
            Operation::Stop(f.pane, f.run, lease.grant(&shared.auth).unwrap()),
        )
        .await
        .unwrap();
    shared
        .panes
        .call(secret, Operation::Start(f.pane))
        .await
        .unwrap();
    resume.send(()).unwrap();
    let changed = changed(&mut reader, "1").await;
    assert_eq!(changed["notices"][0]["notice_id"], id);
    assert_eq!(changed["notices"][0]["run_id"], f.run.to_string());
    assert_eq!(changed["notices"].as_array().unwrap().len(), 1);
    assert_eq!(changed["notices"][0]["status"], "resolved");
    assert_eq!(
        shared
            .files
            .load_notifications()
            .await
            .unwrap()
            .state(agents::now().unwrap())["notices"],
        changed["notices"]
    );
    rejected(
        reader
            .call("notification_update", Some(decision(&f, &id, "deferred")))
            .await,
        "notification_changed",
    );
    drop(lease);
    reader.close().await;
    f.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn notification_ws_writer_bounds_backlog_while_an_update_waits_for_pane_admission() {
    let f = AgentHttpFixture::new().await;
    let shared = &f.server.shared;
    let mut browser = Socket::open(&f, &f.cookie).await;
    announce(&f).await;
    let id = observe(&f, &mut browser).await;
    let (before, resume) = shared.notifications.pause(Point::BeforeAdmission);
    let first = browser
        .send_call("notification_update", Some(decision(&f, &id, "resolved")))
        .await;
    timeout(WAIT, before).await.unwrap().unwrap();
    let secret = f.secret();
    let lease = shared
        .clients
        .register(&shared.auth, secret.clone())
        .unwrap();
    let grant = lease.grant(&shared.auth).unwrap();
    let target = Target {
        workspace_id: f.workspace,
        pane_id: f.pane,
        run_id: f.run,
    };
    let decision = Decision {
        target,
        notice_id: id.as_str().unwrap().parse().unwrap(),
        status: Status::Deferred,
    };
    let enqueue = || {
        shared.notifications.update(
            grant.clone(),
            secret.clone(),
            decision,
            Instant::now() + WAIT,
            std::sync::Arc::default(),
        )
    };
    let queued: Vec<_> = (0..8).map(|_| enqueue().unwrap()).collect();
    assert_eq!(enqueue().unwrap_err().code(), "capacity");
    drop(queued);
    resume.send(()).unwrap();
    assert_eq!(browser.reply(first).await["result"]["revision"], "1");
    assert_eq!(state(&mut browser).await["revision"], "1");
    drop(lease);
    browser.close().await;
    f.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 3)]
async fn notification_ws_will_not_publish_the_previous_waiting_id() {
    let f = AgentHttpFixture::new().await;
    let shared = &f.server.shared;
    let mut screen = Socket::open(&f, &f.cookie).await;
    let (prepared, release) = shared.notifications.pause(Point::BeforeCurrentPublication);
    let pending = screen
        .send_call("notification_current", Some(target(&f)))
        .await;
    timeout(WAIT, prepared).await.unwrap().unwrap();
    announce(&f).await;
    release.send(()).unwrap();
    rejected(screen.reply(pending).await, "notification_changed");
    let previous = observe(&f, &mut screen).await;
    let (prepared, release) = shared.notifications.pause(Point::BeforeCurrentPublication);
    let pending = screen
        .send_call("notification_current", Some(target(&f)))
        .await;
    timeout(WAIT, prepared).await.unwrap().unwrap();
    let session = f.secret();
    let lease = shared
        .clients
        .register(&shared.auth, session.clone())
        .unwrap();
    let grant = lease.grant(&shared.auth).unwrap();
    assert_eq!(
        shared
            .panes
            .call(session, Operation::Input(f.pane, f.run, grant, vec![b'x']))
            .await
            .unwrap()["accepted_bytes"],
        1
    );
    announce(&f).await;
    release.send(()).unwrap();
    rejected(screen.reply(pending).await, "notification_changed");
    assert_ne!(observe(&f, &mut screen).await, previous);
    screen.close().await;
    drop(lease);
    f.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 3)]
async fn notification_ws_uncertain_save_closes_without_publishing_and_reopens_disk_state() {
    use crate::runtime::Server;

    let f = AgentHttpFixture::new().await;
    let shared = &f.server.shared;
    let mut writer = Socket::open(&f, &f.cookie).await;
    let mut reader = Socket::open(&f, &f.cookie).await;
    reader.call("notification_subscribe", Some(json!({}))).await;
    announce(&f).await;
    let id = observe(&f, &mut writer).await;
    let first = writer
        .call("notification_update", Some(decision(&f, &id, "deferred")))
        .await;
    assert_eq!(first["result"]["revision"], "1");
    let before = changed(&mut reader, "1").await;
    shared.files.fail_after_next_notification_replace();
    let pending = writer
        .send_call("notification_update", Some(decision(&f, &id, "resolved")))
        .await;
    tokio::join!(
        writer.closed_without_reply(pending),
        reader.closed_without(|frame| frame["event"] == "notification_changed")
    );
    assert_eq!(
        shared
            .notifications
            .snapshot()
            .state(agents::now().unwrap())["notices"],
        before["notices"]
    );
    let root = f.root.clone();
    let configuration = f.config.clone();
    assert!(matches!(
        f.server.shutdown().await,
        Err(crate::runtime::Error::Persistence)
    ));

    let restarted = Server::start(configuration).await.unwrap();
    let settled = restarted
        .shared
        .notifications
        .snapshot()
        .state(agents::now().unwrap());
    assert_eq!(settled["revision"], "2");
    assert_eq!(settled["notices"].as_array().unwrap().len(), 1);
    assert_eq!(settled["notices"][0]["notice_id"], id);
    assert_eq!(settled["notices"][0]["status"], "resolved");
    assert!(restarted.shutdown().await.unwrap().complete);
    std::fs::remove_dir_all(root).unwrap();
}
