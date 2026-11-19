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
            let launch = work
                .launch(Engine::Claude, &instruction, bin.as_os_str(), &cancel)
                .unwrap();
            assert!(
                launch.args()[0]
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
                work.launch(Engine::Claude, &instruction, bin.as_os_str(), &cancel),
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
