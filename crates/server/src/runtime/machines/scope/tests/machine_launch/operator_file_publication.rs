use super::*;
use sodashitsu_protocol::pane_invocation::{Failure, Reply, Target, project_read};

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn file_publication_suppresses_complete_body_after_held_login_revocation() {
    check_file_publication(false, false).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn file_publication_suppresses_b_refusal_after_held_login_revocation() {
    check_file_publication(true, false).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn file_publication_closes_an_incomplete_line_after_held_login_revocation() {
    check_file_publication(false, true).await;
}

async fn check_file_publication(oversized: bool, partial: bool) {
    const PATH: &str = "publication.md";
    const B_TEXT: &str = "B-only publication fixture";
    let a = AgentHttpFixture::new().await;
    let (b, requests) = AgentHttpFixture::with_operator_requests().await;
    let body = if oversized {
        vec![b'x'; project_read::TEXT_BYTES + 1]
    } else {
        B_TEXT.as_bytes().to_vec()
    };
    fs::write(b.root.join("project").join(PATH), body).unwrap();
    install_engine(&a);
    let caller = caller(&a);
    let (mut screen, grant) = screen(&a, &caller).await;
    let (link, mut owner) = attach(&b).await;
    let services = a.server.shared.machines.get().unwrap();
    let pin = services
        .scopes
        .open(&caller, &Epoch::new(id()).unwrap(), link.clone())
        .await
        .unwrap();
    let operation = launch(&pin, b.workspace, &requests[0]["request_id"]);
    post(&a, grant.id(), &operation, StatusCode::ACCEPTED).await;
    let launched = outcome(&a, grant.id(), &operation).await;
    assert_eq!(launched["state"], "launched");
    let location = |key: &str| Id::parse(launched["location"][key].as_str().unwrap()).unwrap();
    let target = Target {
        pane_id: location("pane_id").as_uuid(),
        run_id: location("run_id").as_uuid(),
    };
    let reporter = prompt_reporter(&a, target.pane_id, target.run_id).await;
    screen.close(None).await.unwrap();
    let request = project_read::encode_request(PATH).unwrap();
    let (ack, body) = reporter.project_request(Some(&request)).await;
    assert_eq!(ack, Reply::Running(target));
    if oversized {
        assert_eq!(
            Reply::parse(&body),
            Some(Reply::Rejected(Failure::InvalidRequest))
        );
    } else {
        assert_eq!(
            project_read::parse_reply(PATH, &body).as_deref(),
            Some(B_TEXT)
        );
    }

    let (entered, release) = a
        .server
        .shared
        .operator_requests
        .pause_next_project_pane_publication(partial);
    let response = reporter.project_request(Some(&request));
    tokio::pin!(response);
    tokio::select! {
        result = &mut response => panic!("file response reached the pane before revocation: {result:?}"),
        pause = tokio::time::timeout(WAIT, entered) => pause.unwrap().unwrap(),
    }
    auth_command(
        &a.server.shared.auth,
        Command::Logout {
            session_id: caller.session(),
        },
    )
    .await
    .unwrap();
    release.send(()).unwrap();
    let (ack, body) = response.await;
    assert_eq!(ack, Reply::Running(target));
    if partial {
        assert_eq!(&body, b"{");
        assert!(Reply::parse(&body).is_none());
    } else {
        assert_eq!(
            Reply::parse(&body),
            Some(Reply::Rejected(Failure::StalePane))
        );
    }
    assert!(project_read::parse_reply(PATH, &body).is_none());
    link.stop();
    assert!(owner.wait().await.complete);
    a.finish().await;
    b.finish().await;
}
