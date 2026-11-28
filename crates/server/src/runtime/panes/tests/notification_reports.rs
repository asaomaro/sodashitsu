use super::*;
use crate::{auth::Secret, runtime::panes::NotificationRequest};
use sodashitsu_protocol::notifications::{Kind, Target};
use std::time::{Duration, Instant};
use tokio::net::unix::SocketAddr;

fn activity(session: &str, state: InputActivity) -> Invocation {
    Invocation::AgentReport(Event::InputActivity {
        engine: Engine::Claude,
        session: SessionId::parse(session).unwrap(),
        state,
    })
}

async fn report(address: &SocketAddr, request: &mut Request, operation: Invocation) {
    request.operation = operation;
    assert_eq!(
        invoke(address, request).await,
        Reply::ReportAccepted(request.target)
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn notification_hub_attests_only_the_current_pty_waiting_event() {
    let f = AgentHttpFixture::new().await;
    let shared = &f.server.shared;
    let secret = f.secret();
    let lease = shared
        .clients
        .register(&shared.auth, secret.clone())
        .unwrap();
    let connection = lease.grant(&shared.auth).unwrap();
    let target = Target {
        workspace_id: f.workspace,
        pane_id: f.pane,
        run_id: f.run,
    };
    let qualify = |target, expected, session| {
        let request = NotificationRequest {
            target,
            connection: connection.clone(),
            session,
            actor: None,
            expected,
            deadline: Instant::now() + Duration::from_secs(3),
            admission: std::sync::Arc::default(),
        };
        async move {
            shared.panes.notification(request).await.map(|view| {
                assert_eq!(
                    view.owner.as_ref().and_then(|owner| owner.current()),
                    view.notice
                );
                view.notice
            })
        }
    };
    let observe = |target, expected| qualify(target, expected, secret.clone());
    let (address, mut request) = child_scope(&f.server, &secret, f.pane).await;
    assert_eq!(observe(target, None).await, Ok(None));
    report(&address, &mut request, start(Engine::Claude, A_SESSION)).await;
    let waiting = |session| activity(session, InputActivity::Waiting);
    report(&address, &mut request, waiting(A_SESSION)).await;
    let first = observe(target, None).await.unwrap().unwrap();
    assert_eq!(first.kind, Kind::Waiting);
    report(&address, &mut request, waiting(A_SESSION)).await;
    assert_eq!(
        observe(target, Some(first.notice_id)).await,
        Ok(Some(first))
    );

    request.operation = waiting(B_SESSION);
    assert_eq!(
        invoke(&address, &request).await,
        Reply::Rejected(Failure::StalePane)
    );
    report(&address, &mut request, end(Engine::Claude, B_SESSION)).await;
    assert_eq!(observe(target, None).await, Ok(Some(first)));
    assert_eq!(
        qualify(target, Some(first.notice_id), Secret::from_bytes([3; 32])).await,
        Err(agents::Failure::Unauthorized)
    );
    let peer = shared
        .panes
        .call(
            secret.clone(),
            Operation::Create {
                cwd: f.root.to_str().unwrap().to_owned(),
                shell: "/bin/cat".to_owned(),
            },
        )
        .await
        .unwrap();
    let pane_id = serde_json::from_value(peer["pane_id"].clone()).unwrap();
    let (_, peer_request) = child_scope(&f.server, &secret, pane_id).await;
    let peer = Target {
        workspace_id: serde_json::from_value(peer["workspace_id"].clone()).unwrap(),
        pane_id,
        run_id: peer_request.target.run_id,
    };
    assert_eq!(observe(peer, None).await, Ok(None));
    assert_eq!(
        observe(peer, Some(first.notice_id)).await,
        Err(agents::Failure::NotFound)
    );
    assert_eq!(
        observe(target, Some(Uuid::new_v4())).await,
        Err(agents::Failure::NotFound)
    );

    assert_eq!(
        shared
            .panes
            .call(
                secret.clone(),
                Operation::Input(f.pane, f.run, connection.clone(), b"\n".to_vec())
            )
            .await
            .unwrap()["accepted_bytes"],
        1
    );
    assert_eq!(observe(target, None).await, Ok(None));
    assert_eq!(
        observe(target, Some(first.notice_id)).await,
        Err(agents::Failure::NotFound)
    );
    report(&address, &mut request, waiting(A_SESSION)).await;
    let second = observe(target, None).await.unwrap().unwrap();
    assert_ne!(first.notice_id, second.notice_id);

    report(&address, &mut request, start(Engine::Claude, B_SESSION)).await;
    assert_eq!(observe(target, None).await, Ok(None));
    report(&address, &mut request, waiting(B_SESSION)).await;
    let third = observe(target, None).await.unwrap().unwrap();
    assert_ne!(second.notice_id, third.notice_id);
    report(
        &address,
        &mut request,
        activity(B_SESSION, InputActivity::Resumed),
    )
    .await;
    assert_eq!(observe(target, None).await, Ok(None));

    report(&address, &mut request, waiting(B_SESSION)).await;
    let before_stop = observe(target, None).await.unwrap().unwrap();
    assert_ne!(before_stop.notice_id, third.notice_id);

    shared
        .panes
        .call(
            secret.clone(),
            Operation::Stop(f.pane, f.run, connection.clone()),
        )
        .await
        .unwrap();
    assert_eq!(observe(target, None).await, Err(agents::Failure::Changed));
    shared
        .panes
        .call(secret.clone(), Operation::Start(f.pane))
        .await
        .unwrap();
    let (address, mut request) = child_scope(&f.server, &secret, f.pane).await;
    let next = Target {
        run_id: request.target.run_id,
        ..target
    };
    assert_ne!(target.run_id, next.run_id);
    assert_eq!(observe(next, None).await, Ok(None));
    assert_eq!(
        observe(next, Some(before_stop.notice_id)).await,
        Err(agents::Failure::NotFound)
    );
    report(&address, &mut request, start(Engine::Claude, B_SESSION)).await;
    report(&address, &mut request, waiting(B_SESSION)).await;
    assert_ne!(
        observe(next, None).await.unwrap().unwrap().notice_id,
        before_stop.notice_id
    );
    drop(lease);
    assert_eq!(
        observe(next, None).await,
        Err(agents::Failure::Unauthorized)
    );
    f.finish().await;
}
