use super::*;
use crate::runtime::panes::BindingScope;
use sodashitsu_protocol::agent_report::State;

async fn scope(f: &AgentHttpFixture) -> BindingScope {
    let shared = &f.server.shared;
    let target = shared
        .agents
        .bind(shared.agents.caller(f.secret()).unwrap(), f.target())
        .unwrap();
    shared.panes.binding_scope(target).await.unwrap()
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn current_report_proof_tracks_parent_transitions_independently_of_the_run() {
    let f = AgentHttpFixture::new().await;
    let shared = &f.server.shared;
    let secret = f.secret();
    let (address, mut request) = child_scope(&f.server, &secret, f.pane).await;
    let no_report = scope(&f).await;
    assert!(matches!(no_report.check_report(), Ok(State::Unreported)));
    request.operation = start(Engine::Claude, A_SESSION);
    assert_eq!(
        invoke(&address, &request).await,
        Reply::ReportAccepted(request.target)
    );
    assert!(matches!(
        no_report.check_report(),
        Err(agents::Failure::Changed)
    ));
    assert!(no_report.check_run().is_ok());

    let parent = scope(&f).await;
    for operation in [
        Invocation::AgentReport(Event::Start {
            engine: Engine::Claude,
            session: SessionId::parse(A_SESSION).unwrap(),
            source: Source::Resume,
        }),
        subagents::start_child(A_SESSION, "work_child", "Plan"),
        end(Engine::Claude, B_SESSION),
    ] {
        request.operation = operation;
        assert_eq!(
            invoke(&address, &request).await,
            Reply::ReportAccepted(request.target)
        );
        assert!(
            matches!(parent.check_report(), Ok(State::Reported { engine: ReportedEngine::Core(Engine::Claude), session, .. }) if session.as_str() == A_SESSION)
        );
    }
    request.operation = end(Engine::Claude, A_SESSION);
    assert_eq!(
        invoke(&address, &request).await,
        Reply::ReportAccepted(request.target)
    );
    assert!(matches!(
        parent.check_report(),
        Err(agents::Failure::Changed)
    ));
    let ended = scope(&f).await;
    assert!(matches!(ended.check_report(), Ok(State::Ended)));
    request.operation = start(Engine::Claude, A_SESSION);
    assert_eq!(
        invoke(&address, &request).await,
        Reply::ReportAccepted(request.target)
    );
    assert!(matches!(
        ended.check_report(),
        Err(agents::Failure::Changed)
    ));
    assert!(matches!(
        parent.check_report(),
        Err(agents::Failure::Changed)
    ));
    let resumed = scope(&f).await;
    request.operation = start(Engine::Codex, B_SESSION);
    assert_eq!(
        invoke(&address, &request).await,
        Reply::ReportAccepted(request.target)
    );
    assert!(matches!(
        resumed.check_report(),
        Err(agents::Failure::Changed)
    ));
    let current = scope(&f).await;
    assert!(matches!(
        current.check_report(),
        Ok(State::Reported {
            engine: ReportedEngine::Core(Engine::Codex),
            ..
        })
    ));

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
    assert!(matches!(current.check_run(), Err(agents::Failure::Changed)));
    shared
        .panes
        .call(secret.clone(), Operation::Start(f.pane))
        .await
        .unwrap();
    let old = shared
        .agents
        .bind(shared.agents.caller(secret).unwrap(), f.target())
        .unwrap();
    assert!(matches!(
        shared.panes.binding_scope(old).await,
        Err(agents::Failure::Changed)
    ));
    drop(lease);
    f.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn natural_exit_retires_run_proof_without_a_hub_status_refresh() {
    let f = AgentHttpFixture::new().await;
    let shared = &f.server.shared;
    let proof = scope(&f).await;
    assert!(proof.check_run().is_ok());
    let mut exit = shared.panes.exit_observer_for_test(f.pane).await;
    let secret = f.secret();
    let lease = shared
        .clients
        .register(&shared.auth, secret.clone())
        .unwrap();
    let grant = lease.grant(&shared.auth).unwrap();
    shared
        .panes
        .call(secret, Operation::Input(f.pane, f.run, grant, vec![4]))
        .await
        .unwrap();
    let reaped = tokio::time::timeout(Duration::from_secs(3), exit.wait())
        .await
        .unwrap()
        .unwrap();
    assert!(reaped.leader_reaped);
    tokio::time::timeout(Duration::from_secs(1), async {
        while proof.check_run().is_ok() {
            tokio::task::yield_now().await;
        }
    })
    .await
    .unwrap();
    assert!(matches!(proof.check_run(), Err(agents::Failure::Changed)));
    drop(lease);
    f.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn report_proof_is_not_transferable_and_is_revoked_at_logout() {
    let f = AgentHttpFixture::new().await;
    let other = AgentHttpFixture::new().await;
    let shared = &f.server.shared;
    let target = shared
        .agents
        .bind(shared.agents.caller(f.secret()).unwrap(), f.target())
        .unwrap();
    assert!(matches!(
        other.server.shared.panes.binding_scope(target).await,
        Err(agents::Failure::Unauthorized)
    ));
    let proof = scope(&f).await;
    let logout = f
        .client
        .post(format!("{}/api/v1/logout", f.server.url()))
        .header("cookie", &f.cookie)
        .send()
        .await
        .unwrap();
    assert_eq!(logout.status(), StatusCode::OK);
    assert!(matches!(
        proof.check_report(),
        Err(agents::Failure::Unauthorized)
    ));
    assert!(matches!(
        proof.check_run(),
        Err(agents::Failure::Unauthorized)
    ));
    other.finish().await;
    f.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn graph_delivery_binding_rejects_local_session_authority() {
    let f = AgentHttpFixture::new().await;
    let shared = &f.server.shared;
    let target = shared
        .agents
        .bind(shared.agents.caller(f.secret()).unwrap(), f.target())
        .unwrap();
    assert!(shared.panes.binding_scope(target.clone()).await.is_ok());
    assert!(matches!(
        shared.panes.graph_delivery_binding_scope(target).await,
        Err(agents::Failure::Unauthorized)
    ));
    f.finish().await;
}
