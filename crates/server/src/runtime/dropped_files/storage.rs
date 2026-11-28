use crate::runtime::storage::StateFiles;
use axum::body::Bytes;
use sodashitsu_persist::{
    Error, Kind, Result, Stage,
    atomic::{PreparedDirectory, is_staging_directory, remove_empty_private_directory},
    file::{BoundedFile, Metadata, ParentDir, ReadPolicy, current_uid},
    operation::Context,
};
use sodashitsu_protocol::dropped_file::{
    DIRECTORY, DropDirectory, FileName, MAX_BYTES, MAX_NAME_BYTES, RECORD,
};
use std::{
    fs::File,
    io::Write,
    path::{Path, PathBuf},
    time::{Duration, SystemTime, UNIX_EPOCH},
};
use tokio::sync::mpsc::{Receiver, error::TryRecvError};

#[cfg(test)]
mod tests;

pub(super) const CHUNK_BYTES: usize = 64 * 1024;
const MAX_ENTRIES: usize = 200;
const MAX_RETAINED_BYTES: u64 = 2 * 1024 * 1024 * 1024;
const MAX_SCAN: usize = 512;
const RETENTION_SECONDS: i64 = 24 * 60 * 60;

pub(super) enum Part {
    Bytes(Bytes),
    Complete,
}

fn error(kind: Kind, stage: Stage) -> Error {
    Error::new(kind, stage)
}

fn clock() -> Result<i64> {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .ok()
        .and_then(|duration| i64::try_from(duration.as_secs()).ok())
        .ok_or_else(|| error(Kind::InvalidLimit, Stage::Operation))
}

fn root<'a>(context: &'a Context, files: &StateFiles) -> Result<ParentDir<'a>> {
    files
        .checked_parent(context)
        .map_err(|_| error(Kind::ParentChanged, Stage::Open))
}

fn check_parent(context: &Context, files: &StateFiles, parent: &ParentDir<'_>) -> Result<()> {
    root(context, files)?.verify_current(context)?;
    parent.verify_current(context)?;
    private_directory(context, parent)
}

fn private_directory(context: &Context, directory: &ParentDir<'_>) -> Result<()> {
    let info = directory.metadata(context)?;
    if info.uid != current_uid()? || info.mode & 0o7777 != 0o700 {
        return Err(error(Kind::Permissions, Stage::Open));
    }
    Ok(())
}

pub(super) fn save(
    context: &Context,
    files: &StateFiles,
    name: FileName,
    declared: u64,
    input: Receiver<Part>,
    authorize_claim: impl Fn(&mut dyn FnMut() -> Result<()>) -> Result<()>,
    authorize_rename: impl Fn(&mut dyn FnMut() -> Result<()>) -> Result<()>,
) -> Result<String> {
    let root = root(context, files)?;
    let (parent, _) = ParentDir::create_child_private(context, &root, Path::new(DIRECTORY))?;
    check_parent(context, files, &parent)?;
    let id = sodashitsu_domain::new_id().map_err(|_| error(Kind::Entropy, Stage::Prepare))?;
    let directory = DropDirectory::new(id).map_err(|_| error(Kind::InvalidPath, Stage::Prepare))?;
    let logical = directory
        .file_path(parent.path(), &name)
        .map_err(|_| error(Kind::InvalidPath, Stage::Prepare))?;
    let destination = directory.name();
    let destination = Path::new(&destination);
    let mut staged = PreparedDirectory::prepare(context, &parent)?;
    staged.write(Path::new(RECORD), |file| {
        file.write_all(name.as_str().as_bytes())
            .map_err(|error| Error::from_io(error, Stage::Prepare))
    })?;
    staged.write(Path::new(name.as_str()), |file| {
        stream(context, file, input, declared)
    })?;
    // Before deciding to publish, prove the bounded retention namespace can
    // be inspected. A rejected upload must not evict any complete file.
    let _ = inventory(context, &parent)?;
    staged.publish_guarded(
        destination,
        |claim| authorize_claim(claim),
        || check_parent(context, files, &parent),
        |rename| authorize_rename(rename),
    )?;
    parent.sync_entries(context)?;
    let entries = inventory(context, &parent)?;
    if entries
        .iter()
        .find(|entry| entry.directory == destination)
        .is_none_or(|entry| entry.data.len != declared)
    {
        return Err(error(Kind::IdentityChanged, Stage::Commit));
    }
    retain(
        context,
        files,
        &parent,
        entries,
        Some(destination),
        clock()?,
    )?;
    check_parent(context, files, &parent)?;
    Ok(logical)
}

fn stream(
    context: &Context,
    file: &mut File,
    mut input: Receiver<Part>,
    declared: u64,
) -> Result<()> {
    let mut received = 0;
    loop {
        context.ensure_live()?;
        match input.try_recv() {
            Ok(Part::Bytes(bytes)) if !bytes.is_empty() && bytes.len() <= CHUNK_BYTES => {
                received += bytes.len() as u64;
                if received > declared || received > MAX_BYTES {
                    return Err(error(Kind::InvalidLimit, Stage::Prepare));
                }
                context.ensure_live()?;
                file.write_all(&bytes)
                    .map_err(|error| Error::from_io(error, Stage::Prepare))?;
            }
            Ok(Part::Complete) if received == declared => return context.ensure_live(),
            Err(TryRecvError::Disconnected) => return Err(error(Kind::Cancelled, Stage::Prepare)),
            Err(TryRecvError::Empty) => context.wait(Duration::from_millis(4))?,
            _ => return Err(error(Kind::InvalidLimit, Stage::Prepare)),
        }
    }
}

#[derive(Debug)]
struct Stored {
    directory: PathBuf,
    marker: Metadata,
    basename: FileName,
    data: Metadata,
}

fn file_policy(max_bytes: usize, uid: u32) -> ReadPolicy {
    ReadPolicy {
        max_bytes,
        expected_uid: Some(uid),
        forbidden_mode: 0o077,
    }
}

fn private_file<'a>(
    context: &'a Context,
    directory: &ParentDir<'a>,
    name: &Path,
    policy: ReadPolicy,
) -> Option<BoundedFile<'a>> {
    let file = BoundedFile::open_at(context, directory, name, policy).ok()?;
    let info = file.metadata();
    (info.links == 1 && info.mode & 0o7777 == 0o600).then_some(file)
}

fn marker_file(file: BoundedFile<'_>, context: &Context) -> Option<(Metadata, FileName)> {
    let metadata = file.metadata();
    let contents = file.read_stable(context).ok()?;
    let name = FileName::from_record(std::str::from_utf8(&contents).ok()?).ok()?;
    Some((metadata, name))
}

fn contents(
    context: &Context,
    child: &ParentDir<'_>,
    directory: &Path,
    names: &[std::ffi::OsString],
    uid: u32,
) -> Option<Stored> {
    if names.len() != 2 || !names.iter().any(|name| name == RECORD) {
        return None;
    }
    let marker = private_file(
        context,
        child,
        Path::new(RECORD),
        file_policy(MAX_NAME_BYTES, uid),
    )?;
    let (marker, basename) = marker_file(marker, context)?;
    if !names.iter().any(|entry| entry == basename.as_str()) {
        return None;
    }
    let file = private_file(
        context,
        child,
        Path::new(basename.as_str()),
        file_policy(MAX_BYTES as usize, uid),
    )?;
    Some(Stored {
        directory: directory.to_owned(),
        marker,
        basename,
        data: file.metadata(),
    })
}

fn inventory(context: &Context, parent: &ParentDir<'_>) -> Result<Vec<Stored>> {
    let uid = current_uid()?;
    let outer = parent.metadata(context)?;
    let mut complete = Vec::new();
    for entry in parent.entry_names(context, MAX_SCAN)? {
        if entry
            .to_str()
            .is_none_or(|name| DropDirectory::parse(name).is_err())
        {
            continue;
        }
        let name = Path::new(&entry);
        let Ok(child) = ParentDir::open_child(context, parent, name) else {
            context.ensure_live()?;
            continue;
        };
        if private_directory(context, &child).is_err()
            || child.identity().device != outer.identity.device
        {
            context.ensure_live()?;
            continue;
        }
        let Ok(names) = child.entry_names(context, 2) else {
            context.ensure_live()?;
            continue;
        };
        if let Some(stored) = contents(context, &child, name, &names, uid) {
            complete.push(stored);
        }
        context.ensure_live()?;
    }
    Ok(complete)
}

fn retain(
    context: &Context,
    files: &StateFiles,
    parent: &ParentDir<'_>,
    mut entries: Vec<Stored>,
    keep: Option<&Path>,
    now: i64,
) -> Result<()> {
    entries.sort_by(|a, b| {
        a.data
            .mtime
            .cmp(&b.data.mtime)
            .then(a.directory.cmp(&b.directory))
    });
    let mut count = entries.len();
    let mut bytes = entries.iter().map(|entry| entry.data.len).sum::<u64>();
    let cutoff = now.saturating_sub(RETENTION_SECONDS);
    for entry in entries {
        if Some(entry.directory.as_path()) == keep {
            continue;
        }
        if entry.data.mtime.0 > cutoff && count <= MAX_ENTRIES && bytes <= MAX_RETAINED_BYTES {
            continue;
        }
        check_parent(context, files, parent)?;
        let child = ParentDir::open_child(context, parent, &entry.directory)?;
        private_directory(context, &child)?;
        remove_pair(context, parent, &child, &entry)?;
        count -= 1;
        bytes -= entry.data.len;
    }
    parent.sync_entries(context)
}

fn remove_pair(
    context: &Context,
    parent: &ParentDir<'_>,
    child: &ParentDir<'_>,
    entry: &Stored,
) -> Result<()> {
    let names = child.entry_names(context, 2)?;
    let current = contents(context, child, &entry.directory, &names, current_uid()?)
        .ok_or_else(|| error(Kind::IdentityChanged, Stage::Cleanup))?;
    if (current.marker, &current.basename, current.data)
        != (entry.marker, &entry.basename, entry.data)
    {
        return Err(error(Kind::IdentityChanged, Stage::Cleanup));
    }
    child.remove_private_file(context, Path::new(entry.basename.as_str()), entry.data)?;
    child.remove_private_file(context, Path::new(RECORD), entry.marker)?;
    remove_empty_private_directory(context, parent, &entry.directory, child)
}

fn reclaim(context: &Context, parent: &ParentDir<'_>, uid: u32, name: &Path) -> Result<()> {
    let Ok(child) = ParentDir::open_child(context, parent, name) else {
        return context.ensure_live();
    };
    if private_directory(context, &child).is_err()
        || child.identity().device != parent.identity().device
    {
        return context.ensure_live();
    }
    let Ok(names) = child.entry_names(context, 2) else {
        return context.ensure_live();
    };
    match names.as_slice() {
        [] => remove_empty_private_directory(context, parent, name, &child),
        [only] if only == RECORD => {
            let Some(record) = private_file(
                context,
                &child,
                Path::new(RECORD),
                file_policy(MAX_NAME_BYTES, uid),
            ) else {
                return context.ensure_live();
            };
            child.remove_private_file(context, Path::new(RECORD), record.metadata())?;
            remove_empty_private_directory(context, parent, name, &child)
        }
        _ => {
            if let Some(entry) = contents(context, &child, name, &names, uid) {
                remove_pair(context, parent, &child, &entry)?;
            }
            context.ensure_live()
        }
    }
}

pub(super) fn startup(context: &Context, files: &StateFiles) -> Result<()> {
    let root = root(context, files)?;
    let parent = match ParentDir::open_child(context, &root, Path::new(DIRECTORY)) {
        Ok(parent) => parent,
        Err(error) if error.kind == Kind::Io(std::io::ErrorKind::NotFound) => return Ok(()),
        Err(error) => return Err(error),
    };
    check_parent(context, files, &parent)?;
    let uid = current_uid()?;
    for entry in parent.entry_names(context, MAX_SCAN)? {
        let name = Path::new(&entry);
        if is_staging_directory(name) {
            check_parent(context, files, &parent)?;
            reclaim(context, &parent, uid, name)?;
        }
    }
    retain(
        context,
        files,
        &parent,
        inventory(context, &parent)?,
        None,
        clock()?,
    )
}
