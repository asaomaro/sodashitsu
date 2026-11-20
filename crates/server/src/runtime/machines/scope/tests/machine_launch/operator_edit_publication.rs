use super::{operator_file_publication::after_revocation, *};
use sodashitsu_protocol::pane_invocation::{Failure, Operation, Reply, Target};
use sodashitsu_workspace_files::{Text, pane_edit};

const FILE: &str = "task.md";
const ORIGINAL: &str = "B-only editable text";
const UPDATED: &str = "B-only committed change";

enum Boundary {
    BeforeSend,
    BeforeReply,
    PartialReply,
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn edit_publication_retains_known_unsent_save_after_held_login_revocation() {
    check_edit_publication(Operation::ProjectEditSave, Boundary::BeforeSend).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn edit_publication_suppresses_read_after_held_login_revocation() {
    check_edit_publication(Operation::ProjectEditRead, Boundary::BeforeReply).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn edit_publication_suppresses_status_after_held_login_revocation() {
    check_edit_publication(Operation::ProjectEditStatus, Boundary::BeforeReply).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn edit_publication_reports_unknown_save_after_held_login_revocation() {
    check_edit_publication(Operation::ProjectEditSave, Boundary::BeforeReply).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn edit_publication_closes_partial_save_after_held_login_revocation() {
    check_edit_publication(Operation::ProjectEditSave, Boundary::PartialReply).await;
}

async fn check_edit_publication(operation: Operation, boundary: Boundary) {
    let a = AgentHttpFixture::new().await;
    let (b, requests) = AgentHttpFixture::with_operator_requests().await;
    let file = b.root.join("project").join(FILE);
    fs::write(&file, ORIGINAL).unwrap();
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
    let launch = launch(&pin, b.workspace, &requests[0]["request_id"]);
    post(&a, grant.id(), &launch, StatusCode::ACCEPTED).await;
    let launched = outcome(&a, grant.id(), &launch).await;
    assert_eq!(launched["state"], "launched");
    let location = |key| Uuid::parse_str(launched["location"][key].as_str().unwrap()).unwrap();
    let target = Target {
        pane_id: location("pane_id"),
        run_id: location("run_id"),
    };
    let reporter = prompt_reporter(&a, target.pane_id, target.run_id).await;
    screen.close(None).await.unwrap();
    let path = pane_edit::path(FILE).unwrap();
    let read = pane_edit::Request::Read(path.clone());
    let (ack, body) = reporter
        .project_exchange(Operation::ProjectEditRead, Some(&read.encode().unwrap()))
        .await;
    assert_eq!(ack, Reply::Running(target));
    let Some(pane_edit::Reply::Read {
        document_id: Some(document_id),
        version,
        text,
        ..
    }) = pane_edit::Reply::parse_for(&read, &body)
    else {
        panic!("authorized pane did not receive the editable B file");
    };
    assert_eq!(text.as_str(), ORIGINAL);
    let status = pane_edit::Request::Status {
        path: path.clone(),
        document_id,
    };
    let save = pane_edit::Request::Save {
        path,
        document_id,
        version,
        text: Text::parse(UPDATED).unwrap(),
    };
    let saving = matches!(operation, Operation::ProjectEditSave);
    let query = match operation {
        Operation::ProjectEditRead => &read,
        Operation::ProjectEditStatus => &status,
        Operation::ProjectEditSave => &save,
        _ => unreachable!("edit publication operation"),
    };
    let body = query.encode().unwrap();
    if matches!(boundary, Boundary::BeforeSend) {
        let (entered, release) = services.relay.pause_next_before_send();
        let pending = reporter.project_exchange(operation, Some(&body));
        tokio::pin!(pending);
        tokio::select! {
            result = &mut pending => panic!("save completed before the physical send fence: {result:?}"),
            reached = tokio::time::timeout(WAIT, entered) => reached.unwrap().unwrap(),
        }
        auth_command(
            &a.server.shared.auth,
            Command::Logout {
                session_id: caller.session(),
            },
        )
        .await
        .unwrap();
        let (ack, response) = pending.await;
        let _ = release.send(());
        assert_eq!(ack, Reply::Running(target));
        assert_eq!(
            Reply::parse(&response),
            Some(Reply::Rejected(Failure::Unauthorized))
        );
        assert_eq!(fs::read_to_string(&file).unwrap(), ORIGINAL);
        link.stop();
        assert!(owner.wait().await.complete);
        a.finish().await;
        b.finish().await;
        return;
    }
    let partial = matches!(boundary, Boundary::PartialReply);
    let (ack, response) = after_revocation(
        &a,
        &caller,
        partial,
        reporter.project_exchange(operation, Some(&body)),
    )
    .await;
    assert_eq!(ack, Reply::Running(target));
    if partial {
        assert_eq!(response, b"{");
    } else {
        let reason = if saving {
            Failure::OutcomeUnknown
        } else {
            Failure::StalePane
        };
        assert_eq!(Reply::parse(&response), Some(Reply::Rejected(reason)));
    }
    assert!(pane_edit::Reply::parse_for(query, &response).is_none());
    let expected = if saving { UPDATED } else { ORIGINAL };
    tokio::time::timeout(WAIT, async {
        while fs::read_to_string(&file).unwrap() != expected {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    })
    .await
    .unwrap();
    let (ack, response) = reporter
        .project_exchange(Operation::ProjectEditStatus, None)
        .await;
    assert_eq!(ack, Reply::Rejected(Failure::StalePane));
    assert!(response.is_empty());

    link.stop();
    assert!(owner.wait().await.complete);
    a.finish().await;
    b.finish().await;
}
