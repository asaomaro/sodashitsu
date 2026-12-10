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
async fn value<T>(operation: Operation<Result<T>>) -> T {
    match operation.wait().await {
        Outcome::Finished(Ok(Ok(value))) => value,
        Outcome::Finished(Ok(Err(error))) => panic!("management error {error:?}"),
        Outcome::Finished(Err(error)) => panic!("IO error {error:?}"),
        other => panic!("unexpected {other:?}"),
    }
}
fn configured(location: &ConfigLocation) -> bool {
    let value: serde_json::Value =
        serde_json::from_slice(&fs::read(location.path()).unwrap()).unwrap();
    value["extensions"][0]["enabled"].as_bool().unwrap()
}
#[tokio::test]
async fn management_enable_rechecks_payload_for_changed_and_noop_current_documents() {
    for already_enabled in [false, true] {
        let source = Temp::new();
        let root = Temp::new();
        let location = root.location();
        let store = Store::new(OperationPool::new());
        let id = ManagedId::parse("test").unwrap();
        let installed = value(
            store
                .install(location.clone(), input(&source))
                .unwrap()
                .operation,
        )
        .await;
        if already_enabled {
            value(
                store
                    .change(location.clone(), id.clone(), Action::Enable)
                    .unwrap(),
            )
            .await;
        }
        let mut changing = store.clone();
        let path = root
            .0
            .join("packages")
            .join(installed.install_id)
            .join("payload/entry.mjs");
        changing.hooks.before_commit =
            Some(Arc::new(move || fs::write(&path, b"bad content!").unwrap()));
        let outcome = changing
            .change(location.clone(), id, Action::Enable)
            .unwrap()
            .wait()
            .await;
        if already_enabled {
            assert!(matches!(
                outcome,
                Outcome::Finished(Ok(Err(Error::Integrity)))
            ));
        } else {
            assert!(matches!(
                outcome,
                Outcome::Finished(Err(sodashitsu_persist::Error {
                    kind: Kind::ConditionChanged,
                    ..
                }))
            ));
        }
        assert_eq!(configured(&location), already_enabled);
    }
}
#[tokio::test]
async fn management_caller_drop_before_commit_retains_writer_until_actual_completion() {
    let source = Temp::new();
    let root = Temp::new();
    let location = root.location();
    let pool = OperationPool::with_limit(1).unwrap();
    let mut store = Store::new(pool.clone());
    value(
        store
            .install(location.clone(), input(&source))
            .unwrap()
            .operation,
    )
    .await;
    let (gate, hook, entered) = Gate::new();
    store.hooks.before_commit = Some(hook);
    let operation = store
        .change(
            location.clone(),
            ManagedId::parse("test").unwrap(),
            Action::Enable,
        )
        .unwrap();
    timeout(Duration::from_secs(3), entered)
        .await
        .unwrap()
        .unwrap();
    drop(operation);
    assert!(store.is_writing());
    assert_eq!(pool.in_flight(), 1);
    assert!(!configured(&location));
    gate.release();
    settled_pool(&pool).await;
    assert!(!store.is_writing());
    assert!(!configured(&location));
}
#[tokio::test]
async fn management_disable_commit_retains_lease_on_deadline_and_finishes_after_cancel_request() {
    let source = Temp::new();
    let root = Temp::new();
    let location = root.location();
    let pool = OperationPool::with_limit(1).unwrap();
    let initial = Store::new(pool.clone());
    let id = ManagedId::parse("test").unwrap();
    value(
        initial
            .install(location.clone(), input(&source))
            .unwrap()
            .operation,
    )
    .await;
    value(
        initial
            .change(location.clone(), id.clone(), Action::Enable)
            .unwrap(),
    )
    .await;
    let mut store = Store::with_timeout(pool.clone(), Duration::from_secs(1));
    let (gate, hook, entered) = Gate::new();
    store.hooks.in_commit = Some(hook);
    let operation = store.change(location.clone(), id, Action::Disable).unwrap();
    timeout(Duration::from_secs(3), entered)
        .await
        .unwrap()
        .unwrap();
    let monitor = operation.cancellation();
    assert_eq!(monitor.cancel(), CancelDecision::CommitInProgress);
    let pending = match operation.wait().await {
        Outcome::CommitInProgress(pending) => pending,
        other => panic!("unexpected {other:?}"),
    };
    assert!(configured(&location));
    assert!(root.0.join("extensions.json.lock").exists());
    assert!(store.is_writing());
    assert_eq!(pool.in_flight(), 1);
    gate.release();
    let report = pending.wait().await.unwrap().unwrap();
    assert_eq!(report.enabled, Some(false));
    let settlement = monitor.settled().await;
    assert_eq!(settlement.effect, TargetEffect::Replaced);
    assert!(!settlement.cleanup_incomplete);
    assert!(!configured(&location));
    assert_eq!(pool.in_flight(), 0);
}
#[tokio::test]
async fn independent_management_actions_from_one_source_conflict_without_removing_code() {
    let source = Temp::new();
    let root = Temp::new();
    let location = root.location();
    let initial = Store::new(OperationPool::new());
    let id = ManagedId::parse("test").unwrap();
    let installed = value(
        initial
            .install(location.clone(), input(&source))
            .unwrap()
            .operation,
    )
    .await;
    let mut first = Store::new(OperationPool::new());
    let mut second = Store::new(OperationPool::new());
    let (gate1, hook1, entered1) = Gate::new();
    first.hooks.before_commit = Some(hook1);
    let (gate2, hook2, entered2) = Gate::new();
    second.hooks.before_commit = Some(hook2);
    let first = first
        .change(location.clone(), id.clone(), Action::Enable)
        .unwrap();
    timeout(Duration::from_secs(3), entered1)
        .await
        .unwrap()
        .unwrap();
    let second = second.change(location.clone(), id, Action::Remove).unwrap();
    timeout(Duration::from_secs(3), entered2)
        .await
        .unwrap()
        .unwrap();
    gate1.release();
    assert!(value(first).await.changed);
    gate2.release();
    assert!(matches!(
        second.wait().await,
        Outcome::Finished(Ok(Err(Error::Registration(
            sodashitsu_extension_host::store::StoreError::ConfigurationChanged
        ))))
    ));
    assert!(configured(&location));
    assert!(
        root.0
            .join("packages")
            .join(installed.install_id)
            .join("payload/entry.mjs")
            .exists()
    );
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

fn captured_source(source: &Temp, path: &Path, digest: Digest) -> super::super::CheckedSource {
    use std::os::unix::fs::MetadataExt;
    let root = fs::metadata(&source.0).unwrap();
    let file_meta = fs::metadata(path).unwrap();
    super::super::CheckedSource::new(
        source.0.clone(),
        super::super::Placement::Root,
        vec![file::Identity {
            device: root.dev(),
            inode: root.ino(),
        }],
        path.file_name().unwrap().to_os_string(),
        file::Identity {
            device: file_meta.dev(),
            inode: file_meta.ino(),
        },
        digest,
    )
    .unwrap()
}

#[tokio::test]
async fn registration_install_rejects_changed_bytes_before_placement() {
    use sodashitsu_extension_host::store::WriteOutcome;
    let source = Temp::new();
    let target = Temp::new();
    let path = input(&source);
    let expected =
        Digest::from_hex(Package::parse(&fs::read(&path).unwrap()).unwrap().digest()).unwrap();
    let checked = captured_source(&source, &path, expected);
    let manifest = Manifest::parse(br#"{"schema_version":1,"id":"test","version":"1.0.0","name":"test","description":"fixture","execution":{"kind":"javascript","entry":"entry.mjs"},"files":[{"path":"entry.mjs","executable":false}]}"#).unwrap();
    let mut builder = Builder::new(manifest);
    builder.push("entry.mjs", b"replacement").unwrap();
    fs::write(&path, builder.finish().unwrap()).unwrap();
    let store = Store::new(OperationPool::new());
    let (op, monitor) = store
        .install_for_registration(&target.location(), checked)
        .unwrap();
    assert!(matches!(
        op.wait().await,
        WriteOutcome::Finished(Err(StoreError::ConfigurationChanged))
    ));
    assert_eq!(
        monitor.artifact.unwrap().snapshot().state,
        ArtifactState::NotCreated
    );
    assert!(!target.0.join("packages").exists());
}

#[tokio::test]
async fn registration_enable_checks_current_entry_and_root() {
    use sodashitsu_extension_host::store::WriteOutcome;
    let source = Temp::new();
    let target = Temp::new();
    let other = Temp::new();
    let location = ConfigLocation::Project {
        root: target.0.clone(),
    };
    let store = Store::new(OperationPool::new());
    value(
        store
            .install(location.clone(), input(&source))
            .unwrap()
            .operation,
    )
    .await;
    let document = sodashitsu_extension_host::registration::Document::parse(
        &fs::read(location.path()).unwrap(),
        location.scope(),
    )
    .unwrap();
    let entry = &document.entries()[0];
    let wrong_root = trust::fingerprint(Some(other.0.to_str().unwrap()), entry).unwrap();
    let old = trust::fingerprint(Some(target.0.to_str().unwrap()), entry).unwrap();
    let (op, monitor) = store
        .enable_for_registration(&location, ManagedId::parse("test").unwrap(), wrong_root)
        .unwrap();
    assert!(matches!(
        op.wait().await,
        WriteOutcome::Finished(Err(StoreError::ConfigurationChanged))
    ));
    assert!(monitor.result().is_none());
    assert!(!configured(&location));
    value(
        store
            .change(
                location.clone(),
                ManagedId::parse("test").unwrap(),
                Action::Enable,
            )
            .unwrap(),
    )
    .await;
    let (op, _) = store
        .enable_for_registration(&location, ManagedId::parse("test").unwrap(), old)
        .unwrap();
    assert!(matches!(
        op.wait().await,
        WriteOutcome::Finished(Err(StoreError::ConfigurationChanged))
    ));
    let document = sodashitsu_extension_host::registration::Document::parse(
        &fs::read(location.path()).unwrap(),
        location.scope(),
    )
    .unwrap();
    let current =
        trust::fingerprint(Some(target.0.to_str().unwrap()), &document.entries()[0]).unwrap();
    let (op, monitor) = store
        .enable_for_registration(&location, ManagedId::parse("test").unwrap(), current)
        .unwrap();
    assert!(matches!(
        op.wait().await,
        WriteOutcome::Finished(Ok(WriteReport { changed: false }))
    ));
    assert!(matches!(monitor.result(), Some(PackageResult::Change(_))));
    value(
        store
            .change(
                location.clone(),
                ManagedId::parse("test").unwrap(),
                Action::Disable,
            )
            .unwrap(),
    )
    .await;
    let document = sodashitsu_extension_host::registration::Document::parse(
        &fs::read(location.path()).unwrap(),
        location.scope(),
    )
    .unwrap();
    let current =
        trust::fingerprint(Some(target.0.to_str().unwrap()), &document.entries()[0]).unwrap();
    let (op, monitor) = store
        .enable_for_registration(&location, ManagedId::parse("test").unwrap(), current)
        .unwrap();
    assert!(matches!(
        op.wait().await,
        WriteOutcome::Finished(Ok(WriteReport { changed: true }))
    ));
    assert!(matches!(monitor.result(), Some(PackageResult::Change(_))));
    assert!(configured(&location));
}

#[tokio::test]
async fn registration_source_rejects_same_bytes_at_new_inode_before_placement() {
    use sodashitsu_extension_host::store::WriteOutcome;
    use std::os::unix::fs::MetadataExt;
    let source = Temp::new();
    let target = Temp::new();
    let path = input(&source);
    let bytes = fs::read(&path).unwrap();
    let digest = Digest::from_hex(Package::parse(&bytes).unwrap().digest()).unwrap();
    let root = fs::metadata(&source.0).unwrap();
    let file = fs::metadata(&path).unwrap();
    let checked = super::super::CheckedSource::new(
        source.0.clone(),
        super::super::Placement::Root,
        vec![file::Identity {
            device: root.dev(),
            inode: root.ino(),
        }],
        path.file_name().unwrap().to_os_string(),
        file::Identity {
            device: file.dev(),
            inode: file.ino(),
        },
        digest,
    )
    .unwrap();
    fs::rename(&path, source.0.join("old")).unwrap();
    fs::write(&path, bytes).unwrap();
    let store = Store::new(OperationPool::new());
    let (operation, monitor) = store
        .install_for_registration(&target.location(), checked)
        .unwrap();
    assert!(matches!(
        operation.wait().await,
        WriteOutcome::Finished(Err(StoreError::ConfigurationChanged))
    ));
    assert!(monitor.result().is_none());
    assert_eq!(
        monitor.artifact.unwrap().snapshot().state,
        ArtifactState::NotCreated
    );
    assert!(!target.0.join("packages").exists());
    assert!(!target.location().path().exists());
}

#[tokio::test]
async fn registration_install_monitor_is_published_before_ticket_completion() {
    use sodashitsu_extension_host::store::WriteOutcome;
    use std::os::unix::fs::MetadataExt;
    let source = Temp::new();
    let target = Temp::new();
    let path = input(&source);
    let digest =
        Digest::from_hex(Package::parse(&fs::read(&path).unwrap()).unwrap().digest()).unwrap();
    let root = fs::metadata(&source.0).unwrap();
    let file = fs::metadata(&path).unwrap();
    let checked = super::super::CheckedSource::new(
        source.0.clone(),
        super::super::Placement::Root,
        vec![file::Identity {
            device: root.dev(),
            inode: root.ino(),
        }],
        path.file_name().unwrap().to_os_string(),
        file::Identity {
            device: file.dev(),
            inode: file.ino(),
        },
        digest,
    )
    .unwrap();
    let store = Store::new(OperationPool::new());
    let (operation, monitor) = store
        .install_for_registration(&target.location(), checked)
        .unwrap();
    assert!(matches!(
        operation.wait().await,
        WriteOutcome::Finished(Ok(WriteReport { changed: true }))
    ));
    assert!(matches!(monitor.result(), Some(PackageResult::Install(_))));
    assert_eq!(
        monitor.artifact.unwrap().snapshot().state,
        ArtifactState::Complete
    );
}
