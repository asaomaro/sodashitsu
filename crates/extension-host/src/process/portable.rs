use super::io::{self as pipes, IoTasks};
use super::*;
use std::process::Stdio;
use std::sync::atomic::Ordering;
use tokio::process::Command;
use tokio::time::{Duration, Instant, timeout_at};

const STOP_WAIT: Duration = Duration::from_secs(3);

pub(super) fn spawn(spec: LaunchSpec, limits: Option<ReadLimits>) -> Result<Process, StartError> {
    if !spec.program.is_absolute() || !spec.cwd.is_absolute() {
        return Err(StartError::InvalidSpec);
    }
    let mut cmd = Command::new(&spec.program);
    cmd.args(&spec.args)
        .current_dir(&spec.cwd)
        .env_clear()
        .envs(&spec.env)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);
    #[cfg(unix)]
    {
        cmd.process_group(0);
    }
    #[cfg(windows)]
    {
        cmd.creation_flags(0x0800_0000);
    }
    let mut child = cmd.spawn().map_err(|e| StartError::Io(e.kind()))?;
    let id = child.id().unwrap_or(0);
    let stdin = child
        .stdin
        .take()
        .ok_or(StartError::Io(ErrorKind::BrokenPipe))?;
    let stdout = child
        .stdout
        .take()
        .ok_or(StartError::Io(ErrorKind::BrokenPipe))?;
    let stderr = child
        .stderr
        .take()
        .ok_or(StartError::Io(ErrorKind::BrokenPipe))?;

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
        child,
        w.stop,
        w.closed,
        w.exit,
        cancel_write,
        cancel_read,
        fault_rx,
        tasks,
    ));
    Ok(process)
}

#[allow(clippy::too_many_arguments)]
async fn run(
    mut child: tokio::process::Child,
    mut stop: mpsc::Receiver<()>,
    closed: Arc<AtomicBool>,
    exit: watch::Sender<Option<ExitReport>>,
    cancel_write: watch::Sender<bool>,
    cancel_read: watch::Sender<bool>,
    mut fault_rx: mpsc::Receiver<Cause>,
    mut tasks: IoTasks,
) {
    let mut cause = Cause::Exited;
    let mut status = None;
    let mut timed_out = false;
    let mut fault_open = true;

    loop {
        tokio::select! {
            res = child.wait() => {
                if let Ok(st) = res {
                    status = Some(st);
                }
                break;
            }
            _ = stop.recv() => {
                cause = Cause::StopRequested;
                break;
            }
            fault = fault_rx.recv(), if fault_open => {
                match fault {
                    Some(c) => {
                        cause = c;
                        break;
                    }
                    None => {
                        fault_open = false;
                    }
                }
            }
        }
    }

    closed.store(true, Ordering::Release);
    let _ = cancel_write.send(true);

    if status.is_none() {
        if let Some(pid) = child.id() {
            #[cfg(unix)]
            {
                let pgid = nix::unistd::Pid::from_raw(pid as i32);
                let _ = nix::sys::signal::killpg(pgid, nix::sys::signal::Signal::SIGTERM);
                if let Ok(Ok(st)) =
                    timeout_at(Instant::now() + Duration::from_millis(500), child.wait()).await
                {
                    status = Some(st);
                } else {
                    let _ = nix::sys::signal::killpg(pgid, nix::sys::signal::Signal::SIGKILL);
                }
            }
            #[cfg(windows)]
            {
                let _ = timeout_at(
                    Instant::now() + Duration::from_secs(2),
                    Command::new("taskkill.exe")
                        .args(["/F", "/T", "/PID", &pid.to_string()])
                        .creation_flags(0x0800_0000)
                        .stdin(Stdio::null())
                        .stdout(Stdio::null())
                        .stderr(Stdio::null())
                        .status(),
                )
                .await;
            }
        }
        if status.is_none() {
            let _ = child.start_kill();
            match timeout_at(Instant::now() + STOP_WAIT, child.wait()).await {
                Ok(Ok(st)) => status = Some(st),
                _ => timed_out = true,
            }
        }
    }

    let drain_deadline = Instant::now() + Duration::from_secs(1);
    let io_drained = timeout_at(drain_deadline, async {
        let _ = (&mut tasks.writer).await;
        let _ = (&mut tasks.stdout).await;
        let _ = (&mut tasks.stderr).await;
    })
    .await
    .is_ok();
    let _ = cancel_read.send(true);
    if !io_drained {
        tasks.writer.abort();
        tasks.stdout.abort();
        tasks.stderr.abort();
    }

    let code = status.and_then(|s| s.code());
    #[cfg(unix)]
    let signal = {
        use std::os::unix::process::ExitStatusExt;
        status.and_then(|s| s.signal())
    };
    #[cfg(not(unix))]
    let signal = None;

    let _ = exit.send(Some(ExitReport {
        cause,
        code,
        signal,
        leader_reaped: status.is_some(),
        group_signal_error: false,
        io_drained,
        timed_out,
    }));
}
