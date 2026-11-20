use super::*;
use crate::runtime::http::AgentHttpFixture;
use sodashitsu_persist::operation::Outcome;
use std::{
    fs,
    os::unix::fs::{PermissionsExt, symlink},
    time::Duration,
};

fn id() -> Id {
    Id::parse(&sodashitsu_domain::new_id().unwrap().to_string()).unwrap()
}

#[tokio::test]
async fn work_directory_is_private_and_scoped_to_one_peer_and_workspace() {
    let fixture = AgentHttpFixture::new().await;
    let files = fixture.server.shared.files.clone();
    let state_root = fixture.config.state_dir.clone();
    let peer = id();
    let workspace = id();
    let owned = files.clone();
    let operation = files
        .pool
        .start(Duration::from_secs(5), move |context| {
            let work = WorkingDirectory::prepare(&owned, context, peer, workspace).unwrap();
            let again = WorkingDirectory::prepare(&owned, context, peer, workspace).unwrap();
            let other = WorkingDirectory::prepare(&owned, context, id(), workspace).unwrap();
            assert_eq!(work.path(), again.path());
            assert_eq!(work.identity, again.identity);
            assert_ne!(work.path(), other.path());
            assert_eq!(
                work.path(),
                state_root
                    .join("machine-work")
                    .join(peer.as_uuid().to_string())
                    .join(workspace.as_uuid().to_string())
            );
            let work_mode = fs::symlink_metadata(work.path())
                .unwrap()
                .permissions()
                .mode();
            assert_eq!(work_mode & 0o777, 0o700);
            assert_eq!(work.check(&owned, context), Ok(()));
            fs::set_permissions(work.path(), fs::Permissions::from_mode(0o755)).unwrap();
            assert_eq!(
                work.check(&owned, context),
                Err(LaunchFailure::ProjectChanged)
            );
            Ok(())
        })
        .unwrap();
    assert!(matches!(operation.wait().await, Outcome::Finished(Ok(()))));
    drop(files);
    fixture.finish().await;
}

#[tokio::test]
async fn working_directory_rejects_links_and_never_launches_in_a_replacement() {
    let fixture = AgentHttpFixture::new().await;
    let files = fixture.server.shared.files.clone();
    let work_root = fixture.config.state_dir.join("machine-work");
    symlink(&fixture.root, &work_root).unwrap();
    let owned = files.clone();
    let bin = fixture.root.join("fixture-bin");
    fs::create_dir(&bin).unwrap();
    fs::write(bin.join("claude"), "#!/bin/sh\nexit 0\n").unwrap();
    fs::set_permissions(bin.join("claude"), fs::Permissions::from_mode(0o700)).unwrap();
    let operation = files
        .pool
        .start(Duration::from_secs(5), move |context| {
            let peer = id();
            let workspace = id();
            assert!(matches!(
                WorkingDirectory::prepare(&owned, context, peer, workspace),
                Err(LaunchFailure::ProjectChanged)
            ));
            fs::remove_file(work_root).unwrap();
            let work = WorkingDirectory::prepare(&owned, context, peer, workspace).unwrap();
            let instruction = Instruction::new("fixed instruction".into()).unwrap();
            let cancel = Cancellation::new(Duration::from_secs(3)).unwrap();
            let operator_cli = bin.join("sodactl");
            let registration = || MachineMcp::new(&operator_cli, id()).unwrap();
            let launch = work
                .launch(
                    Engine::Claude,
                    &instruction,
                    bin.as_os_str(),
                    &cancel,
                    registration(),
                )
                .unwrap();
            assert!(
                launch
                    .args()
                    .last()
                    .unwrap()
                    .to_str()
                    .unwrap()
                    .ends_with("fixed instruction")
            );
            fs::rename(work.path(), work.path().with_extension("previous")).unwrap();
            fs::create_dir(work.path()).unwrap();
            fs::set_permissions(work.path(), fs::Permissions::from_mode(0o700)).unwrap();
            assert_eq!(
                work.check(&owned, context),
                Err(LaunchFailure::ProjectChanged)
            );
            assert!(matches!(
                work.launch(
                    Engine::Claude,
                    &instruction,
                    bin.as_os_str(),
                    &cancel,
                    registration()
                ),
                Err(LaunchFailure::ProjectChanged)
            ));
            assert_eq!(
                launch.verify_before_spawn(),
                Err(sodashitsu_tasks::Error::Changed)
            );
            Ok(())
        })
        .unwrap();
    assert!(matches!(operation.wait().await, Outcome::Finished(Ok(()))));
    drop(files);
    fixture.finish().await;
}

async fn prompt_work(files: &Arc<StateFiles>) -> Arc<WorkingDirectory> {
    let owned = files.clone();
    let result = files
        .pool
        .start(Duration::from_secs(5), move |context| {
            Ok(WorkingDirectory::prepare(&owned, context, id(), id()))
        })
        .unwrap()
        .wait()
        .await;
    let Outcome::Finished(Ok(Ok(work))) = result else {
        panic!("fixture work directory preparation failed");
    };
    Arc::new(work)
}

fn prompt_delivery(instruction_id: Id, text: String) -> wire::PromptDelivery {
    wire::PromptDelivery {
        instruction_id,
        instruction: Instruction::new(text.into_boxed_str()).unwrap(),
    }
}

fn prompt_registration() -> Arc<tokio::sync::OwnedSemaphorePermit> {
    Arc::new(
        Arc::new(tokio::sync::Semaphore::new(1))
            .try_acquire_owned()
            .unwrap(),
    )
}

#[tokio::test]
async fn followup_file_keeps_the_exact_snapshot_and_has_a_fixed_terminal_notice() {
    use prompt_file::PromptFile;
    let fixture = AgentHttpFixture::new().await;
    let files = fixture.server.shared.files.clone();
    let work = prompt_work(&files).await;
    let id = id();
    let text = format!("private\u{1b}[31m\n{}", "a".repeat(65_536 - 13));
    assert_eq!(text.len(), 65_536);
    let file = PromptFile::stage(
        &files,
        &work,
        prompt_registration(),
        prompt_delivery(id, text.clone()),
    )
    .await
    .unwrap();
    let path = work.path().join(".soda-prompts").join(format!("{id}.md"));
    assert_eq!(fs::read(&path).unwrap(), text.as_bytes());
    assert_eq!(
        fs::symlink_metadata(&path).unwrap().permissions().mode() & 0o777,
        0o600
    );
    assert_eq!(
        file.input(),
        format!("Read .soda-prompts/{id}.md and carry out the additional instruction.\r")
            .into_bytes()
    );
    file.check().await.unwrap();
    assert!(matches!(
        PromptFile::stage(
            &files,
            &work,
            prompt_registration(),
            prompt_delivery(id, "replacement".into())
        )
        .await,
        Err(LaunchFailure::SaveFailed)
    ));
    assert_eq!(fs::read(&path).unwrap(), text.as_bytes());
    file.cleanup().await.unwrap();
    assert!(!path.exists());
    drop(files);
    fixture.finish().await;
}

#[tokio::test]
async fn followup_file_rejects_a_replaced_entry_and_does_not_touch_the_new_work_directory() {
    use prompt_file::PromptFile;
    let fixture = AgentHttpFixture::new().await;
    let files = fixture.server.shared.files.clone();
    let work = prompt_work(&files).await;
    let instruction = id();
    let file = PromptFile::stage(
        &files,
        &work,
        prompt_registration(),
        prompt_delivery(instruction, "original".into()),
    )
    .await
    .unwrap();
    let filename = format!("{instruction}.md");
    let path = work.path().join(".soda-prompts").join(&filename);
    let elsewhere = fixture.root.join("fixture-private-elsewhere");
    fs::write(&elsewhere, b"leave alone").unwrap();
    fs::rename(&path, path.with_extension("previous")).unwrap();
    symlink(&elsewhere, &path).unwrap();
    assert_eq!(file.check().await, Err(LaunchFailure::ProjectChanged));
    assert_eq!(file.cleanup().await, Err(LaunchFailure::ProjectChanged));
    assert_eq!(fs::read(&elsewhere).unwrap(), b"leave alone");
    assert!(fs::symlink_metadata(&path).unwrap().is_symlink());

    let file = PromptFile::stage(
        &files,
        &work,
        prompt_registration(),
        prompt_delivery(id(), "second".into()),
    )
    .await
    .unwrap();
    fs::rename(work.path(), work.path().with_extension("previous")).unwrap();
    fs::create_dir(work.path()).unwrap();
    fs::set_permissions(work.path(), fs::Permissions::from_mode(0o700)).unwrap();
    assert!(matches!(
        PromptFile::stage(
            &files,
            &work,
            prompt_registration(),
            prompt_delivery(id(), "unavailable".into())
        )
        .await,
        Err(LaunchFailure::ProjectChanged)
    ));
    assert_eq!(file.cleanup().await, Err(LaunchFailure::ProjectChanged));
    assert!(!work.path().join(".soda-prompts").exists());
    drop(files);
    fixture.finish().await;
}

#[tokio::test]
async fn followup_file_cleanup_outlives_a_waiter_dropped_after_publication() {
    use prompt_file::PromptFile;
    let fixture = AgentHttpFixture::new().await;
    let files = fixture.server.shared.files.clone();
    let work = prompt_work(&files).await;
    let id = id();
    let path = work.path().join(".soda-prompts").join(format!("{id}.md"));
    let (published, notice) = tokio::sync::oneshot::channel();
    let (release, resume) = tokio::sync::oneshot::channel();
    let waiter = tokio::spawn(PromptFile::stage_observed(
        files.clone(),
        work,
        prompt_registration(),
        prompt_delivery(id, "must be cleaned".into()),
        async move {
            published.send(()).unwrap();
            resume.await.unwrap();
        },
    ));
    tokio::time::timeout(Duration::from_secs(3), notice)
        .await
        .unwrap()
        .unwrap();
    assert!(path.exists());
    waiter.abort();
    assert!(matches!(waiter.await, Err(error) if error.is_cancelled()));
    release.send(()).unwrap();
    tokio::time::timeout(Duration::from_secs(3), async {
        while path.exists() {
            tokio::task::yield_now().await;
        }
    })
    .await
    .unwrap();
    drop(files);
    fixture.finish().await;
}

#[tokio::test]
async fn followup_file_deadline_releases_waiter_while_the_private_file_stays_owned() {
    use prompt_file::PromptFile;
    let fixture = AgentHttpFixture::new().await;
    let files = fixture.server.shared.files.clone();
    let work = prompt_work(&files).await;
    let id = id();
    let path = work.path().join(".soda-prompts").join(format!("{id}.md"));
    let (published, notice) = tokio::sync::oneshot::channel();
    let (release, resume) = tokio::sync::oneshot::channel();
    let slots = Arc::new(tokio::sync::Semaphore::new(1));
    let registration = Arc::new(slots.clone().try_acquire_owned().unwrap());
    let waiter = tokio::spawn(PromptFile::stage_observed(
        files.clone(),
        work,
        registration,
        prompt_delivery(id, "must outlive the timed-out waiter".into()),
        async move {
            let _ = published.send(());
            let _ = resume.await;
        },
    ));
    tokio::time::timeout(Duration::from_secs(3), notice)
        .await
        .unwrap()
        .unwrap();
    let result = tokio::time::timeout(Duration::from_secs(3), waiter)
        .await
        .expect("the caller must return even when publication has not settled")
        .unwrap();
    assert!(matches!(result, Err(LaunchFailure::Cancelled)));
    assert!(path.exists());
    assert_eq!(slots.available_permits(), 0);
    release.send(()).unwrap();
    let _drained = tokio::time::timeout(Duration::from_secs(3), slots.acquire())
        .await
        .unwrap()
        .unwrap();
    assert!(!path.exists());
    drop(files);
    fixture.finish().await;
}

#[tokio::test]
async fn followup_file_cleanup_waits_for_transient_storage_capacity() {
    use prompt_file::PromptFile;
    use sodashitsu_persist::operation::Outcome;

    let fixture = AgentHttpFixture::new().await;
    let files = fixture.server.shared.files.clone();
    let work = prompt_work(&files).await;
    let id = id();
    let file = PromptFile::stage(
        &files,
        &work,
        prompt_registration(),
        prompt_delivery(id, "temporary".into()),
    )
    .await
    .unwrap();
    let path = work.path().join(".soda-prompts").join(format!("{id}.md"));
    let mut holders = Vec::new();
    for _ in 0..2 {
        let (held, occupied) = tokio::sync::oneshot::channel();
        let (release, resume) = std::sync::mpsc::channel();
        let operation = files
            .pool
            .start(Duration::from_secs(3), move |_| {
                held.send(()).unwrap();
                let _ = resume.recv_timeout(Duration::from_secs(2));
                Ok(())
            })
            .unwrap();
        occupied.await.unwrap();
        holders.push((operation, release));
    }
    let mut cleanup = std::pin::pin!(file.cleanup());
    assert!(
        tokio::time::timeout(Duration::from_millis(50), cleanup.as_mut())
            .await
            .is_err(),
        "cleanup must remain owned while the storage pool is temporarily full"
    );
    assert!(path.exists());
    for (operation, release) in holders {
        release.send(()).unwrap();
        assert!(matches!(operation.wait().await, Outcome::Finished(Ok(()))));
    }
    cleanup.await.unwrap();
    assert!(!path.exists());
    drop(files);
    fixture.finish().await;
}

#[tokio::test]
async fn followup_files_keep_two_cleanup_batches_owned_during_storage_saturation() {
    use prompt_file::PromptFile;
    use sodashitsu_persist::operation::Outcome;

    let fixture = AgentHttpFixture::new().await;
    let files = fixture.server.shared.files.clone();
    let mut batches = Vec::new();
    let mut paths = Vec::new();
    let slots = Arc::new(tokio::sync::Semaphore::new(2));
    for _ in 0..2 {
        let work = prompt_work(&files).await;
        let registration = Arc::new(slots.clone().try_acquire_owned().unwrap());
        let mut batch = Vec::new();
        for _ in 0..3 {
            let id = id();
            let file = PromptFile::stage(
                &files,
                &work,
                registration.clone(),
                prompt_delivery(id, "private".into()),
            )
            .await
            .unwrap();
            paths.push(work.path().join(".soda-prompts").join(format!("{id}.md")));
            batch.push(file);
        }
        batches.push(batch);
    }
    let mut holders = Vec::new();
    for _ in 0..2 {
        let (held, occupied) = tokio::sync::oneshot::channel();
        let (release, resume) = std::sync::mpsc::channel();
        let operation = files
            .pool
            .start(Duration::from_secs(6), move |_| {
                held.send(()).unwrap();
                let _ = resume.recv_timeout(Duration::from_secs(5));
                Ok(())
            })
            .unwrap();
        occupied.await.unwrap();
        holders.push((operation, release));
    }
    let waiters = batches.into_iter().map(|batch| async move {
        futures_util::future::join_all(batch.into_iter().map(PromptFile::cleanup)).await
    });
    let results = tokio::time::timeout(
        Duration::from_secs(4),
        futures_util::future::join_all(waiters),
    )
    .await
    .unwrap();
    assert!(results.iter().flatten().all(Result::is_err));
    assert!(paths.iter().all(|path| path.is_file()));
    assert_eq!(slots.available_permits(), 0);
    for (operation, release) in holders {
        release.send(()).unwrap();
        assert!(matches!(operation.wait().await, Outcome::Finished(Ok(()))));
    }
    let _drained = tokio::time::timeout(Duration::from_secs(3), slots.acquire_many(2))
        .await
        .unwrap()
        .unwrap();
    assert!(!paths.iter().any(|path| path.exists()));
    drop(files);
    fixture.finish().await;
}
