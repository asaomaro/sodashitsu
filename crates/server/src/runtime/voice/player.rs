//! Stream a validated WAV to the system ALSA player and own its lifetime.
use super::{REAP_TIME, wire};
use crate::runtime::child_group::{ChildGroup, wait_for_group};
use std::{
    fmt,
    future::ready,
    process::{Command, ExitStatus, Stdio},
    time::Duration,
};
use tokio::{
    io::AsyncWriteExt,
    process::ChildStdin,
    runtime::Handle,
    task::JoinHandle,
    time::{Instant, sleep, timeout, timeout_at},
};

const PLAY_TIME: Duration = Duration::from_secs(130);
const INPUT_ERROR_EXIT_TIME: Duration = Duration::from_millis(100);
const AUDIO_ENV: &[&str] = &[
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
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PlaybackError {
    InvalidDevice,
    InvalidWav,
    Launch,
    Input,
    PlayerExit(ExitStatus),
    Cancelled,
    Timeout,
    Reap,
}

impl fmt::Display for PlaybackError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidDevice => f.write_str("invalid ALSA device name"),
            Self::InvalidWav => f.write_str("invalid WAV for ALSA playback"),
            Self::Launch => f.write_str("could not start ALSA playback (aplay)"),
            Self::Input => f.write_str("could not send the complete WAV to ALSA"),
            Self::PlayerExit(status) => {
                write!(
                    f,
                    "ALSA playback failed ({status}). Check the output device"
                )
            }
            Self::Cancelled => f.write_str("ALSA playback was cancelled"),
            Self::Timeout => f.write_str("ALSA playback timed out"),
            Self::Reap => f.write_str("ALSA player cleanup did not finish"),
        }
    }
}

impl std::error::Error for PlaybackError {}

pub fn validate_device(device: &str) -> Result<(), PlaybackError> {
    if device.trim().is_empty() || device.len() > 4096 || device.contains('\0') {
        return Err(PlaybackError::InvalidDevice);
    }
    Ok(())
}

pub async fn play_wav(
    wav: &[u8],
    device: Option<&str>,
    cancel: impl Future<Output = ()>,
) -> Result<(), PlaybackError> {
    #[cfg(target_os = "macos")]
    {
        struct TempWavGuard(std::path::PathBuf);
        impl Drop for TempWavGuard {
            fn drop(&mut self) {
                let _ = std::fs::remove_file(&self.0);
            }
        }
        if !wire::valid_wav(wav) {
            return Err(PlaybackError::InvalidWav);
        }
        if let Some(device) = device {
            validate_device(device)?;
        }
        let path = std::env::temp_dir().join(format!("soda-voice-{}.wav", uuid::Uuid::new_v4()));
        std::fs::write(&path, wav).map_err(|_| PlaybackError::Launch)?;
        let _guard = TempWavGuard(path.clone());
        let mut child = tokio::process::Command::new("/usr/bin/afplay")
            .arg(&path)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .kill_on_drop(true)
            .spawn()
            .map_err(|_| PlaybackError::Launch)?;
        let outcome = tokio::select! {
            _ = cancel => {
                let _ = child.kill().await;
                Err(PlaybackError::Cancelled)
            }
            _ = tokio::time::sleep(PLAY_TIME) => {
                let _ = child.kill().await;
                Err(PlaybackError::Timeout)
            }
            status = child.wait() => match status {
                Ok(s) if s.success() => Ok(()),
                Ok(s) => Err(PlaybackError::PlayerExit(s)),
                Err(_) => Err(PlaybackError::Reap),
            }
        };
        return outcome;
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    let command = {
        let mut command = Command::new("aplay");
        command.arg("-q").env_clear().envs(
            AUDIO_ENV
                .iter()
                .filter_map(|&name| std::env::var_os(name).map(|value| (name, value))),
        );
        if let Some(device) = device {
            validate_device(device)?;
            command.arg("-D").arg(device);
        }
        command
    };
    #[cfg(windows)]
    let command = {
        if let Some(device) = device {
            validate_device(device)?;
        }
        let mut command = Command::new("powershell.exe");
        command.args([
            "-NoProfile",
            "-NonInteractive",
            "-Command",
            "$in=[Console]::OpenStandardInput();$ms=New-Object System.IO.MemoryStream;$in.CopyTo($ms);$ms.Position=0;$sp=New-Object System.Media.SoundPlayer($ms);$sp.PlaySync()",
        ]);
        command
    };
    #[cfg(not(any(unix, windows)))]
    let command = {
        let _ = device;
        Command::new("aplay")
    };
    #[cfg(not(target_os = "macos"))]
    play(command, wav, cancel, Instant::now() + PLAY_TIME).await
}

async fn play(
    mut command: Command,
    wav: &[u8],
    cancel: impl Future<Output = ()>,
    deadline: Instant,
) -> Result<(), PlaybackError> {
    if !wire::valid_wav(wav) {
        return Err(PlaybackError::InvalidWav);
    }
    tokio::pin!(cancel);
    tokio::select! {
        biased;
        _ = &mut cancel => return Err(PlaybackError::Cancelled),
        _ = ready(()) => {}
    }
    if Instant::now() >= deadline {
        return Err(PlaybackError::Timeout);
    }

    command
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        command.process_group(0);
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x0800_0000);
    }
    let mut child = command.spawn().map_err(|_| PlaybackError::Launch)?;
    let input = child.stdin.take();
    let mut player = Player::new(child);
    let input = input
        .ok_or(PlaybackError::Input)
        .and_then(|pipe| ChildStdin::from_std(pipe).map_err(|_| PlaybackError::Input));
    let outcome = match input {
        Ok(input) => tokio::select! {
            biased;
            _ = &mut cancel => Err(PlaybackError::Cancelled),
            result = play_before_deadline(deadline, player.send(input, wav)) => result,
        },
        Err(error) => Err(error),
    };

    // Let cancellation win before reporting success, including while awaiting
    // the final reap. The same join handle survives this select.
    let mut reap = player.reap();
    let reap_deadline = Instant::now() + REAP_TIME;
    let status = tokio::select! {
        biased;
        _ = &mut cancel, if outcome.is_ok() => {
            finish(&mut reap, reap_deadline).await?;
            return Err(PlaybackError::Cancelled);
        }
        result = finish(&mut reap, reap_deadline) => result?,
    };
    let complete = outcome?;
    if !status.success() {
        return Err(PlaybackError::PlayerExit(status));
    }
    if !complete {
        return Err(PlaybackError::Input);
    }
    Ok(())
}

async fn play_before_deadline(
    deadline: Instant,
    deliver: impl Future<Output = Result<bool, PlaybackError>>,
) -> Result<bool, PlaybackError> {
    let result = timeout_at(deadline, deliver).await;
    if Instant::now() >= deadline {
        return Err(PlaybackError::Timeout);
    }
    result.unwrap_or(Err(PlaybackError::Timeout))
}

struct Player {
    group: Option<ChildGroup>,
    runtime: Handle,
}

impl Player {
    fn new(child: std::process::Child) -> Self {
        Self {
            group: Some(ChildGroup::new(child)),
            runtime: Handle::current(),
        }
    }

    async fn send(&mut self, mut input: ChildStdin, wav: &[u8]) -> Result<bool, PlaybackError> {
        let group = self.group.as_mut().expect("player still owns its process");
        let delivered = {
            let write = async move { input.write_all(wav).await };
            tokio::select! {
                biased;
                result = write => result.is_ok(),
                result = wait_player(group) => {
                    result?;
                    return Ok(false);
                }
            }
        };
        if delivered {
            wait_player(group).await?;
            return Ok(true);
        }
        // A device error can close the pipe just before aplay exits. Give it
        // time to report that status, then stop any player still holding on.
        timeout(INPUT_ERROR_EXIT_TIME, wait_player(group))
            .await
            .map_err(|_| PlaybackError::Input)??;
        Ok(false)
    }

    fn reap(&mut self) -> JoinHandle<std::io::Result<ExitStatus>> {
        let mut group = self.group.take().expect("player still owns its process");
        self.runtime
            .spawn_blocking(move || group.finish_after_group(wait_for_group))
    }
}

impl Drop for Player {
    fn drop(&mut self) {
        if self.group.is_some() {
            self.reap();
        }
    }
}

async fn finish(
    reap: &mut JoinHandle<std::io::Result<ExitStatus>>,
    deadline: Instant,
) -> Result<ExitStatus, PlaybackError> {
    timeout_at(deadline, reap)
        .await
        .map_err(|_| PlaybackError::Reap)?
        .map_err(|_| PlaybackError::Reap)?
        .map_err(|_| PlaybackError::Reap)
}

async fn wait_player(group: &mut ChildGroup) -> Result<(), PlaybackError> {
    while !group.exited().map_err(|_| PlaybackError::Reap)? {
        sleep(Duration::from_millis(10)).await;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{fs, future::pending, path::Path};

    fn wav() -> Vec<u8> {
        let data = 512u32 * 1024;
        let mut bytes = b"RIFF".to_vec();
        bytes.extend((data + 36).to_le_bytes());
        bytes.extend(b"WAVEfmt ");
        bytes.extend(16u32.to_le_bytes());
        bytes.extend(1u16.to_le_bytes());
        bytes.extend(1u16.to_le_bytes());
        bytes.extend(24000u32.to_le_bytes());
        bytes.extend(48000u32.to_le_bytes());
        bytes.extend(2u16.to_le_bytes());
        bytes.extend(16u16.to_le_bytes());
        bytes.extend(b"data");
        bytes.extend(data.to_le_bytes());
        bytes.resize((data + 44) as usize, 27);
        bytes
    }

    fn shell(directory: &Path, script: &str) -> Command {
        let mut command = Command::new("/bin/sh");
        command.args(["-c", script]).current_dir(directory);
        command
    }

    #[tokio::test]
    async fn invalid_or_expired_playback_never_starts_the_player() {
        let dir = tempfile::tempdir().unwrap();
        let player = || shell(dir.path(), "touch started");
        let now = Instant::now();
        assert_eq!(
            play(player(), b"invalid", pending(), now + PLAY_TIME).await,
            Err(PlaybackError::InvalidWav)
        );
        assert_eq!(
            play(player(), &wav(), ready(()), now + PLAY_TIME).await,
            Err(PlaybackError::Cancelled)
        );
        assert_eq!(
            play(player(), &wav(), pending(), now).await,
            Err(PlaybackError::Timeout)
        );
        assert!(!dir.path().join("started").exists());
    }

    #[tokio::test]
    async fn playback_requires_the_complete_input_and_successful_exit() {
        let dir = tempfile::tempdir().unwrap();
        let wav = wav();
        let player = shell(dir.path(), "cat > capture");
        let deadline = Instant::now() + Duration::from_secs(3);
        assert_eq!(play(player, &wav, pending(), deadline).await, Ok(()));
        assert_eq!(fs::read(dir.path().join("capture")).unwrap(), wav);

        let fail = shell(dir.path(), "exit 17");
        assert!(matches!(
            play(fail, &wav, pending(), deadline).await,
            Err(PlaybackError::PlayerExit(status)) if status.code() == Some(17)
        ));
        let partial = shell(dir.path(), "exit 0");
        assert_eq!(
            play(partial, &wav, pending(), deadline).await,
            Err(PlaybackError::Input)
        );
    }

    #[tokio::test(start_paused = true)]
    async fn deadline_wins_when_playback_finishes_on_the_same_tick() {
        let deadline = Instant::now() + Duration::from_secs(3);
        let deliver = async {
            tokio::time::sleep_until(deadline).await;
            Ok(true)
        };
        assert_eq!(
            play_before_deadline(deadline, deliver).await,
            Err(PlaybackError::Timeout)
        );
    }

    #[tokio::test]
    async fn closed_input_stops_a_player_that_keeps_running() {
        let dir = tempfile::tempdir().unwrap();
        let player = shell(dir.path(), "echo $$ >pid; exec 0<&-; exec /bin/sleep 60");
        assert_eq!(
            play(
                player,
                &wav(),
                pending(),
                Instant::now() + Duration::from_secs(2)
            )
            .await,
            Err(PlaybackError::Input)
        );
        assert!(!proc_path(&dir.path().join("pid")).exists());
    }

    #[tokio::test]
    async fn timing_out_or_dropping_playback_reaps_the_real_player() {
        let dir = tempfile::tempdir().unwrap();
        let player = || shell(dir.path(), "echo $$ >pid; exec /bin/sleep 60");
        let wav = wav();
        tokio::time::timeout(Duration::from_secs(5), async {
            assert_eq!(
                play(
                    player(),
                    &wav,
                    pending(),
                    Instant::now() + Duration::from_millis(700)
                )
                .await,
                Err(PlaybackError::Timeout)
            );
        })
        .await
        .unwrap();
        let pid = dir.path().join("pid");
        let parent = proc_path(&pid);
        assert!(!parent.exists());
        fs::remove_file(&pid).unwrap();

        let mut request = Box::pin(play(player(), &wav, pending(), Instant::now() + PLAY_TIME));
        tokio::select! {
            result = &mut request => panic!("player unexpectedly finished: {result:?}"),
            () = async {
                tokio::time::timeout(Duration::from_secs(3), async {
                    while !fs::read_to_string(&pid).is_ok_and(|v| !v.trim().is_empty()) {
                        sleep(Duration::from_millis(5)).await;
                    }
                }).await.unwrap();
            } => {},
        }
        let parent = proc_path(&pid);
        assert!(parent.exists());
        drop(request);
        tokio::time::timeout(Duration::from_secs(3), async {
            while parent.exists() {
                sleep(Duration::from_millis(5)).await;
            }
        })
        .await
        .unwrap();
    }

    fn proc_path(pid: &Path) -> std::path::PathBuf {
        let pid = fs::read_to_string(pid).unwrap();
        Path::new("/proc").join(pid.trim())
    }
}
