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

#[tokio::test]
async fn guarded_commit_preserves_a_manually_changed_target_on_condition_failure() {
    use sodashitsu_persist::{Error, Stage, atomic::CommitMode};
    let temp = Temp::new();
    let root = temp.0.clone();
    fs::write(root.join("state"), b"before").unwrap();
    let error = run(move |ctx| {
        let parent = ParentDir::open(ctx, &root)?;
        let write = PreparedWrite::prepare(ctx, &parent, Path::new("state"), b"replacement")?;
        fs::write(root.join("state"), b"manual").unwrap();
        write.commit_with_check(ctx, None, CommitMode::Replace, || {
            if fs::read(root.join("state")).unwrap() != b"before" {
                return Err(Error::new(Kind::ConditionChanged, Stage::Commit));
            }
            Ok(())
        })
    })
    .await
    .unwrap_err();
    assert_eq!(error.kind, Kind::ConditionChanged);
    assert_eq!(error.effect, TargetEffect::None);
    assert!(!error.cleanup_incomplete);
    assert_eq!(fs::read(temp.0.join("state")).unwrap(), b"manual");
    assert_eq!(fs::read_dir(&temp.0).unwrap().count(), 1);
}
#[cfg(target_env = "gnu")]
#[tokio::test]
async fn create_only_publishes_private_bytes_and_never_replaces_a_late_foreign_file() {
    use sodashitsu_persist::atomic::CommitMode;
    let temp = Temp::new();
    let root = temp.0.clone();
    run(move |ctx| {
        let parent = ParentDir::open(ctx, &root)?;
        PreparedWrite::prepare(ctx, &parent, Path::new("new"), b"ours")?.commit_with_check(
            ctx,
            None,
            CommitMode::CreateOnly,
            || Ok(()),
        )
    })
    .await
    .unwrap();
    assert_eq!(fs::read(temp.0.join("new")).unwrap(), b"ours");
    assert_eq!(
        fs::metadata(temp.0.join("new"))
            .unwrap()
            .permissions()
            .mode()
            & 0o777,
        0o600
    );
    let root = temp.0.clone();
    let error = run(move |ctx| {
        let parent = ParentDir::open(ctx, &root)?;
        let write = PreparedWrite::prepare(ctx, &parent, Path::new("state"), b"replacement")?;
        write.commit_with_check(ctx, None, CommitMode::CreateOnly, || {
            assert!(!root.join("state").exists());
            // A separate writer appears after the predicate's observation.
            std::thread::scope(|scope| {
                scope
                    .spawn(|| fs::write(root.join("state"), b"foreign"))
                    .join()
                    .unwrap()
                    .unwrap();
            });
            Ok(())
        })
    })
    .await
    .unwrap_err();
    assert_eq!(error.kind, Kind::ConditionChanged);
    assert_eq!(error.effect, TargetEffect::None);
    assert!(!error.cleanup_incomplete);
    assert_eq!(fs::read(temp.0.join("state")).unwrap(), b"foreign");
    assert_eq!(fs::read_dir(&temp.0).unwrap().count(), 2);
}
#[tokio::test]
async fn guarded_commit_rechecks_a_lease_after_a_blocking_predicate() {
    use sodashitsu_persist::{
        atomic::CommitMode,
        lock::{LockLease, LockOptions},
    };
    let temp = Temp::new();
    let root = temp.0.clone();
    fs::write(root.join("state"), b"before").unwrap();
    let error = run(move |ctx| {
        let parent = ParentDir::open(ctx, &root)?;
        let lease = LockLease::acquire(ctx, &parent, Path::new("state"), LockOptions::default())?;
        let write = PreparedWrite::prepare(ctx, &parent, Path::new("state"), b"replacement")?;
        write.commit_with_check(ctx, Some(&lease), CommitMode::Replace, || {
            // Identical mark, different lock inode: the former verification is stale.
            std::thread::scope(|scope| {
                scope
                    .spawn(|| {
                        let mark = fs::read(root.join("state.lock")).unwrap();
                        fs::remove_file(root.join("state.lock")).unwrap();
                        fs::write(root.join("state.lock"), mark).unwrap();
                    })
                    .join()
                    .unwrap();
            });
            Ok(())
        })
    })
    .await
    .unwrap_err();
    assert_eq!(error.kind, Kind::LockLost);
    assert_eq!(error.effect, TargetEffect::None);
    assert!(error.cleanup_incomplete);
    assert_eq!(fs::read(temp.0.join("state")).unwrap(), b"before");
    assert!(temp.0.join("state.lock").is_file());
}
#[cfg(not(target_env = "gnu"))]
#[tokio::test]
async fn unsupported_create_only_never_invokes_the_predicate_or_replaces_any_file() {
    use sodashitsu_persist::atomic::CommitMode;
    let temp = Temp::new();
    let root = temp.0.clone();
    let error = run(move |ctx| {
        let parent = ParentDir::open(ctx, &root)?;
        PreparedWrite::prepare(ctx, &parent, Path::new("state"), b"ours")?.commit_with_check(
            ctx,
            None,
            CommitMode::CreateOnly,
            || panic!("unsupported predicate must not run"),
        )
    })
    .await
    .unwrap_err();
    assert_eq!(error.kind, Kind::Unsupported);
    assert_eq!(error.effect, TargetEffect::None);
    assert_eq!(fs::read_dir(&temp.0).unwrap().count(), 0);
}
