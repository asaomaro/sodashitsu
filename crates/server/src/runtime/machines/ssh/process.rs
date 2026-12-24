//! Pin the actual unreaped leader until its final group signal, then reap.
//! The established kernel ownership pattern is also used by extension-host.
use super::{Error, Result};
#[cfg(target_os = "linux")]
use nix::{
    errno::Errno,
    sys::{
        signal::{Signal as OsSignal, killpg},
        wait::{Id, WaitPidFlag, WaitStatus, waitid},
    },
    unistd::Pid,
};
#[cfg(target_os = "linux")]
use std::{os::unix::process::CommandExt, process::Child};
use std::{
    process::{Command, Stdio},
    sync::{Arc, Mutex},
};
use tokio::{
    io::AsyncReadExt,
    process::{ChildStderr, ChildStdin, ChildStdout},
    sync::{OwnedSemaphorePermit, Semaphore, watch},
    task::JoinHandle,
};
#[cfg(target_os = "linux")]
use tokio::{
    signal::unix::{Signal, SignalKind, signal},
    time::{Duration, sleep},
};
pub(in crate::runtime::machines) struct Pool {
    active: Arc<Semaphore>,
    connecting: Arc<Semaphore>,
}
#[derive(Clone, Copy)]
enum SpawnState {
    Unstarted,
    Started,
    Finished(bool),
}
pub(in crate::runtime::machines) struct Cleanup(watch::Receiver<SpawnState>);
impl Cleanup {
    pub async fn wait(mut self) -> bool {
        loop {
            let state = *self.0.borrow_and_update();
            if let SpawnState::Finished(complete) = state {
                return complete;
            }
            if self.0.changed().await.is_err() {
                return matches!(state, SpawnState::Unstarted);
            }
        }
    }
}
#[cfg(test)]
pub(in crate::runtime::machines) struct RegistrationFault {
    pub entered: tokio::sync::oneshot::Sender<u32>,
    pub release: tokio::sync::oneshot::Receiver<()>,
}
pub(in crate::runtime::machines) struct Reservation {
    _active: OwnedSemaphorePermit,
    connecting: Mutex<Option<OwnedSemaphorePermit>>,
    tracking: watch::Sender<SpawnState>,
    #[cfg(test)]
    registration: Mutex<Option<RegistrationFault>>,
    #[cfg(test)]
    reap_pause: Mutex<Option<RegistrationFault>>,
}
impl Reservation {
    pub fn cleanup(&self) -> Cleanup {
        Cleanup(self.tracking.subscribe())
    }
    #[cfg(test)]
    pub fn fail_registration(&self, fault: RegistrationFault) {
        *self.registration.lock().unwrap() = Some(fault);
    }
    #[cfg(test)]
    pub fn pause_reap(&self, pause: RegistrationFault) {
        *self.reap_pause.lock().unwrap() = Some(pause);
    }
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
    pub async fn reserve_wait(&self) -> Result<Reservation> {
        let active = self
            .active
            .clone()
            .acquire_owned()
            .await
            .map_err(|_| Error::Closed)?;
        let connecting = self
            .connecting
            .clone()
            .acquire_owned()
            .await
            .map_err(|_| Error::Closed)?;
        Ok(Reservation {
            _active: active,
            connecting: Mutex::new(Some(connecting)),
            tracking: watch::channel(SpawnState::Unstarted).0,
            #[cfg(test)]
            registration: Mutex::new(None),
            #[cfg(test)]
            reap_pause: Mutex::new(None),
        })
    }
    pub async fn drained(&self) -> bool {
        let active = self.active.clone().acquire_many_owned(4).await;
        let connecting = self.connecting.clone().acquire_many_owned(2).await;
        active.is_ok() && connecting.is_ok()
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
            tracking: watch::channel(SpawnState::Unstarted).0,
            #[cfg(test)]
            registration: Mutex::new(None),
            #[cfg(test)]
            reap_pause: Mutex::new(None),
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
#[cfg(target_os = "linux")]
#[derive(Clone, Copy, PartialEq, Eq)]
enum Lease {
    Held,
    Lost,
    Disarmed,
}
#[cfg(target_os = "linux")]
struct ChildOwner {
    child: Option<Child>,
    pid: Pid,
    lease: Lease,
    signals: Option<Signal>,
    reservation: Arc<Reservation>,
    #[cfg(test)]
    reaper_gate: Option<tokio::sync::oneshot::Receiver<()>>,
}
#[cfg(target_os = "linux")]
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
#[cfg(target_os = "linux")]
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
        if self.child.is_none() {
            self.reservation
                .tracking
                .send_replace(SpawnState::Finished(true));
            return;
        }
        if self.lease != Lease::Lost
            && let (Some(mut child), Some(mut signals)) = (self.child.take(), self.signals.take())
            && let Ok(runtime) = tokio::runtime::Handle::try_current()
        {
            let reservation = self.reservation.clone();
            #[cfg(test)]
            let gate = self.reaper_gate.take();
            runtime.spawn(async move {
                #[cfg(test)]
                if let Some(gate) = gate {
                    let _ = gate.await;
                }
                let complete = loop {
                    match child.try_wait() {
                        Ok(Some(_)) => break true,
                        Ok(None) => (),
                        Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
                        Err(_) => break false,
                    }
                    if signals.recv().await.is_none() {
                        break false;
                    }
                };
                reservation
                    .tracking
                    .send_replace(SpawnState::Finished(complete));
            });
        } else {
            self.reservation
                .tracking
                .send_replace(SpawnState::Finished(false));
        }
    }
}
#[cfg(target_os = "linux")]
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
        #[cfg(test)]
        reaper_gate: None,
    };
    reservation.tracking.send_replace(SpawnState::Started);
    #[cfg(test)]
    {
        let fault = reservation.registration.lock().unwrap().take();
        if let Some(fault) = fault {
            child.reaper_gate = Some(fault.release);
            let _ = fault.entered.send(child.pid.as_raw() as u32);
            return Err(Error::Unavailable);
        }
    }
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
#[cfg(target_os = "linux")]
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
    #[cfg(test)]
    {
        let pause = child.reservation.reap_pause.lock().unwrap().take();
        if let Some(pause) = pause {
            let _ = pause.entered.send(child.pid.as_raw() as u32);
            let _ = pause.release.await;
        }
    }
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

#[cfg(not(target_os = "linux"))]
pub(super) fn spawn(
    command: Command,
    reservation: Reservation,
) -> Result<(ChildStdout, ChildStdin, Owner)> {
    let reservation = Arc::new(reservation);
    let mut cmd = tokio::process::Command::from(command);
    cmd.stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);
    #[cfg(windows)]
    {
        cmd.creation_flags(0x0800_0000);
    }
    let mut child = cmd.spawn().map_err(|_| Error::SpawnFailed)?;
    reservation.tracking.send_replace(SpawnState::Started);
    let output = child.stdin.take().ok_or(Error::Unavailable)?;
    let input = child.stdout.take().ok_or(Error::Unavailable)?;
    let err = child.stderr.take().ok_or(Error::Unavailable)?;
    let (stop, mut stopping) = watch::channel(false);
    let (closed, status) = watch::channel(false);
    let res_clone = reservation.clone();
    let task = tokio::spawn(async move {
        let (cancel_stderr, stderr_stop) = watch::channel(false);
        let mut stderr_task = Some(tokio::spawn(stderr(err, stderr_stop)));
        let mut healthy = true;
        loop {
            if *stopping.borrow() {
                break;
            }
            tokio::select! { biased;
                _ = stopping.changed() => break,
                res = child.wait() => {
                    if res.is_err() {
                        healthy = false;
                    }
                    break;
                }
                result = async { stderr_task.as_mut().unwrap().await }, if stderr_task.is_some() => {
                    stderr_task.take();
                    if !result.unwrap_or(false) {
                        healthy = false;
                        break;
                    }
                }
            }
        }
        closed.send_replace(true);
        let _ = child.kill().await;
        let _ = child.wait().await;
        cancel_stderr.send_replace(true);
        if let Some(t) = stderr_task {
            healthy &= t.await.unwrap_or(false);
        }
        res_clone.tracking.send_replace(SpawnState::Finished(true));
        Exit {
            complete: true,
            error: (!healthy).then_some(Error::Unavailable),
        }
    });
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
