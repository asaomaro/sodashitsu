//! One accepted helper process. This module never chooses a viewer or authorizes input.
use super::{
    framer::Framer,
    line_writer::{Cleanup, LineWriter, Outcome},
};
use crate::runtime::{
    bridge::realm::WeakActor,
    child_group::{ChildGroup, wait_for_group},
    lifecycle::ConnectionGrant,
};
use nix::fcntl::{FcntlArg, OFlag, fcntl};
use serde::Serialize;
use sodashitsu_protocol::desktop_view::{Input, MAX_SAFE, Options, SettingsSnapshot};
use std::{
    collections::VecDeque,
    fs::OpenOptions,
    io::{self, Read, Write},
    os::{
        fd::AsFd,
        unix::{fs::OpenOptionsExt, process::CommandExt},
    },
    path::Path,
    process::{ChildStdin, Command, Stdio},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicUsize, Ordering},
        mpsc::{self, SyncSender, TryRecvError},
    },
    thread,
    time::{Duration, Instant},
};
use tokio::sync::{OwnedSemaphorePermit, mpsc as async_mpsc, oneshot, watch};
use uuid::Uuid;
const QUEUE_BYTES: usize = 64 * 1024;
const TICK: Duration = Duration::from_millis(10);
const STOP_GRACE: Duration = Duration::from_secs(2);
const PORTAL: &[u8] = include_bytes!("../../../assets/desktop/linux-portal-helper.py");
const VIDEO: &[u8] = include_bytes!("../../../assets/desktop/linux-native-video.py");
const AUDIO: &[u8] = include_bytes!("../../../assets/desktop/linux-native-audio.py");
/// The live flag is the source owner's synchronous retirement boundary.  The
/// actual write is held under the caller/physical attachment and the B policy
/// watch too; neither a queued check nor a forwarded scope id is authority.
#[derive(Clone)]
pub(in crate::runtime) struct SourceGate {
    live: Arc<Mutex<bool>>,
    grant: ConnectionGrant,
    actor: Option<WeakActor>,
    policy: watch::Receiver<SettingsSnapshot>,
    admitted: SettingsSnapshot,
    available: watch::Receiver<bool>,
    generation: watch::Receiver<(Uuid, bool)>,
    admitted_generation: Uuid,
}
impl SourceGate {
    /// Admit the source permit under the actual grant and the same policy
    /// generation watch used by accepted settings changes. The pending check
    /// remains held through permit acquisition, eliminating a start/POST race.
    pub fn admit<T>(
        grant: ConnectionGrant,
        actor: Option<WeakActor>,
        policy: watch::Receiver<SettingsSnapshot>,
        admitted: SettingsSnapshot,
        available: watch::Receiver<bool>,
        generation: watch::Receiver<(Uuid, bool)>,
        acquire: impl FnOnce() -> Option<T>,
    ) -> Option<(Self, T)> {
        let (admitted_generation, permit) = grant
            .publish_with_attachment(actor.as_ref(), || {
                let current = policy.borrow();
                let available = available.borrow();
                let generation = generation.borrow();
                if generation.1 || !*available || !admitted.policy.enabled || *current != admitted {
                    return None;
                }
                Some((generation.0, acquire()?))
            })
            .ok()
            .flatten()?;
        Some((
            Self {
                live: Arc::new(Mutex::new(true)),
                grant,
                actor,
                policy,
                admitted,
                available,
                generation,
                admitted_generation,
            },
            permit,
        ))
    }
    #[cfg(test)]
    pub fn new(
        grant: ConnectionGrant,
        actor: Option<WeakActor>,
        policy: watch::Receiver<SettingsSnapshot>,
        admitted: SettingsSnapshot,
        available: watch::Receiver<bool>,
        generation: watch::Receiver<(Uuid, bool)>,
    ) -> Option<Self> {
        Self::admit(
            grant,
            actor,
            policy,
            admitted,
            available,
            generation,
            || Some(()),
        )
        .map(|(gate, ())| gate)
    }
    pub fn retire(&self) {
        if let Ok(mut live) = self.live.lock() {
            *live = false;
        }
    }
    /// One nonblocking physical write or output publication. The caller must
    /// poll the actual sink inside this closure, never queue after the check.
    pub fn publish<T>(&self, effect: impl FnOnce() -> T) -> Option<T> {
        self.grant
            .publish_with_attachment(self.actor.as_ref(), || {
                let live = self.live.lock().ok()?;
                let policy = self.policy.borrow();
                let available = self.available.borrow();
                let generation = self.generation.borrow();
                if !*live
                    || !*available
                    || !policy.policy.enabled
                    || *policy != self.admitted
                    || generation.0 != self.admitted_generation
                {
                    return None;
                }
                Some(effect())
            })
            .ok()
            .flatten()
    }
    fn write(&self, pipe: &mut ChildStdin, bytes: &[u8]) -> Option<io::Result<usize>> {
        self.publish(|| pipe.write(bytes))
    }
}
#[derive(Clone, Copy, Debug)]
pub(super) enum CommandKind {
    Configure,
    Control(u64),
    Input(u64),
    Ack(u64),
}
#[derive(Serialize)]
#[serde(tag = "type", rename_all = "lowercase")]
pub(super) enum HelperCommand {
    Configure {
        options: Options,
        #[serde(rename = "allowInput")]
        allow_input: bool,
    },
    Control {
        seq: u64,
        enabled: bool,
    },
    Input {
        seq: u64,
        input: Input,
    },
    Ack {
        seq: u64,
    },
}
impl HelperCommand {
    fn kind(&self) -> Option<CommandKind> {
        match self {
            Self::Configure { options, .. } if options.valid() => Some(CommandKind::Configure),
            Self::Control { seq, .. } if *seq > 0 && *seq <= MAX_SAFE => {
                Some(CommandKind::Control(*seq))
            }
            Self::Input { seq, input } if *seq > 0 && *seq <= MAX_SAFE && input.valid() => {
                Some(CommandKind::Input(*seq))
            }
            Self::Ack { seq } if *seq > 0 && *seq <= MAX_SAFE => Some(CommandKind::Ack(*seq)),
            _ => None,
        }
    }
}
struct Queued {
    line: Vec<u8>,
    kind: CommandKind,
    input_generation: Option<u64>,
}
pub(super) enum Event {
    Line(Vec<u8>),
    Sent(CommandKind, Outcome),
    Discarded(CommandKind),
    Failed,
}
// A full bounded output channel is backpressure, not a source failure. Only
// one event is flushed per loop so stop, priority and deadlines are rechecked.
fn flush_one(
    output: &async_mpsc::Sender<Event>,
    pending: &mut VecDeque<Event>,
) -> Result<bool, ()> {
    let Some(event) = pending.pop_front() else {
        return Ok(false);
    };
    match output.try_send(event) {
        Ok(()) => Ok(true),
        Err(async_mpsc::error::TrySendError::Full(event)) => {
            pending.push_front(event);
            Ok(false)
        }
        Err(async_mpsc::error::TrySendError::Closed(_)) => Err(()),
    }
}
// Snapshot the read opportunity after flushing the old batch and before
// processing this turn's command. Its one result must not starve stdout.
fn next_turn(
    output: &async_mpsc::Sender<Event>,
    pending: &mut VecDeque<Event>,
    urgent: &mpsc::Receiver<Queued>,
    receive: &mpsc::Receiver<Queued>,
) -> Result<(bool, bool, std::result::Result<Queued, TryRecvError>, bool), ()> {
    let progress = flush_one(output, pending)?;
    let read_stdout = pending.is_empty();
    let (next, priority) = match urgent.try_recv() {
        Ok(item) => (Ok(item), true),
        Err(_) if read_stdout => (receive.try_recv(), false),
        Err(_) => (Err(TryRecvError::Empty), false),
    };
    Ok((progress, read_stdout, next, priority))
}
pub(super) struct Worker {
    input: SyncSender<Queued>,
    priority: SyncSender<Queued>,
    queued: Arc<AtomicUsize>,
    stop: Arc<AtomicBool>,
    gate: SourceGate,
    input_generation: Arc<Mutex<u64>>,
    pub output: async_mpsc::Receiver<Event>,
    pub drained: oneshot::Receiver<bool>,
}
impl Worker {
    /// Lines are already strict typed helper commands, never raw browser input.
    pub fn send(&self, command: HelperCommand) -> bool {
        // Revocation must use the priority path so it invalidates queued and
        // partially written control/input before its own release command.
        if matches!(command, HelperCommand::Control { enabled: false, .. }) {
            return false;
        }
        let Some(kind) = command.kind() else {
            return false;
        };
        let input_generation = if matches!(kind, CommandKind::Control(_) | CommandKind::Input(_)) {
            let Ok(generation) = self.input_generation.lock() else {
                return false;
            };
            Some(*generation)
        } else {
            None
        };
        let Ok(mut line) = serde_json::to_vec(&command) else {
            return false;
        };
        line.push(b'\n');
        if self.stop.load(Ordering::Acquire) || line.len() > 16 * 1024 {
            return false;
        }
        let n = line.len();
        if self
            .queued
            .fetch_update(Ordering::AcqRel, Ordering::Acquire, |used| {
                used.checked_add(n).filter(|v| *v <= QUEUE_BYTES)
            })
            .is_err()
        {
            return false;
        }
        if self
            .input
            .try_send(Queued {
                line,
                kind,
                input_generation,
            })
            .is_err()
        {
            self.queued.fetch_sub(n, Ordering::AcqRel);
            return false;
        }
        true
    }
    /// Invalidate old input synchronously, then prioritize helper's actual
    /// control-off command; the caller waits for the helper's matching ACK.
    pub fn release(&self, seq: u64) -> bool {
        let command = HelperCommand::Control {
            seq,
            enabled: false,
        };
        let Some(kind) = command.kind() else {
            return false;
        };
        let Ok(mut line) = serde_json::to_vec(&command) else {
            return false;
        };
        line.push(b'\n');
        let Ok(mut generation) = self.input_generation.lock() else {
            return false;
        };
        let Some(next) = generation.checked_add(1) else {
            return false;
        };
        *generation = next;
        if self.stop.load(Ordering::Acquire) {
            return false;
        }
        if self
            .priority
            .try_send(Queued {
                line,
                kind,
                input_generation: Some(next),
            })
            .is_err()
        {
            drop(generation);
            self.gate.retire();
            self.stop.store(true, Ordering::Release);
            return false;
        }
        true
    }
    pub fn stop(&self) {
        self.gate.retire();
        self.stop.store(true, Ordering::Release);
    }
}
impl Drop for Worker {
    fn drop(&mut self) {
        self.stop();
    }
}

fn write_asset(dir: &Path, name: &str, data: &[u8]) -> io::Result<()> {
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(dir.join(name))?;
    file.write_all(data)?;
    Ok(())
}
fn command(dir: &Path) -> Command {
    let mut command = Command::new("/usr/bin/python3");
    command
        .arg(dir.join("linux-portal-helper.py"))
        .env_clear()
        .env("PATH", "/usr/bin:/bin")
        .env("LANG", "C.UTF-8");
    // Values come from the server process's own desktop session, never the viewer.
    for key in [
        "HOME",
        "DISPLAY",
        "WAYLAND_DISPLAY",
        "DBUS_SESSION_BUS_ADDRESS",
        "XDG_RUNTIME_DIR",
        "XDG_CURRENT_DESKTOP",
    ] {
        if let Some(value) = std::env::var_os(key) {
            command.env(key, value);
        }
    }
    command
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .process_group(0);
    command
}
fn nonblocking<F: AsFd>(pipe: &F) -> io::Result<()> {
    let old = fcntl(pipe.as_fd(), FcntlArg::F_GETFL).map_err(io::Error::from)?;
    let flags = OFlag::from_bits_truncate(old) | OFlag::O_NONBLOCK;
    fcntl(pipe.as_fd(), FcntlArg::F_SETFL(flags)).map_err(io::Error::from)?;
    Ok(())
}
/// The acquired permit is moved inside the blocking owner before spawn. Neither
/// dropping the browser task nor dropping Worker releases it before real drain.
pub(super) fn start(permit: OwnedSemaphorePermit, gate: SourceGate) -> Worker {
    let (input, receive) = mpsc::sync_channel::<Queued>(64);
    let (priority, urgent) = mpsc::sync_channel::<Queued>(1);
    let input_generation = Arc::new(Mutex::new(0u64));
    let worker_generation = input_generation.clone();
    let (output, events) = async_mpsc::channel(8);
    let (done, drained) = oneshot::channel();
    let queued = Arc::new(AtomicUsize::new(0));
    let used = queued.clone();
    let stop = Arc::new(AtomicBool::new(false));
    let stopped = stop.clone();
    let worker_gate = gate.clone();
    tokio::task::spawn_blocking(move || {
        let gate = worker_gate;
        let _permit = permit;
        let result = run(
            receive,
            urgent,
            worker_generation,
            used,
            stopped,
            output,
            gate,
        )
        .unwrap_or(false);
        let _ = done.send(result);
    });
    Worker {
        input,
        priority,
        queued,
        stop,
        gate,
        input_generation,
        output: events,
        drained,
    }
}
fn run(
    receive: mpsc::Receiver<Queued>,
    urgent: mpsc::Receiver<Queued>,
    input_generation: Arc<Mutex<u64>>,
    queued: Arc<AtomicUsize>,
    stop: Arc<AtomicBool>,
    output: async_mpsc::Sender<Event>,
    gate: SourceGate,
) -> io::Result<bool> {
    let dir = tempfile::Builder::new().prefix("soda-desktop-").tempdir()?;
    write_asset(dir.path(), "linux-portal-helper.py", PORTAL)?;
    write_asset(dir.path(), "linux-native-video.py", VIDEO)?;
    write_asset(dir.path(), "linux-native-audio.py", AUDIO)?;
    let child = command(dir.path()).spawn()?;
    let mut group = ChildGroup::new(child);
    let result = (|| {
        let stdin = group
            .take_stdin()
            .ok_or_else(|| io::Error::other("missing stdin"))?;
        let mut stdout = group
            .take_stdout()
            .ok_or_else(|| io::Error::other("missing stdout"))?;
        let mut stderr = group
            .take_stderr()
            .ok_or_else(|| io::Error::other("missing stderr"))?;
        // Keep both read handles owned through group termination even when setup
        // or subsequent framing fails. A failed setup still drains the pipes.
        let setup = nonblocking(&stdin)
            .and_then(|()| nonblocking(&stdout))
            .and_then(|()| nonblocking(&stderr));
        let mut writer = LineWriter::new(stdin);
        let mut frames = Framer::default();
        let mut out_open = true;
        let mut err_open = true;
        let mut bytes = [0u8; 8192];
        let mut heartbeat = Instant::now();
        let mut failure = setup.is_err();
        // At most the lines from one 8192-byte read (plus the already bounded
        // partial frame), this turn's command result and the single coalesced
        // priority result, remain pending.
        let mut pending = VecDeque::new();
        while !failure && !stop.load(Ordering::Acquire) {
            if !matches!(group.exited(), Ok(false)) {
                failure = true;
                break;
            }
            let (mut progress, read_stdout, next, priority) =
                match next_turn(&output, &mut pending, &urgent, &receive) {
                    Ok(turn) => turn,
                    Err(()) => {
                        failure = true;
                        break;
                    }
                };
            match next {
                Ok(item) => {
                    progress = true;
                    if !priority {
                        queued.fetch_sub(item.line.len(), Ordering::AcqRel);
                    }
                    let result = writer.send(
                        &item.line,
                        Instant::now() + Duration::from_secs(1),
                        |pipe, bytes| {
                            gate.publish(|| {
                                let generation = input_generation.lock().ok()?;
                                if item
                                    .input_generation
                                    .is_some_and(|value| value != *generation)
                                {
                                    return None;
                                }
                                Some(pipe.write(bytes))
                            })
                            .flatten()
                        },
                    );
                    let stale = item.input_generation.is_some_and(|value| {
                        input_generation.lock().map(|g| value != *g).unwrap_or(true)
                    });
                    if result == Outcome::Rejected && stale && !writer.poisoned() {
                        pending.push_back(Event::Discarded(item.kind));
                    } else {
                        pending.push_back(Event::Sent(item.kind, result));
                        if result != Outcome::Sent {
                            failure = true;
                            break;
                        }
                    }
                }
                Err(TryRecvError::Disconnected) => break,
                Err(TryRecvError::Empty) => {}
            }
            if heartbeat.elapsed() >= Duration::from_secs(2) {
                if writer.send(
                    b"{\"type\":\"heartbeat\"}\n",
                    Instant::now() + Duration::from_secs(1),
                    |pipe, bytes| gate.write(pipe, bytes),
                ) != Outcome::Sent
                {
                    failure = true;
                    break;
                }
                heartbeat = Instant::now();
                progress = true;
            }
            if out_open && read_stdout {
                match stdout.read(&mut bytes) {
                    Ok(0) => {
                        out_open = false;
                        failure = true;
                    }
                    Ok(n) => {
                        progress = true;
                        match frames.push(&bytes[..n]) {
                            Ok(lines) => pending.extend(lines.into_iter().map(Event::Line)),
                            Err(_) => failure = true,
                        }
                    }
                    Err(e)
                        if matches!(
                            e.kind(),
                            io::ErrorKind::WouldBlock | io::ErrorKind::Interrupted
                        ) => {}
                    Err(_) => failure = true,
                }
            }
            if err_open {
                match stderr.read(&mut bytes) {
                    Ok(0) => {
                        err_open = false;
                        progress = true
                    }
                    Ok(_) => progress = true,
                    Err(e)
                        if matches!(
                            e.kind(),
                            io::ErrorKind::WouldBlock | io::ErrorKind::Interrupted
                        ) => {}
                    Err(_) => failure = true,
                }
            }
            if failure {
                break;
            }
            if !progress {
                thread::sleep(TICK)
            };
        }
        // Only complete-line neutralization is allowed after retirement.
        if setup.is_ok() && !writer.poisoned() {
            let deadline = Instant::now() + STOP_GRACE;
            if writer.cleanup(Cleanup::Release, deadline) {
                let _ = writer.cleanup(Cleanup::Stop, deadline);
            }
        }
        drop(writer);
        // Do not read possibly blocking pipes here: finish the child group
        // first, then drain the still-owned handles to EOF.
        Ok::<_, io::Error>((stdout, stderr, out_open, err_open, frames, failure))
    })();
    // ChildGroup remains on this blocking thread even if browser ownership ends.
    let child_ok = group.finish_after_group(wait_for_group).is_ok();
    let (mut stdout, mut stderr, mut out_open, mut err_open, frames, failure) = result?;
    let mut bytes = [0u8; 8192];
    // A leaked pipe cannot free the permit merely because the leader exited.
    while out_open || err_open {
        if out_open {
            match stdout.read(&mut bytes) {
                Ok(0) => out_open = false,
                Ok(_) => {}
                Err(e)
                    if matches!(
                        e.kind(),
                        io::ErrorKind::WouldBlock | io::ErrorKind::Interrupted
                    ) => {}
                Err(_) => out_open = false,
            }
        }
        if err_open {
            match stderr.read(&mut bytes) {
                Ok(0) => err_open = false,
                Ok(_) => {}
                Err(e)
                    if matches!(
                        e.kind(),
                        io::ErrorKind::WouldBlock | io::ErrorKind::Interrupted
                    ) => {}
                Err(_) => err_open = false,
            }
        }
        if out_open || err_open {
            thread::sleep(TICK)
        }
    }
    if failure {
        let _ = output.try_send(Event::Failed);
    }
    Ok(child_ok && frames.finish().is_ok())
}

#[cfg(test)]
mod output_tests {
    use super::*;
    #[tokio::test]
    async fn one_helper_read_with_many_input_acks_waits_for_bounded_channel_in_order() {
        let input = (1..=24)
            .map(|seq| format!("{{\"type\":\"input_ack\",\"seq\":{seq}}}\n"))
            .collect::<String>();
        let mut framer = Framer::default();
        let lines = framer.push(input.as_bytes()).unwrap();
        assert_eq!(lines.len(), 24);
        let expected = lines.clone();
        let mut pending: VecDeque<_> = lines.into_iter().map(Event::Line).collect();
        let (send, mut recv) = async_mpsc::channel(8);
        for _ in 0..8 {
            assert!(flush_one(&send, &mut pending).unwrap())
        }
        assert!(!flush_one(&send, &mut pending).unwrap());
        assert_eq!(pending.len(), 16);
        let mut actual = Vec::new();
        while let Some(event) = recv.recv().await {
            let Event::Line(line) = event else {
                panic!("unexpected event")
            };
            actual.push(line);
            let _ = flush_one(&send, &mut pending).unwrap();
            if actual.len() == 24 {
                break;
            }
        }
        assert!(pending.is_empty());
        assert_eq!(actual, expected);
    }
    #[tokio::test]
    async fn actual_turn_reads_stdout_despite_continuous_ordinary_input() {
        let (output, _observer) = async_mpsc::channel(8);
        let (input, receive) = mpsc::sync_channel(8);
        let (_priority, urgent) = mpsc::sync_channel(1);
        for seq in 1..=4 {
            assert!(
                input
                    .try_send(Queued {
                        line: vec![],
                        kind: CommandKind::Input(seq),
                        input_generation: Some(0)
                    })
                    .is_ok()
            );
        }
        let mut pending = VecDeque::new();
        let mut stdout = std::io::Cursor::new(b"{\"type\":\"input_ack\",\"seq\":1}\n".to_vec());
        let mut framer = Framer::default();
        let mut bytes = [0u8; 8192];
        let (_, read_stdout, next, priority) =
            next_turn(&output, &mut pending, &urgent, &receive).unwrap();
        assert!(!priority);
        let item = next.unwrap();
        // This is the real run-loop ordering: command result is queued before
        // the stdout decision, while further ordinary commands remain queued.
        pending.push_back(Event::Sent(item.kind, Outcome::Sent));
        assert!(read_stdout);
        let n = stdout.read(&mut bytes).unwrap();
        pending.extend(
            framer
                .push(&bytes[..n])
                .unwrap()
                .into_iter()
                .map(Event::Line),
        );
        assert!(matches!(
            pending.pop_front(),
            Some(Event::Sent(CommandKind::Input(1), Outcome::Sent))
        ));
        assert!(
            matches!(pending.pop_front(),Some(Event::Line(line)) if line.as_slice()==b"{\"type\":\"input_ack\",\"seq\":1}")
        );
        assert!(matches!(
            receive.try_recv(),
            Ok(Queued {
                kind: CommandKind::Input(2),
                ..
            })
        ));
    }
    #[tokio::test]
    async fn actual_turn_preserves_stdout_opportunity_for_priority_off() {
        let (output, _observer) = async_mpsc::channel(8);
        let (_input, receive) = mpsc::sync_channel(1);
        let (priority, urgent) = mpsc::sync_channel(1);
        assert!(
            priority
                .try_send(Queued {
                    line: vec![],
                    kind: CommandKind::Control(9),
                    input_generation: Some(1)
                })
                .is_ok()
        );
        let mut pending = VecDeque::new();
        let (_, read_stdout, next, is_priority) =
            next_turn(&output, &mut pending, &urgent, &receive).unwrap();
        assert!(is_priority);
        assert!(read_stdout);
        assert!(matches!(
            next,
            Ok(Queued {
                kind: CommandKind::Control(9),
                ..
            })
        ));
    }
    #[tokio::test]
    async fn closed_observer_is_not_treated_as_temporary_backpressure() {
        let (send, recv) = async_mpsc::channel(1);
        drop(recv);
        let mut pending = VecDeque::from([Event::Line(b"{}".to_vec())]);
        assert!(flush_one(&send, &mut pending).is_err());
    }
}
