//! Read the configured project's index and working tree without changing either.
use super::{
    Failure, Result, io_failure,
    process::{self, Tool},
    protocol_failure,
    repository::{Repository, Worktree},
    with_repository,
};
use crate::runtime::files;
use sodashitsu_persist::{file::ParentDir, operation::Context};
use sodashitsu_protocol::git_diff::Patch;
use sodashitsu_workspace_files::{
    self as core, FilePath, GitDiffMode, GitWorktreeDiffRequest, ProjectInstance,
    git_worktree::{Changes, WorktreeDiff, single_file_patch},
};
use std::{
    ffi::OsString,
    os::unix::ffi::OsStrExt,
    path::{Path, PathBuf},
};

pub(super) fn git_result(error: core::Error) -> Failure {
    match error {
        core::Error::Limit => Failure::Limit,
        _ => Failure::Failed,
    }
}

pub(super) fn status<T>(
    context: &Context,
    project: &Path,
    git: Option<&Tool>,
    prepare: impl FnOnce(Changes) -> Result<T>,
) -> Result<T> {
    with_repository(context, project, |repository| {
        prepare(status_in_repository(context, repository, git)?)
    })
}

pub(super) fn status_pinned<'op>(
    context: &'op Context,
    project: ParentDir<'op>,
    git: Option<&Tool>,
) -> Result<(Changes, StatusBinding)> {
    let repository = Repository::find_pinned(context, project)?;
    let result = status_in_repository(context, &repository, git).and_then(|changes| {
        StatusBinding::observe(context, &repository).map(|binding| (changes, binding))
    });
    // If metadata disappeared with the project, verify the pinned project name
    // to report its invalidation even when Git or the metadata lookup failed.
    if matches!(result, Err(Failure::Cleanup)) {
        return result;
    }
    repository.recheck(context)?;
    result
}

#[derive(PartialEq, Eq)]
pub(in crate::runtime) struct StatusBinding(Option<(ProjectInstance, Option<PathBuf>)>);

impl StatusBinding {
    fn observe(context: &Context, repository: &Repository<'_>) -> Result<Self> {
        let Some((metadata, relative)) = repository.target() else {
            return Ok(Self(None));
        };
        let instance = ProjectInstance {
            stat: metadata.identity(),
            handle: metadata.stable_handle(context).map_err(io_failure)?,
        };
        Ok(Self(Some((instance, relative.map(Path::to_owned)))))
    }

    pub(in crate::runtime) fn verify<'op>(
        &self,
        context: &'op Context,
        project: &ParentDir<'op>,
    ) -> crate::runtime::Result<()> {
        use crate::runtime::Error;

        let compare = || {
            let duplicate = project.duplicate(context).map_err(io_failure)?;
            let repository = Repository::find_pinned(context, duplicate)?;
            let actual = Self::observe(context, &repository)?;
            repository.recheck(context)?;
            if actual != *self {
                return Err(Failure::Changed);
            }
            Ok(())
        };
        compare().map_err(|error| match error {
            Failure::Changed | Failure::Unsupported => Error::Conflict,
            _ => Error::Unavailable,
        })
    }
}

fn status_in_repository(
    context: &Context,
    repository: &Repository<'_>,
    git: Option<&Tool>,
) -> Result<Changes> {
    let Some(tree) = repository.worktree() else {
        return Ok(Changes::NotRepository);
    };
    let git = git.ok_or(Failure::MissingGit)?;
    let bytes = process::worktree(context, &tree, git, |command| {
        command
            .args([
                "status",
                "--porcelain=v1",
                "-z",
                "--untracked-files=all",
                "--no-renames",
                "--ignore-submodules=dirty",
                "--",
            ])
            .arg(tree.prefix.unwrap_or_else(|| Path::new(".")));
    })?;
    let prefix = tree.prefix.map(|path| path.as_os_str().as_bytes());
    Changes::parse(&bytes, prefix).map_err(git_result)
}

fn git_path(prefix: Option<&Path>, path: Option<&FilePath>) -> PathBuf {
    let prefix = prefix.unwrap_or_else(|| Path::new(""));
    if let Some(path) = path {
        prefix.join(path.as_str())
    } else if prefix.as_os_str().is_empty() {
        PathBuf::from(".")
    } else {
        prefix.to_owned()
    }
}

fn changes(
    context: &Context,
    tree: &Worktree<'_, '_>,
    git: &Tool,
    mode: GitDiffMode,
    file: Option<&FilePath>,
    pathspec: &Path,
) -> Result<Vec<u8>> {
    process::worktree(context, tree, git, |command| {
        command.args([
            "-c",
            "core.quotePath=true",
            "-c",
            "diff.noprefix=false",
            "-c",
            "diff.mnemonicPrefix=false",
            "diff",
            "--no-ext-diff",
            "--no-textconv",
            "--no-color",
            "--no-renames",
            "--ignore-submodules=dirty",
            "--submodule=short",
            "--src-prefix=a/",
            "--dst-prefix=b/",
            "--unified=3",
            "--patch",
        ]);
        if mode == GitDiffMode::Staged {
            command.arg("--cached");
        } else {
            // A combined merge patch cannot be emitted with Git's NUL raw
            // path records. Compare an unmerged working file to index stage 2.
            command.arg("--ours");
        }
        if file.is_some() {
            command.args(["--raw", "-z"]);
        }
        if let Some(prefix) = tree.prefix {
            let mut relative = OsString::from("--relative=");
            relative.push(prefix.as_os_str());
            relative.push("/");
            command.arg(relative);
        } else {
            command.arg("--no-relative");
        }
        command.arg("--").arg(pathspec);
    })
}

fn untracked(
    context: &Context,
    repository: &Repository<'_>,
    tree: &Worktree<'_, '_>,
    git: &Tool,
    file: &FilePath,
    pathspec: &Path,
) -> Result<Option<Patch>> {
    repository.recheck(context)?;
    let bytes = process::worktree(context, tree, git, |command| {
        command
            .args([
                "ls-files",
                "--others",
                "--exclude-standard",
                "--full-name",
                "-z",
                "--",
            ])
            .arg(pathspec);
    })?;
    if bytes.is_empty() {
        return Ok(None);
    }
    let name = bytes.strip_suffix(b"\0").ok_or(Failure::Failed)?;
    if name != pathspec.as_os_str().as_bytes() {
        return Err(Failure::NotFile);
    }
    repository.recheck(context)?;
    let project = core::project(context, tree.project.path()).map_err(file_failure)?;
    if project.identity() != tree.project.identity() {
        return Err(Failure::Changed);
    }
    let data = core::read_bounded(context, &project, file, core::limits::TEXT_BYTES)
        .map_err(file_failure)?;
    Ok(Some(
        Patch::parse(data.text.as_str().as_bytes()).map_err(protocol_failure)?,
    ))
}

fn file_failure(error: core::Error) -> Failure {
    match error {
        core::Error::Limit => Failure::Limit,
        error => Failure::Scope(files::core_error(error)),
    }
}

pub(super) fn diff<T>(
    context: &Context,
    project: &Path,
    git: Option<&Tool>,
    request: &GitWorktreeDiffRequest,
    prepare: impl FnOnce(WorktreeDiff) -> Result<T>,
) -> Result<T> {
    with_repository(context, project, |repository| {
        let Some(tree) = repository.worktree() else {
            return prepare(WorktreeDiff::NotRepository);
        };
        let git = git.ok_or(Failure::MissingGit)?;
        let mode = *request.mode();
        let file = request.path().as_ref();
        let pathspec = git_path(tree.prefix, file);
        let bytes = changes(context, &tree, git, mode, file, &pathspec)?;
        let patch = if let Some(file) = file {
            single_file_patch(&bytes, file)
                .map_err(git_result)?
                .ok_or(Failure::NotFile)?
        } else {
            &bytes
        };
        if let Some(file) = file
            && patch.is_empty()
            && mode == GitDiffMode::Unstaged
            && let Some(data) = untracked(context, repository, &tree, git, file, &pathspec)?
        {
            return prepare(WorktreeDiff::Untracked(data));
        }
        prepare(WorktreeDiff::Diff(
            Patch::parse(patch).map_err(protocol_failure)?,
        ))
    })
}

#[cfg(test)]
mod tests;
