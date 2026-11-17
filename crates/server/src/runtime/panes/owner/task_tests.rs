use super::*;
use crate::runtime::lifecycle::Clients;
use sodashitsu_tasks::{Cancellation, Kind, Prepared, RelativePath};
use std::{
    fs,
    os::unix::fs::{MetadataExt, PermissionsExt, symlink},
    path::{Path, PathBuf},
    sync::{
        Condvar, Mutex,
        atomic::{AtomicBool, Ordering},
    },
};
pub(super) struct Gate {
    entered: AtomicBool,
    released: Mutex<bool>,
    wake: Condvar,
}
impl Gate {
    fn new() -> Arc<Self> {
        Arc::new(Self {
            entered: AtomicBool::new(false),
            released: Mutex::new(false),
            wake: Condvar::new(),
        })
    }
    pub(super) fn block(&self) {
        self.entered.store(true, Ordering::Release);
        let mut released = self.released.lock().unwrap();
        while !*released {
            released = self.wake.wait(released).unwrap();
        }
    }
    fn release(&self) {
        *self.released.lock().unwrap() = true;
        self.wake.notify_all();
    }
}
struct Release(Arc<Gate>);
impl Drop for Release {
    fn drop(&mut self) {
        self.0.release();
    }
}
struct Fixture(PathBuf);
impl Fixture {
    fn new() -> Self {
        let root = std::env::temp_dir().join(format!(
            "soda-task-activation-{}",
            sodashitsu_domain::new_id().unwrap()
        ));
        fs::create_dir(&root).unwrap();
        fs::create_dir(root.join("project")).unwrap();
        fs::create_dir(root.join("bin")).unwrap();
        fs::create_dir(root.join("other")).unwrap();
        fs::write(
            root.join("project/task.md"),
            "--help\n'\";$(touch NEVER_EXECUTE) 日本語",
        )
        .unwrap();
        let program = root.join("bin/codex");
        fs::write(&program,r##"#!/usr/bin/python3
from pathlib import Path
import os,sys,json
root=Path(__file__).parent.parent
expected=json.loads((root/'expected.json').read_text())
s=os.stat('.')
result={'cwd': [s.st_dev,s.st_ino]==expected['identity'], 'snapshot':len(sys.argv)==2 and sys.argv[1].startswith('Carry out') and sys.argv[1].endswith(expected['snapshot']), 'closed_fd':not os.path.exists('/proc/self/fd/'+str(expected['fd'])), 'tty':all(os.isatty(i) for i in range(3))}
(root/'result.json').write_text(json.dumps(result))
print('TASK_ACTIVATED')
"##).unwrap();
        fs::set_permissions(program, fs::Permissions::from_mode(0o700)).unwrap();
        Self(root)
    }
    fn launch(&self) -> sodashitsu_tasks::InitialLaunch {
        let project = self.0.join("project");
        let m = fs::metadata(&project).unwrap();
        let prepared = Prepared::open(
            &project,
            &RelativePath::parse("task.md").unwrap(),
            Kind::Codex,
            self.0.join("bin").as_os_str(),
            &Cancellation::new(Duration::from_secs(5)).unwrap(),
        )
        .unwrap();
        let launch = prepared.into_launch();
        let expected = serde_json::json!({"identity":[m.dev(),m.ino()],"snapshot":fs::read_to_string(project.join("task.md")).unwrap(),"fd":launch.cwd().file_name().unwrap().to_str().unwrap().parse::<u32>().unwrap()});
        fs::write(
            self.0.join("expected.json"),
            serde_json::to_vec(&expected).unwrap(),
        )
        .unwrap();
        launch
    }
    async fn files(&self) -> Arc<StateFiles> {
        StateFiles::open(self.0.join("state"), Clients::new())
            .await
            .unwrap()
            .0
    }
}
impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}
fn spec() -> SpawnSpec {
    SpawnSpec {
        program: "/no-soda-task-program".into(),
        args: vec!["wrong prompt".into()],
        cwd: "/no-soda-task-cwd".into(),
        env: [("TERM".into(), "xterm-256color".into())].into(),
        geometry: Geometry::default(),
    }
}
async fn wait(mut predicate: impl FnMut() -> bool) {
    tokio::time::timeout(Duration::from_secs(4), async {
        while !predicate() {
            tokio::time::sleep(Duration::from_millis(1)).await;
        }
    })
    .await
    .unwrap();
}
async fn reopen(path: &Path) -> Arc<StateFiles> {
    tokio::time::timeout(Duration::from_secs(4), async {
        loop {
            match StateFiles::open(path.to_owned(), Clients::new()).await {
                Ok((files, _)) => return files,
                Err(Error::StateInUse) => tokio::time::sleep(Duration::from_millis(1)).await,
                Err(e) => panic!("unexpected state category {e:?}"),
            }
        }
    })
    .await
    .unwrap()
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn preparation_is_child_free_and_drop_returns_spawn_permit() {
    let f = Fixture::new();
    let slots = Arc::new(Semaphore::new(1));
    let prepared = prepare_start(slots.clone(), RenderBudget::default())
        .await
        .unwrap();
    assert_eq!(slots.available_permits(), 0);
    assert!(!f.0.join("result.json").exists());
    drop(prepared);
    assert_eq!(slots.available_permits(), 1);
    assert!(!f.0.join("result.json").exists());
}
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn cancelled_resource_waiter_does_not_consume_later_permit() {
    let slots = Arc::new(Semaphore::new(0));
    let owned = slots.clone();
    let entered = Arc::new(AtomicBool::new(false));
    let flag = entered.clone();
    let waiter = tokio::spawn(async move {
        flag.store(true, Ordering::Release);
        prepare_start(owned, RenderBudget::default()).await
    });
    wait(|| entered.load(Ordering::Acquire)).await;
    waiter.abort();
    assert!(matches!(waiter.await,Err(e) if e.is_cancelled()));
    slots.add_permits(1);
    let prepared = prepare_start(slots.clone(), RenderBudget::default())
        .await
        .unwrap();
    drop(prepared);
    assert_eq!(slots.available_permits(), 1);
}
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn actual_task_uses_literal_snapshot_pinned_cwd_and_no_directory_fd_leak() {
    let f = Fixture::new();
    let launch = f.launch();
    let files = f.files().await;
    let slots = Arc::new(Semaphore::new(1));
    // Simulate the filesystem race after the separate runtime's final guard.
    fs::rename(f.0.join("project"), f.0.join("retired")).unwrap();
    symlink(f.0.join("other"), f.0.join("project")).unwrap();
    let prepared = prepare_start(slots.clone(), RenderBudget::default())
        .await
        .unwrap();
    let mut handle = prepared
        .activate(spec(), files, Some(launch))
        .await
        .unwrap();
    let mut observer = handle.observer.clone();
    let report = tokio::time::timeout(Duration::from_secs(4), observer.wait())
        .await
        .unwrap()
        .unwrap();
    let final_pane = handle.finish().await.unwrap();
    assert!(report.leader_reaped && report.io_drained && report.code == Some(0));
    assert!(final_pane.owner_joined);
    let result: serde_json::Value =
        serde_json::from_slice(&fs::read(f.0.join("result.json")).unwrap()).unwrap();
    assert_eq!(
        result,
        serde_json::json!({"cwd":true,"snapshot":true,"closed_fd":true,"tty":true})
    );
    assert_eq!(slots.available_permits(), 1);
    drop(handle);
    drop(reopen(&f.0.join("state")).await);
}
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn actual_spawn_failure_reclaims_directory_permit_and_server_lease() {
    let f = Fixture::new();
    let launch = f.launch();
    let fd_path = launch.cwd().to_owned();
    let original = fs::metadata(&fd_path).unwrap();
    fs::remove_file(f.0.join("bin/codex")).unwrap();
    let files = f.files().await;
    let slots = Arc::new(Semaphore::new(1));
    let prepared = prepare_start(slots.clone(), RenderBudget::default())
        .await
        .unwrap();
    assert!(matches!(
        prepared.activate(spec(), files, Some(launch)).await,
        Err(Error::SpawnFailed)
    ));
    assert_eq!(slots.available_permits(), 1);
    assert!(
        fs::metadata(fd_path)
            .map(|meta| (meta.dev(), meta.ino()) != (original.dev(), original.ino()))
            .unwrap_or(true)
    );
    drop(reopen(&f.0.join("state")).await);
}
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn caller_drop_before_actual_spawn_keeps_directory_and_namespace_until_settlement() {
    let f = Fixture::new();
    let launch = f.launch();
    let fd_path = launch.cwd().to_owned();
    let metadata = fs::metadata(&fd_path).unwrap();
    let files = f.files().await;
    let slots = Arc::new(Semaphore::new(1));
    let mut prepared = prepare_start(slots.clone(), RenderBudget::default())
        .await
        .unwrap();
    let gate = Gate::new();
    let _release = Release(gate.clone());
    prepared.before_spawn = Some(gate.clone());
    let caller = tokio::spawn(prepared.activate(spec(), files, Some(launch)));
    wait(|| gate.entered.load(Ordering::Acquire)).await;
    caller.abort();
    assert!(matches!(caller.await,Err(e) if e.is_cancelled()));
    let held = fs::metadata(&fd_path)
        .map(|m| (m.dev(), m.ino()) == (metadata.dev(), metadata.ino()))
        .unwrap_or(false);
    let namespace = matches!(
        StateFiles::open(f.0.join("state"), Clients::new()).await,
        Err(Error::StateInUse)
    );
    gate.release();
    drop(reopen(&f.0.join("state")).await);
    wait(|| slots.available_permits() == 1).await;
    assert!(
        held,
        "blocking activation lost pinned cwd after caller Drop"
    );
    assert!(
        namespace,
        "blocking activation lost StateFiles lease before actual spawn settled"
    );
}

#[test]
fn unknown_blocking_spawn_panic_keeps_namespace_until_runtime_ends() {
    let fixture = Fixture::new();
    let path = fixture.0.join("state");
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()
        .unwrap();
    runtime.block_on(async {
        let files = fixture.files().await;
        let unknown = tokio::task::spawn_blocking(move || {
            guard_spawn(files, |_| panic!("private spawn uncertainty fixture"))
        })
        .await
        .unwrap();
        assert!(matches!(unknown, Err(Error::OutcomeUnknown)));
        let mut released = false;
        for _ in 0..20 {
            match StateFiles::open(path.clone(), Clients::new()).await {
                Ok(files) => {
                    released = true;
                    drop(files);
                    break;
                }
                Err(Error::StateInUse) => tokio::time::sleep(Duration::from_millis(5)).await,
                Err(error) => panic!("unexpected namespace result: {error:?}"),
            }
        }
        assert!(!released, "uncertain spawn must retain the state namespace");
    });
    drop(runtime);
    let fresh = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    fresh.block_on(async {
        drop(reopen(&path).await);
    });
}
