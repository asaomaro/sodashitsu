mod confinement;

use super::{Failure, Result, io_failure};
use nix::{
    errno::Errno,
    fcntl::{FcntlArg, OFlag, fcntl},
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
    io::{ErrorKind, Read},
    os::{fd::AsFd, unix::process::CommandExt},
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
        }
    }

    fn constrain(
        &self,
        context: &Context,
        command: &mut Command,
        directory: &ParentDir<'_>,
    ) -> Result<()> {
        match self {
            Self::System(tool) => confinement::configure(context, command, directory, tool),
            #[cfg(test)]
            Self::Fixture(_) => Ok(()),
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
            "--git-dir=.",
            "--bare",
            "--literal-pathspecs",
            "--no-pager",
            "--no-replace-objects",
            "-c",
            "core.fsmonitor=false",
        ])
        .stdin(Stdio::null());
    configure(&mut command);
    command
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .process_group(0);
    git.constrain(context, &mut command, directory)?;
    let child = directory
        .spawn_in(context, &mut command)
        .map_err(io_failure)?;
    collect_child(context, child)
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
