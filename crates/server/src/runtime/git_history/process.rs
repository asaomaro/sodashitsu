mod confinement;

use super::{Failure, Result, io_failure, repository::Worktree};
use nix::{
    errno::Errno,
    fcntl::{FcntlArg, FdFlag, OFlag, fcntl},
    poll::{PollFd, PollFlags, PollTimeout, poll},
    sys::{
        signal::{Signal, killpg},
        wait::{Id, WaitPidFlag, WaitStatus, waitid},
    },
    unistd::Pid,
};
use sodashitsu_persist::{file::ParentDir, operation::Context};
use sodashitsu_protocol::git_history::{FORMAT, GIT_BYTES, GIT_RECORDS};
use std::{
    io::{self, ErrorKind, Read},
    os::{
        fd::{AsFd, AsRawFd},
        unix::process::CommandExt,
    },
    path::{Path, PathBuf},
    process::{Child, ChildStdout, Command, ExitStatus, Stdio},
    sync::OnceLock,
    time::Duration,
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
    files: OnceLock<confinement::RuntimeFiles>,
}

impl Tool {
    pub(super) fn system(path: PathBuf) -> Self {
        Self::System(SystemTool {
            path,
            files: OnceLock::new(),
        })
    }

    fn path(&self) -> &Path {
        match self {
            Self::System(tool) => &tool.path,
            #[cfg(test)]
            Self::Fixture(path) => path,
            #[cfg(test)]
            Self::PausedFixture { path, .. } => path,
        }
    }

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

struct Group {
    child: Option<Child>,
    pid: Pid,
    signalled: bool,
}

impl Group {
    fn new(child: Child) -> Self {
        Self {
            pid: Pid::from_raw(child.id() as i32),
            child: Some(child),
            signalled: false,
        }
    }

    fn exited(&mut self) -> Result<bool> {
        loop {
            match waitid(
                Id::Pid(self.pid),
                WaitPidFlag::WEXITED | WaitPidFlag::WNOWAIT | WaitPidFlag::WNOHANG,
            ) {
                Ok(WaitStatus::StillAlive) => return Ok(false),
                Ok(_) => return Ok(true),
                Err(Errno::EINTR) => continue,
                Err(Errno::ECHILD) => {
                    // A missing leader no longer reserves this process-group ID.
                    self.child.take();
                    return Err(Failure::Cleanup);
                }
                Err(_) => return Err(Failure::Cleanup),
            }
        }
    }

    fn terminate(&mut self) -> Result<()> {
        if !self.signalled {
            match killpg(self.pid, Signal::SIGKILL) {
                Ok(()) | Err(Errno::ESRCH) => self.signalled = true,
                Err(_) => return Err(Failure::Cleanup),
            }
        }
        Ok(())
    }

    fn finish(&mut self) -> Result<ExitStatus> {
        // Keep the leader unreaped until after the last group signal. Its PID
        // cannot be borrowed by a different group while we hold the child.
        if self.child.is_none() {
            return Err(Failure::Cleanup);
        }
        self.terminate()?;
        let child = self.child.as_mut().ok_or(Failure::Cleanup)?;
        let status = child.wait().map_err(|_| Failure::Cleanup)?;
        self.child.take();
        Ok(status)
    }
}

impl Drop for Group {
    fn drop(&mut self) {
        if self.child.is_some() {
            let _ = self.finish();
        }
    }
}

fn receive(context: &Context, group: &mut Group, stdout: &mut ChildStdout) -> Result<Vec<u8>> {
    fcntl(&*stdout, FcntlArg::F_SETFL(OFlag::O_NONBLOCK)).map_err(|_| Failure::Failed)?;
    let mut bytes = Vec::new();
    let mut buffer = [0; 8192];
    let mut eof = false;
    loop {
        context.ensure_live().map_err(io_failure)?;
        if group.exited()? {
            group.terminate()?;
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
                if size > GIT_BYTES - bytes.len() {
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

fn collect_child(context: &Context, child: Child) -> Result<Vec<u8>> {
    let mut group = Group::new(child);
    let mut stdout = group
        .child
        .as_mut()
        .and_then(|child| child.stdout.take())
        .ok_or(Failure::Failed)?;
    let bytes = receive(context, &mut group, &mut stdout);
    drop(stdout);
    let status = group.finish()?;
    let bytes = bytes?;
    context.ensure_live().map_err(io_failure)?;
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
