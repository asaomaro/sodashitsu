use super::*;
use sodashitsu_protocol::subagent_report::{Event as ChildEvent, Id, Kind};

pub(super) async fn inspect(
    f: &AgentHttpFixture,
    target: sodashitsu_agent_observation::Request,
) -> (Value, usize) {
    let response = f.post("subagents").json(&target).send().await.unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(response.headers()["cache-control"], "no-store");
    let bytes = response.bytes().await.unwrap();
    (serde_json::from_slice(&bytes).unwrap(), bytes.len())
}

fn event(session: &str, event: ChildEvent) -> Invocation {
    Invocation::AgentReport(Event::Subagent {
        session: SessionId::parse(session).unwrap(),
        event,
    })
}

pub(super) fn start_child(session: &str, id: &str, kind: &str) -> Invocation {
    event(
        session,
        ChildEvent::Start {
            id: Id::parse(id).unwrap(),
            kind: Kind::parse(kind).unwrap(),
        },
    )
}

fn stop_child(session: &str, id: &str) -> Invocation {
    event(
        session,
        ChildEvent::Stop {
            id: Id::parse(id).unwrap(),
        },
    )
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn actual_child_reports_are_bound_to_the_parent_pane_and_run() {
    let f = AgentHttpFixture::new().await;
    let secret = f.secret();
    let shared = &f.server.shared;
    let (address, mut a) = child_scope(&f.server, &secret, f.pane).await;
    let scope_a = a.target;
    let b = shared
        .panes
        .call(
            secret.clone(),
            Operation::Create {
                cwd: f.root.to_str().unwrap().into(),
                shell: "/bin/cat".into(),
            },
        )
        .await
        .unwrap();
    let workspace_b = serde_json::from_value(b["workspace_id"].clone()).unwrap();
    let pane_b = serde_json::from_value(b["pane_id"].clone()).unwrap();
    let (_, mut b) = child_scope(&f.server, &secret, pane_b).await;
    let target_b =
        sodashitsu_agent_observation::Request::new(workspace_b, pane_b, b.target.run_id).unwrap();
    let anonymous = f
        .client
        .post(format!("{}/api/v1/agents/subagents", f.server.url()))
        .json(&f.target())
        .send()
        .await
        .unwrap();
    assert_eq!(anonymous.status(), StatusCode::UNAUTHORIZED);
    a.operation = start_child(A_SESSION, "child_a", "Explore");
    assert_eq!(
        invoke(&address, &a).await,
        Reply::Rejected(Failure::StalePane)
    );
    a.operation = start(Engine::Claude, A_SESSION);
    assert_eq!(invoke(&address, &a).await, Reply::ReportAccepted(scope_a));
    b.operation = start(Engine::Claude, B_SESSION);
    assert_eq!(invoke(&address, &b).await, Reply::ReportAccepted(b.target));

    a.operation = start_child(B_SESSION, "child_b", "Plan");
    assert_eq!(
        invoke(&address, &a).await,
        Reply::Rejected(Failure::StalePane)
    );
    a.target = b.target;
    assert_eq!(
        invoke(&address, &a).await,
        Reply::Rejected(Failure::Unauthorized)
    );
    assert_eq!(inspect(&f, target_b).await.0["status"], "unreported");
    a.target = scope_a;
    a.operation = stop_child(A_SESSION, "unknown");
    assert_eq!(invoke(&address, &a).await, Reply::ReportAccepted(scope_a));
    let unreported = inspect(&f, f.target()).await.0;
    let revision = unreported["report_revision"]
        .as_str()
        .unwrap()
        .parse::<Uuid>()
        .unwrap();
    assert_eq!(
        unreported,
        json!({
            "version":1, "workspace_id":f.workspace, "pane_id":f.pane, "run_id":f.run,
            "status":"unreported", "count":null, "agents":[], "list_truncated":false,
            "count_incomplete":false, "report_revision":revision,
        })
    );
    a.operation = start_child(A_SESSION, "child_a", "Explore");
    let before = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_millis() as u64;
    assert_eq!(invoke(&address, &a).await, Reply::ReportAccepted(scope_a));
    let observed_child = inspect(&f, f.target()).await.0;
    let after = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_millis() as u64;
    let started = observed_child["agents"][0]["started_at_ms"]
        .as_u64()
        .unwrap();
    assert!((before..=after).contains(&started));
    assert_eq!(
        observed_child,
        json!({
            "version":1, "workspace_id":f.workspace, "pane_id":f.pane, "run_id":f.run,
            "status":"reported", "count":1, "agents":[{"agent_id":"child_a", "agent_type":"Explore", "started_at_ms":started}],
            "list_truncated":false, "count_incomplete":false, "report_revision":revision,
        })
    );
    a.operation = start_child(A_SESSION, "child_a", "Plan");
    assert_eq!(invoke(&address, &a).await, Reply::ReportAccepted(scope_a));
    let duplicate = inspect(&f, f.target()).await.0;
    assert_eq!(duplicate["agents"][0]["agent_type"], "Plan");
    assert_eq!(duplicate["agents"][0]["started_at_ms"], started);
    assert_eq!(
        super::inspect(&f, f.target()).await,
        json!({
            "version":1, "workspace_id":f.workspace, "pane_id":f.pane, "run_id":f.run,
            "status":"reported", "agent":{"engine":"claude", "session_id":A_SESSION, "source":"startup"},
        })
    );
    let observed = f.observe().await.encode().unwrap();
    for secret in ["child_a", "Explore", A_SESSION] {
        assert!(!String::from_utf8_lossy(&observed).contains(secret));
    }
    a.operation = stop_child(A_SESSION, "child_a");
    assert_eq!(invoke(&address, &a).await, Reply::ReportAccepted(scope_a));
    assert_eq!(inspect(&f, f.target()).await.0["count"], 0);
    let lease = shared
        .clients
        .register(&shared.auth, secret.clone())
        .unwrap();
    let grant = lease.grant(&shared.auth).unwrap();
    shared
        .panes
        .call(secret.clone(), Operation::Stop(f.pane, f.run, grant))
        .await
        .unwrap();
    assert_eq!(
        invoke(&address, &a).await,
        Reply::Rejected(Failure::StalePane)
    );
    assert_eq!(
        f.post("subagents")
            .json(&f.target())
            .send()
            .await
            .unwrap()
            .status(),
        StatusCode::CONFLICT
    );
    shared
        .panes
        .call(secret.clone(), Operation::Start(f.pane))
        .await
        .unwrap();
    let (_, fresh) = child_scope(&f.server, &secret, f.pane).await;
    let target =
        sodashitsu_agent_observation::Request::new(f.workspace, f.pane, fresh.target.run_id)
            .unwrap();
    let reset = inspect(&f, target).await.0;
    assert_eq!(reset["status"], "unreported");
    assert!(reset["report_revision"].is_null());
    shared
        .panes
        .call(secret, Operation::Remove(workspace_b))
        .await
        .unwrap();
    assert_eq!(
        f.post("subagents")
            .json(&target_b)
            .send()
            .await
            .unwrap()
            .status(),
        StatusCode::NOT_FOUND
    );
    drop(lease);
    f.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn hub_discards_expired_child_read_with_reply_channel_still_open() {
    use crate::runtime::panes::{Job, ReportKind, ReportRead};

    let f = AgentHttpFixture::new().await;
    let shared = &f.server.shared;
    let secret = f.secret();
    let (address, mut request) = child_scope(&f.server, &secret, f.pane).await;
    for operation in [
        start(Engine::Claude, A_SESSION),
        start_child(A_SESSION, "active_child", "Explore"),
    ] {
        request.operation = operation;
        assert_eq!(
            invoke(&address, &request).await,
            Reply::ReportAccepted(request.target)
        );
    }
    let target = shared
        .agents
        .bind(shared.agents.caller(secret).unwrap(), f.target())
        .unwrap();
    let permit = shared
        .panes
        .report_reads
        .clone()
        .try_acquire_owned()
        .unwrap();
    let (reply, receive) = tokio::sync::oneshot::channel();
    assert!(!reply.is_closed());
    shared
        .panes
        .send
        .try_send(Job::ReportRead(ReportRead {
            target,
            kind: ReportKind::Subagents,
            deadline: tokio::time::Instant::now() - Duration::from_millis(1),
            reply,
            _permit: permit,
        }))
        .unwrap();
    assert!(
        tokio::time::timeout(Duration::from_secs(1), receive)
            .await
            .unwrap()
            .is_err()
    );
    assert_eq!(
        inspect(&f, f.target()).await.0["agents"][0]["agent_id"],
        "active_child"
    );
    assert_eq!(shared.panes.report_reads.available_permits(), 4);
    f.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn explicit_stop_releases_retained_agent_reports_without_a_pane_refresh() {
    use crate::runtime::panes::Job;
    use sodashitsu_protocol::agent_report::State;

    let f = AgentHttpFixture::new().await;
    let shared = &f.server.shared;
    let secret = f.secret();
    let (address, mut request) = child_scope(&f.server, &secret, f.pane).await;
    for operation in [
        start(Engine::Claude, A_SESSION),
        start_child(A_SESSION, "active_child", "Explore"),
    ] {
        request.operation = operation;
        assert_eq!(
            invoke(&address, &request).await,
            Reply::ReportAccepted(request.target)
        );
    }
    let retained = || async {
        let (reply, receive) = tokio::sync::oneshot::channel();
        shared
            .panes
            .send
            .try_send(Job::RetainedAgentReport(f.pane, reply))
            .unwrap();
        tokio::time::timeout(Duration::from_secs(1), receive)
            .await
            .unwrap()
            .unwrap()
    };
    assert!(matches!(
        retained().await,
        (State::Reported { .. }, Some(1))
    ));
    let lease = shared
        .clients
        .register(&shared.auth, secret.clone())
        .unwrap();
    let grant = lease.grant(&shared.auth).unwrap();
    shared
        .panes
        .call(secret, Operation::Stop(f.pane, f.run, grant))
        .await
        .unwrap();
    assert!(matches!(retained().await, (State::Unreported, None)));
    drop(lease);
    f.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn maximum_child_snapshot_fits_and_preserves_the_two_capacity_indicators() {
    let f = AgentHttpFixture::new().await;
    let (address, mut request) = child_scope(&f.server, &f.secret(), f.pane).await;
    request.operation = start(Engine::Claude, A_SESSION);
    assert_eq!(
        invoke(&address, &request).await,
        Reply::ReportAccepted(request.target)
    );
    let worst_kind = "\\\"".repeat(32);
    for n in 0..256 {
        request.operation = start_child(A_SESSION, &format!("{n:0128}"), &worst_kind);
        assert_eq!(
            invoke(&address, &request).await,
            Reply::ReportAccepted(request.target)
        );
    }
    let (full, size) = inspect(&f, f.target()).await;
    assert!((16 * 1024 + 1..=24 * 1024).contains(&size), "{size}");
    assert_eq!(full["count"], 256);
    assert_eq!(full["list_truncated"], true);
    assert_eq!(full["count_incomplete"], false);
    let ids = full["agents"].as_array().unwrap();
    assert_eq!(ids.len(), 64);
    for (n, value) in ids.iter().enumerate() {
        let started = value["started_at_ms"].as_u64().unwrap();
        assert!(started <= sodashitsu_protocol::subagent_report::MAX_TIMESTAMP_MS);
        assert_eq!(
            value,
            &json!({"agent_id":format!("{n:0128}"), "agent_type":worst_kind, "started_at_ms":started})
        );
    }
    for operation in [
        start_child(A_SESSION, &format!("{:0128}", 0), "updated"),
        start_child(A_SESSION, "overflow", "Explore"),
        stop_child(A_SESSION, &format!("{:0128}", 100)),
        start_child(A_SESSION, "replacement", "Plan"),
    ] {
        request.operation = operation;
        assert_eq!(
            invoke(&address, &request).await,
            Reply::ReportAccepted(request.target)
        );
    }
    let snapshot = inspect(&f, f.target()).await.0;
    assert_eq!(snapshot["count"], 256);
    assert_eq!(snapshot["count_incomplete"], true);
    assert_eq!(snapshot["agents"][0]["agent_type"], "updated");
    f.finish().await;
}
