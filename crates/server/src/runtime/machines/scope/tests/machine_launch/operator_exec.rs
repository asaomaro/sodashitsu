use super::*;
use crate::runtime::machines::proxy::OperatorFailure;
use sodashitsu_protocol::pane_invocation::{Failure, Reply, Target as PaneTarget};
use sodashitsu_tasks::machine_operator::{Claim, project_edit, project_exec as wire};
use sodashitsu_workspace_files::{Id as ExecId, RelativePath, pane_exec as local};

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn actual_operator_exec_fences_submission_recovery_and_pane_publication() {
    exercise_operator_exec_publication(false).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn actual_operator_exec_withholds_b_refusal_after_physical_disconnect() {
    exercise_operator_exec_publication(true).await;
}

async fn exercise_operator_exec_publication(disconnect: bool) {
    let a = AgentHttpFixture::new().await;
    let (b, requests) = AgentHttpFixture::with_operator_requests().await;
    let started = b.root.join("project/invocations");
    install_engine(&a);
    let caller = caller(&a);
    let (mut socket, grant) = screen(&a, &caller).await;
    let (link, mut owner) = attach(&b).await;
    let services = a.server.shared.machines.get().unwrap();
    let pin = services
        .scopes
        .open(&caller, &Epoch::new(id()).unwrap(), link.clone())
        .await
        .unwrap();
    let launch = launch(&pin, b.workspace, &requests[0]["request_id"]);
    post(&a, grant.id(), &launch, StatusCode::ACCEPTED).await;
    let launched = outcome(&a, grant.id(), &launch).await;
    assert_eq!(launched["state"], "launched");
    let location = |key: &str| Id::parse(launched["location"][key].as_str().unwrap()).unwrap();
    let pane = location("pane_id");
    let run_id = location("run_id");
    let target = PaneTarget {
        pane_id: pane.as_uuid(),
        run_id: run_id.as_uuid(),
    };
    let run = a
        .server
        .shared
        .panes
        .operator_binding_run(sodashitsu_tasks::operator::Location {
            workspace: location("workspace_id"),
            tab: location("tab_id"),
            pane,
            run: run_id,
        })
        .await
        .unwrap();
    relay_reply_must_match_the_execution_id(&a, &caller, Arc::new(run)).await;
    let reporter = prompt_reporter(&a, target.pane_id, target.run_id).await;
    let normal = prompt_reporter(&a, a.pane, a.run).await;
    for kind in [local::Kind::Start, local::Kind::Status, local::Kind::Cancel] {
        let (ack, body) = normal.project_exchange(kind.operation(), None).await;
        assert_eq!(ack, Reply::Rejected(Failure::StalePane));
        assert!(body.is_empty());
    }

    let id = ExecId::parse(&id().to_string()).unwrap();
    let start = local::Request {
        expected_input: None,
        exec_id: id,
        operation: local::Operation::Start {
            command: local::CommandText::new(
                "printf x >> invocations; printf B-exact-output; exit 19".into(),
            )
            .unwrap(),
            directory: RelativePath::parse("").unwrap(),
            timeout: local::Timeout::from_millis(5_000).unwrap(),
        },
    };
    let status = local::Request {
        expected_input: None,
        exec_id: id,
        operation: local::Operation::Status,
    };
    let start_body = start.encode().unwrap();
    let status_body = status.encode().unwrap();
    let broker = &a.server.shared.operator_requests;
    let access = broker.project_access(target).unwrap();
    {
        let (before, release) = services.relay.pause_next_before_send();
        let cutoff = tokio::time::Instant::now() + Duration::from_millis(650);
        let unsent = access.exec(broker, &start, cutoff);
        tokio::pin!(unsent);
        tokio::select! {
            _ = &mut unsent => panic!("start passed the unsent gate"),
            observed = tokio::time::timeout(WAIT, before) => observed.unwrap().unwrap(),
        }
        tokio::time::sleep_until(cutoff).await;
        release.send(()).unwrap();
        assert!(matches!(
            unsent.await,
            Err(OperatorFailure::Before(Error::Unavailable))
        ));
    }
    let (ack, body) = reporter
        .project_exchange(local::Kind::Status.operation(), Some(&status_body))
        .await;
    assert_eq!(ack, Reply::Running(target));
    assert!(status.parse_reply(&body) == Some(local::Reply::Rejected(Failure::NotFound)));
    assert!(!started.exists());

    {
        let (accepted, release) = b
            .server
            .shared
            .extensions
            .tasks()
            .unwrap()
            .pause_next_exec_publication();
        let cutoff = tokio::time::Instant::now() + Duration::from_millis(1_200);
        let lost = access.exec(broker, &start, cutoff);
        tokio::pin!(lost);
        tokio::select! {
            _ = &mut lost => panic!("start completed before B held its receipt"),
            observed = tokio::time::timeout(WAIT, accepted) => observed.unwrap().unwrap(),
        }
        tokio::time::timeout(WAIT, async {
            while !started.is_file() {
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
        })
        .await
        .unwrap();
        assert!(matches!(lost.await, Err(OperatorFailure::Unconfirmed)));
        let _ = release.send(());
    }
    drop(access);

    socket.close(None).await.unwrap();
    tokio::time::timeout(WAIT, async {
        loop {
            let (ack, body) = reporter
                .project_exchange(local::Kind::Status.operation(), Some(&status_body))
                .await;
            assert_eq!(ack, Reply::Running(target));
            match status.parse_reply(&body) {
                Some(local::Reply::State(local::State::Exited { code: 19, output })) => {
                    assert_eq!(output.stdout, "B-exact-output");
                    break;
                }
                Some(local::Reply::State(local::State::Accepted))
                | Some(local::Reply::Rejected(
                    Failure::Busy | Failure::Unavailable | Failure::OutcomeUnknown,
                )) => {}
                _ => panic!("missing the original B receipt"),
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .unwrap();
    assert_eq!(fs::read(&started).unwrap(), b"x");

    let (retiring, finish_retirement) = services.relay.pause_next_retirement();
    let access = broker.project_access(target).unwrap();
    access
        .exec(broker, &status, tokio::time::Instant::now() + WAIT)
        .await
        .unwrap();
    drop(access);
    tokio::time::timeout(WAIT, retiring).await.unwrap().unwrap();
    let second = broker.project_access(target).unwrap();
    assert!(matches!(broker.project_access(target), Err(Error::Busy)));
    finish_retirement.send(()).unwrap();
    tokio::time::timeout(WAIT, async {
        loop {
            match broker.project_access(target) {
                Ok(_) => break,
                Err(Error::Busy) => tokio::time::sleep(Duration::from_millis(10)).await,
                Err(error) => panic!("failed to recover the physical slot: {error:?}"),
            }
        }
    })
    .await
    .unwrap();
    drop(second);

    let status = if disconnect {
        local::Request {
            expected_input: None,
            exec_id: ExecId::parse(&super::id().to_string()).unwrap(),
            operation: local::Operation::Status,
        }
    } else {
        status
    };
    let status_body = status.encode().unwrap();
    if disconnect {
        let (ack, body) = reporter
            .project_exchange(local::Kind::Status.operation(), Some(&status_body))
            .await;
        assert_eq!(ack, Reply::Running(target));
        assert!(matches!(
            status.parse_reply(&body),
            Some(local::Reply::Rejected(Failure::NotFound))
        ));
    }
    let (encoded, release) = broker.pause_next_project_pane_publication(false);
    let response = reporter.project_exchange(local::Kind::Status.operation(), Some(&status_body));
    tokio::pin!(response);
    tokio::select! {
        _ = &mut response => panic!("B output reached A before the test could revoke the held login"),
        observed = tokio::time::timeout(WAIT, encoded) => observed.unwrap().unwrap(),
    }
    if disconnect {
        link.stop();
        assert!(owner.wait().await.complete);
    } else {
        auth_command(
            &a.server.shared.auth,
            Command::Logout {
                session_id: caller.session(),
            },
        )
        .await
        .unwrap();
    }
    release.send(()).unwrap();
    let (ack, body) = response.await;
    assert_eq!(ack, Reply::Running(target));
    assert!(status.parse_reply(&body) == Some(local::Reply::Rejected(Failure::OutcomeUnknown)));
    assert!(!String::from_utf8_lossy(&body).contains("B-exact-output"));
    let (ack, body) = reporter
        .project_exchange(local::Kind::Start.operation(), Some(&start_body))
        .await;
    assert!(matches!(
        ack,
        Reply::Rejected(Failure::StalePane | Failure::Unauthorized)
    ));
    assert!(body.is_empty());
    assert_eq!(fs::read(&started).unwrap(), b"x");

    link.stop();
    assert!(owner.wait().await.complete);
    a.finish().await;
    b.finish().await;
}

async fn relay_reply_must_match_the_execution_id(
    a: &AgentHttpFixture,
    caller: &CallerGrant,
    run: Arc<crate::runtime::panes::BindingRun>,
) {
    use sodashitsu_machines::control::OPERATOR_REQUESTS_CAPABILITY;
    let service = a.server.shared.machines.get().unwrap();
    for matching in [true, false] {
        let ((link, mut owner, mut remote), _) = raw_with_capabilities(
            id(),
            vec![
                "workspace-v1".into(),
                "terminal-v1".into(),
                OPERATOR_REQUESTS_CAPABILITY.into(),
            ],
            |socket| Box::new(socket),
        );
        let epoch = Epoch::new(id()).unwrap();
        let (pin, realm) = tokio::join!(
            service.scopes.open(caller, &epoch, link.clone()),
            remote.ready(60_000)
        );
        let pin = pin.unwrap();
        let next_id = || Id::parse(&id().to_string()).unwrap();
        let scope = project_edit::Scope {
            workspace_id: next_id(),
            request_id: next_id(),
            run_id: next_id(),
        };
        let exec_id = next_id();
        let request = wire::Request {
            expected_input: None,
            scope,
            exec_id,
            claim: Claim::new([88; 32]).unwrap(),
            operation: wire::Operation::Status,
        };
        let expected = request.encode().unwrap();
        let reply = json!({
            "workspace_id":scope.workspace_id, "request_id":scope.request_id, "run_id":scope.run_id,
            "exec_id": if matching { exec_id } else { next_id() }, "result":{"status":"accepted"},
        })
        .to_string();
        let slot = Arc::new(tokio::sync::Semaphore::new(1))
            .try_acquire_owned()
            .unwrap();
        let exchange = service.relay.operator_project_exec(
            &pin,
            caller,
            request,
            Arc::new(slot),
            tokio::time::Instant::now() + WAIT,
            Arc::clone(&run),
        );
        let respond = respond_to_project_git_request(
            &mut remote,
            realm,
            wire::Kind::Status.path(),
            &expected,
            &reply,
        );
        let (result, ()) = tokio::join!(exchange, respond);
        if matching {
            assert!(matches!(result.unwrap().result, wire::State::Accepted));
        } else {
            assert!(matches!(result, Err(OperatorFailure::Unconfirmed)));
        }
        link.stop();
        assert!(owner.wait().await.complete);
    }
}
