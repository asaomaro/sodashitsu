//! Current registration edits over trusted locations. Reads never initialize state.
use super::{StoreError, StoreResult, WriteOperation, WriteReport, interrupted, lift};
use crate::registration::{Document, EditError, FILE_BYTES, RegistrationEdit, Scope};
use sha2::{Digest, Sha256};
use sodashitsu_persist::{
    Error, Kind, Stage,
    atomic::{CommitMode, PreparedWrite},
    file::{self, BoundedFile, Metadata, ParentDir, ReadPolicy},
    lock::{LockLease, LockOptions},
    operation::{Context, Operation, OperationPool, WriterGate},
};
use std::{
    fmt,
    path::{Path, PathBuf},
    time::Duration,
};
const NAME: &str = "extensions.json";

/// Constructed by the trusted host, never deserialized from an HTTP path.
#[derive(Clone)]
pub enum ConfigLocation {
    User { directory: PathBuf },
    Project { root: PathBuf },
}
impl ConfigLocation {
    pub fn scope(&self) -> Scope {
        match self {
            Self::User { .. } => Scope::User,
            Self::Project { .. } => Scope::Project,
        }
    }
    fn root(&self) -> &Path {
        match self {
            Self::User { directory } => directory,
            Self::Project { root } => root,
        }
    }
    pub fn path(&self) -> PathBuf {
        match self {
            Self::User { directory } => directory.join(NAME),
            Self::Project { root } => root.join(".soda").join(NAME),
        }
    }
}
impl fmt::Debug for ConfigLocation {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ConfigLocation")
            .field("scope", &self.scope())
            .finish_non_exhaustive()
    }
}
/// Opaque whole-source version; deliberately distinct from an Entry digest.
#[derive(Clone, PartialEq, Eq)]
pub struct SourceVersion(String);
impl SourceVersion {
    pub fn from_hex(value: &str) -> Option<Self> {
        crate::trust::Digest::from_hex(value).map(|_| Self(value.to_owned()))
    }
    pub fn as_hex(&self) -> &str {
        &self.0
    }
}
impl fmt::Debug for SourceVersion {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("SourceVersion([redacted])")
    }
}
#[derive(Debug)]
pub struct ConfigSnapshot {
    document: Document,
    exists: bool,
    root_metadata: Metadata,
    scope_directory_metadata: Option<Metadata>,
    version: SourceVersion,
}
impl ConfigSnapshot {
    pub fn document(&self) -> &Document {
        &self.document
    }
    pub fn exists(&self) -> bool {
        self.exists
    }
    /// Whether the registration's containing directory existed in this stable
    /// read (the user root, or the project's .soda). File absence is separate.
    pub fn scope_directory_exists(&self) -> bool {
        self.scope_directory_metadata.is_some()
    }
    /// Identity, owner and mode from the same stable source read as version().
    /// Directory timestamps are not part of the source-version contract.
    pub fn root_metadata(&self) -> Metadata {
        self.root_metadata
    }
    pub fn scope_directory_metadata(&self) -> Option<Metadata> {
        self.scope_directory_metadata
    }
    pub fn version(&self) -> &SourceVersion {
        &self.version
    }
}
#[derive(Clone)]
pub struct ConfigEditStore {
    pool: OperationPool,
    writer: WriterGate,
    timeout: Duration,
}
impl fmt::Debug for ConfigEditStore {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ConfigEditStore")
            .field("busy", &self.writer.is_busy())
            .finish_non_exhaustive()
    }
}
impl ConfigEditStore {
    pub fn new(pool: OperationPool) -> Self {
        Self::with_timeout(pool, Duration::from_secs(2))
    }
    pub fn with_timeout(pool: OperationPool, timeout: Duration) -> Self {
        Self {
            pool,
            writer: WriterGate::new(),
            timeout,
        }
    }
    pub fn is_writing(&self) -> bool {
        self.writer.is_busy()
    }
    pub fn inspect(
        &self,
        location: ConfigLocation,
    ) -> sodashitsu_persist::Result<Operation<StoreResult<ConfigSnapshot>>> {
        self.pool
            .start(self.timeout, move |ctx| match inspect(ctx, &location) {
                Err(StoreError::Persistence(error)) => Err(error),
                result => Ok(result.map(|source| source.snapshot)),
            })
    }
    pub fn edit(
        &self,
        location: ConfigLocation,
        version: SourceVersion,
        edit: RegistrationEdit,
    ) -> StoreResult<WriteOperation> {
        edit.validate(location.scope()).map_err(edit_error)?;
        let operation = self.writer.start(&self.pool, self.timeout, move |ctx| {
            lift(write(ctx, &location, &version, &edit))
        })?;
        Ok(WriteOperation::new(operation))
    }
}
fn edit_error(error: EditError) -> StoreError {
    match error {
        EditError::EntryExists => StoreError::EntryExists,
        EditError::EntryMissing => StoreError::EntryMissing,
        EditError::Limit => StoreError::TooLarge,
        EditError::InvalidInput | EditError::Scope => StoreError::InvalidInput,
    }
}
fn disk_error(error: Error) -> StoreError {
    if interrupted(error) {
        return StoreError::Persistence(error);
    }
    match error.kind {
        Kind::IdentityChanged | Kind::ParentChanged | Kind::ConditionChanged => {
            StoreError::ConfigurationChanged
        }
        Kind::Symlink
        | Kind::NotRegular
        | Kind::NotDirectory
        | Kind::WrongOwner
        | Kind::Permissions
        | Kind::Io(std::io::ErrorKind::NotADirectory) => StoreError::ConfigurationUnsafe,
        Kind::TooLarge => StoreError::ConfigurationInvalid,
        _ => StoreError::ConfigurationUnreadable,
    }
}
fn changed() -> StoreError {
    StoreError::ConfigurationChanged
}
fn condition() -> Error {
    Error::new(Kind::ConditionChanged, Stage::Commit)
}
fn stable_directory(a: Metadata, b: Metadata) -> bool {
    a.identity == b.identity && a.uid == b.uid && a.mode == b.mode && a.file_type == b.file_type
}
fn ancestors(ctx: &Context, root: &Path) -> StoreResult<()> {
    let uid = file::current_uid()?;
    for ancestor in root.ancestors().skip(1) {
        let real = file::canonicalize(ctx, ancestor).map_err(disk_error)?;
        let meta = file::metadata(ctx, &real).map_err(disk_error)?;
        let sticky = meta.mode & 0o1000 != 0;
        if (meta.uid != uid && meta.uid != 0) || (meta.mode & 0o002 != 0 && !sticky) {
            return Err(StoreError::ConfigurationUnsafe);
        }
    }
    Ok(())
}
struct Opened<'a> {
    root: ParentDir<'a>,
    child: Option<ParentDir<'a>>,
}
impl Opened<'_> {
    fn parent(&self, project: bool) -> Option<&ParentDir<'_>> {
        if project {
            self.child.as_ref()
        } else {
            Some(&self.root)
        }
    }
}
fn open<'a>(ctx: &'a Context, location: &ConfigLocation) -> StoreResult<Opened<'a>> {
    let root = ParentDir::open(ctx, location.root()).map_err(disk_error)?;
    // Roots are captured canonical directories. Do not edit through a new alias.
    if root.path() != location.root() {
        return Err(StoreError::ConfigurationUnsafe);
    }
    let child = if location.scope() == Scope::Project {
        ancestors(ctx, root.path())?;
        match ParentDir::open_child(ctx, &root, Path::new(".soda")) {
            Ok(child) => Some(child),
            Err(error) if error.os_code == Some(2) => None,
            Err(error) => return Err(disk_error(error)),
        }
    } else {
        None
    };
    Ok(Opened { root, child })
}
struct Source {
    snapshot: ConfigSnapshot,
    root: Metadata,
    child: Option<Metadata>,
}
fn inspect(ctx: &Context, location: &ConfigLocation) -> StoreResult<Source> {
    let dirs = open(ctx, location)?;
    read(ctx, location, &dirs)
}
fn read(ctx: &Context, location: &ConfigLocation, dirs: &Opened<'_>) -> StoreResult<Source> {
    let project = location.scope() == Scope::Project;
    let root = dirs.root.metadata(ctx).map_err(disk_error)?;
    let child = dirs
        .child
        .as_ref()
        .map(|d| d.metadata(ctx))
        .transpose()
        .map_err(disk_error)?;
    let parent = dirs.parent(project);
    let opened = parent.map(|parent| {
        BoundedFile::open_at(
            ctx,
            parent,
            Path::new(NAME),
            ReadPolicy::private(FILE_BYTES)?,
        )
    });
    let (meta, bytes) = match opened {
        None => (None, Vec::new()),
        Some(Err(error)) if error.os_code == Some(2) => (None, Vec::new()),
        Some(Err(error)) => return Err(disk_error(error)),
        Some(Ok(file)) => {
            let meta = file.metadata();
            let bytes = file.read_stable(ctx).map_err(disk_error)?;
            if file::metadata(ctx, &location.path()).map_err(disk_error)? != meta {
                return Err(changed());
            }
            (Some(meta), bytes)
        }
    };
    dirs.root.verify_current(ctx).map_err(disk_error)?;
    if !stable_directory(root, dirs.root.metadata(ctx).map_err(disk_error)?) {
        return Err(changed());
    }
    if let Some(parent) = dirs.child.as_ref() {
        parent.verify_current(ctx).map_err(disk_error)?;
        if !stable_directory(child.unwrap(), parent.metadata(ctx).map_err(disk_error)?) {
            return Err(changed());
        }
    } else if project {
        match file::metadata(ctx, &location.root().join(".soda")) {
            Err(error) if error.os_code == Some(2) => {}
            Err(error) => return Err(disk_error(error)),
            Ok(_) => return Err(changed()),
        }
    }
    let document = if meta.is_some() {
        Document::parse(&bytes, location.scope()).map_err(|_| StoreError::ConfigurationInvalid)?
    } else {
        Document::empty()
    };
    let version = version(location, root, child, meta, &bytes);
    Ok(Source {
        snapshot: ConfigSnapshot {
            document,
            exists: meta.is_some(),
            root_metadata: root,
            scope_directory_metadata: if project { child } else { Some(root) },
            version,
        },
        root,
        child,
    })
}
fn version(
    location: &ConfigLocation,
    root: Metadata,
    child: Option<Metadata>,
    file: Option<Metadata>,
    bytes: &[u8],
) -> SourceVersion {
    fn directory(hash: &mut Sha256, meta: Metadata) {
        hash.update(meta.identity.device.to_le_bytes());
        hash.update(meta.identity.inode.to_le_bytes());
        hash.update(meta.uid.to_le_bytes());
        hash.update(meta.mode.to_le_bytes());
    }
    let mut hash = Sha256::new();
    hash.update(b"sodashitsu/native-registration-source/v1\0");
    hash.update([u8::from(location.scope() == Scope::Project)]);
    let path = location.path();
    let path = path.as_os_str().as_encoded_bytes();
    hash.update((path.len() as u64).to_le_bytes());
    hash.update(path);
    directory(&mut hash, root);
    hash.update([u8::from(child.is_some())]);
    if let Some(child) = child {
        directory(&mut hash, child);
    }
    hash.update([u8::from(file.is_some())]);
    if let Some(file) = file {
        directory(&mut hash, file);
        hash.update(file.len.to_le_bytes());
        for stamp in [file.mtime, file.ctime] {
            hash.update(stamp.0.to_le_bytes());
            hash.update(stamp.1.to_le_bytes());
        }
    }
    hash.update(bytes);
    use fmt::Write;
    let mut text = String::with_capacity(64);
    for byte in hash.finalize() {
        write!(&mut text, "{byte:02x}").expect("string write");
    }
    SourceVersion(text)
}
fn write(
    ctx: &Context,
    location: &ConfigLocation,
    expected: &SourceVersion,
    edit: &RegistrationEdit,
) -> StoreResult<WriteReport> {
    edit_in(ctx, location, expected, edit, || Ok(()))
}
/// Trusted synchronous read inside an already owned persistence worker.
/// Does not admit another worker or initialize a missing configuration.
pub fn inspect_in(ctx: &Context, location: &ConfigLocation) -> StoreResult<ConfigSnapshot> {
    inspect(ctx, location).map(|source| source.snapshot)
}
/// Trusted synchronous edit within the caller's operation/writer ownership.
/// Reuses the same validation, file lease, source CAS and single public commit.
/// `check` is a read-only final predicate inside commit ownership. It may use
/// this Context but must not start another commit or a nested operation.
pub fn edit_in(
    ctx: &Context,
    location: &ConfigLocation,
    expected: &SourceVersion,
    edit: &RegistrationEdit,
    check: impl FnOnce() -> sodashitsu_persist::Result<()>,
) -> StoreResult<WriteReport> {
    edit.validate(location.scope()).map_err(edit_error)?;
    write_inner(ctx, location, expected, edit, check)
}
fn write_inner(
    ctx: &Context,
    location: &ConfigLocation,
    expected: &SourceVersion,
    edit: &RegistrationEdit,
    before_final_check: impl FnOnce() -> sodashitsu_persist::Result<()>,
) -> StoreResult<WriteReport> {
    let mut dirs = open(ctx, location)?;
    let before = read(ctx, location, &dirs)?;
    if &before.snapshot.version != expected {
        return Err(changed());
    }
    let project = location.scope() == Scope::Project;
    let expected = if project && dirs.child.is_none() {
        // Check the original missing-child source before initializing our child.
        let (child, created) = ParentDir::create_child_private(ctx, &dirs.root, Path::new(".soda"))
            .map_err(disk_error)?;
        if !created {
            return Err(changed());
        }
        dirs.child = Some(child);
        let adopted = read(ctx, location, &dirs)?;
        if adopted.snapshot.exists || !stable_directory(before.root, adopted.root) {
            return Err(changed());
        }
        version(location, before.root, adopted.child, None, &[])
    } else {
        expected.clone()
    };
    let parent = dirs.parent(project).expect("initialized parent");
    let lease = LockLease::acquire(ctx, parent, Path::new(NAME), LockOptions::default())?;
    let current = read(ctx, location, &dirs)?;
    if current.snapshot.version != expected {
        return Err(changed());
    }
    let next = current
        .snapshot
        .document
        .plan_edit(location.scope(), edit)
        .map_err(edit_error)?;
    if next == current.snapshot.document {
        lease.release()?;
        return Ok(WriteReport { changed: false });
    }
    let bytes = next.to_json().map_err(|_| StoreError::TooLarge)?;
    let prepared = PreparedWrite::prepare(ctx, parent, Path::new(NAME), bytes.as_bytes())?;
    let mode = if current.snapshot.exists {
        CommitMode::Replace
    } else {
        CommitMode::CreateOnly
    };
    prepared.commit_with_check(ctx, Some(&lease), mode, || {
        before_final_check()?;
        match inspect(ctx, location) {
            Ok(source) if source.snapshot.version == expected => Ok(()),
            Err(StoreError::Persistence(error)) => Err(error),
            _ => Err(condition()),
        }
    })?;
    lease.release()?;
    Ok(WriteReport { changed: true })
}

#[cfg(all(test, target_os = "linux", target_env = "gnu"))]
mod tests {
    use super::*;
    use crate::registration::Entry;
    use sodashitsu_persist::{TargetEffect, operation::Outcome};
    use std::os::unix::fs::DirBuilderExt;
    struct Temp(PathBuf);
    impl Temp {
        fn new() -> Self {
            static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
            let path = std::env::temp_dir().join(format!(
                "soda-config-edit-{}-{}-{}",
                std::process::id(),
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .unwrap()
                    .as_nanos(),
                NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
            ));
            std::fs::DirBuilder::new()
                .mode(0o700)
                .create(&path)
                .unwrap();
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
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }
    fn add() -> RegistrationEdit {
        RegistrationEdit::add(Entry::from_value(serde_json::json!({"id":"added","execution":{"kind":"native","program":"/fixture"}}),Scope::User).unwrap())
    }
    #[tokio::test]
    async fn final_store_check_rejects_a_manual_change_after_prepare() {
        for existing in [false, true] {
            let temp = Temp::new();
            let location = temp.location();
            let path = location.path();
            if existing {
                std::fs::write(&path, Document::empty().to_json().unwrap()).unwrap();
            }
            let observed = path.clone();
            let outcome = OperationPool::new()
                .start(Duration::from_secs(10), move |ctx| {
                    let expected = inspect(ctx, &location).unwrap().snapshot.version;
                    lift(write_inner(ctx, &location, &expected, &add(), || {
                        std::fs::write(&path, b"manual bytes after prepare").unwrap();
                        Ok(())
                    }))
                })
                .unwrap()
                .wait()
                .await;
            match outcome {
                Outcome::Finished(Err(error)) => {
                    assert_eq!(error.kind, Kind::ConditionChanged);
                    assert_eq!(error.effect, TargetEffect::None);
                    assert!(!error.cleanup_incomplete);
                }
                other => panic!("unexpected {other:?}"),
            }
            assert_eq!(
                std::fs::read(&observed).unwrap(),
                b"manual bytes after prepare"
            );
            assert_eq!(std::fs::read_dir(&temp.0).unwrap().count(), 1);
        }
    }
    #[tokio::test(start_paused = true)]
    async fn accepted_store_commit_retains_gate_pool_and_lease_after_caller_cancellation() {
        let temp = Temp::new();
        let location = temp.location();
        let pool = OperationPool::new();
        let store = ConfigEditStore::new(pool.clone());
        let (ready, entered) = tokio::sync::oneshot::channel();
        let (resume, gate) = std::sync::mpsc::channel();
        let op = store
            .writer
            .start(&store.pool, Duration::from_secs(10), move |ctx| {
                let expected = inspect(ctx, &location).unwrap().snapshot.version;
                lift(write_inner(ctx, &location, &expected, &add(), || {
                    ready.send(()).unwrap();
                    gate.recv().unwrap();
                    Ok(())
                }))
            })
            .unwrap();
        entered.await.unwrap();
        let monitor = op.cancellation();
        monitor.cancel();
        tokio::time::advance(Duration::from_secs(10)).await;
        let pending = match op.wait().await {
            Outcome::CommitInProgress(pending) => pending,
            other => panic!("unexpected {other:?}"),
        };
        assert!(store.is_writing());
        assert_eq!(pool.in_flight(), 1);
        assert!(temp.0.join("extensions.json.lock").is_file());
        assert!(!temp.location().path().exists());
        resume.send(()).unwrap();
        assert!(pending.wait().await.unwrap().unwrap().changed);
        monitor.settled().await;
        assert!(!store.is_writing());
        assert_eq!(pool.in_flight(), 0);
        assert_eq!(std::fs::read_dir(&temp.0).unwrap().count(), 1);
        let document =
            Document::parse(&std::fs::read(temp.location().path()).unwrap(), Scope::User).unwrap();
        assert_eq!(document.entries()[0].id(), "added");
    }
}
