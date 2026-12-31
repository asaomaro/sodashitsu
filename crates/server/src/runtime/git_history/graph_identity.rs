//! Current worktree identity for local arrangement. Only fixed Git queries run.
use super::{Failure, Result, broker::find_git, io_failure, process::collect_status};
use sodashitsu_persist::{
    file::{DirectoryPolicy, ParentDir},
    operation::Context,
};
use std::{
    ffi::OsStr,
    path::{Path, PathBuf},
    process::{Command, ExitStatus, Stdio},
};

const MAX_OUTPUT: usize = 16 * 1024;
const DISCOVERY: &[&str] = &[
    "--is-inside-work-tree",
    "--path-format=absolute",
    "--git-common-dir",
    "--git-dir",
    "--verify",
    "--quiet",
    "HEAD^{commit}",
];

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

    /// Identify a worktree without requiring an existing HEAD (pane transfers).
    pub(in crate::runtime) fn identify_worktree(
        &self,
        context: &Context,
        cwd: &Path,
    ) -> Result<Option<WorktreeIdentity>> {
        let Some(git) = self.0.as_deref() else {
            #[cfg(windows)]
            return Ok(None);
            #[cfg(not(windows))]
            return Err(Failure::MissingGit);
        };
        let cwd = ParentDir::open_with_policy(context, cwd, DirectoryPolicy::project())
            .map_err(io_failure)?;
        let args = [
            "--is-inside-work-tree",
            "--path-format=absolute",
            "--git-common-dir",
            "--git-dir",
        ];
        let (status, output) = query(context, git, &cwd, "rev-parse", &args, true)?;
        let identity = match status.code() {
            Some(0) => {
                let lines: Vec<&[u8]> = output
                    .strip_suffix(b"\n")
                    .ok_or(Failure::Failed)?
                    .split(|&b| b == b'\n')
                    .map(|l| l.strip_suffix(b"\r").unwrap_or(l))
                    .collect();
                if lines.len() == 3 && lines[0] == b"true" {
                    Some(WorktreeIdentity {
                        common: metadata_path(lines[1])?,
                        worktree: metadata_path(lines[2])?,
                    })
                } else if lines.first() == Some(&b"true".as_slice()) && lines.len() > 3 {
                    split_identity(context, git, &cwd, &output, false, false)?
                } else {
                    return Err(Failure::Failed);
                }
            }
            Some(128)
                if output.starts_with(b"fatal: not a git repository (or any ")
                    || output.starts_with(b"fatal: detected dubious ownership ") =>
            {
                None
            }
            _ => return Err(Failure::Failed),
        };
        cwd.verify_current(context).map_err(io_failure)?;
        Ok(identity)
    }

    /// A process failure leaves the caller's previous result unknown.
    /// A settled query for a missing repository or HEAD supplies non-membership.
    pub(in crate::runtime) fn identify(
        &self,
        context: &Context,
        cwd: &Path,
    ) -> Result<Option<WorktreeIdentity>> {
        let Some(git) = self.0.as_deref() else {
            #[cfg(windows)]
            return Ok(None);
            #[cfg(not(windows))]
            return Err(Failure::MissingGit);
        };
        let cwd = ParentDir::open_with_policy(context, cwd, DirectoryPolicy::project())
            .map_err(io_failure)?;
        identify_at(context, git, &cwd)
    }
}

pub(super) fn identify_at(
    context: &Context,
    git: &Path,
    cwd: &ParentDir<'_>,
) -> Result<Option<WorktreeIdentity>> {
    let (status, output) = query(context, git, cwd, "rev-parse", DISCOVERY, true)?;
    let identity = match status.code() {
        Some(code @ (0 | 1)) => {
            let has_head = code == 0;
            match parse_identity(&output, has_head) {
                Err(_)
                    if output.iter().filter(|&&byte| byte == b'\n').count()
                        > if has_head { 4 } else { 3 } =>
                {
                    split_identity(context, git, cwd, &output, has_head, true)
                }
                result => result,
            }
        }
        Some(128)
            if output.starts_with(b"fatal: not a git repository (or any ")
                || output.starts_with(b"fatal: detected dubious ownership ") =>
        {
            Ok(None)
        }
        _ => Err(Failure::Failed),
    }?;
    cwd.verify_current(context).map_err(io_failure)?;
    Ok(identity)
}

pub(super) fn query(
    context: &Context,
    executable: &Path,
    cwd: &ParentDir<'_>,
    subcommand: &str,
    arguments: &[&str],
    diagnostic: bool,
) -> Result<(ExitStatus, Vec<u8>)> {
    let null_dev = if cfg!(windows) { "NUL" } else { "/dev/null" };
    let mut command = Command::new(executable);
    command
        .env_clear()
        .envs([
            ("LC_ALL", "C"),
            ("GIT_CONFIG_GLOBAL", null_dev),
            ("GIT_CONFIG_NOSYSTEM", "1"),
            ("GIT_ALLOW_PROTOCOL", ""),
            ("GIT_NO_LAZY_FETCH", "1"),
            ("GIT_OPTIONAL_LOCKS", "0"),
            ("GIT_TERMINAL_PROMPT", "0"),
        ])
        .args(["--no-pager", "--no-replace-objects", subcommand])
        .args(arguments)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        command.process_group(0);
        // Git's C-locale diagnostic distinguishes failed discovery from a
        // corrupt configured repository. Collect both streams with one byte cap.
        if diagnostic {
            // SAFETY: The child has its stdio pipes installed. dup2 is async-signal-safe.
            unsafe {
                command.pre_exec(|| {
                    if nix::libc::dup2(nix::libc::STDOUT_FILENO, nix::libc::STDERR_FILENO) < 0 {
                        return Err(std::io::Error::last_os_error());
                    }
                    Ok(())
                });
            }
        }
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        if diagnostic {
            command.stderr(Stdio::piped());
        }
        for var in ["SYSTEMROOT", "WINDIR", "TEMP", "TMP", "USERPROFILE"] {
            if let Ok(val) = std::env::var(var) {
                command.env(var, val);
            }
        }
        command.creation_flags(0x0800_0000);
    }
    let child = cwd.spawn_in(context, &mut command).map_err(io_failure)?;
    collect_status(context, child, MAX_OUTPUT)
}

fn parse_identity(output: &[u8], has_head: bool) -> Result<Option<WorktreeIdentity>> {
    let output = output.strip_suffix(b"\n").ok_or(Failure::Failed)?;
    let mut lines = output
        .split(|&byte| byte == b'\n')
        .map(|l| l.strip_suffix(b"\r").unwrap_or(l));
    let inside = match lines.next() {
        Some(b"true") => true,
        Some(b"false") => false,
        _ => return Err(Failure::Failed),
    };
    let mut path = || metadata_path(lines.next().ok_or(Failure::Failed)?);
    let common = path()?;
    let worktree = path()?;
    if has_head {
        let commit = lines.next().ok_or(Failure::Failed)?;
        if !commit_id(commit) {
            return Err(Failure::Failed);
        }
    }
    if lines.next().is_some() {
        return Err(Failure::Failed);
    }
    Ok((inside && has_head).then_some(WorktreeIdentity { common, worktree }))
}

pub(super) fn metadata_path(bytes: &[u8]) -> Result<PathBuf> {
    #[cfg(unix)]
    let path = {
        use std::os::unix::ffi::OsStrExt;
        Path::new(OsStr::from_bytes(bytes)).to_owned()
    };
    #[cfg(not(unix))]
    let path = {
        let s = std::str::from_utf8(bytes).map_err(|_| Failure::Failed)?;
        PathBuf::from(s.trim_end_matches('\r'))
    };
    if !path.is_absolute() || bytes.len() > 4096 || bytes.contains(&0) {
        return Err(Failure::Failed);
    }
    Ok(path)
}

pub(super) fn commit_id(bytes: &[u8]) -> bool {
    matches!(bytes.len(), 40 | 64) && bytes.iter().all(u8::is_ascii_hexdigit)
}

fn split_identity(
    context: &Context,
    git: &Path,
    cwd: &ParentDir<'_>,
    output: &[u8],
    has_head: bool,
    require_head: bool,
) -> Result<Option<WorktreeIdentity>> {
    let (inside, paths) = if let Some(paths) = output.strip_prefix(b"true\n") {
        (true, paths)
    } else {
        (
            false,
            output.strip_prefix(b"false\n").ok_or(Failure::Failed)?,
        )
    };
    let paths = paths.strip_suffix(b"\n").ok_or(Failure::Failed)?;
    let paths = if has_head {
        let mut parts = paths.rsplitn(2, |&byte| byte == b'\n');
        if !parts.next().is_some_and(commit_id) {
            return Err(Failure::Failed);
        }
        parts.next().ok_or(Failure::Failed)?
    } else {
        paths
    };
    let read = |field| {
        let (status, bytes) = query(
            context,
            git,
            cwd,
            "rev-parse",
            &["--path-format=absolute", field],
            false,
        )?;
        if !status.success() {
            return Err(Failure::Failed);
        }
        metadata_path(bytes.strip_suffix(b"\n").ok_or(Failure::Failed)?)
    };
    let common = read("--git-common-dir")?;
    let worktree = read("--git-dir")?;
    let common_bytes = super::git_path_bytes(&common);
    let worktree_bytes = super::git_path_bytes(&worktree);
    let confirmed = paths
        .strip_prefix(common_bytes.as_slice())
        .and_then(|rest| rest.strip_prefix(b"\n"))
        .is_some_and(|rest| rest == worktree_bytes.as_slice());
    if !confirmed {
        return Err(Failure::Changed);
    }
    Ok((inside && (has_head || !require_head)).then_some(WorktreeIdentity { common, worktree }))
}
