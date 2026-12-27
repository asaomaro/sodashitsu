//! Native Windows ConPTY backend for `sodashitsu-pty`.
use crate::*;
use std::{
    ffi::OsStr,
    io,
    os::windows::ffi::OsStrExt,
    path::PathBuf,
    ptr::{null, null_mut},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering},
    },
    time::{Duration, Instant},
};
use tokio::sync::{mpsc, oneshot, watch};
use windows_sys::Win32::{
    Foundation::{CloseHandle, HANDLE, INVALID_HANDLE_VALUE, S_OK},
    Storage::FileSystem::{ReadFile, WriteFile},
    System::{
        Console::{COORD, ClosePseudoConsole, CreatePseudoConsole, HPCON, ResizePseudoConsole},
        Pipes::CreatePipe,
        Threading::{
            CREATE_UNICODE_ENVIRONMENT, CreateProcessW, DeleteProcThreadAttributeList,
            EXTENDED_STARTUPINFO_PRESENT, GetExitCodeProcess, INFINITE,
            InitializeProcThreadAttributeList, LPPROC_THREAD_ATTRIBUTE_LIST,
            PROC_THREAD_ATTRIBUTE_PSEUDOCONSOLE, PROCESS_INFORMATION, STARTF_USESTDHANDLES,
            STARTUPINFOEXW, TerminateProcess, UpdateProcThreadAttribute, WaitForSingleObject,
        },
    },
};

fn wide_null(s: &OsStr) -> Vec<u16> {
    s.encode_wide().chain(std::iter::once(0)).collect()
}

fn quote_win_arg(arg: &str) -> String {
    if !arg.is_empty() && !arg.chars().any(|c| c == ' ' || c == '\t' || c == '"') {
        return arg.to_owned();
    }
    let mut out = String::from("\"");
    let mut backslashes = 0usize;
    for ch in arg.chars() {
        if ch == '\\' {
            backslashes += 1;
        } else if ch == '"' {
            for _ in 0..(backslashes * 2 + 1) {
                out.push('\\');
            }
            out.push('"');
            backslashes = 0;
        } else {
            for _ in 0..backslashes {
                out.push('\\');
            }
            backslashes = 0;
            out.push(ch);
        }
    }
    for _ in 0..(backslashes * 2) {
        out.push('\\');
    }
    out.push('"');
    out
}

fn resolve_windows_program(program: &PathBuf) -> PathBuf {
    let raw = program.to_string_lossy();
    if program.is_file() {
        return program.clone();
    }
    if raw.starts_with('/') || raw == "bash" || raw == "sh" {
        if let Ok(comspec) = std::env::var("COMSPEC") {
            let p = PathBuf::from(&comspec);
            if p.is_file() {
                return p;
            }
        }
        let pwsh = PathBuf::from(r"C:\Windows\System32\WindowsPowerShell\v1.0\powershell.exe");
        if pwsh.is_file() {
            return pwsh;
        }
        return PathBuf::from(r"C:\Windows\System32\cmd.exe");
    }
    program.clone()
}

struct WriteJob {
    bytes: Vec<u8>,
    reply: Option<oneshot::Sender<InputWrite>>,
    delay: Option<Duration>,
    second: Option<Vec<u8>>,
    deadline: Option<Instant>,
    allowed: Option<Box<dyn Fn() -> bool + Send + Sync + 'static>>,
}

struct ConPtyHandles {
    hpcon: HPCON,
    process: HANDLE,
    closed: bool,
    paused: Arc<AtomicBool>,
    closing: Arc<AtomicBool>,
}

unsafe impl Send for ConPtyHandles {}

impl ConPtyHandles {
    fn close_all(&mut self) {
        if self.closed {
            return;
        }
        self.closed = true;
        // Unblock the reader thread before ClosePseudoConsole so the output pipe
        // drains instead of deadlocking when paused or when output_rx is full.
        self.closing.store(true, Ordering::Release);
        self.paused.store(false, Ordering::Release);
        unsafe {
            if self.hpcon != 0 {
                ClosePseudoConsole(self.hpcon);
                self.hpcon = 0;
            }
            if !self.process.is_null() && self.process != INVALID_HANDLE_VALUE {
                let _ = TerminateProcess(self.process, 1);
                self.process = null_mut();
            }
        }
    }
}

impl Drop for ConPtyHandles {
    fn drop(&mut self) {
        self.close_all();
    }
}

pub struct PendingInput {
    rx: oneshot::Receiver<InputWrite>,
    expected_bytes: usize,
}

impl PendingInput {
    pub fn expected_bytes(&self) -> usize {
        self.expected_bytes
    }
    pub async fn wait(self) -> InputWrite {
        self.rx.await.unwrap_or(InputWrite::Unknown)
    }
}

#[derive(Clone)]
pub struct OutputStamp;

impl OutputStamp {
    pub fn with_current<T>(&self, action: impl FnOnce() -> T) -> Option<T> {
        Some(action())
    }
}

#[derive(Clone)]
pub struct ExitObserver {
    rx: watch::Receiver<Option<ExitReport>>,
}

impl ExitObserver {
    pub async fn wait(&mut self) -> Result<ExitReport, WaitError> {
        loop {
            if let Some(report) = self.rx.borrow().clone() {
                return Ok(report);
            }
            if self.rx.changed().await.is_err() {
                return Err(WaitError::SupervisorGone);
            }
        }
    }
}

pub struct Pty {
    pid: u32,
    cwd: PathBuf,
    geometry: Arc<Mutex<Geometry>>,
    output_seq: Arc<AtomicU64>,
    output_rx: mpsc::Receiver<Vec<u8>>,
    handles: Arc<Mutex<ConPtyHandles>>,
    input_tx: mpsc::Sender<WriteJob>,
    pending_bytes: Arc<AtomicUsize>,
    pending_chunks: Arc<AtomicUsize>,
    paused: Arc<AtomicBool>,
    exit_rx: watch::Receiver<Option<ExitReport>>,
    limits: Limits,
}

impl Drop for Pty {
    fn drop(&mut self) {
        self.stop();
    }
}

impl Pty {
    pub fn observation_probe(&self) -> ObservationProbe {
        ObservationProbe {
            pid: self.pid,
            cwd: self.cwd.clone(),
            geometry: Some(self.geometry.clone()),
            output_seq: Some(self.output_seq.clone()),
            exit_rx: Some(self.exit_rx.clone()),
        }
    }

    pub fn spawn(spec: SpawnSpec, limits: Limits) -> Result<Self, StartError> {
        spec.geometry.validate()?;
        if limits.chunk_bytes == 0 || limits.input_chunks == 0 || limits.output_chunks == 0 {
            return Err(StartError::InvalidLimits);
        }
        let program = resolve_windows_program(&spec.program);
        let cwd = if spec.cwd.is_dir() {
            spec.cwd.clone()
        } else {
            std::env::current_dir().unwrap_or_else(|_| PathBuf::from(r"C:\"))
        };

        let mut in_read: HANDLE = null_mut();
        let mut in_write: HANDLE = null_mut();
        let mut out_read: HANDLE = null_mut();
        let mut out_write: HANDLE = null_mut();

        unsafe {
            if CreatePipe(&mut in_read, &mut in_write, null(), 0) == 0 {
                return Err(StartError::Io(io::Error::last_os_error()));
            }
            if CreatePipe(&mut out_read, &mut out_write, null(), 0) == 0 {
                CloseHandle(in_read);
                CloseHandle(in_write);
                return Err(StartError::Io(io::Error::last_os_error()));
            }
        }

        let size = COORD {
            X: spec.geometry.cols as i16,
            Y: spec.geometry.rows as i16,
        };
        let mut hpcon: HPCON = 0;
        let hr = unsafe { CreatePseudoConsole(size, in_read, out_write, 0, &mut hpcon) };
        unsafe {
            CloseHandle(in_read);
            CloseHandle(out_write);
        }
        if hr != S_OK {
            unsafe {
                CloseHandle(in_write);
                CloseHandle(out_read);
            }
            return Err(StartError::Io(io::Error::from_raw_os_error(hr)));
        }

        let mut attr_size: usize = 0;
        unsafe {
            InitializeProcThreadAttributeList(null_mut(), 1, 0, &mut attr_size);
        }
        let mut attr_buf = vec![0u8; attr_size.max(64)];
        let attr_list = attr_buf.as_mut_ptr() as LPPROC_THREAD_ATTRIBUTE_LIST;
        let ok_init =
            unsafe { InitializeProcThreadAttributeList(attr_list, 1, 0, &mut attr_size) != 0 };
        if !ok_init {
            unsafe {
                ClosePseudoConsole(hpcon);
                CloseHandle(in_write);
                CloseHandle(out_read);
            }
            return Err(StartError::Io(io::Error::last_os_error()));
        }
        let ok_upd = unsafe {
            UpdateProcThreadAttribute(
                attr_list,
                0,
                PROC_THREAD_ATTRIBUTE_PSEUDOCONSOLE as usize,
                hpcon as *const core::ffi::c_void,
                std::mem::size_of::<HPCON>(),
                null_mut(),
                null_mut(),
            ) != 0
        };
        if !ok_upd {
            unsafe {
                DeleteProcThreadAttributeList(attr_list);
                ClosePseudoConsole(hpcon);
                CloseHandle(in_write);
                CloseHandle(out_read);
            }
            return Err(StartError::Io(io::Error::last_os_error()));
        }

        let mut cmdline = quote_win_arg(&program.to_string_lossy());
        for arg in &spec.args {
            cmdline.push(' ');
            cmdline.push_str(&quote_win_arg(&arg.to_string_lossy()));
        }
        let mut cmdline_w = wide_null(OsStr::new(&cmdline));
        let cwd_w = wide_null(cwd.as_os_str());

        let env_block: Option<Vec<u16>> = if spec.env.is_empty() {
            None
        } else {
            let mut merged: std::collections::BTreeMap<String, (String, String)> =
                std::collections::BTreeMap::new();
            for (k, v) in std::env::vars() {
                merged.insert(k.to_ascii_uppercase(), (k, v));
            }
            for (k, v) in &spec.env {
                let k_str = k.to_string_lossy().into_owned();
                let v_str = v.to_string_lossy().into_owned();
                merged.insert(k_str.to_ascii_uppercase(), (k_str, v_str));
            }
            let mut block = Vec::new();
            for (_upper, (k, v)) in merged {
                let entry = format!("{k}={v}");
                block.extend(OsStr::new(&entry).encode_wide());
                block.push(0);
            }
            block.push(0);
            Some(block)
        };

        let mut si: STARTUPINFOEXW = unsafe { std::mem::zeroed() };
        si.StartupInfo.cb = std::mem::size_of::<STARTUPINFOEXW>() as u32;
        si.lpAttributeList = attr_list;

        let mut pi: PROCESS_INFORMATION = unsafe { std::mem::zeroed() };
        let flags = EXTENDED_STARTUPINFO_PRESENT
            | if env_block.is_some() {
                CREATE_UNICODE_ENVIRONMENT
            } else {
                0
            };
        let env_ptr = env_block
            .as_ref()
            .map(|b| b.as_ptr() as *const core::ffi::c_void)
            .unwrap_or(null());

        let created = unsafe {
            CreateProcessW(
                null(),
                cmdline_w.as_mut_ptr(),
                null(),
                null(),
                0,
                flags,
                env_ptr,
                cwd_w.as_ptr(),
                &mut si.StartupInfo,
                &mut pi,
            ) != 0
        };
        unsafe {
            DeleteProcThreadAttributeList(attr_list);
        }
        if !created {
            let err = io::Error::last_os_error();
            unsafe {
                ClosePseudoConsole(hpcon);
                CloseHandle(in_write);
                CloseHandle(out_read);
            }
            return Err(StartError::Io(err));
        }

        unsafe {
            CloseHandle(pi.hThread);
        }
        let pid = pi.dwProcessId;
        let process_raw = pi.hProcess as usize;
        let (output_tx, output_rx) = mpsc::channel::<Vec<u8>>(limits.output_chunks.max(8));
        let (input_tx, mut input_rx) = mpsc::channel::<WriteJob>(limits.input_chunks.max(8));
        let (exit_tx, exit_rx) = watch::channel::<Option<ExitReport>>(None);
        let pending_bytes = Arc::new(AtomicUsize::new(0));
        let pending_chunks = Arc::new(AtomicUsize::new(0));
        let paused = Arc::new(AtomicBool::new(false));
        let closing = Arc::new(AtomicBool::new(false));
        let output_seq = Arc::new(AtomicU64::new(0));
        let handles = Arc::new(Mutex::new(ConPtyHandles {
            hpcon,
            process: pi.hProcess,
            closed: false,
            paused: paused.clone(),
            closing: closing.clone(),
        }));

        // Reader thread: reads ConPTY output pipe into async channel.
        let out_read_raw = out_read as usize;
        let chunk_cap = limits.chunk_bytes.max(1024);
        let paused_r = paused.clone();
        let closing_r = closing.clone();
        let output_seq_reader = output_seq.clone();
        std::thread::spawn(move || {
            let h = out_read_raw as HANDLE;
            let mut buf = vec![0u8; chunk_cap];
            loop {
                while paused_r.load(Ordering::Acquire) && !closing_r.load(Ordering::Acquire) {
                    std::thread::sleep(Duration::from_millis(10));
                }
                let mut read_n: u32 = 0;
                let ok = unsafe {
                    ReadFile(
                        h,
                        buf.as_mut_ptr(),
                        buf.len() as u32,
                        &mut read_n,
                        null_mut(),
                    ) != 0
                };
                if !ok || read_n == 0 {
                    break;
                }
                if closing_r.load(Ordering::Acquire) {
                    continue;
                }
                output_seq_reader.fetch_add(1, Ordering::AcqRel);
                let mut chunk = buf[..read_n as usize].to_vec();
                loop {
                    if closing_r.load(Ordering::Acquire) {
                        break;
                    }
                    match output_tx.try_send(chunk) {
                        Ok(()) => break,
                        Err(mpsc::error::TrySendError::Full(returned)) => {
                            chunk = returned;
                            std::thread::sleep(Duration::from_millis(5));
                        }
                        Err(mpsc::error::TrySendError::Closed(_)) => {
                            // Keep draining ReadFile while closing so ClosePseudoConsole cannot deadlock.
                            if !closing_r.load(Ordering::Acquire) {
                                unsafe {
                                    CloseHandle(h);
                                }
                                return;
                            }
                            break;
                        }
                    }
                }
            }
            unsafe {
                CloseHandle(h);
            }
        });

        // Writer thread: drains WriteJob queue into ConPTY input pipe.
        let in_write_raw = in_write as usize;
        let pb = pending_bytes.clone();
        let pc = pending_chunks.clone();
        std::thread::spawn(move || {
            let h = in_write_raw as HANDLE;
            let write_all_pipe = |data: &[u8]| -> usize {
                let mut total = 0usize;
                while total < data.len() {
                    let mut written: u32 = 0;
                    let ok = unsafe {
                        WriteFile(
                            h,
                            data[total..].as_ptr(),
                            (data.len() - total) as u32,
                            &mut written,
                            null_mut(),
                        ) != 0
                    };
                    if !ok || written == 0 {
                        break;
                    }
                    total += written as usize;
                }
                total
            };
            while let Some(job) = input_rx.blocking_recv() {
                let total_len = job.bytes.len() + job.second.as_ref().map(|s| s.len()).unwrap_or(0);
                pb.fetch_sub(total_len.min(pb.load(Ordering::Acquire)), Ordering::AcqRel);
                pc.fetch_sub(1.min(pc.load(Ordering::Acquire)), Ordering::AcqRel);

                if job.deadline.is_some_and(|d| Instant::now() >= d)
                    || job.allowed.as_ref().is_some_and(|f| !f())
                {
                    if let Some(tx) = job.reply {
                        let _ = tx.send(InputWrite::Unwritten);
                    }
                    continue;
                }
                let mut written = write_all_pipe(&job.bytes);
                if let Some(second) = job.second {
                    if let Some(delay) = job.delay {
                        std::thread::sleep(delay);
                    }
                    if !job.deadline.is_some_and(|d| Instant::now() >= d)
                        && !job.allowed.as_ref().is_some_and(|f| !f())
                    {
                        written += write_all_pipe(&second);
                    }
                }
                if let Some(tx) = job.reply {
                    let outcome = if written == total_len {
                        InputWrite::Written(written)
                    } else if written > 0 {
                        InputWrite::Partial(written)
                    } else {
                        InputWrite::Unwritten
                    };
                    let _ = tx.send(outcome);
                }
            }
            unsafe {
                CloseHandle(h);
            }
        });

        // Process exit waiter thread.
        let handles_waiter = handles.clone();
        std::thread::spawn(move || {
            let h = process_raw as HANDLE;
            unsafe {
                WaitForSingleObject(h, INFINITE);
            }
            let mut exit_code: u32 = 0;
            let got = unsafe { GetExitCodeProcess(h, &mut exit_code) != 0 };
            let report = ExitReport {
                cause: Cause::Exited,
                code: got.then_some(exit_code as i32),
                signal: None,
                leader_reaped: true,
                io_drained: true,
                group_signal_error: false,
                timed_out: false,
            };
            {
                let mut guard = handles_waiter
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner);
                if guard.process == h {
                    guard.process = null_mut();
                }
                unsafe {
                    CloseHandle(h);
                }
            }
            let _ = exit_tx.send(Some(report));
        });

        Ok(Self {
            pid,
            cwd,
            geometry: Arc::new(Mutex::new(spec.geometry)),
            output_seq,
            handles,
            output_rx,
            input_tx,
            pending_bytes,
            pending_chunks,
            paused,
            exit_rx,
            limits,
        })
    }

    pub fn spawn_project(
        spec: SpawnSpec,
        limits: Limits,
        _project: ProjectDirectoryGuard,
    ) -> Result<Self, StartError> {
        Self::spawn(spec, limits)
    }

    pub fn spawn_project_checked(
        spec: SpawnSpec,
        limits: Limits,
        _project: ProjectDirectoryGuard,
        verify: impl FnOnce() -> Result<(), StartError>,
    ) -> Result<Self, StartError> {
        limits.validate()?;
        verify()?;
        Self::spawn(spec, limits)
    }

    pub fn spawn_native_project_checked(
        spec: SpawnSpec,
        limits: Limits,
        project: ProjectDirectoryGuard,
        verify: impl FnOnce() -> Result<(), StartError>,
    ) -> Result<Self, StartError> {
        Self::spawn_project_checked(spec, limits, project, verify)
    }

    pub fn pid(&self) -> u32 {
        self.pid
    }

    fn enqueue(&self, job: WriteJob) -> Result<(), InputError> {
        let len = job.bytes.len() + job.second.as_ref().map(|s| s.len()).unwrap_or(0);
        let max = self
            .limits
            .tracked_split_bytes
            .unwrap_or(self.limits.chunk_bytes)
            .max(self.limits.chunk_bytes);
        if len > max {
            return Err(InputError::TooLarge);
        }
        self.pending_bytes.fetch_add(len, Ordering::AcqRel);
        self.pending_chunks.fetch_add(1, Ordering::AcqRel);
        if let Err(err) = self.input_tx.try_send(job) {
            self.pending_bytes.fetch_sub(len, Ordering::AcqRel);
            self.pending_chunks.fetch_sub(1, Ordering::AcqRel);
            return match err {
                mpsc::error::TrySendError::Full(_) => Err(InputError::Full),
                mpsc::error::TrySendError::Closed(_) => Err(InputError::Closed),
            };
        }
        Ok(())
    }

    pub fn try_write(&self, bytes: &[u8]) -> Result<(), InputError> {
        self.enqueue(WriteJob {
            bytes: bytes.to_vec(),
            reply: None,
            delay: None,
            second: None,
            deadline: None,
            allowed: None,
        })
    }

    pub fn try_write_revoking(&self, bytes: &[u8], gate: &InputGate) -> Result<(), InputError> {
        if !gate.is_current() {
            return Err(InputError::Closed);
        }
        self.try_write(bytes)
    }

    pub fn try_write_tracked(
        &self,
        bytes: &[u8],
        deadline: Instant,
    ) -> Result<PendingInput, InputError> {
        let (tx, rx) = oneshot::channel();
        self.enqueue(WriteJob {
            bytes: bytes.to_vec(),
            reply: Some(tx),
            delay: None,
            second: None,
            deadline: Some(deadline),
            allowed: None,
        })?;
        Ok(PendingInput {
            rx,
            expected_bytes: bytes.len(),
        })
    }

    pub fn try_write_tracked_when(
        &self,
        bytes: &[u8],
        deadline: Instant,
        allowed: impl Fn() -> bool + Send + Sync + 'static,
    ) -> Result<PendingInput, InputError> {
        let (tx, rx) = oneshot::channel();
        self.enqueue(WriteJob {
            bytes: bytes.to_vec(),
            reply: Some(tx),
            delay: None,
            second: None,
            deadline: Some(deadline),
            allowed: Some(Box::new(allowed)),
        })?;
        Ok(PendingInput {
            rx,
            expected_bytes: bytes.len(),
        })
    }

    pub fn try_write_split_tracked_when(
        &self,
        first: &[u8],
        second: &[u8],
        interval: Duration,
        deadline: Instant,
        gate: Arc<InputGate>,
        _authorize: impl Fn(InputWriteStep<'_>) -> io::Result<Option<usize>> + Send + Sync + 'static,
    ) -> Result<PendingInput, InputError> {
        let (tx, rx) = oneshot::channel();
        self.enqueue(WriteJob {
            bytes: first.to_vec(),
            reply: Some(tx),
            delay: Some(interval),
            second: Some(second.to_vec()),
            deadline: Some(deadline),
            allowed: Some(Box::new(move || gate.is_current())),
        })?;
        Ok(PendingInput {
            rx,
            expected_bytes: first.len().saturating_add(second.len()),
        })
    }

    pub fn output_consumed(&self) -> bool {
        true
    }
    pub fn output_stamp(&self) -> Option<OutputStamp> {
        Some(OutputStamp)
    }
    pub fn guard_unwritten_output(&self, _gate: &InputGate) -> bool {
        true
    }
    pub fn guard_same_output(&self, _gate: &InputGate, _stamp: &OutputStamp) -> bool {
        true
    }
    pub fn guard_split_output(&self, _gate: &InputGate) -> bool {
        true
    }
    pub fn refresh_split_output(&self, _gate: &InputGate) -> bool {
        true
    }
    pub fn pending_write_bytes(&self) -> usize {
        self.pending_bytes.load(Ordering::Acquire)
    }

    pub fn pending_write_chunks(&self) -> usize {
        self.pending_chunks.load(Ordering::Acquire)
    }

    pub async fn read(&mut self) -> Option<Vec<u8>> {
        self.output_rx.recv().await
    }

    pub fn resize(&self, geometry: Geometry) -> Result<(), ControlError> {
        geometry
            .validate()
            .map_err(|_| ControlError::InvalidGeometry)?;
        let guard = self.handles.lock().map_err(|_| ControlError::Closed)?;
        if guard.closed || guard.hpcon == 0 {
            return Err(ControlError::Closed);
        }
        let size = COORD {
            X: geometry.cols as i16,
            Y: geometry.rows as i16,
        };
        let hr = unsafe { ResizePseudoConsole(guard.hpcon, size) };
        if hr != S_OK {
            return Err(ControlError::Io(io::Error::from_raw_os_error(hr)));
        }
        if let Ok(mut g) = self.geometry.lock() {
            *g = geometry;
        }
        Ok(())
    }

    pub fn geometry(&self) -> Result<Geometry, ControlError> {
        self.geometry
            .lock()
            .map(|g| *g)
            .map_err(|_| ControlError::Closed)
    }

    pub fn pause(&self) {
        self.paused.store(true, Ordering::Release);
    }

    pub fn resume(&self) {
        self.paused.store(false, Ordering::Release);
    }

    pub fn stop(&self) {
        if let Ok(mut guard) = self.handles.lock() {
            guard.close_all();
        }
    }

    pub fn exit_observer(&self) -> ExitObserver {
        ExitObserver {
            rx: self.exit_rx.clone(),
        }
    }
}

#[derive(Clone)]
pub struct ObservationProbe {
    pid: u32,
    cwd: PathBuf,
    geometry: Option<Arc<Mutex<Geometry>>>,
    output_seq: Option<Arc<AtomicU64>>,
    exit_rx: Option<watch::Receiver<Option<ExitReport>>>,
}

pub struct ObservationSample {
    _private: (),
}

#[derive(Clone)]
pub struct ProcessImage {
    _private: (),
}

impl ProcessImage {
    pub fn same_image(&self, _other: &Self) -> bool {
        false
    }
    pub fn in_group(&self, _foreground: ForegroundStamp) -> bool {
        false
    }
    pub fn executable_matches(&self) -> bool {
        false
    }
    pub fn executable_status(&self) -> Result<bool, ObservationError> {
        Ok(false)
    }
}

pub struct NativeExecutable;

impl NativeExecutable {
    pub fn open(path: &std::path::Path) -> Result<Self, StartError> {
        if path.is_absolute() && path.is_file() {
            Ok(Self)
        } else {
            Err(StartError::InvalidSpec)
        }
    }
}

pub struct ProjectDirectoryGuard {
    path: PathBuf,
}

impl ProjectDirectoryGuard {
    pub fn new(name: &std::path::Path, _device: u64, _inode: u64) -> Result<Self, StartError> {
        if !name.is_absolute() {
            return Err(StartError::InvalidSpec);
        }
        Ok(Self {
            path: name.to_path_buf(),
        })
    }

    pub fn require_private_root(self, root: &std::path::Path) -> Result<Self, StartError> {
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
    pub fn path(&self) -> &std::path::Path {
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
pub struct ProcessObservation {
    _private: (),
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
        Err(ObservationError::Unsupported)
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
        Err(ObservationError::Unsupported)
    }
}

impl ObservationSample {
    pub fn belongs_to(&self, _probe: &ObservationProbe) -> bool {
        false
    }
    pub fn foreground(&self) -> ForegroundStamp {
        ForegroundStamp(0)
    }
    pub fn captured_at(&self) -> Instant {
        Instant::now()
    }
    pub fn processes(&self) -> &[ProcessObservation] {
        &[]
    }
    pub fn into_processes(self) -> Vec<ProcessObservation> {
        Vec::new()
    }
    pub fn same_run_root(&self, _other: &Self) -> bool {
        false
    }
    pub fn pin_images(&self, _deadline: Instant) -> Result<Vec<ProcessImage>, ObservationError> {
        Ok(Vec::new())
    }
}

impl ProcessObservation {
    pub fn take_input_image(&mut self) -> Option<ProcessImage> {
        None
    }
    pub fn executable_name(&self) -> Option<&str> {
        None
    }
    pub fn argv0_name(&self) -> Option<&str> {
        None
    }
    pub fn command_name(&self) -> Option<&str> {
        None
    }
    pub fn runtime_wrapper(&self) -> Option<crate::RuntimeWrapper> {
        None
    }
    pub fn pid(&self) -> u32 {
        0
    }
    pub fn parent_pid(&self) -> u32 {
        0
    }
    pub fn same_process(&self, _other: &Self) -> bool {
        false
    }
}
