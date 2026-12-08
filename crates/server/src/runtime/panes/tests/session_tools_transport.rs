use super::{pane_question_ws::Socket, *};
use sodashitsu_protocol::pane_invocation::Capability;
use std::time::Duration;
use tokio::io::AsyncReadExt;

fn location(f: &AgentHttpFixture) -> Value {
    json!({"workspace_id":f.workspace,"pane_id":f.pane,"run_id":f.run})
}
fn watch(f: &AgentHttpFixture, id: Uuid) -> Value {
    let mut p = location(f);
    p["subscription_id"] = json!(id);
    p
}
async fn reported(f: &AgentHttpFixture, operation: Invocation) {
    let (address, mut request) = child_scope(&f.server, &f.secret(), f.pane).await;
    request.operation = operation;
    assert_eq!(
        invoke(&address, &request).await,
        Reply::ReportAccepted(request.target)
    );
}
async fn line(address: &tokio::net::unix::SocketAddr, request: &Request) -> Vec<u8> {
    let mut socket = send_invocation(address, &request.encode()).await;
    let mut bytes = Vec::new();
    tokio::time::timeout(Duration::from_secs(5), socket.read_to_end(&mut bytes))
        .await
        .unwrap()
        .unwrap();
    bytes
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn tools_watch_has_one_slot_and_preserves_summary_watch_and_all_report_kinds() {
    let f = AgentHttpFixture::new().await;
    let mut socket = Socket::open(&f, &f.cookie).await;
    let tool = Uuid::new_v4();
    let summary = Uuid::new_v4();
    let request = |id| watch(&f, id);
    assert_eq!(
        socket
            .call("agent_session_tools_watch", Some(request(tool)))
            .await["result"]["source"],
        Value::Null
    );
    let initial = [
        (start(Engine::Claude, A_SESSION), "claude", A_SESSION),
        (start(Engine::Codex, B_SESSION), "codex", B_SESSION),
        (
            Invocation::AgentReport(Event::CopilotStart {
                session: CopilotSessionId::parse(COPILOT_A).unwrap(),
            }),
            "copilot",
            COPILOT_A,
        ),
    ];
    for (operation, kind, session) in initial {
        reported(&f, operation).await;
        assert_eq!(
            socket.value().await,
            json!({"event":"agent_conversation_source_changed","subscription_id":tool})
        );
        let current = socket
            .call("agent_session_tools_watch", Some(request(tool)))
            .await;
        assert_eq!(current["result"]["source"]["kind"], kind);
        assert_eq!(current["result"]["source"]["session_id"], session);
        assert!(
            Uuid::parse_str(
                current["result"]["source"]["report_revision"]
                    .as_str()
                    .unwrap()
            )
            .is_ok()
        );
    }
    assert_eq!(
        socket
            .call("agent_session_tools_watch", Some(request(Uuid::new_v4())))
            .await["error"]["code"],
        "capacity"
    );
    assert_eq!(
        socket
            .call("agent_conversation_source_watch", Some(request(tool)))
            .await["error"]["code"],
        "invalid_request"
    );
    let summary_reply = socket
        .call("agent_conversation_source_watch", Some(request(summary)))
        .await;
    assert_eq!(
        summary_reply["result"]["source"],
        json!({"kind":"copilot", "session_id":COPILOT_A})
    );
    assert_eq!(
        socket
            .call("agent_session_tools_watch", Some(request(summary)))
            .await["error"]["code"],
        "invalid_request"
    );
    assert_eq!(
        socket
            .call(
                "agent_conversation_source_unwatch",
                Some(json!({"subscription_id":tool}))
            )
            .await["result"]["removed"],
        true
    );
    assert_eq!(
        socket
            .call("agent_session_tools_watch", Some(request(tool)))
            .await["result"]["subscription_id"],
        json!(tool)
    );
    socket.close().await;
    f.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn tools_read_checks_report_and_login_at_publication() {
    let f = AgentHttpFixture::new().await;
    reported(&f, start(Engine::Claude, A_SESSION)).await;
    let mut socket = Socket::open(&f, &f.cookie).await;
    let gate = f.server.shared.agent_usage.publication_fixture();
    let id = socket
        .send_call("agent_session_notes", Some(location(&f)))
        .await;
    tokio::time::timeout(Duration::from_secs(3), gate.ready.notified())
        .await
        .unwrap();
    reported(&f, start(Engine::Claude, B_SESSION)).await;
    gate.resume.notify_one();
    assert_eq!(socket.reply(id).await["error"]["code"], "agent_changed");
    let gate = f.server.shared.agent_usage.publication_fixture();
    let id = socket
        .send_call("agent_session_notes", Some(location(&f)))
        .await;
    tokio::time::timeout(Duration::from_secs(3), gate.ready.notified())
        .await
        .unwrap();
    let response = f
        .client
        .post(format!("{}/api/v1/logout", f.server.url()))
        .header("cookie", &f.cookie)
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    gate.resume.notify_one();
    socket.closed_without_reply(id).await;
    f.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn self_pane_socket_reads_both_tools_and_rejects_other_capability_and_run() {
    let f = AgentHttpFixture::new().await;
    reported(&f, start(Engine::Claude, A_SESSION)).await;
    let (address, mut request) = child_scope(&f.server, &f.secret(), f.pane).await;
    for operation in [Invocation::AgentSessionNotes, Invocation::AgentSessionTodos] {
        request.operation = operation;
        let bytes = line(&address, &request).await;
        assert_eq!(bytes.last(), Some(&b'\n'));
        let body: Value = serde_json::from_slice(&bytes).unwrap();
        assert_eq!(body["result"]["pane_id"], json!(f.pane));
        assert_eq!(body["result"]["run_id"], json!(f.run));
        assert_eq!(body["result"]["data"]["source"]["session_id"], A_SESSION);
    }
    request.operation = Invocation::AgentSessionNotes;
    let original = std::mem::replace(&mut request.capability, Capability::new([0; 32]));
    assert_eq!(
        Reply::parse(&line(&address, &request).await),
        Some(Reply::Rejected(Failure::Unauthorized))
    );
    request.capability = original;
    let created = f
        .server
        .shared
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
    let other_pane = serde_json::from_value(created["pane_id"].clone()).unwrap();
    let (_, other) = child_scope(&f.server, &f.secret(), other_pane).await;
    let original = std::mem::replace(&mut request.capability, other.capability);
    assert_eq!(
        Reply::parse(&line(&address, &request).await),
        Some(Reply::Rejected(Failure::Unauthorized))
    );
    request.capability = original;
    request.target.run_id = Uuid::new_v4();
    assert_eq!(
        Reply::parse(&line(&address, &request).await),
        Some(Reply::Rejected(Failure::StalePane))
    );
    request.target.run_id = f.run;
    let lease = f
        .server
        .shared
        .clients
        .register(&f.server.shared.auth, f.secret())
        .unwrap();
    let grant = lease.grant(&f.server.shared.auth).unwrap();
    f.server
        .shared
        .panes
        .call(f.secret(), Operation::Stop(f.pane, f.run, grant))
        .await
        .unwrap();
    assert_eq!(
        Reply::parse(&line(&address, &request).await),
        Some(Reply::Rejected(Failure::StalePane))
    );
    drop(lease);
    f.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn self_pane_partial_large_reply_is_incomplete_after_report_retirement() {
    let f = AgentHttpFixture::new().await;
    reported(&f, start(Engine::Claude, A_SESSION)).await;
    let mut screen = Socket::open(&f, &f.cookie).await;
    let source =
        screen.call("agent_session_notes", Some(location(&f))).await["result"]["source"].clone();
    for n in 0..5 {
        let mut p = location(&f);
        p["source"] = source.clone();
        p["fields"] =
            json!({"title":format!("note {n}"),"body":"x".repeat(128 * 1024),"tags":[],"group":""});
        let result = screen.call("agent_session_note_save", Some(p)).await;
        assert!(result.get("error").is_none(), "{result}");
    }
    let (address, mut request) = child_scope(&f.server, &f.secret(), f.pane).await;
    request.operation = Invocation::AgentSessionNotes;
    let mut peer = send_invocation(&address, &request.encode()).await;
    let mut first = [0; 1];
    tokio::time::timeout(Duration::from_secs(3), peer.read_exact(&mut first))
        .await
        .unwrap()
        .unwrap();
    reported(&f, start(Engine::Claude, B_SESSION)).await;
    let mut remainder = Vec::new();
    tokio::time::timeout(Duration::from_secs(5), peer.read_to_end(&mut remainder))
        .await
        .unwrap()
        .unwrap();
    let mut bytes = first.to_vec();
    bytes.extend(remainder);
    assert!(bytes.len() < 5 * 128 * 1024);
    assert_ne!(bytes.last(), Some(&b'\n'));
    assert!(serde_json::from_slice::<Value>(&bytes).is_err());
    screen.close().await;
    f.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn full_watch_registry_still_replaces_the_existing_tools_watch() {
    let f = AgentHttpFixture::new().await;
    let mut socket = Socket::open(&f, &f.cookie).await;
    let tool = Uuid::new_v4();
    assert_eq!(
        socket
            .call("agent_session_tools_watch", Some(watch(&f, tool)))
            .await["result"]["subscription_id"],
        json!(tool)
    );
    for _ in 0..sodashitsu_domain::MAX_PANES {
        // Filling the registry must respect the ordinary management request
        // rate; this delay is admission pacing, not observation readiness.
        tokio::time::sleep(Duration::from_millis(
            1000 / u64::from(sodashitsu_protocol::MANAGEMENT_REQUESTS_PER_SECOND) + 1,
        ))
        .await;
        let id = Uuid::new_v4();
        assert_eq!(
            socket
                .call("agent_conversation_source_watch", Some(watch(&f, id)))
                .await["result"]["subscription_id"],
            json!(id)
        );
    }
    for _ in 0..3 {
        assert_eq!(
            socket
                .call("agent_session_tools_watch", Some(watch(&f, tool)))
                .await["result"]["subscription_id"],
            json!(tool)
        );
    }
    socket.close().await;
    f.finish().await;
}
