use super::{
    pane_question_ws::{Socket, another_cookie},
    *,
};
use sodashitsu_agent_usage::Sources;
use std::{
    fs,
    sync::{Arc, mpsc},
    time::Duration,
};
use tokio::{sync::Notify, time::timeout};

const METHOD: &str = "agent_conversation";
const QUICK: Duration = Duration::from_secs(3);

async fn report(f: &AgentHttpFixture, id: &str) {
    report_engine(f, Engine::Claude, id).await;
}

async fn report_engine(f: &AgentHttpFixture, engine: Engine, id: &str) {
    let (address, mut invocation) = child_scope(&f.server, &f.secret(), f.pane).await;
    invocation.operation = start(engine, id);
    assert_eq!(
        invoke(&address, &invocation).await,
        Reply::ReportAccepted(invocation.target)
    );
}

async fn fixture() -> AgentHttpFixture {
    let f = AgentHttpFixture::new().await;
    let directory = f.root.join(".claude/projects/workspace");
    fs::create_dir_all(&directory).unwrap();
    for (id, text) in [(A_SESSION, "元の会話"), (B_SESSION, "新しい会話")] {
        let record = json!({"sessionId":id,"message":{"role":"user","content":text}});
        fs::write(directory.join(format!("{id}.jsonl")), format!("{record}\n")).unwrap();
    }
    f.server
        .shared
        .agent_usage
        .fixture_sources(Sources::new(Some(f.root.clone()), None, None));
    f
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn selected_child_is_scoped_to_connection_parent_and_survives_stop() {
    let f = fixture().await;
    report(&f, A_SESSION).await;
    let (address, mut invocation) = child_scope(&f.server, &f.secret(), f.pane).await;
    invocation.operation = super::subagents::start_child(A_SESSION, "child", "Explore");
    assert_eq!(
        invoke(&address, &invocation).await,
        Reply::ReportAccepted(invocation.target)
    );
    let listing = super::subagents::inspect(&f, f.target()).await.0;
    let revision = listing["report_revision"].as_str().unwrap();
    let mut owner = Socket::open(&f, &f.cookie).await;
    let mut other = Socket::open(&f, &f.cookie).await;
    let input = json!({"workspace_id":f.workspace,"pane_id":f.pane,"run_id":f.run,"agent_id":"child","report_revision":revision});
    let opened = owner
        .call("child_transcript_open", Some(input.clone()))
        .await;
    let selection = opened["result"]["selection_id"]
        .as_str()
        .unwrap()
        .to_owned();
    let pending = owner
        .call(
            "child_transcript_read",
            Some(json!({"selection_id":selection})),
        )
        .await;
    assert_eq!(pending["result"]["status"], "pending");
    assert!(pending["result"]["cursor"].is_null());
    assert!(
        other
            .call(
                "child_transcript_read",
                Some(json!({"selection_id":selection}))
            )
            .await["error"]
            .is_object()
    );
    let directory = f
        .root
        .join(".claude/projects/workspace")
        .join(A_SESSION)
        .join("subagents");
    fs::create_dir_all(&directory).unwrap();
    let child = directory.join("agent-child.jsonl");
    fs::write(&child, format!("{}\n{}\n", json!({"type":"user","message":{"content":"prompt"}}), json!({"type":"assistant","message":{"content":[{"type":"tool_use","name":"Bash","input":{"command":"pwd"}}]}}))).unwrap();
    let page = owner
        .call(
            "child_transcript_read",
            Some(json!({"selection_id":selection})),
        )
        .await;
    assert_eq!(page["result"]["status"], "ok");
    assert_eq!(page["result"]["entries"][0]["kind"], "prompt");
    assert_eq!(page["result"]["entries"][1]["name"], "Bash");
    assert_eq!(page["result"]["running"], true);
    invocation.operation = Invocation::AgentReport(Event::Subagent {
        session: SessionId::parse(A_SESSION).unwrap(),
        event: sodashitsu_protocol::subagent_report::Event::Stop {
            id: sodashitsu_protocol::subagent_report::Id::parse("child").unwrap(),
        },
    });
    assert_eq!(
        invoke(&address, &invocation).await,
        Reply::ReportAccepted(invocation.target)
    );
    assert!(
        other
            .call("child_transcript_open", Some(input.clone()))
            .await["error"]
            .is_object()
    );
    let stopped = owner
        .call(
            "child_transcript_read",
            Some(json!({"selection_id":selection,"cursor":page["result"]["cursor"]})),
        )
        .await;
    assert_eq!(stopped["result"]["running"], false);
    assert_eq!(stopped["result"]["status"], "ok");
    let closed = owner
        .call(
            "child_transcript_close",
            Some(json!({"selection_id":selection})),
        )
        .await;
    assert_eq!(closed["result"]["selection_id"], selection);
    assert!(
        owner
            .call(
                "child_transcript_read",
                Some(json!({"selection_id":selection}))
            )
            .await["error"]
            .is_object()
    );
    invocation.operation = super::subagents::start_child(A_SESSION, "child", "Explore");
    assert_eq!(
        invoke(&address, &invocation).await,
        Reply::ReportAccepted(invocation.target)
    );
    let reopened = owner.call("child_transcript_open", Some(input)).await;
    let selection = reopened["result"]["selection_id"]
        .as_str()
        .unwrap()
        .to_owned();
    report(&f, B_SESSION).await;
    report(&f, A_SESSION).await;
    assert!(
        owner
            .call(
                "child_transcript_read",
                Some(json!({"selection_id":selection}))
            )
            .await["error"]
            .is_object()
    );
    f.finish().await;
}

fn params(f: &AgentHttpFixture, session: &str) -> Value {
    json!({"workspace_id":f.workspace,"pane_id":f.pane,"run_id":f.run,"kind":"claude","session_id":session})
}

fn rejected(reply: Value, code: &str) {
    assert_eq!(reply["error"], json!({"code":code}));
    assert!(reply.get("result").is_none());
}

fn hold_open_record(f: &AgentHttpFixture) -> (Arc<Notify>, Arc<Notify>, mpsc::Sender<()>) {
    let opened = Arc::new(Notify::new());
    let cancelled = Arc::new(Notify::new());
    let (release, wait_for_release) = mpsc::channel();
    let sources = Sources::new(Some(f.root.clone()), None, None);
    sources.after_conversation_open_for_test({
        let opened = opened.clone();
        let cancelled = cancelled.clone();
        move |context| {
            opened.notify_one();
            assert!(context.wait(Duration::from_secs(8)).is_err());
            cancelled.notify_one();
            let _ = wait_for_release.recv_timeout(Duration::from_secs(8));
        }
    });
    f.server.shared.agent_usage.fixture_sources(sources);
    (opened, cancelled, release)
}

async fn page(socket: &mut Socket, f: &AgentHttpFixture, session: &str, text: &str) {
    let value = socket.call(METHOD, Some(params(f, session))).await;
    assert_eq!(value["result"]["session_id"], session);
    assert_eq!(value["result"]["messages"][0]["text"], text);
    assert_eq!(value["result"]["kind"], "claude");
    assert_eq!(value["result"]["next"], Value::Null);
    assert!(!value.to_string().contains(".jsonl"));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn current_conversation_socket_rejects_missing_and_stale_reports_and_accepts_its_cursor() {
    let f = fixture().await;
    let mut screen = Socket::open(&f, &f.cookie).await;
    rejected(
        screen.call(METHOD, Some(params(&f, A_SESSION))).await,
        "agent_not_found",
    );
    let mut invalid = params(&f, A_SESSION);
    invalid["path"] = json!("arbitrary.jsonl");
    rejected(screen.call(METHOD, Some(invalid)).await, "invalid_request");
    report(&f, A_SESSION).await;
    rejected(
        screen.call(METHOD, Some(params(&f, B_SESSION))).await,
        "agent_changed",
    );
    let read = screen.call(METHOD, Some(params(&f, A_SESSION))).await;
    assert_eq!(read["result"]["messages"][0]["text"], "元の会話");
    let mut continued = params(&f, A_SESSION);
    continued["cursor"] = read["result"]["end"].clone();
    let eof = screen.call(METHOD, Some(continued)).await;
    assert_eq!(eof["result"]["messages"], json!([]));
    assert_eq!(eof["result"]["end"], read["result"]["end"]);
    screen.close().await;
    f.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn current_conversation_source_watches_coexist_and_unwatch_is_local() {
    const WATCH: &str = "agent_conversation_source_watch";
    const UNWATCH: &str = "agent_conversation_source_unwatch";
    let f = fixture().await;
    let mut screen = Socket::open(&f, &f.cookie).await;
    let watch = |subscription_id| {
        json!({
            "workspace_id":f.workspace,"pane_id":f.pane,"run_id":f.run,"subscription_id":subscription_id,
        })
    };
    let first = Uuid::from_u128(1);
    assert_eq!(
        screen.call(WATCH, Some(watch(first))).await["result"],
        json!({"subscription_id":first,"source":null})
    );
    report(&f, A_SESSION).await;
    assert_eq!(
        screen.value().await,
        json!({"event":"agent_conversation_source_changed","subscription_id":first})
    );

    let second = Uuid::from_u128(2);
    let newest = Uuid::from_u128(3);
    let ordinary_dialog = Uuid::from_u128(5);
    for subscription in [second, newest, ordinary_dialog] {
        assert_eq!(
            screen.call(WATCH, Some(watch(subscription))).await["result"],
            json!({"subscription_id":subscription,"source":{"kind":"claude","session_id":A_SESSION}})
        );
    }
    // Reusing an ID replaces only that ID, without disturbing the other watches.
    assert_eq!(
        screen.call(WATCH, Some(watch(newest))).await["result"]["subscription_id"],
        json!(newest)
    );
    let mut invalid = watch(Uuid::from_u128(4));
    invalid["run_id"] = json!(Uuid::from_u128(99));
    rejected(screen.call(WATCH, Some(invalid)).await, "agent_changed");
    assert_eq!(
        screen
            .call(UNWATCH, Some(json!({"subscription_id":second})))
            .await["result"],
        json!({"removed":true})
    );
    report(&f, B_SESSION).await;
    let mut observed = vec![screen.value().await, screen.value().await];
    observed.sort_by_key(|event| event["subscription_id"].as_str().unwrap().to_owned());
    assert_eq!(
        observed,
        vec![
            json!({"event":"agent_conversation_source_changed","subscription_id":newest}),
            json!({"event":"agent_conversation_source_changed","subscription_id":ordinary_dialog}),
        ]
    );
    assert!(
        timeout(Duration::from_millis(200), screen.value())
            .await
            .is_err()
    );
    assert_eq!(
        screen.call(WATCH, Some(watch(first))).await["result"]["source"]["session_id"],
        B_SESSION
    );
    assert_eq!(
        screen
            .call(UNWATCH, Some(json!({"subscription_id":first})))
            .await["result"],
        json!({"removed":true})
    );
    report(&f, A_SESSION).await;
    assert!(
        timeout(Duration::from_millis(200), screen.value())
            .await
            .is_err()
    );
    assert_eq!(
        screen.call("ping", None).await["result"],
        json!({"pong":true})
    );
    screen.close().await;
    f.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn current_conversation_does_not_read_a_different_engine_with_the_same_id() {
    let f = fixture().await;
    let session = "11111111-1111-4111-8111-111111111111";
    let claude_file = f
        .root
        .join(format!(".claude/projects/workspace/{session}.jsonl"));
    let claude = json!({"sessionId":session,"message":{"role":"user","content":"Claude の会話"}});
    fs::write(claude_file, format!("{claude}\n")).unwrap();
    let codex_dir = f.root.join(".codex/sessions/2026/11/20");
    fs::create_dir_all(&codex_dir).unwrap();
    let codex_file = codex_dir.join(format!("rollout-2026-11-20T00-00-00-{session}.jsonl"));
    let meta = json!({"type":"session_meta","payload":{"id":session}});
    let codex = json!({"type":"response_item","payload":{"role":"user","content":[
        {"type":"input_text","text":"Codex の会話"}
    ]}});
    fs::write(codex_file, format!("{meta}\n{codex}\n")).unwrap();

    let mut socket = Socket::open(&f, &f.cookie).await;
    report_engine(&f, Engine::Claude, session).await;
    page(&mut socket, &f, session, "Claude の会話").await;

    // The stale request is sent only after the replacement report is accepted.
    report_engine(&f, Engine::Codex, session).await;
    rejected(
        socket.call(METHOD, Some(params(&f, session))).await,
        "agent_changed",
    );
    let mut current = params(&f, session);
    current["kind"] = json!("codex");
    let reply = socket.call(METHOD, Some(current)).await;
    assert_eq!(reply["result"]["kind"], "codex");
    assert_eq!(reply["result"]["session_id"], session);
    assert_eq!(reply["result"]["messages"][0]["text"], "Codex の会話");
    socket.close().await;
    f.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn current_conversation_socket_keeps_input_live_and_shares_capacity_until_cancelled() {
    let f = fixture().await;
    report(&f, A_SESSION).await;
    let reads = &f.server.shared.agent_usage;
    let mut first = Socket::open(&f, &f.cookie).await;
    let mut third = Socket::open(&f, &f.cookie).await;
    let one = reads.read_fixture();
    let one_id = first.send_call(METHOD, Some(params(&f, A_SESSION))).await;
    timeout(QUICK, one.ready.notified()).await.unwrap();
    assert_eq!(first.call("ping", None).await["result"]["pong"], true);
    rejected(
        first.call(METHOD, Some(params(&f, A_SESSION))).await,
        "capacity",
    );
    let two = reads.read_fixture();
    let usage = tokio::spawn(f.post("usage").json(&f.target()).send());
    timeout(QUICK, two.ready.notified()).await.unwrap();
    rejected(
        third.call(METHOD, Some(params(&f, A_SESSION))).await,
        "capacity",
    );

    report(&f, B_SESSION).await;
    timeout(QUICK, one.exited.notified()).await.unwrap();
    timeout(QUICK, two.exited.notified()).await.unwrap();
    rejected(first.reply(one_id).await, "agent_changed");
    let usage = usage.await.unwrap().unwrap();
    assert_eq!(usage.status(), StatusCode::CONFLICT);
    assert_eq!(
        usage.json::<Value>().await.unwrap(),
        json!({"error":{"code":"agent_changed"}})
    );
    timeout(QUICK, reads.wait_for_read_capacity())
        .await
        .unwrap();
    page(&mut third, &f, B_SESSION, "新しい会話").await;
    first.close().await;
    third.close().await;
    f.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn current_conversation_socket_checks_the_report_at_final_transport_acceptance() {
    let f = fixture().await;
    report(&f, A_SESSION).await;
    let mut screen = Socket::open(&f, &f.cookie).await;
    let shared = &f.server.shared;
    let caller = shared.agents.caller(f.secret()).unwrap();
    let target = sodashitsu_agent_observation::Request::new(f.workspace, f.pane, f.run).unwrap();
    let scope = shared
        .panes
        .binding_scope(shared.agents.bind(caller, target).unwrap())
        .await
        .unwrap();
    // Keep a real waiter on the old generation alive without polling it after
    // retirement. A failed weak upgrade cannot hide a missing open-state check.
    let mut retired = Box::pin(scope.report_ended());
    assert!(futures_util::poll!(&mut retired).is_pending());

    let gate = shared.agent_usage.publication_fixture();
    let id = screen.send_call(METHOD, Some(params(&f, A_SESSION))).await;
    timeout(QUICK, gate.ready.notified()).await.unwrap();
    report(&f, B_SESSION).await;
    gate.resume.notify_one();
    rejected(screen.reply(id).await, "agent_changed");
    timeout(QUICK, retired).await.unwrap();
    page(&mut screen, &f, B_SESSION, "新しい会話").await;
    screen.close().await;
    f.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn current_conversation_socket_checks_the_run_at_the_final_transport_acceptance() {
    let mut f = fixture().await;
    report(&f, A_SESSION).await;
    let mut screen = Socket::open(&f, &f.cookie).await;
    let gate = f.server.shared.agent_usage.publication_fixture();
    let id = screen.send_call(METHOD, Some(params(&f, A_SESSION))).await;
    timeout(QUICK, gate.ready.notified()).await.unwrap();
    let stop = f
        .client
        .post(format!("{}/api/v1/panes/{}/stop", f.server.url(), f.pane))
        .header("cookie", &f.cookie)
        .header("soda-connection-id", &screen.id)
        .header("soda-run-id", f.run.to_string())
        .send()
        .await
        .unwrap();
    assert_eq!(stop.status(), StatusCode::OK);
    gate.resume.notify_one();
    rejected(screen.reply(id).await, "agent_changed");

    let start = f
        .client
        .post(format!("{}/api/v1/panes/{}/start", f.server.url(), f.pane))
        .header("cookie", &f.cookie)
        .send()
        .await
        .unwrap();
    assert_eq!(start.status(), StatusCode::OK);
    let status: Value = f
        .client
        .get(format!("{}/api/v1/panes/{}/status", f.server.url(), f.pane))
        .header("cookie", &f.cookie)
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    let next = status["run_id"].as_str().unwrap().parse().unwrap();
    assert_ne!(f.run, next);
    f.run = next;
    report(&f, B_SESSION).await;
    page(&mut screen, &f, B_SESSION, "新しい会話").await;
    screen.close().await;
    f.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn current_conversation_socket_cancels_records_on_close_logout_and_deadline() {
    let f = fixture().await;
    report(&f, A_SESSION).await;
    let reads = &f.server.shared.agent_usage;
    let mut screen = Socket::open(&f, &f.cookie).await;
    let (opened, cancelled, release) = hold_open_record(&f);
    screen.send_call(METHOD, Some(params(&f, A_SESSION))).await;
    timeout(QUICK, opened.notified()).await.unwrap();
    screen.close().await;
    timeout(QUICK, cancelled.notified()).await.unwrap();
    assert!(
        timeout(Duration::from_millis(60), reads.wait_for_read_capacity())
            .await
            .is_err()
    );
    release.send(()).unwrap();
    timeout(QUICK, reads.wait_for_read_capacity())
        .await
        .unwrap();
    let mut screen = Socket::open(&f, &f.cookie).await;
    page(&mut screen, &f, A_SESSION, "元の会話").await;

    let deadline = reads.read_fixture();
    let expired = screen.send_call(METHOD, Some(params(&f, A_SESSION))).await;
    timeout(QUICK, deadline.ready.notified()).await.unwrap();
    timeout(Duration::from_secs(6), deadline.exited.notified())
        .await
        .unwrap();
    rejected(screen.reply(expired).await, "agent_cancelled");
    timeout(QUICK, reads.wait_for_read_capacity())
        .await
        .unwrap();
    page(&mut screen, &f, A_SESSION, "元の会話").await;

    let next_cookie = another_cookie(&f).await;
    let logged_out = reads.read_fixture();
    let stale = screen.send_call(METHOD, Some(params(&f, A_SESSION))).await;
    timeout(QUICK, logged_out.ready.notified()).await.unwrap();
    let response = f
        .client
        .post(format!("{}/api/v1/logout", f.server.url()))
        .header("cookie", &f.cookie)
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    screen.closed_without_reply(stale).await;
    timeout(QUICK, logged_out.exited.notified()).await.unwrap();
    timeout(QUICK, reads.wait_for_read_capacity())
        .await
        .unwrap();
    let mut next = Socket::open(&f, &next_cookie).await;
    page(&mut next, &f, A_SESSION, "元の会話").await;
    next.close().await;
    f.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn current_conversation_socket_shutdown_joins_the_record_worker() {
    let f = fixture().await;
    report(&f, A_SESSION).await;
    let mut screen = Socket::open(&f, &f.cookie).await;
    let (opened, cancelled, release) = hold_open_record(&f);
    let id = screen.send_call(METHOD, Some(params(&f, A_SESSION))).await;
    timeout(QUICK, opened.notified()).await.unwrap();
    let mut stopped = tokio::spawn(f.finish());
    screen.closed_without_reply(id).await;
    timeout(QUICK, cancelled.notified()).await.unwrap();
    assert!(
        timeout(Duration::from_millis(60), &mut stopped)
            .await
            .is_err()
    );
    release.send(()).unwrap();
    timeout(QUICK, stopped).await.unwrap().unwrap();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn copilot_conversation_rechecks_the_report_after_encoding_and_binds_cursor_to_file() {
    let f = AgentHttpFixture::new().await;
    let record = |session, text| {
        let path = f.root.join(".copilot/session-state").join(session);
        fs::create_dir_all(&path).unwrap();
        let header = json!({"type":"session.start","data":{"sessionId":session}});
        let message = json!({"type":"user.message","data":{"content":text}});
        let name = path.join("events.jsonl");
        fs::write(&name, format!("{header}\n{message}\n")).unwrap();
        name
    };
    let _ = record(COPILOT_A, "old Copilot conversation");
    let now = record(COPILOT_B, "current Copilot conversation");
    let shared = &f.server.shared;
    shared
        .agent_usage
        .fixture_sources(Sources::new(Some(f.root.clone()), None, None));
    let (address, mut invocation) = child_scope(&f.server, &f.secret(), f.pane).await;
    invocation.operation = Invocation::AgentReport(Event::CopilotStart {
        session: CopilotSessionId::parse(COPILOT_A).unwrap(),
    });
    assert_eq!(
        invoke(&address, &invocation).await,
        Reply::ReportAccepted(invocation.target)
    );
    let params = |session| json!({"workspace_id":f.workspace,"pane_id":f.pane,"run_id":f.run,"kind":"copilot","session_id":session});
    let mut socket = Socket::open(&f, &f.cookie).await;
    let gate = shared.agent_usage.publication_fixture();
    let pending = socket.send_call(METHOD, Some(params(COPILOT_A))).await;
    timeout(QUICK, gate.ready.notified()).await.unwrap();
    invocation.operation = Invocation::AgentReport(Event::CopilotStart {
        session: CopilotSessionId::parse(COPILOT_B).unwrap(),
    });
    assert_eq!(
        invoke(&address, &invocation).await,
        Reply::ReportAccepted(invocation.target)
    );
    gate.resume.notify_one();
    rejected(socket.reply(pending).await, "agent_changed");

    let next = socket.call(METHOD, Some(params(COPILOT_B))).await;
    assert_eq!(
        next["result"]["messages"][0]["text"],
        "current Copilot conversation"
    );
    assert_eq!(next["result"]["kind"], "copilot");
    let subscription = Uuid::new_v4();
    let watched = socket.call("agent_conversation_source_watch", Some(json!({
        "workspace_id":f.workspace,"pane_id":f.pane,"run_id":f.run,"subscription_id":subscription,
    }))).await;
    assert_eq!(
        watched["result"],
        json!({"subscription_id":subscription,
        "source":{"kind":"copilot","session_id":COPILOT_B}})
    );
    let mut old_cursor = params(COPILOT_B);
    old_cursor["cursor"] = next["result"]["end"].clone();
    let replacement = now.with_file_name("replacement.jsonl");
    let other_header = json!({"type":"session.start","data":{"sessionId":COPILOT_C}});
    let other_row =
        json!({"type":"user.message","data":{"content":"other--- Copilot conversation + more"}});
    fs::write(&replacement, format!("{other_header}\n{other_row}\n")).unwrap();
    fs::rename(replacement, now).unwrap();
    rejected(socket.call(METHOD, Some(old_cursor)).await, "agent_changed");
    rejected(
        socket.call(METHOD, Some(params(COPILOT_B))).await,
        "agent_not_found",
    );
    rejected(
        socket
            .call("work_export_start", Some(params(COPILOT_B)))
            .await,
        "invalid_request",
    );
    let mut forged = params(COPILOT_B);
    forged["kind"] = json!("codex");
    rejected(
        socket.call("work_export_start", Some(forged)).await,
        "agent_changed",
    );
    socket.close().await;
    f.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn child_usage_selection_requires_live_success_and_rechecks_before_publication() {
    let f = fixture().await;
    report(&f, A_SESSION).await;
    let (address, mut invocation) = child_scope(&f.server, &f.secret(), f.pane).await;
    invocation.operation = super::subagents::start_child(A_SESSION, "child", "Explore");
    assert_eq!(
        invoke(&address, &invocation).await,
        Reply::ReportAccepted(invocation.target)
    );
    let listing = super::subagents::inspect(&f, f.target()).await.0;
    let revision = listing["report_revision"].as_str().unwrap();
    let input = json!({"workspace_id":f.workspace,"pane_id":f.pane,"run_id":f.run,"agent_id":"child","report_revision":revision});
    let directory = f
        .root
        .join(".claude/projects/workspace")
        .join(A_SESSION)
        .join("subagents");
    fs::create_dir_all(&directory).unwrap();
    fs::write(directory.join("agent-child.jsonl"), format!("{}\n", json!({"type":"assistant","timestamp":"2090-01-01T00:00:00Z","message":{"id":"message","usage":{"input_tokens":7,"output_tokens":2,"cache_read_input_tokens":0,"cache_creation_input_tokens":5}}}))).unwrap();
    let mut owner = Socket::open(&f, &f.cookie).await;
    let mut delayed = Socket::open(&f, &f.cookie).await;
    let selection =
        owner.call("child_usage_open", Some(input.clone())).await["result"]["selection_id"]
            .as_str()
            .unwrap()
            .to_owned();
    let never_read =
        owner.call("child_usage_open", Some(input.clone())).await["result"]["selection_id"]
            .as_str()
            .unwrap()
            .to_owned();
    let other = delayed.call("child_usage_open", Some(input)).await["result"]["selection_id"]
        .as_str()
        .unwrap()
        .to_owned();
    assert!(
        owner
            .call(
                "child_transcript_read",
                Some(json!({"selection_id":selection}))
            )
            .await["error"]
            .is_object()
    );
    let first = owner
        .call("child_usage_read", Some(json!({"selection_id":selection})))
        .await;
    assert_eq!(first["result"]["usage"]["tokens"]["input"], 7);
    assert_eq!(first["result"]["running"], true);
    let gate = f.server.shared.agent_usage.publication_fixture();
    let pending = delayed
        .send_call("child_usage_read", Some(json!({"selection_id":other})))
        .await;
    timeout(QUICK, gate.ready.notified()).await.unwrap();
    invocation.operation = Invocation::AgentReport(Event::Subagent {
        session: SessionId::parse(A_SESSION).unwrap(),
        event: sodashitsu_protocol::subagent_report::Event::Stop {
            id: sodashitsu_protocol::subagent_report::Id::parse("child").unwrap(),
        },
    });
    assert_eq!(
        invoke(&address, &invocation).await,
        Reply::ReportAccepted(invocation.target)
    );
    gate.resume.notify_one();
    rejected(delayed.reply(pending).await, "agent_changed");
    let unissued = delayed
        .call("child_usage_read", Some(json!({"selection_id":other})))
        .await;
    assert_eq!(unissued["result"]["status"], "unavailable");
    assert!(unissued["result"]["usage"].is_null());
    let never = owner
        .call("child_usage_read", Some(json!({"selection_id":never_read})))
        .await;
    assert_eq!(never["result"]["status"], "unavailable");
    assert!(never["result"]["usage"].is_null());
    let stopped = owner
        .call("child_usage_read", Some(json!({"selection_id":selection})))
        .await;
    assert_eq!(stopped["result"]["running"], false);
    assert_eq!(stopped["result"]["usage"]["partial"], true);
    assert_eq!(stopped["result"]["usage"]["tokens"]["input"], 7);
    delayed.close().await;
    owner.close().await;
    f.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn codex_children_reply_is_revoked_when_parent_report_clears() {
    let f = fixture().await;
    report_engine(&f, Engine::Codex, A_SESSION).await;
    let mut screen = Socket::open(&f, &f.cookie).await;
    let gate = f.server.shared.agent_usage.publication_fixture();
    let id = screen
        .send_call(
            "codex_subagents",
            Some(json!({"workspace_id":f.workspace,"pane_id":f.pane,"run_id":f.run})),
        )
        .await;
    timeout(QUICK, gate.ready.notified()).await.unwrap();
    let (address, mut invocation) = child_scope(&f.server, &f.secret(), f.pane).await;
    invocation.operation = end(Engine::Codex, A_SESSION);
    assert_eq!(
        invoke(&address, &invocation).await,
        Reply::ReportAccepted(invocation.target)
    );
    gate.resume.notify_one();
    rejected(screen.reply(id).await, "agent_changed");
    screen.close().await;
    f.finish().await;
}

// Exercise a real local WS and a foreground reporting process. The isolated
// rollout files are the same authority used by the production scanner.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn codex_selected_grants_are_purpose_specific_and_reject_rebirth_and_stale_flush() {
    let _control_test = crate::runtime::agent_summary::catalog::codex::TEST_CONTROL_LOCK
        .lock()
        .await;
    use base64::{Engine as _, engine::general_purpose::URL_SAFE_NO_PAD};
    use std::{io::Write, os::unix::fs::PermissionsExt};
    const PARENT: &str = "11111111-1111-4111-8111-111111111111";
    const CHILD: &str = "22222222-2222-4222-8222-222222222222";
    let f = AgentHttpFixture::new().await;
    let mut ws = Socket::open(&f, &f.cookie).await;
    let created = f
        .client
        .post(format!("{}/api/v1/workspaces", f.server.url()))
        .header("cookie", &f.cookie)
        .json(&json!({"cwd":f.root,"shell":"/bin/sh"}))
        .send()
        .await
        .unwrap();
    assert_eq!(created.status(), StatusCode::CREATED);
    let created: Value = created.json().await.unwrap();
    let workspace: Uuid = created["workspace_id"].as_str().unwrap().parse().unwrap();
    let pane: Uuid = created["pane_id"].as_str().unwrap().parse().unwrap();
    let (_, mut claim) = child_scope(&f.server, &f.secret(), pane).await;
    let run = claim.target.run_id;
    claim.operation = start(Engine::Codex, PARENT);
    let directory = f.root.join(".codex/sessions/2026/01/01");
    fs::create_dir_all(&directory).unwrap();
    let parent = directory.join(format!("rollout-2026-01-01T00-00-00-{PARENT}.jsonl"));
    let child = directory.join(format!("rollout-2026-01-01T00-00-00-{CHILD}.jsonl"));
    let event = |id: &str, kind: &str, at: &str| {
        format!(
            "{}\n",
            json!({"type":"event_msg","timestamp":at,"payload":{"type":"item_completed","thread_id":PARENT,"item":{"type":"SubAgentActivity","id":id,"agent_thread_id":CHILD,"kind":kind}}})
        )
    };
    fs::write(
        &parent,
        format!(
            "{}\n{}",
            json!({"type":"session_meta","payload":{"id":PARENT,"cwd":f.root}}),
            event("start", "started", "2026-01-01T00:00:01Z")
        ),
    )
    .unwrap();
    fs::write(&child, format!("{}\n{}\n{}\n", json!({"type":"session_meta","payload":{"id":CHILD,"source":{"subagent":{"thread_spawn":{"parent_thread_id":PARENT}}}}}), json!({"type":"response_item","timestamp":"2026-01-01T00:00:02Z","payload":{"type":"message","role":"assistant","content":[{"type":"output_text","text":"child answer"}]}}), json!({"type":"token_usage_record","timestamp":"2026-01-01T00:00:02Z","payload":{"thread_id":CHILD,"response_id":"r1","usage":{"input_tokens":10,"output_tokens":2,"total_tokens":12,"cached_input_tokens":0,"reasoning_output_tokens":1}}}))).unwrap();
    f.server
        .shared
        .agent_usage
        .fixture_sources(Sources::new(Some(f.root.clone()), None, None));
    let codex = f.root.join("codex");
    fs::copy("/usr/bin/python3", &codex).unwrap();
    fs::set_permissions(&codex, fs::Permissions::from_mode(0o700)).unwrap();
    let script = f.root.join("codex-agent.py");
    fs::write(
        &script,
        r#"import os,pathlib,socket,sys,time
claim,ready=sys.argv[1:]
with socket.socket(socket.AF_UNIX,socket.SOCK_STREAM) as peer:
 peer.connect('\0'+os.environ['SODA_PANE_SOCKET'])
 peer.sendall(pathlib.Path(claim).read_bytes())
 result=peer.makefile('rb').readline()
pathlib.Path(ready).write_bytes(result)
while True: time.sleep(.1)
"#,
    )
    .unwrap();
    let claim_path = f.root.join("codex-claim");
    let ready = f.root.join("codex-ready");
    fs::write(&claim_path, claim.encode()).unwrap();
    let command = format!(
        "{} {} {} {}\n",
        codex.display(),
        script.display(),
        claim_path.display(),
        ready.display()
    );
    let input = ws.call("pane_input", Some(json!({"pane_id":pane,"run_id":run,"data_base64":URL_SAFE_NO_PAD.encode(command.as_bytes())}))).await;
    assert_eq!(input["result"]["accepted_bytes"], command.len(), "{input}");
    timeout(QUICK, async {
        while !ready.exists() {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .unwrap();
    assert_eq!(
        Reply::parse(&fs::read(ready).unwrap()).unwrap(),
        Reply::ReportAccepted(claim.target)
    );
    let target = json!({"workspace_id":workspace,"pane_id":pane,"run_id":run});
    let listed = ws.call("codex_subagents", Some(target.clone())).await;
    assert_eq!(listed["result"]["count"], 1, "{listed}");
    let mut open = target.clone();
    open["agent_id"] = json!(CHILD);
    open["report_revision"] = listed["result"]["source"]["report_revision"].clone();
    let mut other = Socket::open(&f, &f.cookie).await;
    let open_selection = |value: Value| -> String {
        value["result"]["selection_id"]
            .as_str()
            .unwrap_or_else(|| panic!("open failed: {value}"))
            .to_owned()
    };
    let text_success = open_selection(ws.call("child_transcript_open", Some(open.clone())).await);
    let usage_missing = open_selection(ws.call("child_usage_open", Some(open.clone())).await);
    let text_missing = open_selection(ws.call("child_transcript_open", Some(open.clone())).await);
    let usage_success = open_selection(ws.call("child_usage_open", Some(open.clone())).await);
    let text = ws
        .call(
            "child_transcript_read",
            Some(json!({"selection_id":text_success})),
        )
        .await;
    assert_eq!(text["result"]["status"], "ok", "{text}");
    let usage = ws
        .call(
            "child_usage_read",
            Some(json!({"selection_id":usage_success})),
        )
        .await;
    assert_eq!(usage["result"]["status"], "ok", "{usage}");
    assert!(usage["result"]["usage"]["tokens"].is_object());
    // A private fake daemon accepts one preview and exactly one mutation.
    let home = f.root.join(".codex");
    fs::set_permissions(&home, fs::Permissions::from_mode(0o700)).unwrap();
    let control_dir = home.join("app-server-control");
    let daemon_dir = home.join("app-server-daemon");
    fs::create_dir(&control_dir).unwrap();
    fs::create_dir(&daemon_dir).unwrap();
    let daemon_socket = home.join("control.sock");
    let listener = std::os::unix::net::UnixListener::bind(&daemon_socket).unwrap();
    listener.set_nonblocking(true).unwrap();
    fs::set_permissions(&daemon_socket, fs::Permissions::from_mode(0o600)).unwrap();
    std::os::unix::fs::symlink(&daemon_socket, control_dir.join("app-server-control.sock"))
        .unwrap();
    fs::write(
        daemon_dir.join("daemon.pid"),
        json!({"pid":std::process::id()}).to_string(),
    )
    .unwrap();
    let child_file = child.clone();
    let first_request = Uuid::new_v4();
    let daemon = tokio::task::spawn_blocking(move || {
        use tokio_tungstenite::tungstenite::{Message, accept};
        for round in 0..4 {
            let timeout_at = std::time::Instant::now() + Duration::from_secs(8);
            let stream = loop {
                match listener.accept() {
                    Ok((stream, _)) => break stream,
                    Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                        assert!(std::time::Instant::now() < timeout_at);
                        std::thread::sleep(Duration::from_millis(5));
                    }
                    Err(e) => panic!("daemon accept: {e}"),
                }
            };
            stream.set_nonblocking(false).unwrap();
            stream
                .set_read_timeout(Some(Duration::from_secs(5)))
                .unwrap();
            let mut socket = accept(stream).unwrap();
            let init: Value =
                serde_json::from_str(socket.read().unwrap().to_text().unwrap()).unwrap();
            assert_eq!(init["method"], "initialize");
            socket
                .send(Message::Text(
                    json!({"id":init["id"],"result":{"userAgent":"fixture"}})
                        .to_string()
                        .into(),
                ))
                .unwrap();
            let note: Value =
                serde_json::from_str(socket.read().unwrap().to_text().unwrap()).unwrap();
            assert_eq!(note["method"], "initialized");
            let loaded: Value =
                serde_json::from_str(socket.read().unwrap().to_text().unwrap()).unwrap();
            assert_eq!(loaded["method"], "thread/loaded/list");
            socket
                .send(Message::Text(
                    json!({"id":loaded["id"],"result":{"data":[PARENT,CHILD]}})
                        .to_string()
                        .into(),
                ))
                .unwrap();
            let read: Value =
                serde_json::from_str(socket.read().unwrap().to_text().unwrap()).unwrap();
            assert_eq!(read["method"], "thread/read");
            let status = if round < 2 {
                json!({"type":"idle"})
            } else {
                json!({"type":"active","activeFlags":[]})
            };
            socket.send(Message::Text(json!({"id":read["id"],"result":{"thread":{"id":CHILD,"path":child_file,"canAcceptDirectInput":true,"status":status}}}).to_string().into())).unwrap();
            if round >= 2 {
                let turns: Value =
                    serde_json::from_str(socket.read().unwrap().to_text().unwrap()).unwrap();
                assert_eq!(turns["method"], "thread/turns/list");
                socket.send(Message::Text(json!({"id":turns["id"],"result":{"data":[{"id":"turn_live","status":"inProgress"}]}}).to_string().into())).unwrap();
            }
            if round == 1 || round == 3 {
                let write: Value =
                    serde_json::from_str(socket.read().unwrap().to_text().unwrap()).unwrap();
                assert_eq!(
                    write["method"],
                    if round == 1 {
                        "turn/start"
                    } else {
                        "turn/steer"
                    }
                );
                assert_eq!(write["params"]["threadId"], CHILD);
                if round == 1 {
                    assert_eq!(write["params"]["input"][0]["text"], "hello child");
                    assert_eq!(
                        write["params"]["clientUserMessageId"],
                        first_request.to_string()
                    );
                    socket
                        .send(Message::Text(
                            json!({"id":write["id"],"result":{"turn":{"id":"turn_1"}}})
                                .to_string()
                                .into(),
                        ))
                        .unwrap();
                } else {
                    assert_eq!(write["params"]["expectedTurnId"], "turn_live");
                    assert_eq!(write["params"]["input"][0]["text"], "steer child");
                    // Drop transport after receiving the one full mutation: lost ACK.
                    continue;
                }
            }
            assert!(socket.read().is_err());
        }
        assert!(
            listener
                .accept()
                .is_err_and(|e| e.kind() == std::io::ErrorKind::WouldBlock)
        );
    });
    let mut control = Socket::open(&f, &f.cookie).await;
    let capability = control.call("child_control", Some(open.clone())).await;
    assert_eq!(capability["result"]["mode"], "direct", "{capability}");
    let mut send = open.clone();
    send["lease_id"] = capability["result"]["lease_id"].clone();
    send["request_id"] = json!(first_request);
    send["text"] = json!("hello child");
    // Pause a real parent observation after it owns the entry gate. A send
    // during that scan must neither consume the lease nor contact the daemon.
    let read_gate = f.server.shared.agent_usage.read_fixture();
    let mut observer = Socket::open(&f, &f.cookie).await;
    let _observing = observer
        .send_call("codex_subagents", Some(target.clone()))
        .await;
    timeout(QUICK, read_gate.ready.notified()).await.unwrap();
    let blocked_send = control.call("child_send", Some(send.clone())).await;
    assert_eq!(
        blocked_send["result"]["status"], "rejected",
        "{blocked_send}"
    );
    assert_eq!(
        blocked_send["result"]["reason"], "target_busy",
        "{blocked_send}"
    );
    observer.send_close().await;
    timeout(QUICK, read_gate.exited.notified()).await.unwrap();
    f.server.shared.agent_usage.wait_for_read_capacity().await;
    drop(observer);
    // The very same lease and request id are still usable after the observer
    // settles, which also detects a stray control RPC in the fake daemon.
    let receipt = control.call("child_send", Some(send.clone())).await;
    assert_eq!(receipt["result"]["status"], "accepted", "{receipt}");
    assert_eq!(receipt["result"]["turn_id"], "turn_1");
    let replay = control.call("child_send", Some(send.clone())).await;
    assert_eq!(replay["result"], receipt["result"]);
    send["text"] = json!("different");
    let conflict = control.call("child_send", Some(send)).await;
    assert_eq!(
        conflict["result"]["reason"], "request_conflict",
        "{conflict}"
    );
    let second = control.call("child_control", Some(open.clone())).await;
    assert_eq!(second["result"]["mode"], "direct", "{second}");
    let mut steer = open.clone();
    steer["lease_id"] = second["result"]["lease_id"].clone();
    steer["request_id"] = json!(Uuid::new_v4());
    steer["text"] = json!("steer child");
    let lost = control.call("child_send", Some(steer.clone())).await;
    assert_eq!(lost["result"]["status"], "delivery_unknown", "{lost}");
    let report_id: Uuid = open["report_revision"].as_str().unwrap().parse().unwrap();
    let child_id: Uuid = CHILD.parse().unwrap();
    assert!(
        f.server
            .shared
            .agent_usage
            .codex_control
            .uncertain_for_test(report_id, child_id)
    );
    let replay_lost = control.call("child_send", Some(steer)).await;
    assert_eq!(
        replay_lost["result"]["status"], "delivery_unknown",
        "{replay_lost}"
    );
    let blocked = control.call("child_control", Some(open.clone())).await;
    assert_eq!(blocked["result"]["mode"], "parent_draft", "{blocked}");
    daemon.await.unwrap();
    control.close().await;

    let gate = f.server.shared.agent_usage.publication_fixture();
    let queued = ws
        .send_call(
            "child_transcript_read",
            Some(json!({"selection_id":text_success})),
        )
        .await;
    timeout(QUICK, gate.ready.notified()).await.unwrap();
    let mut file = fs::OpenOptions::new().append(true).open(&parent).unwrap();
    file.write_all(b"{\"type\":\"response_item\"}\n").unwrap();
    drop(file);
    let newer = other.call("codex_subagents", Some(target.clone())).await;
    assert_eq!(newer["result"]["status"], "ok", "{newer}");
    // An unrelated append leaves the same logical child current and cannot
    // clear the unresolved send.
    assert!(
        f.server
            .shared
            .agent_usage
            .codex_control
            .uncertain_for_test(report_id, child_id)
    );
    gate.resume.notify_one();
    rejected(ws.reply(queued).await, "agent_changed");
    let mut file = fs::OpenOptions::new().append(true).open(&parent).unwrap();
    file.write_all(event("stop", "completed", "2026-01-01T00:00:03Z").as_bytes())
        .unwrap();
    drop(file);
    // Only a later complete, gate-owned observation proves the old child
    // absent and permits retirement of its uncertain outcome.
    let absent = other.call("codex_subagents", Some(target.clone())).await;
    assert_eq!(absent["result"]["count"], 0, "{absent}");
    assert!(
        !f.server
            .shared
            .agent_usage
            .codex_control
            .uncertain_for_test(report_id, child_id)
    );
    let after_text = ws
        .call(
            "child_transcript_read",
            Some(json!({"selection_id":text_success})),
        )
        .await;
    assert_eq!(after_text["result"]["status"], "ok", "{after_text}");
    let no_usage = ws
        .call(
            "child_usage_read",
            Some(json!({"selection_id":usage_missing})),
        )
        .await;
    assert!(
        no_usage.get("error").is_some() || no_usage["result"]["status"] == "unavailable",
        "{no_usage}"
    );
    let no_text = ws
        .call(
            "child_transcript_read",
            Some(json!({"selection_id":text_missing})),
        )
        .await;
    assert!(
        no_text.get("error").is_some() || no_text["result"]["status"] == "unavailable",
        "{no_text}"
    );
    let after_usage = ws
        .call(
            "child_usage_read",
            Some(json!({"selection_id":usage_success})),
        )
        .await;
    assert_eq!(after_usage["result"]["status"], "ok", "{after_usage}");
    assert_eq!(after_usage["result"]["usage"]["partial"], true);
    let mut file = fs::OpenOptions::new().append(true).open(&parent).unwrap();
    file.write_all(event("new-start", "started", "2026-01-01T00:00:04Z").as_bytes())
        .unwrap();
    file.write_all(event("new-stop", "completed", "2026-01-01T00:00:05Z").as_bytes())
        .unwrap();
    drop(file);
    for (method, selection) in [
        ("child_transcript_read", text_success),
        ("child_usage_read", usage_success),
    ] {
        let reply = ws
            .call(method, Some(json!({"selection_id":selection})))
            .await;
        assert!(
            reply.get("error").is_some() || reply["result"]["status"] == "unavailable",
            "{reply}"
        );
    }
    other.close().await;
    ws.close().await;
    f.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn codex_direct_revoke_before_write_never_sends_mutation() {
    let _control_test = crate::runtime::agent_summary::catalog::codex::TEST_CONTROL_LOCK
        .lock()
        .await;
    use base64::{Engine as _, engine::general_purpose::URL_SAFE_NO_PAD};
    use std::{io::Write, os::unix::fs::PermissionsExt};
    const PARENT: &str = "11111111-1111-4111-8111-111111111111";
    const CHILD: &str = "22222222-2222-4222-8222-222222222222";
    let f = AgentHttpFixture::new().await;
    let mut ws = Socket::open(&f, &f.cookie).await;
    let created = f
        .client
        .post(format!("{}/api/v1/workspaces", f.server.url()))
        .header("cookie", &f.cookie)
        .json(&json!({"cwd":f.root,"shell":"/bin/sh"}))
        .send()
        .await
        .unwrap();
    assert_eq!(created.status(), StatusCode::CREATED);
    let created: Value = created.json().await.unwrap();
    let workspace: Uuid = created["workspace_id"].as_str().unwrap().parse().unwrap();
    let pane: Uuid = created["pane_id"].as_str().unwrap().parse().unwrap();
    let (_, mut claim) = child_scope(&f.server, &f.secret(), pane).await;
    let run = claim.target.run_id;
    claim.operation = start(Engine::Codex, PARENT);
    let directory = f.root.join(".codex/sessions/2026/01/01");
    fs::create_dir_all(&directory).unwrap();
    let parent = directory.join(format!("rollout-2026-01-01T00-00-00-{PARENT}.jsonl"));
    let child = directory.join(format!("rollout-2026-01-01T00-00-00-{CHILD}.jsonl"));
    let event = |id: &str, kind: &str, at: &str| {
        format!(
            "{}\n",
            json!({"type":"event_msg","timestamp":at,"payload":{"type":"item_completed","thread_id":PARENT,"item":{"type":"SubAgentActivity","id":id,"agent_thread_id":CHILD,"kind":kind}}})
        )
    };
    fs::write(
        &parent,
        format!(
            "{}\n{}",
            json!({"type":"session_meta","payload":{"id":PARENT,"cwd":f.root}}),
            event("start", "started", "2026-01-01T00:00:01Z")
        ),
    )
    .unwrap();
    fs::write(&child, format!("{}\n{}\n{}\n", json!({"type":"session_meta","payload":{"id":CHILD,"source":{"subagent":{"thread_spawn":{"parent_thread_id":PARENT}}}}}), json!({"type":"response_item","timestamp":"2026-01-01T00:00:02Z","payload":{"type":"message","role":"assistant","content":[{"type":"output_text","text":"child answer"}]}}), json!({"type":"token_usage_record","timestamp":"2026-01-01T00:00:02Z","payload":{"thread_id":CHILD,"response_id":"r1","usage":{"input_tokens":10,"output_tokens":2,"total_tokens":12,"cached_input_tokens":0,"reasoning_output_tokens":1}}}))).unwrap();
    f.server
        .shared
        .agent_usage
        .fixture_sources(Sources::new(Some(f.root.clone()), None, None));
    let codex = f.root.join("codex");
    fs::copy("/usr/bin/python3", &codex).unwrap();
    fs::set_permissions(&codex, fs::Permissions::from_mode(0o700)).unwrap();
    let script = f.root.join("codex-agent.py");
    fs::write(
        &script,
        r#"import os,pathlib,socket,sys,time
claim,ready=sys.argv[1:]
with socket.socket(socket.AF_UNIX,socket.SOCK_STREAM) as peer:
 peer.connect('\0'+os.environ['SODA_PANE_SOCKET'])
 peer.sendall(pathlib.Path(claim).read_bytes())
 result=peer.makefile('rb').readline()
pathlib.Path(ready).write_bytes(result)
while True: time.sleep(.1)
"#,
    )
    .unwrap();
    let claim_path = f.root.join("codex-claim");
    let ready = f.root.join("codex-ready");
    fs::write(&claim_path, claim.encode()).unwrap();
    let command = format!(
        "{} {} {} {}\n",
        codex.display(),
        script.display(),
        claim_path.display(),
        ready.display()
    );
    let input = ws.call("pane_input", Some(json!({"pane_id":pane,"run_id":run,"data_base64":URL_SAFE_NO_PAD.encode(command.as_bytes())}))).await;
    assert_eq!(input["result"]["accepted_bytes"], command.len(), "{input}");
    timeout(QUICK, async {
        while !ready.exists() {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .unwrap();
    assert_eq!(
        Reply::parse(&fs::read(ready).unwrap()).unwrap(),
        Reply::ReportAccepted(claim.target)
    );
    let target = json!({"workspace_id":workspace,"pane_id":pane,"run_id":run});
    let listed = ws.call("codex_subagents", Some(target.clone())).await;
    assert_eq!(listed["result"]["count"], 1, "{listed}");
    let mut open = target.clone();
    open["agent_id"] = json!(CHILD);
    open["report_revision"] = listed["result"]["source"]["report_revision"].clone();

    let home = f.root.join(".codex");
    fs::set_permissions(&home, fs::Permissions::from_mode(0o700)).unwrap();
    let control_dir = home.join("app-server-control");
    let daemon_dir = home.join("app-server-daemon");
    fs::create_dir(&control_dir).unwrap();
    fs::create_dir(&daemon_dir).unwrap();
    let socket_path = home.join("control-revoke.sock");
    let listener = std::os::unix::net::UnixListener::bind(&socket_path).unwrap();
    listener.set_nonblocking(true).unwrap();
    fs::set_permissions(&socket_path, fs::Permissions::from_mode(0o600)).unwrap();
    std::os::unix::fs::symlink(&socket_path, control_dir.join("app-server-control.sock")).unwrap();
    fs::write(
        daemon_dir.join("daemon.pid"),
        json!({"pid":std::process::id()}).to_string(),
    )
    .unwrap();
    let (entered, ready) = tokio::sync::oneshot::channel();
    let (resume, wait) = std::sync::mpsc::channel::<()>();
    let daemon = tokio::task::spawn_blocking(move || {
        use tokio_tungstenite::tungstenite::{Message, accept};
        let mut entered = Some(entered);
        for round in 0..2 {
            let stop = std::time::Instant::now() + Duration::from_secs(8);
            let stream = loop {
                match listener.accept() {
                    Ok((stream, _)) => break stream,
                    Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                        assert!(std::time::Instant::now() < stop);
                        std::thread::sleep(Duration::from_millis(5));
                    }
                    Err(e) => panic!("{e}"),
                }
            };
            stream.set_nonblocking(false).unwrap();
            stream
                .set_read_timeout(Some(Duration::from_secs(4)))
                .unwrap();
            let mut sock = accept(stream).unwrap();
            let init: Value =
                serde_json::from_str(sock.read().unwrap().to_text().unwrap()).unwrap();
            assert_eq!(init["method"], "initialize");
            sock.send(Message::Text(
                json!({"id":init["id"],"result":{"userAgent":"fixture"}})
                    .to_string()
                    .into(),
            ))
            .unwrap();
            let _ = sock.read().unwrap();
            let loaded: Value =
                serde_json::from_str(sock.read().unwrap().to_text().unwrap()).unwrap();
            assert_eq!(loaded["method"], "thread/loaded/list");
            sock.send(Message::Text(
                json!({"id":loaded["id"],"result":{"data":[PARENT,CHILD]}})
                    .to_string()
                    .into(),
            ))
            .unwrap();
            let read: Value =
                serde_json::from_str(sock.read().unwrap().to_text().unwrap()).unwrap();
            assert_eq!(read["method"], "thread/read");
            if round == 1 {
                entered.take().unwrap().send(()).unwrap();
                wait.recv_timeout(Duration::from_secs(3)).unwrap();
            }
            let _ = sock.send(Message::Text(json!({"id":read["id"],"result":{"thread":{"id":CHILD,"path":child,"canAcceptDirectInput":true,"status":{"type":"idle"}}}}).to_string().into()));
            // The first channel is read-only; the second must close before any
            // turn/start or turn/steer frame after the report is revoked.
            assert!(sock.read().is_err());
        }
    });
    let capability = ws.call("child_control", Some(open.clone())).await;
    assert_eq!(capability["result"]["mode"], "direct", "{capability}");
    let mut send = open;
    send["lease_id"] = capability["result"]["lease_id"].clone();
    send["request_id"] = json!(Uuid::new_v4());
    send["text"] = json!("must not send");
    let pending = ws.send_call("child_send", Some(send)).await;
    timeout(QUICK, ready).await.unwrap().unwrap();
    let (address, mut clear) = child_scope(&f.server, &f.secret(), pane).await;
    clear.operation = end(Engine::Codex, PARENT);
    assert_eq!(
        invoke(&address, &clear).await,
        Reply::ReportAccepted(clear.target)
    );
    resume.send(()).unwrap();
    let result = ws.reply(pending).await;
    assert!(
        result.get("error").is_some() || result["result"]["status"] == "rejected",
        "{result}"
    );
    daemon.await.unwrap();
    ws.close().await;
    f.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn codex_direct_closed_caller_after_write_keeps_unknown_receipt_until_settled() {
    let _control_test = crate::runtime::agent_summary::catalog::codex::TEST_CONTROL_LOCK
        .lock()
        .await;
    use base64::{Engine as _, engine::general_purpose::URL_SAFE_NO_PAD};
    use std::{io::Write, os::unix::fs::PermissionsExt};
    const PARENT: &str = "11111111-1111-4111-8111-111111111111";
    const CHILD: &str = "22222222-2222-4222-8222-222222222222";
    let f = AgentHttpFixture::new().await;
    let mut ws = Socket::open(&f, &f.cookie).await;
    let created = f
        .client
        .post(format!("{}/api/v1/workspaces", f.server.url()))
        .header("cookie", &f.cookie)
        .json(&json!({"cwd":f.root,"shell":"/bin/sh"}))
        .send()
        .await
        .unwrap();
    assert_eq!(created.status(), StatusCode::CREATED);
    let created: Value = created.json().await.unwrap();
    let workspace: Uuid = created["workspace_id"].as_str().unwrap().parse().unwrap();
    let pane: Uuid = created["pane_id"].as_str().unwrap().parse().unwrap();
    let (_, mut claim) = child_scope(&f.server, &f.secret(), pane).await;
    let run = claim.target.run_id;
    claim.operation = start(Engine::Codex, PARENT);
    let directory = f.root.join(".codex/sessions/2026/01/01");
    fs::create_dir_all(&directory).unwrap();
    let parent = directory.join(format!("rollout-2026-01-01T00-00-00-{PARENT}.jsonl"));
    let child = directory.join(format!("rollout-2026-01-01T00-00-00-{CHILD}.jsonl"));
    let event = |id: &str, kind: &str, at: &str| {
        format!(
            "{}\n",
            json!({"type":"event_msg","timestamp":at,"payload":{"type":"item_completed","thread_id":PARENT,"item":{"type":"SubAgentActivity","id":id,"agent_thread_id":CHILD,"kind":kind}}})
        )
    };
    fs::write(
        &parent,
        format!(
            "{}\n{}",
            json!({"type":"session_meta","payload":{"id":PARENT,"cwd":f.root}}),
            event("start", "started", "2026-01-01T00:00:01Z")
        ),
    )
    .unwrap();
    fs::write(&child, format!("{}\n{}\n{}\n", json!({"type":"session_meta","payload":{"id":CHILD,"source":{"subagent":{"thread_spawn":{"parent_thread_id":PARENT}}}}}), json!({"type":"response_item","timestamp":"2026-01-01T00:00:02Z","payload":{"type":"message","role":"assistant","content":[{"type":"output_text","text":"child answer"}]}}), json!({"type":"token_usage_record","timestamp":"2026-01-01T00:00:02Z","payload":{"thread_id":CHILD,"response_id":"r1","usage":{"input_tokens":10,"output_tokens":2,"total_tokens":12,"cached_input_tokens":0,"reasoning_output_tokens":1}}}))).unwrap();
    f.server
        .shared
        .agent_usage
        .fixture_sources(Sources::new(Some(f.root.clone()), None, None));
    let codex = f.root.join("codex");
    fs::copy("/usr/bin/python3", &codex).unwrap();
    fs::set_permissions(&codex, fs::Permissions::from_mode(0o700)).unwrap();
    let script = f.root.join("codex-agent.py");
    fs::write(
        &script,
        r#"import os,pathlib,socket,sys,time
claim,ready=sys.argv[1:]
with socket.socket(socket.AF_UNIX,socket.SOCK_STREAM) as peer:
 peer.connect('\0'+os.environ['SODA_PANE_SOCKET'])
 peer.sendall(pathlib.Path(claim).read_bytes())
 result=peer.makefile('rb').readline()
pathlib.Path(ready).write_bytes(result)
while True: time.sleep(.1)
"#,
    )
    .unwrap();
    let claim_path = f.root.join("codex-claim");
    let ready = f.root.join("codex-ready");
    fs::write(&claim_path, claim.encode()).unwrap();
    let command = format!(
        "{} {} {} {}\n",
        codex.display(),
        script.display(),
        claim_path.display(),
        ready.display()
    );
    let input = ws.call("pane_input", Some(json!({"pane_id":pane,"run_id":run,"data_base64":URL_SAFE_NO_PAD.encode(command.as_bytes())}))).await;
    assert_eq!(input["result"]["accepted_bytes"], command.len(), "{input}");
    timeout(QUICK, async {
        while !ready.exists() {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .unwrap();
    assert_eq!(
        Reply::parse(&fs::read(ready).unwrap()).unwrap(),
        Reply::ReportAccepted(claim.target)
    );
    let target = json!({"workspace_id":workspace,"pane_id":pane,"run_id":run});
    let listed = ws.call("codex_subagents", Some(target.clone())).await;
    assert_eq!(listed["result"]["count"], 1, "{listed}");
    let mut open = target.clone();
    open["agent_id"] = json!(CHILD);
    open["report_revision"] = listed["result"]["source"]["report_revision"].clone();

    let home = f.root.join(".codex");
    fs::set_permissions(&home, fs::Permissions::from_mode(0o700)).unwrap();
    let control_dir = home.join("app-server-control");
    let daemon_dir = home.join("app-server-daemon");
    fs::create_dir(&control_dir).unwrap();
    fs::create_dir(&daemon_dir).unwrap();
    let socket_path = home.join("control-close.sock");
    let listener = std::os::unix::net::UnixListener::bind(&socket_path).unwrap();
    listener.set_nonblocking(true).unwrap();
    fs::set_permissions(&socket_path, fs::Permissions::from_mode(0o600)).unwrap();
    std::os::unix::fs::symlink(&socket_path, control_dir.join("app-server-control.sock")).unwrap();
    fs::write(
        daemon_dir.join("daemon.pid"),
        json!({"pid":std::process::id()}).to_string(),
    )
    .unwrap();
    let (entered, ready) = tokio::sync::oneshot::channel();
    let (resume, wait) = std::sync::mpsc::channel::<()>();
    let daemon = tokio::task::spawn_blocking(move || {
        use tokio_tungstenite::tungstenite::{Message, accept};
        let mut entered = Some(entered);
        for round in 0..2 {
            let stop = std::time::Instant::now() + Duration::from_secs(8);
            let stream = loop {
                match listener.accept() {
                    Ok((stream, _)) => break stream,
                    Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                        assert!(std::time::Instant::now() < stop);
                        std::thread::sleep(Duration::from_millis(5));
                    }
                    Err(e) => panic!("{e}"),
                }
            };
            stream.set_nonblocking(false).unwrap();
            stream
                .set_read_timeout(Some(Duration::from_secs(4)))
                .unwrap();
            let mut sock = accept(stream).unwrap();
            let init: Value =
                serde_json::from_str(sock.read().unwrap().to_text().unwrap()).unwrap();
            sock.send(Message::Text(
                json!({"id":init["id"],"result":{"userAgent":"fixture"}})
                    .to_string()
                    .into(),
            ))
            .unwrap();
            let _ = sock.read().unwrap();
            let loaded: Value =
                serde_json::from_str(sock.read().unwrap().to_text().unwrap()).unwrap();
            assert_eq!(loaded["method"], "thread/loaded/list");
            sock.send(Message::Text(
                json!({"id":loaded["id"],"result":{"data":[PARENT,CHILD]}})
                    .to_string()
                    .into(),
            ))
            .unwrap();
            let read: Value =
                serde_json::from_str(sock.read().unwrap().to_text().unwrap()).unwrap();
            assert_eq!(read["method"], "thread/read");
            sock.send(Message::Text(json!({"id":read["id"],"result":{"thread":{"id":CHILD,"path":child,"canAcceptDirectInput":true,"status":{"type":"idle"}}}}).to_string().into())).unwrap();
            if round == 1 {
                // tungstenite accept() rejects unmasked client frames, so a
                // successful read also validates the wire mask.
                let write: Value =
                    serde_json::from_str(sock.read().unwrap().to_text().unwrap()).unwrap();
                assert_eq!(write["method"], "turn/start");
                entered.take().unwrap().send(()).unwrap();
                wait.recv_timeout(Duration::from_secs(3)).unwrap();
                let _ = sock.send(Message::Text(
                    json!({"id":write["id"],"result":{"turn":{"id":"turn_after_close"}}})
                        .to_string()
                        .into(),
                ));
            }
            let _ = sock.read();
        }
    });
    let capability = ws.call("child_control", Some(open.clone())).await;
    assert_eq!(capability["result"]["mode"], "direct", "{capability}");
    let request_id = Uuid::new_v4();
    let mut send = open;
    send["lease_id"] = capability["result"]["lease_id"].clone();
    send["request_id"] = json!(request_id);
    send["text"] = json!("sent once");
    let grant = f
        .server
        .shared
        .clients
        .connection(&f.server.shared.auth, f.secret(), ws.id.parse().unwrap())
        .unwrap();
    let _pending = ws.send_call("child_send", Some(send)).await;
    timeout(QUICK, ready).await.unwrap().unwrap();
    let mut observer = Socket::open(&f, &f.cookie).await;
    let overlap = observer.call("codex_subagents", Some(target.clone())).await;
    assert!(overlap.get("error").is_some(), "{overlap}");
    observer.close().await;
    ws.send_close().await;
    timeout(QUICK, async {
        while grant.check().is_ok() {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .unwrap();
    resume.send(()).unwrap();
    timeout(QUICK, async {
        loop {
            if let Some(result) = f
                .server
                .shared
                .agent_usage
                .codex_control
                .receipt_for_test(request_id)
            {
                assert_eq!(
                    result,
                    crate::runtime::agent_usage::codex_control::Outcome::Unknown
                );
                break;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .unwrap();
    f.server.shared.agent_usage.wait_for_read_capacity().await;
    daemon.await.unwrap();
    f.finish().await; // shutdown drains the owned prompt permit
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn codex_direct_logout_after_write_keeps_unknown_receipt_until_settled() {
    let _control_test = crate::runtime::agent_summary::catalog::codex::TEST_CONTROL_LOCK
        .lock()
        .await;
    use base64::{Engine as _, engine::general_purpose::URL_SAFE_NO_PAD};
    use std::{io::Write, os::unix::fs::PermissionsExt};
    const PARENT: &str = "11111111-1111-4111-8111-111111111111";
    const CHILD: &str = "22222222-2222-4222-8222-222222222222";
    let f = AgentHttpFixture::new().await;
    let mut ws = Socket::open(&f, &f.cookie).await;
    let created = f
        .client
        .post(format!("{}/api/v1/workspaces", f.server.url()))
        .header("cookie", &f.cookie)
        .json(&json!({"cwd":f.root,"shell":"/bin/sh"}))
        .send()
        .await
        .unwrap();
    assert_eq!(created.status(), StatusCode::CREATED);
    let created: Value = created.json().await.unwrap();
    let workspace: Uuid = created["workspace_id"].as_str().unwrap().parse().unwrap();
    let pane: Uuid = created["pane_id"].as_str().unwrap().parse().unwrap();
    let (_, mut claim) = child_scope(&f.server, &f.secret(), pane).await;
    let run = claim.target.run_id;
    claim.operation = start(Engine::Codex, PARENT);
    let directory = f.root.join(".codex/sessions/2026/01/01");
    fs::create_dir_all(&directory).unwrap();
    let parent = directory.join(format!("rollout-2026-01-01T00-00-00-{PARENT}.jsonl"));
    let child = directory.join(format!("rollout-2026-01-01T00-00-00-{CHILD}.jsonl"));
    let event = |id: &str, kind: &str, at: &str| {
        format!(
            "{}\n",
            json!({"type":"event_msg","timestamp":at,"payload":{"type":"item_completed","thread_id":PARENT,"item":{"type":"SubAgentActivity","id":id,"agent_thread_id":CHILD,"kind":kind}}})
        )
    };
    fs::write(
        &parent,
        format!(
            "{}\n{}",
            json!({"type":"session_meta","payload":{"id":PARENT,"cwd":f.root}}),
            event("start", "started", "2026-01-01T00:00:01Z")
        ),
    )
    .unwrap();
    fs::write(&child, format!("{}\n{}\n{}\n", json!({"type":"session_meta","payload":{"id":CHILD,"source":{"subagent":{"thread_spawn":{"parent_thread_id":PARENT}}}}}), json!({"type":"response_item","timestamp":"2026-01-01T00:00:02Z","payload":{"type":"message","role":"assistant","content":[{"type":"output_text","text":"child answer"}]}}), json!({"type":"token_usage_record","timestamp":"2026-01-01T00:00:02Z","payload":{"thread_id":CHILD,"response_id":"r1","usage":{"input_tokens":10,"output_tokens":2,"total_tokens":12,"cached_input_tokens":0,"reasoning_output_tokens":1}}}))).unwrap();
    f.server
        .shared
        .agent_usage
        .fixture_sources(Sources::new(Some(f.root.clone()), None, None));
    let codex = f.root.join("codex");
    fs::copy("/usr/bin/python3", &codex).unwrap();
    fs::set_permissions(&codex, fs::Permissions::from_mode(0o700)).unwrap();
    let script = f.root.join("codex-agent.py");
    fs::write(
        &script,
        r#"import os,pathlib,socket,sys,time
claim,ready=sys.argv[1:]
with socket.socket(socket.AF_UNIX,socket.SOCK_STREAM) as peer:
 peer.connect('\0'+os.environ['SODA_PANE_SOCKET'])
 peer.sendall(pathlib.Path(claim).read_bytes())
 result=peer.makefile('rb').readline()
pathlib.Path(ready).write_bytes(result)
while True: time.sleep(.1)
"#,
    )
    .unwrap();
    let claim_path = f.root.join("codex-claim");
    let ready = f.root.join("codex-ready");
    fs::write(&claim_path, claim.encode()).unwrap();
    let command = format!(
        "{} {} {} {}\n",
        codex.display(),
        script.display(),
        claim_path.display(),
        ready.display()
    );
    let input = ws.call("pane_input", Some(json!({"pane_id":pane,"run_id":run,"data_base64":URL_SAFE_NO_PAD.encode(command.as_bytes())}))).await;
    assert_eq!(input["result"]["accepted_bytes"], command.len(), "{input}");
    timeout(QUICK, async {
        while !ready.exists() {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .unwrap();
    assert_eq!(
        Reply::parse(&fs::read(ready).unwrap()).unwrap(),
        Reply::ReportAccepted(claim.target)
    );
    let target = json!({"workspace_id":workspace,"pane_id":pane,"run_id":run});
    let listed = ws.call("codex_subagents", Some(target.clone())).await;
    assert_eq!(listed["result"]["count"], 1, "{listed}");
    let mut open = target.clone();
    open["agent_id"] = json!(CHILD);
    open["report_revision"] = listed["result"]["source"]["report_revision"].clone();

    let home = f.root.join(".codex");
    fs::set_permissions(&home, fs::Permissions::from_mode(0o700)).unwrap();
    let control_dir = home.join("app-server-control");
    let daemon_dir = home.join("app-server-daemon");
    fs::create_dir(&control_dir).unwrap();
    fs::create_dir(&daemon_dir).unwrap();
    let socket_path = home.join("control-close.sock");
    let listener = std::os::unix::net::UnixListener::bind(&socket_path).unwrap();
    listener.set_nonblocking(true).unwrap();
    fs::set_permissions(&socket_path, fs::Permissions::from_mode(0o600)).unwrap();
    std::os::unix::fs::symlink(&socket_path, control_dir.join("app-server-control.sock")).unwrap();
    fs::write(
        daemon_dir.join("daemon.pid"),
        json!({"pid":std::process::id()}).to_string(),
    )
    .unwrap();
    let (entered, ready) = tokio::sync::oneshot::channel();
    let (resume, wait) = std::sync::mpsc::channel::<()>();
    let daemon = tokio::task::spawn_blocking(move || {
        use tokio_tungstenite::tungstenite::{Message, accept};
        let mut entered = Some(entered);
        for round in 0..2 {
            let stop = std::time::Instant::now() + Duration::from_secs(8);
            let stream = loop {
                match listener.accept() {
                    Ok((stream, _)) => break stream,
                    Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                        assert!(std::time::Instant::now() < stop);
                        std::thread::sleep(Duration::from_millis(5));
                    }
                    Err(e) => panic!("{e}"),
                }
            };
            stream.set_nonblocking(false).unwrap();
            stream
                .set_read_timeout(Some(Duration::from_secs(4)))
                .unwrap();
            let mut sock = accept(stream).unwrap();
            let init: Value =
                serde_json::from_str(sock.read().unwrap().to_text().unwrap()).unwrap();
            sock.send(Message::Text(
                json!({"id":init["id"],"result":{"userAgent":"fixture"}})
                    .to_string()
                    .into(),
            ))
            .unwrap();
            let _ = sock.read().unwrap();
            let loaded: Value =
                serde_json::from_str(sock.read().unwrap().to_text().unwrap()).unwrap();
            assert_eq!(loaded["method"], "thread/loaded/list");
            sock.send(Message::Text(
                json!({"id":loaded["id"],"result":{"data":[PARENT,CHILD]}})
                    .to_string()
                    .into(),
            ))
            .unwrap();
            let read: Value =
                serde_json::from_str(sock.read().unwrap().to_text().unwrap()).unwrap();
            assert_eq!(read["method"], "thread/read");
            sock.send(Message::Text(json!({"id":read["id"],"result":{"thread":{"id":CHILD,"path":child,"canAcceptDirectInput":true,"status":{"type":"idle"}}}}).to_string().into())).unwrap();
            if round == 1 {
                // tungstenite accept() rejects unmasked client frames, so a
                // successful read also validates the wire mask.
                let write: Value =
                    serde_json::from_str(sock.read().unwrap().to_text().unwrap()).unwrap();
                assert_eq!(write["method"], "turn/start");
                entered.take().unwrap().send(()).unwrap();
                wait.recv_timeout(Duration::from_secs(3)).unwrap();
                let _ = sock.send(Message::Text(
                    json!({"id":write["id"],"result":{"turn":{"id":"turn_after_close"}}})
                        .to_string()
                        .into(),
                ));
            }
            let _ = sock.read();
        }
    });
    let capability = ws.call("child_control", Some(open.clone())).await;
    assert_eq!(capability["result"]["mode"], "direct", "{capability}");
    let request_id = Uuid::new_v4();
    let mut send = open;
    send["lease_id"] = capability["result"]["lease_id"].clone();
    send["request_id"] = json!(request_id);
    send["text"] = json!("sent once");
    let grant = f
        .server
        .shared
        .clients
        .connection(&f.server.shared.auth, f.secret(), ws.id.parse().unwrap())
        .unwrap();
    let _pending = ws.send_call("child_send", Some(send)).await;
    timeout(QUICK, ready).await.unwrap().unwrap();
    let mut observer = Socket::open(&f, &f.cookie).await;
    let overlap = observer.call("codex_subagents", Some(target.clone())).await;
    assert!(overlap.get("error").is_some(), "{overlap}");
    observer.close().await;
    let logout = f
        .client
        .post(format!("{}/api/v1/logout", f.server.url()))
        .header("cookie", &f.cookie)
        .send()
        .await
        .unwrap();
    assert_eq!(logout.status(), StatusCode::OK);
    timeout(QUICK, async {
        while grant.check().is_ok() {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .unwrap();
    resume.send(()).unwrap();
    timeout(QUICK, async {
        loop {
            if let Some(result) = f
                .server
                .shared
                .agent_usage
                .codex_control
                .receipt_for_test(request_id)
            {
                assert_eq!(
                    result,
                    crate::runtime::agent_usage::codex_control::Outcome::Unknown
                );
                break;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .unwrap();
    f.server.shared.agent_usage.wait_for_read_capacity().await;
    daemon.await.unwrap();
    f.finish().await; // shutdown drains the owned prompt permit
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn account_quotas_work_without_a_pane_and_cache_real_observation_time() {
    let f = AgentHttpFixture::new().await;
    let directory = f.root.join(".codex/sessions/2026/01/01");
    fs::create_dir_all(&directory).unwrap();
    let record = directory.join("rollout-a.jsonl");
    let row = |percent| json!({"type":"event_msg","payload":{"type":"token_count","rate_limits":{"primary":{"used_percent":percent,"window_minutes":300},"secondary":{"used_percent":12.5,"window_minutes":10080},"plan_type":"plus"}}});
    fs::write(&record, format!("{}\n", row(0.0))).unwrap();
    f.server
        .shared
        .agent_usage
        .fixture_sources(Sources::new(Some(f.root.clone()), None, None));
    let mut socket = Socket::open(&f, &f.cookie).await;
    let bad = socket
        .call("agent_usage_accounts", Some(json!({"path":"/not-allowed"})))
        .await;
    assert!(bad.get("error").is_some(), "{bad}");
    let first = socket.call("agent_usage_accounts", Some(json!({}))).await;
    assert_eq!(first["result"]["version"], 1, "{first}");
    assert_eq!(
        first["result"]["accounts"].as_array().unwrap().len(),
        1,
        "{first}"
    );
    let account = &first["result"]["accounts"][0];
    assert_eq!(account["kind"], "codex");
    assert_eq!(account["source"], "rollout");
    assert_eq!(account["key"].as_str().unwrap().len(), 16);
    assert!(account["recorded_at_ms"].is_null());
    assert!(account["observed_at_ms"].as_u64().unwrap() > 0);
    assert_eq!(account["windows"][0]["used_percent"], 0.0);
    assert_eq!(account["windows"][1]["used_percent"], 12.5);
    let key = account["key"].as_str().unwrap();
    let known = socket
        .call("agent_usage_account_cost", Some(json!({"account_key":key})))
        .await;
    assert_eq!(known["result"]["account_key"], key);
    assert!(known["result"]["total_usd"].is_null());
    assert_eq!(known["result"]["sessions"], 0);
    let unknown = socket
        .call(
            "agent_usage_account_cost",
            Some(json!({"account_key":"0000000000000000"})),
        )
        .await;
    assert_eq!(unknown["error"]["code"], "agent_not_found");
    let invalid = socket
        .call(
            "agent_usage_account_cost",
            Some(json!({"account_key":key,"path":"ignored"})),
        )
        .await;
    assert!(invalid.get("error").is_some());
    let visible = first.to_string();
    assert!(!visible.contains(f.root.to_str().unwrap()));
    fs::write(&record, format!("{}\n", row(40.0))).unwrap();
    let cached = socket.call("agent_usage_accounts", Some(json!({}))).await;
    assert_eq!(cached["result"], first["result"]); // same observed time, not a fabricated refresh
    fs::write(&record, format!("{}\n{}\n", row(40.0), "x".repeat(300_000))).unwrap();
    f.server.shared.agent_usage.expire_accounts_for_test();
    let refreshing = socket.call("agent_usage_accounts", Some(json!({}))).await;
    assert_eq!(refreshing["result"]["scanning"], true, "{refreshing}");
    assert_eq!(
        refreshing["result"]["accounts"],
        first["result"]["accounts"]
    );
    let updated = socket.call("agent_usage_accounts", Some(json!({}))).await;
    assert_eq!(updated["result"]["scanning"], false, "{updated}");
    assert_eq!(
        updated["result"]["accounts"][0]["windows"][0]["used_percent"],
        40.0
    );
    socket.close().await;
    f.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn account_partial_scan_advances_on_next_poll_without_publishing_intermediate_data() {
    let f = AgentHttpFixture::new().await;
    let directory = f.root.join(".codex/sessions/2026/01/01");
    fs::create_dir_all(&directory).unwrap();
    let row = json!({"type":"event_msg","payload":{"type":"token_count","rate_limits":{"primary":{"used_percent":8}}}});
    fs::write(
        directory.join("rollout-a.jsonl"),
        format!("{row}\n{}\n", "x".repeat(300_000)),
    )
    .unwrap();
    f.server
        .shared
        .agent_usage
        .fixture_sources(Sources::new(Some(f.root.clone()), None, None));
    let mut socket = Socket::open(&f, &f.cookie).await;
    let pending = socket.call("agent_usage_accounts", Some(json!({}))).await;
    assert_eq!(pending["result"]["scanning"], true, "{pending}");
    assert_eq!(pending["result"]["accounts"], json!([]));
    let done = socket.call("agent_usage_accounts", Some(json!({}))).await;
    assert_eq!(done["result"]["scanning"], false, "{done}");
    assert_eq!(
        done["result"]["accounts"][0]["windows"][0]["used_percent"],
        8.0
    );
    socket.close().await;
    f.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn simultaneous_account_screens_share_one_worker_and_last_close_cancels_it() {
    let f = AgentHttpFixture::new().await;
    f.server
        .shared
        .agent_usage
        .fixture_sources(Sources::new(Some(f.root.clone()), None, None));
    let mut one = Socket::open(&f, &f.cookie).await;
    let mut two = Socket::open(&f, &f.cookie).await;
    let gate = f.server.shared.agent_usage.read_fixture();
    let _first = one.send_call("agent_usage_accounts", Some(json!({}))).await;
    timeout(QUICK, gate.ready.notified()).await.unwrap();
    // Account I/O owns one physical slot, but must not occupy the separate
    // session-history request slot on the same WebSocket.
    let sessions = one.call("agent_sessions", None).await;
    assert!(sessions["result"]["sessions"].is_array(), "{sessions}");
    let _second = two.send_call("agent_usage_accounts", Some(json!({}))).await;
    timeout(QUICK, async {
        while f.server.shared.agent_usage.account_waiters_for_test() != 2 {
            tokio::task::yield_now().await;
        }
    })
    .await
    .unwrap();
    one.send_close().await;
    timeout(QUICK, async {
        while f.server.shared.agent_usage.account_waiters_for_test() != 1 {
            tokio::task::yield_now().await;
        }
    })
    .await
    .unwrap();
    two.send_close().await;
    timeout(QUICK, gate.exited.notified()).await.unwrap();
    f.server.shared.agent_usage.wait_for_read_capacity().await;
    f.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn account_cost_same_key_coalesces_and_last_close_settles_physical_read() {
    use sodashitsu_protocol::agent_usage_report::{Report, Window};
    let f = AgentHttpFixture::new().await;
    f.server
        .shared
        .agent_usage
        .fixture_sources(Sources::new(Some(f.root.clone()), None, None));
    let report = Report {
        session_id: Uuid::from_u128(8),
        config_key: "1234567890abcdef".into(),
        config_name: None,
        cost_usd: Some(0.0),
        five_hour: Some(Window {
            used_percent: 0.0,
            resets_at_ms: None,
        }),
        seven_day: None,
        spend_limit: None,
    };
    f.server
        .shared
        .agents
        .quota
        .note(Uuid::from_u128(1), &report);
    let mut one = Socket::open(&f, &f.cookie).await;
    let mut two = Socket::open(&f, &f.cookie).await;
    let list = one.call("agent_usage_accounts", Some(json!({}))).await;
    let key = list["result"]["accounts"]
        .as_array()
        .unwrap()
        .iter()
        .find(|a| a["kind"] == "claude")
        .unwrap()["key"]
        .as_str()
        .unwrap()
        .to_owned();
    // Coalescing a known Claude account must not refresh the expired Codex cache.
    f.server.shared.agent_usage.expire_accounts_for_test();
    let gate = f.server.shared.agent_usage.read_fixture();
    let _first = one
        .send_call("agent_usage_account_cost", Some(json!({"account_key":key})))
        .await;
    timeout(QUICK, gate.ready.notified()).await.unwrap();
    // A second physical reader exhausts the global two slots; the existing
    // Claude key must still join its already-running worker without Codex IO.
    let held = f.server.shared.agent_usage.hold_cost_test_slot().unwrap();
    let _second = two
        .send_call("agent_usage_account_cost", Some(json!({"account_key":key})))
        .await;
    timeout(QUICK, async {
        while f.server.shared.agent_usage.cost_waiters_for_test() != 2 {
            tokio::task::yield_now().await;
        }
    })
    .await
    .unwrap();
    one.send_close().await;
    timeout(QUICK, async {
        while f.server.shared.agent_usage.cost_waiters_for_test() != 1 {
            tokio::task::yield_now().await;
        }
    })
    .await
    .unwrap();
    two.send_close().await;
    timeout(QUICK, gate.exited.notified()).await.unwrap();
    drop(held);
    f.server.shared.agent_usage.wait_for_read_capacity().await;
    f.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn claude_quota_early_report_requires_foreground_peer_and_survives_pane_retirement() {
    use base64::{Engine as _, engine::general_purpose::URL_SAFE_NO_PAD};
    use sodashitsu_protocol::agent_usage_report::{Report, Window};
    use std::os::unix::fs::PermissionsExt;
    const SESSION: &str = "11111111-1111-4111-8111-111111111111";
    // Keep the default fixture from running its own root/claude executable.
    let f = AgentHttpFixture::with_shell().await;
    f.server
        .shared
        .agent_usage
        .fixture_sources(Sources::new(Some(f.root.clone()), None, None));
    let mut socket = Socket::open(&f, &f.cookie).await;
    let created = f
        .client
        .post(format!("{}/api/v1/workspaces", f.server.url()))
        .header("cookie", &f.cookie)
        .json(&json!({"cwd":f.root,"shell":"/bin/sh"}))
        .send()
        .await
        .unwrap();
    assert_eq!(created.status(), StatusCode::CREATED);
    let created: Value = created.json().await.unwrap();
    let pane: Uuid = created["pane_id"].as_str().unwrap().parse().unwrap();
    let (address, mut quota) = child_scope(&f.server, &f.secret(), pane).await;
    let run = quota.target.run_id;
    let value = Report {
        session_id: SESSION.parse().unwrap(),
        config_key: "1234567890abcdef".into(),
        cost_usd: None,
        config_name: Some("custom".into()),
        five_hour: Some(Window {
            used_percent: 0.0,
            resets_at_ms: Some(100_000),
        }),
        seven_day: None,
        spend_limit: None,
    };
    quota.operation = Invocation::AgentUsageReport(value.clone());
    // The test process is not the pane's actual foreground Claude peer.
    assert!(matches!(invoke(&address, &quota).await, Reply::Rejected(_)));
    let original_target = quota.target;
    quota.target.run_id = Uuid::new_v4();
    assert!(matches!(invoke(&address, &quota).await, Reply::Rejected(_)));
    quota.target = original_target;
    let (_, mut start_claim) = child_scope(&f.server, &f.secret(), pane).await;
    start_claim.operation = start(Engine::Claude, SESSION);
    let (_, mut wrong_session) = child_scope(&f.server, &f.secret(), pane).await;
    wrong_session.operation = Invocation::AgentUsageReport(Report {
        session_id: Uuid::from_u128(99),
        five_hour: Some(Window {
            used_percent: 99.0,
            resets_at_ms: None,
        }),
        ..value.clone()
    });
    let (_, mut codex_start) = child_scope(&f.server, &f.secret(), pane).await;
    codex_start.operation = start(Engine::Codex, SESSION);
    let (_, mut wrong_engine) = child_scope(&f.server, &f.secret(), pane).await;
    wrong_engine.operation = Invocation::AgentUsageReport(Report {
        five_hour: Some(Window {
            used_percent: 99.0,
            resets_at_ms: None,
        }),
        ..value.clone()
    });
    let (_, mut empty_claim) = child_scope(&f.server, &f.secret(), pane).await;
    empty_claim.operation = Invocation::AgentUsageReport(Report {
        five_hour: None,
        ..value
    });
    let actor = f.root.join("claude");
    fs::copy("/usr/bin/python3", &actor).unwrap();
    fs::set_permissions(&actor, fs::Permissions::from_mode(0o700)).unwrap();
    let script = f.root.join("claude-quota.py");
    fs::write(&script, r#"import os,pathlib,socket,sys,time
quota,start,wrong,empty,codex_start,wrong_engine,early,start_trigger,ready,trigger,done=sys.argv[1:]
def send(path):
 with socket.socket(socket.AF_UNIX,socket.SOCK_STREAM) as peer:
  peer.connect('\0'+os.environ['SODA_PANE_SOCKET']); peer.sendall(pathlib.Path(path).read_bytes()); return peer.makefile('rb').readline()
a=send(quota); pathlib.Path(early).write_bytes(a)
while not pathlib.Path(start_trigger).exists(): time.sleep(.01)
b=send(start); pathlib.Path(ready).write_bytes(b)
while not pathlib.Path(trigger).exists(): time.sleep(.01)
pathlib.Path(done).write_bytes(send(wrong)+send(empty)+send(codex_start)+send(wrong_engine))
while True: time.sleep(.1)
"#).unwrap();
    let quota_path = f.root.join("quota-claim");
    let start_path = f.root.join("quota-start");
    let empty_path = f.root.join("quota-empty");
    let wrong_path = f.root.join("quota-wrong");
    let codex_path = f.root.join("quota-codex");
    let engine_path = f.root.join("quota-engine");
    let early = f.root.join("quota-early");
    let start_trigger = f.root.join("quota-start-trigger");
    let ready = f.root.join("quota-ready");
    let trigger = f.root.join("quota-trigger");
    let done = f.root.join("quota-done");
    fs::write(&quota_path, quota.encode()).unwrap();
    fs::write(&start_path, start_claim.encode()).unwrap();
    fs::write(&wrong_path, wrong_session.encode()).unwrap();
    fs::write(&empty_path, empty_claim.encode()).unwrap();
    fs::write(&codex_path, codex_start.encode()).unwrap();
    fs::write(&engine_path, wrong_engine.encode()).unwrap();
    let command = format!(
        "{} {} {} {} {} {} {} {} {} {} {} {} {}\n",
        actor.display(),
        script.display(),
        quota_path.display(),
        start_path.display(),
        wrong_path.display(),
        empty_path.display(),
        codex_path.display(),
        engine_path.display(),
        early.display(),
        start_trigger.display(),
        ready.display(),
        trigger.display(),
        done.display()
    );
    let input=socket.call("pane_input",Some(json!({"pane_id":pane,"run_id":run,"data_base64":URL_SAFE_NO_PAD.encode(command.as_bytes())}))).await;
    assert_eq!(input["result"]["accepted_bytes"], command.len(), "{input}");
    timeout(QUICK, async {
        while !early.exists() {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .unwrap();
    assert_eq!(
        Reply::parse(&fs::read(early).unwrap()).unwrap(),
        Reply::ReportAccepted(quota.target)
    );
    let before = socket.call("agent_usage_accounts", Some(json!({}))).await;
    assert!(
        before["result"]["accounts"]
            .as_array()
            .unwrap()
            .iter()
            .all(|row| row["kind"] != "claude")
    );
    fs::write(&start_trigger, "").unwrap();
    timeout(QUICK, async {
        while !ready.exists() {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .unwrap();
    assert_eq!(
        Reply::parse(&fs::read(ready).unwrap()).unwrap(),
        Reply::ReportAccepted(quota.target)
    );
    let first = timeout(Duration::from_secs(4), async {
        loop {
            let reply = socket.call("agent_usage_accounts", Some(json!({}))).await;
            if let Some(account) = reply["result"]["accounts"]
                .as_array()
                .and_then(|rows| rows.iter().find(|row| row["kind"] == "claude"))
            {
                break account.clone();
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
    })
    .await
    .unwrap();
    assert_eq!(first["windows"][0]["used_percent"], 0.0);
    assert!(first["recorded_at_ms"].is_null());
    fs::write(&trigger, "").unwrap();
    timeout(QUICK, async {
        while !done.exists() {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .unwrap();
    let replies = fs::read(done).unwrap();
    for line in replies.split_inclusive(|b| *b == b'\n') {
        assert_eq!(
            Reply::parse(line).unwrap(),
            Reply::ReportAccepted(quota.target)
        );
    }
    let after = socket.call("agent_usage_accounts", Some(json!({}))).await;
    let account = after["result"]["accounts"]
        .as_array()
        .unwrap()
        .iter()
        .find(|row| row["kind"] == "claude")
        .unwrap();
    assert_eq!(account, &first);
    let stopped = f
        .client
        .post(format!("{}/api/v1/panes/{pane}/stop", f.server.url()))
        .header("cookie", &f.cookie)
        .header("soda-connection-id", &socket.id)
        .header("soda-run-id", run.to_string())
        .send()
        .await
        .unwrap();
    assert_eq!(stopped.status(), StatusCode::OK);
    let after = socket.call("agent_usage_accounts", Some(json!({}))).await;
    assert!(
        after["result"]["accounts"]
            .as_array()
            .unwrap()
            .iter()
            .any(|row| row == &first)
    );
    socket.close().await;
    f.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn usage_insights_reads_owned_record_and_persists_index() {
    use std::os::unix::fs::PermissionsExt;
    let f = AgentHttpFixture::new().await;
    let project = f.root.join(".claude/projects/private-project");
    fs::create_dir_all(&project).unwrap();
    let record = project.join("11111111-1111-4111-8111-111111111111.jsonl");
    let now = jiff::Timestamp::now();
    let day = now.to_zoned(jiff::tz::TimeZone::UTC).date().to_string();
    let row = json!({"type":"assistant","timestamp":now.to_string(),"message":{"id":"response-1","model":"example","usage":{"input_tokens":3,"output_tokens":4},"content":[{"type":"tool_use","id":"t1","name":"Read","input":{"file_path":"/secret/SKILL.md"}}]}});
    fs::write(&record, format!("{}\n", row)).unwrap();
    fs::set_permissions(&record, fs::Permissions::from_mode(0o600)).unwrap();
    f.server
        .shared
        .agent_usage
        .fixture_sources(Sources::new(Some(f.root.clone()), None, None));
    let mut socket = Socket::open(&f, &f.cookie).await;
    let bad = socket
        .call("agent_usage_insights", Some(json!({"from":"2024-02-30"})))
        .await;
    assert!(bad.get("error").is_some());
    let params = json!({"from":day,"to":day,"timezone":"UTC","kind":null,"model":null,"project":null,"account":null,"role":null,"session":null});
    let mut value = serde_json::Value::Null;
    for _ in 0..6 {
        value = socket
            .call("agent_usage_insights", Some(params.clone()))
            .await;
        if value["result"]["collecting"] == false {
            break;
        }
    }
    assert_eq!(value["result"]["version"], 1, "{value}");
    assert_eq!(value["result"]["totals"]["total"], 7, "{value}");
    assert_eq!(value["result"]["totals"]["tools"], 1, "{value}");
    let db = f
        .config
        .state_dir
        .join("usage-insights/usage-insights.sqlite");
    assert!(db.exists());
    let raw = fs::read(db).unwrap();
    assert!(
        !raw.windows(b"/secret/SKILL.md".len())
            .any(|w| w == b"/secret/SKILL.md")
    );
    drop(socket);
    f.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn usage_insights_cancel_releases_owners_and_refuses_linked_index() {
    use std::os::unix::fs::{PermissionsExt, symlink};
    let f = AgentHttpFixture::new().await;
    f.server
        .shared
        .agent_usage
        .fixture_sources(Sources::new(Some(f.root.clone()), None, None));
    let day = jiff::Timestamp::now()
        .to_zoned(jiff::tz::TimeZone::UTC)
        .date()
        .to_string();
    let params = json!({"from":day,"to":day,"timezone":"UTC","kind":null,"model":null,"project":null,"account":null,"role":null,"session":null});
    let mut pending = Socket::open(&f, &f.cookie).await;
    let mut other = Socket::open(&f, &f.cookie).await;
    let gate = f.server.shared.agent_usage.read_fixture();
    pending
        .send_call("agent_usage_insights", Some(params.clone()))
        .await;
    timeout(QUICK, gate.ready.notified()).await.unwrap();
    let quotas = other.call("agent_usage_accounts", Some(json!({}))).await;
    assert!(quotas.get("result").is_some(), "{quotas}");
    pending.close().await;
    timeout(QUICK, gate.exited.notified()).await.unwrap();
    timeout(QUICK, f.server.shared.agent_usage.wait_for_read_capacity())
        .await
        .unwrap();
    let mut reply = Value::Null;
    for _ in 0..6 {
        reply = other
            .call("agent_usage_insights", Some(params.clone()))
            .await;
        if reply["result"]["collecting"] == false {
            break;
        }
    }
    assert_eq!(reply["result"]["version"], 1, "{reply}");
    let db = f
        .config
        .state_dir
        .join("usage-insights/usage-insights.sqlite");
    assert_eq!(
        fs::metadata(&db).unwrap().permissions().mode() & 0o777,
        0o600
    );
    assert_eq!(
        fs::metadata(db.parent().unwrap())
            .unwrap()
            .permissions()
            .mode()
            & 0o777,
        0o700
    );
    let saved = db.with_extension("saved");
    let outside = f.root.join("outside-index.sqlite");
    let bytes = fs::read(&db).unwrap();
    fs::write(&outside, &bytes).unwrap();
    fs::set_permissions(&outside, fs::Permissions::from_mode(0o600)).unwrap();
    fs::rename(&db, &saved).unwrap();
    symlink(&outside, &db).unwrap();
    let rejected = other
        .call("agent_usage_insights", Some(params.clone()))
        .await;
    assert!(rejected.get("error").is_some(), "{rejected}");
    assert_eq!(fs::read(&outside).unwrap(), bytes);
    fs::remove_file(&db).unwrap();
    fs::hard_link(&outside, &db).unwrap();
    let rejected = other.call("agent_usage_insights", Some(params)).await;
    assert!(rejected.get("error").is_some(), "{rejected}");
    assert_eq!(fs::read(&outside).unwrap(), bytes);
    fs::remove_file(&db).unwrap();
    fs::rename(saved, db).unwrap();
    other.close().await;
    f.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn usage_analysis_ws_cancel_is_connection_scoped_and_settles_fake_child() {
    // OS exit precedes completion of the owned operation. Reuse admission to
    // wait for physical settlement before submitting the next explicit report.
    async fn settled(f: &AgentHttpFixture) {
        timeout(Duration::from_secs(6), async {
            loop {
                match f.server.shared.agent_summaries.reserve_report() {
                    Ok(reservation) => {
                        drop(reservation);
                        break;
                    }
                    Err(crate::runtime::Error::Busy) => {
                        tokio::time::sleep(Duration::from_millis(20)).await
                    }
                    Err(error) => panic!("report admission failed: {error:?}"),
                }
            }
        })
        .await
        .unwrap();
    }
    use std::os::unix::fs::PermissionsExt;
    let f = fixture().await;
    assert_eq!(
        f.observe().await.status(),
        sodashitsu_agent_observation::Status::Observed
    );
    report(&f, A_SESSION).await;
    let cli = f.root.join("report-cli");
    fs::create_dir(&cli).unwrap();
    fs::set_permissions(&cli, fs::Permissions::from_mode(0o700)).unwrap();
    let programs = ["claude", "codex"].map(|name| {
        let path = cli.join(name);
        fs::write(
            &path,
            include_str!("../../agent_summary/executor/fixture.py"),
        )
        .unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o700)).unwrap();
        path
    });
    let codex_source = cli.join("codex-home");
    fs::create_dir(&codex_source).unwrap();
    fs::write(cli.join("mode"), "hang").unwrap();
    f.server
        .shared
        .agent_summaries
        .fixture_programs(programs, codex_source);
    let mut owner = Socket::open(&f, &f.cookie).await;
    let mut other = Socket::open(&f, &f.cookie).await;
    // Report generation retains the original five choices; Grok and Cursor
    // are summary runners, not additional report choices.
    for kind in ["grok", "cursor"] {
        let response = owner.call("agent_usage_analysis_generate", Some(json!({"settings":{"kind":kind,"model":null},"account_key":null,"insights":null}))).await;
        assert_eq!(response["error"]["code"], "invalid_request");
    }
    let unknown = owner.call("agent_usage_analysis_generate", Some(json!({"settings":{"kind":"unknown","model":null},"account_key":null,"insights":null}))).await;
    assert_eq!(unknown["error"]["code"], "invalid_request");
    let malformed = owner.call("agent_usage_analysis_generate", Some(json!({"settings":{"kind":"copilot","model":null,"extra":true},"account_key":null,"insights":null}))).await;
    assert_eq!(malformed["error"]["code"], "invalid_request");
    let params =
        json!({"settings":{"kind":"claude","model":null},"account_key":null,"insights":null});
    let pending = owner
        .send_call("agent_usage_analysis_generate", Some(params))
        .await;
    timeout(Duration::from_secs(12), async {
        while !cli.join("processes").exists() {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    })
    .await
    .unwrap();
    let foreign = other
        .call(
            "agent_usage_analysis_cancel",
            Some(json!({"request_id":pending})),
        )
        .await;
    assert_eq!(foreign["result"]["cancelled"], false);
    let cancel = owner
        .send_call(
            "agent_usage_analysis_cancel",
            Some(json!({"request_id":pending})),
        )
        .await;
    assert_eq!(
        owner.reply(pending).await["error"]["code"],
        "agent_cancelled"
    );
    assert_eq!(owner.reply(cancel).await["result"]["cancelled"], true);
    let pids: Vec<u32> = serde_json::from_slice(&fs::read(cli.join("processes")).unwrap()).unwrap();
    timeout(Duration::from_secs(6), async {
        while pids
            .iter()
            .any(|pid| crate::runtime::agent_summary::fixture_process_alive(*pid))
        {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    })
    .await
    .unwrap();
    settled(&f).await;
    fs::write(cli.join("mode"), "normal").unwrap();
    let success = owner.call("agent_usage_analysis_generate", Some(json!({"settings":{"kind":"claude","model":null},"account_key":null,"insights":null}))).await;
    assert_eq!(success["result"]["version"], 1, "{success}");
    assert!(success["result"]["document"].is_object());
    assert!(success["result"]["text"].as_str().is_some());
    assert_eq!(
        fs::read_to_string(cli.join("invocations"))
            .unwrap()
            .lines()
            .count(),
        2
    );
    // The model has consumed evidence from A before it starts hanging.  Changing
    // the report in the same run revokes that exact source while it is in flight.
    settled(&f).await;
    fs::remove_file(cli.join("processes")).unwrap();
    fs::write(cli.join("mode"), "hang").unwrap();
    let stale = owner.send_call("agent_usage_analysis_generate", Some(json!({"settings":{"kind":"claude","model":null},"account_key":null,"insights":null}))).await;
    timeout(Duration::from_secs(12), async {
        while !cli.join("processes").exists() {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    })
    .await
    .unwrap();
    let stale_pids: Vec<u32> =
        serde_json::from_slice(&fs::read(cli.join("processes")).unwrap()).unwrap();
    report(&f, B_SESSION).await;
    let retired = owner.reply(stale).await;
    assert!(retired.get("error").is_some(), "{retired}");
    assert!(retired.get("result").is_none(), "{retired}");
    timeout(Duration::from_secs(6), async {
        while stale_pids
            .iter()
            .any(|pid| crate::runtime::agent_summary::fixture_process_alive(*pid))
        {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    })
    .await
    .unwrap();
    owner.close().await;
    other.close().await;
    f.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn provider_copilot_active_is_not_readable_but_formal_history_is_public_only() {
    let f = AgentHttpFixture::new().await;
    let directory = f.root.join(".copilot/session-state").join(COPILOT_A);
    fs::create_dir_all(&directory).unwrap();
    let record = directory.join("events.jsonl");
    let header = json!({"type":"session.start","data":{"sessionId":COPILOT_A}});
    let start = json!({"id":"start","type":"custom_agent.started","timestamp":"2026-11-08T00:00:00Z","data":{"toolCallId":"call:1","agentName":"child"}});
    let public = json!({"id":"message","type":"assistant.message","timestamp":"2026-11-08T00:00:01Z","data":{"parentToolCallId":"call:1","messageId":"m1","content":"public answer"}});
    let hidden = json!({"id":"hidden","type":"assistant.message","timestamp":"2026-11-08T00:00:01Z","hidden":true,"data":{"parentToolCallId":"call:1","messageId":"m2","content":"private secret"}});
    let end = json!({"id":"end","type":"custom_agent.completed","timestamp":"2026-11-08T00:00:02Z","data":{"toolCallId":"call:1","agentName":"child"}});
    fs::write(&record, format!("{header}\n{start}\n{public}\n{hidden}\n")).unwrap();
    f.server
        .shared
        .agent_usage
        .fixture_sources(Sources::new(Some(f.root.clone()), None, None));
    let (address, mut invocation) = child_scope(&f.server, &f.secret(), f.pane).await;
    invocation.operation = Invocation::AgentReport(Event::CopilotStart {
        session: CopilotSessionId::parse(COPILOT_A).unwrap(),
    });
    assert_eq!(
        invoke(&address, &invocation).await,
        Reply::ReportAccepted(invocation.target)
    );
    let mut screen = Socket::open(&f, &f.cookie).await;
    let target = json!({"workspace_id":f.workspace,"pane_id":f.pane,"run_id":f.run});
    let listed = screen.call("codex_subagents", Some(target.clone())).await;
    let revision = listed["result"]["source"]["report_revision"].clone();
    assert_eq!(listed["result"]["agents"][0]["transcript_available"], false);
    let mut open = target.clone();
    open["agent_id"] = json!("call:1");
    open["report_revision"] = revision.clone();
    assert!(
        screen
            .call("child_transcript_open", Some(open.clone()))
            .await["error"]
            .is_object()
    );
    assert!(screen.call("child_usage_open", Some(open.clone())).await["error"].is_object());
    fs::write(
        &record,
        format!("{header}\n{start}\n{public}\n{hidden}\n{end}\n"),
    )
    .unwrap();
    let mut history = target.clone();
    history["report_revision"] = revision;
    let history = screen.call("child_history", Some(history)).await;
    let entry = history["result"]["items"][0]["entry_id"].clone();
    assert_eq!(history["result"]["items"][0]["usage_available"], false);
    open["entry_id"] = entry;
    assert!(
        screen
            .call("child_history_usage_open", Some(open.clone()))
            .await["error"]
            .is_object()
    );
    let opened = screen
        .call("child_history_transcript_open", Some(open))
        .await;
    let selection = opened["result"]["selection_id"].clone();
    let page = screen
        .call(
            "child_transcript_read",
            Some(json!({"selection_id":selection})),
        )
        .await;
    assert!(page.to_string().contains("public answer"), "{page}");
    assert!(!page.to_string().contains("private secret"), "{page}");
    screen.close().await;
    f.finish().await;
}

// This uses the same foreground process and publication pause as the existing
// report / Codex selected tests; only the isolated AGY data is different.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn provider_agy_descriptor_change_revokes_queued_view_without_parent_change() {
    use sodashitsu_protocol::agent_report::AgySessionId;
    use std::os::unix::fs::PermissionsExt;
    const PARENT: &str = "11111111-1111-4111-8111-111111111111";
    const CHILD: &str = "22222222-2222-4222-8222-222222222222";
    let f = AgentHttpFixture::with_shell().await;
    let system = f
        .root
        .join(".gemini/antigravity-cli/brain")
        .join(PARENT)
        .join(".system_generated");
    fs::create_dir_all(system.join("logs")).unwrap();
    fs::create_dir_all(system.join("subagents")).unwrap();
    fs::write(
        system.join("logs/transcript.jsonl"),
        include_str!("provider-agy-parent.jsonl"),
    )
    .unwrap();
    let descriptor = system.join("subagents").join(format!("{CHILD}.json"));
    fs::write(&descriptor, include_str!("provider-agy-alive.json")).unwrap();
    let child_logs = f
        .root
        .join(".gemini/antigravity-cli/brain")
        .join(CHILD)
        .join(".system_generated/logs");
    fs::create_dir_all(&child_logs).unwrap();
    fs::write(
        child_logs.join("transcript.jsonl"),
        include_str!("provider-agy-child.jsonl"),
    )
    .unwrap();
    let shared = f.server.shared.clone();
    shared
        .agent_usage
        .fixture_sources(Sources::new(Some(f.root.clone()), None, None));
    let (_, mut claim) = child_scope(&f.server, &f.secret(), f.pane).await;
    claim.operation = Invocation::AgentReport(Event::AgyStart {
        session: AgySessionId::parse(PARENT).unwrap(),
    });
    let actor = f.root.join("agy");
    fs::copy("/usr/bin/python3", &actor).unwrap();
    fs::set_permissions(&actor, fs::Permissions::from_mode(0o700)).unwrap();
    let script = f.root.join("provider-agy.py");
    fs::write(&script,r#"import os,pathlib,socket,sys,time
with socket.socket(socket.AF_UNIX,socket.SOCK_STREAM) as peer:
 peer.connect('\0'+os.environ['SODA_PANE_SOCKET']); peer.sendall(pathlib.Path(sys.argv[1]).read_bytes()); reply=peer.makefile('rb').readline()
pathlib.Path(sys.argv[2]).write_bytes(reply)
while True: time.sleep(.1)
"#).unwrap();
    let path = f.root.join("agy-claim");
    let ready = f.root.join("agy-ready");
    fs::write(&path, claim.encode()).unwrap();
    let command = format!(
        "{} {} {} {}\n",
        actor.display(),
        script.display(),
        path.display(),
        ready.display()
    );
    let secret = f.secret();
    let lease = shared
        .clients
        .register(&shared.auth, secret.clone())
        .unwrap();
    let input = shared
        .panes
        .call(
            secret,
            Operation::Input(
                f.pane,
                f.run,
                lease.grant(&shared.auth).unwrap(),
                command.as_bytes().to_vec(),
            ),
        )
        .await
        .unwrap();
    assert_eq!(input["accepted_bytes"], command.len());
    timeout(Duration::from_secs(7), async {
        while !ready.exists() {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .unwrap();
    assert_eq!(
        Reply::parse(&fs::read(ready).unwrap()).unwrap(),
        Reply::ReportAccepted(claim.target)
    );
    let target = json!({"workspace_id":f.workspace,"pane_id":f.pane,"run_id":f.run});
    let mut first = Socket::open(&f, &f.cookie).await;
    let mut second = Socket::open(&f, &f.cookie).await;
    let baseline = first.call("codex_subagents", Some(target.clone())).await;
    assert_eq!(baseline["result"]["count"], 1, "{baseline}");
    let gate = shared.agent_usage.publication_fixture();
    let pending = first
        .send_call("codex_subagents", Some(target.clone()))
        .await;
    timeout(QUICK, gate.ready.notified()).await.unwrap();
    let descriptor_old = fs::read_to_string(&descriptor).unwrap();
    let descriptor_new = descriptor_old.replace("Integration Probe", "Changed Role");
    assert_ne!(descriptor_old, descriptor_new);
    fs::write(&descriptor, descriptor_new).unwrap();
    // An unrelated scan adopts a fresh descriptor seal while parent bytes stay fixed.
    let refreshed = second.call("codex_subagents", Some(target)).await;
    assert_ne!(refreshed["error"], Value::Null); // first read detects changed identity
    gate.resume.notify_one();
    rejected(first.reply(pending).await, "agent_changed");
    first.close().await;
    second.close().await;
    drop(lease);
    drop(shared);
    f.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn provider_muse_selection_purpose_socket_and_queued_report_clear() {
    use sodashitsu_protocol::agent_report::{MuseSessionId, Source};
    use std::os::unix::fs::PermissionsExt;
    const PARENT: &str = "01a1b40b-85fb-7eb2-bacf-afa29c999bc9";
    const CHILD: &str = "01a1b40b-a06a-7d31-b41b-e2b731d3874a";
    const SESSION: &str = "22222222-2222-4222-8222-222222222222";
    let f = AgentHttpFixture::with_shell().await;
    let dir = f
        .root
        .join(".local/share/muse/sessions/2026/11/07")
        .join(PARENT);
    fs::create_dir_all(&dir).unwrap();
    let rows: Vec<String> = include_str!("provider-muse-parent.jsonl")
        .lines()
        .filter_map(|line| {
            let mut row: Value = serde_json::from_str(line).unwrap();
            if row["payload_type"] == "subagent.control.result_ready" {
                return None;
            }
            if row["payload_type"] == "subagent.control.child_session_bound" {
                row["payload"]["record"]["child_session_id"] = json!(SESSION);
                row["payload"]["record"]["schema_version"] = json!(1);
                row["payload"]["record"]["storage_layout"] = json!("nested_session_v1");
            }
            Some(row.to_string())
        })
        .collect();
    fs::write(dir.join("session.jsonl"), rows.join("\n") + "\n").unwrap();
    let child = dir.join("subagent").join(SESSION);
    fs::create_dir_all(&child).unwrap();
    let row = json!({"schema_version":1,"payload_schema_version":1,"stream":{"kind":"session","id":SESSION},"payload_type":"runtime.session","payload":{"kind":"run","event":{"kind":"workflow_child_result_submitted","child_session_stream":{"kind":"session","id":SESSION},"payload":{"text":"public child answer"}}}});
    fs::write(child.join("session.jsonl"), format!("{row}\n")).unwrap();
    let shared = f.server.shared.clone();
    shared
        .agent_usage
        .fixture_sources(Sources::new(Some(f.root.clone()), None, None));
    let (_, mut claim) = child_scope(&f.server, &f.secret(), f.pane).await;
    claim.operation = Invocation::AgentReport(Event::MuseStart {
        session: MuseSessionId::parse(PARENT).unwrap(),
        source: Source::Startup,
    });
    let actor = f.root.join("muse");
    fs::copy("/usr/bin/python3", &actor).unwrap();
    fs::set_permissions(&actor, fs::Permissions::from_mode(0o700)).unwrap();
    let script = f.root.join("provider-muse.py");
    fs::write(&script,r#"import os,pathlib,socket,sys,time
with socket.socket(socket.AF_UNIX,socket.SOCK_STREAM) as peer:
 peer.connect('\0'+os.environ['SODA_PANE_SOCKET']); peer.sendall(pathlib.Path(sys.argv[1]).read_bytes()); reply=peer.makefile('rb').readline()
pathlib.Path(sys.argv[2]).write_bytes(reply)
while not pathlib.Path(sys.argv[3]).exists(): time.sleep(.01)
"#).unwrap();
    let path = f.root.join("muse-claim");
    let ready = f.root.join("muse-ready");
    let stop = f.root.join("muse-stop");
    fs::write(&path, claim.encode()).unwrap();
    let command = format!(
        "{} {} {} {} {}\n",
        actor.display(),
        script.display(),
        path.display(),
        ready.display(),
        stop.display()
    );
    let secret = f.secret();
    let lease = shared
        .clients
        .register(&shared.auth, secret.clone())
        .unwrap();
    let input = shared
        .panes
        .call(
            secret,
            Operation::Input(
                f.pane,
                f.run,
                lease.grant(&shared.auth).unwrap(),
                command.as_bytes().to_vec(),
            ),
        )
        .await
        .unwrap();
    assert_eq!(input["accepted_bytes"], command.len());
    timeout(Duration::from_secs(7), async {
        while !ready.exists() {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .unwrap();
    assert_eq!(
        Reply::parse(&fs::read(ready).unwrap()).unwrap(),
        Reply::ReportAccepted(claim.target)
    );
    let mut owner = Socket::open(&f, &f.cookie).await;
    let mut other = Socket::open(&f, &f.cookie).await;
    let target = json!({"workspace_id":f.workspace,"pane_id":f.pane,"run_id":f.run});
    let listed = owner.call("codex_subagents", Some(target.clone())).await;
    assert_eq!(listed["result"]["count"], 1, "{listed}");
    let mut open = target;
    open["report_revision"] = listed["result"]["source"]["report_revision"].clone();
    open["agent_id"] = json!(CHILD);
    let selection = owner
        .call("child_transcript_open", Some(open.clone()))
        .await["result"]["selection_id"]
        .clone();
    assert!(selection.is_string());
    assert!(
        owner
            .call("child_usage_read", Some(json!({"selection_id":selection})))
            .await["error"]
            .is_object()
    );
    assert!(
        other
            .call(
                "child_transcript_read",
                Some(json!({"selection_id":selection}))
            )
            .await["error"]
            .is_object()
    );
    let mut watcher = Socket::open(&f, &f.cookie).await;
    let subscription = Uuid::new_v4();
    let watched=watcher.call("agent_conversation_source_watch",Some(json!({"workspace_id":f.workspace,"pane_id":f.pane,"run_id":f.run,"subscription_id":subscription}))).await;
    assert_eq!(watched["result"]["source"]["kind"], "muse");
    let gate = shared.agent_usage.publication_fixture();
    let pending = owner
        .send_call(
            "child_transcript_read",
            Some(json!({"selection_id":selection})),
        )
        .await;
    timeout(QUICK, gate.ready.notified()).await.unwrap();
    fs::write(stop, b"").unwrap();
    assert_eq!(
        timeout(Duration::from_secs(7), watcher.value())
            .await
            .unwrap(),
        json!({"event":"agent_conversation_source_changed","subscription_id":subscription})
    );
    gate.resume.notify_one();
    rejected(owner.reply(pending).await, "agent_changed");
    watcher.close().await;
    owner.close().await;
    other.close().await;
    drop(lease);
    drop(shared);
    f.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn provider_list_keeps_parent_gate_until_cancelled_worker_exits() {
    let f = AgentHttpFixture::new().await;
    let directory = f.root.join(".copilot/session-state").join(COPILOT_A);
    fs::create_dir_all(&directory).unwrap();
    let header = json!({"type":"session.start","data":{"sessionId":COPILOT_A}});
    let start = json!({"id":"start","type":"custom_agent.started","timestamp":"2026-11-08T00:00:00Z","data":{"toolCallId":"call:1","agentName":"child"}});
    fs::write(
        directory.join("events.jsonl"),
        format!("{header}\n{start}\n"),
    )
    .unwrap();
    let (address, mut invocation) = child_scope(&f.server, &f.secret(), f.pane).await;
    invocation.operation = Invocation::AgentReport(Event::CopilotStart {
        session: CopilotSessionId::parse(COPILOT_A).unwrap(),
    });
    assert_eq!(
        invoke(&address, &invocation).await,
        Reply::ReportAccepted(invocation.target)
    );
    let (opened, cancelled, release) = hold_open_record(&f);
    let target = json!({"workspace_id":f.workspace,"pane_id":f.pane,"run_id":f.run});
    let mut original = Socket::open(&f, &f.cookie).await;
    let mut other = Socket::open(&f, &f.cookie).await;
    original
        .send_call("codex_subagents", Some(target.clone()))
        .await;
    timeout(QUICK, opened.notified()).await.unwrap();
    original.close().await;
    timeout(QUICK, cancelled.notified()).await.unwrap();
    // The cancellation reached the worker, but the channel still holds that
    // worker inside the same parent gate. A second socket must not scan yet.
    rejected(
        other.call("codex_subagents", Some(target.clone())).await,
        "capacity",
    );
    release.send(()).unwrap();
    timeout(QUICK, f.server.shared.agent_usage.wait_for_read_capacity())
        .await
        .unwrap();
    let listed = other.call("codex_subagents", Some(target)).await;
    assert_eq!(listed["result"]["status"], "ok", "{listed}");
    assert_eq!(listed["result"]["count"], 1, "{listed}");
    other.close().await;
    f.finish().await;
}

const ACTOR: &str = r###"# Invoked only as: <copied-python-bin-named-muse> resume <UUIDv7>.
# The working directory is the private fixture root; no extra argv are allowed.
import os
import pathlib
import socket
import sys
import time
import uuid

if len(sys.argv) != 2 or uuid.UUID(sys.argv[1]).version != 7:
    raise SystemExit(2)
root = pathlib.Path.cwd()
(root / 'resume-actor-ready').write_text('ready')
sent = False
while not (root / 'resume-actor-stop').exists():
    if not sent and (root / 'resume-hook-trigger').exists():
        with socket.socket(socket.AF_UNIX, socket.SOCK_STREAM) as peer:
            peer.settimeout(5)
            peer.connect('\0' + os.environ['SODA_PANE_SOCKET'])
            peer.sendall((root / 'resume-hook-claim').read_bytes())
            reply = peer.makefile('rb').readline(32769)
        (root / 'resume-hook-reply').write_bytes(reply)
        sent = True
    time.sleep(.01)
"###;
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn muse_resume_argv_attaches_and_hook_replaces_without_revival() {
    use sodashitsu_protocol::agent_report::{MuseSessionId, Source};
    use std::os::unix::fs::PermissionsExt;
    const A: &str = "01a1b40b-85fb-7eb2-bacf-afa29c999bc9";
    const B: &str = "01a1b40b-85fb-7eb2-bacf-afa29c999bc8";
    let mut f = AgentHttpFixture::with_shell().await;
    let shared = f.server.shared.clone();
    for (id, text) in [(A, "resume A body"), (B, "hook B body")] {
        let dir = f
            .root
            .join(".local/share/muse/sessions/2026/11/07")
            .join(id);
        fs::create_dir_all(&dir).unwrap();
        let row = json!({"schema_version":1,"payload_schema_version":1,"stream":{"kind":"session","id":id},"recorded_at":1794022023282150i64,"payload_type":"runtime.session","payload":{"kind":"run","event":{"kind":"assistant_message_committed","text":text}}});
        fs::write(dir.join("session.jsonl"), format!("{row}\n")).unwrap();
    }
    shared
        .agent_usage
        .fixture_sources(Sources::new(Some(f.root.clone()), None, None));
    let (address, mut claim) = child_scope(&f.server, &f.secret(), f.pane).await;
    let _ = address;
    claim.operation = Invocation::AgentReport(Event::MuseStart {
        session: MuseSessionId::parse(B).unwrap(),
        source: Source::Clear,
    });
    fs::write(f.root.join("resume-hook-claim"), claim.encode()).unwrap();
    let bin = f.root.join("bin");
    fs::create_dir_all(&bin).unwrap();
    let muse = bin.join("muse");
    fs::copy("/usr/bin/python3", &muse).unwrap();
    fs::set_permissions(&muse, fs::Permissions::from_mode(0o700)).unwrap();
    fs::write(f.root.join("resume"), ACTOR).unwrap();
    let lease = shared.clients.register(&shared.auth, f.secret()).unwrap();
    let command = format!("{} resume {}\n", muse.display(), A);
    let input = shared
        .panes
        .call(
            f.secret(),
            Operation::Input(
                f.pane,
                f.run,
                lease.grant(&shared.auth).unwrap(),
                command.as_bytes().to_vec(),
            ),
        )
        .await
        .unwrap();
    assert_eq!(input["accepted_bytes"], command.len());
    timeout(Duration::from_secs(7), async {
        while !f.root.join("resume-actor-ready").exists() {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .unwrap();
    let mut waiter = Socket::open(&f, &f.cookie).await;
    let mut reader = Socket::open(&f, &f.cookie).await;
    let subscription = Uuid::new_v4();
    let target = json!({"workspace_id":f.workspace,"pane_id":f.pane,"run_id":f.run,"subscription_id":subscription});
    assert!(
        waiter
            .call("agent_conversation_source_watch", Some(target.clone()))
            .await["result"]["source"]
            .is_null()
    );
    let mut display = Socket::open(&f, &f.cookie).await;
    let display_subscription = Uuid::new_v4();
    let watched = display
        .call(
            "agent_display_watch",
            Some(json!({
                "subscription_id":display_subscription,
                "panes":[{"workspace_id":f.workspace,"pane_id":f.pane,"run_id":f.run}]
            })),
        )
        .await;
    assert_eq!(
        watched["result"]["subscription_id"],
        json!(display_subscription)
    );
    // No report_read request intervenes: the existing display completion itself
    // must retire the unreported watch's generation.
    assert_eq!(
        timeout(Duration::from_secs(7), waiter.value())
            .await
            .unwrap(),
        json!({"event":"agent_conversation_source_changed","subscription_id":subscription})
    );
    let _ = display
        .call(
            "agent_display_watch",
            Some(json!({"subscription_id":display_subscription,"panes":[]})),
        )
        .await;
    let source = reader.call("agent_conversation_source_watch", Some(json!({
        "workspace_id":f.workspace,"pane_id":f.pane,"run_id":f.run,"subscription_id":Uuid::new_v4()
    }))).await;
    assert_eq!(source["result"]["source"]["kind"], "muse", "{source}");
    assert_eq!(source["result"]["source"]["session_id"], A, "{source}");
    let body = reader.call(METHOD, Some(json!({"workspace_id":f.workspace,"pane_id":f.pane,"run_id":f.run,"kind":"muse","session_id":A}))).await;
    assert_eq!(
        body["result"]["messages"][0]["text"], "resume A body",
        "{body}"
    );
    tokio::time::sleep(Duration::from_millis(300)).await; // Existing per-run observation admission interval.
    let (sample_gate, release_sample) = shared.agents.pause_after_sample_for_test();
    let (observed, ()) = tokio::join!(f.post("observe").json(&f.target()).send(), async {
        sample_gate.entered().await;
        fs::write(f.root.join("resume-hook-trigger"), b"").unwrap();
        timeout(Duration::from_secs(7), async {
            while !f.root.join("resume-hook-reply").exists() {
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
        })
        .await
        .unwrap();
        assert_eq!(
            Reply::parse(&fs::read(f.root.join("resume-hook-reply")).unwrap()).unwrap(),
            Reply::ReportAccepted(claim.target)
        );
        release_sample.send(()).unwrap();
    });
    // The held sample may be rejected as changed; its A candidate must never
    // override the already accepted B hook.
    let observed = observed.unwrap();
    match observed.status() {
        reqwest::StatusCode::OK => {
            sodashitsu_agent_observation::Reply::parse(&observed.bytes().await.unwrap()).unwrap();
        }
        reqwest::StatusCode::CONFLICT => {
            let error: Value = observed.json().await.unwrap();
            assert_eq!(error["error"]["code"], "agent_changed", "{error}");
        }
        status => panic!("unexpected held observation status: {status}"),
    }
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert_eq!(
        f.observe().await.status(),
        sodashitsu_agent_observation::Status::Observed
    );
    let mut verify = Socket::open(&f, &f.cookie).await;
    let after = verify.call("agent_conversation_source_watch", Some(json!({
        "workspace_id":f.workspace,"pane_id":f.pane,"run_id":f.run,"subscription_id":Uuid::new_v4()
    }))).await;
    assert_eq!(after["result"]["source"]["session_id"], B, "{after}");
    let body = verify.call(METHOD, Some(json!({"workspace_id":f.workspace,"pane_id":f.pane,"run_id":f.run,"kind":"muse","session_id":B}))).await;
    assert_eq!(
        body["result"]["messages"][0]["text"], "hook B body",
        "{body}"
    );
    // Hold a real sample from the old run until the existing report generation
    // has closed during stop, then start the same pane with no inherited source.
    tokio::time::sleep(Duration::from_millis(300)).await;
    let target = sodashitsu_agent_observation::Request::new(f.workspace, f.pane, f.run).unwrap();
    let caller = shared.agents.caller(f.secret()).unwrap();
    let scope = shared
        .panes
        .binding_scope(shared.agents.bind(caller, target).unwrap())
        .await
        .unwrap();
    let (old_gate, release_old) = shared.agents.pause_after_sample_for_test();
    let (old_reply, stop_reply) = tokio::join!(f.post("observe").json(&f.target()).send(), async {
        old_gate.entered().await;
        let stop = f
            .client
            .post(format!("{}/api/v1/panes/{}/stop", f.server.url(), f.pane))
            .header("cookie", &f.cookie)
            .header("soda-connection-id", &reader.id)
            .header("soda-run-id", f.run.to_string())
            .send();
        tokio::pin!(stop);
        let completed = tokio::select! {
            value = &mut stop => Some(value),
            _ = scope.report_ended() => None,
        };
        release_old.send(()).unwrap();
        match completed {
            Some(value) => value,
            None => stop.await,
        }
    });
    let _ = old_reply; // Either a cancelled or stale read is acceptable.
    assert_eq!(stop_reply.unwrap().status(), reqwest::StatusCode::OK);
    let started = f
        .client
        .post(format!("{}/api/v1/panes/{}/start", f.server.url(), f.pane))
        .header("cookie", &f.cookie)
        .send()
        .await
        .unwrap();
    assert_eq!(started.status(), reqwest::StatusCode::OK);
    let status: Value = f
        .client
        .get(format!("{}/api/v1/panes/{}/status", f.server.url(), f.pane))
        .header("cookie", &f.cookie)
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    let next_run: Uuid = status["run_id"].as_str().unwrap().parse().unwrap();
    assert_ne!(f.run, next_run);
    f.run = next_run;
    let latest = verify.call("agent_conversation_source_watch", Some(json!({
        "workspace_id":f.workspace,"pane_id":f.pane,"run_id":f.run,"subscription_id":Uuid::new_v4()
    }))).await;
    assert!(latest["result"]["source"].is_null(), "{latest}");
    fs::write(f.root.join("resume-actor-stop"), b"").unwrap();
    waiter.close().await;
    display.close().await;
    reader.close().await;
    verify.close().await;
    drop(lease);
    drop(shared);
    f.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn muse_resume_fork_readiness_observation_publishes_its_source() {
    use sodashitsu_protocol::agent_report::{ReportedEngine, State};
    use std::os::unix::fs::PermissionsExt;
    const SESSION: &str = "01a1b40b-85fb-7eb2-bacf-afa29c999bc9";
    let f = AgentHttpFixture::with_shell().await;
    let shared = f.server.shared.clone();
    let bin = f.root.join("bin");
    fs::create_dir_all(&bin).unwrap();
    let muse = bin.join("muse");
    fs::copy("/usr/bin/python3", &muse).unwrap();
    fs::set_permissions(&muse, fs::Permissions::from_mode(0o700)).unwrap();
    fs::write(f.root.join("resume"), ACTOR).unwrap();
    let lease = shared.clients.register(&shared.auth, f.secret()).unwrap();
    let command = format!("{} resume {}\n", muse.display(), SESSION);
    shared
        .panes
        .call(
            f.secret(),
            Operation::Input(
                f.pane,
                f.run,
                lease.grant(&shared.auth).unwrap(),
                command.as_bytes().to_vec(),
            ),
        )
        .await
        .unwrap();
    timeout(Duration::from_secs(7), async {
        while !f.root.join("resume-actor-ready").exists() {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .unwrap();
    let mut watcher = Socket::open(&f, &f.cookie).await;
    let subscription = Uuid::new_v4();
    let target = json!({"workspace_id":f.workspace,"pane_id":f.pane,"run_id":f.run,"subscription_id":subscription});
    assert!(
        watcher
            .call("agent_conversation_source_watch", Some(target))
            .await["result"]["source"]
            .is_null()
    );
    // Use the exact fork readiness target and observation path. No display
    // watch or caller observation is started to provide another adoption path.
    let request = sodashitsu_agent_observation::Request::new(f.workspace, f.pane, f.run).unwrap();
    let reader = shared
        .agents
        .fork_reader(&f.secret(), request, None)
        .unwrap();
    let target = shared.agents.bind_fork_read(&reader).unwrap();
    let sample = shared
        .panes
        .observe_agent(shared.agents.admit(target).unwrap())
        .await
        .unwrap();
    assert_eq!(
        sample.status(),
        sodashitsu_agent_observation::Status::Observed
    );
    let scope = shared
        .panes
        .fork_binding_scope(shared.agents.bind_fork_read(&reader).unwrap())
        .await
        .unwrap();
    assert!(
        matches!(scope.check_report().unwrap(), State::Reported { engine: ReportedEngine::Muse, session, .. } if session.as_str() == SESSION)
    );
    assert_eq!(
        timeout(Duration::from_secs(7), watcher.value())
            .await
            .unwrap(),
        json!({"event":"agent_conversation_source_changed","subscription_id":subscription})
    );
    fs::write(f.root.join("resume-actor-stop"), b"").unwrap();
    watcher.close().await;
    drop(scope);
    drop(lease);
    drop(shared);
    f.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn copilot_resume_fork_observation_and_separate_group_hooks() {
    use sodashitsu_protocol::agent_report::{CopilotSessionId, ReportedEngine, Source, State};
    use std::os::unix::fs::PermissionsExt;
    const NEW: &str = "22222222-2222-4222-8222-222222222222";
    const OTHER: &str = "33333333-3333-4333-8333-333333333333";
    let mut f = AgentHttpFixture::with_shell().await;
    let shared = f.server.shared.clone();
    let (address, mut claim) = child_scope(&f.server, &f.secret(), f.pane).await;
    for (name, id) in [("same", NEW), ("other", OTHER)] {
        claim.operation = Invocation::AgentReport(Event::CopilotStart {
            session: CopilotSessionId::parse(id).unwrap(),
        });
        fs::write(f.root.join(format!("{name}-claim")), claim.encode()).unwrap();
    }
    // A small native actor preserves the real --resume argv in /proc. Its hook
    // subprocess explicitly enters another process group on the same PTY.
    let c = f.root.join("actor.c");
    fs::write(&c, r#"#include <unistd.h>
#include <sys/wait.h>
#include <stdio.h>
#include <string.h>
int main(int n,char **v) {
 if(n!=3 || strcmp(v[1],"--resume")) return 2;
 FILE *f=fopen("copilot-ready","w"); if(!f)return 3; fclose(f);
 const char *names[]={"same","other"};
 for(int i=0;i<2;i++) {
  char path[80]; snprintf(path,sizeof(path),"%s-trigger",names[i]);
  while(access(path,F_OK)) usleep(10000);
  pid_t p=fork(); if(p==0) { if(setpgid(0,0)!=0 || getpgrp()!=getpid()) _exit(7); execl("/usr/bin/python3","python3","hook.py",names[i],(char*)0); _exit(4); }
  if(p<0)return 5; int status=0; waitpid(p,&status,0); if(status)return 6;
 }
 while(access("copilot-stop",F_OK)) usleep(10000);
 return 0;
}
"#).unwrap();
    fs::write(
        f.root.join("hook.py"),
        r#"import os,pathlib,socket,sys
name=sys.argv[1]
with socket.socket(socket.AF_UNIX,socket.SOCK_STREAM) as peer:
 peer.connect('\0'+os.environ['SODA_PANE_SOCKET'])
 peer.sendall(pathlib.Path(name+'-claim').read_bytes())
 pathlib.Path(name+'-reply').write_bytes(peer.makefile('rb').readline())
"#,
    )
    .unwrap();
    let bin = f.root.join("bin");
    fs::create_dir_all(&bin).unwrap();
    let actor = bin.join("copilot");
    assert!(
        std::process::Command::new("cc")
            .arg(&c)
            .arg("-o")
            .arg(&actor)
            .status()
            .unwrap()
            .success()
    );
    fs::set_permissions(&actor, fs::Permissions::from_mode(0o700)).unwrap();
    let lease = shared.clients.register(&shared.auth, f.secret()).unwrap();
    let command = format!("{} --resume {}\n", actor.display(), NEW);
    shared
        .panes
        .call(
            f.secret(),
            Operation::Input(
                f.pane,
                f.run,
                lease.grant(&shared.auth).unwrap(),
                command.into_bytes(),
            ),
        )
        .await
        .unwrap();
    timeout(Duration::from_secs(7), async {
        while !f.root.join("copilot-ready").exists() {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .unwrap();
    let request = sodashitsu_agent_observation::Request::new(f.workspace, f.pane, f.run).unwrap();
    let reader = shared
        .agents
        .fork_reader(&f.secret(), request, None)
        .unwrap();
    let target = shared.agents.bind_fork_read(&reader).unwrap();
    shared
        .panes
        .observe_agent(shared.agents.admit(target).unwrap())
        .await
        .unwrap();
    let scope = shared
        .panes
        .fork_binding_scope(shared.agents.bind_fork_read(&reader).unwrap())
        .await
        .unwrap();
    assert!(
        matches!(scope.check_report().unwrap(), State::Reported { engine: ReportedEngine::Copilot, session, source: Source::Resume } if session.as_str()==NEW)
    );
    drop(scope);
    for (name, id) in [("same", NEW), ("other", OTHER)] {
        fs::write(f.root.join(format!("{name}-trigger")), b"").unwrap();
        timeout(Duration::from_secs(7), async {
            while !f.root.join(format!("{name}-reply")).exists() {
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
        })
        .await
        .unwrap();
        assert_eq!(
            Reply::parse(&fs::read(f.root.join(format!("{name}-reply"))).unwrap()).unwrap(),
            Reply::ReportAccepted(claim.target)
        );
        let reported: Value = f
            .post("reported")
            .json(&f.target())
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        assert_eq!(reported["agent"]["session_id"], id);
        assert_eq!(reported["agent"]["source"], "startup");
        tokio::time::sleep(Duration::from_millis(300)).await;
        let _ = f.observe().await;
        let after: Value = f
            .post("reported")
            .json(&f.target())
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        assert_eq!(after["agent"]["session_id"], id);
        assert_eq!(after["agent"]["source"], "startup");
    }
    fs::write(f.root.join("copilot-stop"), b"").unwrap();
    let mut socket = Socket::open(&f, &f.cookie).await;
    let stopped = f
        .client
        .post(format!("{}/api/v1/panes/{}/stop", f.server.url(), f.pane))
        .header("cookie", &f.cookie)
        .header("soda-connection-id", &socket.id)
        .header("soda-run-id", f.run.to_string())
        .send()
        .await
        .unwrap();
    assert_eq!(stopped.status(), reqwest::StatusCode::OK);
    assert_eq!(
        f.client
            .post(format!("{}/api/v1/panes/{}/start", f.server.url(), f.pane))
            .header("cookie", &f.cookie)
            .send()
            .await
            .unwrap()
            .status(),
        reqwest::StatusCode::OK
    );
    let status: Value = f
        .client
        .get(format!("{}/api/v1/panes/{}/status", f.server.url(), f.pane))
        .header("cookie", &f.cookie)
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    let next: Uuid = status["run_id"].as_str().unwrap().parse().unwrap();
    assert_ne!(next, f.run);
    f.run = next;
    let fresh = socket.call("agent_conversation_source_watch",Some(json!({"workspace_id":f.workspace,"pane_id":f.pane,"run_id":f.run,"subscription_id":Uuid::new_v4()}))).await;
    assert!(fresh["result"]["source"].is_null(), "{fresh}");
    socket.close().await;
    drop(address);
    drop(lease);
    drop(shared);
    f.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn agy_direct_root_resume_hook_takeover_and_exec_retirement() {
    direct_root_resume_hook_takeover_and_exec_retirement(
        sodashitsu_protocol::agent_report::ReportedEngine::Agy,
    )
    .await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn grok_cursor_direct_root_resume_hook_takeover_and_exec_retirement() {
    use sodashitsu_protocol::agent_report::ReportedEngine;
    for engine in [ReportedEngine::Grok, ReportedEngine::Cursor] {
        direct_root_resume_hook_takeover_and_exec_retirement(engine).await;
    }
}

async fn direct_root_resume_hook_takeover_and_exec_retirement(
    engine: sodashitsu_protocol::agent_report::ReportedEngine,
) {
    use sodashitsu_protocol::agent_report::{
        AgySessionId, CursorSessionId, GrokSessionId, ReportedEngine, Source, State,
    };
    use std::os::unix::fs::PermissionsExt;
    const FIRST: &str = "11111111-1111-4111-8111-111111111111";
    const NEXT: &str = "22222222-2222-4222-8222-222222222222";
    let f = AgentHttpFixture::with_shell().await;
    let shared = f.server.shared.clone();
    let (kind, binary, argument, record, body) = match engine {
        ReportedEngine::Agy => (
            "agy",
            "agy",
            "--conversation",
            f.root
                .join(".gemini/antigravity-cli/brain")
                .join(FIRST)
                .join(".system_generated/logs/transcript.jsonl"),
            json!({"type":"USER_INPUT","created_at":"2026-10-15T12:00:00Z","content":"AGY fixture","cwd":f.root}),
        ),
        ReportedEngine::Grok => (
            "grok",
            "grok",
            "--resume",
            f.root
                .join(".grok/sessions/group")
                .join(FIRST)
                .join("chat_history.jsonl"),
            json!({"type":"user","content":[{"type":"text","text":"Grok fixture"}]}),
        ),
        ReportedEngine::Cursor => (
            "cursor",
            "cursor-agent",
            "--resume",
            f.root
                .join(".cursor/projects/group/agent-transcripts")
                .join(FIRST)
                .join(format!("{FIRST}.jsonl")),
            json!({"role":"user","message":{"content":[{"type":"text","text":"Cursor fixture"}]}}),
        ),
        _ => panic!("unsupported test engine"),
    };
    fs::create_dir_all(record.parent().unwrap()).unwrap();
    fs::write(&record, format!("{body}\n")).unwrap();
    shared
        .agent_usage
        .fixture_sources(Sources::new(Some(f.root.clone()), None, None));
    let bin = f.root.join("agy-bin");
    fs::create_dir_all(&bin).unwrap();
    let actor = bin.join(binary);
    let c = f.root.join("agy-root-actor.c");
    fs::write(&c, r#"#include <unistd.h>
#include <sys/wait.h>
#include <stdio.h>
#include <string.h>
int main(int n,char **v) {
 if(n!=3 || strcmp(v[1],"ARGUMENT_PLACEHOLDER") || getpid()!=getpgrp() || getsid(0)!=getpid()) return 2;
 FILE *f=fopen("agy-root-ready","w"); if(!f)return 3; fclose(f);
 const char *names[]={"agy-same","agy-next","cursor-first","cursor-conflict"};
 for(int i=0;i<2+2*IS_CURSOR;i++) {
  char path[80]; snprintf(path,sizeof(path),"%s-trigger",names[i]);
  while(access(path,F_OK)) usleep(10000);
  pid_t p=fork(); if(p==0) { execl("/usr/bin/python3","python3","agy-hook.py",names[i],(char*)0); _exit(4); }
  if(p<0)return 5; int status=0; if(waitpid(p,&status,0)!=p || !WIFEXITED(status) || WEXITSTATUS(status)!=0)return 6;
 }
 while(access("agy-exec",F_OK)) usleep(10000);
 execl("/bin/sleep","sleep","30",(char*)0); return 7;
}
"#.replace("ARGUMENT_PLACEHOLDER", argument).replace("IS_CURSOR", if engine == ReportedEngine::Cursor { "1" } else { "0" })).unwrap();
    fs::write(
        f.root.join("agy-hook.py"),
        r#"import os,pathlib,socket,sys
name=sys.argv[1]
with socket.socket(socket.AF_UNIX,socket.SOCK_STREAM) as peer:
 peer.connect('\0'+os.environ['SODA_PANE_SOCKET'])
 peer.sendall(pathlib.Path(name+'-claim').read_bytes())
 reply=peer.makefile('rb').readline()
 temporary=pathlib.Path(name+'-reply.tmp')
 temporary.write_bytes(reply)
 os.replace(temporary,name+'-reply')
"#,
    )
    .unwrap();
    assert!(
        std::process::Command::new("cc")
            .arg(&c)
            .arg("-o")
            .arg(&actor)
            .status()
            .unwrap()
            .success()
    );
    fs::set_permissions(&actor, fs::Permissions::from_mode(0o700)).unwrap();
    shared
        .operator_requests
        .set_launch_path_for_test(bin.into_os_string());
    let mut socket = Socket::open(&f, &f.cookie).await;
    let resumed = socket.call("agent_resume", Some(json!({"workspace_id":f.workspace,"pane_id":f.pane,"run_id":f.run,"kind":kind,"session_id":FIRST}))).await;
    let pane: Uuid = resumed["result"]["pane_id"]
        .as_str()
        .unwrap()
        .parse()
        .unwrap();
    let run: Uuid = resumed["result"]["run_id"]
        .as_str()
        .unwrap()
        .parse()
        .unwrap();
    let mut workspace: Uuid = resumed["result"]["workspace_id"]
        .as_str()
        .unwrap()
        .parse()
        .unwrap();
    let mut target = json!({"workspace_id":workspace,"pane_id":pane,"run_id":run});
    timeout(Duration::from_secs(7), async {
        while !f.root.join("agy-root-ready").exists() {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .unwrap();
    let request = sodashitsu_agent_observation::Request::new(workspace, pane, run).unwrap();
    timeout(Duration::from_secs(10), async {
        loop {
            let _ = f.post("observe").json(&target).send().await;
            let reported = f.post("reported").json(&target).send().await.unwrap();
            if reported.status() == reqwest::StatusCode::OK {
                let value: Value = reported.json().await.unwrap();
                if value["agent"]["session_id"] == FIRST && value["agent"]["source"] == "resume" {
                    break;
                }
            }
            tokio::time::sleep(Duration::from_millis(300)).await;
        }
    })
    .await
    .expect("direct resume must become a reported source");
    let caller = shared.agents.caller(f.secret()).unwrap();
    let scope = shared
        .panes
        .binding_scope(shared.agents.bind(caller, request).unwrap())
        .await
        .unwrap();
    assert!(
        matches!(scope.check_report().unwrap(), State::Reported { engine: reported, session, source: Source::Resume } if *reported==engine && session.as_str()==FIRST)
    );
    assert!(
        !scope.matches_reported_foreground(),
        "report-only root evidence must not grant generic input authority"
    );
    drop(scope);
    let initial_preview = socket
        .call("agent_fork_preview", Some(target.clone()))
        .await;
    assert_eq!(
        initial_preview["result"]["status"], "unavailable",
        "{initial_preview}"
    );
    assert_eq!(
        initial_preview["result"]["reason"], "wrong_engine",
        "{initial_preview}"
    );
    let (address, mut claim) = child_scope(&f.server, &f.secret(), pane).await;
    assert_eq!(claim.target.run_id, run);
    for (name, id) in [("agy-same", FIRST), ("agy-next", NEXT)] {
        claim.operation = Invocation::AgentReport(match engine {
            ReportedEngine::Agy => Event::AgyStart {
                session: AgySessionId::parse(id).unwrap(),
            },
            ReportedEngine::Grok => Event::GrokStart {
                session: GrokSessionId::parse(id).unwrap(),
            },
            ReportedEngine::Cursor => Event::CursorStart {
                session: CursorSessionId::parse(id).unwrap(),
            },
            _ => unreachable!(),
        });
        fs::write(f.root.join(format!("{name}-claim")), claim.encode()).unwrap();
        fs::write(f.root.join(format!("{name}-trigger")), b"").unwrap();
        timeout(Duration::from_secs(7), async {
            while !f.root.join(format!("{name}-reply")).exists() {
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
        })
        .await
        .unwrap();
        assert_eq!(
            Reply::parse(&fs::read(f.root.join(format!("{name}-reply"))).unwrap()).unwrap(),
            Reply::ReportAccepted(claim.target)
        );
        tokio::time::sleep(Duration::from_millis(300)).await;
        let _ = f.post("observe").json(&target).send().await;
        let after: Value = f
            .post("reported")
            .json(&target)
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        assert_eq!(after["agent"]["session_id"], id, "{after}");
        assert_eq!(after["agent"]["source"], "startup", "{after}");
    }
    if engine == ReportedEngine::Cursor {
        use crate::runtime::{lifecycle::RunSendGate, panes::UsageReportAuthority};
        use sodashitsu_protocol::cursor_usage_report::{Counters, GenerationId, Report};
        let report = |output| {
            Invocation::CursorUsageReport(Report {
                session: CursorSessionId::parse(NEXT).unwrap(),
                generation: GenerationId::parse("same-generation").unwrap(),
                counters: Some(Counters {
                    input: 100,
                    output,
                    cache_read: 10,
                    cache_write: 5,
                }),
                model: None,
                effort: None,
            })
        };
        claim.operation = report(20);
        fs::write(f.root.join("cursor-first-claim"), claim.encode()).unwrap();
        fs::write(f.root.join("cursor-first-trigger"), b"").unwrap();
        timeout(Duration::from_secs(7), async {
            while !f.root.join("cursor-first-reply").exists() {
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
        })
        .await
        .unwrap();
        assert_eq!(
            Reply::parse(&fs::read(f.root.join("cursor-first-reply")).unwrap()).unwrap(),
            Reply::ReportAccepted(claim.target)
        );
        let lease = shared.clients.register(&shared.auth, f.secret()).unwrap();
        let grant = lease.grant(&shared.auth).unwrap();
        let numeric_scope = |workspace| {
            let shared = &shared;
            let f = &f;
            async move {
                let req = sodashitsu_agent_observation::Request::new(workspace, pane, run).unwrap();
                let caller = shared.agents.caller(f.secret()).unwrap();
                shared
                    .panes
                    .usage_scope(shared.agents.bind(caller, req).unwrap(), None)
                    .await
                    .unwrap()
            }
        };
        let held = numeric_scope(workspace).await;
        assert!(held.has_cursor_numbers());
        assert_eq!(held.cursor_usage().unwrap().tokens.unwrap().total, 120);
        let moved_authority = UsageReportAuthority::new(
            shared.panes.source(),
            grant.clone(),
            vec![],
            vec![held],
            std::sync::Arc::new(RunSendGate::default()),
        )
        .unwrap();
        assert!(moved_authority.publish(|| Ok(())).is_ok());
        let created = shared
            .panes
            .call(
                f.secret(),
                Operation::Create {
                    cwd: f.root.to_str().unwrap().into(),
                    shell: "/bin/cat".into(),
                },
            )
            .await
            .unwrap();
        let next_workspace: Uuid = serde_json::from_value(created["workspace_id"].clone()).unwrap();
        shared
            .panes
            .call(
                f.secret(),
                Operation::Edit(sodashitsu_domain::Edit::MoveTerminalPane {
                    source: pane,
                    workspace_id: next_workspace,
                    tab_id: None,
                    reserved_id: Uuid::new_v4(),
                }),
            )
            .await
            .unwrap();
        timeout(Duration::from_secs(3), moved_authority.ended())
            .await
            .unwrap();
        assert!(moved_authority.publish(|| Ok(())).is_err());
        workspace = next_workspace;
        target = json!({"workspace_id":workspace,"pane_id":pane,"run_id":run});
        let held = numeric_scope(workspace).await;
        assert!(held.has_cursor_numbers());
        let authority = UsageReportAuthority::new(
            shared.panes.source(),
            grant,
            vec![],
            vec![held],
            std::sync::Arc::new(RunSendGate::default()),
        )
        .unwrap();
        assert!(authority.publish(|| Ok(())).is_ok());
        claim.operation = report(21);
        fs::write(f.root.join("cursor-conflict-claim"), claim.encode()).unwrap();
        fs::write(f.root.join("cursor-conflict-trigger"), b"").unwrap();
        timeout(Duration::from_secs(7), async {
            while !f.root.join("cursor-conflict-reply").exists() {
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
        })
        .await
        .unwrap();
        assert_eq!(
            Reply::parse(&fs::read(f.root.join("cursor-conflict-reply")).unwrap()).unwrap(),
            Reply::ReportAccepted(claim.target)
        );
        timeout(Duration::from_secs(3), authority.ended())
            .await
            .unwrap();
        assert!(authority.publish(|| Ok(())).is_err());
        let after = numeric_scope(workspace).await;
        assert!(!after.has_cursor_numbers());
        drop(lease);
    }
    fs::write(f.root.join("agy-exec"), b"").unwrap();
    timeout(Duration::from_secs(10), async {
        loop {
            let _ = f.post("observe").json(&target).send().await;
            let response = f.post("reported").json(&target).send().await.unwrap();
            if response.status() == reqwest::StatusCode::OK {
                let value: Value = response.json().await.unwrap();
                if value["status"] == "unreported" {
                    break;
                }
            }
            tokio::time::sleep(Duration::from_millis(300)).await;
        }
    })
    .await
    .expect("confirmed exec must retire the hook report");
    let preview = socket
        .call("agent_fork_preview", Some(target.clone()))
        .await;
    assert_ne!(preview["result"]["status"], "available", "{preview}");
    let stopped = f
        .client
        .post(format!("{}/api/v1/panes/{pane}/stop", f.server.url()))
        .header("cookie", &f.cookie)
        .header("soda-connection-id", &socket.id)
        .header("soda-run-id", run.to_string())
        .send()
        .await
        .unwrap();
    assert_eq!(stopped.status(), reqwest::StatusCode::OK);
    assert_eq!(
        f.client
            .post(format!("{}/api/v1/panes/{pane}/start", f.server.url()))
            .header("cookie", &f.cookie)
            .send()
            .await
            .unwrap()
            .status(),
        reqwest::StatusCode::OK
    );
    let restarted: Value = f
        .client
        .get(format!("{}/api/v1/panes/{pane}/status", f.server.url()))
        .header("cookie", &f.cookie)
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_ne!(restarted["run_id"], run.to_string());
    assert_eq!(
        f.post("reported")
            .json(&target)
            .send()
            .await
            .unwrap()
            .status(),
        reqwest::StatusCode::CONFLICT
    );
    socket.close().await;
    drop(address);
    drop(shared);
    f.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn grok_child_displayed_birth_and_formal_history_are_distinct() {
    use sodashitsu_protocol::agent_report::GrokSessionId;
    use std::io::Write;
    use std::os::unix::fs::PermissionsExt;
    const PARENT: &str = "11111111-1111-4111-8111-111111111111";
    const CHILD: &str = "22222222-2222-4222-8222-222222222222";
    const BORN: u64 = 1_700_000_000_000;
    let f = AgentHttpFixture::with_shell().await;
    let group = f.root.join(".grok/sessions/group");
    let parent = group.join(PARENT);
    let child = group.join(CHILD);
    fs::create_dir_all(&parent).unwrap();
    fs::create_dir_all(&child).unwrap();
    let event = |kind: &str, index: u64, attempt: &str, extra: Value| {
        let mut update = json!({"sessionUpdate":kind,"subagent_id":CHILD,"child_session_id":CHILD,"attempt_id":attempt});
        update
            .as_object_mut()
            .unwrap()
            .extend(extra.as_object().unwrap().clone());
        json!({"method":"_x.ai/session/update","params":{"sessionId":PARENT,"update":update,"_meta":{"eventId":format!("fixture-{index}"),"agentTimestampMs":BORN+index}}}).to_string()+"\n"
    };
    let updates = parent.join("updates.jsonl");
    let append = |value: String| {
        let mut file = fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&updates)
            .unwrap();
        file.write_all(value.as_bytes()).unwrap();
    };
    append(event(
        "subagent_spawned",
        1,
        "A",
        json!({"parent_session_id":PARENT,"model":"grok-child"}),
    ));
    fs::write(
        child.join("chat_history.jsonl"),
        format!("{}\n", json!({"type":"assistant","content":"public child"})),
    )
    .unwrap();
    fs::write(child.join("usage.json"), json!({"sessionId":CHILD,"updatedAt":"2023-11-14T22:13:20.500Z","session":{"inputTokens":100,"outputTokens":20,"cachedReadTokens":30,"cacheCreationTokens":10,"reasoningTokens":5,"totalTokens":120,"modelCalls":1,"costUsdTicks":123456789}}).to_string()).unwrap();
    let shared = f.server.shared.clone();
    shared
        .agent_usage
        .fixture_sources(Sources::new(Some(f.root.clone()), None, None));
    let (_, mut claim) = child_scope(&f.server, &f.secret(), f.pane).await;
    claim.operation = Invocation::AgentReport(Event::GrokStart {
        session: GrokSessionId::parse(PARENT).unwrap(),
    });
    let actor = f.root.join("grok");
    fs::copy("/usr/bin/python3", &actor).unwrap();
    fs::set_permissions(&actor, fs::Permissions::from_mode(0o700)).unwrap();
    let script = f.root.join("grok-child-actor.py");
    fs::write(&script,r#"import os,pathlib,socket,sys,time
with socket.socket(socket.AF_UNIX,socket.SOCK_STREAM) as peer:
 peer.connect('\0'+os.environ['SODA_PANE_SOCKET']); peer.sendall(pathlib.Path(sys.argv[1]).read_bytes()); reply=peer.makefile('rb').readline()
pathlib.Path(sys.argv[2]).write_bytes(reply)
while not pathlib.Path(sys.argv[3]).exists(): time.sleep(.01)
"#).unwrap();
    let claim_path = f.root.join("grok-child-claim");
    let ready = f.root.join("grok-child-ready");
    let stop = f.root.join("grok-child-stop");
    fs::write(&claim_path, claim.encode()).unwrap();
    let command = format!(
        "{} {} {} {} {}\n",
        actor.display(),
        script.display(),
        claim_path.display(),
        ready.display(),
        stop.display()
    );
    let lease = shared.clients.register(&shared.auth, f.secret()).unwrap();
    shared
        .panes
        .call(
            f.secret(),
            Operation::Input(
                f.pane,
                f.run,
                lease.grant(&shared.auth).unwrap(),
                command.into_bytes(),
            ),
        )
        .await
        .unwrap();
    timeout(Duration::from_secs(7), async {
        while !ready.exists() {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .unwrap();
    assert_eq!(
        Reply::parse(&fs::read(&ready).unwrap()).unwrap(),
        Reply::ReportAccepted(claim.target)
    );
    let mut socket = Socket::open(&f, &f.cookie).await;
    let target = json!({"workspace_id":f.workspace,"pane_id":f.pane,"run_id":f.run});
    let first = socket.call("codex_subagents", Some(target.clone())).await;
    let revision = first["result"]["source"]["report_revision"].clone();
    let witness = first["result"]["agents"][0]["birth_witness"].clone();
    assert_eq!(
        first["result"]["agents"][0]["usage_available"], true,
        "{first}"
    );
    let mut open = target.clone();
    open["agent_id"] = json!(CHILD);
    open["report_revision"] = revision.clone();
    open["birth_witness"] = witness;
    append(event(
        "subagent_spawned",
        2,
        "B",
        json!({"parent_session_id":PARENT,"model":"grok-child"}),
    ));
    assert!(socket.call("child_usage_open", Some(open.clone())).await["error"].is_object());
    let listed = socket.call("codex_subagents", Some(target.clone())).await;
    open["birth_witness"] = listed["result"]["agents"][0]["birth_witness"].clone();
    let active = socket.call("child_usage_open", Some(open.clone())).await;
    let live_selection = active["result"]["selection_id"].clone();
    let usage = socket
        .call(
            "child_usage_read",
            Some(json!({"selection_id":live_selection})),
        )
        .await;
    assert_eq!(usage["result"]["usage"]["tokens"]["total"], 120, "{usage}");
    assert!(
        socket
            .call("child_transcript_open", Some(open.clone()))
            .await["error"]
            .is_object()
    );
    append(event(
        "subagent_finished",
        3,
        "B",
        json!({"status":"completed"}),
    ));
    assert!(
        socket
            .call(
                "child_usage_read",
                Some(json!({"selection_id":live_selection}))
            )
            .await["error"]
            .is_object()
    );
    let mut history = target.clone();
    history["report_revision"] = revision.clone();
    let history = socket.call("child_history", Some(history)).await;
    let entry = history["result"]["items"][0]["entry_id"].clone();
    assert_eq!(
        history["result"]["items"][0]["model"], "grok-child",
        "{history}"
    );
    let mut formal = target.clone();
    formal["report_revision"] = revision;
    formal["agent_id"] = json!(CHILD);
    formal["entry_id"] = entry;
    let usage_open = socket
        .call("child_history_usage_open", Some(formal.clone()))
        .await;
    let usage_id = usage_open["result"]["selection_id"].clone();
    let usage = socket
        .call("child_usage_read", Some(json!({"selection_id":usage_id})))
        .await;
    assert_eq!(usage["result"]["usage"]["tokens"]["total"], 120, "{usage}");
    assert_eq!(usage["result"]["usage"]["source"], "grok-usage", "{usage}");
    assert!((usage["result"]["usage"]["cost_usd"].as_f64().unwrap() - 0.0123456789).abs() < 1e-12);
    let text_open = socket
        .call("child_history_transcript_open", Some(formal.clone()))
        .await;
    let text_id = text_open["result"]["selection_id"].clone();
    let text = socket
        .call(
            "child_transcript_read",
            Some(json!({"selection_id":text_id})),
        )
        .await;
    assert!(text.to_string().contains("public child"), "{text}");
    append(event(
        "subagent_spawned",
        4,
        "C",
        json!({"parent_session_id":PARENT}),
    ));
    assert!(
        socket
            .call("child_usage_read", Some(json!({"selection_id":usage_id})))
            .await["error"]
            .is_object()
    );
    assert!(
        socket
            .call(
                "child_transcript_read",
                Some(json!({"selection_id":text_id}))
            )
            .await["error"]
            .is_object()
    );
    socket.close().await;
    fs::write(stop, b"").unwrap();
    drop(lease);
    drop(shared);
    f.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn cursor_child_formal_history_and_saved_context() {
    use sha2::{Digest, Sha256};
    use sodashitsu_protocol::{
        agent_report::CursorSessionId,
        cursor_child_report::{ChildType, LogicalId, Report as ChildReport, TerminalStatus},
        cursor_usage_report::{Effort, GenerationId, ModelLabel},
    };
    use std::io::Write;
    use std::os::unix::fs::PermissionsExt;
    const PARENT: &str = "11111111-1111-4111-8111-111111111111";
    const CHILD: &str = "22222222-2222-4222-8222-222222222222";
    let f = AgentHttpFixture::with_shell().await;
    let group_hex = "0123456789abcdef0123456789abcdef";
    let parent_db_dir = f.root.join(".cursor/chats").join(group_hex).join(PARENT);
    let child_db_dir = f.root.join(".cursor/chats").join(group_hex).join(CHILD);
    let parent_tx_dir = f
        .root
        .join(".cursor/projects/p1/agent-transcripts")
        .join(PARENT);
    let subagents_dir = parent_tx_dir.join("subagents");
    fs::create_dir_all(&parent_db_dir).unwrap();
    fs::create_dir_all(&child_db_dir).unwrap();
    fs::create_dir_all(&subagents_dir).unwrap();

    // Parent store.db (exists) and parent transcript.
    let _pconn = rusqlite::Connection::open(parent_db_dir.join("store.db")).unwrap();
    fs::write(
        parent_tx_dir.join(format!("{PARENT}.jsonl")),
        format!(
            "{}\n",
            json!({"role":"user","message":{"content":[{"type":"text","text":"CURSOR_PARENT"}]}})
        ),
    )
    .unwrap();

    // Child transcript with public assistant message and formal turn_ended marker.
    let child_tx_path = subagents_dir.join(format!("{CHILD}.jsonl"));
    fs::write(
        &child_tx_path,
        format!(
            "{}\n{}\n",
            json!({"role":"assistant","message":{"content":[{"type":"text","text":"CURSOR_CHILD_PUBLIC"}]}}),
            json!({"type":"turn_ended","status":"success"})
        ),
    )
    .unwrap();

    // Child store.db with exact meta + blobs tables and protobuf context (250 / 1000).
    let proto_blob = [0x2au8, 6, 0x08, 0xfa, 0x01, 0x10, 0xe8, 0x07];
    let root_id: String = Sha256::digest(proto_blob)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    let meta_json = json!({
        "agentId": CHILD,
        "createdAt": 1_700_000_000_000u64,
        "latestRootBlobId": root_id,
        "subagentInfo": {
            "parentAgentId": PARENT,
            "rootParentAgentId": PARENT,
            "toolCallId": "tool_1",
            "typeName": "explore"
        }
    })
    .to_string();
    let meta_hex: String = meta_json
        .as_bytes()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    // Keep cconn open so WAL stays uncheckpointed during copy + recovery.
    let cconn = rusqlite::Connection::open(child_db_dir.join("store.db")).unwrap();
    cconn
        .execute_batch(
            "PRAGMA journal_mode=WAL;
             PRAGMA wal_autocheckpoint=0;
             CREATE TABLE meta (key TEXT PRIMARY KEY, value TEXT);
             CREATE TABLE blobs (id TEXT PRIMARY KEY, data BLOB);",
        )
        .unwrap();
    cconn
        .execute(
            "INSERT INTO meta (key, value) VALUES ('0', ?1)",
            [&meta_hex],
        )
        .unwrap();
    cconn
        .execute(
            "INSERT INTO blobs (id, data) VALUES (?1, ?2)",
            rusqlite::params![&root_id, &proto_blob[..]],
        )
        .unwrap();

    let shared = f.server.shared.clone();
    shared
        .agent_usage
        .fixture_sources(Sources::new(Some(f.root.clone()), None, None));

    // Start Cursor parent report + child observation + formal stop via real foreground actor.
    let (_, mut claim) = child_scope(&f.server, &f.secret(), f.pane).await;
    let expected_target = claim.target;
    let p1 = f.root.join("c1");
    let p2 = f.root.join("c2");
    let p3 = f.root.join("c3");
    claim.operation = Invocation::AgentReport(Event::CursorStart {
        session: CursorSessionId::parse(PARENT).unwrap(),
    });
    fs::write(&p1, claim.encode()).unwrap();
    claim.operation = Invocation::CursorChildReport(ChildReport::Observation {
        child: CursorSessionId::parse(CHILD).unwrap(),
        parent: Some(CursorSessionId::parse(PARENT).unwrap()),
        generation: GenerationId::parse("g1").unwrap(),
        model: Some(ModelLabel::parse("claude-4-sonnet").unwrap()),
        effort: Some(Effort::parse("high").unwrap()),
    });
    fs::write(&p2, claim.encode()).unwrap();
    claim.operation = Invocation::CursorChildReport(ChildReport::Stop {
        parent: CursorSessionId::parse(PARENT).unwrap(),
        child: CursorSessionId::parse(CHILD).unwrap(),
        logical_id: LogicalId::parse("sub-1").unwrap(),
        child_type: ChildType::parse("explore").unwrap(),
        status: TerminalStatus::Completed,
        generation: Some(GenerationId::parse("g2").unwrap()),
        settings_observed: false,
        model: None,
        effort: None,
    });
    fs::write(&p3, claim.encode()).unwrap();

    let actor = f.root.join("cursor-agent");
    fs::copy("/usr/bin/python3", &actor).unwrap();
    fs::set_permissions(&actor, fs::Permissions::from_mode(0o700)).unwrap();
    let script = f.root.join("cursor-child-actor.py");
    fs::write(
        &script,
        r#"import os,pathlib,socket,sys,time
def send(path):
 with socket.socket(socket.AF_UNIX,socket.SOCK_STREAM) as peer:
  peer.connect('\0'+os.environ['SODA_PANE_SOCKET']); peer.sendall(pathlib.Path(path).read_bytes()); return peer.makefile('rb').readline()
r1=send(sys.argv[1]); r2=send(sys.argv[2]); r3=send(sys.argv[3])
pathlib.Path(sys.argv[4]).write_bytes(r1+r2+r3)
while not pathlib.Path(sys.argv[5]).exists(): time.sleep(.01)
"#,
    )
    .unwrap();
    let ready = f.root.join("cursor-child-ready");
    let stop = f.root.join("cursor-child-stop");
    let command = format!(
        "{} {} {} {} {} {} {}\n",
        actor.display(),
        script.display(),
        p1.display(),
        p2.display(),
        p3.display(),
        ready.display(),
        stop.display()
    );
    let lease = shared.clients.register(&shared.auth, f.secret()).unwrap();
    shared
        .panes
        .call(
            f.secret(),
            Operation::Input(
                f.pane,
                f.run,
                lease.grant(&shared.auth).unwrap(),
                command.into_bytes(),
            ),
        )
        .await
        .unwrap();
    timeout(Duration::from_secs(7), async {
        while !ready.exists() {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .unwrap();
    let replies = fs::read(&ready).unwrap();
    for line in replies.split(|b| *b == b'\n').filter(|l| !l.is_empty()) {
        let mut with_nl = line.to_vec();
        with_nl.push(b'\n');
        assert_eq!(
            Reply::parse(&with_nl).unwrap(),
            Reply::ReportAccepted(expected_target)
        );
    }

    let mut socket = Socket::open(&f, &f.cookie).await;
    let target = json!({"workspace_id":f.workspace,"pane_id":f.pane,"run_id":f.run});
    let listed = socket.call("codex_subagents", Some(target.clone())).await;
    assert_eq!(listed["result"]["status"], "unavailable", "{listed}");
    assert_eq!(listed["result"]["history_available"], true, "{listed}");
    assert!(listed["result"]["count"].is_null(), "{listed}");
    let revision = listed["result"]["source"]["report_revision"].clone();

    let mut history_req = target.clone();
    history_req["report_revision"] = revision.clone();
    let history = socket.call("child_history", Some(history_req)).await;
    assert_eq!(history["result"]["status"], "ok", "{history}");
    assert_eq!(history["result"]["incomplete"], true, "{history}");
    let item = &history["result"]["items"][0];
    assert_eq!(item["agent_id"], CHILD, "{history}");
    assert_eq!(item["model"], "claude-4-sonnet", "{history}");
    assert_eq!(item["reasoning_effort"], "high", "{history}");
    assert_eq!(item["transcript_available"], true, "{history}");
    assert_eq!(item["usage_available"], true, "{history}");
    let entry_id = item["entry_id"].clone();

    // Active opens must be rejected for Cursor.
    let mut live_open = target.clone();
    live_open["report_revision"] = revision.clone();
    live_open["agent_id"] = json!(CHILD);
    assert!(
        socket
            .call("child_transcript_open", Some(live_open.clone()))
            .await["error"]
            .is_object()
    );
    assert!(socket.call("child_usage_open", Some(live_open)).await["error"].is_object());

    // Formal history transcript & cursor-db context usage.
    let mut formal = target.clone();
    formal["report_revision"] = revision;
    formal["agent_id"] = json!(CHILD);
    formal["entry_id"] = entry_id;
    let tx_open = socket
        .call("child_history_transcript_open", Some(formal.clone()))
        .await;
    let tx_id = tx_open["result"]["selection_id"].clone();
    let tx = socket
        .call("child_transcript_read", Some(json!({"selection_id":tx_id})))
        .await;
    assert!(tx.to_string().contains("CURSOR_CHILD_PUBLIC"), "{tx}");

    let usage_open = socket.call("child_history_usage_open", Some(formal)).await;
    let usage_id = usage_open["result"]["selection_id"].clone();
    let usage = socket
        .call("child_usage_read", Some(json!({"selection_id":usage_id})))
        .await;
    assert_eq!(usage["result"]["usage"]["source"], "cursor-db", "{usage}");
    assert_eq!(usage["result"]["usage"]["context_tokens"], 250, "{usage}");
    assert_eq!(
        usage["result"]["usage"]["context_window_tokens"], 1000,
        "{usage}"
    );
    assert_eq!(usage["result"]["usage"]["partial"], true, "{usage}");

    // Appending a later message revokes the old terminal binding.
    let mut file = fs::OpenOptions::new()
        .append(true)
        .open(&child_tx_path)
        .unwrap();
    writeln!(
        file,
        "{}",
        json!({"role":"user","message":{"content":[{"type":"text","text":"new"}]}})
    )
    .unwrap();
    assert!(
        socket
            .call("child_transcript_read", Some(json!({"selection_id":tx_id})))
            .await["error"]
            .is_object()
    );
    assert!(
        socket
            .call("child_usage_read", Some(json!({"selection_id":usage_id})))
            .await["error"]
            .is_object()
    );

    socket.close().await;
    drop(cconn);
    fs::write(stop, b"").unwrap();
    drop(lease);
    drop(shared);
    f.finish().await;
}
