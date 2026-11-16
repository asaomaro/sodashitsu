use super::*;
use crate::Builder;
use sodashitsu_persist::{
    TargetEffect,
    operation::{CancelDecision, Outcome},
};
use std::{fs, os::unix::fs::DirBuilderExt};
use tokio::{sync::oneshot, time::timeout};
struct Temp(PathBuf);
impl Temp {
    fn new() -> Self {
        static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let path = std::env::temp_dir().join(format!(
            "soda-managed-gate-{}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos(),
            NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
        ));
        fs::DirBuilder::new().mode(0o700).create(&path).unwrap();
        Self(path)
    }
    fn location(&self) -> ConfigLocation {
        ConfigLocation::User {
            directory: self.0.clone(),
        }
    }
}
impl Drop for Temp {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}
fn input(temp: &Temp) -> PathBuf {
    let manifest=Manifest::parse(br#"{"schema_version":1,"id":"test","version":"1.0.0","name":"test","description":"fixture","execution":{"kind":"javascript","entry":"entry.mjs"},"files":[{"path":"entry.mjs","executable":false}]}"#).unwrap();
    let mut builder = Builder::new(manifest);
    builder.push("entry.mjs", b"not executed").unwrap();
    let path = temp.0.join("input.sodaplugin");
    fs::write(&path, builder.finish().unwrap()).unwrap();
    path
}
struct Gate(Option<std::sync::mpsc::Sender<()>>);
impl Gate {
    fn new() -> (Self, Arc<dyn Fn() + Send + Sync>, oneshot::Receiver<()>) {
        let (ready, entered) = oneshot::channel();
        let ready = Mutex::new(Some(ready));
        let (send, wait) = std::sync::mpsc::channel();
        let wait = Mutex::new(wait);
        let hook = Arc::new(move || {
            if let Some(ready) = ready.lock().unwrap().take() {
                let _ = ready.send(());
                wait.lock()
                    .unwrap()
                    .recv_timeout(Duration::from_secs(5))
                    .unwrap();
            }
        });
        (Self(Some(send)), hook, entered)
    }
    fn release(mut self) {
        if let Some(send) = self.0.take() {
            let _ = send.send(());
        }
    }
}
impl Drop for Gate {
    fn drop(&mut self) {
        if let Some(send) = self.0.take() {
            let _ = send.send(());
        }
    }
}
async fn settled_pool(pool: &OperationPool) {
    timeout(Duration::from_secs(3), async {
        while pool.in_flight() != 0 {
            tokio::task::yield_now().await;
        }
    })
    .await
    .unwrap();
}
#[tokio::test]
async fn caller_drop_keeps_completed_artifact_and_worker_until_actual_cleanup() {
    let source = Temp::new();
    let root = Temp::new();
    let location = root.location();
    let pool = OperationPool::with_limit(1).unwrap();
    let mut store = Store::new(pool.clone());
    let (gate, hook, entered) = Gate::new();
    store.hooks.after_populate = Some(hook);
    let accepted = store.install(location.clone(), input(&source)).unwrap();
    let trace = accepted.artifact;
    timeout(Duration::from_secs(3), entered)
        .await
        .unwrap()
        .unwrap();
    drop(accepted.operation);
    assert_eq!(pool.in_flight(), 1);
    assert!(store.is_writing());
    assert_eq!(trace.snapshot().state, ArtifactState::Complete);
    assert!(
        root.0
            .join("packages")
            .join(&trace.snapshot().install_id)
            .join("payload/entry.mjs")
            .exists()
    );
    gate.release();
    settled_pool(&pool).await;
    assert!(!location.path().exists());
    assert!(!store.is_writing());
    assert_eq!(trace.snapshot().state, ArtifactState::Complete);
}
#[tokio::test]
async fn deadline_before_registration_commit_retains_placement_and_none_effect() {
    let source = Temp::new();
    let root = Temp::new();
    let location = root.location();
    let pool = OperationPool::with_limit(1).unwrap();
    let mut store = Store::with_timeout(pool.clone(), Duration::from_secs(1));
    let (gate, hook, entered) = Gate::new();
    store.hooks.after_populate = Some(hook);
    let accepted = store.install(location.clone(), input(&source)).unwrap();
    let trace = accepted.artifact;
    timeout(Duration::from_secs(3), entered)
        .await
        .unwrap()
        .unwrap();
    let monitor = match accepted.operation.wait().await {
        Outcome::TimedOut(monitor) => monitor,
        other => panic!("unexpected {other:?}"),
    };
    assert_eq!(pool.in_flight(), 1);
    assert!(store.is_writing());
    assert!(!location.path().exists());
    gate.release();
    let state = monitor.settled().await;
    assert_eq!(state.effect, TargetEffect::None);
    assert!(!state.cleanup_incomplete);
    assert_eq!(trace.snapshot().state, ArtifactState::Complete);
    assert!(!location.path().exists());
    assert!(!store.is_writing());
}
#[tokio::test]
async fn deadline_during_commit_keeps_operation_lease_and_actual_publication() {
    let source = Temp::new();
    let root = Temp::new();
    let location = root.location();
    let pool = OperationPool::with_limit(1).unwrap();
    let mut store = Store::with_timeout(pool.clone(), Duration::from_secs(1));
    let (gate, hook, entered) = Gate::new();
    store.hooks.in_commit = Some(hook);
    let accepted = store.install(location.clone(), input(&source)).unwrap();
    let trace = accepted.artifact;
    timeout(Duration::from_secs(3), entered)
        .await
        .unwrap()
        .unwrap();
    let pending = match accepted.operation.wait().await {
        Outcome::CommitInProgress(pending) => pending,
        other => panic!("unexpected {other:?}"),
    };
    let monitor = pending.cancellation();
    assert_eq!(monitor.cancel(), CancelDecision::CommitInProgress);
    assert!(store.is_writing());
    assert_eq!(pool.in_flight(), 1);
    assert!(root.0.join("extensions.json.lock").exists());
    assert!(!location.path().exists());
    gate.release();
    let report = pending.wait().await.unwrap().unwrap();
    assert!(!report.enabled);
    let state = monitor.settled().await;
    assert_eq!(state.effect, TargetEffect::Replaced);
    assert!(!state.cleanup_incomplete);
    assert_eq!(trace.snapshot().state, ArtifactState::Complete);
    assert!(location.path().exists());
    assert!(!root.0.join("extensions.json.lock").exists());
    assert_eq!(pool.in_flight(), 0);
}
#[tokio::test]
async fn concurrent_registration_edit_is_preserved_with_completed_artifact_report() {
    let source = Temp::new();
    let root = Temp::new();
    let location = root.location();
    let mut store = Store::new(OperationPool::new());
    let path = location.path();
    let bytes=br#"{"schema_version":1,"extensions":[{"id":"manual","execution":{"kind":"native","program":"/manual"}}]}"#.to_vec();
    let saved = bytes.clone();
    store.hooks.after_populate = Some(Arc::new(move || fs::write(&path, &bytes).unwrap()));
    let accepted = store.install(location.clone(), input(&source)).unwrap();
    let trace = accepted.artifact;
    match accepted.operation.wait().await {
        Outcome::Finished(Ok(Err(Error::Conflict))) => {}
        other => panic!("unexpected {other:?}"),
    }
    assert_eq!(fs::read(location.path()).unwrap(), saved);
    assert_eq!(trace.snapshot().state, ArtifactState::Complete);
}
#[tokio::test]
async fn existing_project_directory_replacement_is_not_adopted_as_initial_creation() {
    let source = Temp::new();
    let root = Temp::new();
    let location = ConfigLocation::Project {
        root: root.0.clone(),
    };
    let mut store = Store::new(OperationPool::new());
    fs::DirBuilder::new()
        .mode(0o700)
        .create(root.0.join(".soda"))
        .unwrap();
    fs::write(root.0.join(".soda/sentinel"), b"original directory").unwrap();
    let base = root.0.clone();
    store.hooks.after_source = Some(Arc::new(move || {
        fs::rename(base.join(".soda"), base.join("original-soda")).unwrap()
    }));
    let accepted = store.install(location.clone(), input(&source)).unwrap();
    let trace = accepted.artifact;
    match accepted.operation.wait().await {
        Outcome::Finished(Ok(Err(Error::Conflict))) => {}
        other => panic!("unexpected {other:?}"),
    }
    assert!(!location.path().exists());
    assert_eq!(trace.snapshot().state, ArtifactState::NotCreated);
    assert_eq!(
        fs::read(root.0.join("original-soda/sentinel")).unwrap(),
        b"original directory"
    );
}
#[tokio::test]
async fn project_initialization_does_not_adopt_a_changed_original_root_mode() {
    use std::os::unix::fs::PermissionsExt;
    let source = Temp::new();
    let root = Temp::new();
    let location = ConfigLocation::Project {
        root: root.0.clone(),
    };
    let mut store = Store::new(OperationPool::new());
    let base = root.0.clone();
    store.hooks.after_source = Some(Arc::new(move || {
        fs::set_permissions(&base, fs::Permissions::from_mode(0o750)).unwrap()
    }));
    let accepted = store.install(location.clone(), input(&source)).unwrap();
    match accepted.operation.wait().await {
        Outcome::Finished(Ok(Err(Error::Conflict))) => {}
        other => panic!("unexpected {other:?}"),
    }
    assert!(!location.path().exists());
    assert_eq!(
        fs::metadata(&root.0).unwrap().permissions().mode() & 0o7777,
        0o750
    );
}
#[tokio::test]
async fn project_initialization_does_not_adopt_a_changed_created_scope_directory_mode() {
    use std::os::unix::fs::PermissionsExt;
    let source = Temp::new();
    let root = Temp::new();
    let location = ConfigLocation::Project {
        root: root.0.clone(),
    };
    let mut store = Store::new(OperationPool::new());
    let base = root.0.clone();
    store.hooks.after_populate = Some(Arc::new(move || {
        fs::set_permissions(base.join(".soda"), fs::Permissions::from_mode(0o750)).unwrap()
    }));
    let accepted = store.install(location.clone(), input(&source)).unwrap();
    match accepted.operation.wait().await {
        Outcome::Finished(Ok(Err(Error::Conflict))) => {}
        other => panic!("unexpected {other:?}"),
    }
    assert!(!location.path().exists());
    assert_eq!(
        fs::metadata(root.0.join(".soda"))
            .unwrap()
            .permissions()
            .mode()
            & 0o7777,
        0o750
    );
}
#[tokio::test]
async fn artifact_replacement_inside_commit_preserves_foreign_tree_and_does_not_register() {
    let source = Temp::new();
    let root = Temp::new();
    let location = root.location();
    let mut store = Store::new(OperationPool::new());
    let base = root.0.clone();
    store.hooks.in_commit = Some(Arc::new(move || {
        let dir = fs::read_dir(base.join("packages"))
            .unwrap()
            .next()
            .unwrap()
            .unwrap()
            .path();
        fs::rename(&dir, base.join("retained-original")).unwrap();
        fs::DirBuilder::new().mode(0o700).create(&dir).unwrap();
        fs::write(dir.join("foreign"), b"preserve").unwrap();
    }));
    let accepted = store.install(location.clone(), input(&source)).unwrap();
    let trace = accepted.artifact;
    match accepted.operation.wait().await {
        Outcome::Finished(Err(e)) => {
            assert_eq!(e.kind, Kind::ParentChanged);
            assert_eq!(e.effect, TargetEffect::None);
            assert!(!e.cleanup_incomplete);
        }
        other => panic!("unexpected {other:?}"),
    }
    assert!(!location.path().exists());
    assert_eq!(
        fs::read(
            root.0
                .join("packages")
                .join(trace.snapshot().install_id)
                .join("foreign")
        )
        .unwrap(),
        b"preserve"
    );
    assert!(root.0.join("retained-original/payload/entry.mjs").exists());
}
#[tokio::test]
async fn payload_change_inside_commit_is_rechecked_before_registration_publication() {
    let source = Temp::new();
    let root = Temp::new();
    let location = root.location();
    let mut store = Store::new(OperationPool::new());
    let base = root.0.clone();
    store.hooks.in_commit = Some(Arc::new(move || {
        let dir = fs::read_dir(base.join("packages"))
            .unwrap()
            .next()
            .unwrap()
            .unwrap()
            .path();
        fs::write(dir.join("payload/entry.mjs"), b"bad content!").unwrap();
    }));
    let accepted = store.install(location.clone(), input(&source)).unwrap();
    let trace = accepted.artifact;
    match accepted.operation.wait().await {
        Outcome::Finished(Err(e)) => {
            assert_eq!(e.kind, Kind::ConditionChanged);
            assert_eq!(e.effect, TargetEffect::None);
        }
        other => panic!("unexpected {other:?}"),
    }
    assert!(!location.path().exists());
    assert_eq!(trace.snapshot().state, ArtifactState::Complete);
    assert_eq!(
        fs::read(
            root.0
                .join("packages")
                .join(trace.snapshot().install_id)
                .join("payload/entry.mjs")
        )
        .unwrap(),
        b"bad content!"
    );
}
#[tokio::test]
async fn independent_installs_from_same_source_register_only_one_and_retain_both_artifacts() {
    let source = Temp::new();
    let root = Temp::new();
    let location = root.location();
    let input = input(&source);
    let mut first = Store::new(OperationPool::new());
    let mut second = Store::new(OperationPool::new());
    let (gate1, hook1, entered1) = Gate::new();
    first.hooks.after_populate = Some(hook1);
    let (gate2, hook2, entered2) = Gate::new();
    second.hooks.after_populate = Some(hook2);
    let first = first.install(location.clone(), input.clone()).unwrap();
    timeout(Duration::from_secs(3), entered1)
        .await
        .unwrap()
        .unwrap();
    let second = second.install(location.clone(), input).unwrap();
    timeout(Duration::from_secs(3), entered2)
        .await
        .unwrap()
        .unwrap();
    gate1.release();
    match first.operation.wait().await {
        Outcome::Finished(Ok(Ok(_))) => {}
        other => panic!("unexpected {other:?}"),
    }
    gate2.release();
    match second.operation.wait().await {
        Outcome::Finished(Ok(Err(Error::Conflict))) => {}
        other => panic!("unexpected {other:?}"),
    }
    assert_eq!(first.artifact.snapshot().state, ArtifactState::Complete);
    assert_eq!(second.artifact.snapshot().state, ArtifactState::Complete);
    assert_eq!(fs::read_dir(root.0.join("packages")).unwrap().count(), 2);
    let doc = sodashitsu_extension_host::registration::Document::parse(
        &fs::read(location.path()).unwrap(),
        location.scope(),
    )
    .unwrap();
    assert_eq!(
        doc.entries()[0].package().unwrap().install_id(),
        first.artifact.snapshot().install_id
    );
}
