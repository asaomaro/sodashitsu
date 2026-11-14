use super::io::{self as pipes, IoTasks};
use super::*;
use nix::{
    errno::Errno,
    sys::{
        signal::{Signal, killpg},
        wait::{Id, WaitPidFlag, WaitStatus, waitid},
    },
    unistd::{Pid, setsid},
};
use std::sync::atomic::Ordering;
use std::{
    os::unix::process::{CommandExt, ExitStatusExt},
    process::{Child, Command, ExitStatus, Stdio},
};
use tokio::{
    process::{ChildStderr, ChildStdin, ChildStdout},
    signal::unix::{SignalKind, signal},
    time::{Duration, Instant, sleep, timeout_at},
};

const GRACE: Duration = Duration::from_secs(2);
const STOP_WAIT: Duration = Duration::from_secs(3);

fn observed_exit(pid: Pid) -> Result<bool, Errno> {
    loop {
        match waitid(
            Id::Pid(pid),
            WaitPidFlag::WEXITED | WaitPidFlag::WNOHANG | WaitPidFlag::WNOWAIT,
        ) {
            Ok(WaitStatus::StillAlive) => return Ok(false),
            Ok(WaitStatus::Exited(..) | WaitStatus::Signaled(..)) => return Ok(true),
            Ok(_) => return Ok(false),
            Err(Errno::EINTR) => continue,
            Err(e) => return Err(e),
        }
    }
}
#[derive(Clone, Copy, PartialEq, Eq)]
enum Lease {
    Held,
    Lost,
    Disarmed,
}
struct GroupGuard {
    pid: Pid,
    lease: Lease,
}
impl GroupGuard {
    fn observed_exit(&mut self) -> Result<bool, Errno> {
        if self.lease != Lease::Held {
            return Err(Errno::ECHILD);
        }
        observed_exit(self.pid).inspect_err(|_| self.lease = Lease::Lost)
    }
    fn send(&mut self, signal: Signal) -> bool {
        if self.observed_exit().is_err() {
            return true;
        }
        !matches!(killpg(self.pid, signal), Ok(()) | Err(Errno::ESRCH))
    }
    fn final_kill(&mut self) -> bool {
        let error = self.send(Signal::SIGKILL);
        if self.lease == Lease::Held {
            self.lease = Lease::Disarmed;
        }
        error
    }
}
impl Drop for GroupGuard {
    fn drop(&mut self) {
        if self.lease == Lease::Held {
            let _ = self.final_kill();
        }
    }
}
// Guard is always established before a fallible pipe/driver registration.
struct OwnedChild {
    group: GroupGuard,
    child: Option<Child>,
    notifications: Option<tokio::signal::unix::Signal>,
}
impl OwnedChild {
    async fn reap(&mut self) -> std::io::Result<ExitStatus> {
        assert!(
            self.group.lease == Lease::Disarmed,
            "reap requires final signal and retained ownership"
        );
        loop {
            match self
                .child
                .as_mut()
                .expect("owned unreaped child")
                .try_wait()
            {
                Ok(Some(status)) => {
                    self.child.take();
                    return Ok(status);
                }
                Ok(None) => (),
                Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
                Err(e) => {
                    self.group.lease = Lease::Lost;
                    self.child.take();
                    return Err(e);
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
                return Err(std::io::Error::from(std::io::ErrorKind::BrokenPipe));
            }
        }
    }
}
impl Drop for OwnedChild {
    fn drop(&mut self) {
        if self.group.lease == Lease::Held {
            let _ = self.group.final_kill();
        }
        if let Some(child) = self.child.as_mut() {
            // A failed registration must not carry unused pipe FDs into a pending reap task.
            drop(child.stdin.take());
            drop(child.stdout.take());
            drop(child.stderr.take());
        }
        if self.group.lease != Lease::Lost
            && let (Some(mut child), Some(mut notifications)) =
                (self.child.take(), self.notifications.take())
            && let Ok(runtime) = tokio::runtime::Handle::try_current()
        {
            runtime.spawn(async move {
                loop {
                    match child.try_wait() {
                        Ok(Some(_)) => return,
                        Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
                        Err(_) => return,
                        Ok(None) => (),
                    }
                    if notifications.recv().await.is_none() {
                        return;
                    }
                }
            });
        }
    }
}
struct RegisteredPipes {
    stdin: ChildStdin,
    stdout: ChildStdout,
    stderr: ChildStderr,
}
fn register_pipes(_pid: u32, child: &mut Child) -> std::io::Result<RegisteredPipes> {
    let stdin = ChildStdin::from_std(child.stdin.take().expect("piped stdin"))?;
    let stdout = ChildStdout::from_std(child.stdout.take().expect("piped stdout"))?;
    let stderr = ChildStderr::from_std(child.stderr.take().expect("piped stderr"))?;
    Ok(RegisteredPipes {
        stdin,
        stdout,
        stderr,
    })
}

pub(super) fn spawn(spec: LaunchSpec, limits: Option<ReadLimits>) -> Result<Process, StartError> {
    spawn_with_registration(spec, limits, register_pipes)
}
fn spawn_with_registration(
    spec: LaunchSpec,
    limits: Option<ReadLimits>,
    register: impl FnOnce(u32, &mut Child) -> std::io::Result<RegisteredPipes>,
) -> Result<Process, StartError> {
    if !spec.program.is_absolute() || !spec.cwd.is_absolute() {
        return Err(StartError::InvalidSpec);
    }
    let notifications = signal(SignalKind::child()).map_err(|e| StartError::Io(e.kind()))?;
    let mut cmd = Command::new(&spec.program);
    cmd.args(&spec.args)
        .current_dir(&spec.cwd)
        .env_clear()
        .envs(&spec.env)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    // SAFETY: only the async-signal-safe setsid syscall and errno conversion run
    // after fork. No locks, allocation, formatting or Rust task work occur here.
    unsafe {
        cmd.pre_exec(|| setsid().map(|_| ()).map_err(std::io::Error::from));
    }
    let child = cmd.spawn().map_err(|e| StartError::Io(e.kind()))?;
    let id = child.id();
    let mut owned = OwnedChild {
        group: GroupGuard {
            pid: Pid::from_raw(id as i32),
            lease: Lease::Held,
        },
        child: Some(child),
        notifications: Some(notifications),
    };
    let RegisteredPipes {
        stdin,
        stdout,
        stderr,
    } = register(id, owned.child.as_mut().expect("new owned child"))
        .map_err(|e| StartError::Io(e.kind()))?;
    let (process, w) = channels(id);
    let (cancel_write, write_rx) = watch::channel(false);
    let (cancel_read, read_rx) = watch::channel(false);
    let (faults, fault_rx) = mpsc::channel(4);
    let tasks = IoTasks {
        writer: tokio::spawn(pipes::writer(
            stdin,
            w.input,
            w.eof,
            write_rx,
            faults.clone(),
        )),
        stdout: tokio::spawn(pipes::stdout(
            stdout,
            w.stdout,
            w.budgets.output,
            read_rx.clone(),
            faults.clone(),
            limits.clone(),
        )),
        stderr: tokio::spawn(pipes::stderr(
            stderr,
            w.stderr,
            w.budgets.stderr,
            read_rx,
            faults,
            limits,
        )),
    };
    tokio::spawn(run(
        owned,
        Controls {
            stop: w.stop,
            faults: fault_rx,
            cancel_write,
            cancel_read,
            exit: w.exit,
            closed: w.closed,
        },
        tasks,
    ));
    Ok(process)
}

struct Controls {
    stop: mpsc::Receiver<()>,
    faults: mpsc::Receiver<Cause>,
    cancel_write: watch::Sender<bool>,
    cancel_read: watch::Sender<bool>,
    exit: watch::Sender<Option<ExitReport>>,
    closed: Arc<AtomicBool>,
}
async fn reap_before<F: std::future::Future<Output = std::io::Result<ExitStatus>>>(
    deadline: Instant,
    wait: F,
) -> Option<ExitStatus> {
    timeout_at(deadline, wait).await.ok().and_then(Result::ok)
}
async fn run(mut owned: OwnedChild, mut control: Controls, mut tasks: IoTasks) {
    let mut requested = None;
    let mut fault_open = true;
    let mut cause = loop {
        match owned.group.observed_exit() {
            Ok(true) => break requested.unwrap_or(Cause::Exited),
            Err(_) => {
                break Cause::OwnershipLost;
            }
            Ok(false) => {}
        }
        if let Some(cause) = requested.take() {
            break cause;
        }
        tokio::select! {biased;
         _=control.stop.recv()=>requested=Some(Cause::StopRequested),
         cause=control.faults.recv(), if fault_open => {
                if let Some(cause) = cause { requested = Some(cause); } else { fault_open = false; }
            },
         signal=owned.notifications.as_mut().expect("pre-spawn subscription").recv()=>{if signal.is_none(){requested=Some(Cause::OutputIo);}},
        }
    };
    control.closed.store(true, Ordering::Release);
    let _ = control.cancel_write.send(true);
    let deadline = Instant::now() + STOP_WAIT;
    let mut group_signal_error = cause == Cause::OwnershipLost;
    let status = if cause == Cause::OwnershipLost {
        None
    } else {
        group_signal_error |= owned.group.send(Signal::SIGTERM);
        if owned.group.lease == Lease::Lost {
            cause = Cause::OwnershipLost;
            None
        } else {
            sleep(GRACE).await;
            group_signal_error |= owned.group.final_kill();
            if owned.group.lease == Lease::Lost {
                cause = Cause::OwnershipLost;
                None
            } else {
                let status = reap_before(deadline, owned.reap()).await;
                if status.is_none() && owned.group.lease == Lease::Lost {
                    cause = Cause::OwnershipLost;
                    group_signal_error = true;
                }
                status
            }
        }
    };
    let leader_reaped = status.is_some();
    let code = status.as_ref().and_then(ExitStatus::code);
    let signal = status.as_ref().and_then(ExitStatusExt::signal);
    let io_drained = tasks.finish(deadline).await;
    let _ = control.cancel_read.send(true);
    // The 200ms drain cutoff is represented by io_drained, not the overall 3s timeout.
    let timed_out = Instant::now() >= deadline;
    drop(owned);
    let _ = control.exit.send(Some(ExitReport {
        cause,
        code,
        signal,
        leader_reaped,
        group_signal_error,
        io_drained,
        timed_out,
    }));
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn registration_failure_stops_reaps_and_closes_pipes_in_isolation() {
        const ISOLATED: &str = "SODA_TEST_SPAWN_OWNERSHIP_ISOLATED";
        if std::env::var_os(ISOLATED).is_none() {
            // Other library unit tests start real controllers/children. Give FD accounting its
            // own process/runtime rather than racing their pipes and reactor initialization.
            let output = Command::new(std::env::current_exe().unwrap())
                .args(["--exact", "process::linux::tests::registration_failure_stops_reaps_and_closes_pipes_in_isolation", "--test-threads=1", "--nocapture"])
                .env(ISOLATED, "1").output().unwrap();
            assert!(
                output.status.success(),
                "isolated ownership test failed:\n{}\n{}",
                String::from_utf8_lossy(&output.stdout),
                String::from_utf8_lossy(&output.stderr)
            );
            return;
        }
        tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap().block_on(async {
            let _warm_signal = signal(SignalKind::child()).unwrap();
            let count_pipes = || std::fs::read_dir("/proc/self/fd").unwrap().filter_map(Result::ok)
                .filter(|e| std::fs::read_link(e.path()).is_ok_and(|p| p.as_os_str().as_encoded_bytes().starts_with(b"pipe:["))).count();
            let baseline = count_pipes();
            for fail_stage in 0..3 {
                let pid = std::cell::Cell::new(0u32);
                let spec = LaunchSpec { program: "/bin/sleep".into(), args: vec!["10".into()],
                    cwd: std::env::temp_dir(), env: BTreeMap::new() };
                let result = spawn_with_registration(spec, None, |id, child| {
                    pid.set(id);
                    let fail = || Err(std::io::Error::other("injected pipe registration failure"));
                    if fail_stage == 0 { return fail(); }
                    let _stdin = ChildStdin::from_std(child.stdin.take().unwrap())?;
                    if fail_stage == 1 { return fail(); }
                    let _stdout = ChildStdout::from_std(child.stdout.take().unwrap())?;
                    fail()
                });
                assert!(matches!(result, Err(StartError::Io(std::io::ErrorKind::Other))));
                let pid = Pid::from_raw(pid.get() as i32);
                let gone = tokio::time::timeout(Duration::from_secs(3), async {
                    loop {
                        match observed_exit(pid) {
                            Err(Errno::ECHILD) => return,
                            Ok(_) => sleep(Duration::from_millis(1)).await,
                            Err(e) => panic!("{e}"),
                        }
                    }
                }).await.is_ok();
                // A fix-only negative control deliberately removes the guard before registration.
                // Clean up only our still-unreaped fixture ID BEFORE asserting the leaked state.
                if !gone && observed_exit(pid).is_ok() {
                    assert!(matches!(killpg(pid, Signal::SIGKILL), Ok(()) | Err(Errno::ESRCH)));
                    tokio::time::timeout(Duration::from_secs(3), async {
                        loop {
                            match nix::sys::wait::waitpid(pid, Some(WaitPidFlag::WNOHANG)) {
                                Ok(WaitStatus::StillAlive) => sleep(Duration::from_millis(1)).await,
                                Ok(_) | Err(Errno::ECHILD) => return,
                                Err(Errno::EINTR) => (),
                                Err(e) => panic!("fixture cleanup: {e}"),
                            }
                        }
                    }).await.expect("owned negative-control fixture cleanup deadline");
                }
                assert!(gone, "post-spawn registration failure leaked an alive or unreaped child at stage {fail_stage}");
                assert_eq!(count_pipes(), baseline, "pipe FD leak at stage {fail_stage}");
            }
        });
    }
    #[tokio::test(start_paused = true)]
    async fn reap_deadline_reports_incomplete_instead_of_hanging() {
        let deadline = Instant::now() + STOP_WAIT;
        assert!(
            reap_before(deadline, std::future::pending())
                .await
                .is_none()
        );
    }
    #[tokio::test]
    async fn normal_stdio_close_waits_for_the_leader() {
        let spec = LaunchSpec {
            program: "/bin/sh".into(),
            args: vec![
                "-c".into(),
                "exec 0<&- 1>&- 2>&-; /bin/sleep 0.2; exit 42".into(),
            ],
            cwd: std::env::temp_dir(),
            env: BTreeMap::new(),
        };
        let process = spawn(spec, None).unwrap();
        process.close_stdin();
        let report = tokio::time::timeout(Duration::from_secs(5), process.wait())
            .await
            .unwrap();
        assert_eq!(report.cause, Cause::Exited);
        assert_eq!(report.code, Some(42));
    }
    #[tokio::test]
    async fn externally_reaped_leader_is_not_waited_or_signalled_again() {
        let spec = LaunchSpec {
            program: "/bin/true".into(),
            args: Vec::new(),
            cwd: std::env::temp_dir(),
            env: BTreeMap::new(),
        };
        let process = spawn_with_registration(spec, None, |pid, child| {
            // Model another reaper stealing this child before normal registration completes.
            // The production registrar never waits; this is a private unit-only fault path.
            // std Child::wait closes stdin; an external waitpid must leave the pipe handles alone.
            loop {
                match nix::sys::wait::waitpid(Pid::from_raw(pid as i32), None) {
                    Ok(WaitStatus::Exited(_, 0)) => break,
                    Err(Errno::EINTR) => continue,
                    result => panic!("unexpected external reap: {result:?}"),
                }
            }
            register_pipes(pid, child)
        })
        .unwrap();
        let report = tokio::time::timeout(Duration::from_secs(2), process.wait())
            .await
            .unwrap();
        assert_eq!(report.cause, Cause::OwnershipLost);
        assert!(!report.leader_reaped && report.group_signal_error && !report.timed_out);
        assert_eq!(report.code, None);
        assert_eq!(report.signal, None);
    }
}
