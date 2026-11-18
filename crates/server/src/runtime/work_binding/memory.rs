//! Notes within the current, verified target of a local work binding.
mod directory;

use super::{
    Error, Job, Result, storage,
    transaction::{Completion, Project},
};
use directory::{Area, validate_file};
use sodashitsu_persist::{
    self as persist, Kind, Stage,
    atomic::{CommitMode, PreparedWrite},
    file::{BoundedFile, Metadata, ParentDir, ReadPolicy},
    operation::Context,
};
use sodashitsu_protocol::work_memory::{
    Action, ContentVersion, FILE_COUNT, Name, Reply, TEXT_BYTES, Text,
};
use std::{io::ErrorKind, path::Path};
use uuid::Uuid;

pub(super) fn io_error(error: persist::Error) -> Error {
    match error.kind {
        Kind::TooLarge | Kind::Allocation | Kind::InvalidLimit => Error::ResourceLimit,
        Kind::Unsupported
        | Kind::WrongOwner
        | Kind::Permissions
        | Kind::NotRegular
        | Kind::NotDirectory
        | Kind::Symlink
        | Kind::Io(ErrorKind::PermissionDenied) => Error::Unsupported,
        Kind::IdentityChanged | Kind::ParentChanged | Kind::ConditionChanged => Error::Conflict,
        Kind::TimedOut | Kind::Cancelled => Error::Unavailable,
        _ => Error::Persistence,
    }
}

fn version(bytes: &[u8]) -> Result<ContentVersion> {
    let value = sodashitsu_workspace_files::Version::of(bytes);
    ContentVersion::new(value.as_str().to_owned()).map_err(|_| Error::Internal)
}

struct Memo {
    text: Text,
    metadata: Metadata,
    version: ContentVersion,
}

impl Memo {
    fn state(&self) -> (Metadata, &ContentVersion) {
        (self.metadata, &self.version)
    }
}

struct Access<'a, 'op> {
    context: &'op Context,
    job: &'a Job,
    state: &'a ParentDir<'op>,
    original: Option<&'a storage::Disk>,
    project: &'a Project,
    area: Area<'op>,
}

impl Access<'_, '_> {
    fn verify(&self) -> Result<()> {
        self.area.verify(self.context)?;
        if storage::read(self.context, self.state)
            .map_err(io_error)?
            .as_ref()
            != self.original
        {
            return Err(Error::Conflict);
        }
        self.job.check_project(self.context, Some(self.project))
    }

    fn read(&self, name: &Name) -> Result<Option<Memo>> {
        let Some(dir) = self.area.leaf() else {
            return Ok(None);
        };
        let path = Path::new(name.as_str());
        let file = match BoundedFile::open_at(
            self.context,
            dir,
            path,
            ReadPolicy {
                max_bytes: TEXT_BYTES,
                expected_uid: Some(self.area.uid()),
                forbidden_mode: 0o177,
            },
        ) {
            Ok(file) => file,
            Err(error) if error.kind == Kind::Io(ErrorKind::NotFound) => return Ok(None),
            Err(error) => return Err(io_error(error)),
        };
        let metadata = file.metadata();
        validate_file(metadata, self.area.uid())?;
        let bytes = file.read_stable(self.context).map_err(io_error)?;
        let current = dir.entry_metadata(self.context, path).map_err(|error| {
            if error.kind == Kind::Io(ErrorKind::NotFound) {
                Error::Conflict
            } else {
                io_error(error)
            }
        })?;
        if current != metadata {
            return Err(Error::Conflict);
        }
        let version = version(&bytes)?;
        let text = Text::new(String::from_utf8(bytes).map_err(|_| Error::Unsupported)?)
            .map_err(|_| Error::ResourceLimit)?;
        Ok(Some(Memo {
            text,
            metadata,
            version,
        }))
    }

    fn write(&self, name: &Name, expected: Option<&ContentVersion>, text: &Text) -> Result<Reply> {
        let previous = self.read(name)?;
        if previous.as_ref().map(|memo| &memo.version) != expected {
            return Err(Error::Conflict);
        }
        let dir = self.area.leaf().ok_or(Error::Conflict)?;
        let entries = self.area.list(self.context, self.job.deadline, None)?;
        if previous.is_none() && entries.len() == FILE_COUNT {
            return Err(Error::ResourceLimit);
        }
        let bytes = text.as_str().as_bytes();
        let version = version(bytes)?;
        let reply = || Reply::Written {
            name: name.clone(),
            content_version: version.clone(),
        };
        if previous
            .as_ref()
            .is_some_and(|memo| memo.version == version)
        {
            return Ok(reply());
        }
        let path = Path::new(name.as_str());
        let writer = PreparedWrite::prepare(self.context, dir, path, bytes).map_err(io_error)?;
        let preparation = writer.preparation_name().to_owned();
        let mode = if previous.is_none() {
            CommitMode::CreateOnly
        } else {
            CommitMode::Replace
        };
        let mut rejected = None;
        let applied = writer.commit_with_check(self.context, None, mode, || {
            #[cfg(test)]
            self.job.broker.pause(&self.job.broker.before_commit);
            let check = (|| {
                if self.read(name)?.as_ref().map(Memo::state) != previous.as_ref().map(Memo::state)
                {
                    return Err(Error::Conflict);
                }
                let entries =
                    self.area
                        .list(self.context, self.job.deadline, Some(&preparation))?;
                if previous.is_none() && entries.len() == FILE_COUNT {
                    return Err(Error::ResourceLimit);
                }
                self.verify()
            })();
            check.map_err(|error| {
                rejected = Some(error);
                persist::Error::new(Kind::ConditionChanged, Stage::Commit)
            })
        });
        if let Some(error) = rejected {
            return Err(error);
        }
        applied.map_err(io_error)?;
        #[cfg(test)]
        self.job.broker.pause(&self.job.broker.after_commit);
        if self.read(name)?.is_none_or(|memo| memo.version != version) {
            return Err(Error::Conflict);
        }
        Ok(reply())
    }
}

pub(super) fn perform(
    job: &Job,
    context: &Context,
    state: &ParentDir<'_>,
    original: Option<&storage::Disk>,
    revision: Uuid,
    action: &Action,
) -> Result<Completion> {
    let project = job.memory_project(context, original, revision)?;
    let root = project.pin(context)?;
    let create = matches!(
        action,
        Action::Write {
            expected_version: None,
            ..
        }
    );
    let area = Area::open(context, root, job.scope.pane_id, create)?;
    let access = Access {
        context,
        job,
        state,
        original,
        project: &project,
        area,
    };
    let reply = match action {
        Action::List => access
            .area
            .list(context, job.deadline, None)
            .map(Reply::Listed),
        Action::Read { name } => access.read(name).and_then(|memo| {
            let memo = memo.ok_or(Error::NotFound)?;
            Ok(Reply::Read {
                name: name.clone(),
                text: memo.text,
                content_version: memo.version,
            })
        }),
        Action::Write {
            name,
            expected_version,
            text,
        } => access.write(name, expected_version.as_ref(), text),
    };
    access.verify()?;
    Ok(Completion::memory(reply?, project))
}
