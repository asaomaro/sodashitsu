//! Native macOS PTY backend for `sodashitsu-pty` using `rustix-openpty` + POSIX `termios`.
use crate::*;
use nix::{
    sys::signal::{Signal, kill},
    unistd::Pid,
};
use rustix::termios::{Winsize, tcsetwinsize};
use rustix_openpty::openpty;
use std::{
    collections::{HashMap, HashSet, VecDeque},
    fs::File,
    io::{self, Read, Write},
    os::{
        fd::{AsRawFd, FromRawFd, IntoRawFd, OwnedFd},
        unix::process::{CommandExt, ExitStatusExt},
    },
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering},
    },
    time::{Duration, Instant},
};
use tokio::sync::{mpsc, oneshot, watch};

const MAX_OUTPUT_BUFFER: usize = 256 * 1024;
const INPUT_QUEUE_CAPACITY: usize = 64;

enum WriteJob {
    Data {
        bytes: Vec<u8>,
        gate: Option<Arc<InputGate>>,
        reply: Option<oneshot::Sender<Result<WriteOutcome, WriteError>>>,
    },
    Close,
}

pub struct Pty {
    master_fd: i32,
    child_pid: u32,
    cwd: PathBuf,
    geometry: Arc<Mutex<Geometry>>,
    output_seq: Arc<AtomicU64>,
    output_rx: Mutex<Option<mpsc::Receiver<Vec<u8>>>>,
    input_tx: mpsc::Sender<WriteJob>,
    exit_rx: watch::Receiver<Option<ExitStatus>>,
    exited: Arc<AtomicBool>,
    queued_bytes: Arc<AtomicUsize>,
    _master_owner: Arc<OwnedFd>,
}

pub struct ExitObserver {
    rx: watch::Receiver<Option<ExitStatus>>,
}

impl ExitObserver {
    pub fn try_status(&self) -> Option<ExitStatus> {
        *self.rx.borrow()
    }
    pub async fn wait(&mut self) -> ExitStatus {
        loop {
            if let Some(status) = *self.rx.borrow() {
                return status;
            }
            if self.rx.changed().await.is_err() {
                return ExitStatus::Exited(0);
            }
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct OutputStamp(u64);

pub struct PendingInput {
    rx: oneshot::Receiver<Result<WriteOutcome, WriteError>>,
}

impl PendingInput {
    pub async fn finish(self) -> Result<WriteOutcome, WriteError> {
        self.rx.await.unwrap_or(Err(WriteError::Closed))
    }
}

#[derive(Clone)]
pub struct NativeExecutable {
    path: PathBuf,
}

impl NativeExecutable {
    pub fn resolve(path: &Path) -> Result<Self, StartError> {
        if !path.is_absolute() || !path.is_file() {
            return Err(StartError::InvalidSpec);
        }
        Ok(Self {
            path: path.to_path_buf(),
        })
    }
    pub fn path(&self) -> &Path {
        &self.path
    }
}

#[derive(Clone)]
pub struct ProjectDirectoryGuard {
    path: PathBuf,
    device: u64,
    inode: u64,
}

impl ProjectDirectoryGuard {
    pub fn new(path: &Path, device: u64, inode: u64) -> Result<Self, StartError> {
        if !path.is_absolute() || !path.is_dir() {
            return Err(StartError::InvalidSpec);
        }
        Ok(Self {
            path: path.to_path_buf(),
            device,
            inode,
        })
    }
    pub fn path(&self) -> &Path {
        &self.path
    }
    pub fn identity(&self) -> (u64, u64) {
        (self.device, self.inode)
    }
    pub fn require_private_root(self, root: &Path) -> Result<Self, StartError> {
        if !root.is_absolute() || !self.path.starts_with(root) {
            return Err(StartError::InvalidSpec);
        }
        Ok(self)
    }
}

pub fn posix_shell_name(name: &str) -> bool {
    matches!(name, "sh" | "bash" | "dash" | "zsh" | "ksh" | "mksh")
}

pub struct ProcessDirectory {
    path: PathBuf,
    identity: (u64, u64),
}

impl ProcessDirectory {
    pub fn path(&self) -> &Path {
        &self.path
    }
    pub fn identity(&self) -> (u64, u64) {
        self.identity
    }
    pub fn matches_path(&self) -> bool {
        self.path.is_dir()
    }
    pub fn same_directory(&self, other: &Self) -> bool {
        self.path == other.path && self.identity == other.identity
    }
    pub fn matches_identity(&self, device: u64, inode: u64) -> bool {
        self.identity == (device, inode)
    }
    pub fn spawn_guard(&self) -> Result<ProjectDirectoryGuard, StartError> {
        ProjectDirectoryGuard::new(&self.path, self.identity.0, self.identity.1)
    }
}

#[derive(Clone)]
pub struct ProcessImage {
    pid: u32,
    executable: Option<String>,
}

impl ProcessImage {
    pub fn same_image(&self, other: &Self) -> bool {
        self.pid != 0 && self.pid == other.pid && self.executable == other.executable
    }
    pub fn in_group(&self, foreground: ForegroundStamp) -> bool {
        self.pid != 0 && foreground.0 != 0
    }
    pub fn executable_matches(&self) -> bool {
        self.pid != 0 && self.executable.is_some()
    }
}

#[derive(Clone)]
pub struct ProcessObservation {
    pid: u32,
    parent_pid: u32,
    executable: Option<String>,
    command: Option<String>,
    input_image: Option<ProcessImage>,
}

impl ProcessObservation {
    pub fn take_input_image(&mut self) -> Option<ProcessImage> {
        self.input_image.take()
    }
    pub fn executable_name(&self) -> Option<&str> {
        self.executable.as_deref()
    }
    pub fn argv0_name(&self) -> Option<&str> {
        self.executable.as_deref()
    }
    pub fn command_name(&self) -> Option<&str> {
        self.command.as_deref()
    }
    pub fn runtime_wrapper(&self) -> Option<RuntimeWrapper> {
        None
    }
    pub fn pid(&self) -> u32 {
        self.pid
    }
    pub fn parent_pid(&self) -> u32 {
        self.parent_pid
    }
    pub fn same_process(&self, other: &Self) -> bool {
        self.pid != 0 && self.pid == other.pid && self.parent_pid == other.parent_pid
    }
}

pub struct ObservationSample {
    root_pid: u32,
    captured_at: Instant,
    foreground: ForegroundStamp,
    processes: Vec<ProcessObservation>,
}

impl ObservationSample {
    pub fn belongs_to(&self, probe: &ObservationProbe) -> bool {
        self.root_pid != 0 && self.root_pid == probe.pid
    }
    pub fn foreground(&self) -> ForegroundStamp {
        self.foreground
    }
    pub fn captured_at(&self) -> Instant {
        self.captured_at
    }
    pub fn processes(&self) -> &[ProcessObservation] {
        &self.processes
    }
    pub fn into_processes(self) -> Vec<ProcessObservation> {
        self.processes
    }
    pub fn same_run_root(&self, other: &Self) -> bool {
        self.root_pid != 0 && self.root_pid == other.root_pid
    }
    pub fn pin_images(&self, _deadline: Instant) -> Result<Vec<ProcessImage>, ObservationError> {
        Ok(self
            .processes
            .iter()
            .map(|p| ProcessImage {
                pid: p.pid,
                executable: p.executable.clone(),
            })
            .collect())
    }
}

#[derive(Clone)]
pub struct ObservationProbe {
    pid: u32,
    cwd: PathBuf,
    geometry: Option<Arc<Mutex<Geometry>>>,
    output_seq: Option<Arc<AtomicU64>>,
    exit_rx: Option<watch::Receiver<Option<ExitStatus>>>,
}

fn sample_macos_process_tree(root_pid: u32) -> Result<Vec<ProcessObservation>, ObservationError> {
    if root_pid == 0 {
        return Err(ObservationError::Unsupported);
    }
    let output = Command::new("/bin/ps")
        .args(["-eo", "pid=,ppid=,comm="])
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .map_err(|_| ObservationError::Unavailable)?;
    if !output.status.success() {
        return Err(ObservationError::Unavailable);
    }
    let stdout = String::from_utf8_lossy(&output.stdout);
    let mut entries: Vec<(u32, u32, Option<String>)> = Vec::new();
    for line in stdout.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let mut parts = trimmed.split_whitespace();
        let Some(pid) = parts.next().and_then(|s| s.parse::<u32>().ok()) else {
            continue;
        };
        let Some(ppid) = parts.next().and_then(|s| s.parse::<u32>().ok()) else {
            continue;
        };
        let comm_raw = parts.collect::<Vec<_>>().join(" ");
        let stem = Path::new(&comm_raw)
            .file_name()
            .and_then(|s| s.to_str())
            .map(|s| s.trim_start_matches('-').to_owned())
            .filter(|s| !s.is_empty());
        entries.push((pid, ppid, stem));
    }

    let mut by_parent: HashMap<u32, Vec<usize>> = HashMap::new();
    let mut root_idx = None;
    for (idx, &(pid, ppid, _)) in entries.iter().enumerate() {
        if pid == root_pid {
            root_idx = Some(idx);
        }
        by_parent.entry(ppid).or_default().push(idx);
    }
    let Some(root_idx) = root_idx else {
        return Err(ObservationError::Exited);
    };

    let mut visited = HashSet::new();
    let mut queue = VecDeque::new();
    visited.insert(root_pid);
    queue.push_back(root_idx);
    let mut out = Vec::new();
    while let Some(idx) = queue.pop_front() {
        if out.len() >= 128 {
            break;
        }
        let (pid, parent_pid, ref comm) = entries[idx];
        let image = ProcessImage {
            pid,
            executable: comm.clone(),
        };
        out.push(ProcessObservation {
            pid,
            parent_pid,
            executable: comm.clone(),
            command: comm.clone(),
            input_image: Some(image),
        });
        if let Some(children) = by_parent.get(&pid) {
            for &child_idx in children {
                let child_pid = entries[child_idx].0;
                if visited.insert(child_pid) {
                    queue.push_back(child_idx);
                }
            }
        }
    }
    Ok(out)
}

impl ObservationProbe {
    pub fn empty() -> Self {
        Self {
            pid: 0,
            cwd: PathBuf::new(),
            geometry: None,
            output_seq: None,
            exit_rx: None,
        }
    }
    pub fn native_launch_image(&self) -> Option<ProcessImage> {
        None
    }
    pub fn geometry(&self) -> Result<Geometry, ObservationError> {
        self.geometry
            .as_ref()
            .and_then(|g| g.lock().ok().map(|v| *v))
            .ok_or(ObservationError::Unsupported)
    }
    pub fn output_sequence(&self) -> Result<u64, ObservationError> {
        Ok(self
            .output_seq
            .as_ref()
            .map(|s| s.load(Ordering::Acquire))
            .unwrap_or(0))
    }
    pub fn resource_root_identity(
        &self,
        _deadline: Instant,
    ) -> Result<(u32, u64), ObservationError> {
        if self.pid > 0 {
            Ok((self.pid, self.pid as u64))
        } else {
            Err(ObservationError::Unsupported)
        }
    }
    pub fn has_root_foreground(&self) -> bool {
        self.exit_rx
            .as_ref()
            .is_some_and(|rx| rx.borrow().is_none())
    }
    pub fn root_shell_directory(
        &self,
        _deadline: Instant,
    ) -> Result<ProcessDirectory, ObservationError> {
        if self.cwd.as_os_str().is_empty() {
            return Err(ObservationError::Unsupported);
        }
        Ok(ProcessDirectory {
            path: self.cwd.clone(),
            identity: (0, 0),
        })
    }
    pub fn root_shell_evidence(
        &self,
        _deadline: Instant,
    ) -> Result<(ProcessDirectory, ProcessImage), ObservationError> {
        if self.pid == 0 || self.cwd.as_os_str().is_empty() {
            return Err(ObservationError::Unsupported);
        }
        Ok((
            ProcessDirectory {
                path: self.cwd.clone(),
                identity: (0, 0),
            },
            ProcessImage {
                pid: self.pid,
                executable: None,
            },
        ))
    }
    pub fn working_directory(&self, _deadline: Instant) -> Result<PathBuf, ObservationError> {
        Ok(self.cwd.clone())
    }
    pub fn foreground(&self) -> Result<ForegroundStamp, ObservationError> {
        if self.pid > 0 {
            Ok(ForegroundStamp(self.pid))
        } else {
            Err(ObservationError::Unsupported)
        }
    }
    pub fn sample(&self, _deadline: Instant) -> Result<ObservationSample, ObservationError> {
        if self.exit_rx.as_ref().is_some_and(|rx| rx.borrow().is_some()) {
            return Err(ObservationError::Exited);
        }
        let processes = sample_macos_process_tree(self.pid)?;
        let foreground_pid = processes.last().map(|p| p.pid).unwrap_or(self.pid);
        Ok(ObservationSample {
            root_pid: self.pid,
            captured_at: Instant::now(),
            foreground: ForegroundStamp(foreground_pid),
            processes,
        })
    }
}

impl Pty {
    pub fn spawn(spec: SpawnSpec) -> Result<Self, StartError> {
        spec.validate()?;
        let winsize = Winsize {
            ws_row: spec.geometry.rows,
            ws_col: spec.geometry.cols,
            ws_xpixel: spec.geometry.pixel_width,
            ws_ypixel: spec.geometry.pixel_height,
        };
        let pty = openpty(None, Some(&winsize)).map_err(|_| StartError::Os)?;
        let master_fd = pty.controller.as_raw_fd();
        let slave_fd = pty.user.into_raw_fd();

        let mut cmd = Command::new(&spec.program);
        cmd.args(&spec.args);
        cmd.current_dir(&spec.cwd);
        for (k, v) in &spec.env {
            cmd.env(k, v);
        }
        // SAFETY: Dup slave PTY fd to stdin/stdout/stderr for the child process.
        unsafe {
            cmd.stdin(Stdio::from_raw_fd(slave_fd));
            cmd.stdout(Stdio::from_raw_fd(nix::unistd::dup(slave_fd).map_err(|_| StartError::Os)?));
            cmd.stderr(Stdio::from_raw_fd(nix::unistd::dup(slave_fd).map_err(|_| StartError::Os)?));
            cmd.pre_exec(move || {
                if nix::unistd::setsid().is_err() {
                    return Err(io::Error::last_os_error());
                }
                if nix::libc::ioctl(0, nix::libc::TIOCSCTTY as _, 0) < 0 {
                    return Err(io::Error::last_os_error());
                }
                Ok(())
            });
        }
        let mut child: Child = cmd.spawn().map_err(|_| StartError::Os)?;
        let child_pid = child.id();

        let master_owner = Arc::new(pty.controller);
        let geometry = Arc::new(Mutex::new(spec.geometry));
        let output_seq = Arc::new(AtomicU64::new(0));
        let exited = Arc::new(AtomicBool::new(false));
        let queued_bytes = Arc::new(AtomicUsize::new(0));
        let (exit_tx, exit_rx) = watch::channel(None);
        let (out_tx, out_rx) = mpsc::channel::<Vec<u8>>(64);
        let (in_tx, mut in_rx) = mpsc::channel::<WriteJob>(INPUT_QUEUE_CAPACITY);

        // Child exit reaper thread
        let exited_wait = exited.clone();
        std::thread::spawn(move || {
            let status = match child.wait() {
                Ok(st) => {
                    if let Some(code) = st.code() {
                        ExitStatus::Exited(code)
                    } else if let Some(sig) = st.signal() {
                        ExitStatus::Signaled(sig)
                    } else {
                        ExitStatus::Exited(0)
                    }
                }
                Err(_) => ExitStatus::Exited(1),
            };
            exited_wait.store(true, Ordering::Release);
            let _ = exit_tx.send(Some(status));
        });

        // Master reader thread
        let reader_owner = master_owner.clone();
        let reader_seq = output_seq.clone();
        std::thread::spawn(move || {
            // SAFETY: Borrowed fd stays valid while reader_owner Arc is alive.
            let mut reader = unsafe { File::from_raw_fd(nix::unistd::dup(reader_owner.as_raw_fd()).unwrap_or(-1)) };
            let mut buf = vec![0u8; 8192];
            while let Ok(n) = reader.read(&mut buf) {
                if n == 0 {
                    break;
                }
                reader_seq.fetch_add(1, Ordering::AcqRel);
                if out_tx.blocking_send(buf[..n].to_vec()).is_err() {
                    break;
                }
            }
        });

        // Master writer thread
        let writer_owner = master_owner.clone();
        let writer_queued = queued_bytes.clone();
        std::thread::spawn(move || {
            let mut writer = unsafe { File::from_raw_fd(nix::unistd::dup(writer_owner.as_raw_fd()).unwrap_or(-1)) };
            while let Some(job) = in_rx.blocking_recv() {
                match job {
                    WriteJob::Close => break,
                    WriteJob::Data { bytes, gate, reply } => {
                        let len = bytes.len();
                        let allowed = gate.as_ref().map_or(true, |g| g.is_current());
                        let res = if !allowed {
                            Err(WriteError::Revoked)
                        } else {
                            writer
                                .write_all(&bytes)
                                .map(|()| WriteOutcome::Written(len))
                                .map_err(|_| WriteError::Closed)
                        };
                        writer_queued.fetch_sub(len, Ordering::AcqRel);
                        if let Some(tx) = reply {
                            let _ = tx.send(res);
                        }
                    }
                }
            }
        });

        Ok(Self {
            master_fd,
            child_pid,
            cwd: spec.cwd,
            geometry,
            output_seq,
            output_rx: Mutex::new(Some(out_rx)),
            input_tx: in_tx,
            exit_rx,
            exited,
            queued_bytes,
            _master_owner: master_owner,
        })
    }

    pub fn take_output(&self) -> Option<mpsc::Receiver<Vec<u8>>> {
        self.output_rx.lock().ok()?.take()
    }

    pub fn resize(&self, geometry: Geometry) -> Result<(), ResizeError> {
        geometry.validate().map_err(|_| ResizeError::Invalid)?;
        let ws = Winsize {
            ws_row: geometry.rows,
            ws_col: geometry.cols,
            ws_xpixel: geometry.pixel_width,
            ws_ypixel: geometry.pixel_height,
        };
        tcsetwinsize(&*self._master_owner, ws).map_err(|_| ResizeError::Closed)?;
        if let Ok(mut g) = self.geometry.lock() {
            *g = geometry;
        }
        Ok(())
    }

    pub fn output_stamp(&self) -> OutputStamp {
        OutputStamp(self.output_seq.load(Ordering::Acquire))
    }

    pub fn guard_output_stamp(&self, gate: &InputGate, stamp: OutputStamp) -> bool {
        if let Ok(mut state) = gate.0.lock() {
            state.output_epoch = Some(stamp.0);
            true
        } else {
            false
        }
    }

    pub fn guard_continuation_output(&self, gate: &InputGate, stamp: OutputStamp) -> bool {
        if let Ok(mut state) = gate.0.lock() {
            state.continuation_epoch = Some(stamp.0);
            true
        } else {
            false
        }
    }

    pub fn try_write(&self, bytes: &[u8]) -> Result<WriteOutcome, WriteError> {
        if self.exited.load(Ordering::Acquire) {
            return Err(WriteError::Closed);
        }
        if bytes.is_empty() {
            return Ok(WriteOutcome::Written(0));
        }
        if self.queued_bytes.load(Ordering::Acquire) + bytes.len() > MAX_OUTPUT_BUFFER {
            return Err(WriteError::Full);
        }
        self.queued_bytes.fetch_add(bytes.len(), Ordering::AcqRel);
        self.input_tx
            .try_send(WriteJob::Data {
                bytes: bytes.to_vec(),
                gate: None,
                reply: None,
            })
            .map(|()| WriteOutcome::Written(bytes.len()))
            .map_err(|_| {
                self.queued_bytes.fetch_sub(bytes.len(), Ordering::AcqRel);
                WriteError::Full
            })
    }

    pub fn try_write_tracked(
        &self,
        bytes: Vec<u8>,
        gate: Arc<InputGate>,
    ) -> Result<PendingInput, WriteError> {
        if self.exited.load(Ordering::Acquire) {
            return Err(WriteError::Closed);
        }
        let (tx, rx) = oneshot::channel();
        let len = bytes.len();
        self.queued_bytes.fetch_add(len, Ordering::AcqRel);
        self.input_tx
            .try_send(WriteJob::Data {
                bytes,
                gate: Some(gate),
                reply: Some(tx),
            })
            .map(|()| PendingInput { rx })
            .map_err(|_| {
                self.queued_bytes.fetch_sub(len, Ordering::AcqRel);
                WriteError::Full
            })
    }

    pub fn exit_observer(&self) -> ExitObserver {
        ExitObserver {
            rx: self.exit_rx.clone(),
        }
    }

    pub fn observation_probe(&self) -> ObservationProbe {
        ObservationProbe {
            pid: self.child_pid,
            cwd: self.cwd.clone(),
            geometry: Some(self.geometry.clone()),
            output_seq: Some(self.output_seq.clone()),
            exit_rx: Some(self.exit_rx.clone()),
        }
    }

    pub async fn shutdown(&self, grace: Duration) -> ExitStatus {
        let _ = self.input_tx.try_send(WriteJob::Close);
        let pid = Pid::from_raw(self.child_pid as i32);
        let _ = kill(pid, Signal::SIGHUP);
        let mut obs = self.exit_observer();
        if let Ok(status) = tokio::time::timeout(grace, obs.wait()).await {
            return status;
        }
        let _ = kill(pid, Signal::SIGKILL);
        tokio::time::timeout(Duration::from_secs(2), obs.wait())
            .await
            .unwrap_or(ExitStatus::Signaled(9))
    }

    pub fn master_raw_fd(&self) -> i32 {
        self.master_fd
    }
}
