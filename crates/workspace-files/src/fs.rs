//! Filesystem validation only. Actual caller/scope authorization is a predicate.
use crate::*;
use sodashitsu_persist::{
    file::{BoundedFile, DirectoryPolicy, FileType, Metadata, ParentDir, ReadPolicy},
    operation::Context,
};
use std::{
    path::Path,
    sync::atomic::{AtomicBool, Ordering},
    time::Instant,
};
mod search;
mod write;
pub use search::{search, search_scoped};
pub use write::{save, save_scoped};

pub(super) fn persistence(error: sodashitsu_persist::Error) -> Error {
    use sodashitsu_persist::Kind;
    match error.kind {
        Kind::Unsupported => Error::Unsupported,
        Kind::IdentityChanged | Kind::ParentChanged | Kind::ConditionChanged => Error::Changed,
        Kind::InvalidPath | Kind::InvalidLimit => Error::Invalid,
        Kind::TooLarge | Kind::Allocation => Error::Limit,
        Kind::WrongOwner
        | Kind::Permissions
        | Kind::Symlink
        | Kind::NotRegular
        | Kind::NotDirectory => Error::Unsupported,
        Kind::Cancelled => Error::Cancelled,
        Kind::TimedOut => Error::TimedOut,
        Kind::PoolFull | Kind::WriteBusy => Error::Busy,
        Kind::WorkerPanic
        | Kind::WorkerLost
        | Kind::OperationMismatch
        | Kind::Finished
        | Kind::AlreadyCommitting
        | Kind::NoRuntime => Error::Internal,
        Kind::Io(std::io::ErrorKind::NotFound) => Error::NotFound,
        _ => Error::Io,
    }
}
fn managed_root(path: &Path) -> bool {
    path.components().any(|part| {
        part.as_os_str()
            .to_str()
            .is_some_and(|name| name.eq_ignore_ascii_case(".git") || name.starts_with(".soda-tmp-"))
    })
}

/// Sodashitsu's project metadata is reserved from scoped editing.
pub fn managed_edit_path(path: &Path) -> bool {
    path.components().any(|part| {
        part.as_os_str()
            .to_str()
            .is_some_and(|name| name.eq_ignore_ascii_case(".soda"))
    })
}
/// Verify the configured project and capture its current identity.
pub fn project(context: &Context, root: &Path) -> Result<ProjectSpec> {
    let parent = open_project(context, root)?;
    Ok(ProjectSpec {
        root: root.to_owned(),
        identity: parent.identity(),
    })
}

/// Verify a project for a durable binding that must survive process restart.
pub fn project_instance(context: &Context, root: &Path) -> Result<ProjectInstance> {
    let parent = open_project(context, root)?;
    pinned_project_instance(context, &parent)
}

/// Attest an already-pinned project without releasing its descriptor.
pub fn pinned_project_instance(
    context: &Context,
    parent: &ParentDir<'_>,
) -> Result<ProjectInstance> {
    Ok(ProjectInstance {
        stat: parent.identity(),
        handle: parent.stable_handle(context).map_err(persistence)?,
    })
}

fn project_path_error(error: sodashitsu_persist::Error) -> Error {
    use sodashitsu_persist::Kind;
    match error.kind {
        Kind::NotDirectory | Kind::Symlink | Kind::Io(std::io::ErrorKind::NotADirectory) => {
            Error::Changed
        }
        _ => persistence(error),
    }
}

/// Pin a checked project root for the lifetime of a single operation.
pub fn open_project<'a>(context: &'a Context, root: &Path) -> Result<ParentDir<'a>> {
    open_project_with(context, root, ParentDir::open_with_policy)
}

/// Pin a project configured with a literal path, without following links.
pub fn open_project_exact<'a>(context: &'a Context, root: &Path) -> Result<ParentDir<'a>> {
    open_project_with(context, root, ParentDir::open_exact_with_policy)
}

fn open_project_with<'a>(
    context: &'a Context,
    root: &Path,
    open: impl FnOnce(&'a Context, &Path, DirectoryPolicy) -> sodashitsu_persist::Result<ParentDir<'a>>,
) -> Result<ParentDir<'a>> {
    ProjectDirectory::parse(root.to_str().ok_or(Error::Invalid)?)?;
    if managed_root(root) {
        return Err(Error::Invalid);
    }
    let parent = open(context, root, DirectoryPolicy::project()).map_err(project_path_error)?;
    if managed_root(parent.path()) {
        return Err(Error::Invalid);
    }
    parent.verify_current(context).map_err(project_path_error)?;
    Ok(parent)
}
pub(super) fn parents<'op>(
    context: &'op Context,
    project: &ProjectSpec,
    components: &[&str],
) -> Result<Vec<ParentDir<'op>>> {
    let root = ParentDir::open_with_policy(context, &project.root, DirectoryPolicy::project())
        .map_err(persistence)?;
    if root.identity() != project.identity || managed_root(root.path()) {
        return Err(Error::Changed);
    }
    let parents = child_directories(context, root, components, None)?;
    verify(context, &parents)?;
    Ok(parents)
}

fn child_directories<'op>(
    context: &'op Context,
    root: ParentDir<'op>,
    components: &[&str],
    observe_child: Option<&'op AtomicBool>,
) -> Result<Vec<ParentDir<'op>>> {
    let mut parents = vec![root];
    for name in components {
        let directory = parents.last().expect("root");
        let name = Path::new(name);
        let next = match observe_child {
            Some(flag) => ParentDir::open_child_observed(context, directory, name, flag),
            None => ParentDir::open_child(context, directory, name),
        };
        if next.is_err() && observe_child.is_some_and(|flag| flag.load(Ordering::Relaxed)) {
            parents[0].verify_current(context).map_err(persistence)?;
            return Err(Error::Changed);
        }
        parents.push(next.map_err(persistence)?);
    }
    Ok(parents)
}

fn scoped_root_error(error: Error) -> Error {
    match error {
        Error::Changed | Error::NotFound | Error::Invalid | Error::Unsupported | Error::Io => {
            Error::Stale
        }
        other => other,
    }
}

pub(super) fn verify(context: &Context, parents: &[ParentDir<'_>]) -> Result<()> {
    for parent in parents {
        parent.verify_current(context).map_err(persistence)?;
    }
    Ok(())
}
fn writable(metadata: sodashitsu_persist::file::Metadata) -> Result<bool> {
    Ok(
        metadata.uid == sodashitsu_persist::file::current_uid().map_err(persistence)?
            && metadata.links == 1
            && metadata.mode & 0o7000 == 0,
    )
}
#[derive(Debug)]
pub struct ReadData {
    pub ticket: ReadTicket,
    pub text: Text,
}

#[derive(Debug)]
pub struct ScopedReadData {
    pub ticket: ScopedReadTicket,
    pub text: Text,
}
/// Return the text and ticket from one stable descriptor read.
pub fn read(context: &Context, project: &ProjectSpec, path: &FilePath) -> Result<ReadData> {
    read_bounded(context, project, path, limits::TEXT_BYTES)
}
/// Readonly consumers may lower the byte cap without creating a write document.
pub fn read_bounded(
    context: &Context,
    project: &ProjectSpec,
    path: &FilePath,
    max_bytes: usize,
) -> Result<ReadData> {
    read_inner(context, project, None, path, max_bytes)
}

/// Read bounded text through the root already verified by a Git query.
pub fn read_pinned_bounded(
    context: &Context,
    root: &ParentDir<'_>,
    path: &FilePath,
    max_bytes: usize,
) -> Result<ReadData> {
    let project = ProjectSpec {
        root: root.path().to_owned(),
        identity: root.identity(),
    };
    let pinned = root.duplicate(context).map_err(persistence)?;
    read_inner(context, &project, Some(pinned), path, max_bytes)
}

/// Read from a uniquely identified project and distinguish a stale root from a changed file.
pub fn read_scoped_bounded(
    context: &Context,
    root: &Path,
    expected: &ProjectInstance,
    path: &FilePath,
    max_bytes: usize,
) -> Result<ScopedReadData> {
    let pinned = open_project(context, root).map_err(scoped_root_error)?;
    read_from_scoped_root(context, root, expected, pinned, path, max_bytes)
}

fn read_from_scoped_root<'op>(
    context: &'op Context,
    root: &Path,
    expected: &ProjectInstance,
    pinned: ParentDir<'op>,
    path: &FilePath,
    max_bytes: usize,
) -> Result<ScopedReadData> {
    with_scoped_root(context, pinned, expected, |context, pinned| {
        let project = ProjectSpec {
            root: root.to_owned(),
            identity: pinned.identity(),
        };
        let reserved = managed_edit_path(pinned.path())
            || managed_edit_path(root)
            || managed_edit_path(Path::new(path.as_str()));
        let mut data = read_inner(context, &project, Some(pinned), path, max_bytes)?;
        data.ticket.writable &= !reserved;
        Ok(ScopedReadData {
            ticket: ScopedReadTicket {
                file: data.ticket,
                instance: expected.clone(),
            },
            text: data.text,
        })
    })
}

/// Use the expected physical project for one read operation. The consumer
/// verifies the same pinned root before publishing its result.
pub fn with_scoped_project<T>(
    context: &Context,
    root: &Path,
    expected: &ProjectInstance,
    access: impl for<'op> FnOnce(&'op Context, ParentDir<'op>) -> Result<T>,
) -> Result<T> {
    let pinned = open_project(context, root).map_err(scoped_root_error)?;
    with_scoped_root(context, pinned, expected, access)
}

/// Use the spec derived from the pinned, expected project through final verification.
pub fn with_scoped_project_spec<T>(
    context: &Context,
    root: &Path,
    expected: &ProjectInstance,
    read: impl FnOnce(&Context, ProjectSpec) -> Result<T>,
) -> Result<T> {
    with_scoped_project(context, root, expected, |context, pinned| {
        let project = ProjectSpec {
            root: root.to_owned(),
            identity: pinned.identity(),
        };
        let result = read(context, project);
        pinned.verify_current(context).map_err(persistence)?;
        result
    })
}

fn with_scoped_root<T>(
    context: &Context,
    pinned: ParentDir<'_>,
    expected: &ProjectInstance,
    access: impl for<'op> FnOnce(&'op Context, ParentDir<'op>) -> Result<T>,
) -> Result<T> {
    let invalidated = AtomicBool::new(false);
    let pinned = pinned.observe_invalidation(&invalidated);
    let result = (|| {
        if pinned.identity() != expected.stat
            || pinned.stable_handle(context).map_err(persistence)? != expected.handle
        {
            return Err(Error::Stale);
        }
        access(context, pinned)
    })();
    if invalidated.load(Ordering::Relaxed) {
        Err(Error::Stale)
    } else {
        result
    }
}

fn read_inner<'op>(
    context: &'op Context,
    project: &ProjectSpec,
    pinned: Option<ParentDir<'op>>,
    path: &FilePath,
    max_bytes: usize,
) -> Result<ReadData> {
    if max_bytes > limits::TEXT_BYTES {
        return Err(Error::Limit);
    }
    let mut parts: Vec<_> = path.as_str().split('/').collect();
    let name = parts.pop().ok_or(Error::Invalid)?;
    let parents = if let Some(root) = pinned {
        let parents = child_directories(context, root, &parts, None)?;
        verify(context, &parents)?;
        parents
    } else {
        parents(context, project, &parts)?
    };
    let parent = parents.last().expect("root");
    let (metadata, bytes) = read_stable_at(context, parent, Path::new(name), max_bytes)?;
    let text = Text::parse(std::str::from_utf8(&bytes).map_err(|_| Error::Invalid)?)?;
    verify(context, &parents)?;
    if parent
        .entry_metadata(context, Path::new(name))
        .map_err(persistence)?
        != metadata
    {
        return Err(Error::Changed);
    }
    Ok(ReadData {
        ticket: ReadTicket {
            project: project.clone(),
            path: path.clone(),
            metadata,
            version: Version::of(&bytes),
            writable: writable(metadata)?,
        },
        text,
    })
}

fn read_stable_at(
    context: &Context,
    parent: &ParentDir<'_>,
    name: &Path,
    max_bytes: usize,
) -> Result<(Metadata, Vec<u8>)> {
    let opened = BoundedFile::open_at(
        context,
        parent,
        name,
        ReadPolicy {
            max_bytes,
            expected_uid: None,
            forbidden_mode: 0,
        },
    )
    .map_err(persistence)?;
    let metadata = opened.metadata();
    if metadata.links != 1 {
        return Err(Error::Unsupported);
    }
    let bytes = opened.read_stable(context).map_err(persistence)?;
    Ok((metadata, bytes))
}
/// A verified partial listing is explicit; hard deadline errors are not results.
pub fn list(
    context: &Context,
    project: &ProjectSpec,
    path: &RelativePath,
    cutoff: Instant,
) -> Result<ListReply> {
    list_with_clock(context, project, path, cutoff, Instant::now)
}
/// List from the same descriptor that was checked against a recorded project.
pub fn list_scoped(
    context: &Context,
    root: &Path,
    expected: &ProjectInstance,
    path: &RelativePath,
    cutoff: Instant,
) -> Result<ListReply> {
    let pinned = open_project(context, root).map_err(scoped_root_error)?;
    list_from_scoped_root(context, pinned, expected, path, cutoff, Instant::now)
}

fn list_from_scoped_root(
    context: &Context,
    pinned: ParentDir<'_>,
    expected: &ProjectInstance,
    path: &RelativePath,
    cutoff: Instant,
    now: impl FnMut() -> Instant,
) -> Result<ListReply> {
    with_scoped_root(context, pinned, expected, |context, pinned| {
        let parts: Vec<_> = path.components().collect();
        let invalidated = AtomicBool::new(false);
        let parents = child_directories(context, pinned, &parts, Some(&invalidated))?;
        verify(context, &parents)?;
        let outcome =
            list_open_directories(context, &parents, path, cutoff, now, Some(&invalidated));
        if invalidated.load(Ordering::Relaxed) {
            verify(context, &parents)?;
            return Err(Error::Changed);
        }
        outcome
    })
}

fn list_with_clock(
    context: &Context,
    project: &ProjectSpec,
    path: &RelativePath,
    cutoff: Instant,
    now: impl FnMut() -> Instant,
) -> Result<ListReply> {
    let parts: Vec<_> = path.components().collect();
    let parents = parents(context, project, &parts)?;
    list_open_directories(context, &parents, path, cutoff, now, None)
}

fn list_open_directories(
    context: &Context,
    parents: &[ParentDir<'_>],
    path: &RelativePath,
    cutoff: Instant,
    mut now: impl FnMut() -> Instant,
    observed_child: Option<&AtomicBool>,
) -> Result<ListReply> {
    let parent = parents.last().expect("root");
    let names = parent
        .names(
            context,
            limits::LIST_ENTRIES,
            limits::LIST_NAME_BYTES,
            cutoff,
        )
        .map_err(persistence)?;
    let mut limited = names.limited;
    let mut entries = Vec::new();
    let mut skipped = 0;
    for raw in names.names {
        context.ensure_live().map_err(persistence)?;
        if now() >= cutoff {
            limited = true;
            break;
        }
        let Some(name) = raw.to_str().and_then(|name| Name::parse(name).ok()) else {
            skipped += 1;
            continue;
        };
        let kind = match parent.entry_metadata(context, Path::new(name.as_str())) {
            Ok(m) if m.file_type == FileType::Directory => EntryKind::Directory,
            Ok(m) if m.file_type == FileType::Regular && m.links == 1 => EntryKind::File,
            Err(e)
                if matches!(
                    persistence(e),
                    Error::Cancelled | Error::TimedOut | Error::Internal
                ) =>
            {
                return Err(persistence(e));
            }
            _ => {
                if observed_child.is_some_and(|flag| flag.load(Ordering::Relaxed)) {
                    return Err(Error::Changed);
                }
                skipped += 1;
                continue;
            }
        };
        entries.push(Entry::new(name, kind)?);
    }
    entries.sort_by(|a, b| (a.kind(), a.name().as_str()).cmp(&(b.kind(), b.name().as_str())));
    // A directory can change while enumerated. Never publish duplicate entries.
    let old = entries.len();
    entries.dedup_by(|a, b| a.name() == b.name());
    skipped += (old - entries.len()) as u32;
    verify(context, parents)?;
    ListReply::new(path.clone(), entries, limited, skipped)
}
#[cfg(all(test, target_os = "linux"))]
mod tests;
