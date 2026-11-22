//! Join a noninteractive child without releasing its process-group identity early.
use nix::{
    errno::Errno,
    sys::{
        signal::{Signal, killpg},
        wait::{Id, WaitPidFlag, WaitStatus, waitid},
    },
    unistd::Pid,
};
use std::{
    io,
    process::{Child, ChildStderr, ChildStdout, ExitStatus},
};

/// The child has been launched with its process group set to its own PID.
pub(super) struct ChildGroup {
    child: Option<Child>,
    pid: Pid,
    signalled: bool,
}

impl ChildGroup {
    pub(super) fn new(child: Child) -> Self {
        Self {
            pid: Pid::from_raw(child.id() as i32),
            child: Some(child),
            signalled: false,
        }
    }

    pub(super) fn take_stdout(&mut self) -> Option<ChildStdout> {
        self.child.as_mut()?.stdout.take()
    }

    pub(super) fn take_stderr(&mut self) -> Option<ChildStderr> {
        self.child.as_mut()?.stderr.take()
    }

    pub(super) fn exited(&mut self) -> io::Result<bool> {
        self.require_child()?;
        loop {
            match waitid(
                Id::Pid(self.pid),
                WaitPidFlag::WEXITED | WaitPidFlag::WNOWAIT | WaitPidFlag::WNOHANG,
            ) {
                Ok(WaitStatus::StillAlive) => return Ok(false),
                Ok(_) => return Ok(true),
                Err(Errno::EINTR) => continue,
                Err(error) => {
                    if error == Errno::ECHILD {
                        // A missing leader no longer reserves this process-group ID.
                        self.child.take();
                    }
                    return Err(io::Error::from(error));
                }
            }
        }
    }

    pub(super) fn terminate(&mut self) -> io::Result<()> {
        self.require_child()?;
        if !self.signalled {
            match killpg(self.pid, Signal::SIGKILL) {
                Ok(()) | Err(Errno::ESRCH) => self.signalled = true,
                Err(error) => return Err(io::Error::from(error)),
            }
        }
        Ok(())
    }

    pub(super) fn finish(&mut self) -> io::Result<ExitStatus> {
        self.finish_after_group(|_| Ok(()))
    }

    pub(super) fn finish_after_group(
        &mut self,
        drain: impl FnOnce(Pid) -> io::Result<()>,
    ) -> io::Result<ExitStatus> {
        // Keep the leader unreaped until after the last group signal. Its PID
        // cannot be borrowed by a different group while we hold the child.
        let group_signal = self.terminate();
        if !self.exited()? {
            // An exec'd program can join a different group in this session.
            // Stop our direct child without signalling the group it joined.
            self.require_child()?.kill()?;
        }
        // Linux reserves the process group ID while its leader is unreaped.
        let drained = group_signal.and_then(|()| drain(self.pid));
        let status = self.require_child()?.wait()?;
        self.child.take();
        drained?;
        Ok(status)
    }

    fn require_child(&mut self) -> io::Result<&mut Child> {
        self.child
            .as_mut()
            .ok_or_else(|| io::Error::from(Errno::ECHILD))
    }
}

impl Drop for ChildGroup {
    fn drop(&mut self) {
        if self.child.is_some() {
            let _ = self.finish();
        }
    }
}
