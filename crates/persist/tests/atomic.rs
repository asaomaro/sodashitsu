#![cfg(all(feature = "io", target_os = "linux"))]
mod common;
use common::{Temp, run};
use sodashitsu_persist::{
    Kind, TargetEffect, atomic::PreparedWrite, file::ParentDir, operation::OperationPool,
};
use std::{
    fs,
    os::unix::fs::{PermissionsExt, symlink},
    path::Path,
};
#[tokio::test]
async fn replaces_whole_bytes_with_private_mode_and_cleans_temp() {
    let temp = Temp::new();
    let root = temp.0.clone();
    fs::write(root.join("state"), b"before").unwrap();
    run(move |ctx| {
        let parent = ParentDir::open(ctx, &root)?;
        let write = PreparedWrite::prepare(ctx, &parent, Path::new("state"), &vec![b'x'; 131072])?;
        assert_eq!(fs::read(root.join("state")).unwrap(), b"before");
        assert!(write.commit(ctx, None)?.replaced);
        assert_eq!(fs::read(root.join("state")).unwrap(), vec![b'x'; 131072]);
        assert_eq!(
            fs::metadata(root.join("state"))
                .unwrap()
                .permissions()
                .mode()
                & 0o777,
            0o600
        );
        assert_eq!(fs::read_dir(&root).unwrap().count(), 1);
        let second = PreparedWrite::prepare(ctx, &parent, Path::new("other"), b"no")?;
        assert_eq!(
            second.commit(ctx, None).unwrap_err().kind,
            Kind::AlreadyCommitting
        );
        assert!(!root.join("other").exists());
        Ok(())
    })
    .await
    .unwrap();
}
#[tokio::test]
async fn cancelled_after_prepare_cannot_replace_target() {
    let temp = Temp::new();
    let root = temp.0.clone();
    fs::write(root.join("state"), b"before").unwrap();
    let (entered, ready) = tokio::sync::oneshot::channel();
    let (resume, gate) = std::sync::mpsc::channel();
    let (report, observation) = tokio::sync::oneshot::channel();
    let op = OperationPool::new()
        .start(std::time::Duration::from_secs(10), move |ctx| {
            let parent = ParentDir::open(ctx, &root)?;
            let write = PreparedWrite::prepare(ctx, &parent, Path::new("state"), b"after")?;
            entered.send(()).unwrap();
            gate.recv().unwrap();
            report
                .send(write.commit(ctx, None).unwrap_err().kind)
                .unwrap();
            Ok(())
        })
        .unwrap();
    ready.await.unwrap();
    let monitor = op.cancellation();
    monitor.cancel();
    resume.send(()).unwrap();
    assert_eq!(observation.await.unwrap(), Kind::Cancelled);
    let settled = monitor.settled().await;
    assert_eq!(settled.effect, TargetEffect::None);
    assert!(!settled.cleanup_incomplete);
    assert_eq!(fs::read(temp.0.join("state")).unwrap(), b"before");
    assert_eq!(fs::read_dir(&temp.0).unwrap().count(), 1);
}
#[tokio::test]
async fn rejects_replaced_parent_before_rename_and_cleans_owned_temp() {
    let temp = Temp::new();
    let root = temp.0.clone();
    fs::create_dir(root.join("parent")).unwrap();
    run(move |ctx| {
        let path = root.join("parent");
        fs::write(path.join("state"), b"before").unwrap();
        let parent = ParentDir::open(ctx, &path)?;
        let write = PreparedWrite::prepare(ctx, &parent, Path::new("state"), b"after")?;
        fs::rename(&path, root.join("old")).unwrap();
        fs::create_dir(&path).unwrap();
        assert_eq!(
            write.commit(ctx, None).unwrap_err().kind,
            Kind::ParentChanged
        );
        assert!(!path.join("state").exists());
        assert_eq!(fs::read(root.join("old/state")).unwrap(), b"before");
        assert_eq!(fs::read_dir(root.join("old")).unwrap().count(), 1);
        Ok(())
    })
    .await
    .unwrap();
}
#[tokio::test]
async fn replaced_temp_data_is_preserved_and_reported() {
    let temp = Temp::new();
    let root = temp.0.clone();
    let result = run(move |ctx| {
        let parent = ParentDir::open(ctx, &root)?;
        let write = PreparedWrite::prepare(ctx, &parent, Path::new("state"), b"after")?;
        let tmp = fs::read_dir(&root).unwrap().next().unwrap().unwrap().path();
        fs::remove_file(tmp.join("data")).unwrap();
        fs::write(tmp.join("data"), b"foreign").unwrap();
        let e = write.commit(ctx, None).unwrap_err();
        assert_eq!(e.kind, Kind::IdentityChanged);
        assert_eq!(fs::read(tmp.join("data")).unwrap(), b"foreign");
        assert!(!root.join("state").exists());
        Err::<(), _>(e)
    })
    .await
    .unwrap_err();
    assert_eq!(result.effect, TargetEffect::None);
    assert!(result.cleanup_incomplete);
}
#[tokio::test]
async fn rename_failure_is_unknown_and_existing_symlink_is_replaced() {
    let temp = Temp::new();
    let root = temp.0.clone();
    fs::create_dir(root.join("state")).unwrap();
    let r = run(move |ctx| {
        let parent = ParentDir::open(ctx, &root)?;
        PreparedWrite::prepare(ctx, &parent, Path::new("state"), b"after")?.commit(ctx, None)
    })
    .await
    .unwrap_err();
    assert_eq!(r.effect, TargetEffect::Unknown);
    assert!(temp.0.join("state").is_dir());
    assert_eq!(fs::read_dir(&temp.0).unwrap().count(), 1);
    fs::remove_dir(temp.0.join("state")).unwrap();
    fs::write(temp.0.join("real"), b"preserve").unwrap();
    symlink("real", temp.0.join("state")).unwrap();
    let root = temp.0.clone();
    run(move |ctx| {
        let parent = ParentDir::open(ctx, &root)?;
        PreparedWrite::prepare(ctx, &parent, Path::new("state"), b"after")?.commit(ctx, None)
    })
    .await
    .unwrap();
    assert_eq!(fs::read(temp.0.join("real")).unwrap(), b"preserve");
    assert!(
        !fs::symlink_metadata(temp.0.join("state"))
            .unwrap()
            .file_type()
            .is_symlink()
    );
}
#[tokio::test]
async fn cleanup_error_after_rename_keeps_replaced_effect_and_foreign_entry() {
    let temp = Temp::new();
    let root = temp.0.clone();
    let e = run(move |ctx| {
        let parent = ParentDir::open(ctx, &root)?;
        let write = PreparedWrite::prepare(ctx, &parent, Path::new("state"), b"after")?;
        let tmp = fs::read_dir(&root).unwrap().next().unwrap().unwrap().path();
        fs::write(tmp.join("foreign"), b"keep").unwrap();
        write.commit(ctx, None)
    })
    .await
    .unwrap_err();
    assert_eq!(e.effect, TargetEffect::Replaced);
    assert!(e.cleanup_incomplete);
    assert_eq!(fs::read(temp.0.join("state")).unwrap(), b"after");
    let tmp = fs::read_dir(&temp.0)
        .unwrap()
        .map(|e| e.unwrap().path())
        .find(|p| p.is_dir())
        .unwrap();
    assert_eq!(fs::read(tmp.join("foreign")).unwrap(), b"keep");
}
