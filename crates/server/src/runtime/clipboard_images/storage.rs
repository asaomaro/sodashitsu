use super::{Failure, Target};
use crate::runtime::storage::StateFiles;
use sodashitsu_persist::{
    Error, Kind, Result, Stage,
    atomic::{CommitMode, PreparedWrite, reclaim_staging},
    file::{BoundedFile, Metadata, ParentDir, ReadPolicy, current_uid},
    operation::Context,
};
use sodashitsu_protocol::clipboard_image::{DIRECTORY, Format, ImageName, MAX_IMAGE_BYTES};
use std::{
    path::{Path, PathBuf},
    time::{Duration, SystemTime, UNIX_EPOCH},
};

const RETENTION: Duration = Duration::from_secs(24 * 60 * 60);
const MAX_STORED: usize = 100;
const MAX_STORED_BYTES: u64 = 256 * 1024 * 1024;
const DIRECTORY_ENTRIES: usize = 512;

pub(super) fn write(
    context: &Context,
    files: &StateFiles,
    target: &Target,
    format: Format,
    bytes: &[u8],
    #[cfg(test)] gate: Option<super::CommitGate>,
) -> Result<String> {
    target.check().map_err(target_error)?;
    let root = files
        .checked_parent(context)
        .map_err(|_| error(Kind::ParentChanged, Stage::Prepare))?;
    let (parent, _) = ParentDir::create_child_private(context, &root, Path::new(DIRECTORY))?;
    let name = ImageName::new(
        sodashitsu_domain::new_id().map_err(|_| error(Kind::Entropy, Stage::Prepare))?,
        format,
    )
    .map_err(|_| error(Kind::InvalidPath, Stage::Prepare))?;
    let path = name
        .in_directory(parent.path())
        .map_err(|_| error(Kind::InvalidPath, Stage::Prepare))?;
    prune(context, files, &parent, Some(bytes.len() as u64), now()?)?;
    let basename = name.to_string();
    let prepared = PreparedWrite::prepare(context, &parent, Path::new(&basename), bytes)?;
    #[cfg(test)]
    let (early_gate, final_gate) = match target {
        Target::Local { .. } => (gate, None),
        Target::Remote(_) => (None, gate),
    };
    let check = || {
        #[cfg(test)]
        if let Some(gate) = early_gate {
            let _ = gate.entered.send(());
            let _ = gate.release.recv();
        }
        target.check().map_err(target_error)?;
        check_lease(context, files)
    };
    match target {
        Target::Local { .. } => {
            prepared.commit_with_check(context, None, CommitMode::CreateOnly, check)?;
        }
        Target::Remote(remote) => {
            prepared.commit_with_publication(
                context,
                None,
                CommitMode::CreateOnly,
                check,
                |rename| {
                    #[cfg(test)]
                    if let Some(gate) = final_gate {
                        let _ = gate.entered.send(());
                        let _ = gate.release.recv();
                    }
                    remote.publish_file(rename)
                },
            )?;
        }
    }
    Ok(path)
}

pub(super) fn startup(context: &Context, files: &StateFiles) -> Result<()> {
    let root = files
        .checked_parent(context)
        .map_err(|_| error(Kind::ParentChanged, Stage::Open))?;
    match ParentDir::open_child(context, &root, Path::new(DIRECTORY)) {
        Ok(parent) => prune(context, files, &parent, None, now()?),
        Err(error) if error.kind == Kind::Io(std::io::ErrorKind::NotFound) => Ok(()),
        Err(error) => Err(error),
    }
}

fn check_lease(context: &Context, files: &StateFiles) -> Result<()> {
    files
        .checked_parent(context)
        .map_err(|_| error(Kind::ParentChanged, Stage::Commit))?
        .verify_current(context)
}

fn error(kind: Kind, stage: Stage) -> Error {
    Error::new(kind, stage)
}

pub(super) fn target_error(failure: Failure) -> Error {
    match failure {
        Failure::Changed | Failure::Unauthorized => error(Kind::ConditionChanged, Stage::Commit),
        _ => error(Kind::WorkerLost, Stage::Operation),
    }
}

fn now() -> Result<i64> {
    let elapsed = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|_| error(Kind::InvalidLimit, Stage::Prepare))?;
    i64::try_from(elapsed.as_secs()).map_err(|_| error(Kind::InvalidLimit, Stage::Prepare))
}

fn prune(
    context: &Context,
    files: &StateFiles,
    parent: &ParentDir<'_>,
    incoming: Option<u64>,
    timestamp: i64,
) -> Result<()> {
    if parent.metadata(context)?.mode & 0o077 != 0 {
        return Err(error(Kind::Permissions, Stage::Open));
    }
    let policy = ReadPolicy {
        max_bytes: MAX_IMAGE_BYTES,
        expected_uid: Some(current_uid()?),
        forbidden_mode: 0o077,
    };
    let mut entries = Vec::new();
    for basename in parent.entry_names(context, DIRECTORY_ENTRIES)? {
        let name = PathBuf::from(&basename);
        if !basename
            .to_str()
            .is_some_and(|name| ImageName::parse(name).is_some())
        {
            if basename
                .to_str()
                .is_some_and(|name| name.starts_with(".soda-tmp-"))
            {
                check_lease(context, files)?;
                reclaim_staging(context, parent, &name, MAX_IMAGE_BYTES)?;
            }
            continue;
        }
        // A same-UID entry outside the type and ownership we write belongs to
        // its creator. Only our private, regular files enter retention.
        if let Ok(file) = BoundedFile::open_at(context, parent, &name, policy) {
            let metadata = file.metadata();
            if metadata.links == 1 && metadata.len != 0 {
                entries.push((name, metadata));
            }
        }
    }
    for (name, metadata) in removals(&mut entries, incoming, timestamp) {
        check_lease(context, files)?;
        parent.remove_private_file(context, name, *metadata)?;
    }
    Ok(())
}

fn removals(
    entries: &mut [(PathBuf, Metadata)],
    incoming: Option<u64>,
    timestamp: i64,
) -> &[(PathBuf, Metadata)] {
    entries.sort_by(|(a, left), (b, right)| left.mtime.cmp(&right.mtime).then_with(|| a.cmp(b)));
    let expired_before = timestamp.saturating_sub(RETENTION.as_secs() as i64);
    let mut bytes =
        incoming.unwrap_or_default() + entries.iter().map(|(_, info)| info.len).sum::<u64>();
    let mut count = entries.len() + usize::from(incoming.is_some());
    let mut remove = 0;
    for (_, info) in entries.iter() {
        if info.mtime.0 > expired_before && bytes <= MAX_STORED_BYTES && count <= MAX_STORED {
            break;
        }
        remove += 1;
        bytes -= info.len;
        count -= 1;
    }
    &entries[..remove]
}

#[cfg(test)]
mod tests {
    use super::*;
    use sodashitsu_persist::file::{FileType, Identity};
    fn stored(id: usize, size: u64) -> (PathBuf, Metadata) {
        (
            PathBuf::from(id.to_string()),
            Metadata {
                identity: Identity {
                    device: 1,
                    inode: id as u64,
                },
                file_type: FileType::Regular,
                uid: 1,
                mode: 0o600,
                len: size,
                links: 1,
                mtime: (id as i64, 0),
                ctime: (id as i64, 0),
            },
        )
    }
    #[test]
    fn clipboard_image_retention_reserves_room_for_one_more_file_and_its_bytes() {
        let mut count = (0..MAX_STORED)
            .rev()
            .map(|index| stored(index, 1))
            .collect::<Vec<_>>();
        let first = removals(&mut count, Some(1), 100);
        assert_eq!(first.len(), 1);
        assert_eq!(first[0].0, Path::new("0"));
        let file_bytes = MAX_IMAGE_BYTES as u64;
        let capacity = (MAX_STORED_BYTES / file_bytes) as usize;
        let mut bytes = (0..capacity)
            .rev()
            .map(|index| stored(index, file_bytes))
            .collect::<Vec<_>>();
        let first = removals(&mut bytes, Some(1), 100);
        assert_eq!(first.len(), 1);
        assert_eq!(first[0].0, Path::new("0"));
    }
}
