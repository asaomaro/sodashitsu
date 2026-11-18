use super::*;
use crate::runtime::{Error, caller::CallerGrant, work_binding::Broker};
use sodashitsu_domain::SessionDocument;
use sodashitsu_protocol::work_binding::{Action, Request as WorkRequest, Scope, Status};
use std::os::unix::fs::MetadataExt;
use std::{
    fs,
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
    sync::Arc,
};
use uuid::Uuid;

fn caller(f: &AgentHttpFixture) -> CallerGrant {
    f.server.shared.agents.caller(f.secret()).unwrap()
}

fn input(f: &AgentHttpFixture, action: Action) -> WorkRequest {
    WorkRequest {
        scope: Scope {
            workspace_id: f.workspace,
            pane_id: f.pane,
            run_id: f.run,
        },
        action,
    }
}

fn set(f: &AgentHttpFixture, target: Uuid, expected_revision: Option<Uuid>) -> WorkRequest {
    input(
        f,
        Action::Set {
            target_workspace_id: target,
            expected_revision,
        },
    )
}

pub(super) fn assign_project(f: &AgentHttpFixture, workspace: Uuid, project: Option<&Path>) {
    let shared = &f.server.shared;
    let source = shared.panes.source();
    let expected = source.current().unwrap();
    let mut snapshot = expected.snapshot().clone();
    snapshot
        .workspaces
        .iter_mut()
        .find(|value| value.id == workspace)
        .unwrap()
        .project_dir = project.map(|project| project.to_str().unwrap().to_owned());
    let candidate = Arc::new(SessionDocument::new(snapshot).unwrap());
    source
        .publish_fixture(&expected, candidate, &shared.clients)
        .unwrap();
}

pub(super) async fn target_project(f: &AgentHttpFixture) -> (Uuid, PathBuf) {
    let path = f.root.join("target-project");
    fs::create_dir(&path).unwrap();
    let probe = path.clone();
    let check = f
        .server
        .shared
        .files
        .pool
        .start(Duration::from_secs(2), move |context| {
            Ok(sodashitsu_workspace_files::project_instance(
                context, &probe,
            ))
        })
        .unwrap();
    assert!(
        matches!(
            check.wait().await,
            sodashitsu_persist::operation::Outcome::Finished(Ok(Ok(_)))
        ),
        "set TMPDIR to a filesystem that provides Linux directory file handles"
    );
    let workspace = f
        .server
        .shared
        .panes
        .call(
            f.secret(),
            Operation::Create {
                cwd: f.root.to_str().unwrap().into(),
                shell: "/bin/cat".into(),
            },
        )
        .await
        .unwrap();
    let workspace = serde_json::from_value(workspace["workspace_id"].clone()).unwrap();
    assign_project(f, workspace, Some(&path));
    (workspace, path)
}

pub(super) async fn report(f: &AgentHttpFixture, operation: Invocation) {
    let (address, mut request) = child_scope(&f.server, &f.secret(), f.pane).await;
    request.operation = operation;
    assert_eq!(
        invoke(&address, &request).await,
        Reply::ReportAccepted(request.target)
    );
}

fn revision(status: Status, target: Uuid) -> Uuid {
    let Status::Bound {
        target_workspace_id,
        revision,
    } = status
    else {
        panic!("binding was not active");
    };
    assert_eq!(target_workspace_id, target);
    revision
}

fn submit(
    broker: &Arc<Broker>,
    caller: CallerGrant,
    request: WorkRequest,
) -> tokio::task::JoinHandle<Result<Status>> {
    let owner = broker.clone();
    tokio::spawn(async move { owner.execute(caller, request).await })
}

async fn entered(wait: tokio::sync::oneshot::Receiver<()>) {
    tokio::time::timeout(Duration::from_secs(2), wait)
        .await
        .unwrap()
        .unwrap();
}

async fn until_in_flight(broker: &Broker, expected: usize) {
    tokio::time::timeout(Duration::from_secs(2), async {
        while broker.in_flight_for_test() != expected {
            tokio::task::yield_now().await;
        }
    })
    .await
    .unwrap();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 3)]
async fn work_binding_store_pins_project_and_allows_explicit_revision_checked_rebinding() {
    let f = AgentHttpFixture::new().await;
    let broker = &f.server.shared.work_binding;
    let (target, project) = target_project(&f).await;
    let read = input(&f, Action::Read);
    let file = f.config.state_dir.join("work-bindings.json");
    let grant = caller(&f);
    assert_eq!(
        broker.execute(grant.clone(), read).await,
        Ok(Status::Unbound)
    );
    assert!(!file.exists());
    assert_eq!(
        broker.execute(grant.clone(), set(&f, target, None)).await,
        Err(Error::Conflict)
    );
    assert!(!file.exists());
    report(&f, start(Engine::Claude, A_SESSION)).await;
    let first = revision(
        broker
            .execute(grant.clone(), set(&f, target, None))
            .await
            .unwrap(),
        target,
    );
    fs::write(project.join("notes.txt"), "more project content").unwrap();
    assert_eq!(
        fs::metadata(&file).unwrap().permissions().mode() & 0o777,
        0o600
    );
    assert_eq!(
        revision(broker.execute(grant.clone(), read).await.unwrap(), target),
        first
    );
    assign_project(&f, target, None);
    assert_eq!(
        broker.execute(grant.clone(), read).await,
        Ok(Status::Stale { revision: first })
    );
    assign_project(&f, target, Some(&project));
    assert_eq!(
        revision(broker.execute(grant.clone(), read).await.unwrap(), target),
        first
    );
    fs::rename(&project, f.root.join("old-project")).unwrap();
    fs::create_dir(&project).unwrap();
    assert_eq!(
        broker.execute(grant.clone(), read).await,
        Ok(Status::Stale { revision: first })
    );
    let second = revision(
        broker
            .execute(grant.clone(), set(&f, target, Some(first)))
            .await
            .unwrap(),
        target,
    );
    assert_ne!(first, second);
    assert_eq!(
        broker
            .execute(
                grant.clone(),
                input(
                    &f,
                    Action::Clear {
                        expected_revision: first
                    }
                )
            )
            .await,
        Err(Error::Conflict)
    );
    report(&f, end(Engine::Claude, A_SESSION)).await;
    assert_eq!(
        broker.execute(grant.clone(), read).await,
        Ok(Status::Ended { revision: second })
    );
    assert_eq!(
        broker
            .execute(
                grant.clone(),
                input(
                    &f,
                    Action::Clear {
                        expected_revision: second
                    }
                )
            )
            .await,
        Ok(Status::Unbound)
    );
    assert_eq!(broker.execute(grant, read).await, Ok(Status::Unbound));
    f.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 3)]
async fn work_binding_serializes_cas_and_refuses_tampered_state_without_repair() {
    let f = AgentHttpFixture::new().await;
    let broker = &f.server.shared.work_binding;
    let (target, _) = target_project(&f).await;
    let file = f.config.state_dir.join("work-bindings.json");
    report(&f, start(Engine::Claude, A_SESSION)).await;
    let grant = caller(&f);
    let request = set(&f, target, None);
    let (first, second) = tokio::join!(
        broker.execute(grant.clone(), request),
        broker.execute(grant.clone(), request)
    );
    let winner = match (first, second) {
        (Ok(status), Err(Error::Conflict)) | (Err(Error::Conflict), Ok(status)) => {
            revision(status, target)
        }
        states => panic!("expected one save: {states:?}"),
    };
    let expected = fs::read(&file).unwrap();
    let alias = f.root.join("hard-link");
    fs::hard_link(&file, &alias).unwrap();
    assert_eq!(
        broker.execute(grant.clone(), input(&f, Action::Read)).await,
        Err(Error::Persistence)
    );
    assert_eq!(
        broker
            .execute(grant.clone(), set(&f, target, Some(winner)))
            .await,
        Err(Error::Persistence)
    );
    assert_eq!(fs::read(&alias).unwrap(), expected);
    fs::remove_file(alias).unwrap();

    let corrupt = b"{\"version\":2,\"bindings\":[]}";
    fs::write(&file, corrupt).unwrap();
    assert_eq!(
        broker.execute(grant.clone(), input(&f, Action::Read)).await,
        Err(Error::Persistence)
    );
    assert_eq!(
        broker
            .execute(grant.clone(), set(&f, target, Some(winner)))
            .await,
        Err(Error::Persistence)
    );
    assert_eq!(fs::read(&file).unwrap(), corrupt);
    fs::write(&file, expected).unwrap();
    assert_eq!(
        revision(
            broker
                .execute(grant, input(&f, Action::Read))
                .await
                .unwrap(),
            target
        ),
        winner
    );
    f.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 3)]
async fn work_binding_rechecks_authority_and_physical_project_at_actual_commit() {
    let f = AgentHttpFixture::new().await;
    let broker = &f.server.shared.work_binding;
    let (target, project) = target_project(&f).await;
    report(&f, start(Engine::Claude, A_SESSION)).await;
    let grant = caller(&f);
    let file = f.config.state_dir.join("work-bindings.json");
    let (wait, resume) = broker.pause_commit_for_test(false);
    let worker = submit(broker, grant.clone(), set(&f, target, None));
    entered(wait).await;
    fs::rename(&project, f.root.join("before-commit")).unwrap();
    fs::create_dir(&project).unwrap();
    resume.send(()).unwrap();
    assert_eq!(worker.await.unwrap(), Err(Error::Conflict));
    assert!(!file.exists());

    let (wait, resume) = broker.pause_commit_for_test(false);
    let worker = submit(broker, grant.clone(), set(&f, target, None));
    entered(wait).await;
    assign_project(&f, target, None);
    assign_project(&f, target, Some(&project));
    resume.send(()).unwrap();
    assert_eq!(worker.await.unwrap(), Err(Error::Conflict));
    assert!(!file.exists());

    let (wait, resume) = broker.pause_commit_for_test(false);
    let worker = submit(broker, grant.clone(), set(&f, target, None));
    entered(wait).await;
    report(&f, start(Engine::Codex, B_SESSION)).await; // The Hub/other operations remain usable while blocked.
    resume.send(()).unwrap();
    assert_eq!(worker.await.unwrap(), Err(Error::Conflict));
    assert!(!file.exists());

    let (wait, resume) = broker.pause_commit_for_test(false);
    let worker = submit(broker, grant, set(&f, target, None));
    entered(wait).await;
    let logout = f
        .client
        .post(format!("{}/api/v1/logout", f.server.url()))
        .header("cookie", &f.cookie)
        .send()
        .await
        .unwrap();
    assert_eq!(logout.status(), StatusCode::OK);
    resume.send(()).unwrap();
    assert_eq!(worker.await.unwrap(), Err(Error::Unauthorized));
    assert!(!file.exists());
    f.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 3)]
async fn work_binding_cancellation_and_unknown_publication_hold_permits_until_settled() {
    let f = AgentHttpFixture::new().await;
    let broker = &f.server.shared.work_binding;
    let (target, _) = target_project(&f).await;
    let file = f.config.state_dir.join("work-bindings.json");
    report(&f, start(Engine::Claude, A_SESSION)).await;
    let grant = caller(&f);
    let request = set(&f, target, None);
    let (wait, resume) = broker.pause_commit_for_test(false);
    let disconnected = submit(broker, grant.clone(), request);
    entered(wait).await;
    disconnected.abort();
    assert!(disconnected.await.unwrap_err().is_cancelled());
    assert_eq!(broker.in_flight_for_test(), 1);
    resume.send(()).unwrap();
    until_in_flight(broker, 0).await;
    assert!(!file.exists());

    let (wait, resume) = broker.pause_commit_for_test(true);
    let first = submit(broker, grant.clone(), request);
    entered(wait).await;
    assert!(file.is_file());
    let waiting = (0..3)
        .map(|_| submit(broker, grant.clone(), request))
        .collect::<Vec<_>>();
    until_in_flight(broker, 4).await;
    assert_eq!(
        broker.execute(grant.clone(), input(&f, Action::Read)).await,
        Err(Error::Busy)
    );
    assert_eq!(
        tokio::time::timeout(Duration::from_secs(6), first)
            .await
            .unwrap()
            .unwrap(),
        Err(Error::OutcomeUnknown)
    );
    assert!(broker.in_flight_for_test() > 0);
    resume.send(()).unwrap();
    for job in waiting {
        assert!(matches!(
            job.await.unwrap(),
            Err(Error::Conflict | Error::Unavailable)
        ));
    }
    until_in_flight(broker, 0).await;
    assert_ne!(
        revision(
            broker
                .execute(grant, input(&f, Action::Read))
                .await
                .unwrap(),
            target
        ),
        Uuid::nil()
    );
    f.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 3)]
async fn completed_work_binding_does_not_report_bound_after_physical_project_changes() {
    let f = AgentHttpFixture::new().await;
    let broker = &f.server.shared.work_binding;
    let (target, project) = target_project(&f).await;
    report(&f, start(Engine::Claude, A_SESSION)).await;
    let grant = caller(&f);
    let (wait, resume) = broker.pause_commit_for_test(true);
    let completed = submit(broker, grant.clone(), set(&f, target, None));
    entered(wait).await;
    assert!(f.config.state_dir.join("work-bindings.json").is_file());
    fs::rename(&project, f.root.join("after-commit")).unwrap();
    fs::create_dir(&project).unwrap();
    resume.send(()).unwrap();
    assert_eq!(completed.await.unwrap(), Err(Error::OutcomeUnknown));
    assert!(matches!(
        broker.execute(grant, input(&f, Action::Read)).await,
        Ok(Status::Stale { .. })
    ));
    f.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 3)]
async fn recreated_project_loses_binding_even_when_the_filesystem_reuses_the_inode() {
    let f = AgentHttpFixture::new().await;
    let broker = &f.server.shared.work_binding;
    let (target, project) = target_project(&f).await;
    report(&f, start(Engine::Claude, A_SESSION)).await;
    let grant = caller(&f);
    let revision = revision(
        broker
            .execute(grant.clone(), set(&f, target, None))
            .await
            .unwrap(),
        target,
    );
    let before = fs::metadata(&project).unwrap();
    fs::remove_dir(&project).unwrap();
    fs::create_dir(&project).unwrap();
    let after = fs::metadata(&project).unwrap();
    if (before.dev(), before.ino()) != (after.dev(), after.ino()) {
        // Keep the original generation while making the stored stat identity
        // match the replacement, even on filesystems that defer inode reuse.
        let file = f.config.state_dir.join("work-bindings.json");
        let mut document: Value = serde_json::from_slice(&fs::read(&file).unwrap()).unwrap();
        document["bindings"][0]["device"] = json!(after.dev());
        document["bindings"][0]["inode"] = json!(after.ino());
        fs::write(file, serde_json::to_vec(&document).unwrap()).unwrap();
        eprintln!("matched device and inode using the replacement's actual values");
    } else {
        eprintln!("recreated project reused both device and inode");
    }
    assert_eq!(
        broker.execute(grant, input(&f, Action::Read)).await,
        Ok(Status::Stale { revision })
    );
    f.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 3)]
async fn work_binding_rejects_a_filesystem_without_durable_directory_handles() {
    let f = AgentHttpFixture::new().await;
    let broker = &f.server.shared.work_binding;
    let (target, _) = target_project(&f).await;
    assign_project(&f, target, Some(Path::new("/proc")));
    report(&f, start(Engine::Claude, A_SESSION)).await;
    assert_eq!(
        broker.execute(caller(&f), set(&f, target, None)).await,
        Err(Error::Unsupported)
    );
    assert!(!f.config.state_dir.join("work-bindings.json").exists());
    f.finish().await;
}
