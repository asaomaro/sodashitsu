use super::*;
use std::{
    fs,
    os::unix::fs::MetadataExt,
    sync::{Condvar, Mutex, atomic::AtomicU64},
    time::Instant,
};
static NEXT: AtomicU64 = AtomicU64::new(0);
struct Fixture(PathBuf);
impl Fixture {
    fn new() -> Self {
        let path = std::env::temp_dir().join(format!(
            "soda-artifact-io-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&path).unwrap();
        fs::write(path.join("file"), b"current artifact").unwrap();
        Self(path)
    }
    fn stamp(&self) -> Stamp {
        let m = fs::metadata(self.0.join("file")).unwrap();
        Stamp::new(m.len(), m.dev(), m.ino(), m.mtime(), m.mtime_nsec() as u32).unwrap()
    }
    fn selected(&self) -> Arc<SelectedFile> {
        Arc::new(
            SelectedFile::open(
                &self.0,
                &RelativePath::parse("file").unwrap(),
                self.stamp(),
                &Cancellation::new(Duration::from_secs(10)).unwrap(),
            )
            .unwrap(),
        )
    }
}
impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}
#[derive(Clone)]
struct Block(Arc<(Mutex<bool>, Condvar)>);
impl Block {
    fn new() -> Self {
        Self(Arc::new((Mutex::new(false), Condvar::new())))
    }
    fn wait(&self) {
        let (lock, wake) = &*self.0;
        let mut released = lock.lock().unwrap();
        while !*released {
            released = wake.wait(released).unwrap();
        }
    }
    fn release(&self) {
        let (lock, wake) = &*self.0;
        *lock.lock().unwrap() = true;
        wake.notify_all();
    }
}
struct Release(Block);
impl Drop for Release {
    fn drop(&mut self) {
        self.0.release();
    }
}
async fn wait_for(mut check: impl FnMut() -> bool) {
    let until = Instant::now() + Duration::from_secs(3);
    while !check() {
        assert!(
            Instant::now() < until,
            "observable owner condition did not arrive"
        );
        tokio::time::sleep(Duration::from_millis(1)).await;
    }
}
fn blocked(owner: &Arc<IoOwner>, block: Block) -> JoinHandle<Result<Value>> {
    let owner = owner.clone();
    tokio::spawn(async move {
        owner
            .call(Work::Test(Box::new(move |cancel| {
                block.wait();
                cancel.check()?;
                Ok(Value::Bytes(vec![1]))
            })))
            .await
    })
}

#[tokio::test]
async fn actual_open_stat_and_independent_reads_use_the_owned_worker() {
    let f = Fixture::new();
    let owner = IoOwner::new().unwrap();
    let file = owner
        .open(f.0.clone(), RelativePath::parse("file").unwrap(), f.stamp())
        .await
        .unwrap();
    assert_eq!(owner.stat(file.clone()).await.unwrap(), f.stamp());
    let (a, b) = tokio::join!(owner.read(file.clone(), 0), owner.read(file.clone(), 8));
    assert_eq!(a.unwrap(), b"current artifact");
    assert_eq!(b.unwrap(), b"artifact");
    drop(file);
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
async fn active_four_queue_eight_and_busy_does_not_start_an_extra_job() {
    let owner = IoOwner::new().unwrap();
    let block = Block::new();
    let _release = Release(block.clone());
    let mut jobs = Vec::new();
    for _ in 0..limits::IO_ACTIVE {
        jobs.push(blocked(&owner, block.clone()));
    }
    wait_for(|| owner.resources().active == 4).await;
    for _ in 0..limits::IO_QUEUE {
        jobs.push(blocked(&owner, block.clone()));
    }
    wait_for(|| owner.resources().pending == 12).await;
    assert!(matches!(
        owner
            .call(Work::Test(Box::new(|_| panic!("over-budget job ran"))))
            .await,
        Err(Error::Busy)
    ));
    assert_eq!(owner.resources().active, 4);
    block.release();
    for job in jobs {
        assert!(job.await.unwrap().is_ok());
    }
    owner.shutdown().await.unwrap();
}
#[tokio::test]
async fn dropped_active_caller_cancels_but_keeps_started_work_owned_until_settled() {
    let owner = IoOwner::new().unwrap();
    let block = Block::new();
    let _release = Release(block.clone());
    let observed = Arc::new(AtomicBool::new(false));
    let flag = observed.clone();
    let held = block.clone();
    let active_owner = owner.clone();
    let caller = tokio::spawn(async move {
        active_owner
            .call(Work::Test(Box::new(move |cancel| {
                held.wait();
                flag.store(cancel.check() == Err(Error::Cancelled), Ordering::Release);
                Ok(Value::Bytes(vec![1]))
            })))
            .await
    });
    wait_for(|| owner.resources().active == 1).await;
    caller.abort();
    assert!(matches!(caller.await, Err(error) if error.is_cancelled()));
    assert_eq!(owner.resources().pending, 1);
    assert_eq!(owner.resources().active, 1);
    block.release();
    wait_for(|| owner.resources().pending == 0 && owner.resources().active == 0).await;
    assert!(observed.load(Ordering::Acquire));
    owner.shutdown().await.unwrap();
}
#[tokio::test]
async fn dropped_queued_caller_is_never_executed_and_releases_its_slot() {
    let owner = IoOwner::new().unwrap();
    let block = Block::new();
    let _release = Release(block.clone());
    let mut active = Vec::new();
    for _ in 0..4 {
        active.push(blocked(&owner, block.clone()));
    }
    wait_for(|| owner.resources().active == 4).await;
    let ran = Arc::new(AtomicBool::new(false));
    let flag = ran.clone();
    let queued_owner = owner.clone();
    let queued = tokio::spawn(async move {
        queued_owner
            .call(Work::Test(Box::new(move |_| {
                flag.store(true, Ordering::Release);
                Ok(Value::Bytes(vec![]))
            })))
            .await
    });
    wait_for(|| owner.resources().pending == 5).await;
    queued.abort();
    assert!(matches!(queued.await, Err(error) if error.is_cancelled()));
    block.release();
    for task in active {
        assert!(task.await.unwrap().is_ok());
    }
    wait_for(|| owner.resources().pending == 0).await;
    assert!(!ran.load(Ordering::Acquire));
    owner.shutdown().await.unwrap();
}
#[tokio::test]
async fn shutdown_rejects_queued_and_new_calls_but_waits_for_started_syscalls() {
    let owner = IoOwner::new().unwrap();
    let block = Block::new();
    let _release = Release(block.clone());
    let mut jobs = Vec::new();
    for _ in 0..4 {
        jobs.push(blocked(&owner, block.clone()));
    }
    wait_for(|| owner.resources().active == 4).await;
    let queued = blocked(&owner, block.clone());
    wait_for(|| owner.resources().pending == 5).await;
    let shutdown_owner = owner.clone();
    let shutdown = tokio::spawn(async move { shutdown_owner.shutdown().await });
    wait_for(|| owner.resources().closed && owner.resources().pending == 4).await;
    assert!(matches!(queued.await.unwrap(), Err(Error::Closed)));
    assert!(!shutdown.is_finished());
    assert!(matches!(
        owner
            .call(Work::Test(Box::new(|_| panic!("closed job ran"))))
            .await,
        Err(Error::Closed)
    ));
    block.release();
    for job in jobs {
        assert!(matches!(job.await.unwrap(), Err(Error::Cancelled)));
    }
    shutdown.await.unwrap().unwrap();
    assert_eq!(owner.resources().pending, 0);
    assert_eq!(owner.resources().active, 0);
}
#[tokio::test]
async fn late_opened_file_is_dropped_when_its_caller_has_gone() {
    let f = Fixture::new();
    let file = f.selected();
    let weak = Arc::downgrade(&file);
    let owner = IoOwner::new().unwrap();
    let block = Block::new();
    let _release = Release(block.clone());
    let held = block.clone();
    let caller_owner = owner.clone();
    let caller = tokio::spawn(async move {
        caller_owner
            .call(Work::Test(Box::new(move |_| {
                held.wait();
                Ok(Value::Opened(file))
            })))
            .await
    });
    wait_for(|| owner.resources().active == 1).await;
    caller.abort();
    assert!(matches!(caller.await, Err(error) if error.is_cancelled()));
    assert!(weak.upgrade().is_some());
    block.release();
    wait_for(|| owner.resources().pending == 0 && owner.resources().active == 0).await;
    assert!(weak.upgrade().is_none());
    owner.shutdown().await.unwrap();
}
#[tokio::test]
async fn worker_panic_faults_owner_and_joins_other_started_jobs() {
    let owner = IoOwner::new().unwrap();
    let block = Block::new();
    let _release = Release(block.clone());
    let active = blocked(&owner, block.clone());
    wait_for(|| owner.resources().active == 1).await;
    assert!(matches!(
        owner
            .call(Work::Test(Box::new(|_| panic!("private fixture panic"))))
            .await,
        Err(Error::Internal)
    ));
    wait_for(|| owner.resources().closed).await;
    block.release();
    assert!(matches!(active.await.unwrap(), Err(Error::Cancelled)));
    assert_eq!(owner.shutdown().await, Err(Error::Internal));
    assert_eq!(owner.resources().pending, 0);
    assert_eq!(owner.resources().active, 0);
}
#[tokio::test]
async fn cancelled_shutdown_waiter_does_not_detach_the_manager_or_lose_join() {
    let owner = IoOwner::new().unwrap();
    let block = Block::new();
    let _release = Release(block.clone());
    let active = blocked(&owner, block.clone());
    wait_for(|| owner.resources().active == 1).await;
    let first_owner = owner.clone();
    let first = tokio::spawn(async move { first_owner.shutdown().await });
    wait_for(|| owner.resources().closed).await;
    first.abort();
    assert!(first.await.unwrap_err().is_cancelled());
    assert_eq!(owner.resources().active, 1);
    block.release();
    let _ = active.await.unwrap();
    owner.shutdown().await.unwrap();
    assert_eq!(owner.resources().pending, 0);
}
#[tokio::test]
async fn deadline_returns_to_caller_without_claiming_started_work_has_finished() {
    let owner = IoOwner::new().unwrap();
    let block = Block::new();
    let _release = Release(block.clone());
    let active = blocked(&owner, block.clone());
    wait_for(|| owner.resources().active == 1).await;
    assert!(matches!(active.await.unwrap(), Err(Error::Cancelled)));
    assert_eq!(owner.resources().pending, 1);
    assert_eq!(owner.resources().active, 1);
    block.release();
    wait_for(|| owner.resources().pending == 0 && owner.resources().active == 0).await;
    owner.shutdown().await.unwrap();
}

#[tokio::test]
async fn opaque_hold_survives_cancel_until_worker_and_active_slot_settle() {
    struct Hold {
        counts: Arc<Counts>,
        dropped_after_active: Arc<AtomicBool>,
    }
    impl Drop for Hold {
        fn drop(&mut self) {
            self.dropped_after_active.store(
                self.counts.active.load(Ordering::Acquire) == 0,
                Ordering::Release,
            );
        }
    }
    let owner = IoOwner::new().unwrap();
    let block = Block::new();
    let _release = Release(block.clone());
    let flag = Arc::new(AtomicBool::new(false));
    let hold = Arc::new(Hold {
        counts: owner.counts.clone(),
        dropped_after_active: flag.clone(),
    });
    let weak = Arc::downgrade(&hold);
    let job_owner = owner.clone();
    let task = tokio::spawn(async move {
        job_owner
            .call_owned(
                Work::Test(Box::new(move |cancel| {
                    block.wait();
                    cancel.check()?;
                    Ok(Value::Bytes(vec![]))
                })),
                Some(hold),
            )
            .await
    });
    wait_for(|| owner.resources().active == 1).await;
    task.abort();
    let _ = task.await;
    assert!(weak.upgrade().is_some());
    assert!(!flag.load(Ordering::Acquire));
    _release.0.release();
    wait_for(|| weak.upgrade().is_none()).await;
    assert!(flag.load(Ordering::Acquire));
    owner.shutdown().await.unwrap();
}
