//! OS ownership. No raw descriptor or child handle escapes the private Linux implementation.
use crate::{Geometry, SpawnSpec, StartError};
use nix::sys::signal::{self, SaFlags, SigAction, SigHandler, SigSet, SigmaskHow};
use rustix::{
    fd::OwnedFd,
    fs::{OFlags, fcntl_getfl, fcntl_setfl},
    process::{self, Pid, Signal, WaitId, WaitIdOptions},
    termios::{self, Winsize},
};
use std::{
    io,
    os::unix::process::CommandExt,
    process::{Child, ExitStatus, Stdio},
    sync::Arc,
};
use tokio::{
    io::unix::AsyncFd,
    signal::unix::{Signal as ChildSignals, SignalKind, signal as subscribe},
};

pub(super) type Master = AsyncFd<OwnedFd>;

pub(super) fn winsize(g: Geometry) -> Winsize {
    Winsize {
        ws_row: g.rows,
        ws_col: g.cols,
        ws_xpixel: g.pixel_width,
        ws_ypixel: g.pixel_height,
    }
}
pub(super) fn geometry(master: &Master) -> io::Result<Geometry> {
    let s = termios::tcgetwinsize(master.get_ref())?;
    Ok(Geometry {
        cols: s.ws_col,
        rows: s.ws_row,
        pixel_width: s.ws_xpixel,
        pixel_height: s.ws_ypixel,
    })
}
pub(super) fn resize(master: &Master, g: Geometry) -> io::Result<()> {
    g.validate()
        .map_err(|_| io::Error::from(io::ErrorKind::InvalidInput))?;
    termios::tcsetwinsize(master.get_ref(), winsize(g)).map_err(Into::into)
}

fn register(fd: OwnedFd) -> io::Result<Master> {
    // SAFETY: this private OwnedFd has a stable descriptor and is never replaced, closed through
    // another API, or forgotten while registered. No mutable inner/raw FD API is exposed.
    unsafe { AsyncFd::register(fd) }.map_err(|error| {
        let (fd, cause) = error.into_parts();
        drop(fd);
        cause
    })
}

pub(super) struct Prepared {
    pub master: Arc<Master>,
    pub reader: Master,
    pub writer: Master,
}

/// The leader remains unreaped until the last group signal, pinning its identifier.
#[derive(Clone, Copy, PartialEq, Eq)]
enum LeaseState {
    Held,
    Lost,
    Disarmed,
}
pub(super) struct GroupGuard {
    pub pid: Pid,
    state: LeaseState,
}
impl GroupGuard {
    pub fn observed_exit(&mut self) -> io::Result<bool> {
        if self.state != LeaseState::Held {
            return Err(io::Error::from(io::ErrorKind::NotFound));
        }
        loop {
            match process::waitid(
                WaitId::Pid(self.pid),
                WaitIdOptions::EXITED | WaitIdOptions::NOHANG | WaitIdOptions::NOWAIT,
            ) {
                Ok(status) => return Ok(status.is_some()),
                Err(rustix::io::Errno::INTR) => continue,
                Err(error) => {
                    self.state = LeaseState::Lost;
                    return Err(error.into());
                }
            }
        }
    }
    pub fn send(&mut self, signal: Signal) -> io::Result<()> {
        self.observed_exit()?;
        match process::kill_process_group(self.pid, signal) {
            Ok(()) | Err(rustix::io::Errno::SRCH) => Ok(()),
            Err(error) => Err(error.into()),
        }
    }
    pub fn final_kill(&mut self) -> io::Result<()> {
        let result = self.send(Signal::KILL);
        // Child.wait is permitted only after disarming all future group signals.
        if self.state == LeaseState::Held {
            self.state = LeaseState::Disarmed;
        }
        result
    }
    pub fn owns_identifier(&self) -> bool {
        self.state == LeaseState::Held
    }
    pub fn ownership_lost(&self) -> bool {
        self.state == LeaseState::Lost
    }
}
impl Drop for GroupGuard {
    fn drop(&mut self) {
        if self.state == LeaseState::Held {
            let _ = self.final_kill();
        }
    }
}

// Field order is significant: signal the still-owned group before Child's drop/reaper.
pub(super) struct OwnedChild {
    pub group: GroupGuard,
    pub child: Option<Child>,
    pub notifications: Option<ChildSignals>,
}
impl OwnedChild {
    pub async fn reap(&mut self) -> io::Result<ExitStatus> {
        assert!(
            self.group.state == LeaseState::Disarmed,
            "reap requires final group signal and retained ownership"
        );
        loop {
            match self
                .child
                .as_mut()
                .expect("unreaped owned child")
                .try_wait()
            {
                Ok(Some(status)) => {
                    self.child.take();
                    return Ok(status);
                }
                Ok(None) => (),
                Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
                Err(error) => {
                    self.group.state = LeaseState::Lost;
                    self.child.take();
                    return Err(error);
                }
            }
            if self
                .notifications
                .as_mut()
                .expect("pre-spawn subscription")
                .recv()
                .await
                .is_none()
            {
                return Err(io::Error::from(io::ErrorKind::BrokenPipe));
            }
        }
    }
}
impl Drop for OwnedChild {
    fn drop(&mut self) {
        if self.group.owns_identifier() {
            let _ = self.group.final_kill();
        }
        if !self.group.ownership_lost()
            && let (Some(mut child), Some(mut signals)) =
                (self.child.take(), self.notifications.take())
            && let Ok(runtime) = tokio::runtime::Handle::try_current()
        {
            // An unreaped child still pins its ID. This task only waits; it never signals.
            // Keep the runtime alive until completion; runtime teardown cannot guarantee reaping.
            runtime.spawn(async move {
                loop {
                    match child.try_wait() {
                        Ok(Some(_)) => return,
                        Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
                        Err(_) => return,
                        Ok(None) => (),
                    }
                    if signals.recv().await.is_none() {
                        return;
                    }
                }
            });
        }
    }
}

pub(super) fn spawn(spec: &SpawnSpec) -> Result<(OwnedChild, Prepared), StartError> {
    spec.validate()?;
    tokio::runtime::Handle::try_current().map_err(|_| StartError::NoRuntime)?;
    let notifications = subscribe(SignalKind::child())?;
    let pair =
        rustix_openpty::openpty(None, Some(&winsize(spec.geometry))).map_err(io::Error::from)?;
    fcntl_setfl(
        &pair.controller,
        fcntl_getfl(&pair.controller).map_err(io::Error::from)? | OFlags::NONBLOCK,
    )
    .map_err(io::Error::from)?;
    let reader = register(pair.controller.try_clone()?)?;
    let writer = register(pair.controller.try_clone()?)?;
    let master = Arc::new(register(pair.controller)?);
    let mut command = std::process::Command::new(&spec.program);
    command
        .args(&spec.args)
        .current_dir(&spec.cwd)
        .env_clear()
        .envs(&spec.env)
        .stdin(Stdio::from(pair.user.try_clone()?))
        .stdout(Stdio::from(pair.user.try_clone()?))
        .stderr(Stdio::from(pair.user));
    let defaults = SigAction::new(SigHandler::SigDfl, SaFlags::empty(), SigSet::empty());
    let empty = SigSet::empty();
    // SAFETY: after fork this closure only invokes async-signal-safe signal setup, setsid, ioctl,
    // and errno conversion. Actions/mask are prepared in the parent; no locks/formatting/allocation.
    unsafe {
        command.pre_exec(move || {
            for signal in [
                signal::Signal::SIGCHLD,
                signal::Signal::SIGHUP,
                signal::Signal::SIGINT,
                signal::Signal::SIGQUIT,
                signal::Signal::SIGTERM,
                signal::Signal::SIGALRM,
                signal::Signal::SIGPIPE,
                signal::Signal::SIGTTIN,
                signal::Signal::SIGTTOU,
                signal::Signal::SIGTSTP,
                signal::Signal::SIGWINCH,
            ] {
                signal::sigaction(signal, &defaults).map_err(io::Error::from)?;
            }
            signal::sigprocmask(SigmaskHow::SIG_SETMASK, Some(&empty), None)
                .map_err(io::Error::from)?;
            process::setsid().map_err(io::Error::from)?;
            process::ioctl_tiocsctty(rustix::stdio::stdin()).map_err(io::Error::from)
        });
    }
    // All fallible I/O/signal registration is complete before creating the std Child.
    // Avoid Tokio's post-spawn pidfd registration failure window before GroupGuard exists.
    let child = command.spawn()?;
    drop(command); // Do not retain the parent's Stdio/slave copies after successful spawn.
    let pid = Pid::from_raw(child.id() as i32).expect("positive child pid");
    Ok((
        OwnedChild {
            group: GroupGuard {
                pid,
                state: LeaseState::Held,
            },
            child: Some(child),
            notifications: Some(notifications),
        },
        Prepared {
            master,
            reader,
            writer,
        },
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{collections::BTreeMap, time::Duration};
    use tokio::time::timeout;

    use super::super::SERIAL;
    fn spec(script: &str) -> SpawnSpec {
        SpawnSpec {
            program: "/bin/sh".into(),
            args: vec!["-c".into(), script.into()],
            cwd: "/tmp".into(),
            env: BTreeMap::new(),
            geometry: Geometry {
                cols: 12,
                rows: 3,
                pixel_width: 108,
                pixel_height: 51,
            },
        }
    }
    async fn collect(master: &Master) -> Vec<u8> {
        let mut result = Vec::new();
        loop {
            let mut ready = master.readable().await.unwrap();
            let mut bytes = [0; 1024];
            match ready
                .try_io(|m| rustix::io::read(m.get_ref(), &mut bytes).map_err(io::Error::from))
            {
                Err(_) => continue,
                Ok(Ok(0)) => return result,
                Ok(Ok(n)) => result.extend_from_slice(&bytes[..n]),
                Ok(Err(e)) if e.raw_os_error() == Some(5) => return result,
                Ok(Err(e)) => panic!("{e}"),
            }
            assert!(result.len() < 8192);
        }
    }
    #[tokio::test]
    async fn real_tty_geometry_and_exit_stay_owned_until_final_group_signal() {
        let _serial = SERIAL.lock().await;
        let (mut owned, prepared) = spawn(&spec(
            "test -t 0 && test -t 1 && test -t 2 || exit 98; printf 'TTY_OK'; exit 23",
        ))
        .unwrap();
        assert_eq!(geometry(&prepared.master).unwrap(), spec("").geometry);
        let resized = Geometry {
            cols: 17,
            rows: 5,
            pixel_width: 153,
            pixel_height: 85,
        };
        resize(&prepared.master, resized).unwrap();
        assert!(resize(&prepared.master, Geometry { cols: 0, ..resized }).is_err());
        assert_eq!(geometry(&prepared.master).unwrap(), resized);
        let bytes = timeout(Duration::from_secs(3), collect(&prepared.reader))
            .await
            .unwrap();
        assert_eq!(bytes, b"TTY_OK");
        timeout(Duration::from_secs(3), async {
            while !owned.group.observed_exit().unwrap() {
                tokio::task::yield_now().await;
            }
        })
        .await
        .unwrap();
        assert!(owned.group.owns_identifier());
        owned.group.final_kill().unwrap();
        assert!(!owned.group.owns_identifier());
        let status = owned.reap().await.unwrap();
        assert_eq!(status.code(), Some(23));
    }
    #[tokio::test]
    async fn spawn_failure_closes_all_prepared_pty_fds() {
        let _serial = SERIAL.lock().await;
        let _warm_signal = subscribe(SignalKind::child()).unwrap();
        // Other test runtimes may create/drop reactor FDs concurrently. Count only PTY FDs;
        // every PTY creator in this binary holds SERIAL, so their changes cannot hide a leak.
        let count = || {
            std::fs::read_dir("/proc/self/fd")
                .unwrap()
                .filter_map(Result::ok)
                .filter(|e| std::fs::read_link(e.path()).is_ok_and(|p| p.starts_with("/dev/pts")))
                .count()
        };
        let before = count();
        for _ in 0..8 {
            let mut missing = spec("");
            missing.program = "/nonexistent-soda-pty-probe-program".into();
            assert!(matches!(spawn(&missing), Err(StartError::Io(_))));
        }
        assert_eq!(count(), before);
    }
    #[tokio::test]
    async fn lost_child_ownership_disarms_group_without_signalling() {
        let _serial = SERIAL.lock().await;
        let (mut owned, _prepared) = spawn(&spec("exit 0")).unwrap();
        // Deliberately violate the internal wait ordering to model another reaper stealing ownership.
        owned.child.as_mut().unwrap().wait().unwrap();
        assert!(owned.group.send(Signal::TERM).is_err());
        assert!(!owned.group.owns_identifier());
    }
    #[tokio::test]
    async fn dropping_owned_child_kills_before_a_nonblocking_reaper_waits() {
        let _serial = SERIAL.lock().await;
        let (owned, prepared) = spawn(&spec("exec /bin/sleep 10")).unwrap();
        let pid = owned.group.pid;
        drop(owned);
        drop(prepared);
        timeout(Duration::from_secs(3), async {
            loop {
                match process::waitid(
                    WaitId::Pid(pid),
                    WaitIdOptions::EXITED | WaitIdOptions::NOHANG | WaitIdOptions::NOWAIT,
                ) {
                    Err(rustix::io::Errno::CHILD) => return,
                    Ok(_) => tokio::time::sleep(Duration::from_millis(1)).await,
                    Err(e) => panic!("{e}"),
                }
            }
        })
        .await
        .unwrap();
    }
}
