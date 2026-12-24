//! Scoped, read-only Git history and commits.
mod broker;
#[cfg(target_os = "linux")]
mod checkout;
mod diff;
#[cfg(target_os = "linux")]
mod fork_preview;
#[cfg(target_os = "linux")]
pub(super) mod graph_identity;
mod process;
mod repository;
mod worktree;
#[cfg(target_os = "linux")]
mod worktree_management;

pub(super) use broker::{Broker, Owner, deadline};
#[cfg(target_os = "linux")]
pub(super) use checkout::{
    CheckoutRejection as CheckoutReason, Effect as CheckoutEffect, Location as CheckoutLocation,
    Rejection as CheckoutRejection,
};
#[cfg(target_os = "linux")]
pub(super) use fork_preview::{Details as ForkDetails, Unavailable as ForkUnavailable};
#[cfg(target_os = "linux")]
pub(super) use worktree_management::{
    Inventory as WorktreeInventory, RemoveEffect as WorktreeRemoveEffect,
};

use sodashitsu_persist::{Kind, file::ParentDir, operation::Context};
use sodashitsu_protocol::git_history::History;
use std::{io::ErrorKind, path::Path};

pub(super) fn git_path_bytes(path: &Path) -> Vec<u8> {
    #[cfg(unix)]
    {
        use std::os::unix::ffi::OsStrExt;
        path.as_os_str().as_bytes().to_vec()
    }
    #[cfg(not(unix))]
    {
        path.to_string_lossy().replace('\\', "/").into_bytes()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Failure {
    Unsupported,
    Changed,
    Limit,
    Cancelled,
    Failed,
    MissingGit,
    NotFile,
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
    with_repository(context, project, |repository| {
        prepare(history_in_repository(context, repository, git)?)
    })
}

fn history_in_repository(
    context: &Context,
    repository: &repository::Repository<'_>,
    git: Option<&process::Tool>,
) -> Result<History> {
    let Some((metadata, relative_path)) = repository.target() else {
        return Ok(History::NotRepository);
    };
    let bytes = process::log(
        context,
        metadata,
        relative_path,
        git.ok_or(Failure::MissingGit)?,
    )?;
    History::parse(&bytes).map_err(protocol_failure)
}

fn with_repository<T>(
    context: &Context,
    project: &Path,
    work: impl FnOnce(&repository::Repository<'_>) -> Result<T>,
) -> Result<T> {
    let repository = repository::Repository::find(context, project)?;
    let output = work(&repository)?;
    repository.recheck(context)?;
    Ok(output)
}

fn with_pinned_repository<'op, T>(
    context: &'op Context,
    project: ParentDir<'op>,
    work: impl FnOnce(&repository::Repository<'op>) -> Result<T>,
) -> Result<(T, repository::RepositoryBinding)> {
    let repository = repository::Repository::find_pinned(context, project)?;
    let result = work(&repository).and_then(|value| {
        repository::RepositoryBinding::observe(context, &repository).map(|binding| (value, binding))
    });
    // Even a failed query can reveal that its fixed project has been replaced.
    // Keep a physical Git child cleanup failure for the lifecycle broker.
    if matches!(result, Err(Failure::Cleanup)) {
        return result;
    }
    repository.recheck(context)?;
    result
}

#[cfg(test)]
pub(in crate::runtime) mod tests;
