//! One scoped, read-only Git history query.
mod broker;
mod process;
mod repository;

pub(super) use broker::{Broker, deadline};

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
    Scope(super::files::Failure),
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

fn protocol_failure(error: sodashitsu_protocol::git_history::Error) -> Failure {
    match error {
        sodashitsu_protocol::git_history::Error::Invalid => Failure::Failed,
        sodashitsu_protocol::git_history::Error::Limit => Failure::Limit,
    }
}

fn query<T>(
    context: &Context,
    project: &Path,
    git: Option<&process::Tool>,
    prepare: impl FnOnce(History) -> Result<T>,
) -> Result<T> {
    let repository = repository::Repository::find(context, project)?;
    let history = if let Some((metadata, relative_path)) = repository.target() {
        let bytes = process::log(
            context,
            metadata,
            relative_path,
            git.ok_or(Failure::MissingGit)?,
        )?;
        History::parse(&bytes).map_err(protocol_failure)?
    } else {
        History::NotRepository
    };
    let output = prepare(history)?;
    repository.recheck(context)?;
    Ok(output)
}

#[cfg(test)]
pub(in crate::runtime) mod tests;
