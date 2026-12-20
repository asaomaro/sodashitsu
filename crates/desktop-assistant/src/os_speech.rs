//! Cross-platform OS speech synthesis (`T10.03.os-speech`).
//!
//! Uses real OS TTS engines (Windows SAPI via PowerShell `System.Speech.Synthesis.SpeechSynthesizer`
//! with Base64-encoded UTF-8 arguments; Linux `spd-say` / `espeak-ng` / `espeak` with fixed argv),
//! bounded input validation, non-overwrite WAV output protection, and immediate stop with child
//! process reaping. Zero `unsafe` code.

use serde::{Deserialize, Serialize};
use std::{
    fs,
    io::{self, BufRead, Write},
    path::{Path, PathBuf},
    process::{Child, Command, ExitCode, Stdio},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    thread,
    time::{Duration, Instant},
};

pub const MAX_TEXT_BYTES: usize = 4096;
pub const MAX_VOICE_BYTES: usize = 128;
pub const MIN_RATE: i32 = -10;
pub const MAX_RATE: i32 = 10;
pub const DEFAULT_RATE: i32 = 0;
pub const MAX_VOLUME: u8 = 100;
pub const DEFAULT_VOLUME: u8 = 100;
pub const MIN_TIMEOUT_MS: u64 = 1_000;
pub const MAX_TIMEOUT_MS: u64 = 120_000;
pub const DEFAULT_TIMEOUT_MS: u64 = 30_000;

const POLL_INTERVAL: Duration = Duration::from_millis(25);

pub const USAGE: &str = "Usage: soda-desktop-speech --help\n\
       soda-desktop-speech voices\n\
       soda-desktop-speech speak --text TEXT [--voice NAME] [--rate -10..10] [--volume 0..100] [--out-wav PATH] [--timeout-ms 1000..120000]\n\
Send a line containing 'stop' on stdin during 'speak' to stop immediately (exit 0 with status='stopped').";

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct VoiceInfo {
    pub name: String,
    pub culture: String,
    pub enabled: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SpeechRequest {
    pub text: String,
    pub voice: Option<String>,
    pub rate: i32,
    pub volume: u8,
    pub out_wav: Option<PathBuf>,
    pub timeout_ms: u64,
}

impl SpeechRequest {
    pub fn validate(&self) -> Result<(), SpeechError> {
        if self.text.trim().is_empty() {
            return Err(SpeechError::Input("text must not be empty"));
        }
        if self.text.len() > MAX_TEXT_BYTES {
            return Err(SpeechError::Input("text exceeds 4096 UTF-8 bytes"));
        }
        if self
            .text
            .chars()
            .any(|c| c.is_control() && !matches!(c, '\n' | '\r' | '\t'))
        {
            return Err(SpeechError::Input(
                "text contains disallowed control characters",
            ));
        }
        if let Some(voice) = &self.voice {
            if voice.trim().is_empty() {
                return Err(SpeechError::Input("voice name must not be empty"));
            }
            if voice.len() > MAX_VOICE_BYTES {
                return Err(SpeechError::Input("voice name exceeds 128 bytes"));
            }
            if voice.chars().any(char::is_control) {
                return Err(SpeechError::Input(
                    "voice name contains disallowed control characters",
                ));
            }
        }
        if !(MIN_RATE..=MAX_RATE).contains(&self.rate) {
            return Err(SpeechError::Input("rate must be between -10 and 10"));
        }
        if self.volume > MAX_VOLUME {
            return Err(SpeechError::Input("volume must be between 0 and 100"));
        }
        if !(MIN_TIMEOUT_MS..=MAX_TIMEOUT_MS).contains(&self.timeout_ms) {
            return Err(SpeechError::Input(
                "timeout_ms must be between 1000 and 120000",
            ));
        }
        if let Some(path) = &self.out_wav {
            let s = path.as_os_str().to_string_lossy();
            if s.trim().is_empty() || s.contains('\0') {
                return Err(SpeechError::Input("out_wav path is empty or contains NUL"));
            }
        }
        Ok(())
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SpeechError {
    Input(&'static str),
    Unavailable(String),
    Failed(String),
}

impl SpeechError {
    pub fn exit_code(&self) -> u8 {
        match self {
            Self::Input(_) => 2,
            Self::Unavailable(_) | Self::Failed(_) => 1,
        }
    }

    pub fn code(&self) -> &'static str {
        match self {
            Self::Input(_) => "invalid_input",
            Self::Unavailable(_) => "backend_unavailable",
            Self::Failed(_) => "speech_failed",
        }
    }

    pub fn message(&self) -> &str {
        match self {
            Self::Input(m) => m,
            Self::Unavailable(m) | Self::Failed(m) => m,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct SpeechOutcome {
    pub status: &'static str,
    pub backend: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub voice: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub out_wav: Option<String>,
    pub elapsed_ms: u64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CliCommand {
    Help,
    Voices,
    Speak(SpeechRequest),
}

pub fn parse_args(args: &[String]) -> Result<CliCommand, SpeechError> {
    let Some((cmd, rest)) = args.split_first() else {
        return Err(SpeechError::Input(USAGE));
    };
    match cmd.as_str() {
        "--help" | "-h" => {
            if rest.is_empty() {
                Ok(CliCommand::Help)
            } else {
                Err(SpeechError::Input("unexpected arguments after --help"))
            }
        }
        "voices" => {
            if rest.is_empty() {
                Ok(CliCommand::Voices)
            } else {
                Err(SpeechError::Input("voices does not accept extra arguments"))
            }
        }
        "speak" => {
            let mut text: Option<String> = None;
            let mut voice: Option<String> = None;
            let mut rate: i32 = DEFAULT_RATE;
            let mut volume: u8 = DEFAULT_VOLUME;
            let mut out_wav: Option<PathBuf> = None;
            let mut timeout_ms: u64 = DEFAULT_TIMEOUT_MS;

            let mut i = 0;
            while i < rest.len() {
                let flag = rest[i].as_str();
                if flag == "--help" || flag == "-h" {
                    return Ok(CliCommand::Help);
                }
                let Some(val) = rest.get(i + 1) else {
                    return Err(SpeechError::Input("missing value for flag"));
                };
                match flag {
                    "--text" => text = Some(val.clone()),
                    "--voice" => voice = Some(val.clone()),
                    "--rate" => {
                        rate = val
                            .parse::<i32>()
                            .map_err(|_| SpeechError::Input("invalid --rate integer"))?;
                    }
                    "--volume" => {
                        volume = val
                            .parse::<u8>()
                            .map_err(|_| SpeechError::Input("invalid --volume integer"))?;
                    }
                    "--out-wav" => out_wav = Some(PathBuf::from(val)),
                    "--timeout-ms" => {
                        timeout_ms = val
                            .parse::<u64>()
                            .map_err(|_| SpeechError::Input("invalid --timeout-ms integer"))?;
                    }
                    _ => return Err(SpeechError::Input("unknown argument for speak")),
                }
                i += 2;
            }

            let req = SpeechRequest {
                text: text.ok_or(SpeechError::Input("--text is required"))?,
                voice,
                rate,
                volume,
                out_wav,
                timeout_ms,
            };
            req.validate()?;
            Ok(CliCommand::Speak(req))
        }
        _ => Err(SpeechError::Input(
            "unknown subcommand (expected voices or speak)",
        )),
    }
}

/// Standard Base64 encoder (RFC 4648) used to pass arbitrary UTF-8 strings to OS scripts
/// without any shell/quoting interpolation.
pub fn encode_base64(input: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(input.len().div_ceil(3) * 4);
    for chunk in input.chunks(3) {
        let b0 = chunk[0] as u32;
        let b1 = if chunk.len() > 1 { chunk[1] as u32 } else { 0 };
        let b2 = if chunk.len() > 2 { chunk[2] as u32 } else { 0 };
        let triple = (b0 << 16) | (b1 << 8) | b2;
        out.push(TABLE[((triple >> 18) & 0x3f) as usize] as char);
        out.push(TABLE[((triple >> 12) & 0x3f) as usize] as char);
        if chunk.len() > 1 {
            out.push(TABLE[((triple >> 6) & 0x3f) as usize] as char);
        } else {
            out.push('=');
        }
        if chunk.len() > 2 {
            out.push(TABLE[(triple & 0x3f) as usize] as char);
        } else {
            out.push('=');
        }
    }
    out
}

/// Pre-execution filesystem boundary check for `--out-wav`:
/// - Parent directory must exist, be a directory, and not be a symlink.
/// - Target path must NOT already exist (including broken symlinks) so existing files are never overwritten.
pub fn validate_out_wav_target(path: &Path) -> Result<(), SpeechError> {
    if path.as_os_str().is_empty() {
        return Err(SpeechError::Input("out_wav path is empty"));
    }
    let parent = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .ok_or_else(|| SpeechError::Failed("out_wav parent directory is missing".into()))?;
    let parent_meta = fs::symlink_metadata(parent)
        .map_err(|_| SpeechError::Failed("out_wav parent directory does not exist".into()))?;
    if parent_meta.file_type().is_symlink() || !parent_meta.is_dir() {
        return Err(SpeechError::Failed(
            "out_wav parent must be a real directory (not a symlink)".into(),
        ));
    }
    match fs::symlink_metadata(path) {
        Ok(_) => Err(SpeechError::Failed(
            "out_wav target already exists (refusing to overwrite)".into(),
        )),
        Err(err) if err.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(_) => Err(SpeechError::Failed(
            "cannot inspect out_wav target path".into(),
        )),
    }
}

fn wait_child_with_stop(
    mut child: Child,
    stop: &Arc<AtomicBool>,
    timeout: Duration,
    on_stop: impl FnOnce(),
) -> Result<(bool, std::process::ExitStatus), SpeechError> {
    let started = Instant::now();
    loop {
        if stop.load(Ordering::Acquire) {
            let _ = child.kill();
            let status = child
                .wait()
                .map_err(|e| SpeechError::Failed(format!("failed to reap speech process: {e}")))?;
            on_stop();
            return Ok((true, status));
        }
        match child.try_wait() {
            Ok(Some(status)) => return Ok((false, status)),
            Ok(None) => {}
            Err(e) => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(SpeechError::Failed(format!(
                    "failed waiting on speech process: {e}"
                )));
            }
        }
        if started.elapsed() >= timeout {
            let _ = child.kill();
            let _ = child.wait();
            on_stop();
            return Err(SpeechError::Failed("speech synthesis timed out".into()));
        }
        thread::sleep(POLL_INTERVAL);
    }
}

#[cfg(target_os = "windows")]
mod backend {
    use super::*;

    pub const NAME: &str = "windows-sapi";

    pub fn list_voices() -> Result<Vec<VoiceInfo>, SpeechError> {
        let script = "Add-Type -AssemblyName System.Speech; \
            $s = New-Object System.Speech.Synthesis.SpeechSynthesizer; \
            $list = @($s.GetInstalledVoices() | ForEach-Object { \
                [PSCustomObject]@{ name = $_.VoiceInfo.Name; culture = $_.VoiceInfo.Culture.Name; enabled = [bool]$_.Enabled } \
            }); \
            $s.Dispose(); \
            ConvertTo-Json -InputObject $list -Compress";
        use std::os::windows::process::CommandExt as _;
        let out = Command::new("powershell.exe")
            .creation_flags(0x0800_0000)
            .args([
                "-NoProfile",
                "-NonInteractive",
                "-InputFormat",
                "None",
                "-Command",
                script,
            ])
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .output()
            .map_err(|e| {
                SpeechError::Unavailable(format!("failed to start powershell.exe: {e}"))
            })?;
        if !out.status.success() {
            let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
            return Err(SpeechError::Failed(format!(
                "SAPI voice enumeration failed: {err}"
            )));
        }
        let text = String::from_utf8_lossy(&out.stdout).trim().to_string();
        if text.is_empty() || text == "null" {
            return Ok(Vec::new());
        }
        let voices: Vec<VoiceInfo> = serde_json::from_str(&text)
            .map_err(|e| SpeechError::Failed(format!("invalid SAPI voice JSON: {e}")))?;
        Ok(voices)
    }

    pub fn speak(
        req: &SpeechRequest,
        stop: &Arc<AtomicBool>,
    ) -> Result<SpeechOutcome, SpeechError> {
        if let Some(wav) = &req.out_wav {
            validate_out_wav_target(wav)?;
        }
        let text_b64 = encode_base64(req.text.as_bytes());
        let voice_stmt = if let Some(voice) = &req.voice {
            let vb64 = encode_base64(voice.as_bytes());
            format!(
                "$v = [System.Text.Encoding]::UTF8.GetString([System.Convert]::FromBase64String('{vb64}')); $s.SelectVoice($v); "
            )
        } else {
            String::new()
        };
        let out_stmt = if let Some(wav) = &req.out_wav {
            let wb64 = encode_base64(wav.to_string_lossy().as_bytes());
            format!(
                "$w = [System.Text.Encoding]::UTF8.GetString([System.Convert]::FromBase64String('{wb64}')); $s.SetOutputToWaveFile($w); "
            )
        } else {
            "$s.SetOutputToDefaultAudioDevice(); ".to_string()
        };
        let script = format!(
            "$ErrorActionPreference = 'Stop'; \
             Add-Type -AssemblyName System.Speech; \
             $s = New-Object System.Speech.Synthesis.SpeechSynthesizer; \
             try {{ \
               {voice_stmt}\
               $s.Rate = {}; \
               $s.Volume = {}; \
               {out_stmt}\
               $t = [System.Text.Encoding]::UTF8.GetString([System.Convert]::FromBase64String('{text_b64}')); \
               $s.Speak($t); \
             }} finally {{ $s.Dispose() }}",
            req.rate, req.volume
        );

        use std::os::windows::process::CommandExt as _;
        let started = Instant::now();
        let child = Command::new("powershell.exe")
            .creation_flags(0x0800_0000)
            .args([
                "-NoProfile",
                "-NonInteractive",
                "-InputFormat",
                "None",
                "-Command",
                &script,
            ])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|e| {
                SpeechError::Unavailable(format!("failed to start powershell.exe: {e}"))
            })?;

        let (stopped, status) =
            wait_child_with_stop(child, stop, Duration::from_millis(req.timeout_ms), || {})?;
        let elapsed_ms = started.elapsed().as_millis() as u64;
        if stopped {
            if let Some(wav) = &req.out_wav {
                let _ = fs::remove_file(wav);
            }
            return Ok(SpeechOutcome {
                status: "stopped",
                backend: NAME,
                voice: req.voice.clone(),
                out_wav: None,
                elapsed_ms,
            });
        }
        if !status.success() {
            if let Some(wav) = &req.out_wav {
                let _ = fs::remove_file(wav);
            }
            return Err(SpeechError::Failed(format!(
                "SAPI speech exited with code {:?}",
                status.code()
            )));
        }
        if let Some(wav) = &req.out_wav {
            let meta = fs::metadata(wav)
                .map_err(|_| SpeechError::Failed("SAPI did not produce output WAV".into()))?;
            if meta.len() == 0 {
                let _ = fs::remove_file(wav);
                return Err(SpeechError::Failed("SAPI produced empty WAV file".into()));
            }
        }
        Ok(SpeechOutcome {
            status: "completed",
            backend: NAME,
            voice: req.voice.clone(),
            out_wav: req
                .out_wav
                .as_ref()
                .map(|p| p.to_string_lossy().into_owned()),
            elapsed_ms,
        })
    }
}

#[cfg(target_os = "linux")]
mod backend {
    use super::*;

    pub const NAME: &str = "linux-tts";

    enum Engine {
        SpdSay(PathBuf),
        EspeakNg(PathBuf),
        Espeak(PathBuf),
    }

    fn find_in_path(bin: &str) -> Option<PathBuf> {
        let path_var = std::env::var_os("PATH")?;
        for dir in std::env::split_paths(&path_var) {
            let candidate = dir.join(bin);
            if candidate.is_file() {
                return Some(candidate);
            }
        }
        None
    }

    fn detect_engine() -> Result<Engine, SpeechError> {
        if let Some(p) = find_in_path("espeak-ng") {
            return Ok(Engine::EspeakNg(p));
        }
        if let Some(p) = find_in_path("espeak") {
            return Ok(Engine::Espeak(p));
        }
        if let Some(p) = find_in_path("spd-say") {
            return Ok(Engine::SpdSay(p));
        }
        Err(SpeechError::Unavailable(
            "no Linux OS speech synthesizer (spd-say/espeak-ng/espeak) is installed".into(),
        ))
    }

    pub fn list_voices() -> Result<Vec<VoiceInfo>, SpeechError> {
        match detect_engine()? {
            Engine::EspeakNg(bin) | Engine::Espeak(bin) => {
                let out = Command::new(&bin)
                    .arg("--voices")
                    .stdin(Stdio::null())
                    .stdout(Stdio::piped())
                    .stderr(Stdio::piped())
                    .output()
                    .map_err(|e| SpeechError::Failed(format!("failed to list voices: {e}")))?;
                if !out.status.success() {
                    return Err(SpeechError::Failed("espeak --voices failed".into()));
                }
                let mut voices = Vec::new();
                for line in String::from_utf8_lossy(&out.stdout).lines().skip(1) {
                    let cols: Vec<&str> = line.split_whitespace().collect();
                    if cols.len() >= 4 {
                        voices.push(VoiceInfo {
                            name: cols[3].to_string(),
                            culture: cols[1].to_string(),
                            enabled: true,
                        });
                    }
                }
                Ok(voices)
            }
            Engine::SpdSay(bin) => {
                let out = Command::new(&bin)
                    .arg("--list-synthesis-voices")
                    .stdin(Stdio::null())
                    .stdout(Stdio::piped())
                    .stderr(Stdio::piped())
                    .output()
                    .map_err(|e| SpeechError::Failed(format!("failed to list voices: {e}")))?;
                if !out.status.success() {
                    return Err(SpeechError::Failed("spd-say voice listing failed".into()));
                }
                let mut voices = Vec::new();
                for line in String::from_utf8_lossy(&out.stdout).lines().skip(1) {
                    let cols: Vec<&str> = line.split_whitespace().collect();
                    if cols.len() >= 2 {
                        voices.push(VoiceInfo {
                            name: cols[0].to_string(),
                            culture: cols[1].to_string(),
                            enabled: true,
                        });
                    }
                }
                Ok(voices)
            }
        }
    }

    pub fn speak(
        req: &SpeechRequest,
        stop: &Arc<AtomicBool>,
    ) -> Result<SpeechOutcome, SpeechError> {
        if let Some(wav) = &req.out_wav {
            validate_out_wav_target(wav)?;
        }
        let engine = detect_engine()?;
        let started = Instant::now();
        let (mut cmd, spd_cancel_bin) = match engine {
            Engine::EspeakNg(bin) | Engine::Espeak(bin) => {
                let mut c = Command::new(&bin);
                let speed = (175 + req.rate * 10).clamp(80, 350);
                let amp = (req.volume as u32 * 2).min(200);
                c.arg("-s").arg(speed.to_string());
                c.arg("-a").arg(amp.to_string());
                if let Some(voice) = &req.voice {
                    c.arg("-v").arg(voice);
                }
                if let Some(wav) = &req.out_wav {
                    c.arg("-w").arg(wav);
                }
                c.arg("--").arg(&req.text);
                (c, None)
            }
            Engine::SpdSay(bin) => {
                if req.out_wav.is_some() {
                    return Err(SpeechError::Unavailable(
                        "wav output requires espeak-ng or espeak on Linux".into(),
                    ));
                }
                let mut c = Command::new(&bin);
                c.arg("--wait");
                c.arg("--rate").arg((req.rate * 10).to_string());
                c.arg("--volume")
                    .arg(((req.volume as i32) * 2 - 100).to_string());
                if let Some(voice) = &req.voice {
                    c.arg("--synthesis-voice").arg(voice);
                }
                c.arg("--").arg(&req.text);
                (c, Some(bin))
            }
        };
        let child = cmd
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|e| SpeechError::Failed(format!("failed to start speech engine: {e}")))?;

        let (stopped, status) =
            wait_child_with_stop(child, stop, Duration::from_millis(req.timeout_ms), || {
                if let Some(bin) = &spd_cancel_bin {
                    let _ = Command::new(bin)
                        .arg("-C")
                        .stdin(Stdio::null())
                        .stdout(Stdio::null())
                        .stderr(Stdio::null())
                        .status();
                }
            })?;
        let elapsed_ms = started.elapsed().as_millis() as u64;
        if stopped {
            if let Some(wav) = &req.out_wav {
                let _ = fs::remove_file(wav);
            }
            return Ok(SpeechOutcome {
                status: "stopped",
                backend: NAME,
                voice: req.voice.clone(),
                out_wav: None,
                elapsed_ms,
            });
        }
        if !status.success() {
            if let Some(wav) = &req.out_wav {
                let _ = fs::remove_file(wav);
            }
            return Err(SpeechError::Failed(format!(
                "Linux speech engine exited with code {:?}",
                status.code()
            )));
        }
        if let Some(wav) = &req.out_wav {
            let meta = fs::metadata(wav).map_err(|_| {
                SpeechError::Failed("speech engine did not produce output WAV".into())
            })?;
            if meta.len() == 0 {
                let _ = fs::remove_file(wav);
                return Err(SpeechError::Failed(
                    "speech engine produced empty WAV file".into(),
                ));
            }
        }
        Ok(SpeechOutcome {
            status: "completed",
            backend: NAME,
            voice: req.voice.clone(),
            out_wav: req
                .out_wav
                .as_ref()
                .map(|p| p.to_string_lossy().into_owned()),
            elapsed_ms,
        })
    }
}

#[cfg(target_os = "macos")]
mod backend {
    use super::*;
    use std::path::Path;

    pub const NAME: &str = "macos-say";

    struct SayGuard(Option<Child>);
    impl Drop for SayGuard {
        fn drop(&mut self) {
            if let Some(mut child) = self.0.take() {
                let _ = child.kill();
                let _ = child.wait();
            }
        }
    }

    fn say_bin() -> Result<&'static Path, SpeechError> {
        let p = Path::new("/usr/bin/say");
        if p.is_file() {
            Ok(p)
        } else {
            Err(SpeechError::Unavailable(
                "/usr/bin/say is not available on this macOS host".into(),
            ))
        }
    }

    pub fn list_voices() -> Result<Vec<VoiceInfo>, SpeechError> {
        let bin = say_bin()?;
        let out = Command::new(bin)
            .args(["-v", "?"])
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .output()
            .map_err(|e| SpeechError::Failed(format!("failed to list macOS voices: {e}")))?;
        if !out.status.success() {
            return Err(SpeechError::Failed("say -v ? failed".into()));
        }
        let mut voices = Vec::new();
        for line in String::from_utf8_lossy(&out.stdout).lines() {
            let trimmed = line.trim();
            if trimmed.is_empty() {
                continue;
            }
            let before_comment = trimmed.split('#').next().unwrap_or(trimmed).trim_end();
            let mut parts = before_comment.rsplitn(2, char::is_whitespace);
            let culture = parts.next().unwrap_or("").trim();
            let name = parts.next().unwrap_or("").trim();
            if !name.is_empty() && !culture.is_empty() {
                voices.push(VoiceInfo {
                    name: name.to_string(),
                    culture: culture.to_string(),
                    enabled: true,
                });
            }
        }
        Ok(voices)
    }

    pub fn speak(
        req: &SpeechRequest,
        stop: &Arc<AtomicBool>,
    ) -> Result<SpeechOutcome, SpeechError> {
        let bin = say_bin()?;
        let started = Instant::now();
        let mut cmd = Command::new(bin);
        if let Some(voice) = &req.voice {
            cmd.args(["-v", voice]);
        }
        // macOS `say -r` is words/min (default ~175). Map rate [-10..10] -> [90..300].
        if req.rate != 0 {
            let wpm = (175i32 + req.rate * 10).clamp(90, 300);
            cmd.args(["-r", &wpm.to_string()]);
        }
        let temp_wav = if let Some(out_wav) = &req.out_wav {
            if out_wav.exists() {
                return Err(SpeechError::Failed("output WAV path already exists".into()));
            }
            let parent = out_wav
                .parent()
                .ok_or_else(|| SpeechError::Input("invalid output WAV parent"))?;
            static SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
            let nonce = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .as_nanos();
            let seq = SEQ.fetch_add(1, Ordering::Relaxed);
            let tmp = parent.join(format!(
                ".soda-say-tmp-{}-{nonce}-{seq}.wav",
                std::process::id(),
            ));
            cmd.args(["--file-format=WAVE", "--data-format=LEI16@22050", "-o"]);
            cmd.arg(&tmp);
            Some((tmp, out_wav.clone()))
        } else {
            None
        };
        cmd.arg("--").arg(&req.text);
        cmd.stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::piped());

        let child = cmd
            .spawn()
            .map_err(|e| SpeechError::Failed(format!("failed to launch say: {e}")))?;
        let mut guard = SayGuard(Some(child));

        let status_label = loop {
            if stop.load(Ordering::Acquire) {
                drop(guard);
                if let Some((ref tmp, _)) = temp_wav {
                    let _ = std::fs::remove_file(tmp);
                }
                break "stopped";
            }
            if let Some(child) = guard.0.as_mut() {
                match child.try_wait() {
                    Ok(Some(st)) => {
                        let _ = guard.0.take();
                        if !st.success() {
                            if let Some((ref tmp, _)) = temp_wav {
                                let _ = std::fs::remove_file(tmp);
                            }
                            return Err(SpeechError::Failed(format!("say exited with {st}")));
                        }
                        break "completed";
                    }
                    Ok(None) => {}
                    Err(e) => {
                        drop(guard);
                        if let Some((ref tmp, _)) = temp_wav {
                            let _ = std::fs::remove_file(tmp);
                        }
                        return Err(SpeechError::Failed(format!("failed to poll say: {e}")));
                    }
                }
            }
            if started.elapsed() >= Duration::from_secs(120) {
                drop(guard);
                if let Some((ref tmp, _)) = temp_wav {
                    let _ = std::fs::remove_file(tmp);
                }
                return Err(SpeechError::Failed("say timed out".into()));
            }
            thread::sleep(Duration::from_millis(20));
        };

        if status_label == "completed" {
            if let Some((tmp, final_path)) = temp_wav {
                if final_path.exists() {
                    let _ = std::fs::remove_file(&tmp);
                    return Err(SpeechError::Failed("output WAV path already exists".into()));
                }
                std::fs::rename(&tmp, &final_path).map_err(|e| {
                    let _ = std::fs::remove_file(&tmp);
                    SpeechError::Failed(format!("failed to commit WAV: {e}"))
                })?;
            }
        }

        Ok(SpeechOutcome {
            status: status_label,
            backend: NAME,
            voice: req.voice.clone(),
            out_wav: req
                .out_wav
                .as_ref()
                .map(|p| p.to_string_lossy().into_owned()),
            elapsed_ms: started.elapsed().as_millis() as u64,
        })
    }
}

#[cfg(not(any(target_os = "windows", target_os = "linux", target_os = "macos")))]
mod backend {
    use super::*;

    pub const NAME: &str = "unsupported";

    pub fn list_voices() -> Result<Vec<VoiceInfo>, SpeechError> {
        Err(SpeechError::Unavailable(
            "OS speech synthesis is not verified on this platform".into(),
        ))
    }

    pub fn speak(
        _req: &SpeechRequest,
        _stop: &Arc<AtomicBool>,
    ) -> Result<SpeechOutcome, SpeechError> {
        Err(SpeechError::Unavailable(
            "OS speech synthesis is not verified on this platform".into(),
        ))
    }
}

pub fn list_voices() -> Result<Vec<VoiceInfo>, SpeechError> {
    backend::list_voices()
}

pub fn speak(req: &SpeechRequest, stop: &Arc<AtomicBool>) -> Result<SpeechOutcome, SpeechError> {
    req.validate()?;
    backend::speak(req, stop)
}

fn emit_error(err: &SpeechError) -> ExitCode {
    let payload = serde_json::json!({
        "error": {
            "code": err.code(),
            "message": err.message(),
        }
    });
    let _ = writeln!(io::stderr().lock(), "{payload}");
    ExitCode::from(err.exit_code())
}

pub fn run_cli(args: &[String]) -> ExitCode {
    let cmd = match parse_args(args) {
        Ok(cmd) => cmd,
        Err(err) => return emit_error(&err),
    };
    match cmd {
        CliCommand::Help => {
            println!("{USAGE}");
            ExitCode::SUCCESS
        }
        CliCommand::Voices => match list_voices() {
            Ok(voices) => {
                let payload = serde_json::json!({
                    "backend": backend::NAME,
                    "voices": voices,
                });
                let _ = writeln!(io::stdout().lock(), "{payload}");
                ExitCode::SUCCESS
            }
            Err(err) => emit_error(&err),
        },
        CliCommand::Speak(req) => {
            let stop = Arc::new(AtomicBool::new(false));
            let stop_reader = Arc::clone(&stop);
            let _stdin_watcher = thread::spawn(move || {
                let stdin = io::stdin();
                let mut line = String::new();
                while let Ok(n) = stdin.lock().read_line(&mut line) {
                    if n == 0 {
                        break;
                    }
                    if line.trim().eq_ignore_ascii_case("stop") {
                        stop_reader.store(true, Ordering::Release);
                        break;
                    }
                    line.clear();
                }
            });
            match speak(&req, &stop) {
                Ok(outcome) => {
                    let payload = serde_json::to_string(&outcome)
                        .unwrap_or_else(|_| "{\"status\":\"completed\"}".into());
                    let _ = writeln!(io::stdout().lock(), "{payload}");
                    ExitCode::SUCCESS
                }
                Err(err) => emit_error(&err),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s(items: &[&str]) -> Vec<String> {
        items.iter().map(|v| (*v).to_string()).collect()
    }

    #[test]
    fn parse_and_validate_accepts_valid_defaults_and_options() {
        assert_eq!(parse_args(&s(&["--help"])), Ok(CliCommand::Help));
        assert_eq!(parse_args(&s(&["voices"])), Ok(CliCommand::Voices));
        let parsed = parse_args(&s(&[
            "speak",
            "--text",
            "こんにちは\nテスト\tOK",
            "--voice",
            "Microsoft Haruka Desktop",
            "--rate",
            "-2",
            "--volume",
            "50",
            "--timeout-ms",
            "15000",
        ]))
        .unwrap();
        assert_eq!(
            parsed,
            CliCommand::Speak(SpeechRequest {
                text: "こんにちは\nテスト\tOK".into(),
                voice: Some("Microsoft Haruka Desktop".into()),
                rate: -2,
                volume: 50,
                out_wav: None,
                timeout_ms: 15_000,
            })
        );
    }

    #[test]
    fn parse_and_validate_rejects_invalid_inputs_with_exit_2() {
        let cases: &[&[&str]] = &[
            &[],
            &["unknown"],
            &["voices", "extra"],
            &["speak"],
            &["speak", "--text", "   "],
            &["speak", "--text", "bad\u{0000}nul"],
            &["speak", "--text", "bad\u{0007}bell"],
            &["speak", "--text", "ok", "--voice", "bad\nvoice"],
            &["speak", "--text", "ok", "--rate", "11"],
            &["speak", "--text", "ok", "--rate", "-11"],
            &["speak", "--text", "ok", "--volume", "101"],
            &["speak", "--text", "ok", "--timeout-ms", "999"],
            &["speak", "--text", "ok", "--timeout-ms", "120001"],
            &["speak", "--text", "ok", "--out-wav", ""],
        ];
        for case in cases {
            let err = parse_args(&s(case)).unwrap_err();
            assert_eq!(err.exit_code(), 2, "case {case:?} got {err:?}");
        }
        let oversized = "あ".repeat(MAX_TEXT_BYTES);
        let err = parse_args(&["speak".into(), "--text".into(), oversized]).unwrap_err();
        assert_eq!(err.exit_code(), 2);
    }

    #[test]
    fn base64_encoder_matches_rfc4648_and_utf8() {
        assert_eq!(encode_base64(b""), "");
        assert_eq!(encode_base64(b"f"), "Zg==");
        assert_eq!(encode_base64(b"fo"), "Zm8=");
        assert_eq!(encode_base64(b"foo"), "Zm9v");
        assert_eq!(encode_base64("テスト".as_bytes()), "44OG44K544OI");
    }

    #[test]
    fn out_wav_validation_protects_existing_files_and_missing_parents() {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!(
            "soda-os-speech-test-{}-{nanos}",
            std::process::id()
        ));
        fs::create_dir_all(&dir).unwrap();
        let fresh = dir.join("fresh.wav");
        assert!(validate_out_wav_target(&fresh).is_ok());

        fs::write(&fresh, b"keep").unwrap();
        let err = validate_out_wav_target(&fresh).unwrap_err();
        assert_eq!(err.exit_code(), 1);
        assert_eq!(fs::read(&fresh).unwrap(), b"keep");

        let missing_parent = dir.join("no-such-dir").join("out.wav");
        assert_eq!(
            validate_out_wav_target(&missing_parent)
                .unwrap_err()
                .exit_code(),
            1
        );

        let _ = fs::remove_dir_all(&dir);
    }
}
