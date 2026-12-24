//! Verified commit patches with one optional project-relative file.
use super::{
    Failure, Result, io_failure,
    process::{self, Tool},
    protocol_failure,
    repository::Repository,
    with_repository,
};
#[cfg(target_os = "linux")]
use nix::{
    fcntl::{FcntlArg, SealFlag, fcntl},
    sys::memfd::{MFdFlags, memfd_create},
};
use sodashitsu_persist::{file::ParentDir, operation::Context};
use sodashitsu_protocol::git_diff::{
    CommitDiff, OBJECT_FORMAT, ObjectEntry, ObjectType, PROBE_BYTES, Patch, object_entry,
};
use sodashitsu_workspace_files::{FilePath, GitCommitDiffRequest, GitObjectId};
#[cfg(target_os = "linux")]
use std::fs::File;
use std::{
    ffi::OsString,
    io::{Seek, Write},
    path::{Path, PathBuf},
    process::Stdio,
};

// Compare the parent recorded in the commit, independent of local history
// rewrites. Git must report failure if the recorded parent is unavailable.
#[cfg(unix)]
const ANCESTRY_ENV: [(&str, &str); 2] = [
    ("GIT_SHALLOW_FILE", "/dev/null"),
    ("GIT_GRAFT_FILE", "/dev/null"),
];
#[cfg(windows)]
const ANCESTRY_ENV: [(&str, &str); 2] = [("GIT_SHALLOW_FILE", "NUL"), ("GIT_GRAFT_FILE", "NUL")];

fn stdin(context: &Context, queries: &[Vec<u8>]) -> Result<Stdio> {
    context.ensure_live().map_err(io_failure)?;
    if queries
        .iter()
        .any(|line| line.iter().any(|byte| matches!(byte, b'\r' | b'\n' | 0)))
        || queries.iter().map(|line| line.len() + 1).sum::<usize>() > PROBE_BYTES
    {
        return Err(Failure::Limit);
    }
    #[cfg(target_os = "linux")]
    let mut input = {
        let descriptor = memfd_create(
            c"soda-git-object-query",
            MFdFlags::MFD_CLOEXEC | MFdFlags::MFD_ALLOW_SEALING,
        )
        .map_err(|_| Failure::Unsupported)?;
        File::from(descriptor)
    };
    #[cfg(not(target_os = "linux"))]
    let mut input = tempfile::tempfile().map_err(|_| Failure::Failed)?;
    for line in queries {
        input.write_all(line).map_err(|_| Failure::Failed)?;
        input.write_all(b"\n").map_err(|_| Failure::Failed)?;
    }
    input.rewind().map_err(|_| Failure::Failed)?;
    #[cfg(target_os = "linux")]
    fcntl(
        &input,
        FcntlArg::F_ADD_SEALS(
            SealFlag::F_SEAL_SEAL
                | SealFlag::F_SEAL_GROW
                | SealFlag::F_SEAL_SHRINK
                | SealFlag::F_SEAL_WRITE,
        ),
    )
    .map_err(|_| Failure::Unsupported)?;
    Ok(Stdio::from(input))
}

fn inspect_commit(
    context: &Context,
    directory: &ParentDir<'_>,
    git: &Tool,
    commit: &str,
    need_parent: bool,
) -> Result<(Option<ObjectType>, Option<String>)> {
    let mut queries = vec![commit.as_bytes().to_vec()];
    if need_parent {
        queries.push([commit.as_bytes(), b"^1"].concat());
    }
    let input = stdin(context, &queries)?;
    let output = process::run(context, directory, git, |command| {
        command
            .envs(ANCESTRY_ENV)
            .args(["cat-file", OBJECT_FORMAT])
            .stdin(input);
    })?;
    if output.len() > PROBE_BYTES {
        return Err(Failure::Limit);
    }
    let mut records = output
        .strip_suffix(b"\n")
        .ok_or(Failure::Failed)?
        .split(|byte| *byte == b'\n');
    let first = object_entry(&queries[0], records.next().ok_or(Failure::Failed)?)
        .map_err(protocol_failure)?;
    let kind = match first {
        ObjectEntry::Found { id, kind } if id == commit => Some(kind),
        _ => None,
    };
    let parent = if let Some(query) = queries.get(1) {
        let entry = object_entry(query, records.next().ok_or(Failure::Failed)?)
            .map_err(protocol_failure)?;
        match (kind, entry) {
            (
                Some(ObjectType::Commit),
                ObjectEntry::Found {
                    id,
                    kind: ObjectType::Commit,
                },
            ) if id.len() == commit.len() => Some(id.to_owned()),
            (Some(ObjectType::Commit), ObjectEntry::Found { .. }) => return Err(Failure::Failed),
            _ => None,
        }
    } else {
        None
    };
    if records.next().is_some() {
        return Err(Failure::Failed);
    }
    Ok((kind, parent))
}

fn check_file_kind(
    context: &Context,
    directory: &ParentDir<'_>,
    git: &Tool,
    commit: &str,
    file: &Path,
) -> Result<()> {
    let output = process::run(context, directory, git, |command| {
        command
            .args(["ls-tree", "--full-tree", "-z"])
            .arg(commit)
            .arg("--")
            .arg(file);
    })?;
    if output.is_empty() {
        return Ok(());
    }
    let record = output.strip_suffix(&[0]).ok_or(Failure::Failed)?;
    if record.contains(&0) {
        return Err(Failure::Failed);
    }
    let separator = record
        .iter()
        .position(|byte| *byte == b'\t')
        .ok_or(Failure::Failed)?;
    let (header, path) = record.split_at(separator);
    if &path[1..] != super::git_path_bytes(file).as_slice() {
        return Err(Failure::Failed);
    }
    let mut fields = header.split(|byte| *byte == b' ');
    let mode = fields.next().ok_or(Failure::Failed)?;
    let kind = fields.next().ok_or(Failure::Failed)?;
    let id = sodashitsu_protocol::git_history::object_id(fields.next().ok_or(Failure::Failed)?)
        .map_err(protocol_failure)?;
    if fields.next().is_some() || id.len() != commit.len() {
        return Err(Failure::Failed);
    }
    match (mode, kind) {
        (b"100644" | b"100755" | b"120000", b"blob") => Ok(()),
        (b"040000", b"tree") | (b"160000", b"commit") => Err(Failure::NotFile),
        _ => Err(Failure::Failed),
    }
}

fn joined_file(prefix: Option<&Path>, file: &FilePath) -> PathBuf {
    prefix.unwrap_or_else(|| Path::new("")).join(file.as_str())
}

fn patch(
    context: &Context,
    repository: &Repository<'_>,
    git: Option<&Tool>,
    commit: &GitObjectId,
    path: Option<&FilePath>,
) -> Result<CommitDiff> {
    let Some((directory, prefix)) = repository.target() else {
        return Ok(CommitDiff::NotRepository);
    };
    let git = git.ok_or(Failure::MissingGit)?;
    let commit = commit.as_str();
    let file = path.map(|file| joined_file(prefix, file));
    let (kind, parent) = inspect_commit(context, directory, git, commit, file.is_some())?;
    match kind {
        None => return Ok(CommitDiff::CommitNotFound),
        Some(ObjectType::Commit) => {}
        Some(_) => return Ok(CommitDiff::NotCommit),
    }
    if let Some(file) = &file {
        check_file_kind(context, directory, git, commit, file)?;
        if let Some(parent) = &parent {
            check_file_kind(context, directory, git, parent, file)?;
        }
    }
    repository.recheck(context)?;
    let bytes = process::run(context, directory, git, |command| {
        command.envs(ANCESTRY_ENV).args([
            "-c",
            "core.quotePath=true",
            "-c",
            "diff.noprefix=false",
            "-c",
            "diff.mnemonicPrefix=false",
            "show",
            "--format=",
            "--root",
            "--patch",
            "--diff-merges=first-parent",
            "--no-show-signature",
            "--no-notes",
            "--no-color",
            "--no-ext-diff",
            "--no-textconv",
            "--no-renames",
            "--src-prefix=a/",
            "--dst-prefix=b/",
            "--ignore-submodules=none",
            "--submodule=short",
            "--unified=3",
        ]);
        if let Some(prefix) = prefix {
            let mut relative = OsString::from("--relative=");
            relative.push(prefix.as_os_str());
            relative.push("/");
            command.arg(relative);
        } else {
            command.arg("--no-relative");
        }
        command.arg(commit).arg("--");
        if let Some(pathspec) = file.as_deref().or(prefix) {
            command.arg(pathspec);
        }
    })?;
    Ok(CommitDiff::Diff(
        Patch::parse(&bytes).map_err(protocol_failure)?,
    ))
}

pub(super) fn scoped_patch(
    context: &Context,
    repository: &Repository<'_>,
    git: Option<&Tool>,
    commit: &GitObjectId,
    path: Option<&FilePath>,
) -> Result<CommitDiff> {
    use sodashitsu_protocol::git_history::History;
    let visible = match super::history_in_repository(context, repository, git)? {
        History::NotRepository => return Ok(CommitDiff::NotRepository),
        history => history.contains_commit(commit.as_str()),
    };
    if !visible {
        return Ok(CommitDiff::CommitNotFound);
    }
    match patch(context, repository, git, commit, path)? {
        CommitDiff::NotCommit => Ok(CommitDiff::CommitNotFound),
        result => Ok(result),
    }
}

pub(super) fn query<T>(
    context: &Context,
    project: &Path,
    git: Option<&Tool>,
    request: &GitCommitDiffRequest,
    prepare: impl FnOnce(CommitDiff) -> Result<T>,
) -> Result<T> {
    with_repository(context, project, |repository| {
        prepare(patch(
            context,
            repository,
            git,
            request.commit_id(),
            request.path().as_ref(),
        )?)
    })
}

#[cfg(test)]
mod tests;
