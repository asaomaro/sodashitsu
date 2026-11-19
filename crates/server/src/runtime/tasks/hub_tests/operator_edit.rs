use super::*;
use sodashitsu_tasks::machine_operator::{
    Claim,
    project_edit::{Operation, Reply, Request, Scope},
};
use sodashitsu_tasks::operator::Activation;
use sodashitsu_workspace_files::{self as files, FilePath, State as FileState, Text, Version};

fn read(path: &FilePath, read_id: Id) -> Operation {
    Operation::Read {
        path: path.clone(),
        read_id,
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn operator_project_edit_uses_one_current_version_and_shared_write_slot() {
    let f = Fixture::new().await;
    let pending = f.operator_request().await;
    let link = PeerFixture::new(sodashitsu_domain::new_id().unwrap()).await;
    let other_link = link.another_peer().await;
    let actor = Actor::authenticated_fixture(&f.auth, &link.proof, Role::TerminalClient);
    let other = Actor::authenticated_fixture(&f.auth, &other_link.proof, Role::TerminalClient);
    let activation = prompt_launch_fixture();
    let Activation::Launched(location) = activation else {
        unreachable!()
    };
    let claim = finish_prompt_fixture(&f, &actor, &pending, activation).await;
    let scope = Scope {
        workspace_id: pending.workspace_id,
        request_id: pending.request_id,
        run_id: location.run,
    };
    let request = |operation| Request {
        scope,
        claim: Claim::new(*claim.bytes()).unwrap(),
        operation,
    };
    let path = FilePath::parse("note").unwrap();
    let target = f.path.join("project/note");
    fs::write(&target, "original").unwrap();

    let selected = request(read(&path, location.pane));
    assert_eq!(
        f.broker
            .machine_operator_edit(&other, &selected)
            .await
            .err(),
        Some(Error::NotFound)
    );
    let mut wrong_run = request(read(&path, location.pane));
    wrong_run.scope.run_id = location.tab;
    assert_eq!(
        f.broker
            .machine_operator_edit(&actor, &wrong_run)
            .await
            .err(),
        Some(Error::NotFound)
    );
    let mut wrong_claim = request(read(&path, location.pane));
    wrong_claim.claim = Claim::new([99; 32]).unwrap();
    assert_eq!(
        f.broker
            .machine_operator_edit(&actor, &wrong_claim)
            .await
            .err(),
        Some(Error::NotFound)
    );
    let Reply::Read {
        version,
        document_id: Some(id),
        text,
        ..
    } = f
        .broker
        .machine_operator_edit(&actor, &selected)
        .await
        .unwrap()
    else {
        panic!("expected a writable document")
    };
    assert_eq!(text.as_str(), "original");
    assert_eq!(version, Version::of(b"original"));

    let save = |body: &str| {
        request(Operation::Save {
            document_id: id,
            path: path.clone(),
            version: version.clone(),
            text: Text::parse(body).unwrap(),
        })
    };
    let status = request(Operation::Status {
        document_id: id,
        path: path.clone(),
    });
    let other_path = request(Operation::Status {
        document_id: id,
        path: FilePath::parse("other").unwrap(),
    });
    assert_eq!(
        f.broker
            .machine_operator_edit(&actor, &other_path)
            .await
            .err(),
        Some(Error::NotFound)
    );
    let writer = f
        .broker
        .files
        .workspace_write
        .clone()
        .try_acquire_owned()
        .unwrap();
    assert_eq!(
        f.broker
            .machine_operator_edit(&actor, &save("new"))
            .await
            .err(),
        Some(Error::Busy)
    );
    let Reply::Status { status: idle, .. } = f
        .broker
        .machine_operator_edit(&actor, &status)
        .await
        .unwrap()
    else {
        panic!("expected the issued document")
    };
    assert_eq!(*idle.state(), FileState::Idle);
    assert!(matches!(
        f.broker.machine_operator_edit(&actor, &selected).await,
        Ok(Reply::Read { .. })
    ));
    assert_eq!(fs::read(&target).unwrap(), b"original");
    drop(writer);

    let Reply::Status { status: queued, .. } = f
        .broker
        .machine_operator_edit(&actor, &save("new"))
        .await
        .unwrap()
    else {
        panic!("expected the accepted edit")
    };
    assert_eq!(*queued.state(), FileState::Queued);
    let terminal = tokio::time::timeout(Duration::from_secs(5), async {
        loop {
            let reply = f
                .broker
                .machine_operator_edit(&actor, &status)
                .await
                .unwrap();
            let Reply::Status { status, .. } = reply else {
                panic!("expected an edit receipt")
            };
            if status.state().terminal() {
                break status;
            }
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    })
    .await
    .unwrap();
    assert_eq!(*terminal.state(), FileState::Saved);
    assert_eq!(*terminal.effect(), files::Effect::Replaced);
    assert_eq!(terminal.version().as_ref(), Some(&Version::of(b"new")));
    assert_eq!(fs::read(&target).unwrap(), b"new");
    assert_eq!(f.broker.files.workspace_write.available_permits(), 1);
    assert_eq!(
        f.broker.machine_operator_edit(&other, &status).await.err(),
        Some(Error::NotFound)
    );
    assert_eq!(
        f.broker
            .machine_operator_edit(&actor, &save("different"))
            .await
            .err(),
        Some(Error::Conflict)
    );
    let Reply::Status {
        status: repeated, ..
    } = f
        .broker
        .machine_operator_edit(&actor, &save("new"))
        .await
        .unwrap()
    else {
        panic!("expected the same receipt")
    };
    assert_eq!(repeated.encode().unwrap(), terminal.encode().unwrap());
    assert_eq!(fs::read(&target).unwrap(), b"new");
    f.close().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn operator_project_edit_rejects_a_replaced_root_and_retires_its_documents() {
    let f = Fixture::new().await;
    let pending = f.operator_request().await;
    let link = PeerFixture::new(sodashitsu_domain::new_id().unwrap()).await;
    let actor = Actor::authenticated_fixture(&f.auth, &link.proof, Role::TerminalClient);
    let activation = prompt_launch_fixture();
    let Activation::Launched(location) = activation else {
        unreachable!()
    };
    let claim = finish_prompt_fixture(&f, &actor, &pending, activation).await;
    let scope = Scope {
        workspace_id: pending.workspace_id,
        request_id: pending.request_id,
        run_id: location.run,
    };
    let request = |operation| Request {
        scope,
        claim: Claim::new(*claim.bytes()).unwrap(),
        operation,
    };
    let path = FilePath::parse("note").unwrap();
    let project = f.path.join("project");
    let original = f.path.join("original-project");
    let replacement = f.path.join("discarded-project");
    fs::write(project.join("note"), "original").unwrap();
    let Reply::Read {
        version,
        document_id: Some(id),
        ..
    } = f
        .broker
        .machine_operator_edit(&actor, &request(read(&path, location.pane)))
        .await
        .unwrap()
    else {
        panic!("expected a writable document")
    };
    let save = request(Operation::Save {
        document_id: id,
        path: path.clone(),
        version,
        text: Text::parse("new").unwrap(),
    });
    fs::rename(&project, &original).unwrap();
    fs::create_dir(&project).unwrap();
    fs::write(project.join("note"), "replacement").unwrap();
    assert_eq!(
        f.broker.machine_operator_edit(&actor, &save).await.err(),
        Some(Error::Conflict)
    );
    assert_eq!(fs::read(project.join("note")).unwrap(), b"replacement");
    assert_eq!(fs::read(original.join("note")).unwrap(), b"original");
    fs::rename(&project, replacement).unwrap();
    fs::rename(&original, project).unwrap();
    let status = request(Operation::Status {
        document_id: id,
        path,
    });
    assert_eq!(
        f.broker.machine_operator_edit(&actor, &status).await.err(),
        Some(Error::NotFound)
    );
    f.close().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn operator_project_edit_reauthorizes_before_replacement_and_releases_the_writer() {
    let f = Fixture::new().await;
    let pending = f.operator_request().await;
    let link = PeerFixture::new(sodashitsu_domain::new_id().unwrap()).await;
    let actor = Actor::authenticated_fixture(&f.auth, &link.proof, Role::TerminalClient);
    let secret = actor.secret().unwrap();
    let activation = prompt_launch_fixture();
    let Activation::Launched(location) = activation else {
        unreachable!()
    };
    let claim = finish_prompt_fixture(&f, &actor, &pending, activation).await;
    let scope = Scope {
        workspace_id: pending.workspace_id,
        request_id: pending.request_id,
        run_id: location.run,
    };
    let request = |operation| Request {
        scope,
        claim: Claim::new(*claim.bytes()).unwrap(),
        operation,
    };
    let path = FilePath::parse("note").unwrap();
    let project = f.path.join("project");
    let target = project.join("note");
    fs::write(&target, "original").unwrap();
    let Reply::Read {
        version,
        document_id: Some(id),
        ..
    } = f
        .broker
        .machine_operator_edit(&actor, &request(read(&path, location.pane)))
        .await
        .unwrap()
    else {
        panic!("expected a writable document")
    };
    let (reached, release) = f.broker.pause_next_edit_permission(FileState::Writing);
    let save = request(Operation::Save {
        document_id: id,
        path: path.clone(),
        version,
        text: Text::parse("new").unwrap(),
    });
    let Reply::Status { status, .. } = f.broker.machine_operator_edit(&actor, &save).await.unwrap()
    else {
        panic!("expected an accepted edit")
    };
    assert_eq!(*status.state(), FileState::Queued);
    tokio::time::timeout(Duration::from_secs(2), reached)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(f.broker.files.workspace_write.available_permits(), 0);
    assert_eq!(fs::read(&target).unwrap(), b"original");
    assert!(f.auth.revoke_bridge(&secret).unwrap());
    release.send(()).unwrap();

    let other_writer = tokio::time::timeout(
        Duration::from_secs(2),
        f.broker.files.workspace_write.clone().acquire_owned(),
    )
    .await
    .unwrap()
    .unwrap();
    assert_eq!(fs::read(target).unwrap(), b"original");
    assert!(!fs::read_dir(project).unwrap().any(|entry| {
        entry
            .unwrap()
            .file_name()
            .to_string_lossy()
            .starts_with(".soda-tmp-")
    }));
    assert_eq!(
        f.broker
            .machine_operator_edit(
                &actor,
                &request(Operation::Status {
                    document_id: id,
                    path
                })
            )
            .await
            .err(),
        Some(Error::Unauthorized)
    );
    drop(other_writer);
    f.close().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn operator_project_edit_rechecks_the_managed_root_before_issuing_a_ticket() {
    use std::os::unix::fs::symlink;

    let f = Fixture::new().await;
    let configured = f.path.join("project");
    let outside = f.path.join("outside");
    let managed = f.path.join(".soda");
    let inside = managed.join("inside");
    fs::rename(&configured, &outside).unwrap();
    symlink(&outside, &configured).unwrap();
    fs::create_dir(managed).unwrap();
    fs::write(outside.join("note"), "original").unwrap();

    let pending = f.operator_request().await;
    let link = PeerFixture::new(sodashitsu_domain::new_id().unwrap()).await;
    let actor = Actor::authenticated_fixture(&f.auth, &link.proof, Role::TerminalClient);
    let activation = prompt_launch_fixture();
    let Activation::Launched(location) = activation else {
        unreachable!()
    };
    let claim = finish_prompt_fixture(&f, &actor, &pending, activation).await;
    let request = Request {
        scope: Scope {
            workspace_id: pending.workspace_id,
            request_id: pending.request_id,
            run_id: location.run,
        },
        claim,
        operation: read(&FilePath::parse("note").unwrap(), location.pane),
    };

    assert!(matches!(
        f.broker.machine_operator_edit(&actor, &request).await,
        Ok(Reply::Read {
            document_id: Some(_),
            ..
        })
    ));
    let (observed, release) = f.broker.pause_next_operator_observation();
    let broker = f.broker.clone();
    let reading = tokio::spawn(async move { broker.machine_operator_edit(&actor, &request).await });
    tokio::time::timeout(Duration::from_secs(2), observed)
        .await
        .unwrap()
        .unwrap();
    fs::rename(&outside, &inside).unwrap();
    fs::remove_file(&configured).unwrap();
    symlink(&inside, &configured).unwrap();
    release.send(()).unwrap();

    let reply = reading.await.unwrap().unwrap();
    assert!(
        matches!(reply, Reply::Read { document_id: None, text, .. } if text.as_str() == "original"),
        "a file in the final managed root cannot receive a ticket"
    );
    f.close().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn operator_project_edit_reports_an_unknown_effect_without_replaying() {
    let f = Fixture::new().await;
    let pending = f.operator_request().await;
    let link = PeerFixture::new(sodashitsu_domain::new_id().unwrap()).await;
    let actor = Actor::authenticated_fixture(&f.auth, &link.proof, Role::TerminalClient);
    let activation = prompt_launch_fixture();
    let Activation::Launched(location) = activation else {
        unreachable!()
    };
    let claim = finish_prompt_fixture(&f, &actor, &pending, activation).await;
    let scope = Scope {
        workspace_id: pending.workspace_id,
        request_id: pending.request_id,
        run_id: location.run,
    };
    let request = |operation| Request {
        scope,
        claim: Claim::new(*claim.bytes()).unwrap(),
        operation,
    };
    let path = FilePath::parse("note").unwrap();
    let project = f.path.join("project");
    let target = project.join("note");
    fs::write(&target, "original").unwrap();
    let Reply::Read {
        document_id: Some(document_id),
        version,
        ..
    } = f
        .broker
        .machine_operator_edit(&actor, &request(read(&path, location.pane)))
        .await
        .unwrap()
    else {
        panic!("expected a writable document")
    };
    let save = request(Operation::Save {
        document_id,
        path: path.clone(),
        version,
        text: Text::parse("draft").unwrap(),
    });
    let status = request(Operation::Status { document_id, path });
    let (permitted, release) = f.broker.pause_next_edit_permission(FileState::Committed);
    assert!(matches!(
        f.broker.machine_operator_edit(&actor, &save).await,
        Ok(Reply::Status { status, .. }) if *status.state() == FileState::Queued
    ));
    tokio::time::timeout(Duration::from_secs(2), permitted)
        .await
        .unwrap()
        .unwrap();
    fs::remove_file(&target).unwrap();
    fs::create_dir(&target).unwrap();
    release.send(()).unwrap();

    let receipt = tokio::time::timeout(Duration::from_secs(2), async {
        loop {
            let reply = f
                .broker
                .machine_operator_edit(&actor, &status)
                .await
                .unwrap();
            let Reply::Status { status, .. } = reply else {
                panic!("expected the original edit receipt")
            };
            if status.state().terminal() {
                break status;
            }
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    })
    .await
    .unwrap();
    assert_eq!(*receipt.state(), FileState::Unknown);
    assert_eq!(*receipt.effect(), files::Effect::Unknown);
    assert_eq!(*receipt.error(), Some(files::ErrorCode::FileResultUnknown));
    assert!(receipt.version().is_none() && !receipt.cleanup_incomplete());
    assert!(target.is_dir());
    assert_eq!(fs::read_dir(&project).unwrap().count(), 2);
    assert_eq!(f.broker.files.workspace_write.available_permits(), 1);

    fs::remove_dir(&target).unwrap();
    fs::write(&target, "original").unwrap();
    let Reply::Status {
        status: duplicated, ..
    } = f.broker.machine_operator_edit(&actor, &save).await.unwrap()
    else {
        panic!("expected the same edit receipt")
    };
    assert_eq!(duplicated.encode().unwrap(), receipt.encode().unwrap());
    assert_eq!(f.broker.files.workspace_write.available_permits(), 1);
    assert_eq!(fs::read(target).unwrap(), b"original");
    f.close().await;
}
