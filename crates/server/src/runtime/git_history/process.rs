#[cfg(target_os = "linux")]
mod confinement;

use super::{Failure, Result, io_failure, repository::Worktree};
#[cfg(target_os = "linux")]
use crate::runtime::child_group::ChildGroup;
#[cfg(target_os = "linux")]
use nix::{
    errno::Errno,
    fcntl::{FcntlArg, FdFlag, OFlag, fcntl},
    poll::{PollFd, PollFlags, PollTimeout, poll},
};
use sodashitsu_persist::file::DirectorySpawn;
use sodashitsu_persist::{file::ParentDir, operation::Context};
use sodashitsu_protocol::git_history::{FORMAT, GIT_BYTES, GIT_RECORDS};
#[cfg(windows)]
use std::os::windows::process::CommandExt;
use std::{
    io::Read,
    path::{Path, PathBuf},
    process::{Child, Command, ExitStatus, Stdio},
    time::Duration,
};
#[cfg(target_os = "linux")]
use std::{
    io::{self, ErrorKind},
    os::{
        fd::{AsFd, AsRawFd},
        unix::process::CommandExt,
    },
    process::ChildStdout,
    sync::OnceLock,
};

const WAIT: Duration = Duration::from_millis(20);

pub(super) enum Tool {
    System(SystemTool),
    #[cfg(test)]
    Fixture(PathBuf),
    #[cfg(test)]
    PausedFixture {
        path: PathBuf,
        pause: std::sync::Mutex<Option<ProcessPause>>,
    },
}

#[cfg(test)]
pub(super) struct ProcessPause {
    pub pid: tokio::sync::oneshot::Sender<u32>,
    pub release: std::sync::mpsc::Receiver<()>,
}

pub(super) struct SystemTool {
    path: PathBuf,
    #[cfg(target_os = "linux")]
    files: OnceLock<confinement::RuntimeFiles>,
}

impl Tool {
    pub(super) fn system(path: PathBuf) -> Self {
        Self::System(SystemTool {
            path,
            #[cfg(target_os = "linux")]
            files: OnceLock::new(),
        })
    }

    pub(super) fn path(&self) -> &Path {
        match self {
            Self::System(tool) => &tool.path,
            #[cfg(test)]
            Self::Fixture(path) => path,
            #[cfg(test)]
            Self::PausedFixture { path, .. } => path,
        }
    }

    pub(super) fn check_checkout_support(&self, context: &Context) -> Result<()> {
        #[cfg(target_os = "linux")]
        {
            match self {
                Self::System(tool) => confinement::check_checkout_support(context, tool),
                #[cfg(test)]
                _ => Err(Failure::Unsupported),
            }
        }
        #[cfg(not(target_os = "linux"))]
        {
            let _ = context;
            Ok(())
        }
    }

    #[cfg(target_os = "linux")]
    fn constrain(
        &self,
        context: &Context,
        command: &mut Command,
        directory: &ParentDir<'_>,
        worktree: Option<&Worktree<'_, '_>>,
    ) -> Result<()> {
        match self {
            Self::System(tool) => {
                confinement::configure(context, command, directory, tool, worktree)
            }
            #[cfg(test)]
            Self::Fixture(_) | Self::PausedFixture { .. } => Ok(()),
        }
    }

    #[cfg(test)]
    fn pause_after_spawn(&self, pid: u32) {
        if let Self::PausedFixture { pause, .. } = self {
            let pause = pause.lock().unwrap().take();
            if let Some(pause) = pause {
                let _ = pause.pid.send(pid);
                let _ = pause.release.recv_timeout(Duration::from_secs(5));
            }
        }
    }
}

#[cfg(target_os = "linux")]
fn receive(
    context: &Context,
    group: &mut ChildGroup,
    stdout: &mut ChildStdout,
    maximum: usize,
) -> Result<Vec<u8>> {
    fcntl(&*stdout, FcntlArg::F_SETFL(OFlag::O_NONBLOCK)).map_err(|_| Failure::Failed)?;
    let mut bytes = Vec::new();
    let mut buffer = [0; 8192];
    let mut eof = false;
    loop {
        context.ensure_live().map_err(io_failure)?;
        if group.exited().map_err(|_| Failure::Cleanup)? {
            group.terminate().map_err(|_| Failure::Cleanup)?;
            if eof {
                return Ok(bytes);
            }
        }
        if eof {
            context.wait(WAIT).map_err(io_failure)?;
            continue;
        }
        match stdout.read(&mut buffer) {
            Ok(0) => eof = true,
            Ok(size) => {
                if size > maximum - bytes.len() {
                    return Err(Failure::Limit);
                }
                bytes.try_reserve(size).map_err(|_| Failure::Limit)?;
                bytes.extend_from_slice(&buffer[..size]);
            }
            Err(error) if error.kind() == ErrorKind::WouldBlock => {
                let mut fds = [PollFd::new(stdout.as_fd(), PollFlags::POLLIN)];
                match poll(&mut fds, PollTimeout::from(20u16)) {
                    Ok(_) | Err(Errno::EINTR) => {}
                    Err(_) => return Err(Failure::Failed),
                }
            }
            Err(error) if error.kind() == ErrorKind::Interrupted => {}
            Err(_) => return Err(Failure::Failed),
        }
    }
}

#[cfg(target_os = "linux")]
pub(super) fn collect_status(
    context: &Context,
    child: Child,
    maximum: usize,
) -> Result<(ExitStatus, Vec<u8>)> {
    let mut group = ChildGroup::new(child);
    let mut stdout = group.take_stdout().ok_or(Failure::Failed)?;
    let bytes = receive(context, &mut group, &mut stdout, maximum);
    drop(stdout);
    let status = group.finish().map_err(|_| Failure::Cleanup)?;
    let bytes = bytes?;
    context.ensure_live().map_err(io_failure)?;
    Ok((status, bytes))
}

#[cfg(not(target_os = "linux"))]
pub(super) fn collect_status(
    context: &Context,
    mut child: Child,
    maximum: usize,
) -> Result<(ExitStatus, Vec<u8>)> {
    let stdout = child.stdout.take().ok_or(Failure::Failed)?;
    let stderr = child.stderr.take();
    let reader = std::thread::spawn(move || -> Result<Vec<u8>> {
        let mut bytes = Vec::new();
        let mut buf = [0u8; 8192];
        let mut stdout = stdout;
        loop {
            match stdout.read(&mut buf) {
                Ok(0) => return Ok(bytes),
                Ok(n) => {
                    if bytes.len().saturating_add(n) > maximum {
                        return Err(Failure::Limit);
                    }
                    bytes.extend_from_slice(&buf[..n]);
                }
                Err(_) => return Err(Failure::Failed),
            }
        }
    });
    let err_reader = stderr.map(|mut stderr| {
        std::thread::spawn(move || -> Vec<u8> {
            let mut bytes = Vec::new();
            let mut buf = [0u8; 4096];
            loop {
                match stderr.read(&mut buf) {
                    Ok(0) | Err(_) => return bytes,
                    Ok(n) => {
                        let keep = n.min(maximum.saturating_sub(bytes.len()));
                        if keep > 0 {
                            bytes.extend_from_slice(&buf[..keep]);
                        }
                    }
                }
            }
        })
    });
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) => {
                if let Err(err) = context.ensure_live() {
                    let _ = child.kill();
                    let _ = child.wait();
                    return Err(io_failure(err));
                }
                std::thread::sleep(WAIT);
            }
            Err(_) => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(Failure::Failed);
            }
        }
    };
    let mut bytes = reader.join().map_err(|_| Failure::Failed)??;
    if let Some(err_thread) = err_reader
        && let Ok(err_bytes) = err_thread.join()
        && !err_bytes.is_empty()
    {
        let keep = err_bytes.len().min(maximum.saturating_sub(bytes.len()));
        if keep > 0 {
            bytes.extend_from_slice(&err_bytes[..keep]);
        }
    }
    context.ensure_live().map_err(io_failure)?;
    Ok((status, bytes))
}

fn collect_child(context: &Context, child: Child) -> Result<Vec<u8>> {
    let (status, bytes) = collect_status(context, child, GIT_BYTES)?;
    if !status.success() {
        return Err(Failure::Failed);
    }
    Ok(bytes)
}

pub(super) fn run(
    context: &Context,
    directory: &ParentDir<'_>,
    git: &Tool,
    configure: impl FnOnce(&mut Command),
) -> Result<Vec<u8>> {
    run_git(context, directory, git, None, configure)
}

pub(super) fn worktree(
    context: &Context,
    worktree: &Worktree<'_, '_>,
    git: &Tool,
    configure: impl FnOnce(&mut Command),
) -> Result<Vec<u8>> {
    run_git(context, worktree.metadata, git, Some(worktree), configure)
}

pub(super) struct CheckoutCommand<'a, 'op> {
    command: Command,
    directory: &'a ParentDir<'op>,
}

#[derive(Clone, Copy)]
pub(super) enum CheckoutStep<'a> {
    Register { branch: &'a str, head: &'a str },
    RegisterExisting { branch: &'a str },
    Materialize { head: &'a str },
}

impl<'a, 'op> CheckoutCommand<'a, 'op> {
    pub(super) fn prepare(
        context: &Context,
        source: &'a ParentDir<'op>,
        common: &ParentDir<'op>,
        target: &'a ParentDir<'op>,
        git: &Tool,
        step: CheckoutStep<'_>,
    ) -> Result<Self> {
        let tool = match git {
            Tool::System(tool) => tool,
            #[cfg(test)]
            _ => return Err(Failure::Unsupported),
        };
        let binary_dir = tool.path.parent().ok_or(Failure::MissingGit)?;
        let null_dev = if cfg!(windows) { "NUL" } else { "/dev/null" };
        let hooks_arg = if cfg!(windows) {
            "core.hooksPath=NUL"
        } else {
            "core.hooksPath=/dev/null"
        };
        let mut command = Command::new(&tool.path);
        command
            .env_clear()
            .envs([
                ("LC_ALL", "C"),
                ("GIT_CONFIG_GLOBAL", null_dev),
                ("GIT_CONFIG_NOSYSTEM", "1"),
                ("GIT_ALLOW_PROTOCOL", ""),
                ("GIT_NO_LAZY_FETCH", "1"),
                ("GIT_TERMINAL_PROMPT", "0"),
            ])
            .env("PATH", binary_dir)
            .env("GIT_EXEC_PATH", binary_dir)
            .args([
                "--no-pager",
                "--no-replace-objects",
                "-c",
                "core.fsmonitor=false",
                "-c",
                hooks_arg,
                "-c",
                "submodule.recurse=false",
                "-c",
                "checkout.workers=1",
            ])
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        #[cfg(unix)]
        {
            use std::os::unix::process::CommandExt;
            command.process_group(0);
        }
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            if let Ok(sys) = std::env::var("SYSTEMROOT") {
                command.env("SYSTEMROOT", sys);
            }
            command.creation_flags(0x0800_0000);
        }
        let (directory, registration) = match step {
            CheckoutStep::Register { branch, head } => {
                command
                    .args(["worktree", "add", "--no-checkout", "-b", branch, "--"])
                    .arg(target.path())
                    .arg(head);
                (source, true)
            }
            CheckoutStep::RegisterExisting { branch } => {
                command
                    .args(["worktree", "add", "--no-checkout", "--"])
                    .arg(target.path())
                    .arg(branch);
                (source, true)
            }
            CheckoutStep::Materialize { head } => {
                // The merge form refuses to overwrite an untracked destination.
                command.args(["read-tree", "-m", "-u", head]);
                (target, false)
            }
        };
        #[cfg(target_os = "linux")]
        confinement::configure_checkout(
            context,
            &mut command,
            tool,
            directory,
            common,
            target,
            registration,
        )?;
        #[cfg(not(target_os = "linux"))]
        let _ = (context, common, registration);
        Ok(Self { command, directory })
    }

    pub(super) fn run(
        mut self,
        context: &Context,
        start: impl FnOnce(DirectorySpawn<'_>) -> Result<Child>,
    ) -> Result<ExitStatus> {
        let spawn = self
            .directory
            .prepare_spawn(context, &mut self.command)
            .map_err(io_failure)?;
        let child = start(spawn)?;
        let (status, _) = collect_status(context, child, 16 * 1024)?;
        Ok(status)
    }
}

pub(super) fn remove_checkout(
    context: &Context,
    git: &Tool,
    common: &ParentDir<'_>,
    target: &ParentDir<'_>,
    target_parent: &ParentDir<'_>,
    admin: &ParentDir<'_>,
    admin_parent: &ParentDir<'_>,
    force: bool,
    start: impl FnOnce(DirectorySpawn<'_>) -> Result<Child>,
) -> Result<(ExitStatus, Vec<u8>)> {
    let tool = match git {
        Tool::System(tool) => tool,
        #[cfg(test)]
        _ => return Err(Failure::Unsupported),
    };
    let binary_dir = tool.path.parent().ok_or(Failure::MissingGit)?;
    let null_dev = if cfg!(windows) { "NUL" } else { "/dev/null" };
    let hooks_arg = if cfg!(windows) {
        "core.hooksPath=NUL"
    } else {
        "core.hooksPath=/dev/null"
    };
    let mut command = Command::new(&tool.path);
    command
        .env_clear()
        .envs([
            ("LC_ALL", "C"),
            ("GIT_CONFIG_GLOBAL", null_dev),
            ("GIT_CONFIG_NOSYSTEM", "1"),
            ("GIT_ALLOW_PROTOCOL", ""),
            ("GIT_NO_LAZY_FETCH", "1"),
            ("GIT_TERMINAL_PROMPT", "0"),
            ("GIT_OPTIONAL_LOCKS", "0"),
        ])
        .env("PATH", binary_dir)
        .env("GIT_EXEC_PATH", binary_dir)
        .args([
            "--no-pager",
            "--no-replace-objects",
            "-c",
            "core.fsmonitor=false",
            "-c",
            hooks_arg,
            "-c",
            "submodule.recurse=false",
            "--git-dir=.",
            "worktree",
            "remove",
        ]);
    if force {
        command.args(["--force", "--force"]);
    }
    command
        .arg("--")
        .arg(target.path())
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        command.process_group(0);
        // SAFETY: duplicate the already configured stdout pipe to stderr in the child.
        unsafe {
            command.pre_exec(|| {
                if nix::libc::dup2(nix::libc::STDOUT_FILENO, nix::libc::STDERR_FILENO) < 0 {
                    Err(io::Error::last_os_error())
                } else {
                    Ok(())
                }
            });
        }
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        if let Ok(sys) = std::env::var("SYSTEMROOT") {
            command.env("SYSTEMROOT", sys);
        }
        command.stderr(Stdio::piped());
        command.creation_flags(0x0800_0000);
    }
    #[cfg(target_os = "linux")]
    confinement::configure_remove(
        context,
        &mut command,
        tool,
        common,
        target,
        target_parent,
        admin,
        admin_parent,
    )?;
    #[cfg(not(target_os = "linux"))]
    let _ = (target_parent, admin, admin_parent);
    let child = start(
        common
            .prepare_spawn(context, &mut command)
            .map_err(io_failure)?,
    )?;
    collect_status(context, child, 16 * 1024)
}

#[cfg(target_os = "linux")]
fn run_git(
    context: &Context,
    directory: &ParentDir<'_>,
    git: &Tool,
    worktree: Option<&Worktree<'_, '_>>,
    configure: impl FnOnce(&mut Command),
) -> Result<Vec<u8>> {
    if !git.path().is_absolute() {
        return Err(Failure::MissingGit);
    }
    let mut command = Command::new(git.path());
    command
        .env_clear()
        .envs([
            ("LC_ALL", "C"),
            ("GIT_COMMON_DIR", "."),
            ("GIT_CONFIG_GLOBAL", "/dev/null"),
            ("GIT_CONFIG_NOSYSTEM", "1"),
            ("GIT_ALLOW_PROTOCOL", ""),
            ("GIT_NO_LAZY_FETCH", "1"),
            ("GIT_OPTIONAL_LOCKS", "0"),
            ("GIT_TERMINAL_PROMPT", "0"),
        ])
        .args([
            "--literal-pathspecs",
            "--no-pager",
            "--no-replace-objects",
            "-c",
            "core.fsmonitor=false",
        ])
        .stdin(Stdio::null());
    let cwd = if let Some(worktree) = worktree {
        configure_worktree(&mut command, worktree)?;
        worktree.root
    } else {
        command.args(["--git-dir=.", "--bare"]);
        directory
    };
    configure(&mut command);
    command
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .process_group(0);
    git.constrain(context, &mut command, directory, worktree)?;
    let child = cwd.spawn_in(context, &mut command).map_err(io_failure)?;
    #[cfg(test)]
    git.pause_after_spawn(child.id());
    collect_child(context, child)
}

#[cfg(not(target_os = "linux"))]
fn run_git(
    context: &Context,
    directory: &ParentDir<'_>,
    git: &Tool,
    worktree: Option<&Worktree<'_, '_>>,
    configure: impl FnOnce(&mut Command),
) -> Result<Vec<u8>> {
    if !git.path().is_absolute() {
        return Err(Failure::MissingGit);
    }
    let null_dev = if cfg!(windows) { "NUL" } else { "/dev/null" };
    let mut command = Command::new(git.path());
    command
        .envs([
            ("LC_ALL", "C"),
            ("GIT_CONFIG_GLOBAL", null_dev),
            ("GIT_CONFIG_NOSYSTEM", "1"),
            ("GIT_ALLOW_PROTOCOL", ""),
            ("GIT_NO_LAZY_FETCH", "1"),
            ("GIT_OPTIONAL_LOCKS", "0"),
            ("GIT_TERMINAL_PROMPT", "0"),
        ])
        .args([
            "--literal-pathspecs",
            "--no-pager",
            "--no-replace-objects",
            "-c",
            "core.fsmonitor=false",
        ])
        .stdin(Stdio::null());
    let cwd = if let Some(worktree) = worktree {
        let meta = worktree.metadata.path();
        command
            .env("GIT_COMMON_DIR", meta)
            .env("GIT_ATTR_NOSYSTEM", "1")
            .arg("--git-dir")
            .arg(meta)
            .args([
                "--work-tree=.",
                "-c",
                "core.bare=false",
                "-c",
                "core.preloadIndex=false",
                "-c",
                &format!("core.attributesFile={null_dev}"),
                "-c",
                &format!("core.excludesFile={null_dev}"),
                "-c",
                "core.untrackedCache=false",
                "-c",
                "index.threads=1",
            ]);
        worktree.root
    } else {
        command
            .env("GIT_COMMON_DIR", ".")
            .args(["--git-dir=.", "--bare"]);
        directory
    };
    configure(&mut command);
    command
        .current_dir(cwd.path())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    #[cfg(windows)]
    command.creation_flags(0x0000_0200 | 0x0800_0000);
    cwd.verify_current(context).map_err(io_failure)?;
    let child = command.spawn().map_err(|_| Failure::Failed)?;
    collect_child(context, child)
}

#[cfg(target_os = "linux")]
fn configure_worktree(command: &mut Command, worktree: &Worktree<'_, '_>) -> Result<()> {
    let metadata = worktree
        .metadata
        .as_fd()
        .try_clone_to_owned()
        .map_err(|_| Failure::Failed)?;
    let pinned = format!("/proc/self/fd/{}", metadata.as_raw_fd());
    command
        .env("GIT_COMMON_DIR", &pinned)
        .env("GIT_ATTR_NOSYSTEM", "1")
        .arg(format!("--git-dir={pinned}"))
        .args([
            "--work-tree=.",
            "-c",
            "core.bare=false",
            "-c",
            "core.preloadIndex=false",
            "-c",
            "core.attributesFile=/dev/null",
            "-c",
            "core.excludesFile=/dev/null",
            "-c",
            "core.untrackedCache=false",
            "-c",
            "index.threads=1",
        ]);
    // SAFETY: The child inherits only our duplicate for Git's /proc path.
    // fcntl clears CLOEXEC in the forked descriptor table without allocations.
    unsafe {
        command.pre_exec(move || {
            fcntl(&metadata, FcntlArg::F_SETFD(FdFlag::empty()))
                .map(|_| ())
                .map_err(io::Error::from)
        });
    }
    Ok(())
}

pub(super) fn graph(
    context: &Context,
    directory: &ParentDir<'_>,
    pathspec: Option<&Path>,
    git: &Tool,
) -> Result<Vec<u8>> {
    run(context, directory, git, |command| {
        command.args([
            "log",
            "--graph",
            "--format=%H %s %d",
            "--decorate",
            "--all",
            "--no-color",
            "--no-show-signature",
            "--no-notes",
            "--no-patch",
            "--no-ext-diff",
            "--no-textconv",
            "--encoding=UTF-8",
            "-n",
            "150",
            "--",
        ]);
        command.arg(pathspec.unwrap_or_else(|| Path::new(".")));
    })
}

pub(super) fn log(
    context: &Context,
    directory: &ParentDir<'_>,
    pathspec: Option<&Path>,
    git: &Tool,
) -> Result<Vec<u8>> {
    run(context, directory, git, |command| {
        command
            .args([
                "log",
                "--full-history",
                "--parents",
                "--topo-order",
                "--all",
                "--decorate=full",
                "--decorate-refs=refs/*",
                "--decorate-refs=HEAD",
                "--no-color",
                "--no-show-signature",
                "--no-notes",
                "--no-patch",
                "--no-ext-diff",
                "--no-textconv",
                "--diff-merges=off",
                "--no-renames",
                "--encoding=UTF-8",
                "-z",
                FORMAT,
                "-n",
            ])
            .arg(GIT_RECORDS.to_string())
            .arg("--");
        if let Some(pathspec) = pathspec {
            command.arg(pathspec);
        }
    })
}
