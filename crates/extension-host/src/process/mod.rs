//! Explicit process transport. Registry discovery, approval and protocol routing
//! belong to the future host controller, not this low-level primitive.
use crate::lines::LineItem;
use std::{
    collections::BTreeMap,
    error::Error,
    ffi::OsString,
    fmt,
    io::ErrorKind,
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};
use tokio::sync::{OwnedSemaphorePermit, Semaphore, mpsc, watch};
mod io;
mod limits;
pub use limits::{ReadLimits, SharedInput};
#[cfg(all(target_os = "linux", not(target_env = "uclibc")))]
mod linux;

pub const INPUT_LINES: usize = crate::flow::OUT_QUEUE_LINES;
pub const INPUT_BYTES: usize = crate::flow::OUT_QUEUE_BYTES;
pub const OUTPUT_LINES: usize = 64;
pub const OUTPUT_BYTES: usize = 8 * 1024 * 1024;
pub const STDERR_BYTES: usize = 256 * 1024;

pub struct LaunchSpec {
    pub program: PathBuf,
    pub args: Vec<OsString>,
    pub cwd: PathBuf,
    pub env: BTreeMap<OsString, OsString>,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StartError {
    UnsupportedPlatform,
    InvalidSpec,
    Io(ErrorKind),
}
impl fmt::Display for StartError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "process start failed: {self:?}")
    }
}
impl Error for StartError {}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SendError {
    Closed,
    InvalidLine,
    TooLarge,
    Full,
}
impl fmt::Display for SendError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "process send failed: {self:?}")
    }
}
impl Error for SendError {}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Cause {
    Exited,
    StopRequested,
    InputIo,
    OutputIo,
    WriteStall,
    ConsumerClosed,
    OwnershipLost,
    ManagerLost,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExitReport {
    pub cause: Cause,
    pub code: Option<i32>,
    pub signal: Option<i32>,
    pub leader_reaped: bool,
    pub group_signal_error: bool,
    pub io_drained: bool,
    pub timed_out: bool,
}
impl ExitReport {
    fn lost() -> Self {
        Self {
            cause: Cause::ManagerLost,
            code: None,
            signal: None,
            leader_reaped: false,
            group_signal_error: true,
            io_drained: false,
            timed_out: false,
        }
    }
}
#[derive(Clone)]
pub struct Completion {
    exit: watch::Receiver<Option<ExitReport>>,
}
impl Completion {
    pub async fn wait(&self) -> ExitReport {
        let mut rx = self.exit.clone();
        loop {
            let report = rx.borrow().clone();
            if let Some(r) = report {
                return r;
            }
            if rx.changed().await.is_err() {
                return ExitReport::lost();
            }
        }
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BufferUsage {
    pub input_lines: usize,
    pub input_bytes: usize,
    pub stdout_bytes: usize,
    pub stderr_bytes: usize,
}
#[derive(Clone)]
struct Budget {
    sem: Arc<Semaphore>,
    max: usize,
}
impl Budget {
    fn new(max: usize) -> Self {
        Self {
            sem: Arc::new(Semaphore::new(max)),
            max,
        }
    }
    fn used(&self) -> usize {
        self.max - self.sem.available_permits()
    }
}
#[derive(Clone)]
struct Budgets {
    lines: Budget,
    input: Budget,
    output: Budget,
    stderr: Budget,
}
impl Budgets {
    fn new() -> Self {
        Self {
            lines: Budget::new(INPUT_LINES),
            input: Budget::new(INPUT_BYTES),
            output: Budget::new(OUTPUT_BYTES),
            stderr: Budget::new(STDERR_BYTES),
        }
    }
}
struct PendingLine {
    data: Vec<u8>,
    _line: OwnedSemaphorePermit,
    _bytes: OwnedSemaphorePermit,
}
pub struct OutputPacket {
    item: LineItem,
    _permit: OwnedSemaphorePermit,
}
impl OutputPacket {
    pub fn item(&self) -> &LineItem {
        &self.item
    }
}
pub struct StderrPacket {
    data: Vec<u8>,
    _permit: OwnedSemaphorePermit,
}
impl StderrPacket {
    pub fn bytes(&self) -> &[u8] {
        &self.data
    }
}

/// Non-owning stop capability. Dropping a clone does not stop the child.
#[derive(Clone)]
pub struct StopHandle {
    stop: mpsc::Sender<()>,
    closed: Arc<AtomicBool>,
    completion: Completion,
}
impl StopHandle {
    pub fn request_stop(&self) {
        self.closed.store(true, Ordering::Release);
        let _ = self.stop.try_send(());
    }
    pub fn completion(&self) -> Completion {
        self.completion.clone()
    }
}
pub struct Process {
    id: u32,
    input: mpsc::Sender<PendingLine>,
    stop: mpsc::Sender<()>,
    eof: watch::Sender<bool>,
    completion: Completion,
    closed: Arc<AtomicBool>,
    budgets: Budgets,
    stdout: Option<mpsc::Receiver<OutputPacket>>,
    stderr: Option<mpsc::Receiver<StderrPacket>>,
}
impl Process {
    pub fn stop_handle(&self) -> StopHandle {
        StopHandle {
            stop: self.stop.clone(),
            closed: self.closed.clone(),
            completion: self.completion.clone(),
        }
    }
    pub fn id(&self) -> u32 {
        self.id
    }
    pub fn take_stdout(&mut self) -> Option<mpsc::Receiver<OutputPacket>> {
        self.stdout.take()
    }
    pub fn take_stderr(&mut self) -> Option<mpsc::Receiver<StderrPacket>> {
        self.stderr.take()
    }
    pub fn completion(&self) -> Completion {
        self.completion.clone()
    }
    pub async fn wait(&self) -> ExitReport {
        self.completion.wait().await
    }
    pub fn request_stop(&self) {
        self.closed.store(true, Ordering::Release);
        let _ = self.stop.try_send(());
    }
    pub async fn stop(&self) -> ExitReport {
        self.request_stop();
        self.wait().await
    }
    pub fn close_stdin(&self) {
        self.closed.store(true, Ordering::Release);
        let _ = self.eof.send(true);
    }
    pub fn buffers(&self) -> BufferUsage {
        BufferUsage {
            input_lines: self.budgets.lines.used(),
            input_bytes: self.budgets.input.used(),
            stdout_bytes: self.budgets.output.used(),
            stderr_bytes: self.budgets.stderr.used(),
        }
    }
    /// Queue acceptance, not acknowledgment by the child. Permits include the
    /// in-flight write until the entire line has reached the OS pipe.
    pub fn try_send_line(&self, line: &str) -> Result<(), SendError> {
        if self.closed.load(Ordering::Acquire) {
            return Err(SendError::Closed);
        }
        if line.as_bytes().contains(&b'\n') {
            return Err(SendError::InvalidLine);
        }
        if line.len() >= INPUT_BYTES {
            return Err(SendError::TooLarge);
        }
        let length = line.len() + 1;
        let count = self
            .budgets
            .lines
            .sem
            .clone()
            .try_acquire_owned()
            .map_err(|_| SendError::Full)?;
        let bytes = self
            .budgets
            .input
            .sem
            .clone()
            .try_acquire_many_owned(length as u32)
            .map_err(|_| SendError::Full)?;
        let mut data = Vec::with_capacity(length);
        data.extend_from_slice(line.as_bytes());
        data.push(b'\n');
        self.input
            .try_send(PendingLine {
                data,
                _line: count,
                _bytes: bytes,
            })
            .map_err(|e| match e {
                mpsc::error::TrySendError::Closed(_) => SendError::Closed,
                mpsc::error::TrySendError::Full(_) => SendError::Full,
            })
    }
}
impl Drop for Process {
    fn drop(&mut self) {
        self.request_stop();
    }
}
struct Wiring {
    input: mpsc::Receiver<PendingLine>,
    stop: mpsc::Receiver<()>,
    eof: watch::Receiver<bool>,
    exit: watch::Sender<Option<ExitReport>>,
    closed: Arc<AtomicBool>,
    budgets: Budgets,
    stdout: mpsc::Sender<OutputPacket>,
    stderr: mpsc::Sender<StderrPacket>,
}
fn channels(id: u32) -> (Process, Wiring) {
    let (input, input_rx) = mpsc::channel(INPUT_LINES);
    let (stop, stop_rx) = mpsc::channel(1);
    let (eof, eof_rx) = watch::channel(false);
    let (exit, exit_rx) = watch::channel(None);
    let (stdout, stdout_rx) = mpsc::channel(OUTPUT_LINES);
    let (stderr, stderr_rx) = mpsc::channel(64);
    let closed = Arc::new(AtomicBool::new(false));
    let budgets = Budgets::new();
    (
        Process {
            id,
            input,
            stop,
            eof,
            completion: Completion { exit: exit_rx },
            closed: closed.clone(),
            budgets: budgets.clone(),
            stdout: Some(stdout_rx),
            stderr: Some(stderr_rx),
        },
        Wiring {
            input: input_rx,
            stop: stop_rx,
            eof: eof_rx,
            exit,
            closed,
            budgets,
            stdout,
            stderr,
        },
    )
}
/// Requires a Tokio runtime with I/O and time enabled. Launches only the explicit
/// executable; the caller must perform host approval/scope/env resolution first.
pub async fn spawn(spec: LaunchSpec) -> Result<Process, StartError> {
    #[cfg(all(target_os = "linux", not(target_env = "uclibc")))]
    {
        linux::spawn(spec, None)
    }
    #[cfg(not(all(target_os = "linux", not(target_env = "uclibc"))))]
    {
        let _ = spec;
        Err(StartError::UnsupportedPlatform)
    }
}

/// Rate-controlled transport. Share one SharedInput among the host's runs.
/// Authorization/scope checks still belong to the caller, as with spawn.
pub async fn spawn_limited(spec: LaunchSpec, limits: ReadLimits) -> Result<Process, StartError> {
    #[cfg(all(target_os = "linux", not(target_env = "uclibc")))]
    {
        linux::spawn(spec, Some(limits))
    }
    #[cfg(not(all(target_os = "linux", not(target_env = "uclibc"))))]
    {
        let _ = (spec, limits);
        Err(StartError::UnsupportedPlatform)
    }
}

/// Controller-only synchronous admission point. Its caller holds the final
/// epoch/authority fence until the owned process has been registered.
#[cfg(feature = "controller")]
pub(crate) fn spawn_limited_now(
    spec: LaunchSpec,
    limits: ReadLimits,
) -> Result<Process, StartError> {
    #[cfg(all(target_os = "linux", not(target_env = "uclibc")))]
    {
        linux::spawn(spec, Some(limits))
    }
    #[cfg(not(all(target_os = "linux", not(target_env = "uclibc"))))]
    {
        let _ = (spec, limits);
        Err(StartError::UnsupportedPlatform)
    }
}
