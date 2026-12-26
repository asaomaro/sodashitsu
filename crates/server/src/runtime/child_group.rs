//! Join a noninteractive child without releasing its process-group identity early.
#[cfg(target_os = "linux")]
use nix::{
    errno::Errno,
    sys::{
        signal::{Signal, killpg},
        wait::{Id, WaitPidFlag, WaitStatus, waitid},
    },
    unistd::{Pid, getpgid},
};
#[cfg(target_os = "linux")]
use std::{
    fs::{self, File},
    io::Read,
};
use std::{
    io,
    process::{Child, ChildStderr, ChildStdin, ChildStdout, ExitStatus},
};

#[cfg(target_os = "linux")]
mod platform {
    pub(super) use super::Pid;
}
#[cfg(not(target_os = "linux"))]
mod platform {
    pub(super) type Pid = u32;
}

/// The child has been launched with its process group set to its own PID.
pub(super) struct ChildGroup {
    child: Option<Child>,
    pid: platform::Pid,
    signalled: bool,
}

impl ChildGroup {
    pub(super) fn new(child: Child) -> Self {
        #[cfg(target_os = "linux")]
        let pid = Pid::from_raw(child.id() as i32);
        #[cfg(not(target_os = "linux"))]
        let pid = child.id();
        Self {
            pid,
            child: Some(child),
            signalled: false,
        }
    }

    pub(super) fn take_stdin(&mut self) -> Option<ChildStdin> {
        self.child.as_mut()?.stdin.take()
    }

    pub(super) fn take_stdout(&mut self) -> Option<ChildStdout> {
        self.child.as_mut()?.stdout.take()
    }

    pub(super) fn take_stderr(&mut self) -> Option<ChildStderr> {
        self.child.as_mut()?.stderr.take()
    }

    #[cfg(target_os = "linux")]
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

    #[cfg(not(target_os = "linux"))]
    pub(super) fn exited(&mut self) -> io::Result<bool> {
        let child = self.require_child()?;
        Ok(child.try_wait()?.is_some())
    }

    /// Graceful first signal for Muse; `terminate` still sends SIGKILL later.
    #[cfg(target_os = "linux")]
    pub(super) fn terminate_gracefully(&mut self) -> io::Result<()> {
        self.require_child()?;
        match killpg(self.pid, Signal::SIGTERM) {
            Ok(()) | Err(Errno::ESRCH) => Ok(()),
            Err(error) => Err(io::Error::from(error)),
        }
    }

    #[cfg(not(target_os = "linux"))]
    pub(super) fn terminate_gracefully(&mut self) -> io::Result<()> {
        #[cfg(unix)]
        {
            if self.child.is_none() {
                return Err(io::Error::new(
                    io::ErrorKind::NotFound,
                    "child already reaped",
                ));
            }
            let pid = nix::unistd::Pid::from_raw(self.pid as i32);
            return match nix::sys::signal::killpg(pid, nix::sys::signal::Signal::SIGTERM) {
                Ok(()) | Err(nix::errno::Errno::ESRCH) => Ok(()),
                Err(error) => Err(io::Error::from(error)),
            };
        }
        #[cfg(not(unix))]
        self.terminate()
    }

    #[cfg(target_os = "linux")]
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

    #[cfg(not(target_os = "linux"))]
    pub(super) fn terminate(&mut self) -> io::Result<()> {
        let pid = self.pid;
        if self.child.is_none() {
            return Err(io::Error::new(
                io::ErrorKind::NotFound,
                "child already reaped",
            ));
        }
        if !self.signalled {
            self.signalled = true;
            #[cfg(unix)]
            {
                let pgid = nix::unistd::Pid::from_raw(pid as i32);
                let _ = nix::sys::signal::killpg(pgid, nix::sys::signal::Signal::SIGKILL);
            }
            #[cfg(windows)]
            {
                use std::os::windows::process::CommandExt;
                let _ = std::process::Command::new("taskkill.exe")
                    .args(["/F", "/T", "/PID", &pid.to_string()])
                    .creation_flags(0x0800_0000)
                    .stdin(std::process::Stdio::null())
                    .stdout(std::process::Stdio::null())
                    .stderr(std::process::Stdio::null())
                    .status();
            }
            let _ = pid;
            if let Some(child) = self.child.as_mut() {
                let _ = child.kill();
            }
        }
        Ok(())
    }

    pub(super) fn finish(&mut self) -> io::Result<ExitStatus> {
        self.finish_after_group(|_| Ok(()))
    }

    pub(super) fn finish_after_group(
        &mut self,
        drain: impl FnOnce(platform::Pid) -> io::Result<()>,
    ) -> io::Result<ExitStatus> {
        // Keep the leader unreaped until after the last group signal. Its PID
        // cannot be borrowed by a different group while we hold the child.
        let group_signal = self.terminate();
        if !self.exited()? {
            // An exec'd program can join a different group in this session.
            // Stop our direct child without signalling the group it joined.
            let _ = self.require_child()?.kill();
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
            .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "child already reaped"))
    }
}

impl Drop for ChildGroup {
    fn drop(&mut self) {
        if self.child.is_some() {
            let _ = self.finish();
        }
    }
}

#[cfg(target_os = "linux")]
pub(super) fn wait_for_group(group: platform::Pid) -> io::Result<()> {
    // This cleanup outlives the caller's deadline. The leader has not been
    // reaped, so a recycled PID cannot make us wait for an unrelated group.
    wait_until_gone(|| group_has_live_member(group));
    Ok(())
}

#[cfg(not(target_os = "linux"))]
pub(super) fn wait_for_group(_group: platform::Pid) -> io::Result<()> {
    Ok(())
}

#[cfg(target_os = "linux")]
pub(super) fn wait_until_gone(mut scan: impl FnMut() -> io::Result<bool>) {
    while !matches!(scan(), Ok(false)) {
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
}

#[cfg(target_os = "linux")]
fn disappeared(error: &io::Error) -> bool {
    error.kind() == io::ErrorKind::NotFound || error.raw_os_error() == Some(nix::libc::ESRCH)
}

#[cfg(target_os = "linux")]
fn group_has_live_member(group: Pid) -> io::Result<bool> {
    for entry in fs::read_dir("/proc")? {
        let entry = entry?;
        let name = entry.file_name();
        let Some(pid) = name
            .to_str()
            .and_then(|name| name.parse::<i32>().ok())
            .filter(|pid| *pid > 0)
        else {
            continue;
        };
        if getpgid(Some(Pid::from_raw(pid))) != Ok(group) {
            continue;
        }
        let mut file = match File::open(entry.path().join("stat")) {
            Ok(file) => file,
            Err(error) if disappeared(&error) => continue,
            Err(error) => return Err(error),
        };
        let mut bytes = [0; 4096];
        let length = match file.read(&mut bytes) {
            Ok(0) => continue,
            Ok(length) => length,
            Err(error) if disappeared(&error) => continue,
            Err(error) => return Err(error),
        };
        let state = bytes[..length]
            .iter()
            .rposition(|byte| *byte == b')')
            .and_then(|end| bytes[..length].get(end + 2))
            .copied();
        if state.is_none_or(|state| !matches!(state, b'Z' | b'X' | b'x')) {
            return Ok(true);
        }
    }
    Ok(false)
}
