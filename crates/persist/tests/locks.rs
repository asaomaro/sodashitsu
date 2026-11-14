#![cfg(all(feature = "io", target_os = "linux"))]
mod common;
use common::{Temp, run};
use sodashitsu_persist::{
    Kind, TargetEffect,
    atomic::PreparedWrite,
    file::{BoundedFile, ParentDir, ReadPolicy},
    lock::{LockLease, LockOptions},
    operation::{OperationPool, Outcome},
};
use std::{fs, os::unix::fs::symlink, path::Path, time::Duration};
#[tokio::test]
async fn lease_covers_read_modify_replace_and_releases() {
    let temp = Temp::new();
    let root = temp.0.clone();
    fs::write(root.join("state"), b"before").unwrap();
    run(move |ctx| {
        let parent = ParentDir::open(ctx, &root)?;
        let lease = LockLease::acquire(ctx, &parent, Path::new("state"), LockOptions::default())?;
        assert_eq!(
            BoundedFile::open_at(ctx, &parent, Path::new("state"), ReadPolicy::private(128)?)?
                .read(ctx)?,
            b"before"
        );
        PreparedWrite::prepare(ctx, &parent, Path::new("state"), b"after")?
            .commit(ctx, Some(&lease))?;
        lease.release()?;
        assert!(!root.join("state.lock").exists());
        Ok(())
    })
    .await
    .unwrap();
}
#[tokio::test]
async fn foreign_mark_is_not_removed_and_cannot_authorize_commit() {
    let temp = Temp::new();
    let root = temp.0.clone();
    fs::write(root.join("state"), b"before").unwrap();
    let e = run(move |ctx| {
        let parent = ParentDir::open(ctx, &root)?;
        let lease = LockLease::acquire(ctx, &parent, Path::new("state"), LockOptions::default())?;
        fs::write(root.join("state.lock"), b"foreign").unwrap();
        PreparedWrite::prepare(ctx, &parent, Path::new("state"), b"after")?
            .commit(ctx, Some(&lease))
    })
    .await
    .unwrap_err();
    assert_eq!(e.kind, Kind::LockLost);
    assert_eq!(e.effect, TargetEffect::None);
    assert!(e.cleanup_incomplete);
    assert_eq!(fs::read(temp.0.join("state.lock")).unwrap(), b"foreign");
    assert_eq!(fs::read(temp.0.join("state")).unwrap(), b"before");
}
#[tokio::test]
async fn replacement_inode_is_not_removed_even_with_same_mark() {
    let temp = Temp::new();
    let root = temp.0.clone();
    let e = run(move |ctx| {
        let parent = ParentDir::open(ctx, &root)?;
        let lease = LockLease::acquire(ctx, &parent, Path::new("state"), LockOptions::default())?;
        let mark = fs::read(root.join("state.lock")).unwrap();
        fs::remove_file(root.join("state.lock")).unwrap();
        fs::write(root.join("state.lock"), mark).unwrap();
        assert_eq!(lease.verify(ctx).unwrap_err().kind, Kind::LockLost);
        lease.release()
    })
    .await
    .unwrap_err();
    assert_eq!(e.kind, Kind::LockLost);
    assert!(temp.0.join("state.lock").is_file());
}
#[tokio::test]
async fn wrong_target_lease_refuses_before_rename() {
    let temp = Temp::new();
    let root = temp.0.clone();
    let e = run(move |ctx| {
        let parent = ParentDir::open(ctx, &root)?;
        let lease = LockLease::acquire(ctx, &parent, Path::new("other"), LockOptions::default())?;
        PreparedWrite::prepare(ctx, &parent, Path::new("state"), b"after")?
            .commit(ctx, Some(&lease))
    })
    .await
    .unwrap_err();
    assert_eq!(e.kind, Kind::LockLost);
    assert_eq!(e.effect, TargetEffect::None);
    assert_eq!(fs::read_dir(&temp.0).unwrap().count(), 0);
}
#[tokio::test]
async fn active_flock_is_not_stolen_even_when_stale_threshold_zero() {
    let temp = Temp::new();
    let root = temp.0.clone();
    let pool = OperationPool::new();
    let (entered, ready) = tokio::sync::oneshot::channel();
    let (resume, gate) = std::sync::mpsc::channel();
    let holder = pool
        .start(Duration::from_secs(10), move |ctx| {
            let parent = ParentDir::open(ctx, &root)?;
            let lease =
                LockLease::acquire(ctx, &parent, Path::new("state"), LockOptions::default())?;
            entered.send(()).unwrap();
            let _ = gate.recv();
            lease.release()
        })
        .unwrap();
    ready.await.unwrap();
    let mark = fs::read(temp.0.join("state.lock")).unwrap();
    let root = temp.0.clone();
    let contender = pool
        .start(Duration::from_millis(80), move |ctx| {
            let parent = ParentDir::open(ctx, &root)?;
            LockLease::acquire(
                ctx,
                &parent,
                Path::new("state"),
                LockOptions {
                    retry: Duration::from_millis(5),
                    stale_after: Duration::ZERO,
                },
            )?;
            Ok(())
        })
        .unwrap();
    let monitor = contender.cancellation();
    assert!(matches!(contender.wait().await, Outcome::TimedOut(_)));
    monitor.settled().await;
    assert_eq!(fs::read(temp.0.join("state.lock")).unwrap(), mark);
    resume.send(()).unwrap();
    assert!(matches!(holder.wait().await, Outcome::Finished(Ok(()))));
    assert!(!temp.0.join("state.lock").exists());
}
#[tokio::test]
async fn stale_abandoned_lock_recovered_but_symlink_and_large_lock_rejected() {
    let temp = Temp::new();
    let root = temp.0.clone();
    fs::write(root.join("state.lock"), b"abandoned").unwrap();
    run(move |ctx| {
        let parent = ParentDir::open(ctx, &root)?;
        let lease = LockLease::acquire(
            ctx,
            &parent,
            Path::new("state"),
            LockOptions {
                retry: Duration::from_millis(1),
                stale_after: Duration::ZERO,
            },
        )?;
        lease.release()?;
        assert!(!root.join("state.lock").exists());
        symlink("outside", root.join("state.lock")).unwrap();
        assert_eq!(
            LockLease::acquire(ctx, &parent, Path::new("state"), LockOptions::default())
                .unwrap_err()
                .kind,
            Kind::Symlink
        );
        fs::remove_file(root.join("state.lock")).unwrap();
        fs::write(root.join("state.lock"), [b'x'; 129]).unwrap();
        assert_eq!(
            LockLease::acquire(ctx, &parent, Path::new("state"), LockOptions::default())
                .unwrap_err()
                .kind,
            Kind::TooLarge
        );
        Ok(())
    })
    .await
    .unwrap();
    assert_eq!(fs::read(temp.0.join("state.lock")).unwrap().len(), 129);
}
#[tokio::test]
async fn cancellation_releases_owned_lease_when_worker_returns() {
    let temp = Temp::new();
    let root = temp.0.clone();
    let (entered, ready) = tokio::sync::oneshot::channel();
    let (resume, gate) = std::sync::mpsc::channel();
    let op = OperationPool::new()
        .start(Duration::from_secs(10), move |ctx| {
            let parent = ParentDir::open(ctx, &root)?;
            let lease =
                LockLease::acquire(ctx, &parent, Path::new("state"), LockOptions::default())?;
            entered.send(()).unwrap();
            let _ = gate.recv();
            lease.release()
        })
        .unwrap();
    ready.await.unwrap();
    let monitor = op.cancellation();
    monitor.cancel();
    assert!(temp.0.join("state.lock").exists());
    resume.send(()).unwrap();
    let settled = monitor.settled().await;
    assert!(!settled.cleanup_incomplete);
    assert!(!temp.0.join("state.lock").exists());
}
#[tokio::test]
async fn wrong_parent_lease_and_invalid_retry_refuse() {
    let temp = Temp::new();
    let root = temp.0.clone();
    fs::create_dir(root.join("a")).unwrap();
    fs::create_dir(root.join("b")).unwrap();
    let e = run(move |ctx| {
        let a = ParentDir::open(ctx, &root.join("a"))?;
        let b = ParentDir::open(ctx, &root.join("b"))?;
        assert_eq!(
            LockLease::acquire(
                ctx,
                &a,
                Path::new("state"),
                LockOptions {
                    retry: Duration::ZERO,
                    ..LockOptions::default()
                }
            )
            .unwrap_err()
            .kind,
            Kind::InvalidLimit
        );
        let lease = LockLease::acquire(ctx, &a, Path::new("state"), LockOptions::default())?;
        PreparedWrite::prepare(ctx, &b, Path::new("state"), b"no")?.commit(ctx, Some(&lease))
    })
    .await
    .unwrap_err();
    assert_eq!(e.kind, Kind::LockLost);
    assert_eq!(e.effect, TargetEffect::None);
    assert_eq!(fs::read_dir(temp.0.join("a")).unwrap().count(), 0);
    assert_eq!(fs::read_dir(temp.0.join("b")).unwrap().count(), 0);
}
#[tokio::test]
async fn lost_lock_permissions_preserve_lock_and_refuse_commit() {
    use std::os::unix::fs::PermissionsExt;
    let temp = Temp::new();
    let root = temp.0.clone();
    let e = run(move |ctx| {
        let parent = ParentDir::open(ctx, &root)?;
        let lease = LockLease::acquire(ctx, &parent, Path::new("state"), LockOptions::default())?;
        fs::set_permissions(root.join("state.lock"), fs::Permissions::from_mode(0o666)).unwrap();
        PreparedWrite::prepare(ctx, &parent, Path::new("state"), b"never")?
            .commit(ctx, Some(&lease))
    })
    .await
    .unwrap_err();
    assert_eq!(e.kind, Kind::Permissions);
    assert_eq!(e.effect, TargetEffect::None);
    assert!(e.cleanup_incomplete);
    assert!(temp.0.join("state.lock").exists());
    assert!(!temp.0.join("state").exists());
}
