use super::{operator_file_publication::after_revocation, *};
use sodashitsu_protocol::pane_invocation::{Failure, Operation, Reply, Target};
use sodashitsu_workspace_files::pane_git_status;
use std::{ffi::OsStr, os::unix::ffi::OsStrExt, process::Command};

enum Publication {
    Data,
    Refusal,
    Partial,
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn git_publication_suppresses_data_after_held_login_revocation() {
    check_git_status_publication(Publication::Data).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn git_publication_suppresses_b_refusal_after_held_login_revocation() {
    check_git_status_publication(Publication::Refusal).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn git_publication_does_not_append_to_a_partial_reply_after_held_login_revocation() {
    check_git_status_publication(Publication::Partial).await;
}

async fn check_git_status_publication(publication: Publication) {
    let a = AgentHttpFixture::new().await;
    let (b, requests) = AgentHttpFixture::with_operator_requests().await;
    let project = b.root.join("project");
    let git = Command::new("/usr/bin/git")
        .args(["init", "-q"])
        .current_dir(&project)
        .env_clear()
        .env("HOME", &b.root)
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .output()
        .unwrap();
    assert!(git.status.success());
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
    let location = |key| Uuid::parse_str(launched["location"][key].as_str().unwrap()).unwrap();
    let target = Target {
        pane_id: location("pane_id"),
        run_id: location("run_id"),
    };
    let reporter = prompt_reporter(&a, target.pane_id, target.run_id).await;
    screen.close(None).await.unwrap();
    let observe =
        || reporter.project_exchange(Operation::ProjectGitStatus, Some(pane_git_status::REQUEST));
    let (ack, body) = observe().await;
    assert_eq!(ack, Reply::Running(target));
    assert_eq!(
        pane_git_status::parse_reply(&body).unwrap().to_value(),
        json!({"status":"changes","files":[{"path":"task.md","status":"??"}]}),
    );
    if matches!(publication, Publication::Refusal) {
        // Git gives the actual untracked filename in its NUL-delimited status.
        // The B-side parser refuses a project filename that is not UTF-8.
        fs::write(project.join(OsStr::from_bytes(b"not-utf8-\xff")), "").unwrap();
        let (ack, body) = observe().await;
        assert_eq!(ack, Reply::Running(target));
        assert!(
            matches!(
                Reply::parse(&body),
                Some(Reply::Rejected(Failure::Unavailable))
            ),
            "expected the project status refusal, got {:?}",
            Reply::parse(&body)
        );
    }
    let partial = matches!(publication, Publication::Partial);
    let (ack, body) = after_revocation(&a, &caller, partial, observe()).await;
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
    assert!(pane_git_status::parse_reply(&body).is_none());
    link.stop();
    assert!(owner.wait().await.complete);
    a.finish().await;
    b.finish().await;
}
