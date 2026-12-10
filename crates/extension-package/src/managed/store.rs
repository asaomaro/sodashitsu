use super::{self as managed, ConfigLocation, Error, Result, artifact};
use crate::{CONTAINER_BYTES, Manifest, Package, PackageHeader};
use serde::Serialize;
use sodashitsu_extension_host::{
    registration::{Entry, PackageRef, RegistrationEdit},
    store::{
        StoreError, StoreResult, WriteOperation, WriteReport,
        edit::{edit_in, inspect_in},
    },
    trust::{self, Digest},
};
use sodashitsu_persist::{
    Kind, Stage,
    file::{self, BoundedFile, ParentDir, ReadPolicy},
    operation::{Context, Operation, OperationPool, WriterGate},
};
use std::{
    fmt,
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
    time::Duration,
};
#[cfg(all(test, target_os = "linux", target_env = "gnu"))]
#[path = "store_tests.rs"]
mod tests;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ArtifactState {
    NotCreated,
    Unknown,
    Retained,
    Complete,
}
/// Placement state only. Complete does not attest to subsequent external edits.
#[derive(Clone, Serialize)]
pub struct ArtifactReport {
    pub install_id: String,
    pub state: ArtifactState,
}
impl fmt::Debug for ArtifactReport {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ArtifactReport")
            .field("state", &self.state)
            .finish_non_exhaustive()
    }
}
#[derive(Clone)]
pub struct ArtifactMonitor(Arc<Mutex<ArtifactReport>>);
impl ArtifactMonitor {
    pub fn snapshot(&self) -> ArtifactReport {
        self.0.lock().unwrap_or_else(|p| p.into_inner()).clone()
    }
    fn set(&self, state: ArtifactState) {
        self.0.lock().unwrap_or_else(|p| p.into_inner()).state = state;
    }
}
#[derive(Clone)]
pub enum PackageResult {
    Install(InstallReport),
    Change(ChangeReport),
}
#[derive(Clone)]
pub struct PackageMonitor {
    pub artifact: Option<ArtifactMonitor>,
    result: Arc<Mutex<Option<PackageResult>>>,
}
impl PackageMonitor {
    pub fn result(&self) -> Option<PackageResult> {
        self.result
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .clone()
    }
    fn set(&self, value: PackageResult) {
        *self.result.lock().unwrap_or_else(|p| p.into_inner()) = Some(value);
    }
}

pub struct Accepted<T> {
    pub operation: Operation<Result<T>>,
    pub artifact: ArtifactMonitor,
}
impl<T> fmt::Debug for Accepted<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("AcceptedPackageOperation")
            .field("artifact", &self.artifact.snapshot())
            .finish_non_exhaustive()
    }
}
#[derive(Clone, Serialize)]
pub struct InstallReport {
    pub id: String,
    pub version: String,
    pub digest: String,
    pub install_id: String,
    pub enabled: bool,
    pub updated: bool,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ListStatus {
    Unverified,
    Missing,
    Invalid,
}
#[derive(Serialize)]
pub struct ListItem {
    pub id: String,
    pub install_id: String,
    pub digest: String,
    pub enabled: bool,
    pub status: ListStatus,
    pub manifest: Option<Manifest>,
    pub issue: Option<String>,
}
#[derive(Serialize)]
pub struct ListReport {
    pub packages: Vec<ListItem>,
}
/// A validated current extension author ID, not a filesystem path or entity ID.
#[derive(Clone, PartialEq, Eq)]
pub struct ManagedId(String);
impl ManagedId {
    pub fn parse(value: &str) -> Result<Self> {
        if !sodashitsu_extension_host::registration::identifier(value) {
            return Err(Error::Format(crate::Error::Value));
        }
        Ok(Self(value.into()))
    }
    pub fn as_str(&self) -> &str {
        &self.0
    }
}
impl fmt::Debug for ManagedId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ManagedId")
            .field("bytes", &self.0.len())
            .finish_non_exhaustive()
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Action {
    Enable,
    Disable,
    Remove,
}
#[derive(Clone, Serialize)]
pub struct ChangeReport {
    pub id: String,
    pub install_id: String,
    pub action: Action,
    pub enabled: Option<bool>,
    pub changed: bool,
}
#[derive(Clone, Default)]
struct Hooks {
    #[cfg(test)]
    after_source: Option<Arc<dyn Fn() + Send + Sync>>,
    #[cfg(test)]
    after_populate: Option<Arc<dyn Fn() + Send + Sync>>,
    #[cfg(test)]
    before_commit: Option<Arc<dyn Fn() + Send + Sync>>,
    #[cfg(test)]
    in_commit: Option<Arc<dyn Fn() + Send + Sync>>,
}
impl Hooks {
    fn after_source(&self) {
        #[cfg(test)]
        if let Some(h) = &self.after_source {
            h();
        }
    }
    fn after_populate(&self) {
        #[cfg(test)]
        if let Some(h) = &self.after_populate {
            h();
        }
    }
    fn before_commit(&self) {
        #[cfg(test)]
        if let Some(h) = &self.before_commit {
            h();
        }
    }
    fn in_commit(&self) {
        #[cfg(test)]
        if let Some(h) = &self.in_commit {
            h();
        }
    }
}
#[derive(Clone)]
pub struct Store {
    pool: OperationPool,
    writer: WriterGate,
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
            writer: WriterGate::new(),
            timeout,
            hooks: Hooks::default(),
        }
    }
    pub fn is_writing(&self) -> bool {
        self.writer.is_busy()
    }
    pub fn install(
        &self,
        location: ConfigLocation,
        input: PathBuf,
    ) -> sodashitsu_persist::Result<Accepted<InstallReport>> {
        artifact::validate_location(&location)?;
        if !input.is_absolute() || input.as_os_str().len() > 4096 {
            return Err(sodashitsu_persist::Error::new(
                Kind::InvalidPath,
                Stage::Open,
            ));
        }
        let mut bytes = [0; 16];
        getrandom::fill(&mut bytes)
            .map_err(|_| sodashitsu_persist::Error::new(Kind::Entropy, Stage::Operation))?;
        bytes[6] = (bytes[6] & 15) | 0x40;
        bytes[8] = (bytes[8] & 63) | 0x80;
        let artifact = ArtifactMonitor(Arc::new(Mutex::new(ArtifactReport {
            install_id: uuid::Uuid::from_bytes(bytes).to_string(),
            state: ArtifactState::NotCreated,
        })));
        let monitor = artifact.clone();
        let hooks = self.hooks.clone();
        let operation = self.writer.start(&self.pool, self.timeout, move |ctx| {
            managed::lift(install(
                ctx,
                &location,
                &Input::Path(input),
                None,
                &monitor,
                &hooks,
            ))
        })?;
        Ok(Accepted {
            operation,
            artifact,
        })
    }
    /// Trusted registration path: source identity and the native package digest
    /// must have been captured from one verified discovery read.
    pub fn install_for_registration(
        &self,
        location: &ConfigLocation,
        source: super::CheckedSource,
    ) -> StoreResult<(WriteOperation, PackageMonitor)> {
        artifact::validate_location(location).map_err(StoreError::from)?;
        let mut bytes = [0; 16];
        getrandom::fill(&mut bytes).map_err(|_| {
            StoreError::from(sodashitsu_persist::Error::new(
                Kind::Entropy,
                Stage::Operation,
            ))
        })?;
        bytes[6] = (bytes[6] & 15) | 0x40;
        bytes[8] = (bytes[8] & 63) | 0x80;
        let artifact = ArtifactMonitor(Arc::new(Mutex::new(ArtifactReport {
            install_id: uuid::Uuid::from_bytes(bytes).to_string(),
            state: ArtifactState::NotCreated,
        })));
        let monitor = PackageMonitor {
            artifact: Some(artifact.clone()),
            result: Arc::new(Mutex::new(None)),
        };
        let worker_monitor = monitor.clone();
        let hooks = self.hooks.clone();
        let location = location.clone();
        let expected = source.package_digest;
        let operation = self
            .writer
            .start(&self.pool, self.timeout, move |ctx| {
                let result = install(
                    ctx,
                    &location,
                    &Input::Checked(source),
                    Some(expected),
                    &artifact,
                    &hooks,
                );
                match result {
                    Ok(report) => {
                        worker_monitor.set(PackageResult::Install(report));
                        Ok(Ok(WriteReport { changed: true }))
                    }
                    Err(Error::Persistence(e)) => Err(e),
                    Err(e) => Ok(Err(store_error(e))),
                }
            })
            .map_err(StoreError::from)?;
        Ok((WriteOperation::from_trusted_operation(operation), monitor))
    }
    /// Enable only a current registration with this root-aware trust digest;
    /// this digest is distinct from the native package hash.
    pub fn enable_for_registration(
        &self,
        location: &ConfigLocation,
        id: ManagedId,
        expected_registration_digest: Digest,
    ) -> StoreResult<(WriteOperation, PackageMonitor)> {
        artifact::validate_location(location).map_err(StoreError::from)?;
        let monitor = PackageMonitor {
            artifact: None,
            result: Arc::new(Mutex::new(None)),
        };
        let worker_monitor = monitor.clone();
        let hooks = self.hooks.clone();
        let location = location.clone();
        let operation = self
            .writer
            .start(&self.pool, self.timeout, move |ctx| {
                match change(
                    ctx,
                    &location,
                    &id,
                    Action::Enable,
                    Some(expected_registration_digest),
                    &hooks,
                ) {
                    Ok(report) => {
                        let changed = report.changed;
                        worker_monitor.set(PackageResult::Change(report));
                        Ok(Ok(WriteReport { changed }))
                    }
                    Err(Error::Persistence(e)) => Err(e),
                    Err(e) => Ok(Err(store_error(e))),
                }
            })
            .map_err(StoreError::from)?;
        Ok((WriteOperation::from_trusted_operation(operation), monitor))
    }
    pub fn list(
        &self,
        location: ConfigLocation,
    ) -> sodashitsu_persist::Result<Operation<Result<ListReport>>> {
        artifact::validate_location(&location)?;
        self.pool
            .start(self.timeout, move |ctx| managed::lift(list(ctx, &location)))
    }
    /// Local management only. Project approval remains a separate host action.
    /// Disable/remove do not open payload and never delete code or user data.
    pub fn change(
        &self,
        location: ConfigLocation,
        id: ManagedId,
        action: Action,
    ) -> sodashitsu_persist::Result<Operation<Result<ChangeReport>>> {
        artifact::validate_location(&location)?;
        let hooks = self.hooks.clone();
        self.writer.start(&self.pool, self.timeout, move |ctx| {
            managed::lift(change(ctx, &location, &id, action, None, &hooks))
        })
    }
}
impl fmt::Debug for Store {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ManagedPackageStore")
            .field("busy", &self.writer.is_busy())
            .field("in_flight", &self.pool.in_flight())
            .finish_non_exhaustive()
    }
}
fn store_error(error: Error) -> StoreError {
    match error {
        Error::Persistence(e) => StoreError::from(e),
        Error::Registration(e) => e,
        Error::Conflict => StoreError::ConfigurationChanged,
        Error::Format(_) | Error::NotManaged | Error::Integrity | Error::Scope => {
            StoreError::InvalidInput
        }
    }
}
enum Input {
    Path(PathBuf),
    Checked(super::CheckedSource),
}
fn final_error(error: Error) -> sodashitsu_persist::Error {
    match error {
        Error::Persistence(e) => e,
        _ => sodashitsu_persist::Error::new(Kind::ConditionChanged, Stage::Commit),
    }
}
fn same_directory(a: file::Metadata, b: file::Metadata) -> bool {
    a.identity == b.identity && a.uid == b.uid && a.mode == b.mode && a.file_type == b.file_type
}
fn current_edit(
    document: &sodashitsu_extension_host::registration::Document,
    entry: Entry,
) -> Result<(RegistrationEdit, bool)> {
    if let Some(old) = document.entries().iter().find(|old| old.id() == entry.id()) {
        if old.package().is_none() || !old.package_binding_matches().map_err(|_| Error::Conflict)? {
            return Err(Error::Conflict);
        }
        Ok((RegistrationEdit::replace(old.id(), entry), true))
    } else {
        Ok((RegistrationEdit::add(entry), false))
    }
}
fn install(
    ctx: &Context,
    location: &ConfigLocation,
    input: &Input,
    expected_package_digest: Option<Digest>,
    monitor: &ArtifactMonitor,
    hooks: &Hooks,
) -> Result<InstallReport> {
    let root = artifact::root(ctx, location)?;
    let before = inspect_in(ctx, location)?;
    root.verify_current(ctx)?;
    hooks.after_source();
    let bytes = match input {
        Input::Path(path) => BoundedFile::open(
            ctx,
            path,
            ReadPolicy {
                max_bytes: CONTAINER_BYTES,
                expected_uid: None,
                forbidden_mode: 0o022,
            },
        )?
        .read_stable(ctx)?,
        Input::Checked(source) => source.read(ctx)?,
    };
    let package = Package::parse(&bytes)?;
    if expected_package_digest.is_some_and(|expected| package.digest() != expected.to_hex()) {
        return Err(Error::Conflict);
    }
    let id = monitor.snapshot().install_id;
    let entry = package.manifest().bind(
        &artifact::payload_path(location, &id),
        location.scope(),
        std::env::consts::OS,
        std::env::consts::ARCH,
    )?;
    let reference = PackageRef::new(
        &id,
        package.digest(),
        &entry
            .package_binding_digest()
            .map_err(|_| Error::Integrity)?,
    )
    .map_err(|_| Error::Integrity)?;
    let entry = entry
        .with_package(reference)
        .map_err(|_| Error::Integrity)?;
    let (edit, updated) = current_edit(before.document(), entry.clone())?;
    before
        .document()
        .plan_edit(location.scope(), &edit)
        .map_err(|_| Error::Conflict)?;
    let (mut dirs, scope_created) = artifact::scope_dir(ctx, location, root, true)?;
    if scope_created && before.scope_directory_exists() {
        return Err(Error::Conflict);
    }
    let created_scope = if scope_created {
        let meta = dirs.last().expect("created scope").metadata(ctx)?;
        if meta.mode != 0o700 {
            return Err(Error::Conflict);
        }
        Some(meta)
    } else {
        None
    };
    let (packages, _) =
        ParentDir::create_child_private(ctx, dirs.last().expect("scope"), Path::new("packages"))?;
    if packages.metadata(ctx)?.mode != 0o700 {
        return Err(Error::Integrity);
    }
    dirs.push(packages);
    // A failed publish may have created this UUID path; do not erase that truth.
    monitor.set(ArtifactState::Unknown);
    let (directory, created) =
        ParentDir::create_child_private(ctx, dirs.last().expect("packages"), Path::new(&id))?;
    if !created {
        monitor.set(ArtifactState::NotCreated);
        return Err(Error::Conflict);
    }
    monitor.set(ArtifactState::Retained);
    dirs.push(directory);
    let (payload, created) = ParentDir::create_child_private(
        ctx,
        dirs.last().expect("installation"),
        Path::new("payload"),
    )?;
    if !created {
        return Err(Error::Conflict);
    }
    dirs.push(payload);
    artifact::populate(ctx, &mut dirs, &package)?;
    monitor.set(ArtifactState::Complete);
    hooks.after_populate();
    artifact::verify_in(ctx, location, &entry)?;
    let current = inspect_in(ctx, location)?;
    if scope_created {
        if before.exists() || current.exists() || before.document() != current.document() {
            return Err(Error::Conflict);
        }
        if !same_directory(before.root_metadata(), current.root_metadata())
            || !current.scope_directory_metadata().is_some_and(|meta| {
                same_directory(created_scope.expect("created scope metadata"), meta)
            })
        {
            return Err(Error::Conflict);
        }
    } else if before.version() != current.version() {
        return Err(Error::Conflict);
    }
    for dir in &dirs {
        dir.verify_current(ctx)?;
    }
    hooks.before_commit();
    edit_in(ctx, location, current.version(), &edit, || {
        hooks.in_commit();
        for dir in &dirs {
            dir.verify_current(ctx)?;
        }
        artifact::verify_in(ctx, location, &entry)
            .map(|_| ())
            .map_err(final_error)
    })?;
    Ok(InstallReport {
        id: package.manifest().id().into(),
        version: package.manifest().version().into(),
        digest: package.digest().into(),
        install_id: id,
        enabled: false,
        updated,
    })
}
fn list(ctx: &Context, location: &ConfigLocation) -> Result<ListReport> {
    match file::metadata(ctx, artifact::location_path(location)) {
        Err(e) if e.os_code == Some(2) => {
            return Ok(ListReport {
                packages: Vec::new(),
            });
        }
        Err(e) => return Err(e.into()),
        Ok(_) => {}
    }
    let root = artifact::root(ctx, location)?;
    let snapshot = inspect_in(ctx, location)?;
    let mut packages = Vec::new();
    for entry in snapshot.document().entries() {
        let Some(reference) = entry.package() else {
            continue;
        };
        let header = (|| {
            let dirs = artifact::open(ctx, location, reference.install_id())?;
            let bytes = artifact::read_header(ctx, &dirs)?;
            let header = PackageHeader::parse(&bytes)?;
            artifact::bound(&header, location, entry)?;
            for dir in &dirs {
                dir.verify_current(ctx)?;
            }
            Ok::<_, Error>(header.manifest().clone())
        })();
        let (status, manifest, issue) = match header {
            Ok(manifest) => (ListStatus::Unverified, Some(manifest), None),
            Err(e) if managed::interrupted(&e) => return Err(e),
            Err(e) => {
                let status = if matches!(e,Error::Persistence(e) if e.os_code==Some(2)) {
                    ListStatus::Missing
                } else {
                    ListStatus::Invalid
                };
                (status, None, Some(format!("{e:?}")))
            }
        };
        packages.push(ListItem {
            id: entry.id().into(),
            install_id: reference.install_id().into(),
            digest: reference.digest().into(),
            enabled: entry.enabled(),
            status,
            manifest,
            issue,
        });
    }
    root.verify_current(ctx)?;
    Ok(ListReport { packages })
}
fn change(
    ctx: &Context,
    location: &ConfigLocation,
    id: &ManagedId,
    action: Action,
    expected_registration_digest: Option<Digest>,
    hooks: &Hooks,
) -> Result<ChangeReport> {
    let root = if expected_registration_digest.is_some() {
        Some(artifact::root(ctx, location)?)
    } else {
        None
    };
    let before = inspect_in(ctx, location)?;
    let entry = before
        .document()
        .entries()
        .iter()
        .find(|entry| entry.id() == id.as_str())
        .ok_or(Error::Registration(
            sodashitsu_extension_host::store::StoreError::EntryMissing,
        ))?;
    if let Some(expected) = expected_registration_digest {
        let scope_root = match location {
            ConfigLocation::User { .. } => None,
            ConfigLocation::Project { root } => Some(root.to_str().ok_or(Error::Scope)?),
        };
        if trust::fingerprint(scope_root, entry).map_err(|_| Error::Scope)? != expected {
            return Err(Error::Conflict);
        }
        root.as_ref().expect("checked root").verify_current(ctx)?;
    }
    let reference = entry.package().ok_or(Error::NotManaged)?;
    if action != Action::Disable
        && !entry
            .package_binding_matches()
            .map_err(|_| Error::Integrity)?
    {
        return Err(Error::Conflict);
    }
    if action == Action::Enable {
        artifact::verify_in(ctx, location, entry)?;
    }
    let enabled = match action {
        Action::Enable => Some(true),
        Action::Disable => Some(false),
        Action::Remove => None,
    };
    let edit = if let Some(enabled) = enabled {
        let next = entry.with_enabled(enabled).map_err(|error| match error {
            sodashitsu_extension_host::registration::Error::Limit => {
                Error::Registration(sodashitsu_extension_host::store::StoreError::TooLarge)
            }
            _ => Error::Integrity,
        })?;
        RegistrationEdit::replace(id.as_str(), next)
    } else {
        RegistrationEdit::remove(id.as_str())
    };
    hooks.before_commit();
    // A current-document no-op has no commit callback. Still perform the final
    // content check when explicitly enabling an already-enabled registration.
    if action == Action::Enable && entry.enabled() {
        artifact::verify_in(ctx, location, entry)?;
    }
    let report = edit_in(ctx, location, before.version(), &edit, || {
        hooks.in_commit();
        if action == Action::Enable {
            artifact::verify_in(ctx, location, entry)
                .map(|_| ())
                .map_err(final_error)
        } else {
            Ok(())
        }
    })?;
    Ok(ChangeReport {
        id: id.as_str().into(),
        install_id: reference.install_id().into(),
        action,
        enabled,
        changed: report.changed,
    })
}
