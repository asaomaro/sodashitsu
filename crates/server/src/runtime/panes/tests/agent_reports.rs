use super::*;
use crate::runtime::{agents, http::AgentHttpFixture};
use reqwest::StatusCode;
use serde_json::Value;
use sodashitsu_protocol::{
    agent_report::{Engine, Event, SessionId, Source},
    pane_invocation::Operation as Invocation,
};

#[path = "../../http/work/binding_tests.rs"]
mod binding_http;
#[path = "../../work_binding/tests.rs"]
mod binding_storage;
#[path = "../../http/work/memory_tests.rs"]
mod memory_http;
#[path = "subagent_reports.rs"]
mod subagents;
#[path = "work_binding_scope.rs"]
mod work_binding_scope;

const A_SESSION: &str = "test_report_a";
const B_SESSION: &str = "test_report_b";

async fn inspect(f: &AgentHttpFixture, target: sodashitsu_agent_observation::Request) -> Value {
    let response = f.post("reported").json(&target).send().await.unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(response.headers()["cache-control"], "no-store");
    response.json().await.unwrap()
}

async fn invoke(address: &tokio::net::unix::SocketAddr, request: &Request) -> Reply {
    let mut peer = send_invocation(address, &request.encode()).await;
    Reply::parse(&reply(&mut peer).await).unwrap()
}

fn start(engine: Engine, id: &str) -> Invocation {
    Invocation::AgentReport(Event::Start {
        engine,
        session: SessionId::parse(id).unwrap(),
        source: Source::Startup,
    })
}

fn end(engine: Engine, id: &str) -> Invocation {
    Invocation::AgentReport(Event::End {
        engine,
        session: SessionId::parse(id).unwrap(),
    })
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn actual_pane_reports_are_current_and_local_only() {
    let f = AgentHttpFixture::new().await;
    let target_a = f.target();
    let shared = f.server.shared.clone();
    let secret = f.secret();
    let (address, mut a) = child_scope(&f.server, &secret, f.pane).await;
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
    let (_, mut request_b) = child_scope(&f.server, &secret, pane_b).await;
    let target_b =
        sodashitsu_agent_observation::Request::new(workspace_b, pane_b, request_b.target.run_id)
            .unwrap();

    let anonymous = f
        .client
        .post(format!("{}/api/v1/agents/reported", f.server.url()))
        .json(&target_a)
        .send()
        .await
        .unwrap();
    assert_eq!(anonymous.status(), StatusCode::UNAUTHORIZED);
    let bad = f
        .post("reported")
        .json(&json!({
            "workspace_id":f.workspace, "pane_id":f.pane, "run_id":f.run, "event":"start",
        }))
        .send()
        .await
        .unwrap();
    assert_eq!(bad.status(), StatusCode::BAD_REQUEST);
    assert_eq!(inspect(&f, target_a).await["status"], "unreported");

    let a_scope = a.target;
    assert_eq!(invoke(&address, &a).await, Reply::Running(a_scope));
    a.operation = start(Engine::Claude, A_SESSION);
    assert_eq!(invoke(&address, &a).await, Reply::ReportAccepted(a_scope));
    assert_eq!(
        inspect(&f, target_a).await,
        json!({"version":1, "workspace_id":f.workspace, "pane_id":f.pane, "run_id":f.run,
               "status":"reported", "agent":{"engine":"claude", "session_id":A_SESSION, "source":"startup"}})
    );
    let observation = f.observe().await.encode().unwrap();
    assert!(!String::from_utf8_lossy(&observation).contains(A_SESSION));

    request_b.operation = start(Engine::Codex, B_SESSION);
    assert_eq!(
        invoke(&address, &request_b).await,
        Reply::ReportAccepted(request_b.target)
    );
    a.target = request_b.target;
    assert_eq!(
        invoke(&address, &a).await,
        Reply::Rejected(Failure::Unauthorized)
    );
    assert_eq!(
        inspect(&f, target_b).await["agent"]["session_id"],
        B_SESSION
    );
    a.target = a_scope;

    for stale in [
        end(Engine::Codex, A_SESSION),
        end(Engine::Claude, "older_thread"),
    ] {
        a.operation = stale;
        assert_eq!(invoke(&address, &a).await, Reply::ReportAccepted(a_scope));
        assert_eq!(
            inspect(&f, target_a).await["agent"]["session_id"],
            A_SESSION
        );
    }
    a.operation = end(Engine::Claude, A_SESSION);
    assert_eq!(invoke(&address, &a).await, Reply::ReportAccepted(a_scope));
    let ended = inspect(&f, target_a).await;
    assert_eq!(ended["status"], "ended");
    assert!(ended["agent"].is_null());
    a.operation = start(Engine::Claude, A_SESSION);
    assert_eq!(invoke(&address, &a).await, Reply::ReportAccepted(a_scope));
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
    let stopped = f.post("reported").json(&target_a).send().await.unwrap();
    assert_eq!(stopped.status(), StatusCode::CONFLICT);
    shared
        .panes
        .call(secret.clone(), Operation::Start(f.pane))
        .await
        .unwrap();
    let (_, fresh) = child_scope(&f.server, &secret, f.pane).await;
    let fresh_target =
        sodashitsu_agent_observation::Request::new(f.workspace, f.pane, fresh.target.run_id)
            .unwrap();
    assert_eq!(inspect(&f, fresh_target).await["status"], "unreported");
    assert_eq!(
        invoke(&address, &a).await,
        Reply::Rejected(Failure::StalePane)
    );

    shared
        .panes
        .call(secret, Operation::Remove(workspace_b))
        .await
        .unwrap();
    assert_eq!(
        invoke(&address, &request_b).await,
        Reply::Rejected(Failure::StalePane)
    );
    let removed = f.post("reported").json(&target_b).send().await.unwrap();
    assert_eq!(removed.status(), StatusCode::NOT_FOUND);
    drop(lease);
    let logout = f
        .client
        .post(format!("{}/api/v1/logout", f.server.url()))
        .header("cookie", &f.cookie)
        .send()
        .await
        .unwrap();
    assert_eq!(logout.status(), StatusCode::OK);
    let revoked = f.post("reported").json(&fresh_target).send().await.unwrap();
    assert_eq!(revoked.status(), StatusCode::UNAUTHORIZED);
    f.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn queued_report_and_read_jobs_observe_separate_budgets_and_deadlines() {
    let f = AgentHttpFixture::new().await;
    let shared = f.server.shared.clone();
    let secret = f.secret();
    let (address, mut report) = child_scope(&f.server, &secret, f.pane).await;
    report.operation = start(Engine::Claude, A_SESSION);
    let request = report.encode();
    let (entered, release) = shared.files.pause_next_domain_save();
    let edit = {
        let hub = shared.panes.clone();
        let cwd = f.root.to_str().unwrap().to_owned();
        let workspace_id = f.workspace;
        let secret = secret.clone();
        tokio::spawn(async move {
            hub.call(
                secret,
                Operation::Edit(Edit::AddTab {
                    workspace_id,
                    cwd,
                    shell: "/bin/cat".into(),
                }),
            )
            .await
        })
    };
    tokio::time::timeout(Duration::from_secs(2), entered)
        .await
        .unwrap()
        .unwrap();
    let capacity = shared.panes.send.capacity();

    let mut lost = send_invocation(&address, &request).await;
    wait_queue(&shared, capacity - 1).await;
    lost.shutdown().await.unwrap();
    assert!(reply(&mut lost).await.is_empty());
    let deadline = tokio::time::Instant::now() + Duration::from_millis(200);
    let hub = shared.panes.clone();
    let expired = tokio::spawn(async move {
        let authenticated = crate::runtime::pane_invocation::Authenticated::for_test(
            Request::parse(&request).unwrap(),
            deadline,
        );
        hub.current_invocation(authenticated).await
    });
    wait_queue(&shared, capacity - 2).await;

    let bound = shared
        .agents
        .bind(shared.agents.caller(secret).unwrap(), f.target())
        .unwrap();
    let mut reads: Vec<_> = [
        crate::runtime::panes::ReportKind::Parent,
        crate::runtime::panes::ReportKind::Subagents,
    ]
    .into_iter()
    .map(|kind| {
        let hub = shared.panes.clone();
        let bound = bound.clone();
        tokio::spawn(async move { hub.read_agent_report(bound, kind).await })
    })
    .collect();
    let http_reads = ["reported", "subagents"].map(|path| {
        let request = f.post(path).json(&f.target());
        tokio::spawn(async move { request.send().await.unwrap() })
    });
    wait_queue(&shared, capacity - 6).await;
    for path in ["reported", "subagents"] {
        let refused = f.post(path).json(&f.target()).send().await.unwrap();
        assert_eq!(refused.status(), StatusCode::TOO_MANY_REQUESTS);
    }
    assert!(matches!(
        shared.panes.binding_scope(bound).await,
        Err(agents::Failure::Busy)
    ));
    let cancelled = reads.pop().unwrap();
    cancelled.abort();
    assert!(matches!(cancelled.await, Err(error) if error.is_cancelled()));
    assert_eq!(shared.panes.report_reads.available_permits(), 0);
    for read in reads {
        assert!(matches!(
            read.await.unwrap(),
            Err(agents::Failure::Cancelled)
        ));
    }
    for read in http_reads {
        let response = read.await.unwrap();
        assert_eq!(response.status(), StatusCode::SERVICE_UNAVAILABLE);
        assert_eq!(
            response.json::<Value>().await.unwrap()["error"]["code"],
            "agent_cancelled"
        );
    }
    assert_eq!(shared.panes.report_reads.available_permits(), 0);
    assert!(!expired.is_finished());
    drop(release);
    edit.await.unwrap().unwrap();
    assert_eq!(
        expired.await.unwrap(),
        Reply::Rejected(Failure::Unavailable)
    );
    assert_eq!(inspect(&f, f.target()).await["status"], "unreported");
    assert_eq!(
        subagents::inspect(&f, f.target()).await.0["status"],
        "unreported"
    );
    assert_eq!(shared.panes.report_reads.available_permits(), 4);
    assert_eq!(shared.panes.invocation_jobs.available_permits(), 16);
    f.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn real_logout_after_admission_prevents_disclosure_before_the_deadline() {
    let f = AgentHttpFixture::new().await;
    let shared = f.server.shared.clone();
    let secret = f.secret();
    let (address, mut request) = child_scope(&f.server, &secret, f.pane).await;
    request.operation = start(Engine::Claude, A_SESSION);
    assert_eq!(
        invoke(&address, &request).await,
        Reply::ReportAccepted(request.target)
    );
    request.operation = subagents::start_child(A_SESSION, "active_child", "Explore");
    assert_eq!(
        invoke(&address, &request).await,
        Reply::ReportAccepted(request.target)
    );
    let (entered, release) = shared.files.pause_next_domain_publication();
    let edit = {
        let hub = shared.panes.clone();
        let cwd = f.root.to_str().unwrap().to_owned();
        let workspace_id = f.workspace;
        let secret = secret.clone();
        tokio::spawn(async move {
            hub.call(
                secret,
                Operation::Edit(Edit::AddTab {
                    workspace_id,
                    cwd,
                    shell: "/bin/cat".into(),
                }),
            )
            .await
        })
    };
    tokio::time::timeout(Duration::from_secs(1), entered)
        .await
        .unwrap()
        .unwrap();
    let capacity = shared.panes.send.capacity();
    let reads = ["reported", "subagents"].map(|path| {
        let request = f.post(path).json(&f.target());
        tokio::spawn(async move { request.send().await.unwrap() })
    });
    wait_queue(&shared, capacity - 2).await;

    let logout = f
        .client
        .post(format!("{}/api/v1/logout", f.server.url()))
        .header("cookie", &f.cookie)
        .send()
        .await
        .unwrap();
    assert_eq!(logout.status(), StatusCode::OK);
    drop(release);
    edit.await.unwrap().unwrap();
    for read in reads {
        let response = read.await.unwrap();
        assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
        assert_eq!(
            response.json::<Value>().await.unwrap()["error"]["code"],
            "authentication_required"
        );
    }
    assert_eq!(shared.panes.report_reads.available_permits(), 4);
    f.finish().await;
}
