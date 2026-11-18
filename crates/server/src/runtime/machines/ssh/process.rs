//! Pin the actual unreaped leader until its final group signal, then reap.
//! The established kernel ownership pattern is also used by extension-host.
use super::{Error, Result};
use nix::{
    errno::Errno,
    sys::{
        signal::{Signal as OsSignal, killpg},
        wait::{Id, WaitPidFlag, WaitStatus, waitid},
    },
    unistd::Pid,
};
use std::{
    os::unix::process::CommandExt,
    process::{Child, Command, Stdio},
    sync::{Arc, Mutex},
};
use tokio::{
    io::AsyncReadExt,
    process::{ChildStderr, ChildStdin, ChildStdout},
    signal::unix::{Signal, SignalKind, signal},
    sync::{OwnedSemaphorePermit, Semaphore, watch},
    task::JoinHandle,
    time::{Duration, sleep},
};
pub(in crate::runtime::machines) struct Pool {
    active: Arc<Semaphore>,
    connecting: Arc<Semaphore>,
}
pub(in crate::runtime::machines) struct Reservation {
    _active: OwnedSemaphorePermit,
    connecting: Mutex<Option<OwnedSemaphorePermit>>,
}
impl Pool {
    pub fn new() -> Self {
        Self {
            active: Arc::new(Semaphore::new(4)),
            connecting: Arc::new(Semaphore::new(2)),
        }
    }
    #[cfg(test)]
    pub fn used(&self) -> (usize, usize) {
        (
            4usize.saturating_sub(self.active.available_permits()),
            2usize.saturating_sub(self.connecting.available_permits()),
        )
    }
    pub fn reserve(&self) -> Result<Reservation> {
        let active = self
            .active
            .clone()
            .try_acquire_owned()
            .map_err(|_| Error::Busy)?;
        let connecting = self
            .connecting
            .clone()
            .try_acquire_owned()
            .map_err(|_| Error::Busy)?;
        Ok(Reservation {
            _active: active,
            connecting: Mutex::new(Some(connecting)),
        })
    }
}
#[derive(Clone, Copy)]
pub(in crate::runtime::machines) struct Exit {
    pub complete: bool,
    pub error: Option<Error>,
}
pub(in crate::runtime::machines) struct Owner {
    stop: watch::Sender<bool>,
    closed: watch::Receiver<bool>,
    task: Option<JoinHandle<Exit>>,
    exit: Option<Exit>,
    reservation: Arc<Reservation>,
}
impl Owner {
    pub fn stop(&self) {
        self.stop.send_replace(true);
    }
    pub fn closed(&self) -> watch::Receiver<bool> {
        self.closed.clone()
    }
    pub fn handshake_finished(&self) {
        self.reservation
            .connecting
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .take();
    }
    pub async fn wait(&mut self) -> Exit {
        if let Some(task) = self.task.as_mut() {
            self.exit = Some(task.await.unwrap_or(Exit {
                complete: false,
                error: Some(Error::ShutdownIncomplete),
            }));
            self.task.take();
        }
        self.exit.unwrap_or(Exit {
            complete: false,
            error: Some(Error::ShutdownIncomplete),
        })
    }
}
impl Drop for Owner {
    fn drop(&mut self) {
        self.stop();
    }
}
#[derive(Clone, Copy, PartialEq, Eq)]
enum Lease {
    Held,
    Lost,
    Disarmed,
}
struct ChildOwner {
    child: Option<Child>,
    pid: Pid,
    lease: Lease,
    signals: Option<Signal>,
    reservation: Arc<Reservation>,
}
impl ChildOwner {
    fn observed(&mut self) -> std::result::Result<bool, Errno> {
        if self.lease != Lease::Held {
            return Err(Errno::ECHILD);
        }
        loop {
            match waitid(
                Id::Pid(self.pid),
                WaitPidFlag::WEXITED | WaitPidFlag::WNOWAIT | WaitPidFlag::WNOHANG,
            ) {
                Ok(WaitStatus::Exited(..) | WaitStatus::Signaled(..)) => return Ok(true),
                Ok(_) => return Ok(false),
                Err(Errno::EINTR) => continue,
                Err(e) => {
                    self.lease = Lease::Lost;
                    return Err(e);
                }
            }
        }
    }
    fn send(&mut self, signal: OsSignal) -> bool {
        if self.observed().is_err() {
            return false;
        }
        matches!(killpg(self.pid, signal), Ok(()) | Err(Errno::ESRCH))
    }
    fn final_signal(&mut self) -> bool {
        let result = self.send(OsSignal::SIGKILL);
        if self.lease == Lease::Held {
            self.lease = Lease::Disarmed;
        }
        result
    }
    async fn reap(&mut self) -> bool {
        if self.lease != Lease::Disarmed {
            return false;
        }
        loop {
            match self.child.as_mut().unwrap().try_wait() {
                Ok(Some(_)) => {
                    self.child.take();
                    return true;
                }
                Ok(None) => (),
                Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
                Err(_) => {
                    self.lease = Lease::Lost;
                    return false;
                }
            }
            if self.signals.as_mut().unwrap().recv().await.is_none() {
                return false;
            }
        }
    }
}
impl Drop for ChildOwner {
    fn drop(&mut self) {
        if self.lease == Lease::Held {
            self.final_signal();
        }
        if let Some(child) = self.child.as_mut() {
            drop(child.stdin.take());
            drop(child.stdout.take());
            drop(child.stderr.take());
        }
        if self.lease != Lease::Lost
            && let (Some(mut child), Some(mut signals)) = (self.child.take(), self.signals.take())
            && let Ok(runtime) = tokio::runtime::Handle::try_current()
        {
            let reservation = self.reservation.clone();
            runtime.spawn(async move {
                let _reservation = reservation;
                loop {
                    match child.try_wait() {
                        Ok(Some(_)) => return,
                        Ok(None) => (),
                        Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
                        Err(_) => return,
                    }
                    if signals.recv().await.is_none() {
                        return;
                    }
                }
            });
        }
    }
}
pub(super) fn spawn(
    mut command: Command,
    reservation: Reservation,
) -> Result<(ChildStdout, ChildStdin, Owner)> {
    let signals = signal(SignalKind::child()).map_err(|_| Error::Unavailable)?;
    let reservation = Arc::new(reservation);
    command
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .process_group(0);
    let child = command.spawn().map_err(|_| Error::SpawnFailed)?;
    let mut child = ChildOwner {
        pid: Pid::from_raw(child.id() as i32),
        child: Some(child),
        signals: Some(signals),
        lease: Lease::Held,
        reservation: reservation.clone(),
    };
    let pipes = child.child.as_mut().unwrap();
    // Establish ChildOwner before any fallible registration. Its fallback reap
    // retains the reservation even if one pipe fails to enter the reactor.
    let output =
        ChildStdin::from_std(pipes.stdin.take().unwrap()).map_err(|_| Error::Unavailable)?;
    let input =
        ChildStdout::from_std(pipes.stdout.take().unwrap()).map_err(|_| Error::Unavailable)?;
    let stderr =
        ChildStderr::from_std(pipes.stderr.take().unwrap()).map_err(|_| Error::Unavailable)?;
    let (stop, stopping) = watch::channel(false);
    let (closed, status) = watch::channel(false);
    let task = tokio::spawn(run(child, stderr, stopping, closed));
    Ok((
        input,
        output,
        Owner {
            stop,
            closed: status,
            task: Some(task),
            exit: None,
            reservation,
        },
    ))
}
async fn stderr(mut input: ChildStderr, mut stop: watch::Receiver<bool>) -> bool {
    let mut count = 0usize;
    let mut bytes = [0; 1024];
    loop {
        if *stop.borrow() {
            return true;
        }
        let n = tokio::select! { biased; _ = stop.changed() => return true, n = input.read(&mut bytes) => match n { Ok(n) => n, Err(_) => return false } };
        if n == 0 {
            return true;
        }
        count += n;
        if count > 8192 {
            return false;
        }
    }
}
async fn run(
    mut child: ChildOwner,
    input: ChildStderr,
    mut stop: watch::Receiver<bool>,
    closed: watch::Sender<bool>,
) -> Exit {
    let (cancel_stderr, stderr_stop) = watch::channel(false);
    let mut stderr = Some(tokio::spawn(stderr(input, stderr_stop)));
    let mut healthy = true;
    loop {
        match child.observed() {
            Ok(true) => break,
            Ok(false) => (),
            Err(_) => {
                healthy = false;
                break;
            }
        }
        if *stop.borrow() {
            break;
        }
        tokio::select! { biased;
            _ = stop.changed() => break,
            result = async { stderr.as_mut().unwrap().await }, if stderr.is_some() => {
                stderr.take(); if !result.unwrap_or(false) { healthy = false; break; }
            },
            value = child.signals.as_mut().unwrap().recv() => if value.is_none() { healthy = false; break; },
        }
    }
    // Admission closes immediately; wait() still owns actual process/FD joins.
    closed.send_replace(true);
    let term = child.send(OsSignal::SIGTERM);
    sleep(Duration::from_millis(200)).await;
    let final_signal = child.final_signal();
    let reaped = child.reap().await;
    cancel_stderr.send_replace(true);
    // Even a failed/panicking reader is joined here; its FD is actually gone.
    if let Some(task) = stderr {
        healthy &= task.await.unwrap_or(false);
    }
    Exit {
        complete: term && final_signal && reaped,
        error: (!healthy).then_some(Error::Unavailable),
    }
}
