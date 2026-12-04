use super::document::{DISK_BYTES, Document};
use crate::runtime::storage::StateFiles;
use sodashitsu_persist::{
    self as persist, Kind, Stage,
    atomic::{CommitMode, PreparedWrite},
    file::{self, BoundedFile, Metadata, ParentDir, ReadPolicy},
    operation::Context,
};
use std::{io::ErrorKind, path::Path};

const FILENAME: &str = "work-bindings.json";

#[derive(PartialEq, Eq)]
pub(super) struct Disk {
    pub document: Document,
    metadata: Metadata,
}

fn failure(kind: Kind, stage: Stage) -> persist::Error {
    persist::Error::new(kind, stage)
}

pub(super) fn parent<'a>(
    files: &StateFiles,
    context: &'a Context,
) -> persist::Result<ParentDir<'a>> {
    files
        .checked_parent(context)
        .map_err(|_| failure(Kind::ParentChanged, Stage::Open))
}

pub(super) fn read(context: &Context, parent: &ParentDir<'_>) -> persist::Result<Option<Disk>> {
    let path = Path::new(FILENAME);
    parent.verify_current(context)?;
    let file = match BoundedFile::open_at(
        context,
        parent,
        path,
        ReadPolicy {
            max_bytes: DISK_BYTES,
            expected_uid: Some(file::current_uid()?),
            forbidden_mode: 0o077,
        },
    ) {
        Ok(file) => file,
        Err(error) if error.kind == Kind::Io(ErrorKind::NotFound) => {
            parent.verify_current(context)?;
            return Ok(None);
        }
        Err(error) => return Err(error),
    };
    let metadata = file.metadata();
    if metadata.links != 1 {
        return Err(failure(Kind::IdentityChanged, Stage::Stat));
    }
    let bytes = file.read_stable(context)?;
    let document =
        Document::parse(&bytes).ok_or_else(|| failure(Kind::ConditionChanged, Stage::Read))?;
    parent.verify_current(context)?;
    if file::metadata(context, &parent.path().join(path))? != metadata {
        return Err(failure(Kind::IdentityChanged, Stage::Read));
    }
    Ok(Some(Disk { document, metadata }))
}

pub(super) fn write(
    context: &Context,
    parent: &ParentDir<'_>,
    before: Option<&Disk>,
    after: &Document,
    check: impl FnOnce() -> persist::Result<()>,
    publish: impl FnOnce(Box<dyn FnOnce() -> persist::Result<()> + '_>) -> persist::Result<()>,
) -> persist::Result<()> {
    let bytes = after
        .encode()
        .ok_or_else(|| failure(Kind::InvalidLimit, Stage::Prepare))?;
    let write = PreparedWrite::prepare(context, parent, Path::new(FILENAME), bytes.as_bytes())?;
    let mode = if before.is_some() {
        CommitMode::Replace
    } else {
        CommitMode::CreateOnly
    };
    write.commit_with_publication(
        context,
        None,
        mode,
        || {
            if read(context, parent)?.as_ref() != before {
                return Err(failure(Kind::IdentityChanged, Stage::Commit));
            }
            check()
        },
        publish,
    )?;
    let saved =
        read(context, parent)?.ok_or_else(|| failure(Kind::IdentityChanged, Stage::Read))?;
    if saved.document != *after {
        return Err(failure(Kind::IdentityChanged, Stage::Read));
    }
    Ok(())
}
