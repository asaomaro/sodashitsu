//! One owned settings-window voice operation. All filesystem and child work runs off the UI thread.
use crate::voice_profile::Profile;
use sodashitsu_protocol::voice_speakers::{self, Speaker};
use std::{
    fs::File,
    io::{self, Read},
    path::PathBuf,
    process::Stdio,
    sync::{Arc, Condvar, Mutex},
    thread,
    time::{Duration, Instant},
};
use tokio::sync::watch;

const SAMPLE: &str = "こんにちは。操舵室の音声です。";

#[derive(Clone, Copy, Debug)]
pub enum Operation {
    Speakers,
    Preview { speaker: Option<u32> },
}
#[derive(Clone, Debug)]
pub struct Start {
    pub id: u64,
    pub epoch: u64,
    pub profile: PathBuf,
    pub operation: Operation,
}
#[derive(Clone, Debug)]
pub enum ResultValue {
    Speakers {
        default_speaker: u32,
        rows: Vec<Speaker>,
    },
    Preview,
}
#[derive(Clone, Debug)]
pub enum Update {
    Idle,
    Running {
        id: u64,
        epoch: u64,
    },
    Stopping {
        id: u64,
        epoch: u64,
        waiting: bool,
    },
    Finished {
        id: u64,
        epoch: u64,
        result: Result<ResultValue, &'static str>,
    },
    Closed,
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn invalidated_request_cannot_start_and_close_stops_acceptance() {
        let (owner, _updates) = Owner::new();
        owner.invalidate(7);
        let stale = Start {
            id: 1,
            epoch: 6,
            profile: "/nonexistent".into(),
            operation: Operation::Speakers,
        };
        assert!(!owner.start(stale));
        owner.close();
        let after_close = Start {
            id: 2,
            epoch: 7,
            profile: "/nonexistent".into(),
            operation: Operation::Speakers,
        };
        assert!(!owner.start(after_close));
    }

    #[test]
    fn invalidation_before_execution_wins_over_profile_validation() {
        let shared = Shared {
            state: Mutex::new(State {
                epoch: 2,
                pending: None,
                busy: true,
                closed: false,
                receipt: None,
            }),
            changed: Condvar::new(),
        };
        let (updates, _) = watch::channel(Update::Idle);
        let request = Start {
            id: 4,
            epoch: 1,
            profile: "relative".into(),
            operation: Operation::Speakers,
        };
        assert!(matches!(
            execute(&shared, &updates, &request),
            Err("停止しました。")
        ));
    }

    #[tokio::test]
    async fn acknowledgement_releases_only_the_matching_completed_operation() {
        let (owner, mut updates) = Owner::new();
        assert!(owner.start(Start {
            id: 1,
            epoch: 0,
            profile: "/nonexistent".into(),
            operation: Operation::Speakers
        }));
        loop {
            if matches!(
                *updates.borrow_and_update(),
                Update::Finished {
                    id: 1,
                    epoch: 0,
                    ..
                }
            ) {
                break;
            }
            updates.changed().await.unwrap();
        }
        assert!(!owner.acknowledge(2, 0));
        assert!(!owner.start(Start {
            id: 2,
            epoch: 0,
            profile: "/nonexistent".into(),
            operation: Operation::Speakers
        }));
        assert!(owner.acknowledge(1, 0));
        assert!(owner.start(Start {
            id: 2,
            epoch: 0,
            profile: "/nonexistent".into(),
            operation: Operation::Speakers
        }));
        assert!(!owner.acknowledge(1, 0));
        assert!(!owner.start(Start {
            id: 3,
            epoch: 0,
            profile: "/nonexistent".into(),
            operation: Operation::Speakers
        }));
        owner.close();
    }
}

#[cfg(test)]
mod receipt_regression {
    use super::*;

    #[tokio::test]
    async fn close_retains_accepted_operation_result_after_channel_end() {
        let (owner, mut updates) = Owner::new();
        assert!(owner.start(Start {
            id: 42,
            epoch: 0,
            profile: "/nonexistent".into(),
            operation: Operation::Speakers,
        }));
        owner.close();
        while updates.changed().await.is_ok() {
            updates.borrow_and_update();
        }
        assert!(matches!(
            &*updates.borrow(),
            Update::Finished {
                id: 42,
                epoch: 0,
                result: Err(_)
            }
        ));
    }
}
struct State {
    epoch: u64,
    pending: Option<Start>,
    busy: bool,
    closed: bool,
    receipt: Option<(u64, u64)>,
}
struct Shared {
    state: Mutex<State>,
    changed: Condvar,
}
pub struct Owner {
    shared: Arc<Shared>,
}
impl Owner {
    pub fn new() -> (Self, watch::Receiver<Update>) {
        let shared = Arc::new(Shared {
            state: Mutex::new(State {
                epoch: 0,
                pending: None,
                busy: false,
                closed: false,
                receipt: None,
            }),
            changed: Condvar::new(),
        });
        let (updates, receiver) = watch::channel(Update::Idle);
        let worker = shared.clone();
        thread::spawn(move || run(worker, updates));
        (Self { shared }, receiver)
    }
    pub fn start(&self, request: Start) -> bool {
        let mut state = self.shared.state.lock().expect("settings voice state");
        if state.closed || state.busy || request.epoch != state.epoch {
            return false;
        }
        state.busy = true;
        state.pending = Some(request);
        self.shared.changed.notify_one();
        true
    }
    /// Invalidate earlier operations before issuing any new request.
    pub fn invalidate(&self, epoch: u64) {
        let mut state = self.shared.state.lock().expect("settings voice state");
        state.epoch = epoch;
        self.shared.changed.notify_one();
    }
    /// Release a completed operation only after its matching result has been consumed.
    /// Clone the watch update and drop its borrow before calling any Owner method.
    pub fn acknowledge(&self, id: u64, epoch: u64) -> bool {
        let mut state = self.shared.state.lock().expect("settings voice state");
        if state.receipt != Some((id, epoch)) {
            return false;
        }
        state.receipt = None;
        state.busy = false;
        self.shared.changed.notify_one();
        true
    }
    pub fn close(&self) {
        let mut state = self.shared.state.lock().expect("settings voice state");
        state.closed = true;
        self.shared.changed.notify_one();
    }
}
impl Drop for Owner {
    fn drop(&mut self) {
        self.close();
    }
}

fn cancelled(shared: &Shared, epoch: u64) -> bool {
    let state = shared.state.lock().expect("settings voice state");
    state.closed || state.epoch != epoch
}
fn run(shared: Arc<Shared>, updates: watch::Sender<Update>) {
    loop {
        let request = {
            let mut state = shared.state.lock().expect("settings voice state");
            while state.pending.is_none() && !state.closed {
                state = shared.changed.wait(state).expect("settings voice state");
            }
            if state.pending.is_none() && state.closed {
                if state.receipt.is_none() {
                    updates.send_replace(Update::Closed);
                }
                return;
            }
            state.pending.take().expect("pending voice operation")
        };
        let id = request.id;
        let epoch = request.epoch;
        updates.send_replace(Update::Running { id, epoch });
        let result = execute(&shared, &updates, &request);
        {
            let mut state = shared.state.lock().expect("settings voice state");
            state.receipt = Some((id, epoch));
            updates.send_replace(Update::Finished { id, epoch, result });
        }
    }
}

fn execute(
    shared: &Shared,
    updates: &watch::Sender<Update>,
    request: &Start,
) -> Result<ResultValue, &'static str> {
    if cancelled(shared, request.epoch) {
        return Err("停止しました。");
    }
    let profile = Profile::load(&request.profile)?;
    if cancelled(shared, request.epoch) {
        return Err("停止しました。");
    }
    let (text, speaker, deadline) = match request.operation {
        Operation::Speakers => (None, None, Duration::from_secs(80)),
        Operation::Preview { speaker } => (Some(SAMPLE), speaker, Duration::from_secs(330)),
    };
    if speaker.is_some_and(|id| id > i32::MAX as u32) {
        return Err("話者が不正です。");
    }
    let mut command = profile
        .command(text, speaker)
        .map_err(|_| "音声を開始できません。")?;
    let mut reader = if text.is_none() {
        let (read, write) =
            nix::unistd::pipe2(nix::fcntl::OFlag::O_NONBLOCK | nix::fcntl::OFlag::O_CLOEXEC)
                .map_err(|_| "音声パイプを作れません。")?;
        command.stdout(Stdio::from(write));
        Some(File::from(read))
    } else {
        None
    };
    // Serialize start against invalidation so an already-observed stop cannot start a child.
    let mut child = {
        let state = shared.state.lock().expect("settings voice state");
        if state.closed || state.epoch != request.epoch {
            return Err("停止しました。");
        }
        command.spawn().map_err(|_| "音声を開始できません。")?
    };
    drop(command);
    let started = Instant::now();
    let mut stopped = None;
    let mut bytes = Vec::new();
    let mut eof = reader.is_none();
    let mut failed = false;
    let mut status = None;
    loop {
        if let Some(file) = reader.as_mut() {
            let mut chunk = [0u8; 8192];
            loop {
                match file.read(&mut chunk) {
                    Ok(0) => {
                        eof = true;
                        break;
                    }
                    Ok(count) => {
                        if bytes.len() + count > voice_speakers::MAX_BYTES {
                            failed = true;
                            break;
                        }
                        bytes.extend_from_slice(&chunk[..count]);
                    }
                    Err(error) if error.kind() == io::ErrorKind::WouldBlock => break,
                    Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
                    Err(_) => {
                        failed = true;
                        break;
                    }
                }
            }
        }
        if status.is_none() {
            match child.try_wait() {
                Ok(value) => status = value,
                Err(_) => failed = true,
            }
        }
        if (cancelled(shared, request.epoch) || started.elapsed() >= deadline || failed)
            && stopped.is_none()
        {
            if status.is_none() {
                let _ = nix::sys::signal::kill(
                    nix::unistd::Pid::from_raw(child.id() as i32),
                    nix::sys::signal::Signal::SIGTERM,
                );
            }
            stopped = Some(Instant::now());
            updates.send_replace(Update::Stopping {
                id: request.id,
                epoch: request.epoch,
                waiting: false,
            });
        }
        if let Some(since) = stopped
            && since.elapsed() >= Duration::from_secs(10)
        {
            updates.send_replace(Update::Stopping {
                id: request.id,
                epoch: request.epoch,
                waiting: true,
            });
        }
        if let Some(exit) = status {
            if stopped.is_some() {
                return Err("音声を停止しました。");
            }
            if !exit.success() {
                return Err("音声処理に失敗しました。");
            }
            if eof {
                return if text.is_some() {
                    Ok(ResultValue::Preview)
                } else {
                    let rows = voice_speakers::parse(&bytes).map_err(|_| "話者一覧が不正です。")?;
                    Ok(ResultValue::Speakers {
                        default_speaker: profile.speaker,
                        rows,
                    })
                };
            }
        }
        thread::sleep(Duration::from_millis(20));
    }
}
