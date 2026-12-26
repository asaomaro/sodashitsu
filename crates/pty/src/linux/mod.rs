mod io;
pub(crate) mod observation;
mod owned;
mod supervisor;

#[cfg(test)]
pub(super) static SERIAL: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

use crate::*;
use io::{Counters, InputPacket, TrackedInput, WriteAuthorization};
use owned::Master;
pub use owned::{ProjectDirectoryGuard, ReadyFd};
use std::sync::{
    Arc, Mutex, Weak,
    atomic::{AtomicBool, Ordering},
};
use tokio::sync::{mpsc, oneshot, watch};

/// A single-consumer output stream. Stop requests never enter the data queues.
pub(super) type SharedMaster = Arc<Mutex<Option<Arc<Master>>>>;

pub struct Pty {
    pid: u32,
    master: SharedMaster,
    input: mpsc::Sender<InputPacket>,
    output: mpsc::Receiver<Vec<u8>>,
    consumed_output: u64,
    pause: watch::Sender<bool>,
    paused_ack: watch::Receiver<bool>,
    stop: watch::Sender<bool>,
    observer: ExitObserver,
    counters: Arc<Counters>,
    closed: Arc<AtomicBool>,
    chunk_bytes: usize,
    tracked_split_bytes: usize,
    observation_root: Arc<std::sync::OnceLock<Arc<observation::proc::Root>>>,
    native_launch_image: Option<ProcessImage>,
}

/// An execve-inheritable duplicate of a PTY master descriptor for live handoff.
/// Dropping this value closes the duplicate descriptor without disturbing the PTY.
pub struct HandoffFd {
    fd: std::os::fd::OwnedFd,
    pid: u32,
    geometry: Geometry,
}

impl HandoffFd {
    pub fn raw_fd(&self) -> std::os::fd::RawFd {
        use std::os::fd::AsRawFd;
        self.fd.as_raw_fd()
    }

    pub fn pid(&self) -> u32 {
        self.pid
    }

    pub fn geometry(&self) -> Geometry {
        self.geometry
    }
}

/// A directly executable ELF candidate held open before the child is created.
pub struct NativeExecutable(std::os::fd::OwnedFd);
impl NativeExecutable {
    pub fn open(path: &std::path::Path) -> Result<Self, StartError> {
        use rustix::fs::{self, FileType, Mode, OFlags};
        let fd = fs::open(
            path,
            OFlags::RDONLY | OFlags::NONBLOCK | OFlags::CLOEXEC | OFlags::NOFOLLOW,
            Mode::empty(),
        )
        .map_err(|e| StartError::Io(e.into()))?;
        let stat = fs::fstat(&fd).map_err(|e| StartError::Io(e.into()))?;
        if FileType::from_raw_mode(stat.st_mode) != FileType::RegularFile {
            return Err(StartError::PreflightRejected);
        }
        let mut magic = [0u8; 4];
        let mut offset = 0;
        while offset < magic.len() {
            match rustix::io::read(&fd, &mut magic[offset..]) {
                Ok(0) => return Err(StartError::PreflightRejected),
                Ok(n) => offset += n,
                Err(rustix::io::Errno::INTR) => continue,
                Err(e) => return Err(StartError::Io(e.into())),
            }
        }
        if magic != *b"\x7fELF" {
            return Err(StartError::PreflightRejected);
        }
        Ok(Self(fd))
    }
}
/// Completion of a single tracked write, owned by the PTY writer.
pub struct PendingInput {
    result: oneshot::Receiver<InputWrite>,
    expected_bytes: usize,
}
impl PendingInput {
    pub fn expected_bytes(&self) -> usize {
        self.expected_bytes
    }

    pub async fn wait(self) -> InputWrite {
        self.result.await.unwrap_or(InputWrite::Unknown)
    }
}

/// The output consumed by one terminal owner before preparing a write elsewhere.
#[derive(Clone)]
pub struct OutputStamp {
    master: Weak<Master>,
    counters: Arc<Counters>,
    closed: Arc<AtomicBool>,
    epoch: u64,
}

impl OutputStamp {
    /// Serialize a short synchronous action with source output reads.
    /// Cross-PTY callers must be able to decline immediately on lock contention.
    pub fn with_current<T>(&self, action: impl FnOnce() -> T) -> Option<T> {
        let master = self.master.upgrade()?;
        let output = self.counters.output_epoch.try_lock().ok()?;
        (*output == self.epoch
            && !self.closed.load(Ordering::Acquire)
            && rustix::io::ioctl_fionread(master.get_ref()) == Ok(0))
        .then(action)
    }
}

#[derive(Clone)]
pub struct ExitObserver {
    report: watch::Receiver<Option<ExitReport>>,
}
impl ExitObserver {
    pub async fn wait(&mut self) -> Result<ExitReport, WaitError> {
        loop {
            if let Some(report) = self.report.borrow_and_update().clone() {
                return Ok(report);
            }
            self.report
                .changed()
                .await
                .map_err(|_| WaitError::SupervisorGone)?;
        }
    }
}
impl Pty {
    pub fn spawn(spec: SpawnSpec, limits: Limits) -> Result<Self, StartError> {
        limits.validate()?;
        let (owned, prepared) = owned::spawn(&spec)?;
        Ok(Self::from_owned(owned, prepared, limits, None))
    }

    pub fn spawn_project(
        spec: SpawnSpec,
        limits: Limits,
        project: ProjectDirectoryGuard,
    ) -> Result<Self, StartError> {
        Self::spawn_project_checked(spec, limits, project, || Ok(()))
    }

    /// Check caller-owned evidence in the parent after PTY preparation and
    /// immediately before starting the child. The check may reject the spawn.
    pub fn spawn_project_checked(
        spec: SpawnSpec,
        limits: Limits,
        project: ProjectDirectoryGuard,
        verify: impl FnOnce() -> Result<(), StartError>,
    ) -> Result<Self, StartError> {
        limits.validate()?;
        let (owned, prepared) = owned::spawn_guarded(&spec, Some(project), verify)?;
        Ok(Self::from_owned(owned, prepared, limits, None))
    }
    pub fn spawn_native_project_checked(
        spec: SpawnSpec,
        limits: Limits,
        project: ProjectDirectoryGuard,
        verify: impl FnOnce() -> Result<(), StartError>,
    ) -> Result<Self, StartError> {
        limits.validate()?;
        spec.validate()?;
        let executable = NativeExecutable::open(&spec.program)?;
        let (owned, prepared) = owned::spawn_guarded(&spec, Some(project), verify)?;
        Ok(Self::from_owned(owned, prepared, limits, Some(executable)))
    }

    /// Adopt a PTY master FD and child PID inherited across `execve`.
    pub fn adopt(fd: std::os::fd::OwnedFd, pid: u32, limits: Limits) -> Result<Self, StartError> {
        limits.validate()?;
        let (owned, prepared) = owned::adopt(fd, pid)?;
        Ok(Self::from_owned(owned, prepared, limits, None))
    }

    /// Pause PTY output reads, wait for the reader task to quiesce, and create an
    /// execve-inheritable duplicate of the master FD.
    /// Dropping the returned `HandoffFd` and calling `resume()` cleanly rolls back.
    pub async fn prepare_handoff_async(&mut self) -> std::io::Result<HandoffFd> {
        self.pause();
        let mut ack = self.paused_ack.clone();
        let _ = tokio::time::timeout(std::time::Duration::from_millis(200), async move {
            loop {
                if *ack.borrow_and_update() {
                    break;
                }
                if ack.changed().await.is_err() {
                    break;
                }
            }
        })
        .await;
        self.prepare_handoff()
    }

    /// Drain one already-buffered output chunk without blocking.
    pub fn try_read(&mut self) -> Option<Vec<u8>> {
        let chunk = self.output.try_recv().ok()?;
        self.consumed_output = self.consumed_output.saturating_add(1);
        Some(chunk)
    }

    /// Pause PTY output reads and create an execve-inheritable duplicate of the master FD.
    /// Dropping the returned `HandoffFd` and calling `resume()` cleanly rolls back.
    pub fn prepare_handoff(&self) -> std::io::Result<HandoffFd> {
        self.pause();
        let master = self
            .master
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone()
            .ok_or_else(|| std::io::Error::from(std::io::ErrorKind::BrokenPipe))?;
        let geometry = owned::geometry(&master)?;
        let dup_fd = rustix::io::dup(master.get_ref()).map_err(std::io::Error::from)?;
        rustix::io::fcntl_setfd(&dup_fd, rustix::io::FdFlags::empty())
            .map_err(std::io::Error::from)?;
        Ok(HandoffFd {
            fd: dup_fd,
            pid: self.pid,
            geometry,
        })
    }
    fn from_owned(
        owned: owned::OwnedChild,
        prepared: owned::Prepared,
        limits: Limits,
        executable: Option<NativeExecutable>,
    ) -> Self {
        let pid = owned.group.pid.as_raw_pid() as u32;
        let observation_root = Arc::new(std::sync::OnceLock::new());
        let native_launch_image = executable.and_then(|candidate| {
            let (root, image) = ProcessImage::capture_native(pid, &candidate.0).ok()?;
            observation_root.set(root).ok()?;
            Some(image)
        });
        let (input, input_rx) = mpsc::channel(limits.input_chunks);
        let (output_tx, output) = mpsc::channel(limits.output_chunks);
        let (pause, pause_rx) = watch::channel(false);
        let (stop, stop_rx) = watch::channel(false);
        let (paused_ack_tx, paused_ack_rx) = watch::channel(false);
        let (report_tx, report) = watch::channel(None);
        let (cancel_writer, cancel_writer_rx) = watch::channel(false);
        let (closing_reader, closing_reader_rx) = watch::channel(false);
        let (cancel_reader, cancel_reader_rx) = watch::channel(false);
        let (faults, fault_rx) = mpsc::channel(2);
        let closed = Arc::new(AtomicBool::new(false));
        let counters = Arc::new(Counters::default());
        let owned::Prepared {
            master,
            reader,
            writer,
        } = prepared;
        let master = Arc::new(Mutex::new(Some(master)));
        let tasks = io::IoTasks {
            reader: tokio::spawn(io::reader(
                reader,
                output_tx,
                limits.chunk_bytes,
                io::ReaderControl {
                    pause: pause_rx,
                    paused_ack: paused_ack_tx,
                    closing: closing_reader_rx,
                    cancel: cancel_reader_rx,
                },
                faults.clone(),
                counters.clone(),
            )),
            writer: tokio::spawn(io::writer(writer, input_rx, cancel_writer_rx, faults)),
        };
        tokio::spawn(supervisor::run(
            owned,
            tasks,
            supervisor::Controls {
                stop: stop_rx,
                faults: fault_rx,
                closed: closed.clone(),
                master: master.clone(),
                cancel_writer,
                closing_reader,
                cancel_reader,
                report: report_tx,
            },
            limits,
        ));
        Self {
            pid,
            master,
            input,
            output,
            consumed_output: 0,
            pause,
            paused_ack: paused_ack_rx,
            stop,
            observer: ExitObserver { report },
            counters,
            closed,
            chunk_bytes: limits.chunk_bytes,
            tracked_split_bytes: limits.tracked_split_bytes.unwrap_or(limits.chunk_bytes),
            observation_root,
            native_launch_image,
        }
    }
    pub fn pid(&self) -> u32 {
        self.pid
    }
    pub fn native_launch_image(&self) -> Option<ProcessImage> {
        self.native_launch_image.clone()
    }
    /// No IO, PID choice or process control. The first bounded sample pins the owned root.
    pub fn observation_probe(&self) -> observation::ObservationProbe {
        observation::ObservationProbe::new(self)
    }
    pub fn try_write(&self, bytes: &[u8]) -> Result<(), InputError> {
        self.enqueue_input(bytes, None)
    }
    /// A successful manual enqueue revokes the pending tracked write before
    /// the writer can use that gate again. A rejected enqueue leaves it valid.
    pub fn try_write_revoking(&self, bytes: &[u8], gate: &InputGate) -> Result<(), InputError> {
        if bytes.is_empty() {
            return self.try_write(bytes);
        }
        let mut state = gate.0.lock().map_err(|_| InputError::Closed)?;
        self.try_write(bytes)?;
        state.revoked = true;
        Ok(())
    }
    /// Enqueue input and observe how many bytes the kernel receives.
    /// Once the writer observes the deadline it will not send more bytes.
    pub fn try_write_tracked(
        &self,
        bytes: &[u8],
        deadline: std::time::Instant,
    ) -> Result<PendingInput, InputError> {
        self.enqueue_tracked(bytes, deadline, None, None, None)
    }
    /// Recheck a tracked input whenever the master is ready for a kernel write.
    /// The permit check must be quick and must not perform I/O on the writer.
    pub fn try_write_tracked_when(
        &self,
        bytes: &[u8],
        deadline: std::time::Instant,
        allowed: impl Fn() -> bool + Send + Sync + 'static,
    ) -> Result<PendingInput, InputError> {
        self.enqueue_tracked(
            bytes,
            deadline,
            Some(Box::new(
                move |step| if allowed() { step.perform() } else { Ok(None) },
            )),
            None,
            None,
        )
    }
    /// Keep two writes adjacent in the input queue, with an interval between
    /// them. The authorization callback may hold its actual authority while
    /// performing the supplied nonblocking step. It must not wait on I/O or the input gate.
    pub fn try_write_split_tracked_when(
        &self,
        first: &[u8],
        second: &[u8],
        interval: std::time::Duration,
        deadline: std::time::Instant,
        gate: Arc<InputGate>,
        authorize: impl Fn(InputWriteStep<'_>) -> std::io::Result<Option<usize>> + Send + Sync + 'static,
    ) -> Result<PendingInput, InputError> {
        let length = first
            .len()
            .checked_add(second.len())
            .ok_or(InputError::TooLarge)?;
        let continuation =
            (!first.is_empty() && !second.is_empty()).then_some((first.len(), interval));
        if length > self.input_limit(continuation.is_some()) {
            return Err(InputError::TooLarge);
        }
        let mut bytes = Vec::with_capacity(length);
        bytes.extend_from_slice(first);
        bytes.extend_from_slice(second);
        self.enqueue_tracked(
            &bytes,
            deadline,
            Some(Box::new(authorize)),
            continuation,
            Some(gate),
        )
    }

    fn input_limit(&self, split: bool) -> usize {
        if split {
            self.tracked_split_bytes
        } else {
            self.chunk_bytes
        }
    }
    fn enqueue_tracked(
        &self,
        bytes: &[u8],
        deadline: std::time::Instant,
        authorize: Option<WriteAuthorization>,
        continuation: Option<(usize, std::time::Duration)>,
        gate: Option<Arc<InputGate>>,
    ) -> Result<PendingInput, InputError> {
        let (reply, receive) = oneshot::channel();
        self.enqueue_input(
            bytes,
            Some(TrackedInput {
                deadline: tokio::time::Instant::from_std(deadline),
                authorize,
                reply,
                continuation,
                gate,
            }),
        )?;
        Ok(PendingInput {
            result: receive,
            expected_bytes: bytes.len(),
        })
    }
    fn enqueue_input(&self, bytes: &[u8], tracked: Option<TrackedInput>) -> Result<(), InputError> {
        if self.closed.load(Ordering::Acquire) {
            return Err(InputError::Closed);
        }
        let split = tracked
            .as_ref()
            .is_some_and(|input| input.continuation.is_some());
        if bytes.len() > self.input_limit(split) {
            return Err(InputError::TooLarge);
        }
        if bytes.is_empty() {
            if let Some(tracked) = tracked {
                let _ = tracked.reply.send(InputWrite::Written(0));
            }
            return Ok(());
        }
        let permit = self.input.try_reserve().map_err(|e| match e {
            mpsc::error::TrySendError::Full(_) => InputError::Full,
            mpsc::error::TrySendError::Closed(_) => InputError::Closed,
        })?;
        permit.send(InputPacket::new(
            bytes.to_vec(),
            self.counters.clone(),
            tracked,
        ));
        Ok(())
    }
    pub fn pending_write_bytes(&self) -> usize {
        self.counters.bytes.load(Ordering::Relaxed)
    }
    pub fn pending_write_chunks(&self) -> usize {
        self.counters.chunks.load(Ordering::Relaxed)
    }
    /// Verify that all PTY output has been consumed by the terminal owner.
    /// A subsequent read invalidates this gate until its first write succeeds.
    pub fn guard_unwritten_output(&self, gate: &InputGate) -> bool {
        self.guard_prompt_output(gate, false)
    }

    /// Use the exact output a decision was made from as the first-write guard.
    pub fn guard_same_output(&self, gate: &InputGate, stamp: &OutputStamp) -> bool {
        Arc::ptr_eq(&self.counters, &stamp.counters)
            && stamp.epoch == self.consumed_output
            && self.guard_unwritten_output(gate)
    }
    /// Require reviewed output on each write after the first body bytes.
    pub fn guard_split_output(&self, gate: &InputGate) -> bool {
        self.guard_prompt_output(gate, true)
    }

    fn guard_prompt_output(&self, gate: &InputGate, continuation: bool) -> bool {
        let Ok(mut state) = gate.0.lock() else {
            return false;
        };
        let Ok(output) = self.counters.output_epoch.lock() else {
            return false;
        };
        if state.revoked || state.started || *output != self.consumed_output {
            return false;
        }
        state.output_epoch = Some(*output);
        state.continuation_epoch = continuation.then_some(*output);
        true
    }

    pub fn output_consumed(&self) -> bool {
        self.counters
            .output_epoch
            .lock()
            .is_ok_and(|output| *output == self.consumed_output)
    }

    pub fn output_stamp(&self) -> Option<OutputStamp> {
        let master = Arc::downgrade(self.master.try_lock().ok()?.as_ref()?);
        let stamp = OutputStamp {
            master,
            counters: self.counters.clone(),
            closed: self.closed.clone(),
            epoch: self.consumed_output,
        };
        stamp.with_current(|| ())?;
        Some(stamp)
    }

    /// Called after the owner has parsed and reviewed the latest consumed output.
    pub fn refresh_split_output(&self, gate: &InputGate) -> bool {
        let Ok(mut state) = gate.0.lock() else {
            return false;
        };
        let Ok(output) = self.counters.output_epoch.lock() else {
            return false;
        };
        if state.revoked || state.continuation_epoch.is_none() || *output != self.consumed_output {
            return false;
        }
        state.continuation_epoch = Some(*output);
        true
    }

    pub async fn read(&mut self) -> Option<Vec<u8>> {
        let bytes = self.output.recv().await?;
        self.consumed_output = self.consumed_output.checked_add(1)?;
        Some(bytes)
    }
    pub fn resize(&self, geometry: Geometry) -> Result<(), ControlError> {
        geometry
            .validate()
            .map_err(|_| ControlError::InvalidGeometry)?;
        if self.closed.load(Ordering::Acquire) {
            return Err(ControlError::Closed);
        }
        let master = self.master.lock().expect("private master lock");
        owned::resize(master.as_ref().ok_or(ControlError::Closed)?, geometry)
            .map_err(ControlError::Io)
    }
    pub fn geometry(&self) -> Result<Geometry, ControlError> {
        if self.closed.load(Ordering::Acquire) {
            return Err(ControlError::Closed);
        }
        let master = self.master.lock().expect("private master lock");
        owned::geometry(master.as_ref().ok_or(ControlError::Closed)?).map_err(ControlError::Io)
    }
    pub fn pause(&self) {
        self.pause.send_replace(true);
    }
    pub fn resume(&self) {
        self.pause.send_replace(false);
    }
    pub fn stop(&self) {
        self.closed.store(true, Ordering::Release);
        self.stop.send_replace(true);
    }
    pub fn exit_observer(&self) -> ExitObserver {
        self.observer.clone()
    }
}
impl Drop for Pty {
    fn drop(&mut self) {
        self.stop();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{collections::BTreeMap, time::Duration};
    use tokio::time::timeout;
    fn limits() -> Limits {
        Limits {
            grace: Duration::from_millis(20),
            shutdown_timeout: Duration::from_secs(2),
            ..Limits::default()
        }
    }
    fn shell(script: &str) -> SpawnSpec {
        SpawnSpec {
            program: "/bin/sh".into(),
            args: vec!["-c".into(), script.into()],
            cwd: "/tmp".into(),
            env: BTreeMap::new(),
            geometry: Geometry::default(),
        }
    }
    fn tmp_guard() -> ProjectDirectoryGuard {
        use std::os::unix::fs::MetadataExt;
        let metadata = std::fs::metadata("/tmp").unwrap();
        ProjectDirectoryGuard::new(std::path::Path::new("/tmp"), metadata.dev(), metadata.ino())
            .unwrap()
    }

    #[tokio::test]
    async fn native_launch_proof_tracks_the_initial_image_and_normal_spawn_has_none() {
        let _serial = SERIAL.lock().await;
        let ordinary = Pty::spawn(shell("sleep 30"), limits()).unwrap();
        assert!(ordinary.native_launch_image().is_none());
        assert!(ordinary.observation_probe().native_launch_image().is_none());
        ordinary.stop();
        let mut ordinary_exit = ordinary.exit_observer();
        timeout(Duration::from_secs(3), ordinary_exit.wait())
            .await
            .unwrap()
            .unwrap();

        let mut spec = shell("printf READY; read line; exec /bin/sleep 30");
        spec.program = std::fs::canonicalize(&spec.program).unwrap();
        let mut pty =
            Pty::spawn_native_project_checked(spec, limits(), tmp_guard(), || Ok(())).unwrap();
        let initial = pty.native_launch_image().expect("native ELF launch proof");
        assert!(initial.same_image(&pty.observation_probe().native_launch_image().unwrap()));
        assert_eq!(
            timeout(Duration::from_secs(3), pty.read())
                .await
                .unwrap()
                .unwrap(),
            b"READY"
        );
        let probe = pty.observation_probe();
        let sample = probe
            .sample(std::time::Instant::now() + Duration::from_secs(1))
            .unwrap();
        assert!(
            sample
                .processes()
                .iter()
                .any(|process| process.matches_image(&initial))
        );
        pty.try_write(b"go\n").unwrap();
        timeout(Duration::from_secs(3), async {
            loop {
                if let Ok(mut sample) =
                    probe.sample(std::time::Instant::now() + Duration::from_secs(1))
                    && sample
                        .processes()
                        .iter()
                        .any(|process| !process.matches_image(&initial))
                    && sample
                        .pin_images(std::time::Instant::now() + Duration::from_secs(1))
                        .is_ok()
                    && sample.into_processes().into_iter().any(|mut process| {
                        process
                            .take_input_image()
                            .is_some_and(|image| !image.same_image(&initial))
                    })
                {
                    break;
                }
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
        })
        .await
        .unwrap();
        pty.stop();
        let mut exit = pty.exit_observer();
        assert!(
            timeout(Duration::from_secs(3), exit.wait())
                .await
                .unwrap()
                .unwrap()
                .leader_reaped
        );
    }

    #[tokio::test]
    async fn native_script_rejected_before_verify_and_unproven_child_is_reaped() {
        let _serial = SERIAL.lock().await;
        let path = std::env::temp_dir().join(format!("soda-native-script-{}", std::process::id()));
        std::fs::write(&path, b"#!/bin/sh\nexit 0\n").unwrap();
        let mut spec = shell("exit 0");
        spec.program = path.clone();
        let called = std::cell::Cell::new(false);
        let result = Pty::spawn_native_project_checked(spec, limits(), tmp_guard(), || {
            called.set(true);
            Ok(())
        });
        assert!(matches!(result, Err(StartError::PreflightRejected)));
        assert!(!called.get());
        std::fs::remove_file(path).unwrap();

        let (owned, prepared) = owned::spawn(&shell("sleep 30")).unwrap();
        let other = NativeExecutable::open(&std::fs::canonicalize("/bin/sleep").unwrap()).unwrap();
        let pty = Pty::from_owned(owned, prepared, limits(), Some(other));
        assert!(pty.native_launch_image().is_none());
        pty.stop();
        let mut exit = pty.exit_observer();
        assert!(
            timeout(Duration::from_secs(3), exit.wait())
                .await
                .unwrap()
                .unwrap()
                .leader_reaped
        );
    }
    async fn drain(pty: &mut Pty) -> Vec<u8> {
        let mut bytes = Vec::new();
        while let Some(chunk) = pty.read().await {
            bytes.extend(chunk);
            assert!(bytes.len() < 65536);
        }
        bytes
    }

    #[tokio::test]
    async fn output_stamp_rejects_unread_cursor_mode_before_a_tracked_key() {
        let _serial = SERIAL.lock().await;
        let mut pty = Pty::spawn(
            shell("stty -echo; printf READY; IFS= read -r line; printf '\\033[?1h'; IFS= read -r line; printf '%s' \"$line\""),
            limits(),
        ).unwrap();
        let ready = timeout(Duration::from_secs(3), pty.read())
            .await
            .unwrap()
            .unwrap();
        assert_eq!(ready, b"READY");
        let recorded = pty.output_stamp().unwrap();
        let old = Arc::new(InputGate::default());
        assert!(pty.guard_same_output(&old, &recorded));
        pty.pause();
        pty.try_write(b"switch\n").unwrap();
        let master = pty.master.lock().unwrap().as_ref().unwrap().clone();
        timeout(Duration::from_secs(3), async {
            while rustix::io::ioctl_fionread(master.get_ref()).unwrap() == 0 {
                tokio::time::sleep(Duration::from_millis(2)).await;
            }
        })
        .await
        .unwrap();
        assert!(
            pty.output_consumed(),
            "the control sequence is still in the kernel"
        );

        let deadline = || std::time::Instant::now() + Duration::from_secs(2);
        let rejected = pty
            .try_write_split_tracked_when(
                b"\x1b[A\n",
                b"",
                Duration::ZERO,
                deadline(),
                old,
                |step| step.perform(),
            )
            .unwrap();
        assert_eq!(
            timeout(Duration::from_secs(3), rejected.wait())
                .await
                .unwrap(),
            InputWrite::Unwritten
        );
        pty.resume();
        let mode = timeout(Duration::from_secs(3), pty.read())
            .await
            .unwrap()
            .unwrap();
        assert_eq!(mode, b"\x1b[?1h");
        let current = Arc::new(InputGate::default());
        assert!(!pty.guard_same_output(&current, &recorded));
        assert!(pty.guard_unwritten_output(&current));
        let accepted = pty
            .try_write_split_tracked_when(
                b"\x1bOA\n",
                b"",
                Duration::ZERO,
                deadline(),
                current,
                |step| step.perform(),
            )
            .unwrap();
        assert_eq!(
            timeout(Duration::from_secs(3), accepted.wait())
                .await
                .unwrap(),
            InputWrite::Written(4)
        );
        let received = timeout(Duration::from_secs(3), pty.read())
            .await
            .unwrap()
            .unwrap();
        assert_eq!(received, b"\x1bOA");
    }

    #[tokio::test]
    async fn output_stamp_rejects_contention_unread_kernel_output_and_stale_consumed_output() {
        let _serial = SERIAL.lock().await;
        let mut pty = Pty::spawn(
            shell("stty -echo; printf READY; IFS= read -r line; printf CHANGED; IFS= read -r line"),
            limits(),
        )
        .unwrap();
        let ready = timeout(Duration::from_secs(3), pty.read())
            .await
            .unwrap()
            .unwrap();
        assert_eq!(ready, b"READY");
        let stamp = pty.output_stamp().unwrap();
        assert_eq!(
            stamp.with_current(|| pty.counters.output_epoch.try_lock().is_err()),
            Some(true)
        );
        {
            let output = pty.counters.output_epoch.lock().unwrap();
            assert_eq!(
                stamp.with_current(|| panic!("competing source read")),
                None::<()>
            );
            assert_eq!(*output, pty.consumed_output);
        }

        pty.pause();
        pty.try_write(b"change\n").unwrap();
        let master = pty.master.lock().unwrap().as_ref().unwrap().clone();
        timeout(Duration::from_secs(3), async {
            while rustix::io::ioctl_fionread(master.get_ref()).unwrap() == 0 {
                tokio::time::sleep(Duration::from_millis(2)).await;
            }
        })
        .await
        .unwrap();
        assert!(
            pty.output_consumed(),
            "owner has not received the kernel bytes"
        );
        assert_eq!(stamp.with_current(|| panic!("unread output")), None::<()>);
        assert!(pty.output_stamp().is_none());

        pty.resume();
        let changed = timeout(Duration::from_secs(3), pty.read())
            .await
            .unwrap()
            .unwrap();
        assert_eq!(changed, b"CHANGED");
        assert_eq!(stamp.with_current(|| panic!("old output")), None::<()>);
        let current = pty.output_stamp().unwrap();
        assert_eq!(current.with_current(|| 8), Some(8));
        pty.stop();
        assert!(current.with_current(|| ()).is_none());
        drop(master);
        assert!(
            timeout(Duration::from_secs(3), pty.exit_observer().wait())
                .await
                .unwrap()
                .unwrap()
                .leader_reaped
        );
    }

    #[test]
    fn spawning_without_a_runtime_fails_before_creating_a_child() {
        assert!(matches!(
            Pty::spawn(shell("exit 99"), limits()),
            Err(StartError::NoRuntime)
        ));
    }
    #[tokio::test]
    async fn ownership_loss_does_not_hide_an_output_drain_timeout() {
        let _serial = SERIAL.lock().await;
        let (mut owned, prepared) = owned::spawn(&shell("printf 'queued'; exit 0")).unwrap();
        // Model an external reaper. A full one-byte output queue still prevents draining EOF.
        owned.child.as_mut().unwrap().wait().unwrap();
        let pty = Pty::from_owned(
            owned,
            prepared,
            Limits {
                chunk_bytes: 1,
                output_chunks: 1,
                grace: Duration::ZERO,
                shutdown_timeout: Duration::from_millis(100),
                ..limits()
            },
            None,
        );
        let mut observer = pty.exit_observer();
        let report = timeout(Duration::from_secs(3), observer.wait())
            .await
            .unwrap()
            .unwrap();
        assert_eq!(report.cause, Cause::OwnershipLost);
        assert!(
            report.timed_out,
            "IO deadline expiry must be retained: {report:?}"
        );
        assert!(!report.io_drained && !report.leader_reaped);
        assert!(pty.master.lock().unwrap().is_none());
    }
    #[tokio::test]
    async fn public_handle_drains_normal_exit_and_releases_master_before_reporting() {
        let _serial = SERIAL.lock().await;
        let mut pty = Pty::spawn(shell("printf 'raw-output'; exit 23"), limits()).unwrap();
        let mut observer = pty.exit_observer();
        assert_eq!(
            timeout(Duration::from_secs(4), drain(&mut pty))
                .await
                .unwrap(),
            b"raw-output"
        );
        let report = timeout(Duration::from_secs(4), observer.wait())
            .await
            .unwrap()
            .unwrap();
        assert_eq!(report.cause, Cause::Exited);
        assert_eq!(report.code, Some(23));
        assert!(
            report.leader_reaped
                && report.io_drained
                && !report.group_signal_error
                && !report.timed_out
        );
        assert!(pty.master.lock().unwrap().is_none());
        assert!(matches!(pty.geometry(), Err(ControlError::Closed)));
        assert_eq!(pty.try_write(b"after"), Err(InputError::Closed));
    }
    #[tokio::test]
    async fn drop_stops_ignored_term_child_without_closed_pause_watch_spinning() {
        let _serial = SERIAL.lock().await;
        let pty = Pty::spawn(
            shell("trap '' TERM; while :; do /bin/sleep 1; done"),
            limits(),
        )
        .unwrap();
        let mut observer = pty.exit_observer();
        drop(pty);
        let report = timeout(Duration::from_secs(4), observer.wait())
            .await
            .unwrap()
            .unwrap();
        assert!(
            report.leader_reaped && !report.group_signal_error && !report.timed_out,
            "{report:?}"
        );
    }
    #[tokio::test]
    async fn pause_resume_and_public_raw_roundtrip_preserve_non_utf8() {
        let _serial = SERIAL.lock().await;
        let mut spec = shell("");
        spec.program = "/usr/bin/python3".into();
        spec.args = vec!["-c".into(), "import os,tty;tty.setraw(0);os.write(1,b'READY');x=b''\nwhile len(x)<4:x+=os.read(0,4-len(x))\nos.write(1,x)".into()];
        spec.env.insert("LC_ALL".into(), "C.UTF-8".into());
        let mut pty = Pty::spawn(spec, limits()).unwrap();
        let mut observer = pty.exit_observer();
        pty.pause();
        assert!(
            timeout(Duration::from_millis(30), pty.read())
                .await
                .is_err()
        );
        pty.resume();
        let mut ready = Vec::new();
        while ready.len() < 5 {
            ready.extend(
                timeout(Duration::from_secs(3), pty.read())
                    .await
                    .unwrap()
                    .unwrap(),
            );
        }
        assert_eq!(ready, b"READY");
        pty.try_write(b"\xff\0AB").unwrap();
        assert_eq!(
            timeout(Duration::from_secs(4), drain(&mut pty))
                .await
                .unwrap(),
            b"\xff\0AB"
        );
        let report = observer.wait().await.unwrap();
        assert_eq!(report.code, Some(0));
        assert!(report.io_drained && report.leader_reaped);
    }
    #[tokio::test]
    async fn split_prompt_keeps_queue_order_and_rechecks_permission_before_enter() {
        use std::time::Instant;

        let _serial = SERIAL.lock().await;
        let mut spec = shell("");
        spec.program = "/usr/bin/python3".into();
        spec.args = vec![
            "-c".into(),
            concat!(
                "import os,tty\n",
                "tty.setraw(0)\n",
                "os.write(1,b'RDY')\n",
                "while True:\n",
                " data=os.read(0,4096)\n",
                " os.write(1,data)\n",
                " if data.endswith(b'\\n'): break\n"
            )
            .into(),
        ];
        let mut pty = Pty::spawn(spec, limits()).unwrap();
        let mut observer = pty.exit_observer();
        async fn receive(pty: &mut Pty, prefix: &[u8]) {
            let mut output = Vec::new();
            while output.len() < prefix.len() {
                output.extend(
                    timeout(Duration::from_secs(3), pty.read())
                        .await
                        .unwrap()
                        .unwrap(),
                );
            }
            assert_eq!(output, prefix);
        }
        receive(&mut pty, b"RDY").await;
        let stale_screen = Arc::new(InputGate::default());
        assert!(pty.guard_unwritten_output(&stale_screen));
        pty.try_write(b"repaint").unwrap();
        receive(&mut pty, b"repaint").await;
        let blocked = pty
            .try_write_split_tracked_when(
                b"must be unwritten",
                b"\r",
                Duration::from_millis(100),
                Instant::now() + Duration::from_secs(2),
                stale_screen,
                |step| step.perform(),
            )
            .unwrap();
        assert_eq!(
            timeout(Duration::from_secs(2), blocked.wait())
                .await
                .unwrap(),
            InputWrite::Unwritten
        );
        assert!(
            timeout(Duration::from_millis(80), pty.read())
                .await
                .is_err()
        );

        let current_screen = Arc::new(InputGate::default());
        assert!(pty.guard_unwritten_output(&current_screen));
        let delay = Duration::from_millis(400);
        let first = pty
            .try_write_split_tracked_when(
                b"first",
                b"\r",
                delay,
                Instant::now() + Duration::from_secs(3),
                current_screen.clone(),
                |step| step.perform(),
            )
            .unwrap();
        receive(&mut pty, b"first").await;
        current_screen.revoke_unwritten_on_screen_change();
        pty.try_write(b"next").unwrap();
        assert!(
            timeout(Duration::from_millis(100), pty.read())
                .await
                .is_err()
        );
        assert_eq!(
            timeout(Duration::from_secs(2), first.wait()).await.unwrap(),
            InputWrite::Written(6)
        );
        receive(&mut pty, b"\rnext").await;

        let unread_screen = Arc::new(InputGate::default());
        assert!(pty.guard_split_output(&unread_screen));
        pty.pause();
        let hidden = pty
            .try_write_split_tracked_when(
                b"unread",
                b"\r",
                Duration::from_millis(250),
                Instant::now() + Duration::from_secs(2),
                unread_screen,
                |step| step.perform(),
            )
            .unwrap();
        assert_eq!(hidden.wait().await, InputWrite::Partial(6));
        pty.resume();
        receive(&mut pty, b"unread").await;
        assert!(
            timeout(Duration::from_millis(80), pty.read())
                .await
                .is_err()
        );

        let insufficient = pty
            .try_write_split_tracked_when(
                b"too late",
                b"\r",
                Duration::from_secs(1),
                Instant::now() + Duration::from_millis(250),
                Arc::new(InputGate::default()),
                |step| step.perform(),
            )
            .unwrap();
        assert_eq!(
            timeout(Duration::from_secs(1), insufficient.wait())
                .await
                .unwrap(),
            InputWrite::Unwritten
        );

        let expired_proof = Arc::new(InputGate::default());
        assert!(
            expired_proof.prepare_with(|| async { Some(Instant::now() - Duration::from_secs(1)) })
        );
        let expired = pty
            .try_write_split_tracked_when(
                b"old proof",
                b"\r",
                Duration::from_millis(50),
                Instant::now() + Duration::from_secs(2),
                expired_proof,
                |step| step.perform(),
            )
            .unwrap();
        assert_eq!(expired.wait().await, InputWrite::Unwritten);

        let replace = Arc::new(InputGate::default());
        let calls = std::sync::atomic::AtomicUsize::new(0);
        assert!(replace.prepare_with(move || {
            let first = calls.fetch_add(1, Ordering::Relaxed) == 0;
            async move { first.then(Instant::now) }
        }));
        let changed = pty
            .try_write_split_tracked_when(
                b"replace",
                b"\r",
                Duration::from_millis(100),
                Instant::now() + Duration::from_secs(2),
                replace,
                |step| step.perform(),
            )
            .unwrap();
        receive(&mut pty, b"replace").await;
        assert_eq!(changed.wait().await, InputWrite::Partial(7));

        let current = Arc::new(InputGate::default());
        assert!(pty.guard_unwritten_output(&current));
        let last = pty
            .try_write_split_tracked_when(
                b"stale",
                b"\r",
                Duration::from_secs(1),
                Instant::now() + Duration::from_secs(3),
                current.clone(),
                |step| step.perform(),
            )
            .unwrap();
        receive(&mut pty, b"stale").await;
        assert!(
            pty.try_write_revoking(&vec![0; pty.chunk_bytes + 1], &current)
                .is_err()
        );
        assert!(current.is_current());
        pty.try_write_revoking(b"end\n", &current).unwrap();
        assert!(!current.is_current());
        assert_eq!(
            timeout(Duration::from_secs(2), last.wait()).await.unwrap(),
            InputWrite::Partial(5)
        );
        assert_eq!(
            timeout(Duration::from_secs(3), drain(&mut pty))
                .await
                .unwrap(),
            b"end\n"
        );
        assert_eq!(observer.wait().await.unwrap().code, Some(0));
    }

    #[tokio::test]
    async fn tracked_split_stops_remaining_body_after_unreviewed_physical_output() {
        use std::time::Instant;

        let _serial = SERIAL.lock().await;
        let mut spec = shell("");
        spec.program = "/usr/bin/python3".into();
        spec.args = vec![
            "-c".into(),
            concat!(
                "import os,select,time,tty\n",
                "tty.setraw(0)\nos.write(1,b'READY')\n",
                "time.sleep(.3)\nos.write(1,b'MODE')\n",
                "count=0\nwhile select.select([0],[],[],.5)[0]:\n",
                " data=os.read(0,4096)\n if not data: break\n count+=len(data)\n",
                "os.write(1,str(count).encode()+b'\\n')\n",
            )
            .into(),
        ];
        let mut bounds = limits();
        bounds.tracked_split_bytes = Some(65536);
        let mut pty = Pty::spawn(spec, bounds).unwrap();
        let ready = timeout(Duration::from_secs(3), pty.read())
            .await
            .unwrap()
            .unwrap();
        assert_eq!(ready, b"READY");
        let gate = Arc::new(InputGate::default());
        assert!(pty.guard_split_output(&gate));

        let (reviewed, released) = watch::channel(false);
        let started = Arc::new(AtomicBool::new(false));
        assert!(gate.prepare_with({
            let started = started.clone();
            move || {
                let mut released = released.clone();
                let continuing = started.load(Ordering::Acquire);
                async move {
                    if continuing {
                        released.wait_for(|released| *released).await.ok()?;
                    }
                    Some(Instant::now())
                }
            }
        }));
        let (first, actual) = oneshot::channel();
        let first = Mutex::new(Some(first));
        let write = pty
            .try_write_split_tracked_when(
                &vec![b'x'; 65535],
                b"\r",
                Duration::from_millis(100),
                Instant::now() + Duration::from_secs(4),
                gate,
                move |step| {
                    let written = step.perform()?;
                    if let Some(count) = written.filter(|count| *count > 0)
                        && let Some(first) = first.lock().unwrap().take()
                    {
                        started.store(true, Ordering::Release);
                        let _ = first.send(count);
                    }
                    Ok(written)
                },
            )
            .unwrap();
        let written = timeout(Duration::from_secs(2), actual)
            .await
            .unwrap()
            .unwrap();
        assert!(
            (1..65535).contains(&written),
            "first physical write was {written}"
        );
        let modal = timeout(Duration::from_secs(2), pty.read())
            .await
            .unwrap()
            .unwrap();
        assert_eq!(modal, b"MODE");
        reviewed.send_replace(true);
        assert_eq!(
            timeout(Duration::from_secs(1), write.wait()).await.unwrap(),
            InputWrite::Partial(written)
        );
        let observed = timeout(Duration::from_secs(3), drain(&mut pty))
            .await
            .unwrap();
        assert_eq!(observed, format!("{written}\n").as_bytes());
        let mut observer = pty.exit_observer();
        assert_eq!(observer.wait().await.unwrap().code, Some(0));
    }

    #[tokio::test]
    async fn tracked_split_accepts_sixteen_kibibytes_without_extending_plain_input() {
        use std::time::Instant;

        let _serial = SERIAL.lock().await;
        let body = "🧭".repeat(4096);
        assert_eq!(body.len(), 16_384);
        let mut first = [b"\x1b[200~".as_slice(), body.as_bytes(), b"\x1b[201~"].concat();
        let first_size = first.len();
        let limit = first_size + 1;
        let mut spec = shell("");
        spec.program = "/usr/bin/python3".into();
        spec.args = vec![
            "-c".into(),
            format!(
                r#"import os, struct, sys, time, tty
tty.setraw(0)
os.write(1, b'RDY')
body = bytearray()
while len(body) < {first_size}:
    body.extend(os.read(0, {first_size} - len(body)))
body_read = time.monotonic_ns()
enter = os.read(0, 1)
delay = time.monotonic_ns() - body_read
sys.stdout.buffer.write(body + enter + struct.pack('!Q', delay))
sys.stdout.buffer.flush()"#
            )
            .into(),
        ];
        let mut pty = Pty::spawn(
            spec,
            Limits {
                tracked_split_bytes: Some(limit),
                ..limits()
            },
        )
        .unwrap();
        let mut observer = pty.exit_observer();
        let mut readiness = Vec::new();
        while readiness.len() < 3 {
            readiness.extend(
                timeout(Duration::from_secs(3), pty.read())
                    .await
                    .unwrap()
                    .unwrap(),
            );
        }
        assert_eq!(readiness, b"RDY");
        let ordinary = vec![b'x'; limits().chunk_bytes + 1];
        let deadline = Instant::now() + Duration::from_secs(4);
        assert_eq!(pty.try_write(&ordinary), Err(InputError::TooLarge));
        assert!(matches!(
            pty.try_write_tracked(&ordinary, deadline),
            Err(InputError::TooLarge)
        ));
        let gate = Arc::new(InputGate::default());
        let interval = Duration::from_secs(1);
        assert!(matches!(
            pty.try_write_split_tracked_when(
                &first,
                b"",
                interval,
                deadline,
                gate.clone(),
                |step| step.perform()
            ),
            Err(InputError::TooLarge)
        ));
        first.push(b'x');
        assert!(matches!(
            pty.try_write_split_tracked_when(
                &first,
                b"\r",
                interval,
                deadline,
                gate.clone(),
                |step| step.perform()
            ),
            Err(InputError::TooLarge)
        ));
        first.pop();
        assert_eq!(pty.pending_write_bytes(), 0);

        let start = Instant::now();
        let accepted = pty
            .try_write_split_tracked_when(&first, b"\r", interval, deadline, gate, |step| {
                step.perform()
            })
            .unwrap();
        assert_eq!(
            timeout(Duration::from_secs(5), accepted.wait())
                .await
                .unwrap(),
            InputWrite::Written(limit)
        );
        first.push(b'\r');
        let output = timeout(Duration::from_secs(5), drain(&mut pty))
            .await
            .unwrap();
        let (bytes, elapsed) = output.split_at(limit);
        assert_eq!(bytes, first);
        let elapsed = Duration::from_nanos(u64::from_be_bytes(elapsed.try_into().unwrap()));
        // Child-side reads can settle slightly after the first kernel write.
        assert!(
            elapsed >= Duration::from_millis(800),
            "physical delay: {elapsed:?}"
        );
        assert!(start.elapsed() >= interval);
        assert_eq!(observer.wait().await.unwrap().code, Some(0));
    }

    #[tokio::test]
    async fn tracked_real_input_reports_all_bytes_and_discards_expired_bytes() {
        use std::time::Instant;

        let _serial = SERIAL.lock().await;
        let mut spec = shell("");
        spec.program = "/usr/bin/python3".into();
        spec.args = vec![
            "-c".into(),
            "import os,tty;tty.setraw(0);os.write(1,b'RDY');x=b''\nwhile len(x)<12:x+=os.read(0,12-len(x))\nos.write(1,x)".into(),
        ];
        let mut pty = Pty::spawn(spec, limits()).unwrap();
        let mut observer = pty.exit_observer();
        let mut readiness = Vec::new();
        while readiness.len() < 3 {
            readiness.extend(
                timeout(Duration::from_secs(3), pty.read())
                    .await
                    .unwrap()
                    .unwrap(),
            );
        }
        assert_eq!(readiness, b"RDY");

        let expired = pty.try_write_tracked(b"expired", Instant::now()).unwrap();
        assert_eq!(
            timeout(Duration::from_secs(2), expired.wait())
                .await
                .unwrap(),
            InputWrite::Unwritten
        );
        assert_eq!(pty.pending_write_bytes(), 0);
        let empty = pty.try_write_tracked(b"", Instant::now()).unwrap();
        assert_eq!(empty.wait().await, InputWrite::Written(0));
        let written = pty
            .try_write_tracked(b"\xff\0AB", Instant::now() + Duration::from_secs(3))
            .unwrap();
        assert_eq!(
            timeout(Duration::from_secs(4), written.wait())
                .await
                .unwrap(),
            InputWrite::Written(4)
        );
        let unobserved = pty
            .try_write_tracked(b"lost", Instant::now() + Duration::from_secs(3))
            .unwrap();
        drop(unobserved);
        pty.try_write(b"next").unwrap();
        assert_eq!(
            timeout(Duration::from_secs(4), drain(&mut pty))
                .await
                .unwrap(),
            b"\xff\0ABlostnext"
        );
        assert_eq!(observer.wait().await.unwrap().code, Some(0));
        assert!(matches!(
            pty.try_write_tracked(b"closed", Instant::now()),
            Err(InputError::Closed)
        ));
    }

    #[tokio::test]
    async fn tracked_real_input_keeps_partial_progress_and_expires_the_next_packet() {
        use std::time::Instant;

        let _serial = SERIAL.lock().await;
        let mut spec = shell("");
        spec.program = "/usr/bin/python3".into();
        spec.args = vec![
            "-c".into(),
            "import os,time,tty;tty.setraw(0);os.write(1,b'RDY');time.sleep(10)".into(),
        ];
        let mut pty = Pty::spawn(
            spec,
            Limits {
                chunk_bytes: 64 * 1024,
                input_chunks: 2,
                ..limits()
            },
        )
        .unwrap();
        let mut observer = pty.exit_observer();
        let mut readiness = Vec::new();
        while readiness.len() < 3 {
            readiness.extend(
                timeout(Duration::from_secs(3), pty.read())
                    .await
                    .unwrap()
                    .unwrap(),
            );
        }
        assert_eq!(readiness, b"RDY");
        let now = Instant::now();
        let input = vec![b'a'; 64 * 1024];
        let first = pty
            .try_write_tracked(&input, now + Duration::from_secs(1))
            .unwrap();
        let second = pty
            .try_write_tracked(b"too late", now + Duration::from_millis(100))
            .unwrap();
        assert!(matches!(
            pty.try_write_tracked(b"full", now + Duration::from_secs(1)),
            Err(InputError::Full)
        ));
        let first = timeout(Duration::from_secs(3), first.wait()).await.unwrap();
        assert!(
            matches!(first, InputWrite::Partial(count) if count > 0 && count < input.len()),
            "{first:?}"
        );
        assert_eq!(
            timeout(Duration::from_secs(2), second.wait())
                .await
                .unwrap(),
            InputWrite::Unwritten
        );
        assert_eq!(pty.pending_write_bytes(), 0);
        assert_eq!(pty.pending_write_chunks(), 0);
        pty.stop();
        let report = timeout(Duration::from_secs(3), observer.wait())
            .await
            .unwrap()
            .unwrap();
        assert!(report.leader_reaped && !report.timed_out);
    }

    #[tokio::test]
    async fn tracked_real_input_rechecks_permission_when_the_kernel_can_write_again() {
        use rustix::process::{Pid, Signal, kill_process};
        use std::time::Instant;

        let _serial = SERIAL.lock().await;
        let mut spec = shell("");
        spec.program = "/usr/bin/python3".into();
        spec.args = vec![
            "-c".into(),
            concat!(
                "import os,signal,threading,tty\n",
                "tty.setraw(0)\n",
                "ready=threading.Event()\n",
                "signal.signal(signal.SIGUSR1, lambda *_: ready.set())\n",
                "os.write(1,b'RDY')\n",
                "ready.wait()\n",
                "while True:\n",
                " data=os.read(0,4096)\n",
                " os.write(1,data)\n",
                " if data.endswith(b'\\n'): break\n"
            )
            .into(),
        ];
        let mut pty = Pty::spawn(
            spec,
            Limits {
                chunk_bytes: 64 * 1024,
                ..limits()
            },
        )
        .unwrap();
        let mut observer = pty.exit_observer();
        let mut readiness = Vec::new();
        while readiness.len() < 3 {
            readiness.extend(
                timeout(Duration::from_secs(3), pty.read())
                    .await
                    .unwrap()
                    .unwrap(),
            );
        }
        assert_eq!(readiness, b"RDY");
        let buffer = vec![b'a'; 64 * 1024];
        let fill = pty
            .try_write_tracked(&buffer, Instant::now() + Duration::from_millis(200))
            .unwrap();
        let InputWrite::Partial(filled) =
            timeout(Duration::from_secs(3), fill.wait()).await.unwrap()
        else {
            panic!("the blocked raw PTY must hold only part of the fill");
        };
        assert!(filled > 0 && filled < buffer.len());

        let current = Arc::new(AtomicBool::new(true));
        let allowed = current.clone();
        let waiting = pty
            .try_write_tracked_when(
                b"stale",
                Instant::now() + Duration::from_secs(3),
                move || allowed.load(Ordering::Acquire),
            )
            .unwrap();
        tokio::task::yield_now().await;
        assert_eq!(pty.pending_write_chunks(), 1);
        current.store(false, Ordering::Release);
        kill_process(Pid::from_raw(pty.pid() as i32).unwrap(), Signal::USR1).unwrap();
        assert_eq!(
            timeout(Duration::from_secs(2), waiting.wait())
                .await
                .unwrap(),
            InputWrite::Unwritten
        );
        pty.try_write(b"fresh\n").unwrap();
        let mut expected = buffer[..filled].to_vec();
        expected.extend_from_slice(b"fresh\n");
        assert_eq!(
            timeout(Duration::from_secs(3), drain(&mut pty))
                .await
                .unwrap(),
            expected
        );
        assert_eq!(observer.wait().await.unwrap().code, Some(0));
    }

    #[tokio::test]
    async fn input_admission_and_cancel_reconcile_pending_counts() {
        let _serial = SERIAL.lock().await;
        let mut pty = Pty::spawn(
            shell("/bin/sleep 10"),
            Limits {
                chunk_bytes: 16,
                input_chunks: 2,
                ..limits()
            },
        )
        .unwrap();
        let mut observer = pty.exit_observer();
        assert_eq!(pty.try_write(&[0; 17]), Err(InputError::TooLarge));
        assert_eq!(pty.pending_write_bytes(), 0);
        pty.try_write(&[1; 16]).unwrap();
        pty.try_write(&[2; 16]).unwrap();
        assert_eq!(pty.try_write(&[3; 1]), Err(InputError::Full));
        assert_eq!(pty.pending_write_bytes(), 32);
        assert_eq!(pty.pending_write_chunks(), 2);
        pty.stop();
        let _ = timeout(Duration::from_secs(4), drain(&mut pty))
            .await
            .unwrap();
        let report = observer.wait().await.unwrap();
        assert!(report.leader_reaped && !report.timed_out);
        assert_eq!(pty.pending_write_bytes(), 0);
        assert_eq!(pty.pending_write_chunks(), 0);
    }
    #[tokio::test]
    async fn eof_does_not_report_a_live_leader_as_exited() {
        let _serial = SERIAL.lock().await;
        let mut pty = Pty::spawn(
            shell("exec 0<&- 1>&- 2>&-; /bin/sleep 0.2; exit 42"),
            limits(),
        )
        .unwrap();
        let mut observer = pty.exit_observer();
        assert!(
            timeout(Duration::from_secs(2), pty.read())
                .await
                .unwrap()
                .is_none()
        );
        assert!(
            timeout(Duration::from_millis(20), observer.wait())
                .await
                .is_err()
        );
        let report = timeout(Duration::from_secs(4), observer.wait())
            .await
            .unwrap()
            .unwrap();
        assert_eq!(report.code, Some(42));
        assert_eq!(report.cause, Cause::Exited);
        assert!(report.io_drained && report.leader_reaped);
    }
}
