use super::*;
use crate::runtime::{agents, http::AgentHttpFixture, panes::Job};
use reqwest::StatusCode;
use serde_json::Value;
use sodashitsu_protocol::{
    agent_report::{
        CopilotSessionId, Engine, Event, InputActivity, ReportedEngine, SessionId, Source,
    },
    pane_invocation::Operation as Invocation,
};

#[path = "agent_display_ws.rs"]
mod agent_display_ws;
#[path = "../../http/work/binding_tests.rs"]
mod binding_http;
#[path = "../../work_binding/tests.rs"]
mod binding_storage;
#[path = "agent_conversation_ws.rs"]
mod conversation_ws;
#[cfg(target_os = "linux")]
#[path = "cursor_usage.rs"]
mod cursor_usage;
#[cfg(target_os = "linux")]
#[path = "custom_commands_ws.rs"]
mod custom_commands_ws;
#[path = "agent_fork_ws.rs"]
mod fork_ws;
#[path = "grid_ws.rs"]
mod grid_ws;
#[path = "agent_history_ws.rs"]
mod history_ws;
#[cfg(target_env = "gnu")]
#[path = "agent_import_ws.rs"]
mod import_ws;
#[cfg(target_env = "gnu")]
#[path = "agent_import_ws/install_backend.rs"]
mod install_backend;
#[path = "../../http/work/memory_tests.rs"]
mod memory_http;
#[path = "notification_reports.rs"]
mod notification_reports;
#[path = "notification_ws.rs"]
mod notification_ws;
#[path = "pane_question_socket.rs"]
mod pane_question_socket;
#[path = "pane_question_ws.rs"]
mod pane_question_ws;
#[path = "pane_questions.rs"]
mod pane_questions;
#[path = "preview_app_socket.rs"]
mod preview_app_socket;
#[cfg(target_os = "linux")]
#[path = "preview_app_socket_ws.rs"]
mod preview_app_socket_ws;
#[path = "preview_fixture_backend.rs"]
mod preview_fixture_backend;
#[path = "preview_helper_ws.rs"]
mod preview_helper_ws;
#[cfg(target_os = "linux")]
#[path = "preview_http.rs"]
mod preview_http;
#[cfg(target_os = "linux")]
#[path = "preview_http_ws.rs"]
mod preview_http_ws;
#[path = "preview_offers.rs"]
mod preview_offers;
#[path = "preview_offers_ws.rs"]
mod preview_offers_ws;
#[path = "preview_preparations.rs"]
mod preview_preparations;
#[path = "preview_preparations_ws.rs"]
mod preview_preparations_ws;
#[path = "preview_viewers_ws.rs"]
mod preview_viewers_ws;
#[path = "preview_ws.rs"]
mod preview_ws;
#[path = "agent_resume_ws.rs"]
mod resume_ws;
#[path = "session_tools.rs"]
mod session_tools;
#[path = "session_tools_transport.rs"]
mod session_tools_transport;
#[path = "agent_start_ws.rs"]
mod start_ws;
#[path = "subagent_reports.rs"]
mod subagents;
#[path = "summary_cache.rs"]
mod summary_cache;
#[path = "summary_cache_restart.rs"]
mod summary_cache_restart;
#[path = "agent_transfer_ws.rs"]
mod transfer_ws;
#[path = "usage_cancellation.rs"]
mod usage_cancellation;
#[path = "work_binding_scope.rs"]
mod work_binding_scope;

const A_SESSION: &str = "test_report_a";
const B_SESSION: &str = "test_report_b";
const COPILOT_A: &str = "f273b50f-f048-4947-81e0-68c86d4f239d";
const COPILOT_B: &str = "f273b50f-f048-4947-81e0-68c86d4f239e";
const COPILOT_C: &str = "f273b50f-f048-4947-81e0-68c86d4f239f";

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

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn current_pane_split_requires_the_management_session_and_current_run() {
    use sodashitsu_protocol::pane_invocation::{Capability, SplitDirection};

    let fixture = AgentHttpFixture::new().await;
    let secret = fixture.secret();
    let (address, mut request) = child_scope(&fixture.server, &secret, fixture.pane).await;
    let current = request.target;
    let direction = SplitDirection::Right;
    request.operation = Invocation::Split {
        direction,
        session: crate::auth::Secret::from_bytes([0; 32]).expose().to_owned(),
    };
    assert_eq!(
        invoke(&address, &request).await,
        Reply::Rejected(Failure::Unauthorized)
    );
    request.operation = Invocation::Split {
        direction,
        session: secret.expose().to_owned(),
    };
    request.target.run_id = Uuid::new_v4();
    assert_eq!(
        invoke(&address, &request).await,
        Reply::Rejected(Failure::StalePane)
    );
    request.target = current;
    let capability = std::mem::replace(&mut request.capability, Capability::new([0; 32]));
    assert_eq!(
        invoke(&address, &request).await,
        Reply::Rejected(Failure::Unauthorized)
    );
    request.capability = capability;
    let Reply::Split(child) = invoke(&address, &request).await else {
        panic!("current pane split did not create a child");
    };
    assert_ne!(child.pane_id, current.pane_id);
    assert_ne!(child.run_id, current.run_id);
    let (child_address, child_request) = child_scope(&fixture.server, &secret, child.pane_id).await;
    assert_eq!(child_request.target, child);
    assert_eq!(
        invoke(&child_address, &child_request).await,
        Reply::Running(child)
    );
    fixture.finish().await;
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
async fn copilot_start_belongs_to_the_reporting_run_and_replaces_its_current_session() {
    let f = AgentHttpFixture::new().await;
    let shared = f.server.shared.clone();
    let secret = f.secret();
    let (address, mut original) = child_scope(&f.server, &secret, f.pane).await;
    let copilot_start = |id| {
        Invocation::AgentReport(Event::CopilotStart {
            session: CopilotSessionId::parse(id).unwrap(),
        })
    };
    original.operation = copilot_start(COPILOT_A);
    assert_eq!(
        invoke(&address, &original).await,
        Reply::ReportAccepted(original.target)
    );
    assert_eq!(
        inspect(&f, f.target()).await["agent"],
        json!({"engine":"copilot","session_id":COPILOT_A,"source":"startup"})
    );
    original.operation = copilot_start(COPILOT_B);
    assert_eq!(
        invoke(&address, &original).await,
        Reply::ReportAccepted(original.target)
    );
    assert_eq!(
        inspect(&f, f.target()).await["agent"]["session_id"],
        COPILOT_B
    );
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
    shared
        .panes
        .call(secret.clone(), Operation::Start(f.pane))
        .await
        .unwrap();
    let (_, mut fresh) = child_scope(&f.server, &secret, f.pane).await;
    let target =
        sodashitsu_agent_observation::Request::new(f.workspace, f.pane, fresh.target.run_id)
            .unwrap();
    assert_eq!(
        invoke(&address, &original).await,
        Reply::Rejected(Failure::StalePane)
    );
    assert_eq!(inspect(&f, target).await["status"], "unreported");
    fresh.operation = copilot_start(COPILOT_C);
    assert_eq!(
        invoke(&address, &fresh).await,
        Reply::ReportAccepted(fresh.target)
    );
    assert_eq!(inspect(&f, target).await["agent"]["session_id"], COPILOT_C);
    assert_eq!(
        f.post("reported")
            .json(&f.target())
            .send()
            .await
            .unwrap()
            .status(),
        StatusCode::CONFLICT
    );
    drop(lease);
    f.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn actual_pane_input_waiting_follows_the_current_session_and_arrival_order() {
    use std::time::Instant;
    let f = AgentHttpFixture::new().await;
    let target = f.target();
    let shared = &f.server.shared;
    let secret = f.secret();
    let (address, mut a) = child_scope(&f.server, &secret, f.pane).await;
    let a_scope = a.target;
    let value_at = |now| async move {
        let (reply, receive) = tokio::sync::oneshot::channel();
        shared
            .panes
            .send
            .try_send(Job::InputWaitingForTest(f.pane, now, reply))
            .unwrap();
        tokio::time::timeout(Duration::from_secs(2), receive)
            .await
            .unwrap()
            .unwrap()
    };
    let current = || value_at(Instant::now());
    let activity = |engine, id, state| {
        Invocation::AgentReport(Event::InputActivity {
            engine,
            session: SessionId::parse(id).unwrap(),
            state,
        })
    };
    let waiting = || activity(Engine::Claude, A_SESSION, InputActivity::Waiting);
    assert!(current().await.is_none());
    a.operation = waiting();
    assert_eq!(
        invoke(&address, &a).await,
        Reply::Rejected(Failure::StalePane)
    );
    a.operation = start(Engine::Claude, A_SESSION);
    assert_eq!(invoke(&address, &a).await, Reply::ReportAccepted(a_scope));
    a.operation = waiting();
    assert_eq!(invoke(&address, &a).await, Reply::ReportAccepted(a_scope));
    let first = current().await.unwrap();
    assert!(
        value_at(Instant::now() + Duration::from_secs(15))
            .await
            .is_none()
    );
    for operation in [
        activity(Engine::Codex, A_SESSION, InputActivity::Resumed),
        activity(Engine::Claude, B_SESSION, InputActivity::Resumed),
        activity(Engine::Claude, B_SESSION, InputActivity::Waiting),
    ] {
        a.operation = operation;
        assert_eq!(
            invoke(&address, &a).await,
            Reply::Rejected(Failure::StalePane)
        );
        assert_eq!(current().await, Some(first));
    }

    let mut fake = Request::status(
        a.target,
        Capability::new([0x11; sodashitsu_protocol::pane_invocation::CAPABILITY_BYTES]),
    );
    fake.operation = activity(Engine::Claude, A_SESSION, InputActivity::Resumed);
    assert_eq!(
        invoke(&address, &fake).await,
        Reply::Rejected(Failure::Unauthorized)
    );
    assert_eq!(current().await, Some(first));
    let received_http = f.post("reported").json(&json!({
        "workspace_id":f.workspace, "pane_id":f.pane, "run_id":f.run,
        "event":{"engine":"claude","session_id":A_SESSION,"type":"input_activity","state":"resumed"},
    })).send().await.unwrap();
    assert_eq!(received_http.status(), StatusCode::BAD_REQUEST);
    assert_eq!(current().await, Some(first));
    let view = inspect(&f, target).await;
    assert_eq!(view["status"], "reported");
    assert!(!view.to_string().contains("waiting"));

    let lease = shared
        .clients
        .register(&shared.auth, secret.clone())
        .unwrap();
    let input = |bytes| {
        shared.panes.call(
            secret.clone(),
            Operation::Input(f.pane, f.run, lease.grant(&shared.auth).unwrap(), bytes),
        )
    };
    assert!(input(Vec::new()).await.is_err());
    assert!(input(vec![b'x'; 128 * 1024]).await.is_err());
    assert_eq!(current().await, Some(first));
    assert_eq!(
        input(b"manual input\n".to_vec()).await.unwrap()["accepted_bytes"],
        13
    );
    assert!(current().await.is_none());

    a.operation = waiting();
    assert_eq!(invoke(&address, &a).await, Reply::ReportAccepted(a_scope));
    assert_ne!(current().await, Some(first));
    a.operation = activity(Engine::Claude, A_SESSION, InputActivity::Resumed);
    assert_eq!(invoke(&address, &a).await, Reply::ReportAccepted(a_scope));
    assert!(current().await.is_none());

    a.operation = waiting();
    assert_eq!(invoke(&address, &a).await, Reply::ReportAccepted(a_scope));
    a.operation = Invocation::AgentReport(Event::Start {
        engine: Engine::Claude,
        session: SessionId::parse(A_SESSION).unwrap(),
        source: Source::Resume,
    });
    assert_eq!(invoke(&address, &a).await, Reply::ReportAccepted(a_scope));
    assert!(current().await.is_none());

    a.operation = waiting();
    assert_eq!(invoke(&address, &a).await, Reply::ReportAccepted(a_scope));
    a.operation = start(Engine::Claude, B_SESSION);
    assert_eq!(invoke(&address, &a).await, Reply::ReportAccepted(a_scope));
    assert!(current().await.is_none());
    a.operation = waiting();
    assert_eq!(
        invoke(&address, &a).await,
        Reply::Rejected(Failure::StalePane)
    );
    a.operation = activity(Engine::Claude, B_SESSION, InputActivity::Waiting);
    assert_eq!(invoke(&address, &a).await, Reply::ReportAccepted(a_scope));
    assert!(current().await.is_some());
    shared
        .panes
        .call(
            secret.clone(),
            Operation::Stop(f.pane, f.run, lease.grant(&shared.auth).unwrap()),
        )
        .await
        .unwrap();
    assert!(current().await.is_none());
    shared
        .panes
        .call(secret.clone(), Operation::Start(f.pane))
        .await
        .unwrap();
    let (_, fresh) = child_scope(&f.server, &secret, f.pane).await;
    assert_ne!(fresh.target.run_id, a_scope.run_id);
    assert_eq!(
        invoke(&address, &a).await,
        Reply::Rejected(Failure::StalePane)
    );
    assert!(current().await.is_none());
    drop(lease);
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

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn actual_agent_usage_is_private_and_uses_the_current_parent_report() {
    use sodashitsu_agent_usage::Sources;
    use std::time::Duration;

    const CODEX_ID: &str = "0452ef55-ed70-4f22-9fd7-0c2b457f8f2e";
    let f = AgentHttpFixture::new().await;
    let home = f.root.join("usage-fixture-home");
    let claude_dir = home.join(".claude/projects/project");
    let codex_dir = home.join(".codex/sessions/2026/11/18");
    std::fs::create_dir_all(&claude_dir).unwrap();
    std::fs::create_dir_all(&codex_dir).unwrap();
    let claude = claude_dir.join(format!("{A_SESSION}.jsonl"));
    let codex = codex_dir.join(format!("rollout-2026-11-18T01-02-03-{CODEX_ID}.jsonl"));
    let claude_record = format!(
        "{}\n",
        json!({"type":"assistant","sessionId":A_SESSION,"message":{
            "id":"msg_current_usage","model":"claude-test","content":"PRIVATE_PROMPT",
            "usage":{"input_tokens":11,"output_tokens":2,"cache_read_input_tokens":3}
        }})
    );
    let codex_record = format!(
        "{}\n{}\n",
        json!({"type":"session_meta","payload":{"id":CODEX_ID}}),
        json!({"type":"event_msg","payload":{"type":"token_count","info":{
            "total_token_usage":{"input_tokens":30,"output_tokens":6,"total_tokens":36,
                                 "cached_input_tokens":10},
            "last_token_usage":{"total_tokens":12},
            "model_context_window":128
        }}})
    );
    std::fs::write(&claude, &claude_record).unwrap();
    std::fs::write(&codex, &codex_record).unwrap();
    f.server
        .shared
        .agent_usage
        .fixture_sources(Sources::new(Some(home), None, None));
    let target = f.target();

    let unreported = f.post("usage").json(&target).send().await.unwrap();
    assert_eq!(unreported.headers()["cache-control"], "no-store");
    assert_eq!(
        unreported.json::<Value>().await.unwrap()["status"],
        "unreported"
    );
    let anon = f
        .client
        .post(format!("{}/api/v1/agents/usage", f.server.url()))
        .json(&target)
        .send()
        .await
        .unwrap();
    assert_eq!(anon.status(), StatusCode::UNAUTHORIZED);
    let arbitrary = f
        .post("usage")
        .json(&json!({
            "workspace_id": f.workspace,"pane_id":f.pane,"run_id":f.run,"path":claude,
        }))
        .send()
        .await
        .unwrap();
    assert_eq!(arbitrary.status(), StatusCode::BAD_REQUEST);
    let oversized = f
        .post("usage")
        .header("content-type", "application/json")
        .body(" ".repeat(crate::runtime::agent_usage::REQUEST_BYTES + 1))
        .send()
        .await
        .unwrap();
    assert_eq!(oversized.status(), StatusCode::PAYLOAD_TOO_LARGE);

    let (address, mut request) = child_scope(&f.server, &f.secret(), f.pane).await;
    request.operation = start(Engine::Claude, A_SESSION);
    assert_eq!(
        invoke(&address, &request).await,
        Reply::ReportAccepted(request.target)
    );
    let response = f.post("usage").json(&target).send().await.unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(response.headers()["cache-control"], "no-store");
    let raw = response.text().await.unwrap();
    for secret in ["PRIVATE_PROMPT", A_SESSION, "msg_current_usage", ".claude/"] {
        assert!(!raw.contains(secret));
    }
    let usage: Value = serde_json::from_str(&raw).unwrap();
    assert_eq!(usage["run_id"], f.run.to_string());
    assert_eq!(usage["usage"]["basis"], "transcript");
    assert_eq!(usage["usage"]["tokens"]["total"], 16);
    assert_eq!(usage["usage"]["breakdown"]["main"]["input"], 11);

    let gate = f.server.shared.agent_usage.adoption_fixture();
    let pending = tokio::spawn(f.post("usage").json(&target).send());
    tokio::time::timeout(Duration::from_secs(3), gate.ready.notified())
        .await
        .unwrap();
    let second_gate = f.server.shared.agent_usage.adoption_fixture();
    let second_pending = tokio::spawn(f.post("usage").json(&target).send());
    tokio::time::timeout(Duration::from_secs(3), second_gate.ready.notified())
        .await
        .unwrap();
    let busy = f.post("usage").json(&target).send().await.unwrap();
    assert_eq!(busy.status(), StatusCode::TOO_MANY_REQUESTS);
    request.operation = start(Engine::Codex, CODEX_ID);
    assert_eq!(
        invoke(&address, &request).await,
        Reply::ReportAccepted(request.target)
    );
    gate.resume.notify_one();
    second_gate.resume.notify_one();
    for operation in [pending, second_pending] {
        let response = operation.await.unwrap().unwrap();
        assert_eq!(response.status(), StatusCode::CONFLICT);
        assert_eq!(
            response.json::<Value>().await.unwrap(),
            json!({"error":{"code":"agent_changed"}})
        );
    }
    let usage: Value = f
        .post("usage")
        .json(&target)
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(usage["usage"]["basis"], "cumulative");
    assert_eq!(usage["usage"]["tokens"]["input"], 20);
    assert_eq!(usage["usage"]["tokens"]["total"], 36);
    assert_eq!(usage["usage"]["context"], json!({"tokens":12,"window":128}));

    request.operation = end(Engine::Codex, CODEX_ID);
    assert_eq!(
        invoke(&address, &request).await,
        Reply::ReportAccepted(request.target)
    );
    let ended = f
        .post("usage")
        .json(&target)
        .send()
        .await
        .unwrap()
        .json::<Value>()
        .await
        .unwrap();
    assert_eq!(ended["status"], "unreported");
    assert_eq!(ended["usage"], Value::Null);
    assert_eq!(std::fs::read_to_string(claude).unwrap(), claude_record);
    assert_eq!(std::fs::read_to_string(codex).unwrap(), codex_record);
    f.finish().await;
}

#[tokio::test]
async fn actual_agent_usage_rejects_a_scope_from_another_runtime() {
    let f = AgentHttpFixture::new().await;
    let other = AgentHttpFixture::new().await;
    let shared = &other.server.shared;
    let caller = shared.agents.caller(other.secret()).unwrap();
    let target = shared.agents.bind(caller, other.target()).unwrap();
    let scope = shared.panes.binding_scope(target).await.unwrap();
    assert!(scope.check_report().is_ok());
    let result = f
        .server
        .shared
        .agent_usage
        .read(scope, crate::runtime::agent_usage::deadline())
        .await;
    assert_eq!(result, Err(agents::Failure::Unauthorized));
    other.finish().await;
    f.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn agy_start_requires_actual_foreground_and_retires_on_exit() {
    provider_start_requires_actual_foreground_and_retires_on_exit(
        "agy",
        "11111111-1111-4111-8111-111111111111",
        "22222222-2222-4222-8222-222222222222",
    )
    .await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn muse_start_requires_actual_foreground_and_retires_on_exit() {
    provider_start_requires_actual_foreground_and_retires_on_exit(
        "muse",
        "01991c52-9c00-7000-8000-000000000001",
        "01991c52-9c00-7000-8000-000000000002",
    )
    .await;
}

async fn provider_start_requires_actual_foreground_and_retires_on_exit(
    kind: &str,
    a: &str,
    b: &str,
) {
    use sodashitsu_protocol::agent_report::{AgySessionId, MuseSessionId, Source};
    use std::{fs, os::unix::fs::PermissionsExt, time::Duration};
    let event = |id| match kind {
        "agy" => Event::AgyStart {
            session: AgySessionId::parse(id).unwrap(),
        },
        "muse" => Event::MuseStart {
            session: MuseSessionId::parse(id).unwrap(),
            source: Source::Startup,
        },
        _ => unreachable!(),
    };
    let f = AgentHttpFixture::with_shell().await;
    let shared = f.server.shared.clone();
    let secret = f.secret();
    let target = f.target();
    let (address, mut claim) = child_scope(&f.server, &secret, f.pane).await;
    claim.operation = Invocation::AgentReport(Event::CopilotStart {
        session: CopilotSessionId::parse(COPILOT_A).unwrap(),
    });
    assert_eq!(
        invoke(&address, &claim).await,
        Reply::ReportAccepted(claim.target)
    );
    let prior = inspect(&f, target).await;
    assert_eq!(prior["agent"]["engine"], "copilot");
    claim.operation = Invocation::AgentReport(event(a));
    // A valid capability from the test process is not foreground provider proof.
    assert!(matches!(invoke(&address, &claim).await, Reply::Rejected(_)));
    assert_eq!(inspect(&f, target).await, prior);

    let (_, mut second) = child_scope(&f.server, &secret, f.pane).await;
    second.operation = Invocation::AgentReport(event(b));
    let actor = f.root.join(kind);
    fs::copy("/usr/bin/python3", &actor).unwrap();
    fs::set_permissions(&actor, fs::Permissions::from_mode(0o700)).unwrap();
    let script = f.root.join("agy-report.py");
    fs::write(&script, r#"import os,pathlib,socket,sys,time
first,second,ready,trigger,changed,stop=sys.argv[1:]
def send(path):
 with socket.socket(socket.AF_UNIX,socket.SOCK_STREAM) as peer:
  peer.connect('\0'+os.environ['SODA_PANE_SOCKET']); peer.sendall(pathlib.Path(path).read_bytes()); return peer.makefile('rb').readline()
pathlib.Path(ready).write_bytes(send(first))
while not pathlib.Path(trigger).exists(): time.sleep(.01)
pathlib.Path(changed).write_bytes(send(second))
while not pathlib.Path(stop).exists(): time.sleep(.01)
"#).unwrap();
    let first_path = f.root.join("agy-claim-a");
    let second_path = f.root.join("agy-claim-b");
    let ready = f.root.join("agy-ready");
    let trigger = f.root.join("agy-trigger");
    let changed = f.root.join("agy-changed");
    let stop = f.root.join("agy-stop");
    fs::write(&first_path, claim.encode()).unwrap();
    fs::write(&second_path, second.encode()).unwrap();
    let command = format!(
        "{} {} {} {} {} {} {} {}\n",
        actor.display(),
        script.display(),
        first_path.display(),
        second_path.display(),
        ready.display(),
        trigger.display(),
        changed.display(),
        stop.display()
    );
    let lease = shared
        .clients
        .register(&shared.auth, secret.clone())
        .unwrap();
    let result = shared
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
    assert_eq!(result["accepted_bytes"], command.len());
    let wait_file = |path: std::path::PathBuf| async move {
        tokio::time::timeout(Duration::from_secs(7), async {
            while !path.exists() {
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
        })
        .await
        .unwrap();
        Reply::parse(&fs::read(path).unwrap()).unwrap()
    };
    assert_eq!(wait_file(ready).await, Reply::ReportAccepted(claim.target));
    let current = inspect(&f, target).await;
    assert_eq!(current["agent"]["engine"], kind);
    assert_eq!(current["agent"]["session_id"], a);
    fs::write(trigger, b"").unwrap();
    assert_eq!(
        wait_file(changed).await,
        Reply::ReportAccepted(second.target)
    );
    let current = inspect(&f, target).await;
    assert_eq!(current["agent"]["engine"], kind);
    assert_eq!(current["agent"]["session_id"], b);
    let mut watch = pane_question_ws::Socket::open(&f, &f.cookie).await;
    let subscription = Uuid::new_v4();
    let watched = watch
        .call(
            "agent_conversation_source_watch",
            Some(json!({
                "workspace_id": f.workspace, "pane_id": f.pane, "run_id": f.run,
                "subscription_id": subscription,
            })),
        )
        .await;
    assert_eq!(
        watched["result"]["source"],
        json!({"kind":kind, "session_id": b})
    );
    let (_, mut notes_request) = child_scope(&f.server, &f.secret(), f.pane).await;
    notes_request.operation = Invocation::AgentSessionNotes;
    let authenticated = crate::runtime::pane_invocation::Authenticated::for_test(
        notes_request,
        tokio::time::Instant::now() + Duration::from_secs(10),
    );
    let held = shared
        .panes
        .session_tools_proof(authenticated)
        .await
        .unwrap();
    assert_eq!(held.publish(|| ()), Some(()));
    fs::write(stop, b"").unwrap();
    assert_eq!(
        watch.value().await,
        json!({
            "event":"agent_conversation_source_changed", "subscription_id":subscription,
        })
    );
    // No report read or rebind has cleared the slot yet.
    assert_eq!(held.publish(|| ()), None);
    let graph = watch.call("graph_screen_read", None).await;
    let graph_pane = graph["result"]["panes"]
        .as_array()
        .unwrap()
        .iter()
        .find(|pane| pane["pane_id"] == json!(f.pane))
        .unwrap();
    assert!(graph_pane["agent"].is_null());
    // Rebind before inspect: work binding must retire the old report and
    // subscribe to the unreported pane for the next SessionStart.
    let next = Uuid::new_v4();
    let rebound = watch
        .call(
            "agent_conversation_source_watch",
            Some(json!({
                "workspace_id": f.workspace, "pane_id": f.pane, "run_id": f.run,
                "subscription_id": next,
            })),
        )
        .await;
    assert_eq!(
        rebound["result"],
        json!({"subscription_id":next,"source":null})
    );
    tokio::time::timeout(Duration::from_secs(7), async {
        loop {
            if inspect(&f, target).await["status"] == "unreported" {
                break;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    })
    .await
    .unwrap();
    // Pane/run remains live: only the foreground actor ended.
    let status = shared
        .panes
        .call(f.secret(), Operation::Status(f.pane))
        .await
        .unwrap();
    assert_eq!(status["run_id"], f.run.to_string());
    drop(lease);
    drop(shared);
    f.finish().await;
}
