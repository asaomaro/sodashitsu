//! Local package IO. All accepted work remains owned by the caller's shared pool.
use crate::{
    Builder, CONTAINER_BYTES, Error as FormatError, FILE_BYTES, MANIFEST_BYTES, Manifest, Metadata,
    Package, bundle, manifest::MANIFEST_NAME,
};
use serde::Serialize;
use sodashitsu_persist::{
    Error, Kind, Result, Stage,
    atomic::{CommitMode, PreparedWrite},
    file::{self, BoundedFile, FileType, ParentDir, ReadPolicy},
    operation::{Context, Operation, OperationPool},
};
use std::{
    fmt,
    path::{Path, PathBuf},
    time::Duration,
};

/// IO errors stay outside the validated-format result and preserve effect/cleanup.
pub type Work<T> = Operation<std::result::Result<T, FormatError>>;
type WorkResult<T> = Result<std::result::Result<T, FormatError>>;
#[derive(Clone, Serialize)]
pub struct PackReport {
    pub id: String,
    pub version: String,
    pub digest: String,
    pub files: usize,
    pub bytes: usize,
}
impl fmt::Debug for PackReport {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("PackReport")
            .field("files", &self.files)
            .field("bytes", &self.bytes)
            .finish_non_exhaustive()
    }
}
#[derive(Clone, Default)]
struct Hooks {
    #[cfg(test)]
    before_read: Option<std::sync::Arc<dyn Fn() + Send + Sync>>,
    #[cfg(test)]
    after_collect: Option<std::sync::Arc<dyn Fn() + Send + Sync>>,
    #[cfg(test)]
    before_commit: Option<std::sync::Arc<dyn Fn() + Send + Sync>>,
    #[cfg(test)]
    in_commit: Option<std::sync::Arc<dyn Fn() + Send + Sync>>,
}
impl Hooks {
    fn before_read(&self) {
        #[cfg(test)]
        if let Some(hook) = &self.before_read {
            hook();
        }
    }
    fn after_collect(&self) {
        #[cfg(test)]
        if let Some(hook) = &self.after_collect {
            hook();
        }
    }
    fn before_commit(&self) {
        #[cfg(test)]
        if let Some(hook) = &self.before_commit {
            hook();
        }
    }
    fn in_commit(&self) {
        #[cfg(test)]
        if let Some(hook) = &self.in_commit {
            hook();
        }
    }
}
#[derive(Clone)]
pub struct Store {
    pool: OperationPool,
    timeout: Duration,
    hooks: Hooks,
}
impl Store {
    pub fn new(pool: OperationPool) -> Self {
        Self::with_timeout(pool, Duration::from_secs(10))
    }
    pub fn with_timeout(pool: OperationPool, timeout: Duration) -> Self {
        Self {
            pool,
            timeout,
            hooks: Hooks::default(),
        }
    }
    pub fn pack(&self, source: PathBuf, output: PathBuf) -> Result<Work<PackReport>> {
        input_path(&source)?;
        input_path(&output)?;
        output_target(&output)?;
        // Remove lexical trailing slash/dot before checking the source leaf:
        // symlink_metadata("link/") otherwise observes the linked directory.
        let source: PathBuf = source.components().collect();
        let hooks = self.hooks.clone();
        self.pool
            .start(self.timeout, move |ctx| pack(ctx, &source, &output, &hooks))
    }
    pub fn inspect(&self, input: PathBuf) -> Result<Work<Metadata>> {
        input_path(&input)?;
        self.pool.start(self.timeout, move |ctx| {
            let bytes = BoundedFile::open(
                ctx,
                &input,
                ReadPolicy {
                    max_bytes: CONTAINER_BYTES,
                    expected_uid: None,
                    forbidden_mode: 0o022,
                },
            )?
            .read_stable(ctx)?;
            let result = Package::parse(&bytes).map(|package| package.metadata());
            ctx.ensure_live()?;
            Ok(result)
        })
    }
}
impl fmt::Debug for Store {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("PackageStore")
            .field("timeout", &self.timeout)
            .field("in_flight", &self.pool.in_flight())
            .finish()
    }
}
fn input_path(path: &Path) -> Result<()> {
    if !path.is_absolute() || path.as_os_str().len() > 4096 {
        return Err(Error::new(Kind::InvalidPath, Stage::Open));
    }
    Ok(())
}
fn output_target(output: &Path) -> Result<(&Path, &std::ffi::OsStr)> {
    let parent = output
        .parent()
        .filter(|path| path.is_absolute())
        .ok_or(Error::new(Kind::InvalidPath, Stage::Open))?;
    let name = output
        .file_name()
        .ok_or(Error::new(Kind::InvalidPath, Stage::Open))?;
    let literal = output
        .as_os_str()
        .as_encoded_bytes()
        .rsplit(|byte| *byte == b'/' || (cfg!(windows) && *byte == b'\\'))
        .next()
        .unwrap_or_default();
    if literal != name.as_encoded_bytes() {
        return Err(Error::new(Kind::InvalidPath, Stage::Open));
    }
    Ok((parent, name))
}
fn pack(ctx: &Context, source: &Path, output: &Path, hooks: &Hooks) -> WorkResult<PackReport> {
    let before = file::metadata(ctx, source)?;
    if before.file_type != FileType::Directory {
        return Err(Error::new(
            if before.file_type == FileType::Symlink {
                Kind::Symlink
            } else {
                Kind::NotDirectory
            },
            Stage::Open,
        ));
    }
    let root = ParentDir::open(ctx, source)?;
    if root.identity() != before.identity {
        return Err(Error::new(Kind::IdentityChanged, Stage::Open));
    }
    let manifest = BoundedFile::open_at(
        ctx,
        &root,
        Path::new(MANIFEST_NAME),
        ReadPolicy::private(MANIFEST_BYTES)?,
    )?
    .read_stable(ctx)?;
    let manifest = match Manifest::parse(&manifest) {
        Ok(manifest) => manifest,
        Err(error) => return Ok(Err(error)),
    };
    let mut builder = Builder::new(manifest.clone());
    for spec in manifest.files() {
        let mut components: Vec<_> = spec.path().split('/').collect();
        let name = components.pop().expect("validated nonempty path");
        let mut parents = Vec::with_capacity(components.len());
        for component in components {
            let parent = parents.last().unwrap_or(&root);
            parents.push(ParentDir::open_child(ctx, parent, Path::new(component))?);
        }
        let parent = parents.last().unwrap_or(&root);
        let file = BoundedFile::open_at(
            ctx,
            parent,
            Path::new(name),
            ReadPolicy::private(FILE_BYTES)?,
        )?;
        hooks.before_read();
        let bytes = file.read_stable(ctx)?;
        ctx.ensure_live()?;
        if let Err(error) = builder.push(spec.path(), &bytes) {
            return Ok(Err(error));
        }
        for parent in parents.iter().rev() {
            parent.verify_current(ctx)?;
        }
        root.verify_current(ctx)?;
    }
    hooks.after_collect();
    root.verify_current(ctx)?;
    let bytes = match builder.finish() {
        Ok(bytes) => bytes,
        Err(error) => return Ok(Err(error)),
    };
    ctx.ensure_live()?;
    let digest = bundle::hash(&bytes);
    ctx.ensure_live()?;
    let report = PackReport {
        id: manifest.id().to_owned(),
        version: manifest.version().to_owned(),
        digest,
        files: manifest.files().len(),
        bytes: bytes.len(),
    };
    let (parent, name) = output_target(output)?;
    let parent = ParentDir::open(ctx, parent)?;
    let prepared = PreparedWrite::prepare(ctx, &parent, Path::new(name), &bytes)?;
    hooks.before_commit();
    prepared.commit_with_check(ctx, None, CommitMode::CreateOnly, || {
        hooks.in_commit();
        root.verify_current(ctx)
    })?;
    Ok(Ok(report))
}

#[cfg(all(test, target_os = "linux", target_env = "gnu"))]
mod tests {
    use super::*;
    use serde_json::json;
    use sodashitsu_persist::{
        TargetEffect,
        operation::{CancelDecision, Outcome},
    };
    use std::{
        fs,
        os::unix::fs::DirBuilderExt,
        sync::{
            Arc, Condvar, Mutex,
            atomic::{AtomicUsize, Ordering},
        },
    };
    use tokio::sync::oneshot;
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    struct Temp(PathBuf);
    impl Temp {
        fn new() -> Self {
            let path = std::env::temp_dir().join(format!(
                "soda-package-owner-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
            fs::DirBuilder::new().mode(0o700).create(&path).unwrap();
            Self(path)
        }
        fn source(&self) -> PathBuf {
            let root = self.0.join("source");
            fs::create_dir(&root).unwrap();
            fs::write(root.join(MANIFEST_NAME),json!({"schema_version":1,"id":"test","version":"1.0.0","name":"Test","description":"inert","execution":{"kind":"javascript","entry":"entry.mjs"},"files":[{"path":"entry.mjs","executable":false}]}).to_string()).unwrap();
            fs::write(root.join("entry.mjs"), "original").unwrap();
            root
        }
        fn output(&self) -> PathBuf {
            self.0.join("output.sodaplugin")
        }
    }
    impl Drop for Temp {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }
    struct Gate {
        shared: Arc<(Mutex<bool>, Condvar)>,
    }
    impl Gate {
        fn new() -> (Self, Arc<dyn Fn() + Send + Sync>, oneshot::Receiver<()>) {
            let shared = Arc::new((Mutex::new(false), Condvar::new()));
            let state = shared.clone();
            let (send, receive) = oneshot::channel();
            let send = Mutex::new(Some(send));
            let hook = Arc::new(move || {
                if let Some(send) = send.lock().unwrap().take() {
                    let _ = send.send(());
                }
                let (lock, changed) = &*state;
                let mut open = lock.lock().unwrap();
                while !*open {
                    open = changed.wait(open).unwrap();
                }
            });
            (Self { shared }, hook, receive)
        }
        fn release(&self) {
            let (lock, changed) = &*self.shared;
            *lock.lock().unwrap() = true;
            changed.notify_all();
        }
    }
    impl Drop for Gate {
        fn drop(&mut self) {
            self.release();
        }
    }
    fn fd_count(path: &Path) -> usize {
        fs::read_dir("/proc/self/fd")
            .unwrap()
            .filter_map(|entry| fs::read_link(entry.ok()?.path()).ok())
            .filter(|target| target == path)
            .count()
    }
    async fn result<T>(operation: Work<T>) -> Result<std::result::Result<T, FormatError>> {
        let monitor = operation.cancellation();
        let result = match operation.wait().await {
            Outcome::Finished(result) => result,
            Outcome::CommitInProgress(pending) => pending.wait().await,
            other => panic!("unexpected {other:?}"),
        };
        monitor.settled().await;
        result
    }
    async fn is_pending(future: impl std::future::Future) -> bool {
        let mut future = std::pin::pin!(future);
        std::future::poll_fn(|cx| std::task::Poll::Ready(future.as_mut().poll(cx).is_pending()))
            .await
    }
    #[tokio::test]
    async fn dropped_caller_keeps_pool_slot_and_actual_file_fd_until_worker_releases() {
        let temp = Temp::new();
        let source = temp.source();
        let pool = OperationPool::with_limit(1).unwrap();
        let mut store = Store::new(pool.clone());
        let (gate, hook, entered) = Gate::new();
        store.hooks.before_read = Some(hook);
        let operation = store.pack(source.clone(), temp.output()).unwrap();
        let monitor = operation.cancellation();
        entered.await.unwrap();
        assert_eq!(fd_count(&source.join("entry.mjs")), 1);
        drop(operation);
        assert_eq!(monitor.cancel(), CancelDecision::AlreadyCancelled);
        assert_eq!(pool.in_flight(), 1);
        assert_eq!(
            store.inspect(temp.output()).unwrap_err().kind,
            Kind::PoolFull
        );
        assert!(
            tokio::time::timeout(Duration::from_millis(10), monitor.settled())
                .await
                .is_err()
        );
        gate.release();
        let settled = tokio::time::timeout(Duration::from_secs(3), monitor.settled())
            .await
            .unwrap();
        assert_eq!(settled.effect, TargetEffect::None);
        assert!(!settled.cleanup_incomplete);
        assert_eq!(pool.in_flight(), 0);
        assert_eq!(fd_count(&source.join("entry.mjs")), 0);
        assert!(!temp.output().exists());
    }
    #[tokio::test(start_paused = true)]
    async fn deadline_before_commit_retains_prepared_staging_until_actual_cleanup() {
        let temp = Temp::new();
        let source = temp.source();
        let pool = OperationPool::with_limit(1).unwrap();
        let mut store = Store::with_timeout(pool.clone(), Duration::from_secs(60));
        let (gate, hook, entered) = Gate::new();
        store.hooks.before_commit = Some(hook);
        let operation = store.pack(source, temp.output()).unwrap();
        let monitor = operation.cancellation();
        entered.await.unwrap();
        assert_eq!(fs::read_dir(&temp.0).unwrap().count(), 2);
        tokio::time::advance(Duration::from_secs(61)).await;
        assert!(matches!(operation.wait().await, Outcome::TimedOut(_)));
        assert_eq!(pool.in_flight(), 1);
        assert!(!temp.output().exists());
        assert!(is_pending(monitor.settled()).await);
        gate.release();
        let settled = monitor.settled().await;
        assert_eq!(settled.effect, TargetEffect::None);
        assert!(!settled.cleanup_incomplete);
        assert_eq!(fs::read_dir(&temp.0).unwrap().count(), 1);
        assert_eq!(pool.in_flight(), 0);
    }
    #[tokio::test(start_paused = true)]
    async fn accepted_commit_survives_cancel_and_deadline_and_reports_real_publication() {
        let temp = Temp::new();
        let source = temp.source();
        let pool = OperationPool::with_limit(1).unwrap();
        let mut store = Store::with_timeout(pool.clone(), Duration::from_secs(60));
        let (gate, hook, entered) = Gate::new();
        store.hooks.in_commit = Some(hook);
        let operation = store.pack(source, temp.output()).unwrap();
        let monitor = operation.cancellation();
        entered.await.unwrap();
        assert_eq!(monitor.cancel(), CancelDecision::CommitInProgress);
        tokio::time::advance(Duration::from_secs(61)).await;
        let pending = match operation.wait().await {
            Outcome::CommitInProgress(pending) => pending,
            other => panic!("unexpected {other:?}"),
        };
        assert_eq!(pool.in_flight(), 1);
        assert!(!temp.output().exists());
        assert!(is_pending(monitor.settled()).await);
        gate.release();
        let report = pending.wait().await.unwrap().unwrap();
        let settled = monitor.settled().await;
        assert_eq!(settled.effect, TargetEffect::Replaced);
        assert!(!settled.cleanup_incomplete);
        assert_eq!(pool.in_flight(), 0);
        let bytes = fs::read(temp.output()).unwrap();
        assert_eq!(Package::parse(&bytes).unwrap().digest(), report.digest);
    }
    #[tokio::test]
    async fn file_changed_after_open_is_not_packed_as_a_stable_read() {
        let temp = Temp::new();
        let source = temp.source();
        let file = source.join("entry.mjs");
        let mut store = Store::new(OperationPool::with_limit(1).unwrap());
        store.hooks.before_read = Some(Arc::new(move || {
            fs::write(&file, "changed after descriptor snapshot").unwrap()
        }));
        let error = result(store.pack(source, temp.output()).unwrap())
            .await
            .unwrap_err();
        assert_eq!(error.kind, Kind::IdentityChanged);
        assert!(!temp.output().exists());
    }
    #[tokio::test]
    async fn source_root_replacement_before_publication_is_rejected() {
        let temp = Temp::new();
        let source = temp.source();
        let old = source.clone();
        let moved = temp.0.join("moved");
        let mut store = Store::new(OperationPool::with_limit(1).unwrap());
        store.hooks.after_collect = Some(Arc::new(move || {
            fs::rename(&old, &moved).unwrap();
            fs::create_dir(&old).unwrap();
        }));
        let error = result(store.pack(source, temp.output()).unwrap())
            .await
            .unwrap_err();
        assert_eq!(error.kind, Kind::ParentChanged);
        assert_eq!(error.effect, TargetEffect::None);
        assert!(!temp.output().exists());
    }
    #[tokio::test]
    async fn concurrent_target_creation_wins_without_any_overwrite() {
        let temp = Temp::new();
        let source = temp.source();
        let output = temp.output();
        let target = output.clone();
        let mut store = Store::new(OperationPool::with_limit(1).unwrap());
        store.hooks.before_commit =
            Some(Arc::new(move || fs::write(&target, "CONCURRENT").unwrap()));
        let error = result(store.pack(source, output.clone()).unwrap())
            .await
            .unwrap_err();
        assert_eq!(error.kind, Kind::ConditionChanged);
        assert_eq!(error.effect, TargetEffect::None);
        assert_eq!(fs::read(output).unwrap(), b"CONCURRENT");
        assert_eq!(fs::read_dir(&temp.0).unwrap().count(), 2);
    }
    #[tokio::test]
    async fn source_root_replacement_inside_commit_prevents_atomic_publication() {
        let temp = Temp::new();
        let source = temp.source();
        let old = source.clone();
        let moved = temp.0.join("moved");
        let mut store = Store::new(OperationPool::with_limit(1).unwrap());
        store.hooks.in_commit = Some(Arc::new(move || {
            fs::rename(&old, &moved).unwrap();
            fs::create_dir(&old).unwrap();
        }));
        let error = result(store.pack(source, temp.output()).unwrap())
            .await
            .unwrap_err();
        assert_eq!(error.kind, Kind::ParentChanged);
        assert_eq!(error.effect, TargetEffect::None);
        assert!(!temp.output().exists());
    }
    #[tokio::test]
    async fn cleanup_failure_preserves_published_effect_and_unknown_staging_entry() {
        let temp = Temp::new();
        let source = temp.source();
        let parent = temp.0.clone();
        let mut store = Store::new(OperationPool::with_limit(1).unwrap());
        store.hooks.before_commit = Some(Arc::new(move || {
            let directory = fs::read_dir(&parent)
                .unwrap()
                .map(|entry| entry.unwrap().path())
                .find(|path| {
                    path.file_name()
                        .unwrap()
                        .as_encoded_bytes()
                        .starts_with(b".soda-tmp-")
                })
                .unwrap();
            fs::write(directory.join("FOREIGN"), "KEEP").unwrap();
        }));
        let operation = store.pack(source, temp.output()).unwrap();
        let monitor = operation.cancellation();
        let error = result(operation).await.unwrap_err();
        let settled = monitor.settled().await;
        assert_eq!(error.stage, Stage::Cleanup);
        assert_eq!(error.effect, TargetEffect::Replaced);
        assert!(error.cleanup_incomplete);
        assert_eq!(settled.effect, TargetEffect::Replaced);
        assert!(settled.cleanup_incomplete);
        assert!(Package::parse(&fs::read(temp.output()).unwrap()).is_ok());
        let directory = fs::read_dir(&temp.0)
            .unwrap()
            .map(|entry| entry.unwrap().path())
            .find(|path| {
                path.file_name()
                    .unwrap()
                    .as_encoded_bytes()
                    .starts_with(b".soda-tmp-")
            })
            .unwrap();
        assert_eq!(fs::read(directory.join("FOREIGN")).unwrap(), b"KEEP");
    }
}
