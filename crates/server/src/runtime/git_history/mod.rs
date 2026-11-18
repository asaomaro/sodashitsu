//! One scoped, read-only Git history query.
mod process;
mod repository;

use sodashitsu_persist::{Kind, operation::Context};
use sodashitsu_protocol::git_history::History;
use std::{io::ErrorKind, path::Path};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Failure {
    Unsupported,
    Changed,
    Limit,
    Cancelled,
    Failed,
    MissingGit,
    Cleanup,
}

type Result<T> = std::result::Result<T, Failure>;

fn io_failure(error: sodashitsu_persist::Error) -> Failure {
    match error.kind {
        Kind::Cancelled | Kind::TimedOut => Failure::Cancelled,
        Kind::ConditionChanged
        | Kind::ParentChanged
        | Kind::IdentityChanged
        | Kind::Io(ErrorKind::NotFound) => Failure::Changed,
        Kind::Unsupported | Kind::Symlink | Kind::NotDirectory => Failure::Unsupported,
        Kind::TooLarge | Kind::InvalidLimit | Kind::Allocation => Failure::Limit,
        _ => Failure::Failed,
    }
}

pub(super) fn read(context: &Context, project: &Path, git: Option<&Path>) -> Result<History> {
    let repository = repository::Repository::find(context, project)?;
    let Some((metadata, relative_path)) = repository.target() else {
        repository.recheck(context)?;
        return Ok(History::NotRepository);
    };
    let bytes = process::log(
        context,
        metadata,
        relative_path,
        git.ok_or(Failure::MissingGit)?,
    )?;
    let history = History::parse(&bytes).map_err(|error| match error {
        sodashitsu_protocol::git_history::Error::Invalid => Failure::Failed,
        sodashitsu_protocol::git_history::Error::Limit => Failure::Limit,
    })?;
    repository.recheck(context)?;
    Ok(history)
}

#[cfg(test)]
mod tests;
