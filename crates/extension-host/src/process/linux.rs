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
    os::unix::process::ExitStatusExt,
    process::{ExitStatus, Stdio},
};
use tokio::{
    process::{Child, Command},
    signal::unix::{SignalKind, signal},
    time::{Duration, Instant, sleep, timeout_at},
};

const GRACE: Duration = Duration::from_secs(2);
const STOP_WAIT: Duration = Duration::from_secs(3);

fn observed_exit(pid: Pid) -> Result<bool, Errno> {
    match waitid(
        Id::Pid(pid),
        WaitPidFlag::WEXITED | WaitPidFlag::WNOHANG | WaitPidFlag::WNOWAIT,
    ) {
        Ok(WaitStatus::StillAlive) => Ok(false),
        Ok(WaitStatus::Exited(..) | WaitStatus::Signaled(..)) => Ok(true),
        Ok(_) => Ok(false),
        Err(Errno::EINTR) => Ok(false),
        Err(e) => Err(e),
    }
}
struct GroupGuard {
    pid: Pid,
    active: bool,
}
impl GroupGuard {
    fn send(&mut self, signal: Signal) -> bool {
        if !self.active {
            return true;
        }
        // The sole owner must not reap the leader before its final group signal.
        if observed_exit(self.pid).is_err() {
            self.active = false;
            return true;
        }
        !matches!(killpg(self.pid, signal), Ok(()) | Err(Errno::ESRCH))
    }
}
impl Drop for GroupGuard {
    fn drop(&mut self) {
        if self.active {
            let _ = self.send(Signal::SIGKILL);
            self.active = false;
        }
    }
}
// Field order matters: stop the owned group before Child can be dropped/reaped.
struct OwnedChild {
    group: GroupGuard,
    child: Child,
}

pub(super) async fn spawn(
    spec: LaunchSpec,
    limits: Option<ReadLimits>,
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
    // Do not enable kill_on_drop: only GroupGuard may signal an owned identifier.
    let child = cmd.spawn().map_err(|e| StartError::Io(e.kind()))?;
    let id = child.id().expect("new, unpolled child has an id");
    let mut owned = OwnedChild {
        group: GroupGuard {
            pid: Pid::from_raw(id as i32),
            active: true,
        },
        child,
    };
    let stdin = owned.child.stdin.take().expect("piped stdin");
    let stdout = owned.child.stdout.take().expect("piped stdout");
    let stderr = owned.child.stderr.take().expect("piped stderr");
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
            notifications,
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
    notifications: tokio::signal::unix::Signal,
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
    let cause = loop {
        match observed_exit(owned.group.pid) {
            Ok(true) => break requested.unwrap_or(Cause::Exited),
            Err(_) => {
                owned.group.active = false;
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
         signal=control.notifications.recv()=>{if signal.is_none(){requested=Some(Cause::OutputIo);}},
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
        sleep(GRACE).await;
        group_signal_error |= owned.group.send(Signal::SIGKILL);
        // No further group signals after this point, including on Drop.
        owned.group.active = false;
        reap_before(deadline, owned.child.wait()).await
    };
    let leader_reaped = status.is_some();
    let code = status.as_ref().and_then(ExitStatus::code);
    let signal = status.as_ref().and_then(ExitStatusExt::signal);
    let io_drained = tasks.finish(deadline).await;
    let _ = control.cancel_read.send(true);
    let timed_out = cause != Cause::OwnershipLost && (!leader_reaped || Instant::now() >= deadline);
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
        let process = spawn(spec, None).await.unwrap();
        process.close_stdin();
        let report = tokio::time::timeout(Duration::from_secs(5), process.wait())
            .await
            .unwrap();
        assert_eq!(report.cause, Cause::Exited);
        assert_eq!(report.code, Some(42));
    }
}
