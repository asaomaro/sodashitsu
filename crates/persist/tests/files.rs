#![cfg(all(feature = "io", target_os = "linux"))]
mod common;
use common::{Temp, run};
use sodashitsu_persist::{
    Kind,
    file::{BoundedFile, FileType, ParentDir, ReadPolicy, metadata},
};
use std::{
    fs,
    os::unix::fs::{PermissionsExt, symlink},
    path::Path,
};
#[tokio::test]
async fn same_descriptor_survives_path_replacement_and_limits() {
    let temp = Temp::new();
    let root = temp.0.clone();
    fs::write(root.join("value"), b"original").unwrap();
    run(move |ctx| {
        let parent = ParentDir::open(ctx, &root)?;
        let policy = ReadPolicy::private(8)?;
        let opened = BoundedFile::open_at(ctx, &parent, Path::new("value"), policy)?;
        fs::rename(root.join("value"), root.join("old")).unwrap();
        fs::write(root.join("value"), b"replacement").unwrap();
        assert_eq!(opened.read(ctx)?, b"original");
        assert_eq!(
            BoundedFile::open(ctx, &root.join("value"), policy)
                .unwrap_err()
                .kind,
            Kind::TooLarge
        );
        assert_eq!(
            BoundedFile::open(
                ctx,
                &root.join("old"),
                ReadPolicy {
                    max_bytes: usize::MAX,
                    ..policy
                }
            )
            .unwrap_err()
            .kind,
            Kind::InvalidLimit
        );
        assert_eq!(
            BoundedFile::open(ctx, Path::new("relative"), policy)
                .unwrap_err()
                .kind,
            Kind::InvalidPath
        );
        for name in ["../value", "/value", "value/", "value/.", ".", ""] {
            assert_eq!(
                BoundedFile::open_at(ctx, &parent, Path::new(name), policy)
                    .unwrap_err()
                    .kind,
                Kind::InvalidPath,
                "{name}"
            );
        }
        Ok(())
    })
    .await
    .unwrap();
}
#[tokio::test]
async fn rejects_symlink_fifo_directory_owner_and_writable_file() {
    let temp = Temp::new();
    let root = temp.0.clone();
    fs::write(root.join("value"), b"ok").unwrap();
    symlink("value", root.join("link")).unwrap();
    fs::create_dir(root.join("dir")).unwrap();
    nix::unistd::mkfifo(&root.join("fifo"), nix::sys::stat::Mode::S_IRUSR).unwrap();
    run(move |ctx| {
        let policy = ReadPolicy::private(16)?;
        assert_eq!(
            BoundedFile::open(ctx, &root.join("link"), policy)
                .unwrap_err()
                .kind,
            Kind::Symlink
        );
        for name in ["dir", "fifo"] {
            assert_eq!(
                BoundedFile::open(ctx, &root.join(name), policy)
                    .unwrap_err()
                    .kind,
                Kind::NotRegular
            );
        }
        assert_eq!(
            BoundedFile::open(
                ctx,
                &root.join("value"),
                ReadPolicy {
                    expected_uid: Some(u32::MAX),
                    ..policy
                }
            )
            .unwrap_err()
            .kind,
            Kind::WrongOwner
        );
        fs::set_permissions(root.join("value"), fs::Permissions::from_mode(0o666)).unwrap();
        assert_eq!(
            BoundedFile::open(ctx, &root.join("value"), policy)
                .unwrap_err()
                .kind,
            Kind::Permissions
        );
        assert_eq!(
            metadata(ctx, &root.join("link"))?.file_type,
            FileType::Symlink
        );
        Ok(())
    })
    .await
    .unwrap();
}
#[tokio::test]
async fn parent_creation_modes_and_identity_are_checked() {
    let temp = Temp::new();
    let root = temp.0.clone();
    run(move |ctx| {
        let path = root.join("a/b");
        let parent = ParentDir::create_private(ctx, &path)?;
        assert_eq!(
            fs::metadata(&path).unwrap().permissions().mode() & 0o777,
            0o700
        );
        fs::rename(&path, root.join("old")).unwrap();
        fs::create_dir(&path).unwrap();
        assert_eq!(
            parent.verify_current(ctx).unwrap_err().kind,
            Kind::ParentChanged
        );
        fs::set_permissions(&path, fs::Permissions::from_mode(0o777)).unwrap();
        assert_eq!(
            ParentDir::create_private(ctx, &path).unwrap_err().kind,
            Kind::Permissions
        );
        assert_eq!(
            fs::metadata(&path).unwrap().permissions().mode() & 0o777,
            0o777
        );
        Ok(())
    })
    .await
    .unwrap();
}
#[tokio::test]
async fn cancellation_stops_new_file_io() {
    let temp = Temp::new();
    let root = temp.0.clone();
    let (send, recv) = tokio::sync::oneshot::channel();
    let (observed, observation) = tokio::sync::oneshot::channel();
    let (resume, gate) = std::sync::mpsc::channel();
    let op = sodashitsu_persist::operation::OperationPool::new()
        .start(std::time::Duration::from_secs(10), move |ctx| {
            send.send(()).unwrap();
            gate.recv().unwrap();
            observed
                .send(
                    ParentDir::create_private(ctx, &root.join("never"))
                        .unwrap_err()
                        .kind,
                )
                .unwrap();
            Ok(())
        })
        .unwrap();
    recv.await.unwrap();
    let cancel = op.cancellation();
    cancel.cancel();
    resume.send(()).unwrap();
    assert_eq!(observation.await.unwrap(), Kind::Cancelled);
    cancel.settled().await;
    assert!(!temp.0.join("never").exists());
}
#[tokio::test]
async fn missing_file_preserves_errno_without_path() {
    let temp = Temp::new();
    let root = temp.0.clone();
    let error = run(move |ctx| {
        BoundedFile::open(ctx, &root.join("secret-name"), ReadPolicy::private(16)?)?.read(ctx)
    })
    .await
    .unwrap_err();
    assert_eq!(error.os_code, Some(nix::libc::ENOENT));
    assert!(!format!("{error:?}").contains("secret-name"));
}

#[tokio::test]
async fn stable_read_accepts_unchanged_bytes_and_rejects_changed_open_metadata() {
    let temp = Temp::new();
    let root = temp.0.clone();
    run(move |ctx| {
        let path = root.join("value");
        fs::write(&path, b"before").unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o600)).unwrap();
        let policy = ReadPolicy::private(32)?;
        assert_eq!(
            BoundedFile::open(ctx, &path, policy)?.read_stable(ctx)?,
            b"before"
        );
        let opened = BoundedFile::open(ctx, &path, policy)?;
        fs::write(&path, b"changed-but-within-the-limit").unwrap();
        assert_eq!(
            opened.read_stable(ctx).unwrap_err().kind,
            Kind::IdentityChanged
        );
        let opened = BoundedFile::open(ctx, &path, policy)?;
        fs::set_permissions(&path, fs::Permissions::from_mode(0o640)).unwrap();
        assert_eq!(
            opened.read_stable(ctx).unwrap_err().kind,
            Kind::IdentityChanged
        );
        Ok(())
    })
    .await
    .unwrap();
}
#[cfg(target_env = "gnu")]
#[tokio::test]
async fn pinned_child_initialization_preserves_existing_modes_and_reports_its_creator() {
    let temp = Temp::new();
    let root = temp.0.clone();
    run(move |ctx| {
        let parent = ParentDir::open(ctx, &root)?;
        assert!(ParentDir::open_child(ctx, &parent, Path::new(".soda")).is_err());
        assert!(!root.join(".soda").exists());
        let (child, created) = ParentDir::create_child_private(ctx, &parent, Path::new(".soda"))?;
        assert!(created);
        assert_eq!(child.path(), root.join(".soda"));
        assert_eq!(child.metadata(ctx)?.mode & 0o777, 0o700);
        assert_eq!(child.metadata(ctx)?.identity, child.identity());
        let (same, created) = ParentDir::create_child_private(ctx, &parent, Path::new(".soda"))?;
        assert!(!created);
        assert_eq!(same.identity(), child.identity());
        fs::set_permissions(root.join(".soda"), fs::Permissions::from_mode(0o750)).unwrap();
        let (same, created) = ParentDir::create_child_private(ctx, &parent, Path::new(".soda"))?;
        assert!(!created);
        assert_eq!(same.metadata(ctx)?.mode & 0o777, 0o750);
        for name in [
            "../outside",
            "/outside",
            "child/next",
            "child/.",
            "child/",
            ".",
            "",
        ] {
            assert_eq!(
                ParentDir::create_child_private(ctx, &parent, Path::new(name))
                    .unwrap_err()
                    .kind,
                Kind::InvalidPath
            );
        }
        Ok(())
    })
    .await
    .unwrap();
}
#[cfg(target_env = "gnu")]
#[tokio::test]
async fn pinned_child_rejects_links_files_permissions_and_replaced_names() {
    let temp = Temp::new();
    let root = temp.0.clone();
    fs::create_dir(root.join("outside")).unwrap();
    fs::set_permissions(root.join("outside"), fs::Permissions::from_mode(0o755)).unwrap();
    symlink("outside", root.join("link")).unwrap();
    fs::write(root.join("file"), b"private").unwrap();
    run(move |ctx| {
        let parent = ParentDir::open(ctx, &root)?;
        assert!(ParentDir::open_child(ctx, &parent, Path::new("link")).is_err());
        assert!(ParentDir::create_child_private(ctx, &parent, Path::new("link")).is_err());
        assert!(ParentDir::create_child_private(ctx, &parent, Path::new("file")).is_err());
        assert_eq!(
            fs::metadata(root.join("outside"))
                .unwrap()
                .permissions()
                .mode()
                & 0o777,
            0o755
        );
        assert_eq!(fs::read(root.join("file")).unwrap(), b"private");
        let (child, _) = ParentDir::create_child_private(ctx, &parent, Path::new("child"))?;
        fs::set_permissions(root.join("child"), fs::Permissions::from_mode(0o770)).unwrap();
        assert_eq!(
            ParentDir::create_child_private(ctx, &parent, Path::new("child"))
                .unwrap_err()
                .kind,
            Kind::Permissions
        );
        assert_eq!(
            fs::metadata(root.join("child"))
                .unwrap()
                .permissions()
                .mode()
                & 0o777,
            0o770
        );
        fs::set_permissions(root.join("child"), fs::Permissions::from_mode(0o700)).unwrap();
        fs::rename(root.join("child"), root.join("old-child")).unwrap();
        fs::create_dir(root.join("child")).unwrap();
        assert_eq!(
            child.verify_current(ctx).unwrap_err().kind,
            Kind::ParentChanged
        );
        let project = root.join("project");
        fs::create_dir(&project).unwrap();
        let pinned = ParentDir::open(ctx, &project)?;
        fs::rename(&project, root.join("old-project")).unwrap();
        fs::create_dir(&project).unwrap();
        assert_eq!(
            ParentDir::create_child_private(ctx, &pinned, Path::new("never"))
                .unwrap_err()
                .kind,
            Kind::ParentChanged
        );
        assert!(!project.join("never").exists());
        assert!(!root.join("old-project/never").exists());
        Ok(())
    })
    .await
    .unwrap();
}
#[tokio::test]
async fn cancellation_before_pinned_child_create_stops_filesystem_effects() {
    let temp = Temp::new();
    let root = temp.0.clone();
    let (send, ready) = tokio::sync::oneshot::channel();
    let (report, observed) = tokio::sync::oneshot::channel();
    let (resume, gate) = std::sync::mpsc::channel();
    let op = sodashitsu_persist::operation::OperationPool::new()
        .start(std::time::Duration::from_secs(10), move |ctx| {
            let parent = ParentDir::open(ctx, &root)?;
            send.send(()).unwrap();
            gate.recv().unwrap();
            report
                .send(
                    ParentDir::create_child_private(ctx, &parent, Path::new("never"))
                        .unwrap_err()
                        .kind,
                )
                .unwrap();
            Ok(())
        })
        .unwrap();
    ready.await.unwrap();
    let cancel = op.cancellation();
    cancel.cancel();
    resume.send(()).unwrap();
    assert_eq!(observed.await.unwrap(), Kind::Cancelled);
    cancel.settled().await;
    assert!(!temp.0.join("never").exists());
}
