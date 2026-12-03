use super::{pane_question_ws::Socket, *};
use crate::runtime::{notifications::Point, pane_invocation::test_reporter::prompt_reporter};
use sodashitsu_protocol::notifications::{CONFIRM_OPEN, Decision, Status, Target};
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
    // A normal read shares the socket and can finish before an admitted write.
    // Reaching the client deadline does not make this read a write barrier.
    tokio::time::sleep(Duration::from_secs(5)).await;
    assert_eq!(state(&mut a).await, before);
    rejected(
        a.call("notification_update", Some(deferred.clone())).await,
        "capacity",
    );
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
            crate::runtime::panes::NotificationRequest {
                target,
                connection: grant.clone(),
                session: secret.clone(),
                actor: None,
                expected: Some(decision.notice_id),
                deadline: Instant::now() + WAIT,
                admission: std::sync::Arc::default(),
            },
            decision,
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
async fn notification_open_refuses_resolved_before_the_decision_event_can_reach_the_socket() {
    let f = AgentHttpFixture::new().await;
    let mut screen = Socket::open(&f, &f.cookie).await;
    let mut writer = Socket::open(&f, &f.cookie).await;
    announce(&f).await;
    let id = observe(&f, &mut writer).await;
    let mut open = target(&f);
    open["notice_id"] = id.clone();
    let deferred = writer
        .call("notification_update", Some(decision(&f, &id, "deferred")))
        .await;
    assert_eq!(deferred["result"]["record"]["status"], "deferred");
    screen.call("notification_subscribe", Some(json!({}))).await;
    let current = screen.call(CONFIRM_OPEN, Some(open.clone())).await;
    assert_eq!(current["result"]["notice"]["notice_id"], id, "{current}");

    let (prepared, release) = f
        .server
        .shared
        .notifications
        .pause(Point::BeforeCurrentPublication);
    let pending = screen.send_call(CONFIRM_OPEN, Some(open)).await;
    timeout(WAIT, prepared).await.unwrap().unwrap();
    let resolved = writer
        .call("notification_update", Some(decision(&f, &id, "resolved")))
        .await;
    assert_eq!(resolved["result"]["record"]["status"], "resolved");
    release.send(()).unwrap();
    // The paused socket publishes the reply before it can read the decision watch.
    let reply = timeout(WAIT, screen.value()).await.unwrap();
    assert_eq!(reply["id"], pending);
    rejected(reply, "notification_changed");
    assert_eq!(
        changed(&mut screen, "2").await["notices"][0]["status"],
        "resolved"
    );
    assert_eq!(observe(&f, &mut writer).await, id);
    screen.close().await;
    writer.close().await;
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

fn live_selection(workspace: Uuid, watch_id: Uuid) -> Option<Value> {
    Some(json!({"workspace_id":workspace,"watch_id":watch_id}))
}

async fn live_changed(socket: &mut Socket, watch_id: Uuid) -> Value {
    timeout(WAIT, async {
        loop {
            let value = socket.value().await;
            if value["event"] == "notification_live_changed" {
                assert_eq!(value["watch_id"], json!(watch_id));
                return value;
            }
        }
    })
    .await
    .unwrap()
}

#[tokio::test(flavor = "multi_thread", worker_threads = 3)]
async fn notification_live_ws_reports_only_current_waiting_on_the_same_pty_run() {
    use sodashitsu_protocol::notifications::live::SUBSCRIBE;

    let f = AgentHttpFixture::new().await;
    let mut producer = Socket::open(&f, &f.cookie).await;
    let mut subscriber = Socket::open(&f, &f.cookie).await;
    let watch_id = Uuid::from_u128(1);
    let initial = subscriber
        .call(SUBSCRIBE, live_selection(f.workspace, watch_id))
        .await;
    assert_eq!(
        initial["result"],
        json!({
            "workspace_id":f.workspace, "watch_id":watch_id, "revision":"1", "notices":[]
        })
    );
    announce(&f).await;
    let notice_id = observe(&f, &mut producer).await;
    let current = producer
        .call("notification_current", Some(target(&f)))
        .await;
    assert_eq!(current["result"]["notice"]["notice_id"], notice_id);
    let occurred_at = current["result"]["notice"]["occurred_at"].as_u64().unwrap();
    assert!(occurred_at > 0);
    let first = live_changed(&mut subscriber, watch_id).await;
    assert_eq!(first["revision"], "2");
    assert_eq!(
        first["notices"],
        json!([{
            "workspace_id":f.workspace, "pane_id":f.pane, "run_id":f.run,
            "notice_id":notice_id, "kind":"waiting", "occurred_at":occurred_at
        }])
    );

    let input = producer
        .call(
            "pane_input",
            Some(json!({
                "pane_id":f.pane, "run_id":f.run, "data_base64":"Cg"
            })),
        )
        .await;
    assert_eq!(input["result"]["accepted_bytes"], 1);
    let retired = live_changed(&mut subscriber, watch_id).await;
    assert_eq!(retired["revision"], "3");
    assert_eq!(retired["notices"], json!([]));

    let reporter = prompt_reporter(&f, f.pane, f.run).await;
    reporter
        .send(Event::InputActivity {
            engine: Engine::Claude,
            session: SessionId::parse(A_SESSION).unwrap(),
            state: InputActivity::Waiting,
        })
        .await;
    let next = live_changed(&mut subscriber, watch_id).await;
    assert_eq!(next["revision"], "4");
    assert_eq!(next["notices"][0]["run_id"], json!(f.run));
    assert_ne!(next["notices"][0]["notice_id"], notice_id);
    assert_eq!(
        next["notices"][0]["notice_id"],
        observe(&f, &mut producer).await
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 3)]
async fn notification_live_ws_supersedes_an_old_a_candidate_and_preserves_a_peer() {
    use sodashitsu_protocol::notifications::live::SUBSCRIBE;

    let f = AgentHttpFixture::new().await;
    let shared = &f.server.shared;
    let other = shared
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
    let other_workspace: Uuid = serde_json::from_value(other["workspace_id"].clone()).unwrap();
    let mut screen = Socket::open(&f, &f.cookie).await;
    let mut peer = Socket::open(&f, &f.cookie).await;
    let peer_watch = Uuid::from_u128(4);
    assert_eq!(
        peer.call(SUBSCRIBE, live_selection(f.workspace, peer_watch))
            .await["result"]["revision"],
        "1"
    );

    let (held, release) = shared.notifications.pause(Point::BeforeLiveCandidate);
    let first = screen
        .send_call(SUBSCRIBE, live_selection(f.workspace, Uuid::from_u128(1)))
        .await;
    timeout(WAIT, held).await.unwrap().unwrap();
    let b_watch = Uuid::from_u128(2);
    let b = screen
        .send_call(SUBSCRIBE, live_selection(other_workspace, b_watch))
        .await;
    let cancelled = screen.reply(first).await;
    assert!(cancelled.get("error").is_some());
    assert!(cancelled.get("result").is_none());
    assert_eq!(screen.reply(b).await["result"]["watch_id"], json!(b_watch));

    let newest = Uuid::from_u128(3);
    let reopened = screen
        .call(SUBSCRIBE, live_selection(f.workspace, newest))
        .await;
    assert_eq!(reopened["result"]["watch_id"], json!(newest));
    release.send(()).unwrap();
    announce(&f).await;
    let unchanged_peer = live_changed(&mut peer, peer_watch).await;
    assert_eq!(unchanged_peer["notices"][0]["run_id"], json!(f.run));
    timeout(WAIT, async {
        loop {
            let frame = screen.value().await;
            assert_ne!(frame["id"], first, "old initial response was sent again");
            if frame["event"] == "notification_live_changed" {
                assert_eq!(frame["watch_id"], json!(newest));
                assert_eq!(frame["notices"], unchanged_peer["notices"]);
                break;
            }
        }
    })
    .await
    .unwrap();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 3)]
async fn notification_live_ws_revokes_a_held_snapshot_on_logout_and_preserves_another_login() {
    use sodashitsu_protocol::notifications::live::SUBSCRIBE;

    let f = AgentHttpFixture::new().await;
    let shared = &f.server.shared;
    let other_cookie = super::pane_question_ws::another_cookie(&f).await;
    let mut retired = Socket::open(&f, &other_cookie).await;
    let mut observer = Socket::open(&f, &f.cookie).await;
    let watch_id = Uuid::from_u128(2);
    assert_eq!(
        observer
            .call(SUBSCRIBE, live_selection(f.workspace, watch_id))
            .await["result"]["revision"],
        "1"
    );
    let (held, release) = shared.notifications.pause(Point::BeforeLiveCandidate);
    let pending = retired
        .send_call(SUBSCRIBE, live_selection(f.workspace, Uuid::from_u128(1)))
        .await;
    timeout(WAIT, held).await.unwrap().unwrap();
    let response = f
        .client
        .post(format!("{}/api/v1/logout", f.server.url()))
        .header("cookie", other_cookie)
        .send()
        .await
        .unwrap();
    assert!(response.status().is_success());
    release.send(()).unwrap();
    retired.closed_without_reply(pending).await;
    announce(&f).await;
    assert_eq!(
        live_changed(&mut observer, watch_id).await["notices"][0]["run_id"],
        json!(f.run)
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 3)]
async fn notification_live_ws_removes_the_current_notice_without_closing_the_socket() {
    use sodashitsu_protocol::notifications::live::SUBSCRIBE;

    let f = AgentHttpFixture::new().await;
    let another = f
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
    let next: Uuid = serde_json::from_value(another["workspace_id"].clone()).unwrap();
    announce(&f).await;
    let mut screen = Socket::open(&f, &f.cookie).await;
    let watch = Uuid::from_u128(12);
    let before = screen
        .call(SUBSCRIBE, live_selection(f.workspace, watch))
        .await;
    assert_eq!(before["result"]["notices"][0]["run_id"], json!(f.run));
    let producer = super::pane_question_ws::another_cookie(&f).await;
    let deleted = f
        .client
        .post(format!("{}/api/v1/workspace-operations", f.server.url()))
        .header("cookie", producer)
        .json(&json!({"op":"close_pane", "pane_id":f.pane}))
        .send()
        .await
        .unwrap();
    assert!(deleted.status().is_success());
    assert_eq!(live_changed(&mut screen, watch).await["notices"], json!([]));
    assert_eq!(
        screen.call("ping", None).await["result"],
        json!({"pong":true})
    );
    let next_watch = Uuid::from_u128(13);
    let selected = screen
        .call(SUBSCRIBE, live_selection(next, next_watch))
        .await;
    assert_eq!(selected["result"]["watch_id"], json!(next_watch));
    screen.close().await;
    f.finish().await;
}

fn inbox_selection(watch: Uuid) -> Option<Value> {
    Some(json!({"watch_id":watch}))
}

async fn inbox_changed(socket: &mut Socket, watch: Uuid) -> Value {
    timeout(WAIT, async {
        loop {
            let frame = socket.value().await;
            if frame["event"] == "notification_inbox_changed" {
                assert_eq!(frame["watch_id"], json!(watch));
                return frame;
            }
        }
    })
    .await
    .unwrap()
}

#[tokio::test(flavor = "multi_thread", worker_threads = 3)]
async fn notification_inbox_ws_spans_workspaces_and_keeps_live_subscription_independent() {
    use sodashitsu_protocol::notifications::{inbox, live};
    let f = AgentHttpFixture::new().await;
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
    let other_workspace: Uuid = serde_json::from_value(other["workspace_id"].clone()).unwrap();
    let other_pane: Uuid = serde_json::from_value(other["pane_id"].clone()).unwrap();
    let (_, child) = super::child_scope(&f.server, &f.secret(), other_pane).await;
    let other_run = child.target.run_id;
    let mut screen = Socket::open(&f, &f.cookie).await;
    let live_watch = Uuid::from_u128(10);
    let inbox_watch = Uuid::from_u128(11);
    assert_eq!(
        screen
            .call(live::SUBSCRIBE, live_selection(f.workspace, live_watch))
            .await["result"]["notices"],
        json!([])
    );
    assert_eq!(
        screen
            .call(inbox::SUBSCRIBE, inbox_selection(inbox_watch))
            .await["result"]["notices"],
        json!([])
    );
    announce(&f).await;
    let first = inbox_changed(&mut screen, inbox_watch).await;
    assert_eq!(first["notices"][0]["workspace_id"], json!(f.workspace));
    let reporter = prompt_reporter(&f, other_pane, other_run).await;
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
    let both = inbox_changed(&mut screen, inbox_watch).await;
    let rows = both["notices"].as_array().unwrap();
    assert_eq!(rows.len(), 2);
    assert!(
        rows.iter()
            .any(|row| row["workspace_id"] == json!(f.workspace) && row["run_id"] == json!(f.run))
    );
    assert!(
        rows.iter()
            .any(|row| row["workspace_id"] == json!(other_workspace)
                && row["run_id"] == json!(other_run))
    );
    assert_eq!(
        screen
            .call(inbox::UNSUBSCRIBE, inbox_selection(inbox_watch))
            .await["result"],
        json!({"watch_id":inbox_watch})
    );
    let input = screen
        .call(
            "pane_input",
            Some(json!({"pane_id":f.pane,"run_id":f.run,"data_base64":"Cg"})),
        )
        .await;
    assert_eq!(input["result"]["accepted_bytes"], 1);
    let changed = live_changed(&mut screen, live_watch).await;
    assert_eq!(changed["notices"], json!([]));
    screen.close().await;
    f.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 3)]
async fn notification_inbox_ws_cancels_pending_replaces_and_ignores_old_unsubscribe() {
    use sodashitsu_protocol::notifications::inbox;
    let f = AgentHttpFixture::new().await;
    let mut screen = Socket::open(&f, &f.cookie).await;
    let (held, release) = f
        .server
        .shared
        .notifications
        .pause(Point::BeforeInboxCandidate);
    let old = Uuid::from_u128(20);
    let pending = screen
        .send_call(inbox::SUBSCRIBE, inbox_selection(old))
        .await;
    timeout(WAIT, held).await.unwrap().unwrap();
    let unsub = screen
        .send_call(inbox::UNSUBSCRIBE, inbox_selection(old))
        .await;
    rejected(screen.reply(pending).await, "unavailable");
    assert_eq!(screen.reply(unsub).await["result"], json!({"watch_id":old}));
    let new = Uuid::from_u128(21);
    assert_eq!(
        screen.call(inbox::SUBSCRIBE, inbox_selection(new)).await["result"]["watch_id"],
        json!(new)
    );
    assert_eq!(
        screen.call(inbox::UNSUBSCRIBE, inbox_selection(old)).await["result"],
        json!({"watch_id":old})
    );
    release.send(()).unwrap();
    announce(&f).await;
    let event = inbox_changed(&mut screen, new).await;
    assert_eq!(event["notices"][0]["run_id"], json!(f.run));
    screen.close().await;
    f.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 3)]
async fn notification_inbox_ws_revokes_held_candidate_at_logout() {
    use sodashitsu_protocol::notifications::inbox;
    let f = AgentHttpFixture::new().await;
    let cookie = super::pane_question_ws::another_cookie(&f).await;
    let mut screen = Socket::open(&f, &cookie).await;
    let (held, release) = f
        .server
        .shared
        .notifications
        .pause(Point::BeforeInboxCandidate);
    let pending = screen
        .send_call(inbox::SUBSCRIBE, inbox_selection(Uuid::from_u128(31)))
        .await;
    timeout(WAIT, held).await.unwrap().unwrap();
    let response = f
        .client
        .post(format!("{}/api/v1/logout", f.server.url()))
        .header("cookie", cookie)
        .send()
        .await
        .unwrap();
    assert!(response.status().is_success());
    release.send(()).unwrap();
    screen.closed_without_reply(pending).await;
    f.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 3)]
async fn notification_inbox_ws_replaces_pending_and_rechecks_stale_candidates() {
    use sodashitsu_protocol::notifications::inbox;
    let f = AgentHttpFixture::new().await;
    let mut screen = Socket::open(&f, &f.cookie).await;
    let old = Uuid::from_u128(40);
    let new = Uuid::from_u128(41);
    let (held, release) = f
        .server
        .shared
        .notifications
        .pause(Point::BeforeInboxCandidate);
    let first = screen
        .send_call(inbox::SUBSCRIBE, inbox_selection(old))
        .await;
    timeout(WAIT, held).await.unwrap().unwrap();
    let second = screen
        .send_call(inbox::SUBSCRIBE, inbox_selection(new))
        .await;
    rejected(screen.reply(first).await, "unavailable");
    assert_eq!(screen.reply(second).await["result"]["watch_id"], json!(new));
    release.send(()).unwrap();

    let (held, release) = f
        .server
        .shared
        .notifications
        .pause(Point::BeforeInboxCandidate);
    announce(&f).await;
    timeout(WAIT, held).await.unwrap().unwrap();
    let secret = f.secret();
    let lease = f
        .server
        .shared
        .clients
        .register(&f.server.shared.auth, secret.clone())
        .unwrap();
    let grant = lease.grant(&f.server.shared.auth).unwrap();
    f.server
        .shared
        .panes
        .call(
            secret,
            Operation::Input(f.pane, f.run, grant, b"\n".to_vec()),
        )
        .await
        .unwrap();
    release.send(()).unwrap();
    // The stale waiting candidate must not be sent after its run input retired it.
    let heartbeat = screen.send_call("ping", None).await;
    timeout(WAIT, async {
        loop {
            let frame = screen.value().await;
            if frame["event"] == inbox::CHANGED {
                assert_eq!(frame["watch_id"], json!(new));
                assert_eq!(frame["notices"], json!([]));
            }
            if frame["id"] == heartbeat {
                break;
            }
        }
    })
    .await
    .unwrap();
    drop(lease);
    screen.close().await;
    f.finish().await;
}
