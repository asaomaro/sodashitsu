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
    path::Path,
    process::{Child, ChildStdout, Command, ExitStatus, Stdio},
    time::Duration,
};

const WAIT: Duration = Duration::from_millis(20);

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

pub(super) fn log(
    context: &Context,
    directory: &ParentDir<'_>,
    pathspec: &Path,
    git: &Path,
) -> Result<Vec<u8>> {
    if !git.is_absolute() {
        return Err(Failure::MissingGit);
    }
    let mut command = Command::new(git);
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
            "log",
            "--full-history",
            "--parents",
            "--topo-order",
            "--all",
            "--decorate=full",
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
        .arg("--")
        .arg(pathspec)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .process_group(0);
    let child = directory
        .spawn_in(context, &mut command)
        .map_err(io_failure)?;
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
