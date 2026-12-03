//! Owns the one local voice process and its bounded pending announcement.
use serde::Deserialize;
use sodashitsu_protocol::desktop_reminders::{Arrival, Snapshot};
use std::{
    fs,
    io::Read,
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    sync::{Arc, Condvar, Mutex},
    thread,
    time::Duration,
};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Profile {
    schema: u8,
    python: PathBuf,
    assets_dir: PathBuf,
    runtime_dir: PathBuf,
    data_dir: PathBuf,
    core_version: String,
    speaker: u32,
    python_path: Option<PathBuf>,
    device: Option<String>,
}
impl Profile {
    fn load(path: &Path) -> Result<Self, &'static str> {
        if !path.is_absolute() {
            return Err("音声設定のパスは絶対パスで指定してください。");
        }
        let fd = nix::fcntl::open(
            path,
            nix::fcntl::OFlag::O_RDONLY
                | nix::fcntl::OFlag::O_NOFOLLOW
                | nix::fcntl::OFlag::O_NONBLOCK
                | nix::fcntl::OFlag::O_CLOEXEC,
            nix::sys::stat::Mode::empty(),
        )
        .map_err(|_| "音声設定を開けません。")?;
        let mut file = fs::File::from(fd);
        let meta = file.metadata().map_err(|_| "音声設定を読めません。")?;
        if !meta.is_file() || meta.len() > 8192 {
            return Err("音声設定は8 KiB以下の通常ファイルにしてください。");
        }
        let mut bytes = Vec::new();
        file.by_ref()
            .take(8193)
            .read_to_end(&mut bytes)
            .map_err(|_| "音声設定を読めません。")?;
        if bytes.len() > 8192 {
            return Err("音声設定が大きすぎます。");
        }
        let profile: Self = serde_json::from_slice(&bytes).map_err(|_| "音声設定が不正です。")?;
        if profile.schema != 1
            || ![
                &profile.python,
                &profile.assets_dir,
                &profile.runtime_dir,
                &profile.data_dir,
            ]
            .iter()
            .all(|p| p.is_absolute())
            || profile
                .python_path
                .as_ref()
                .is_some_and(|p| !p.is_absolute())
            || profile.core_version.is_empty()
            || profile.core_version.len() > 64
            || !profile
                .core_version
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b".-".contains(&b))
            || profile.speaker > i32::MAX as u32
            || profile
                .device
                .as_ref()
                .is_some_and(|v| v.trim().is_empty() || v.len() > 4096 || v.contains('\0'))
        {
            return Err("音声設定が不正です。");
        }
        Ok(profile)
    }
    fn spawn(&self, text: &str) -> std::io::Result<Child> {
        let soda = std::env::current_exe()?.with_file_name("soda");
        let mut cmd = Command::new(soda);
        cmd.arg("voice")
            .arg("speak")
            .arg("--python")
            .arg(&self.python)
            .arg("--assets-dir")
            .arg(&self.assets_dir)
            .arg("--runtime-dir")
            .arg(&self.runtime_dir)
            .arg("--data-dir")
            .arg(&self.data_dir)
            .arg("--core-version")
            .arg(&self.core_version)
            .arg("--speaker")
            .arg(self.speaker.to_string())
            .arg("--text")
            .arg(text);
        if let Some(path) = &self.python_path {
            cmd.arg("--python-path").arg(path);
        }
        if let Some(device) = &self.device {
            cmd.arg("--device").arg(device);
        }
        cmd.env_clear();
        for key in [
            "PATH",
            "HOME",
            "ALSA_CONFIG_PATH",
            "ALSA_CONFIG_DIR",
            "XDG_CONFIG_HOME",
            "XDG_RUNTIME_DIR",
            "XDG_DATA_HOME",
            "XDG_DATA_DIRS",
            "PIPEWIRE_RUNTIME_DIR",
            "PIPEWIRE_REMOTE",
            "PULSE_RUNTIME_PATH",
            "PULSE_SERVER",
            "PULSE_COOKIE",
            "PULSE_CLIENTCONFIG",
        ] {
            if let Some(value) = std::env::var_os(key) {
                cmd.env(key, value);
            }
        }
        cmd.stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
    }
}

pub enum Event {
    Snapshot(Snapshot),
    Disconnected,
    Enabled(bool),
    Muted(bool),
    Stop,
    Shutdown,
}

struct State {
    enabled: bool,
    muted: bool,
    baseline: Option<u64>,
    pending: Option<(usize, Arrival)>,
    cancel_epoch: u64,
    shutdown: bool,
    active: bool,
    status: String,
    profile_error: Option<String>,
}
impl State {
    fn new(profile_error: Option<String>) -> Self {
        let status = profile_error
            .clone()
            .unwrap_or_else(|| "音声は無効です。".into());
        Self {
            enabled: false,
            muted: false,
            baseline: None,
            pending: None,
            cancel_epoch: 0,
            shutdown: false,
            active: false,
            status,
            profile_error,
        }
    }
    fn idle_status(&self) -> String {
        if let Some(error) = &self.profile_error {
            error.clone()
        } else if !self.enabled {
            "音声は無効です。".into()
        } else if self.muted {
            "音声はミュート中です。".into()
        } else if self.baseline.is_none() {
            "音声は接続待ちです。".into()
        } else {
            "音声は待機中です。".into()
        }
    }
    fn cancel(&mut self) {
        self.pending = None;
        self.cancel_epoch = self.cancel_epoch.wrapping_add(1);
        self.status = if self.active {
            "音声を停止中です。".into()
        } else {
            self.idle_status()
        };
    }
    fn update(&mut self, event: Event) {
        if self.shutdown {
            return;
        }
        match event {
            Event::Snapshot(snapshot) => {
                if let Some(previous) = self.baseline {
                    if snapshot.revision >= previous
                        && self.enabled
                        && !self.muted
                        && self.profile_error.is_none()
                    {
                        let mut count = 0usize;
                        let mut latest: Option<&Arrival> = None;
                        for arrival in snapshot
                            .inbox
                            .iter()
                            .filter(|a| a.arrival_revision > previous)
                        {
                            count += 1;
                            if latest.is_none_or(|old| {
                                (arrival.arrived_at_ms, arrival.id) > (old.arrived_at_ms, old.id)
                            }) {
                                latest = Some(arrival);
                            }
                        }
                        if let Some(latest) = latest {
                            let count =
                                count.saturating_add(self.pending.as_ref().map_or(0, |v| v.0));
                            let latest = self
                                .pending
                                .as_ref()
                                .map(|v| &v.1)
                                .filter(|old| {
                                    (old.arrived_at_ms, old.id) > (latest.arrived_at_ms, latest.id)
                                })
                                .unwrap_or(latest);
                            self.pending = Some((count, latest.clone()));
                        }
                    }
                }
                self.baseline = Some(
                    self.baseline
                        .map_or(snapshot.revision, |v| v.max(snapshot.revision)),
                );
                if !self.active && self.status == "音声は接続待ちです。" {
                    self.status = self.idle_status();
                }
            }
            Event::Disconnected => {
                self.baseline = None;
                self.cancel();
            }
            Event::Enabled(v) => {
                self.enabled = v;
                if !v {
                    self.cancel();
                } else if !self.active {
                    self.status = self.idle_status();
                }
            }
            Event::Muted(v) => {
                self.muted = v;
                if v {
                    self.cancel();
                } else if !self.active {
                    self.status = self.idle_status();
                }
            }
            Event::Stop => self.cancel(),
            Event::Shutdown => {
                self.shutdown = true;
                self.cancel();
            }
        }
    }
}
struct Shared {
    state: Mutex<State>,
    changed: Condvar,
}
#[derive(Clone)]
pub struct Sender(Arc<Shared>);
impl Sender {
    pub fn send(&self, event: Event) {
        self.0.state.lock().expect("voice state").update(event);
        self.0.changed.notify_one();
    }
    pub fn status(&self) -> String {
        self.0.state.lock().expect("voice state").status.clone()
    }
}
pub struct Voice {
    pub events: Sender,
    thread: thread::JoinHandle<()>,
}
impl Voice {
    pub fn start(path: Option<PathBuf>) -> Self {
        let profile = path.as_deref().map(Profile::load).transpose();
        let error = match &profile {
            Ok(Some(_)) => None,
            Ok(None) => Some("音声設定がありません。".into()),
            Err(error) => Some((*error).into()),
        };
        let events = Sender(Arc::new(Shared {
            state: Mutex::new(State::new(error)),
            changed: Condvar::new(),
        }));
        let owner = events.clone();
        let thread = thread::spawn(move || run(profile.ok().flatten(), owner));
        Self { events, thread }
    }
    pub fn shutdown(self) -> bool {
        self.events.send(Event::Shutdown);
        self.thread.join().is_ok()
    }
}
fn clipped(value: &str, limit: usize) -> String {
    let value = value.replace(['\n', '\r'], " ");
    let end = (0..=value.len().min(limit))
        .rev()
        .find(|&i| value.is_char_boundary(i))
        .unwrap_or(0);
    value[..end].to_owned()
}
fn announcement(count: usize, item: &Arrival) -> String {
    let prefix = if count > 1 {
        format!("お知らせです。{count}件の新着があります。")
    } else {
        "お知らせです。".to_owned()
    };
    format!(
        "{prefix}{}。{}",
        clipped(&item.title, 128),
        clipped(&item.body, 384)
    )
}
fn run(profile: Option<Profile>, sender: Sender) {
    let mut child: Option<(Child, u64)> = None;
    loop {
        if let Some((active, epoch)) = child.as_mut() {
            let observed_epoch = *epoch;
            let cancel = {
                let state = sender.0.state.lock().expect("voice state");
                state.shutdown || state.cancel_epoch != observed_epoch
            };
            if cancel {
                // The CLI owns and reaps its Python and ALSA descendants.
                if matches!(active.try_wait(), Ok(None)) {
                    let _ = nix::sys::signal::kill(
                        nix::unistd::Pid::from_raw(active.id() as i32),
                        nix::sys::signal::Signal::SIGTERM,
                    );
                }
                match active.wait() {
                    Ok(_) => {
                        child = None;
                        let mut state = sender.0.state.lock().expect("voice state");
                        state.active = false;
                        state.status = state.idle_status();
                    }
                    Err(_) => {
                        sender.0.state.lock().expect("voice state").status =
                            "音声の停止を確認できません。".into();
                    }
                }
            } else {
                match active.try_wait() {
                    Ok(Some(result)) => {
                        child = None;
                        let mut state = sender.0.state.lock().expect("voice state");
                        state.active = false;
                        // A control event may have arrived since the check above.
                        state.status = if state.cancel_epoch != observed_epoch {
                            state.idle_status()
                        } else if result.success() {
                            "音声の再生が終わりました。".into()
                        } else {
                            "音声を再生できません。".into()
                        };
                    }
                    Err(_) => {
                        let mut state = sender.0.state.lock().expect("voice state");
                        state.status = "音声の終了を確認できません。".into();
                        state.cancel_epoch = state.cancel_epoch.wrapping_add(1);
                    }
                    Ok(None) => {}
                }
            }
        }
        if child.is_none() {
            let mut state = sender.0.state.lock().expect("voice state");
            while !state.shutdown
                && !(state.enabled
                    && !state.muted
                    && state.baseline.is_some()
                    && state.pending.is_some()
                    && profile.is_some())
            {
                state = sender.0.changed.wait(state).expect("voice state");
            }
            if state.shutdown {
                break;
            }
            if state.enabled && !state.muted && state.baseline.is_some() {
                if let (Some(profile), Some((count, latest))) = (&profile, state.pending.take()) {
                    match profile.spawn(&announcement(count, &latest)) {
                        Ok(active) => {
                            let epoch = state.cancel_epoch;
                            state.active = true;
                            state.status = "音声を再生中です。".into();
                            child = Some((active, epoch));
                        }
                        Err(_) => {
                            state.status = "音声を開始できません。".into();
                        }
                    }
                }
            }
        }
        if child.is_some() {
            thread::sleep(Duration::from_millis(30));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn snapshot(revision: u64) -> Snapshot {
        Snapshot {
            revision,
            reservations: vec![],
            inbox: if revision == 0 {
                vec![]
            } else {
                vec![Arrival {
                    id: uuid::Uuid::from_u128(revision as u128),
                    due_at_ms: 1,
                    title: "題".into(),
                    body: "本文".into(),
                    arrived_at_ms: revision,
                    arrival_revision: revision,
                }]
            },
        }
    }
    #[test]
    fn bounded_mailbox_preserves_latest_control_and_accumulates_new_arrivals() {
        let sender = Sender(Arc::new(Shared {
            state: Mutex::new(State::new(None)),
            changed: Condvar::new(),
        }));
        sender.send(Event::Snapshot(snapshot(1))); // Initial baseline.
        sender.send(Event::Enabled(true));
        sender.send(Event::Snapshot(snapshot(2)));
        sender.send(Event::Snapshot(snapshot(2))); // Repeated GET is not new.
        sender.send(Event::Snapshot(snapshot(3)));
        {
            let state = sender.0.state.lock().unwrap();
            assert_eq!(state.pending.as_ref().unwrap().0, 2);
            assert_eq!(state.pending.as_ref().unwrap().1.arrival_revision, 3);
        }
        for revision in 4..10004 {
            sender.send(Event::Snapshot(snapshot(revision)));
        }
        let epoch = {
            let mut state = sender.0.state.lock().unwrap();
            assert_eq!(state.pending.as_ref().unwrap().0, 10002);
            assert_eq!(state.pending.as_ref().unwrap().1.arrival_revision, 10003);
            state.active = true;
            state.cancel_epoch
        };
        sender.send(Event::Disconnected);
        sender.send(Event::Snapshot(snapshot(10004))); // Reconnect is baseline, not a new arrival.
        {
            let state = sender.0.state.lock().unwrap();
            assert_ne!(state.cancel_epoch, epoch);
            assert!(state.pending.is_none());
            assert_eq!(state.baseline, Some(10004));
        }
        sender.send(Event::Snapshot(snapshot(10005)));
        sender.send(Event::Stop);
        sender.send(Event::Snapshot(snapshot(10006)));
        sender.send(Event::Muted(true));
        sender.send(Event::Snapshot(snapshot(10007)));
        sender.send(Event::Muted(false));
        sender.send(Event::Snapshot(snapshot(10008)));
        {
            let mut state = sender.0.state.lock().unwrap();
            assert_eq!(state.pending.as_ref().unwrap().0, 1);
            assert_eq!(state.pending.as_ref().unwrap().1.arrival_revision, 10008);
            assert_eq!(state.baseline, Some(10008));
            state.active = false;
        }
        sender.send(Event::Enabled(false));
        assert_eq!(sender.status(), "音声は無効です。");
        sender.send(Event::Snapshot(snapshot(10009)));
        sender.send(Event::Enabled(true));
        assert!(sender.0.state.lock().unwrap().pending.is_none());
        sender.send(Event::Muted(true));
        assert_eq!(sender.status(), "音声はミュート中です。");
        sender.send(Event::Shutdown);
        sender.send(Event::Snapshot(snapshot(10010)));
        assert!(sender.0.state.lock().unwrap().pending.is_none());
    }
    #[test]
    fn truncation_respects_utf8_and_normalizes_lines() {
        let input = format!("{}\n終", "あ".repeat(50));
        let text = clipped(&input, 128);
        assert_eq!(text.len(), 126);
        assert!(!text.contains('\n'));
        assert_eq!(clipped("a\nb\rc", 20), "a b c");
    }
}
