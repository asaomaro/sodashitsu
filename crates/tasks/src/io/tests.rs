use super::*;
use std::{
    sync::{
        Condvar, Mutex,
        atomic::{AtomicBool, AtomicUsize},
    },
    time::Instant,
};
#[derive(Clone)]
struct Block(Arc<BlockState>);
struct BlockState {
    released: Mutex<bool>,
    wake: Condvar,
    entered: AtomicUsize,
}
impl Block {
    fn new() -> Self {
        Self(Arc::new(BlockState {
            released: Mutex::new(false),
            wake: Condvar::new(),
            entered: AtomicUsize::new(0),
        }))
    }
    fn wait(&self) {
        let mut ready = self.0.released.lock().unwrap();
        self.0.entered.fetch_add(1, Ordering::Release);
        while !*ready {
            ready = self.0.wake.wait(ready).unwrap();
        }
    }
    fn entered(&self) -> usize {
        self.0.entered.load(Ordering::Acquire)
    }
    fn release(&self) {
        *self.0.released.lock().unwrap() = true;
        self.0.wake.notify_all();
    }
}
struct Release(Block);
impl Drop for Release {
    fn drop(&mut self) {
        self.0.release();
    }
}
async fn wait(mut check: impl FnMut() -> bool) {
    let until = Instant::now() + Duration::from_secs(3);
    while !check() {
        assert!(Instant::now() < until, "owned task IO condition absent");
        tokio::time::sleep(Duration::from_millis(1)).await;
    }
}
fn blocked(owner: &Arc<IoOwner>, block: Block) -> JoinHandle<Result<Value>> {
    let owner = owner.clone();
    tokio::spawn(async move {
        owner
            .call(Work::Test(Box::new(move |cancel| {
                block.wait();
                cancel.check().map_err(artifact)?;
                Ok(Value::Test)
            })))
            .await
    })
}
#[tokio::test]
async fn active_two_queue_eight_and_busy_never_runs_extra_work() {
    let owner = IoOwner::new().unwrap();
    let block = Block::new();
    let _release = Release(block.clone());
    let mut jobs = Vec::new();
    for _ in 0..2 {
        jobs.push(blocked(&owner, block.clone()));
    }
    wait(|| owner.resources().active == 2).await;
    for _ in 0..8 {
        jobs.push(blocked(&owner, block.clone()));
    }
    wait(|| owner.resources().pending == 10).await;
    assert!(matches!(
        owner
            .call(Work::Test(Box::new(|_| panic!("excess work ran"))))
            .await,
        Err(Error::Busy)
    ));
    assert_eq!(owner.resources().active, 2);
    block.release();
    for job in jobs {
        assert!(job.await.unwrap().is_ok());
    }
    owner.shutdown().await.unwrap();
    assert_eq!(
        owner.resources(),
        Resources {
            pending: 0,
            active: 0,
            closed: true
        }
    );
    owner.shutdown().await.unwrap();
}
#[tokio::test]
async fn queued_caller_drop_cancels_before_side_effect() {
    let owner = IoOwner::new().unwrap();
    let block = Block::new();
    let _release = Release(block.clone());
    let mut jobs = Vec::new();
    for _ in 0..2 {
        jobs.push(blocked(&owner, block.clone()));
    }
    wait(|| owner.resources().active == 2).await;
    let ran = Arc::new(AtomicBool::new(false));
    let flag = ran.clone();
    let other = owner.clone();
    let queued = tokio::spawn(async move {
        other
            .call(Work::Test(Box::new(move |_| {
                flag.store(true, Ordering::Release);
                Ok(Value::Test)
            })))
            .await
    });
    wait(|| owner.resources().pending == 3).await;
    queued.abort();
    assert!(matches!(queued.await, Err(error) if error.is_cancelled()));
    block.release();
    for job in jobs {
        assert!(job.await.unwrap().is_ok());
    }
    wait(|| owner.resources().pending == 0).await;
    assert!(!ran.load(Ordering::Acquire));
    owner.shutdown().await.unwrap();
}
#[tokio::test]
async fn shutdown_rejects_queue_and_new_calls_but_joins_actual_blocking_jobs() {
    let owner = IoOwner::new().unwrap();
    let block = Block::new();
    let _release = Release(block.clone());
    let mut jobs = Vec::new();
    for _ in 0..2 {
        jobs.push(blocked(&owner, block.clone()));
    }
    wait(|| block.entered() == 2).await;
    let queued = blocked(&owner, block.clone());
    wait(|| owner.resources().pending == 3).await;
    let other = owner.clone();
    let shutdown = tokio::spawn(async move { other.shutdown().await });
    wait(|| owner.resources().closed && owner.resources().pending == 2).await;
    assert!(matches!(queued.await.unwrap(), Err(Error::Closed)));
    assert!(!shutdown.is_finished());
    assert!(matches!(
        owner.kinds(OsString::new()).await,
        Err(Error::Closed)
    ));
    block.release();
    for job in jobs {
        assert!(matches!(job.await.unwrap(), Err(Error::Cancelled)));
    }
    shutdown.await.unwrap().unwrap();
    assert_eq!(owner.resources().active, 0);
    assert_eq!(owner.resources().pending, 0);
}
#[tokio::test]
async fn cancelled_shutdown_waiter_keeps_join_for_next_waiter() {
    let owner = IoOwner::new().unwrap();
    let block = Block::new();
    let _release = Release(block.clone());
    let active = blocked(&owner, block.clone());
    wait(|| block.entered() == 1).await;
    let other = owner.clone();
    let first = tokio::spawn(async move { other.shutdown().await });
    wait(|| owner.resources().closed).await;
    first.abort();
    assert!(first.await.unwrap_err().is_cancelled());
    assert_eq!(owner.resources().active, 1);
    block.release();
    assert!(matches!(active.await.unwrap(), Err(Error::Cancelled)));
    owner.shutdown().await.unwrap();
    assert_eq!(owner.resources().pending, 0);
}
#[tokio::test]
async fn deadline_does_not_claim_started_syscall_has_ended() {
    let owner = IoOwner::new().unwrap();
    let block = Block::new();
    let _release = Release(block.clone());
    let active = blocked(&owner, block.clone());
    wait(|| owner.resources().active == 1).await;
    assert!(matches!(active.await.unwrap(), Err(Error::Cancelled)));
    assert_eq!(owner.resources().active, 1);
    assert_eq!(owner.resources().pending, 1);
    block.release();
    wait(|| owner.resources().active == 0 && owner.resources().pending == 0).await;
    owner.shutdown().await.unwrap();
}
#[tokio::test]
async fn worker_panic_closes_owner_and_joins_other_actual_work() {
    let owner = IoOwner::new().unwrap();
    let block = Block::new();
    let _release = Release(block.clone());
    let active = blocked(&owner, block.clone());
    wait(|| owner.resources().active == 1).await;
    assert!(matches!(
        owner
            .call(Work::Test(Box::new(|_| panic!("private task test panic"))))
            .await,
        Err(Error::Internal)
    ));
    wait(|| owner.resources().closed).await;
    block.release();
    assert!(matches!(active.await.unwrap(), Err(Error::Cancelled)));
    assert_eq!(owner.shutdown().await, Err(Error::Internal));
    assert_eq!(owner.resources().pending, 0);
}
#[tokio::test]
async fn actual_prepare_revalidate_and_kinds_flow_through_owned_io() {
    use std::{fs, os::unix::fs::PermissionsExt};
    let root = std::env::temp_dir().join(format!("soda-task-io-{}", std::process::id()));
    fs::create_dir(&root).unwrap();
    struct Cleanup(PathBuf);
    impl Drop for Cleanup {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }
    let _cleanup = Cleanup(root.clone());
    fs::create_dir(root.join("bin")).unwrap();
    fs::write(root.join("bin/codex"), "#!/bin/sh\nexit 0\n").unwrap();
    fs::set_permissions(root.join("bin/codex"), fs::Permissions::from_mode(0o700)).unwrap();
    fs::write(root.join("task.md"), "owned task IO").unwrap();
    let owner = IoOwner::new().unwrap();
    let path = root.join("bin").into_os_string();
    let found = owner.kinds(path.clone()).await.unwrap();
    assert!(found.available(Kind::Codex));
    assert!(!found.available(Kind::Muse));
    let prepared = owner
        .prepare(
            root.clone(),
            RelativePath::parse("task.md").unwrap(),
            Kind::Codex,
            path.clone(),
        )
        .await
        .unwrap();
    let prepared = owner.revalidate(prepared, path).await.unwrap();
    assert!(
        prepared
            .into_launch()
            .args()
            .last()
            .unwrap()
            .to_str()
            .unwrap()
            .ends_with("owned task IO")
    );
    owner.shutdown().await.unwrap();
    assert_eq!(owner.resources().pending, 0);
}

#[tokio::test]
async fn late_owned_directory_is_retained_until_actual_work_finishes_then_dropped() {
    let owner = IoOwner::new().unwrap();
    let block = Block::new();
    let _release = Release(block.clone());
    use std::{fs, os::unix::fs::PermissionsExt};
    let root =
        std::env::temp_dir().join(format!("soda-task-late-directory-{}", std::process::id()));
    fs::create_dir(&root).unwrap();
    struct Cleanup(PathBuf);
    impl Drop for Cleanup {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }
    let _cleanup = Cleanup(root.clone());
    fs::create_dir(root.join("bin")).unwrap();
    fs::write(root.join("bin/codex"), "#!/bin/sh\nexit 0\n").unwrap();
    fs::set_permissions(root.join("bin/codex"), fs::Permissions::from_mode(0o700)).unwrap();
    fs::write(root.join("task.md"), "late owned directory payload").unwrap();
    let prepared = owner
        .prepare(
            root.clone(),
            RelativePath::parse("task.md").unwrap(),
            Kind::Codex,
            root.join("bin").into_os_string(),
        )
        .await
        .unwrap();
    let payload = Arc::new(prepared.into_launch());
    let weak = Arc::downgrade(&payload);
    let entered = Arc::new(AtomicBool::new(false));
    let enter = entered.clone();
    let held = block.clone();
    let other = owner.clone();
    let caller = tokio::spawn(async move {
        other
            .call(Work::Test(Box::new(move |_| {
                enter.store(true, Ordering::Release);
                held.wait();
                assert!(std::fs::metadata(payload.cwd()).unwrap().is_dir());
                Ok(Value::Test)
            })))
            .await
    });
    wait(|| entered.load(Ordering::Acquire)).await;
    caller.abort();
    assert!(matches!(caller.await,Err(e) if e.is_cancelled()));
    assert!(weak.upgrade().is_some());
    block.release();
    wait(|| owner.resources().active == 0 && owner.resources().pending == 0).await;
    assert!(weak.upgrade().is_none());
    owner.shutdown().await.unwrap();
}
