//! Notes within the current, verified target of a local work binding.
mod directory;

use super::{Error, Job, Result, storage, transaction::Completion};
use directory::validate_file;
pub(in crate::runtime) use directory::{Area, AreaWitness};
use sodashitsu_persist::{
    self as persist, Kind, Stage,
    atomic::{CommitMode, PreparedWrite},
    file::{BoundedFile, Metadata, ParentDir, ReadPolicy},
    lock::{LockLease, LockOptions},
    operation::Context,
};
use sodashitsu_protocol::work_memory::{
    Action, ContentVersion, FILE_COUNT, Name, Reply, TEXT_BYTES, Text,
};
use std::{cell::Cell, io::ErrorKind, path::Path, time::Instant};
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
        Kind::IdentityChanged | Kind::ParentChanged | Kind::ConditionChanged | Kind::LockLost => {
            Error::Conflict
        }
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

#[cfg(test)]
#[derive(Clone, Copy, PartialEq, Eq)]
pub(in crate::runtime) enum WriteStage {
    BeforeCommitValidation,
    AuthorizedBeforePlacement,
    AfterReplacement,
}

struct Access<'a, 'op> {
    context: &'op Context,
    deadline: Instant,
    area: Area<'op>,
    authorize: &'a dyn Fn() -> Result<()>,
    publish:
        Option<&'a dyn Fn(Box<dyn FnOnce() -> persist::Result<()> + '_>) -> persist::Result<()>>,
    #[cfg(test)]
    pause: Option<&'a dyn Fn(WriteStage)>,
}

impl Access<'_, '_> {
    fn verify(&self) -> Result<()> {
        self.area.verify(self.context)?;
        (self.authorize)()
    }

    #[cfg(test)]
    fn pause(&self, stage: WriteStage) {
        if let Some(pause) = self.pause {
            pause(stage);
        }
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

    fn write_candidate(
        &self,
        name: &Name,
        expected: Option<&ContentVersion>,
    ) -> Result<Option<Memo>> {
        let previous = self.read(name)?;
        if previous.as_ref().map(|memo| &memo.version) != expected {
            return Err(Error::Conflict);
        }
        let entries = self.area.list(self.context, self.deadline)?;
        if previous.is_none() && entries.len() == FILE_COUNT {
            return Err(Error::ResourceLimit);
        }
        Ok(previous)
    }

    fn write(
        &self,
        pane: Uuid,
        name: &Name,
        expected: Option<&ContentVersion>,
        text: &Text,
    ) -> Result<Reply> {
        let previous = self.write_candidate(name, expected)?;
        let bytes = text.as_str().as_bytes();
        let version = version(bytes)?;
        let reply = || Reply::Written {
            name: name.clone(),
            content_version: version.clone(),
        };
        if previous.is_some_and(|memo| memo.version == version) {
            return Ok(reply());
        }
        let dir = self.area.leaf().ok_or(Error::Conflict)?;
        let staging = self.area.staging(self.context)?;
        let writer_name = pane.to_string();
        let writer_lease = LockLease::acquire(
            self.context,
            &staging,
            Path::new(&writer_name),
            LockOptions::default(),
        )
        .map_err(io_error)?;
        self.area.verify(self.context)?;
        let previous = self.write_candidate(name, expected)?;
        let path = Path::new(name.as_str());
        let writer = PreparedWrite::prepare_staged(self.context, dir, &staging, path, bytes)
            .map_err(io_error)?;
        let mode = if previous.is_none() {
            CommitMode::CreateOnly
        } else {
            CommitMode::Replace
        };
        let rejected = Cell::new(None);
        let remember = |check: Result<()>| {
            check.map_err(|error| {
                rejected.set(Some(error));
                persist::Error::new(Kind::ConditionChanged, Stage::Commit)
            })
        };
        let expected_version = expected;
        let expected_entry = previous.as_ref().map(Memo::state);
        let applied = writer.commit_with_publication(
            self.context,
            None,
            mode,
            || {
                #[cfg(test)]
                self.pause(WriteStage::BeforeCommitValidation);
                remember((|| {
                    if self
                        .write_candidate(name, expected_version)?
                        .as_ref()
                        .map(Memo::state)
                        != expected_entry
                    {
                        return Err(Error::Conflict);
                    }
                    self.area.verify_staging(self.context, &staging)?;
                    writer_lease.verify(self.context).map_err(io_error)?;
                    self.verify()?;
                    #[cfg(test)]
                    self.pause(WriteStage::AuthorizedBeforePlacement);
                    Ok(())
                })())
            },
            |rename| {
                remember((|| {
                    if self.read(name)?.as_ref().map(Memo::state) != expected_entry {
                        return Err(Error::Conflict);
                    }
                    Ok(())
                })())?;
                match self.publish {
                    Some(publish) => publish(rename),
                    None => rename(),
                }
            },
        );
        if let Some(error) = rejected.get() {
            return Err(error);
        }
        applied.map_err(io_error)?;
        #[cfg(test)]
        self.pause(WriteStage::AfterReplacement);
        if self.read(name)?.is_none_or(|memo| memo.version != version) {
            return Err(Error::Conflict);
        }
        Ok(reply())
    }
}

pub(in crate::runtime) struct Observation {
    pub reply: Reply,
    pub area: Option<AreaWitness>,
}

pub(in crate::runtime) enum Publication {
    Immediate,
    Deferred,
}

pub(in crate::runtime) fn operate<'op>(
    context: &'op Context,
    root: ParentDir<'op>,
    pane: Uuid,
    deadline: Instant,
    action: &Action,
    authorize: &dyn Fn() -> Result<()>,
    publication: Publication,
    #[cfg(test)] pause: Option<&dyn Fn(WriteStage)>,
) -> Result<Observation> {
    operate_with_publication(
        context,
        root,
        pane,
        deadline,
        action,
        authorize,
        publication,
        None,
        #[cfg(test)]
        pause,
    )
}

fn operate_with_publication<'op>(
    context: &'op Context,
    root: ParentDir<'op>,
    pane: Uuid,
    deadline: Instant,
    action: &Action,
    authorize: &dyn Fn() -> Result<()>,
    publication: Publication,
    publish: Option<&dyn Fn(Box<dyn FnOnce() -> persist::Result<()> + '_>) -> persist::Result<()>>,
    #[cfg(test)] pause: Option<&dyn Fn(WriteStage)>,
) -> Result<Observation> {
    let create = matches!(
        action,
        Action::Write {
            expected_version: None,
            ..
        }
    );
    if matches!(action, Action::Write { .. }) {
        authorize()?;
    }
    let area = Area::open(context, root, pane, create)?;
    let access = Access {
        context,
        deadline,
        area,
        authorize,
        publish,
        #[cfg(test)]
        pause,
    };
    let reply = match action {
        Action::List => access.area.list(context, deadline).map(Reply::Listed),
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
        } => access.write(pane, name, expected_version.as_ref(), text),
    };
    access.verify()?;
    Ok(Observation {
        reply: reply?,
        area: match publication {
            Publication::Immediate => None,
            Publication::Deferred => Some(access.area.witness()?),
        },
    })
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
    let authorize = || {
        if storage::read(context, state).map_err(io_error)?.as_ref() != original {
            return Err(Error::Conflict);
        }
        job.check_project(context, Some(&project))
    };
    #[cfg(test)]
    let pause = |stage| match stage {
        WriteStage::BeforeCommitValidation => job.broker.pause(&job.broker.before_commit),
        WriteStage::AuthorizedBeforePlacement => {}
        WriteStage::AfterReplacement => job.broker.pause(&job.broker.after_commit),
    };
    let publish = |rename: Box<dyn FnOnce() -> persist::Result<()> + '_>| {
        #[cfg(test)]
        job.broker.pause(&job.broker.before_publication);
        job.publish(Some(project.target()), rename)
            .map_err(|_| persist::Error::new(Kind::ConditionChanged, Stage::Commit))?
    };
    let reply = operate_with_publication(
        context,
        root,
        job.scope.pane_id,
        job.deadline,
        action,
        &authorize,
        Publication::Immediate,
        Some(&publish),
        #[cfg(test)]
        Some(&pause),
    )?;
    Ok(Completion::memory(reply.reply, project))
}
