use super::*;
use crate::runtime::{Server, http::AgentHttpFixture as Http};
use axum::http::StatusCode;

fn observing(f: &Http) -> tokio::task::JoinHandle<(StatusCode, Vec<u8>)> {
    let request = f.post("observe").json(&f.target());
    tokio::spawn(async move {
        let response = request.send().await.unwrap();
        let status = response.status();
        (status, response.bytes().await.unwrap().to_vec())
    })
}
async fn released(weak: std::sync::Weak<StateFiles>) {
    tokio::time::timeout(Duration::from_secs(5), async {
        while weak.upgrade().is_some() {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    })
    .await
    .unwrap();
}
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn actual_http_abort_and_cancelled_shutdown_waiter_keep_namespace_until_real_worker_settles()
{
    let f = Http::new().await;
    let weak = Arc::downgrade(&f.server.shared.files);
    let mut exit = f.server.shared.panes.exit_observer_for_test(f.pane).await;
    let (gate, release) = Gate::new();
    f.server.shared.agents.resources.gate(gate.clone());
    let request = observing(&f);
    gate.entered().await;
    request.abort();
    let _ = request.await;
    let root = f.root.clone();
    let config = f.config.clone();
    let shutdown = tokio::spawn(f.server.shutdown());
    let report = tokio::time::timeout(Duration::from_secs(4), exit.wait())
        .await
        .unwrap()
        .unwrap();
    tokio::time::sleep(Duration::from_millis(50)).await;
    let early = shutdown.is_finished();
    shutdown.abort();
    let _ = shutdown.await;
    let blocked = matches!(
        StateFiles::open(config.state_dir.clone(), Clients::new()).await,
        Err(crate::runtime::Error::StateInUse)
    );
    release.send(()).unwrap();
    released(weak).await;
    let mut restarted = Server::start(config).await.unwrap();
    let issued = restarted.take_initial_token().is_some();
    let restarted_report = restarted.shutdown().await.unwrap();
    fs::remove_dir_all(root).unwrap();
    assert!(report.leader_reaped && report.io_drained);
    assert!(!early);
    assert!(blocked);
    assert!(!issued);
    assert!(restarted_report.complete);
}
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn owner_loss_cannot_finish_server_cleanup_before_accepted_physical_io_settles() {
    let f = Http::new().await;
    let weak = Arc::downgrade(&f.server.shared.files);
    let mut exit = f.server.shared.panes.exit_observer_for_test(f.pane).await;
    let (gate, release) = Gate::new();
    f.server.shared.agents.resources.gate(gate.clone());
    let request = observing(&f);
    gate.entered().await;
    request.abort();
    let _ = request.await;
    f.server.shared.panes.abort_owner_for_test(f.pane).await;
    let report = tokio::time::timeout(Duration::from_secs(4), exit.wait())
        .await
        .unwrap()
        .unwrap();
    let physical = f.server.shared.agents.resources.in_flight();
    f.server.shared.clients.fault();
    let root = f.root.clone();
    let state = f.config.state_dir.clone();
    let mut shutdown = tokio::spawn(f.server.shutdown());
    let early = tokio::time::timeout(Duration::from_millis(500), &mut shutdown).await;
    let finished = early.is_ok();
    let held = matches!(
        StateFiles::open(state, Clients::new()).await,
        Err(crate::runtime::Error::StateInUse)
    );
    release.send(()).unwrap();
    let result = match early {
        Ok(result) => result.unwrap(),
        Err(_) => shutdown.await.unwrap(),
    };
    released(weak).await;
    fs::remove_dir_all(root).unwrap();
    assert!(report.leader_reaped);
    assert_eq!(physical, 1);
    assert!(held);
    assert!(
        !finished,
        "server cleanup returned while an accepted worker still owned actual IO"
    );
    assert!(result.is_err(), "lost owner is not successful cleanup");
}
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn actual_http_response_discards_a_settled_sample_after_logout_or_project_change() {
    for project in [false, true] {
        let f = Http::new().await;
        let gate = AdoptionGate::new();
        *f.server.shared.agents.resources.adoption.lock().unwrap() = Some(gate.clone());
        let request = observing(&f);
        gate.entered().await;
        assert_eq!(f.server.shared.agents.resources.in_flight(), 0);
        if project {
            let source = f.server.shared.panes.source();
            let current = source.current().unwrap();
            let mut snapshot = current.snapshot().clone();
            snapshot.workspaces[0].project_dir = Some("/private-http-new-project".into());
            source
                .publish_fixture(
                    &current,
                    Arc::new(SessionDocument::new(snapshot).unwrap()),
                    &f.server.shared.clients,
                )
                .unwrap();
        } else {
            let logout = f
                .client
                .post(format!("{}/api/v1/logout", f.server.url()))
                .header("cookie", &f.cookie)
                .send()
                .await
                .unwrap();
            assert_eq!(logout.status(), StatusCode::OK);
        }
        gate.release();
        let (status, bytes) = request.await.unwrap();
        let value: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
        f.finish().await;
        if project {
            assert_eq!(status, StatusCode::CONFLICT);
            assert_eq!(value, serde_json::json!({"error":{"code":"agent_changed"}}));
        } else {
            assert_eq!(status, StatusCode::UNAUTHORIZED);
            assert_eq!(
                value,
                serde_json::json!({"error":{"code":"authentication_required"}})
            );
        }
    }
}
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn physical_worker_panic_has_a_fixed_http_failure_and_faults_the_owned_runtime() {
    let f = Http::new().await;
    let (gate, release) = Gate::new();
    gate.panic.store(true, Ordering::Release);
    f.server.shared.agents.resources.gate(gate.clone());
    let request = observing(&f);
    gate.entered().await;
    release.send(()).unwrap();
    let (status, bytes) = request.await.unwrap();
    let value: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    let fault = f.server.shared.clients.status();
    let root = f.root.clone();
    let outcome = f.server.shutdown().await;
    fs::remove_dir_all(root).unwrap();
    assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE);
    assert!(
        value == serde_json::json!({"error":{"code":"agent_cancelled"}})
            || value == serde_json::json!({"error":{"code":"agent_internal"}})
    );
    assert_eq!(fault, Status::Fault);
    assert!(outcome.is_err());
    assert!(!String::from_utf8_lossy(&bytes).contains("private observation worker panic"));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn local_owner_stop_after_actual_sample_cannot_publish_observed_while_external_watch_is_live()
{
    let f = Http::new().await;
    let gate = AdoptionGate::new();
    *f.server.shared.agents.resources.adoption.lock().unwrap() = Some(gate.clone());
    let request = observing(&f);
    gate.entered().await;
    assert_eq!(f.server.shared.agents.resources.in_flight(), 0);
    // This marks actual owner-local closing after tick, with no external stop/client fault.
    // The test-only OS signal delay ensures that kernel disappearance cannot mask this guard.
    f.server.shared.panes.internal_stop_for_test(f.pane).await;
    let running = f.server.shared.clients.status();
    gate.release();
    let (status, bytes) = request.await.unwrap();
    f.finish().await;
    assert_eq!(running, Status::Running);
    assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE);
    assert_eq!(
        serde_json::from_slice::<serde_json::Value>(&bytes).unwrap(),
        serde_json::json!({"error":{"code":"agent_cancelled"}})
    );
}
