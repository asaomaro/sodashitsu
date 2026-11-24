//! Current worktree identity for local arrangement. Only fixed Git queries run.
use super::{Failure, Result, broker::find_git, io_failure, process::collect_status};
use sodashitsu_persist::{
    file::{DirectoryPolicy, ParentDir},
    operation::Context,
};
use std::{
    ffi::OsStr,
    os::unix::{ffi::OsStrExt, process::CommandExt},
    path::{Path, PathBuf},
    process::{Command, ExitStatus, Stdio},
};

const MAX_OUTPUT: usize = 16 * 1024;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(in crate::runtime) struct WorktreeIdentity {
    pub(in crate::runtime) common: PathBuf,
    pub(in crate::runtime) worktree: PathBuf,
}

#[derive(Clone)]
pub(in crate::runtime) struct Probe(Option<PathBuf>);

impl Probe {
    pub(in crate::runtime) fn detect(search_path: Option<&OsStr>) -> Self {
        Self(find_git(search_path))
    }

    #[cfg(test)]
    pub(super) fn fixture(git: PathBuf) -> Self {
        Self(Some(git))
    }

    /// A process failure leaves the caller's previous result unknown.
    /// A settled query for a missing repository or HEAD supplies non-membership.
    pub(in crate::runtime) fn identify(
        &self,
        context: &Context,
        cwd: &Path,
    ) -> Result<Option<WorktreeIdentity>> {
        let git = self.0.as_deref().ok_or(Failure::MissingGit)?;
        let cwd = ParentDir::open_with_policy(context, cwd, DirectoryPolicy::project())
            .map_err(io_failure)?;
        let (status, output) = discover(context, git, &cwd)?;
        cwd.verify_current(context).map_err(io_failure)?;
        match status.code() {
            Some(0) => parse_identity(&output, true),
            Some(1) => parse_identity(&output, false),
            Some(128) if output.starts_with(b"fatal: not a git repository (or any ") => Ok(None),
            _ => Err(Failure::Failed),
        }
    }
}

fn discover(
    context: &Context,
    executable: &Path,
    cwd: &ParentDir<'_>,
) -> Result<(ExitStatus, Vec<u8>)> {
    let mut command = Command::new(executable);
    command
        .env_clear()
        .envs([
            ("LC_ALL", "C"),
            ("GIT_CONFIG_GLOBAL", "/dev/null"),
            ("GIT_CONFIG_NOSYSTEM", "1"),
            ("GIT_ALLOW_PROTOCOL", ""),
            ("GIT_NO_LAZY_FETCH", "1"),
            ("GIT_OPTIONAL_LOCKS", "0"),
            ("GIT_TERMINAL_PROMPT", "0"),
        ])
        .args([
            "--no-pager",
            "--no-replace-objects",
            "rev-parse",
            "--is-inside-work-tree",
            "--path-format=absolute",
            "--git-common-dir",
            "--git-dir",
            "--verify",
            "--quiet",
            "HEAD^{commit}",
        ])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .process_group(0);
    // Git's C-locale diagnostic distinguishes failed discovery from a
    // corrupt configured repository. Collect both streams with one byte cap.
    // SAFETY: The child has its stdio pipes installed. dup2 is async-signal-safe.
    unsafe {
        command.pre_exec(|| {
            if nix::libc::dup2(nix::libc::STDOUT_FILENO, nix::libc::STDERR_FILENO) < 0 {
                return Err(std::io::Error::last_os_error());
            }
            Ok(())
        });
    }
    let child = cwd.spawn_in(context, &mut command).map_err(io_failure)?;
    collect_status(context, child, MAX_OUTPUT)
}

fn parse_identity(output: &[u8], has_head: bool) -> Result<Option<WorktreeIdentity>> {
    let output = output.strip_suffix(b"\n").ok_or(Failure::Failed)?;
    let mut lines = output.split(|&byte| byte == b'\n');
    let inside = match lines.next() {
        Some(b"true") => true,
        Some(b"false") => false,
        _ => return Err(Failure::Failed),
    };
    let mut path = || {
        let line = lines.next().ok_or(Failure::Failed)?;
        let path = Path::new(OsStr::from_bytes(line));
        if !path.is_absolute() || line.len() > 4096 || line.contains(&0) {
            return Err(Failure::Failed);
        }
        Ok(path.to_owned())
    };
    let common = path()?;
    let worktree = path()?;
    if has_head {
        let commit = lines.next().ok_or(Failure::Failed)?;
        if !matches!(commit.len(), 40 | 64) || !commit.iter().all(u8::is_ascii_hexdigit) {
            return Err(Failure::Failed);
        }
    }
    if lines.next().is_some() {
        return Err(Failure::Failed);
    }
    Ok((inside && has_head).then_some(WorktreeIdentity { common, worktree }))
}
