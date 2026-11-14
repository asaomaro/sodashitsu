#[cfg(target_os = "linux")]
mod linux {
    use sodashitsu_persist::{
        Error, Kind, Result, Stage, TargetEffect,
        atomic::PreparedWrite,
        file::{BoundedFile, ParentDir, ReadPolicy},
        lock::{LockLease, LockOptions},
        operation::{OperationPool, Outcome},
    };
    use std::{
        path::{Path, PathBuf},
        time::Duration,
    };
    fn failure() -> Error {
        Error::new(Kind::WorkerLost, Stage::Operation)
    }
    async fn finished<T>(op: sodashitsu_persist::operation::Operation<T>) -> Result<T> {
        match op.wait().await {
            Outcome::Finished(r) => r,
            _ => Err(failure()),
        }
    }
    pub async fn run() -> Result<()> {
        let root = PathBuf::from(std::env::args_os().nth(1).ok_or_else(failure)?);
        let pool = OperationPool::new();
        let path = root.clone();
        finished(pool.start(Duration::from_secs(10), move |ctx| {
            let parent = ParentDir::open(ctx, &path)?;
            PreparedWrite::prepare(ctx, &parent, Path::new("state"), b"before")?.commit(ctx, None)
        })?)
        .await?;
        let path = root.clone();
        finished(pool.start(Duration::from_secs(10), move |ctx| {
            let parent = ParentDir::open(ctx, &path)?;
            let lease =
                LockLease::acquire(ctx, &parent, Path::new("state"), LockOptions::default())?;
            assert_eq!(
                BoundedFile::open_at(ctx, &parent, Path::new("state"), ReadPolicy::private(128)?)?
                    .read(ctx)?,
                b"before"
            );
            PreparedWrite::prepare(ctx, &parent, Path::new("state"), b"locked")?
                .commit(ctx, Some(&lease))?;
            lease.release()
        })?)
        .await?;
        let path = root.clone();
        let (entered, ready) = tokio::sync::oneshot::channel();
        let (resume, gate) = std::sync::mpsc::channel();
        let op = pool.start(Duration::from_secs(10), move |ctx| {
            let parent = ParentDir::open(ctx, &path)?;
            let write =
                PreparedWrite::prepare(ctx, &parent, Path::new("state"), b"must-not-commit")?;
            let _ = entered.send(());
            let _ = gate.recv();
            write.commit(ctx, None)
        })?;
        tokio::time::timeout(Duration::from_secs(5), ready)
            .await
            .map_err(|_| failure())?
            .map_err(|_| failure())?;
        let monitor = op.cancellation();
        monitor.cancel();
        assert!(matches!(op.wait().await, Outcome::Cancelled(_)));
        let _ = resume.send(());
        let settled = tokio::time::timeout(Duration::from_secs(5), monitor.settled())
            .await
            .map_err(|_| failure())?;
        assert_eq!(settled.effect, TargetEffect::None);
        assert!(!settled.cleanup_incomplete);
        assert_eq!(
            std::fs::read(root.join("state")).map_err(|e| Error::from_io(e, Stage::Read))?,
            b"locked"
        );
        let path = root.clone();
        let (entered, ready) = tokio::sync::oneshot::channel();
        let (resume, gate) = std::sync::mpsc::channel();
        let op = pool.start(Duration::from_secs(1), move |ctx| {
            let parent = ParentDir::open(ctx, &path)?;
            let report = PreparedWrite::prepare(ctx, &parent, Path::new("state"), b"final")?
                .commit(ctx, None)?;
            let _ = entered.send(());
            let _ = gate.recv();
            Ok(report)
        })?;
        tokio::time::timeout(Duration::from_secs(5), ready)
            .await
            .map_err(|_| failure())?
            .map_err(|_| failure())?;
        let Outcome::CommitInProgress(pending) = op.wait().await else {
            return Err(failure());
        };
        let _ = resume.send(());
        assert!(pending.wait().await?.replaced);
        assert_eq!(
            std::fs::read(root.join("state")).map_err(|e| Error::from_io(e, Stage::Read))?,
            b"final"
        );
        assert_eq!(
            std::fs::read_dir(&root)
                .map_err(|e| Error::from_io(e, Stage::Read))?
                .count(),
            1
        );
        assert_eq!(pool.in_flight(), 0);
        println!("persistence_smoke: read/lock/replace/cancel/pending/cleanup passed");
        Ok(())
    }
}
#[cfg(target_os = "linux")]
#[tokio::main(flavor = "current_thread")]
async fn main() -> Result<(), sodashitsu_persist::Error> {
    linux::run().await
}
#[cfg(not(target_os = "linux"))]
fn main() {
    eprintln!("unsupported persistence platform");
    std::process::exit(2)
}
