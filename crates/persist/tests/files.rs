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
