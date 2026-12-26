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
    mut stop: watch::Receiver<bool>,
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

    tokio::select! {
        res = child.wait() => {
            if let Ok(st) = res {
                status = Some(st);
            }
        }
        _ = stop.changed() => {
            cause = Cause::StopRequested;
        }
        fault = fault_rx.recv() => {
            cause = fault.unwrap_or(Cause::OutputIo);
        }
    }

    closed.store(true, Ordering::Release);
    let _ = cancel_write.send(true);

    if status.is_none() {
        let _ = child.start_kill();
        match timeout_at(Instant::now() + STOP_WAIT, child.wait()).await {
            Ok(Ok(st)) => status = Some(st),
            _ => timed_out = true,
        }
    }

    let _ = cancel_read.send(true);
    let drain_deadline = Instant::now() + Duration::from_secs(1);
    let io_drained = timeout_at(drain_deadline, async {
        let _ = tasks.writer.await;
        let _ = tasks.stdout.await;
        let _ = tasks.stderr.await;
    })
    .await
    .is_ok();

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
