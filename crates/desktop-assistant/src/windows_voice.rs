//! Windows Python VOICEVOX worker synthesis and Win32 `waveOut` playback/stop (`T10.04.windows`).
//!
//! Spawns a user-configured Python VOICEVOX CORE worker (`worker.py` contract), communicates over
//! loopback HTTP (`127.0.0.1`), strictly validates the returned PCM WAV, and plays it via Win32
//! `waveOut*` with `WaveOutGuard` RAII cleanup and immediate stdin `"stop"` interruption.

use crate::audio_recording::{RecordError, save_wav_exclusive, validate_out_wav_target};
use serde::{Deserialize, Serialize};
#[cfg(target_os = "macos")]
use std::path::Path;
#[cfg(any(windows, target_os = "macos"))]
use std::time::Instant;
use std::{
    io::{self, BufRead, BufReader, Read, Write},
    net::{IpAddr, Ipv4Addr, SocketAddr, TcpStream},
    path::PathBuf,
    process::{Child, ChildStdin, Command, ExitCode, Stdio},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    thread,
    time::Duration,
};

pub const MAX_TEXT_BYTES: usize = 4096;
pub const MAX_WAV_BYTES: usize = 32 * 1024 * 1024;
pub const MAX_JSON_BYTES: usize = 2 * 1024 * 1024;
pub const MAX_READY_LINE_BYTES: usize = 4096;
pub const WORKER_READY_TIMEOUT: Duration = Duration::from_secs(30);
pub const HTTP_TIMEOUT: Duration = Duration::from_secs(30);
pub const PLAY_TIMEOUT: Duration = Duration::from_secs(130);

pub const USAGE: &str = "Usage: soda-desktop-voice --help\n\
       soda-desktop-voice devices\n\
       soda-desktop-voice <speakers|synthesize|speak> --python ABS [--python-path ABS] --assets-dir ABS --runtime-dir ABS --data-dir ABS --core-version VERSION\n\
       synthesize|speak: --speaker ID --text TEXT\n\
       synthesize: --output PATH    speak: [--device INDEX]\n\
Send 'stop' on stdin during 'speak' to stop playback immediately (exit 0 with status='stopped').";

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum VoiceError {
    Input(&'static str),
    Unavailable(String),
    Failed(String),
}

impl VoiceError {
    pub fn exit_code(&self) -> u8 {
        match self {
            Self::Input(_) => 2,
            Self::Unavailable(_) | Self::Failed(_) => 1,
        }
    }

    pub fn code(&self) -> &'static str {
        match self {
            Self::Input(_) => "invalid_input",
            Self::Unavailable(_) => "device_unavailable",
            Self::Failed(_) => "voice_failed",
        }
    }

    pub fn message(&self) -> &str {
        match self {
            Self::Input(m) => m,
            Self::Unavailable(m) | Self::Failed(m) => m,
        }
    }
}

impl From<RecordError> for VoiceError {
    fn from(err: RecordError) -> Self {
        match err {
            RecordError::Input(m) => Self::Input(m),
            RecordError::Unavailable(m) => Self::Unavailable(m),
            RecordError::Failed(m) => Self::Failed(m),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct OutputDevice {
    pub index: u32,
    pub name: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Profile {
    pub python: PathBuf,
    pub python_path: Option<PathBuf>,
    pub assets_dir: PathBuf,
    pub runtime_dir: PathBuf,
    pub data_dir: PathBuf,
    pub core_version: String,
}

impl Profile {
    pub fn validate(&self) -> Result<(), VoiceError> {
        for (path, label) in [
            (&self.python, "--python must be an absolute path"),
            (&self.assets_dir, "--assets-dir must be an absolute path"),
            (&self.runtime_dir, "--runtime-dir must be an absolute path"),
            (&self.data_dir, "--data-dir must be an absolute path"),
        ] {
            if !path.is_absolute() || path.to_string_lossy().contains('\0') {
                return Err(VoiceError::Input(label));
            }
        }
        if let Some(pp) = &self.python_path {
            if !pp.is_absolute() || pp.to_string_lossy().contains('\0') {
                return Err(VoiceError::Input("--python-path must be an absolute path"));
            }
        }
        if self.core_version.is_empty()
            || self.core_version.len() > 64
            || !self
                .core_version
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-'))
        {
            return Err(VoiceError::Input("invalid --core-version"));
        }
        Ok(())
    }
}

pub fn validate_text_and_speaker(speaker: u32, text: &str) -> Result<(), VoiceError> {
    if speaker > i32::MAX as u32 {
        return Err(VoiceError::Input("speaker id exceeds i32::MAX"));
    }
    if text.trim().is_empty() {
        return Err(VoiceError::Input("text must not be empty"));
    }
    if text.len() > MAX_TEXT_BYTES {
        return Err(VoiceError::Input("text exceeds 4096 UTF-8 bytes"));
    }
    if text
        .chars()
        .any(|c| c.is_control() && !matches!(c, '\n' | '\r' | '\t'))
    {
        return Err(VoiceError::Input(
            "text contains disallowed control characters",
        ));
    }
    Ok(())
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ParsedWav {
    pub channels: u16,
    pub sample_rate: u32,
    pub bits_per_sample: u16,
    pub byte_rate: u32,
    pub block_align: u16,
    pub pcm_bytes: Vec<u8>,
}

impl ParsedWav {
    pub fn parse(bytes: &[u8]) -> Result<Self, VoiceError> {
        if bytes.len() < 44 || bytes.len() > MAX_WAV_BYTES {
            return Err(VoiceError::Failed("WAV size out of bounds".into()));
        }
        if &bytes[0..4] != b"RIFF" || &bytes[8..12] != b"WAVE" {
            return Err(VoiceError::Failed("invalid RIFF/WAVE header".into()));
        }
        let mut offset = 12usize;
        let mut fmt_info: Option<(u16, u32, u16, u32, u16)> = None;
        let mut pcm: Option<&[u8]> = None;

        while offset + 8 <= bytes.len() {
            let id = &bytes[offset..offset + 4];
            let size = u32::from_le_bytes([
                bytes[offset + 4],
                bytes[offset + 5],
                bytes[offset + 6],
                bytes[offset + 7],
            ]) as usize;
            offset += 8;
            let Some(end) = offset.checked_add(size) else {
                return Err(VoiceError::Failed("WAV chunk length overflow".into()));
            };
            if end > bytes.len() {
                return Err(VoiceError::Failed("truncated WAV chunk".into()));
            }
            let chunk = &bytes[offset..end];
            if id == b"fmt " {
                if chunk.len() < 16 {
                    return Err(VoiceError::Failed("WAV fmt chunk too short".into()));
                }
                let audio_format = u16::from_le_bytes([chunk[0], chunk[1]]);
                let channels = u16::from_le_bytes([chunk[2], chunk[3]]);
                let sample_rate = u32::from_le_bytes([chunk[4], chunk[5], chunk[6], chunk[7]]);
                let byte_rate = u32::from_le_bytes([chunk[8], chunk[9], chunk[10], chunk[11]]);
                let block_align = u16::from_le_bytes([chunk[12], chunk[13]]);
                let bits_per_sample = u16::from_le_bytes([chunk[14], chunk[15]]);
                if audio_format != 1
                    || !(1..=2).contains(&channels)
                    || !(8000..=192_000).contains(&sample_rate)
                    || bits_per_sample != 16
                    || block_align != channels * 2
                    || byte_rate != sample_rate * u32::from(block_align)
                {
                    return Err(VoiceError::Failed("unsupported WAV PCM format".into()));
                }
                fmt_info = Some((
                    channels,
                    sample_rate,
                    bits_per_sample,
                    byte_rate,
                    block_align,
                ));
            } else if id == b"data" {
                pcm = Some(chunk);
            }
            offset = end + (size & 1);
        }

        let (channels, sample_rate, bits_per_sample, byte_rate, block_align) =
            fmt_info.ok_or_else(|| VoiceError::Failed("WAV missing fmt chunk".into()))?;
        let pcm = pcm.ok_or_else(|| VoiceError::Failed("WAV missing data chunk".into()))?;
        if pcm.is_empty() || !pcm.len().is_multiple_of(usize::from(block_align)) {
            return Err(VoiceError::Failed("invalid WAV PCM data length".into()));
        }
        Ok(Self {
            channels,
            sample_rate,
            bits_per_sample,
            byte_rate,
            block_align,
            pcm_bytes: pcm.to_vec(),
        })
    }

    pub fn duration_ms(&self) -> u64 {
        let frames = (self.pcm_bytes.len() / usize::from(self.block_align)) as u64;
        (frames * 1000) / u64::from(self.sample_rate)
    }
}

pub fn percent_encode_query(input: &str) -> String {
    let mut out = String::with_capacity(input.len() * 3);
    for &b in input.as_bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            out.push(b as char);
        } else {
            use std::fmt::Write as _;
            let _ = write!(out, "%{b:02X}");
        }
    }
    out
}

#[derive(Deserialize)]
struct WorkerReady {
    ready: bool,
    port: u16,
}

struct WorkerGuard {
    stdin: Option<ChildStdin>,
    child: Child,
    port: u16,
}

impl Drop for WorkerGuard {
    fn drop(&mut self) {
        drop(self.stdin.take());
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

impl WorkerGuard {
    fn spawn(profile: &Profile) -> Result<Self, VoiceError> {
        let worker_py = profile.assets_dir.join("worker.py");
        if !worker_py.is_file() {
            return Err(VoiceError::Failed(format!(
                "worker.py not found under {}",
                profile.assets_dir.display()
            )));
        }
        let mut cmd = Command::new(&profile.python);
        cmd.arg(&worker_py)
            .arg("--runtime-dir")
            .arg(&profile.runtime_dir)
            .arg("--data-dir")
            .arg(&profile.data_dir)
            .arg("--managed")
            .arg("--port")
            .arg("0")
            .arg("--expected-version")
            .arg(&profile.core_version)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        if let Some(pp) = &profile.python_path {
            cmd.env("PYTHONPATH", pp);
        }
        let mut child = cmd
            .spawn()
            .map_err(|e| VoiceError::Failed(format!("failed to start Python voice worker: {e}")))?;
        let stdin = child.stdin.take();
        let stdout = child
            .stdout
            .take()
            .ok_or_else(|| VoiceError::Failed("worker stdout unavailable".into()))?;

        let (tx, rx) = mpsc::channel();
        thread::spawn(move || {
            let mut reader = BufReader::new(stdout.take(MAX_READY_LINE_BYTES as u64 + 1));
            let mut line = String::new();
            let res = reader.read_line(&mut line).map(|_| line);
            let _ = tx.send(res);
        });

        let mut guard = Self {
            stdin,
            child,
            port: 0,
        };
        let line = match rx.recv_timeout(WORKER_READY_TIMEOUT) {
            Ok(Ok(l)) => l,
            Ok(Err(e)) => {
                return Err(VoiceError::Failed(format!(
                    "failed reading worker ready line: {e}"
                )));
            }
            Err(_) => {
                return Err(VoiceError::Failed("voice worker ready timed out".into()));
            }
        };
        if line.len() > MAX_READY_LINE_BYTES || line.trim().is_empty() {
            return Err(VoiceError::Failed(
                "voice worker closed without ready JSON".into(),
            ));
        }
        let ready: WorkerReady = serde_json::from_str(line.trim())
            .map_err(|e| VoiceError::Failed(format!("invalid worker ready JSON: {e}")))?;
        if !ready.ready || ready.port == 0 {
            return Err(VoiceError::Failed("voice worker reported not ready".into()));
        }
        guard.port = ready.port;
        Ok(guard)
    }

    fn http_request(
        &self,
        method: &str,
        path_and_query: &str,
        body: Option<&[u8]>,
        content_type: Option<&str>,
        max_reply_bytes: usize,
    ) -> Result<Vec<u8>, VoiceError> {
        let addr = SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), self.port);
        let mut stream = TcpStream::connect_timeout(&addr, HTTP_TIMEOUT)
            .map_err(|e| VoiceError::Failed(format!("could not connect to voice worker: {e}")))?;
        let _ = stream.set_read_timeout(Some(HTTP_TIMEOUT));
        let _ = stream.set_write_timeout(Some(HTTP_TIMEOUT));

        let payload = body.unwrap_or(&[]);
        let mut req = format!(
            "{method} {path_and_query} HTTP/1.1\r\nHost: 127.0.0.1:{}\r\nConnection: close\r\nContent-Length: {}\r\n",
            self.port,
            payload.len()
        );
        if let Some(ct) = content_type {
            req.push_str(&format!("Content-Type: {ct}\r\n"));
        }
        req.push_str("\r\n");
        stream
            .write_all(req.as_bytes())
            .and_then(|_| stream.write_all(payload))
            .and_then(|_| stream.flush())
            .map_err(|e| {
                VoiceError::Failed(format!("failed sending HTTP request to worker: {e}"))
            })?;

        let mut raw = Vec::new();
        let limit = max_reply_bytes + 16 * 1024;
        stream
            .take(limit as u64 + 1)
            .read_to_end(&mut raw)
            .map_err(|e| {
                VoiceError::Failed(format!("failed reading HTTP reply from worker: {e}"))
            })?;
        if raw.len() > limit {
            return Err(VoiceError::Failed(
                "worker HTTP reply exceeded size bound".into(),
            ));
        }
        let header_end = raw
            .windows(4)
            .position(|w| w == b"\r\n\r\n")
            .ok_or_else(|| VoiceError::Failed("malformed HTTP response from worker".into()))?;
        let header_text = std::str::from_utf8(&raw[..header_end])
            .map_err(|_| VoiceError::Failed("non-UTF8 HTTP headers from worker".into()))?;
        let status_line = header_text
            .lines()
            .next()
            .ok_or_else(|| VoiceError::Failed("empty HTTP status line from worker".into()))?;
        let status_code: u16 = status_line
            .split_whitespace()
            .nth(1)
            .and_then(|s| s.parse().ok())
            .ok_or_else(|| VoiceError::Failed("invalid HTTP status code from worker".into()))?;
        if status_code != 200 {
            return Err(VoiceError::Failed(format!(
                "voice worker returned HTTP {status_code}"
            )));
        }
        let is_chunked = header_text.lines().skip(1).any(|line| {
            let lower = line.to_ascii_lowercase();
            lower.starts_with("transfer-encoding:") && lower.contains("chunked")
        });
        let body_slice = &raw[header_end + 4..];
        let decoded = if is_chunked {
            decode_chunked(body_slice, max_reply_bytes)?
        } else {
            if body_slice.len() > max_reply_bytes {
                return Err(VoiceError::Failed(
                    "worker response body exceeded limit".into(),
                ));
            }
            body_slice.to_vec()
        };
        Ok(decoded)
    }

    fn speakers(&self) -> Result<serde_json::Value, VoiceError> {
        let bytes = self.http_request("GET", "/speakers", None, None, MAX_JSON_BYTES)?;
        serde_json::from_slice(&bytes)
            .map_err(|e| VoiceError::Failed(format!("invalid /speakers JSON: {e}")))
    }

    fn synthesize(&self, speaker: u32, text: &str) -> Result<Vec<u8>, VoiceError> {
        let query_path = format!(
            "/audio_query?text={}&speaker={speaker}",
            percent_encode_query(text)
        );
        let query_json = self.http_request("POST", &query_path, Some(&[]), None, MAX_JSON_BYTES)?;
        let synth_path = format!("/synthesis?speaker={speaker}");
        self.http_request(
            "POST",
            &synth_path,
            Some(&query_json),
            Some("application/json"),
            MAX_WAV_BYTES,
        )
    }
}

/// The port alone may be used by the settings UI. Never put the token in preferences.
pub fn aiv_port() -> Option<u16> {
    std::env::var("SODA_AIV_PORT")
        .ok()?
        .parse()
        .ok()
        .filter(|&p| p != 0)
}

fn bridge_token(
    port: u16,
    configured: Option<u16>,
    read: impl FnOnce() -> Option<String>,
) -> Result<Option<String>, VoiceError> {
    if configured != Some(port) {
        return Ok(None);
    }
    let token = read().ok_or(VoiceError::Input("SODA_AIV_TOKEN が必要です"))?;
    if token.len() < 24 || !token.bytes().all(|b| b.is_ascii_graphic()) {
        return Err(VoiceError::Input("SODA_AIV_TOKEN が不正です"));
    }
    Ok(Some(token))
}

// Bind credentials to the validated loopback port once per operation.
// A saved engine and ID must be rechecked against the same endpoint.
struct VoiceEndpoint {
    port: u16,
    token: Option<String>,
}

impl VoiceEndpoint {
    fn new(origin: &str) -> Result<Self, VoiceError> {
        let port = parse_loopback_voicevox_port(origin)?;
        let token = bridge_token(port, aiv_port(), || std::env::var("SODA_AIV_TOKEN").ok())?;
        Ok(Self { port, token })
    }
}

struct VoiceReply {
    status: u16,
    body: Vec<u8>,
}

impl VoiceReply {
    fn success(self) -> Result<Vec<u8>, VoiceError> {
        if self.status != 200 {
            return Err(VoiceError::Failed(format!("外部音声 HTTP {}", self.status)));
        }
        Ok(self.body)
    }
}

fn http_request_loopback(
    endpoint: &VoiceEndpoint,
    method: &str,
    path_and_query: &str,
    body: Option<&[u8]>,
    content_type: Option<&str>,
    max_reply_bytes: usize,
) -> Result<VoiceReply, VoiceError> {
    let port = endpoint.port;
    let token = endpoint.token.as_deref();
    let addr = SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), port);
    let mut stream = TcpStream::connect_timeout(&addr, Duration::from_secs(5)).map_err(|e| {
        VoiceError::Failed(format!("外部音声に接続できません (127.0.0.1:{port}): {e}"))
    })?;
    let timeout = if token.is_some() {
        Duration::from_secs(120)
    } else {
        HTTP_TIMEOUT
    };
    stream
        .set_read_timeout(Some(timeout))
        .map_err(|e| VoiceError::Failed(e.to_string()))?;
    let _ = stream.set_write_timeout(Some(HTTP_TIMEOUT));
    let payload = body.unwrap_or(&[]);
    let mut req = format!(
        "{method} {path_and_query} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nConnection: close\r\nContent-Length: {}\r\n",
        payload.len()
    );
    if let Some(token) = token {
        req.push_str("Authorization: Bearer ");
        req.push_str(token);
        req.push_str("\r\n");
    }
    if let Some(ct) = content_type {
        req.push_str(&format!("Content-Type: {ct}\r\n"));
    }
    req.push_str("\r\n");
    stream
        .write_all(req.as_bytes())
        .and_then(|_| stream.write_all(payload))
        .and_then(|_| stream.flush())
        .map_err(|e| VoiceError::Failed(format!("外部音声通信エラー: {e}")))?;
    let mut raw = Vec::new();
    let limit = max_reply_bytes + 16 * 1024;
    stream
        .take(limit as u64 + 1)
        .read_to_end(&mut raw)
        .map_err(|e| VoiceError::Failed(format!("外部音声応答読込エラー: {e}")))?;
    if raw.len() > limit {
        return Err(VoiceError::Failed("外部音声応答サイズ超過".into()));
    }
    let header_end = raw
        .windows(4)
        .position(|w| w == b"\r\n\r\n")
        .ok_or_else(|| VoiceError::Failed("VOICEVOX HTTP応答形式不正".into()))?;
    let header_text = std::str::from_utf8(&raw[..header_end])
        .map_err(|_| VoiceError::Failed("VOICEVOX HTTPヘッダ不正".into()))?;
    let status_code: u16 = header_text
        .lines()
        .next()
        .and_then(|l| l.split_whitespace().nth(1))
        .and_then(|s| s.parse().ok())
        .ok_or_else(|| VoiceError::Failed("VOICEVOX HTTPステータス不正".into()))?;
    if status_code != 200 {
        return Ok(VoiceReply {
            status: status_code,
            body: Vec::new(),
        });
    }
    let is_chunked = header_text.lines().skip(1).any(|line| {
        let lower = line.to_ascii_lowercase();
        lower.starts_with("transfer-encoding:") && lower.contains("chunked")
    });
    let body_slice = &raw[header_end + 4..];
    let body = if is_chunked {
        decode_chunked(body_slice, max_reply_bytes)?
    } else if body_slice.len() > max_reply_bytes {
        return Err(VoiceError::Failed("外部音声応答本文サイズ超過".into()));
    } else {
        body_slice.to_vec()
    };
    Ok(VoiceReply {
        status: status_code,
        body,
    })
}

/// Parses a loopback VOICEVOX origin (`http://127.0.0.1:50021` or `http://localhost:50021`) into its TCP port.
pub fn parse_loopback_voicevox_port(origin: &str) -> Result<u16, VoiceError> {
    let trimmed = origin.trim().trim_end_matches('/');
    let rest = trimmed.strip_prefix("http://").ok_or_else(|| {
        VoiceError::Input("VOICEVOX接続先は http://127.0.0.1:PORT 形式で指定してください")
    })?;
    let (host, port_str) = rest
        .split_once(':')
        .ok_or_else(|| VoiceError::Input("VOICEVOX接続先にポート番号が必要です"))?;
    if !matches!(host, "127.0.0.1" | "localhost") {
        return Err(VoiceError::Input(
            "VOICEVOX接続先はローカルPC (127.0.0.1 / localhost) のみ指定できます",
        ));
    }
    let port: u16 = port_str
        .parse()
        .map_err(|_| VoiceError::Input("VOICEVOXのポート番号が不正です"))?;
    if port == 0 {
        return Err(VoiceError::Input("VOICEVOXのポート番号が不正です"));
    }
    Ok(port)
}

/// The shared bridge and a direct VOICEVOX endpoint can assign different
/// meanings to the same numeric ID. Persist the route independently of the ID.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum VoiceSource {
    Direct,
    Legacy,
    Aivoice1,
    Aivoice2,
    Voiceroid2,
    Voicevox,
}

impl VoiceSource {
    pub fn label(self) -> &'static str {
        match self {
            Self::Direct | Self::Voicevox => "VOICEVOX",
            Self::Legacy | Self::Aivoice2 => "A.I.VOICE2",
            Self::Aivoice1 => "A.I.VOICE",
            Self::Voiceroid2 => "VOICEROID2",
        }
    }

    pub fn available_engines(catalog: &[ExternalSpeaker]) -> Vec<Self> {
        [
            Self::Aivoice1,
            Self::Aivoice2,
            Self::Voicevox,
            Self::Voiceroid2,
        ]
        .into_iter()
        .filter(|&source| catalog.iter().any(|entry| entry.source == source))
        .collect()
    }

    pub fn unified(self) -> bool {
        !matches!(self, Self::Direct | Self::Legacy)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExternalSpeaker {
    pub source: VoiceSource,
    pub id: u32,
    pub label: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct VoiceChoices {
    // None while waiting for the selected bridge's catalog.
    pub active: Option<VoiceSource>,
    remembered: std::collections::BTreeMap<String, std::collections::BTreeMap<VoiceSource, u32>>,
    last_bridge: std::collections::BTreeMap<String, VoiceSource>,
}

impl VoiceChoices {
    pub fn direct() -> Self {
        Self {
            active: Some(VoiceSource::Direct),
            ..Self::default()
        }
    }

    pub fn remember(&mut self, origin: &str, id: u32) {
        if let Some(source) = self.active {
            self.remembered
                .entry(origin.to_owned())
                .or_default()
                .insert(source, id);
            if source != VoiceSource::Direct {
                self.last_bridge.insert(origin.to_owned(), source);
            }
        }
    }

    pub fn restore(&self, origin: &str, source: VoiceSource) -> Option<u32> {
        self.remembered.get(origin)?.get(&source).copied()
    }

    pub fn preferred(&self, origin: &str) -> Option<VoiceSource> {
        self.active
            .or_else(|| self.last_bridge.get(origin).copied())
    }

    pub fn validate_origin(&self, origin: &str, configured: Option<u16>) -> Result<(), VoiceError> {
        let is_bridge = Some(parse_loopback_voicevox_port(origin)?) == configured;
        if (self.active == Some(VoiceSource::Direct)) == is_bridge {
            return Err(VoiceError::Input(
                "接続先が変わりました。ポートと SODA_AIV_PORT を確認してください。",
            ));
        }
        Ok(())
    }

    /// Re-selecting an unchanged port must still clear the old catalog if
    /// SODA_AIV_PORT reassigned that port between sessions.
    pub fn switch_port(
        &mut self,
        origin: &mut String,
        style: &mut u32,
        port: u16,
        configured: Option<u16>,
    ) -> bool {
        if port == 0
            || (parse_loopback_voicevox_port(origin).ok() == Some(port)
                && self.validate_origin(origin, configured).is_ok())
        {
            return false;
        }
        self.remember(origin, *style);
        *origin = format!("http://127.0.0.1:{port}");
        self.active = (Some(port) != configured).then_some(VoiceSource::Direct);
        *style = self
            .active
            .and_then(|source| self.restore(origin, source))
            .unwrap_or(0);
        true
    }

    /// Only select speakers actually present on this endpoint.
    pub fn select(
        &mut self,
        origin: &str,
        source: VoiceSource,
        catalog: &[ExternalSpeaker],
    ) -> Option<u32> {
        let previous = self.restore(origin, source);
        let mut entries = catalog.iter().filter(|s| s.source == source);
        let first = entries.next()?;
        let id = entries.find(|s| Some(s.id) == previous).unwrap_or(first).id;
        self.active = Some(source);
        Some(id)
    }
}

pub fn voicevox_speakers_http(origin: &str) -> Result<Vec<(u32, String)>, VoiceError> {
    Ok(external_speakers(origin)?
        .into_iter()
        .map(|s| (s.id, s.label))
        .collect())
}

pub fn external_speakers(origin: &str) -> Result<Vec<ExternalSpeaker>, VoiceError> {
    catalog(&VoiceEndpoint::new(origin)?)
}

fn catalog(endpoint: &VoiceEndpoint) -> Result<Vec<ExternalSpeaker>, VoiceError> {
    let bridge = endpoint.token.is_some();
    if bridge {
        let reply = http_request_loopback(
            endpoint,
            "GET",
            "/api/v1/voices",
            None,
            None,
            MAX_JSON_BYTES,
        )?;
        // Only the standalone A.I.VOICE2 server lacks this route.
        // Don't downgrade a broken or unauthenticated Hub response.
        if reply.status != 404 {
            return parse_hub_voices(&reply.success()?);
        }
    }
    let bytes = http_request_loopback(endpoint, "GET", "/speakers", None, None, MAX_JSON_BYTES)?
        .success()?;
    parse_speakers(&bytes, bridge)
}

fn parse_hub_voices(bytes: &[u8]) -> Result<Vec<ExternalSpeaker>, VoiceError> {
    #[derive(Deserialize)]
    struct HubVoice {
        id: u32,
        engine: VoiceSource,
        name: String,
    }
    let voices: Vec<HubVoice> = serde_json::from_slice(bytes)
        .map_err(|_| VoiceError::Input("共通音声の話者一覧が不正です"))?;
    let mut ids = std::collections::BTreeSet::new();
    let mut out = Vec::with_capacity(voices.len());
    for v in voices {
        if !v.engine.unified()
            || v.id > i32::MAX as u32
            || v.name.trim().is_empty()
            || v.name.chars().any(char::is_control)
            || !ids.insert(v.id)
        {
            return Err(VoiceError::Input("共通音声の話者またはIDが不正です"));
        }
        out.push(ExternalSpeaker {
            source: v.engine,
            id: v.id,
            label: v.name,
        });
    }
    Ok(out)
}

fn parse_speakers(bytes: &[u8], bridge: bool) -> Result<Vec<ExternalSpeaker>, VoiceError> {
    let val: serde_json::Value = serde_json::from_slice(bytes)
        .map_err(|e| VoiceError::Failed(format!("話者一覧JSON不正: {e}")))?;
    let arr = val
        .as_array()
        .ok_or_else(|| VoiceError::Failed("話者一覧の形式が不正です".into()))?;
    let mut out = Vec::new();
    let source = if bridge {
        VoiceSource::Legacy
    } else {
        VoiceSource::Direct
    };
    let mut ids = std::collections::BTreeSet::new();
    for speaker in arr {
        if bridge && speaker.get("engine").is_some() {
            return Err(VoiceError::Input(
                "共通音声の Hub を API v1 対応版に更新してください",
            ));
        }
        let Some(name) = speaker.get("name").and_then(serde_json::Value::as_str) else {
            continue;
        };
        let Some(styles) = speaker.get("styles").and_then(serde_json::Value::as_array) else {
            continue;
        };
        for style in styles {
            let Some(id) = style.get("id").and_then(serde_json::Value::as_u64) else {
                continue;
            };
            let Some(style_name) = style.get("name").and_then(serde_json::Value::as_str) else {
                continue;
            };
            if let Ok(id32) = u32::try_from(id)
                && id32 <= i32::MAX as u32
            {
                let ty = style
                    .get("type")
                    .and_then(serde_json::Value::as_str)
                    .unwrap_or("talk");
                if ty == "talk" || ty == "streaming_talk" {
                    if !ids.insert(id32) {
                        return Err(VoiceError::Input("話者IDが重複しています"));
                    }
                    out.push(ExternalSpeaker {
                        source,
                        id: id32,
                        label: format!("{name}（{style_name}）"),
                    });
                }
            }
        }
    }
    Ok(out)
}

/// Synthesizes PCM WAV bytes from a local VOICEVOX HTTP engine.
pub fn voicevox_synthesize_http(
    origin: &str,
    speaker: u32,
    text: &str,
) -> Result<Vec<u8>, VoiceError> {
    validate_text_and_speaker(speaker, text)?;
    let endpoint = VoiceEndpoint::new(origin)?;
    let source = if endpoint.token.is_some() {
        checked_source(&catalog(&endpoint)?, None, speaker)?
    } else {
        VoiceSource::Direct
    };
    synthesize_chunk(&endpoint, source, speaker, text, &AtomicBool::new(false))?
        .ok_or(VoiceError::Input("読み上げを停止しました"))
}

/// A single synthesis request with an explicitly selected Hub engine.
pub fn hub_synthesize_http(
    origin: &str,
    source: VoiceSource,
    id: u32,
    text: &str,
) -> Result<Vec<u8>, VoiceError> {
    validate_text_and_speaker(id, text)?;
    let endpoint = VoiceEndpoint::new(origin)?;
    if !source.unified() || endpoint.token.is_none() {
        return Err(VoiceError::Input(
            "共通音声のエンジンと接続先を指定してください",
        ));
    }
    checked_source(&catalog(&endpoint)?, Some(source), id)?;
    synthesize_chunk(&endpoint, source, id, text, &AtomicBool::new(false))?
        .ok_or(VoiceError::Input("読み上げを停止しました"))
}

fn synthesize_chunk(
    endpoint: &VoiceEndpoint,
    source: VoiceSource,
    speaker: u32,
    text: &str,
    stop: &AtomicBool,
) -> Result<Option<Vec<u8>>, VoiceError> {
    if stop.load(Ordering::Acquire) {
        return Ok(None);
    }
    if source.unified() {
        if endpoint.token.is_none() {
            return Err(VoiceError::Input("共通音声には認証が必要です"));
        }
        let body = serde_json::to_vec(
            &serde_json::json!({"engine":source,"speaker_id":speaker,"text":text}),
        )
        .map_err(|e| VoiceError::Failed(e.to_string()))?;
        return http_request_loopback(
            endpoint,
            "POST",
            "/api/v1/synthesis",
            Some(&body),
            Some("application/json"),
            MAX_WAV_BYTES,
        )?
        .success()
        .map(Some);
    }
    let query_path = format!(
        "/audio_query?text={}&speaker={speaker}",
        percent_encode_query(text)
    );
    let query_json = http_request_loopback(
        endpoint,
        "POST",
        &query_path,
        Some(&[]),
        None,
        MAX_JSON_BYTES,
    )?
    .success()?;
    if stop.load(Ordering::Acquire) {
        return Ok(None);
    }
    http_request_loopback(
        endpoint,
        "POST",
        &format!("/synthesis?speaker={speaker}"),
        Some(&query_json),
        Some("application/json"),
        MAX_WAV_BYTES,
    )?
    .success()
    .map(Some)
}

#[cfg(any(test, windows))]
fn bridge_parts(text: &str, body: &[u8]) -> Result<Vec<String>, VoiceError> {
    #[derive(Deserialize)]
    struct Part {
        text: String,
    }
    #[derive(Deserialize)]
    struct Reply {
        script: Vec<Part>,
    }
    let invalid = VoiceError::Input("A.I.VOICE2 の分割応答が不正です");
    let reply: Reply = serde_json::from_slice(body).map_err(|_| invalid.clone())?;
    let parts: Vec<_> = reply.script.into_iter().map(|row| row.text).collect();
    if parts.is_empty()
        || parts.len() > 400
        || parts
            .iter()
            .any(|s| s.trim().is_empty() || s.encode_utf16().count() > 28)
        || parts.concat() != text
    {
        return Err(invalid);
    }
    Ok(parts)
}

fn checked_source(
    catalog: &[ExternalSpeaker],
    expected: Option<VoiceSource>,
    id: u32,
) -> Result<VoiceSource, VoiceError> {
    catalog
        .iter()
        .find(|s| s.id == id && expected.is_none_or(|e| s.source == e))
        .map(|s| s.source)
        .ok_or(VoiceError::Input(
            "保存済みの話者がありません。話者を再取得してください。",
        ))
}

// Keep GUI-based synthesis requests short enough for the HTTP timeout and
// check cancellation between requests. The Hub further splits each request
// into Editor blocks. Walk scalar boundaries, counting surrogate pairs as two.
#[cfg(any(windows, test))]
fn editor_requests(mut text: &str, source: VoiceSource) -> Vec<String> {
    let mut parts = Vec::new();
    let limit = if source == VoiceSource::Voiceroid2 {
        28
    } else {
        84
    };
    while !text.is_empty() {
        let mut used = 0;
        let mut end = text.len();
        let mut preferred = None;
        for (index, ch) in text.char_indices() {
            used += ch.len_utf16();
            if used > limit {
                end = preferred.unwrap_or(index);
                break;
            }
            if used >= limit / 2
                && matches!(
                    ch,
                    '。' | '！' | '？' | '!' | '?' | '、' | '，' | ',' | '」' | '』' | ' '
                )
            {
                preferred = Some(index + ch.len_utf8());
            }
        }
        let (part, next) = text.split_at(end);
        if !part.trim().is_empty() {
            parts.push(part.to_owned());
        }
        text = next;
    }
    parts
}

/// Used by the native assistant. An in-flight Editor job may finish after stop;
/// discard its output and do not submit any subsequent segments.
#[cfg(windows)]
pub fn play_voicevox_http(
    origin: &str,
    speaker: u32,
    text: &str,
    stop: &Arc<AtomicBool>,
) -> Result<(), VoiceError> {
    play_external_http(origin, None, speaker, text, stop)
}

/// Validate saved routes against the authenticated catalog before disclosing
/// text. The shared bridge splits and rejoins long text for each engine.
#[cfg(windows)]
pub fn play_external_http(
    origin: &str,
    expected: Option<VoiceSource>,
    speaker: u32,
    text: &str,
    stop: &Arc<AtomicBool>,
) -> Result<(), VoiceError> {
    validate_text_and_speaker(speaker, text)?;
    if stop.load(Ordering::Acquire) {
        return Ok(());
    }
    let endpoint = VoiceEndpoint::new(origin)?;
    let is_bridge = endpoint.token.is_some();
    if expected.is_some_and(|s| (s == VoiceSource::Direct) == is_bridge) {
        return Err(VoiceError::Input(
            "外部音声の接続先が変わりました。話者を再取得してください。",
        ));
    }
    let source = if is_bridge {
        let catalog = catalog(&endpoint)?;
        checked_source(&catalog, expected, speaker)?
    } else {
        VoiceSource::Direct
    };
    if stop.load(Ordering::Acquire) {
        return Ok(());
    }
    let normalized;
    let text = if is_bridge {
        normalized = text.replace(['\r', '\n', '\t'], " ");
        normalized.trim()
    } else {
        text
    };
    let parts = if source == VoiceSource::Legacy && text.encode_utf16().count() > 28 {
        let body = serde_json::to_vec(
            &serde_json::json!([{"block":1,"character":speaker.to_string(),"text":text}]),
        )
        .map_err(|e| VoiceError::Failed(e.to_string()))?;
        let reply = http_request_loopback(
            &endpoint,
            "POST",
            "/api/v1/script/split",
            Some(&body),
            Some("application/json"),
            MAX_JSON_BYTES,
        )?
        .success()?;
        bridge_parts(text, &reply)?
    } else if matches!(source, VoiceSource::Aivoice2 | VoiceSource::Voiceroid2) {
        editor_requests(text, source)
    } else {
        vec![text.to_owned()]
    };
    for part in parts {
        let Some(wav) = synthesize_chunk(&endpoint, source, speaker, &part, stop)? else {
            break;
        };
        if stop.load(Ordering::Acquire) {
            break;
        }
        play_wav_bytes(&wav, stop)?;
    }
    Ok(())
}

#[cfg(target_os = "windows")]
pub fn play_wav_bytes(wav_bytes: &[u8], stop: &Arc<AtomicBool>) -> Result<(), VoiceError> {
    let parsed = ParsedWav::parse(wav_bytes)?;
    playback::play_wav(&parsed, None, stop)?;
    Ok(())
}

fn decode_chunked(mut input: &[u8], max_bytes: usize) -> Result<Vec<u8>, VoiceError> {
    let mut out = Vec::new();
    loop {
        let crlf = input
            .windows(2)
            .position(|w| w == b"\r\n")
            .ok_or_else(|| VoiceError::Failed("malformed chunked HTTP response".into()))?;
        let size_str = std::str::from_utf8(&input[..crlf])
            .map_err(|_| VoiceError::Failed("invalid chunk size header".into()))?
            .split(';')
            .next()
            .unwrap_or("")
            .trim();
        let size = usize::from_str_radix(size_str, 16)
            .map_err(|_| VoiceError::Failed("invalid hex chunk size".into()))?;
        input = &input[crlf + 2..];
        if size == 0 {
            break;
        }
        if input.len() < size + 2 || &input[size..size + 2] != b"\r\n" {
            return Err(VoiceError::Failed("truncated HTTP chunk body".into()));
        }
        if out.len() + size > max_bytes {
            return Err(VoiceError::Failed(
                "chunked HTTP response exceeded limit".into(),
            ));
        }
        out.extend_from_slice(&input[..size]);
        input = &input[size + 2..];
    }
    Ok(out)
}

#[cfg(target_os = "windows")]
mod playback {
    use super::*;
    use windows_sys::Win32::Media::Audio::{
        CALLBACK_NULL, HWAVEOUT, WAVE_FORMAT_PCM, WAVEFORMATEX, WAVEHDR, WAVEOUTCAPSW, WHDR_DONE,
        waveOutClose, waveOutGetDevCapsW, waveOutGetNumDevs, waveOutOpen, waveOutPrepareHeader,
        waveOutReset, waveOutUnprepareHeader, waveOutWrite,
    };

    const MMSYSERR_NOERROR: u32 = 0;

    pub const NAME: &str = "windows-waveout";

    pub fn list_output_devices() -> Result<Vec<OutputDevice>, VoiceError> {
        let count = unsafe { waveOutGetNumDevs() };
        if count == 0 {
            return Err(VoiceError::Unavailable(
                "no Windows waveOut playback devices found".into(),
            ));
        }
        let mut devices = Vec::with_capacity(count as usize);
        for index in 0..count {
            let mut caps: WAVEOUTCAPSW = unsafe { std::mem::zeroed() };
            let rc = unsafe {
                waveOutGetDevCapsW(
                    index as usize,
                    &mut caps,
                    std::mem::size_of::<WAVEOUTCAPSW>() as u32,
                )
            };
            if rc != MMSYSERR_NOERROR {
                continue;
            }
            let sz = caps.szPname;
            let nul = sz.iter().position(|&c| c == 0).unwrap_or(sz.len());
            let name = String::from_utf16_lossy(&sz[..nul]).trim().to_string();
            devices.push(OutputDevice {
                index,
                name: if name.is_empty() {
                    format!("Audio Output #{index}")
                } else {
                    name
                },
            });
        }
        if devices.is_empty() {
            return Err(VoiceError::Unavailable(
                "no readable Windows waveOut playback devices found".into(),
            ));
        }
        Ok(devices)
    }

    struct WaveOutGuard {
        handle: HWAVEOUT,
        header: Box<WAVEHDR>,
        prepared: bool,
        _pcm: Box<[u8]>,
    }

    impl Drop for WaveOutGuard {
        fn drop(&mut self) {
            unsafe {
                let _ = waveOutReset(self.handle);
                if self.prepared {
                    let _ = waveOutUnprepareHeader(
                        self.handle,
                        self.header.as_mut(),
                        std::mem::size_of::<WAVEHDR>() as u32,
                    );
                }
                let _ = waveOutClose(self.handle);
            }
        }
    }

    pub fn play_wav(
        wav: &ParsedWav,
        device_index: Option<u32>,
        stop: &Arc<AtomicBool>,
    ) -> Result<(&'static str, u32, u64), VoiceError> {
        let devices = list_output_devices()?;
        let chosen = match device_index {
            Some(idx) => devices
                .iter()
                .find(|d| d.index == idx)
                .map(|d| d.index)
                .ok_or_else(|| {
                    VoiceError::Failed(format!("playback device index {idx} not found"))
                })?,
            None => devices[0].index,
        };

        let format = WAVEFORMATEX {
            wFormatTag: WAVE_FORMAT_PCM as u16,
            nChannels: wav.channels,
            nSamplesPerSec: wav.sample_rate,
            nAvgBytesPerSec: wav.byte_rate,
            nBlockAlign: wav.block_align,
            wBitsPerSample: wav.bits_per_sample,
            cbSize: 0,
        };

        let mut handle: HWAVEOUT = std::ptr::null_mut();
        let rc = unsafe { waveOutOpen(&mut handle, chosen, &format, 0, 0, CALLBACK_NULL) };
        if rc != MMSYSERR_NOERROR || handle.is_null() {
            return Err(VoiceError::Failed(format!(
                "waveOutOpen failed with code {rc}"
            )));
        }

        let mut pcm = wav.pcm_bytes.clone().into_boxed_slice();
        let mut hdr: WAVEHDR = unsafe { std::mem::zeroed() };
        hdr.lpData = pcm.as_mut_ptr();
        hdr.dwBufferLength = u32::try_from(pcm.len())
            .map_err(|_| VoiceError::Failed("PCM length overflow".into()))?;
        let mut guard = WaveOutGuard {
            handle,
            header: Box::new(hdr),
            prepared: false,
            _pcm: pcm,
        };

        let prep = unsafe {
            waveOutPrepareHeader(
                guard.handle,
                guard.header.as_mut(),
                std::mem::size_of::<WAVEHDR>() as u32,
            )
        };
        if prep != MMSYSERR_NOERROR {
            return Err(VoiceError::Failed(format!(
                "waveOutPrepareHeader failed with code {prep}"
            )));
        }
        guard.prepared = true;
        if stop.load(Ordering::Acquire) {
            return Ok(("stopped", chosen, 0));
        }

        let started = Instant::now();
        let write_rc = unsafe {
            waveOutWrite(
                guard.handle,
                guard.header.as_mut(),
                std::mem::size_of::<WAVEHDR>() as u32,
            )
        };
        if write_rc != MMSYSERR_NOERROR {
            return Err(VoiceError::Failed(format!(
                "waveOutWrite failed with code {write_rc}"
            )));
        }

        loop {
            if stop.load(Ordering::Acquire) {
                drop(guard);
                return Ok(("stopped", chosen, started.elapsed().as_millis() as u64));
            }
            if (guard.header.dwFlags & WHDR_DONE) != 0 {
                drop(guard);
                return Ok(("completed", chosen, started.elapsed().as_millis() as u64));
            }
            if started.elapsed() >= PLAY_TIMEOUT {
                drop(guard);
                return Err(VoiceError::Failed(
                    "Windows waveOut playback timed out".into(),
                ));
            }
            thread::sleep(Duration::from_millis(20));
        }
    }
}

impl ParsedWav {
    /// Encode validated PCM back into a canonical 44-byte RIFF/WAVE payload.
    pub fn to_wav_bytes(&self) -> Result<Vec<u8>, VoiceError> {
        let data_len = u32::try_from(self.pcm_bytes.len())
            .map_err(|_| VoiceError::Failed("PCM payload exceeds u32 WAV limit".into()))?;
        let riff_len = data_len
            .checked_add(36)
            .ok_or_else(|| VoiceError::Failed("WAV size overflow".into()))?;
        let mut out = Vec::with_capacity(44 + self.pcm_bytes.len());
        out.extend_from_slice(b"RIFF");
        out.extend_from_slice(&riff_len.to_le_bytes());
        out.extend_from_slice(b"WAVE");
        out.extend_from_slice(b"fmt ");
        out.extend_from_slice(&16u32.to_le_bytes());
        out.extend_from_slice(&1u16.to_le_bytes()); // PCM
        out.extend_from_slice(&self.channels.to_le_bytes());
        out.extend_from_slice(&self.sample_rate.to_le_bytes());
        out.extend_from_slice(&self.byte_rate.to_le_bytes());
        out.extend_from_slice(&self.block_align.to_le_bytes());
        out.extend_from_slice(&self.bits_per_sample.to_le_bytes());
        out.extend_from_slice(b"data");
        out.extend_from_slice(&data_len.to_le_bytes());
        out.extend_from_slice(&self.pcm_bytes);
        Ok(out)
    }
}

#[cfg(target_os = "macos")]
mod playback {
    use super::*;
    use std::fs::OpenOptions;
    use std::os::unix::fs::OpenOptionsExt;

    pub const NAME: &str = "macos-afplay";

    struct TempWavGuard(PathBuf);
    impl Drop for TempWavGuard {
        fn drop(&mut self) {
            let _ = std::fs::remove_file(&self.0);
        }
    }

    struct AfplayGuard(Option<Child>);
    impl Drop for AfplayGuard {
        fn drop(&mut self) {
            if let Some(mut child) = self.0.take() {
                let _ = child.kill();
                let _ = child.wait();
            }
        }
    }

    pub fn list_output_devices() -> Result<Vec<OutputDevice>, VoiceError> {
        if !Path::new("/usr/bin/afplay").is_file() {
            return Err(VoiceError::Unavailable(
                "/usr/bin/afplay is not available on this macOS host".into(),
            ));
        }
        Ok(vec![OutputDevice {
            index: 0,
            name: "macOS Default Output (afplay)".into(),
        }])
    }

    pub fn play_wav(
        wav: &ParsedWav,
        device_index: Option<u32>,
        stop: &Arc<AtomicBool>,
    ) -> Result<(&'static str, u32, u64), VoiceError> {
        let chosen = match device_index {
            None | Some(0) => 0,
            Some(idx) => {
                return Err(VoiceError::Failed(format!(
                    "macOS audio device index {idx} is out of range (only device 0 is supported)"
                )));
            }
        };
        if !Path::new("/usr/bin/afplay").is_file() {
            return Err(VoiceError::Unavailable(
                "/usr/bin/afplay is not available on this macOS host".into(),
            ));
        }

        let wav_bytes = wav.to_wav_bytes()?;
        static SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let nonce = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos();
        let seq = SEQ.fetch_add(1, Ordering::Relaxed);
        let tmp_path = std::env::temp_dir().join(format!(
            "soda-voice-macos-{}-{nonce}-{seq}.wav",
            std::process::id(),
        ));
        {
            let mut file = OpenOptions::new()
                .write(true)
                .create_new(true)
                .mode(0o600)
                .open(&tmp_path)
                .map_err(|e| VoiceError::Failed(format!("failed to stage WAV: {e}")))?;
            file.write_all(&wav_bytes)
                .map_err(|e| VoiceError::Failed(format!("failed to write staged WAV: {e}")))?;
        }
        let _tmp_guard = TempWavGuard(tmp_path.clone());

        let started = Instant::now();
        let child = Command::new("/usr/bin/afplay")
            .arg(&tmp_path)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|e| VoiceError::Failed(format!("failed to launch afplay: {e}")))?;
        let mut guard = AfplayGuard(Some(child));

        loop {
            if stop.load(Ordering::Acquire) {
                drop(guard);
                return Ok(("stopped", chosen, started.elapsed().as_millis() as u64));
            }
            if let Some(child) = guard.0.as_mut() {
                match child.try_wait() {
                    Ok(Some(status)) => {
                        let exited = guard.0.take();
                        let mut stderr_msg = String::new();
                        if let Some(mut c) = exited {
                            if let Some(mut err) = c.stderr.take() {
                                let _ = err.read_to_string(&mut stderr_msg);
                            }
                        }
                        if status.success() {
                            return Ok(("completed", chosen, started.elapsed().as_millis() as u64));
                        }
                        return Err(VoiceError::Failed(format!(
                            "afplay exited with {status}: {}",
                            stderr_msg.trim()
                        )));
                    }
                    Ok(None) => {}
                    Err(e) => {
                        drop(guard);
                        return Err(VoiceError::Failed(format!("failed to poll afplay: {e}")));
                    }
                }
            }
            if started.elapsed() >= PLAY_TIMEOUT {
                drop(guard);
                return Err(VoiceError::Failed("macOS afplay playback timed out".into()));
            }
            thread::sleep(Duration::from_millis(20));
        }
    }
}

#[cfg(not(any(target_os = "windows", target_os = "macos")))]
mod playback {
    use super::*;

    pub const NAME: &str = "unsupported";

    pub fn list_output_devices() -> Result<Vec<OutputDevice>, VoiceError> {
        Err(VoiceError::Unavailable(
            "soda-desktop-voice playback requires Windows or macOS (use 'soda voice' on Linux)"
                .into(),
        ))
    }

    pub fn play_wav(
        _wav: &ParsedWav,
        _device_index: Option<u32>,
        _stop: &Arc<AtomicBool>,
    ) -> Result<(&'static str, u32, u64), VoiceError> {
        Err(VoiceError::Unavailable(
            "soda-desktop-voice playback requires Windows or macOS (use 'soda voice' on Linux)"
                .into(),
        ))
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CliCommand {
    Help,
    Devices,
    Speakers(Profile),
    Synthesize {
        profile: Profile,
        speaker: u32,
        text: String,
        output: PathBuf,
    },
    Speak {
        profile: Profile,
        speaker: u32,
        text: String,
        device: Option<u32>,
    },
}

pub fn parse_args(args: &[String]) -> Result<CliCommand, VoiceError> {
    let Some((cmd, rest)) = args.split_first() else {
        return Err(VoiceError::Input(USAGE));
    };
    match cmd.as_str() {
        "--help" | "-h" => {
            if rest.is_empty() {
                Ok(CliCommand::Help)
            } else {
                Err(VoiceError::Input("unexpected arguments after --help"))
            }
        }
        "devices" => {
            if rest.is_empty() {
                Ok(CliCommand::Devices)
            } else {
                Err(VoiceError::Input("devices does not accept extra arguments"))
            }
        }
        "speakers" | "synthesize" | "speak" => {
            let mut python: Option<PathBuf> = None;
            let mut python_path: Option<PathBuf> = None;
            let mut assets_dir: Option<PathBuf> = None;
            let mut runtime_dir: Option<PathBuf> = None;
            let mut data_dir: Option<PathBuf> = None;
            let mut core_version: Option<String> = None;
            let mut speaker: Option<u32> = None;
            let mut text: Option<String> = None;
            let mut output: Option<PathBuf> = None;
            let mut device: Option<u32> = None;

            let mut i = 0;
            while i < rest.len() {
                let flag = rest[i].as_str();
                if flag == "--help" || flag == "-h" {
                    return Ok(CliCommand::Help);
                }
                let Some(val) = rest.get(i + 1) else {
                    return Err(VoiceError::Input("missing value for flag"));
                };
                match flag {
                    "--python" => python = Some(PathBuf::from(val)),
                    "--python-path" => python_path = Some(PathBuf::from(val)),
                    "--assets-dir" => assets_dir = Some(PathBuf::from(val)),
                    "--runtime-dir" => runtime_dir = Some(PathBuf::from(val)),
                    "--data-dir" => data_dir = Some(PathBuf::from(val)),
                    "--core-version" => core_version = Some(val.clone()),
                    "--speaker" => {
                        speaker = Some(
                            val.parse::<u32>()
                                .map_err(|_| VoiceError::Input("invalid --speaker integer"))?,
                        );
                    }
                    "--text" => text = Some(val.clone()),
                    "--output" => {
                        if val.trim().is_empty() || val.contains('\0') {
                            return Err(VoiceError::Input(
                                "--output path is empty or contains NUL",
                            ));
                        }
                        output = Some(PathBuf::from(val));
                    }
                    "--device" => {
                        device = Some(
                            val.parse::<u32>()
                                .map_err(|_| VoiceError::Input("invalid --device index"))?,
                        );
                    }
                    _ => return Err(VoiceError::Input("unknown flag")),
                }
                i += 2;
            }

            let profile = Profile {
                python: python.ok_or(VoiceError::Input("--python is required"))?,
                python_path,
                assets_dir: assets_dir.ok_or(VoiceError::Input("--assets-dir is required"))?,
                runtime_dir: runtime_dir.ok_or(VoiceError::Input("--runtime-dir is required"))?,
                data_dir: data_dir.ok_or(VoiceError::Input("--data-dir is required"))?,
                core_version: core_version
                    .ok_or(VoiceError::Input("--core-version is required"))?,
            };
            profile.validate()?;

            match cmd.as_str() {
                "speakers" => {
                    if speaker.is_some() || text.is_some() || output.is_some() || device.is_some() {
                        return Err(VoiceError::Input("unexpected flag for speakers"));
                    }
                    Ok(CliCommand::Speakers(profile))
                }
                "synthesize" => {
                    if device.is_some() {
                        return Err(VoiceError::Input("--device is not valid for synthesize"));
                    }
                    let speaker = speaker.ok_or(VoiceError::Input("--speaker is required"))?;
                    let text = text.ok_or(VoiceError::Input("--text is required"))?;
                    let output = output.ok_or(VoiceError::Input("--output is required"))?;
                    validate_text_and_speaker(speaker, &text)?;
                    Ok(CliCommand::Synthesize {
                        profile,
                        speaker,
                        text,
                        output,
                    })
                }
                "speak" => {
                    if output.is_some() {
                        return Err(VoiceError::Input("--output is not valid for speak"));
                    }
                    let speaker = speaker.ok_or(VoiceError::Input("--speaker is required"))?;
                    let text = text.ok_or(VoiceError::Input("--text is required"))?;
                    validate_text_and_speaker(speaker, &text)?;
                    Ok(CliCommand::Speak {
                        profile,
                        speaker,
                        text,
                        device,
                    })
                }
                _ => unreachable!(),
            }
        }
        _ => Err(VoiceError::Input(
            "unknown subcommand (expected devices, speakers, synthesize, or speak)",
        )),
    }
}

fn emit_error(err: &VoiceError) -> ExitCode {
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
        Ok(c) => c,
        Err(err) => return emit_error(&err),
    };
    match cmd {
        CliCommand::Help => {
            println!("{USAGE}");
            ExitCode::SUCCESS
        }
        CliCommand::Devices => match playback::list_output_devices() {
            Ok(devices) => {
                let payload = serde_json::json!({
                    "backend": playback::NAME,
                    "devices": devices,
                });
                let _ = writeln!(io::stdout().lock(), "{payload}");
                ExitCode::SUCCESS
            }
            Err(err) => emit_error(&err),
        },
        CliCommand::Speakers(profile) => {
            let worker = match WorkerGuard::spawn(&profile) {
                Ok(w) => w,
                Err(err) => return emit_error(&err),
            };
            let speakers = match worker.speakers() {
                Ok(v) => v,
                Err(err) => return emit_error(&err),
            };
            drop(worker);
            let payload = serde_json::json!({
                "backend": playback::NAME,
                "speakers": speakers,
            });
            let _ = writeln!(io::stdout().lock(), "{payload}");
            ExitCode::SUCCESS
        }
        CliCommand::Synthesize {
            profile,
            speaker,
            text,
            output,
        } => {
            if let Err(err) = validate_out_wav_target(&output) {
                return emit_error(&VoiceError::from(err));
            }
            let worker = match WorkerGuard::spawn(&profile) {
                Ok(w) => w,
                Err(err) => return emit_error(&err),
            };
            let raw_wav = match worker.synthesize(speaker, &text) {
                Ok(w) => w,
                Err(err) => return emit_error(&err),
            };
            drop(worker);
            let parsed = match ParsedWav::parse(&raw_wav) {
                Ok(p) => p,
                Err(err) => return emit_error(&err),
            };
            if let Err(err) = save_wav_exclusive(&output, &raw_wav) {
                return emit_error(&VoiceError::from(err));
            }
            let payload = serde_json::json!({
                "status": "completed",
                "output": output.to_string_lossy(),
                "bytes": raw_wav.len(),
                "sample_rate": parsed.sample_rate,
                "channels": parsed.channels,
            });
            let _ = writeln!(io::stdout().lock(), "{payload}");
            ExitCode::SUCCESS
        }
        CliCommand::Speak {
            profile,
            speaker,
            text,
            device,
        } => {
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

            // Validate device availability before spawning Python worker if explicitly requested.
            let devices = match playback::list_output_devices() {
                Ok(d) => d,
                Err(err) => return emit_error(&err),
            };
            if let Some(idx) = device {
                if !devices.iter().any(|d| d.index == idx) {
                    return emit_error(&VoiceError::Failed(format!(
                        "playback device index {idx} not found"
                    )));
                }
            }

            let worker = match WorkerGuard::spawn(&profile) {
                Ok(w) => w,
                Err(err) => return emit_error(&err),
            };
            let raw_wav = match worker.synthesize(speaker, &text) {
                Ok(w) => w,
                Err(err) => return emit_error(&err),
            };
            drop(worker);

            let parsed = match ParsedWav::parse(&raw_wav) {
                Ok(p) => p,
                Err(err) => return emit_error(&err),
            };
            match playback::play_wav(&parsed, device, &stop) {
                Ok((status, chosen, elapsed_ms)) => {
                    let payload = serde_json::json!({
                        "status": status,
                        "backend": playback::NAME,
                        "device": chosen,
                        "duration_ms": parsed.duration_ms(),
                        "elapsed_ms": elapsed_ms,
                    });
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
    use crate::audio_recording::encode_wav_pcm16_mono;

    #[test]
    fn grouped_speakers_keep_selections_across_engines_and_ports() {
        use VoiceSource::*;
        let rows = serde_json::json!([
            {"name":"茜","engine":"aivoice1","id":41},
            {"name":"葵","engine":"aivoice1","id":42},
            {"name":"茜","engine":"aivoice2","id":10},
            {"name":"葵","engine":"aivoice2","id":11},
            {"name":"ノーマル","engine":"voicevox","id":20003},
            {"name":"茜","engine":"voiceroid2","id":4000},
            {"name":"葵","engine":"voiceroid2","id":4001}
        ]);
        let list = parse_hub_voices(&serde_json::to_vec(&rows).unwrap()).unwrap();
        assert_eq!(list[0].label, "茜");
        assert_eq!(list.len(), 7);
        assert_eq!(
            VoiceSource::available_engines(&list),
            [Aivoice1, Aivoice2, Voicevox, Voiceroid2]
        );
        assert_eq!(
            VoiceSource::available_engines(&list[..5]),
            [Aivoice1, Aivoice2, Voicevox]
        );
        assert_eq!(Voiceroid2.label(), "VOICEROID2");
        let mut choices = VoiceChoices::direct();
        let origin = "http://127.0.0.1:17862";
        let local = "http://127.0.0.1:50021";
        assert!(choices.validate_origin(origin, Some(17862)).is_err());
        choices.remember(local, 3);
        choices.active = None;
        assert!(choices.validate_origin(origin, Some(17862)).is_ok());
        assert_eq!(choices.select(origin, Aivoice1, &list), Some(41));
        choices.remember(origin, 42);
        assert_eq!(choices.select(origin, Voicevox, &list), Some(20003));
        choices.remember(origin, 20003);
        assert_eq!(choices.select(origin, Aivoice2, &list), Some(10));
        choices.remember(origin, 11);
        assert_eq!(choices.select(origin, Voiceroid2, &list), Some(4000));
        choices.remember(origin, 4001);
        choices.active = None;
        let mut restored: VoiceChoices =
            serde_json::from_str(&serde_json::to_string(&choices).unwrap()).unwrap();
        assert_eq!(restored.preferred(origin), Some(Voiceroid2));
        assert_eq!(restored.select(origin, Voiceroid2, &list), Some(4001));
        assert!(checked_source(&list, Some(Aivoice2), 4001).is_err());
        assert!(checked_source(&list, Some(Voiceroid2), 11).is_err());
        assert_eq!(restored.select(origin, Aivoice2, &list), Some(11));
        assert_eq!(restored.select(origin, Aivoice1, &list), Some(42));
        assert_eq!(restored.restore(local, Direct), Some(3));
        assert_eq!(restored.restore(local, Aivoice1), None);
        assert!(restored.validate_origin(origin, None).is_err());
        assert!(checked_source(&list, Some(Aivoice2), 42).is_err());
        assert_eq!(checked_source(&list, Some(Aivoice1), 42), Ok(Aivoice1));
        assert!(checked_source(&list, Some(Aivoice2), 99).is_err());
        assert_eq!(restored.select(origin, Aivoice1, &list[..1]), Some(41));
    }

    #[test]
    fn reject_ambiguous_bridge_catalog_and_keep_direct_voicevox() {
        let row = serde_json::json!({"name":"茜","styles":[{"id":1,"name":"標準"}]});
        let bytes = serde_json::to_vec(&[&row]).unwrap();
        assert_eq!(
            parse_speakers(&bytes, true).unwrap()[0].source,
            VoiceSource::Legacy
        );
        assert_eq!(
            parse_speakers(&bytes, false).unwrap()[0].source,
            VoiceSource::Direct
        );
        let mut tagged = row.clone();
        tagged["engine"] = serde_json::json!("aivoice1");
        for invalid in [[&tagged, &row], [&tagged, &tagged]] {
            assert!(parse_speakers(&serde_json::to_vec(&invalid).unwrap(), true).is_err());
        }
        tagged["engine"] = serde_json::json!("unknown");
        assert!(parse_speakers(&serde_json::to_vec(&[&tagged]).unwrap(), true).is_err());
    }

    #[test]
    fn reject_invalid_hub_routes_and_duplicate_ids() {
        for bad in [
            r#"[{"engine":"aivoice1","id":1,"name":"a"},{"engine":"voicevox","id":1,"name":"b"}]"#,
            r#"[{"engine":"direct","id":1,"name":"a"}]"#,
            r#"[{"engine":"legacy","id":1,"name":"a"}]"#,
            r#"[{"engine":"unknown","id":1,"name":"a"}]"#,
            r#"[{"engine":"voicevox","id":1,"name":" "}]"#,
            r#"[{"engine":"aivoice2","id":2147483648,"name":"a"}]"#,
            r#"[{"engine":"aivoice1","name":"a","styles":[{"id":1,"name":"標準"}]}]"#,
        ] {
            assert!(parse_hub_voices(bad.as_bytes()).is_err());
        }
    }

    fn fixture_endpoint() -> (std::net::TcpListener, VoiceEndpoint) {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        (
            listener,
            VoiceEndpoint {
                port,
                token: Some("test-only-placeholder-token".into()),
            },
        )
    }

    fn serve_fixture(
        listener: &std::net::TcpListener,
        path: &str,
        expected: Option<serde_json::Value>,
        status: u16,
        response: &[u8],
    ) {
        let (mut socket, _) = listener.accept().unwrap();
        let mut reader = BufReader::new(&socket);
        let mut line = String::new();
        reader.read_line(&mut line).unwrap();
        assert_eq!(line, format!("{path} HTTP/1.1\r\n"));
        let headers = reader
            .by_ref()
            .lines()
            .map(Result::unwrap)
            .take_while(|l| !l.is_empty())
            .collect::<Vec<_>>();
        assert!(
            headers
                .iter()
                .any(|l| l == "Authorization: Bearer test-only-placeholder-token")
        );
        if let Some(expected) = expected {
            assert!(
                headers
                    .iter()
                    .any(|l| l == "Content-Type: application/json")
            );
            let size = headers
                .iter()
                .find_map(|l| l.strip_prefix("Content-Length: "))
                .unwrap()
                .parse()
                .unwrap();
            let mut data = vec![0; size];
            reader.read_exact(&mut data).unwrap();
            assert_eq!(
                serde_json::from_slice::<serde_json::Value>(&data).unwrap(),
                expected
            );
        }
        write!(
            socket,
            "HTTP/1.1 {status} Test\r\nContent-Length: {}\r\n\r\n",
            response.len()
        )
        .unwrap();
        socket.write_all(response).unwrap();
    }

    #[test]
    fn hub_uses_authenticated_flat_catalog_and_single_json_post() {
        let (listener, endpoint) = fixture_endpoint();
        let text = "引用「茜」 & ?= \"test\"";
        let worker = thread::spawn(move || {
            serve_fixture(
                &listener,
                "GET /api/v1/voices",
                None,
                200,
                r#"[{"id":2000,"name":"茜","engine":"aivoice2"}]"#.as_bytes(),
            );
            serve_fixture(
                &listener,
                "POST /api/v1/synthesis",
                Some(serde_json::json!({"engine":"aivoice2","speaker_id":2000,"text":text})),
                200,
                b"fixture",
            );
        });
        let voices = catalog(&endpoint).unwrap();
        let source = checked_source(&voices, Some(VoiceSource::Aivoice2), 2000).unwrap();
        let stop = AtomicBool::new(true);
        assert!(
            synthesize_chunk(&endpoint, source, 2000, text, &stop)
                .unwrap()
                .is_none()
        );
        stop.store(false, Ordering::Release);
        assert_eq!(
            synthesize_chunk(&endpoint, source, 2000, text, &stop)
                .unwrap()
                .unwrap(),
            b"fixture"
        );
        worker.join().unwrap();
    }

    #[test]
    fn voiceroid2_uses_its_own_engine_in_hub_synthesis() {
        let (listener, endpoint) = fixture_endpoint();
        let worker = thread::spawn(move || {
            serve_fixture(
                &listener,
                "POST /api/v1/synthesis",
                Some(serde_json::json!({"engine":"voiceroid2","speaker_id":4001,"text":"葵"})),
                200,
                b"fixture",
            );
        });
        assert_eq!(
            synthesize_chunk(
                &endpoint,
                VoiceSource::Voiceroid2,
                4001,
                "葵",
                &AtomicBool::new(false)
            )
            .unwrap()
            .unwrap(),
            b"fixture"
        );
        worker.join().unwrap();
    }

    #[test]
    fn standalone_fallback_only_for_missing_voices_route() {
        let (listener, endpoint) = fixture_endpoint();
        let worker = thread::spawn(move || {
            serve_fixture(&listener, "GET /api/v1/voices", None, 401, b"");
            serve_fixture(&listener, "GET /api/v1/voices", None, 404, b"");
            serve_fixture(
                &listener,
                "GET /speakers",
                None,
                200,
                r#"[{"name":"茜","styles":[{"id":0,"name":"標準"}]}]"#.as_bytes(),
            );
        });
        assert_eq!(
            catalog(&endpoint).unwrap_err().message(),
            "外部音声 HTTP 401"
        );
        assert_eq!(catalog(&endpoint).unwrap()[0].source, VoiceSource::Legacy);
        worker.join().unwrap();
    }

    #[test]
    fn same_port_reselection_repairs_route_and_recovers_direct_id() {
        let mut origin = String::from("http://127.0.0.1:50021");
        let mut id = 3;
        let mut c = VoiceChoices::direct();
        assert!(!c.switch_port(&mut origin, &mut id, 50021, None));
        assert!(c.validate_origin(&origin, Some(50021)).is_err());
        assert!(c.switch_port(&mut origin, &mut id, 50021, Some(50021)));
        assert_eq!((c.active, id), (None, 0));
        c.active = Some(VoiceSource::Voicevox);
        id = 20003;
        assert!(c.validate_origin(&origin, None).is_err());
        assert!(c.switch_port(&mut origin, &mut id, 50021, None));
        assert_eq!((c.active, id), (Some(VoiceSource::Direct), 3));
        assert!(c.validate_origin(&origin, None).is_ok());
        c.active = None;
        assert!(c.switch_port(&mut origin, &mut id, 50021, None));
        assert_eq!(c.active, Some(VoiceSource::Direct));
    }

    #[test]
    fn shared_editor_chunks_respect_utf16_boundaries() {
        let exactly = "🍜".repeat(42);
        assert_eq!(editor_requests(&exactly, VoiceSource::Aivoice2), [exactly]);
        let line = format!(
            "{}🍜{}。{}",
            "猫".repeat(83),
            "合".repeat(43),
            "明日の予定です。".repeat(55)
        );
        let vr = editor_requests(&line, VoiceSource::Voiceroid2);
        assert_eq!(vr.concat(), line);
        assert!(vr.iter().all(|s| s.encode_utf16().count() <= 28));
        let chunks = editor_requests(&line, VoiceSource::Aivoice2);
        assert_eq!(chunks[0], "猫".repeat(83));
        assert!(chunks[1].ends_with('。'));
        assert!(
            chunks
                .iter()
                .all(|s| !s.trim().is_empty() && s.encode_utf16().count() <= 84)
        );
        assert_eq!(chunks.concat(), line);
        assert_eq!(
            editor_requests(&format!("{}終", " ".repeat(168)), VoiceSource::Aivoice2),
            ["終"]
        );
    }

    #[test]
    fn bridge_auth_is_bound_to_explicit_port() {
        for configured in [None, Some(50021)] {
            assert_eq!(bridge_token(50700, configured, || panic!()).unwrap(), None);
        }
        let token = "a".repeat(24);
        let auth = |value| bridge_token(50700, Some(50700), || value);
        assert_eq!(auth(Some(token.clone())).unwrap(), Some(token.clone()));
        assert!(auth(None).is_err());
        for bad in [
            "x".repeat(23),
            format!("{token}\r\nInjected"),
            format!("{token} "),
        ] {
            assert!(auth(Some(bad)).is_err());
        }
    }

    #[test]
    fn bridge_split_must_preserve_text_and_fit_utf16() {
        let first = "🍜".repeat(14);
        let body = |parts: &[&str]| {
            serde_json::to_vec(&serde_json::json!({
                "script": parts.iter().map(|text| serde_json::json!({"text":text})).collect::<Vec<_>>()
            })).unwrap()
        };
        let text = format!("{first}猫");
        assert_eq!(
            bridge_parts(&text, &body(&[&first, "猫"])).unwrap(),
            [first.as_str(), "猫"]
        );
        for bad in [
            body(&[]),
            body(&[&text]),
            body(&["猫", &first]),
            body(&[&first, "", "猫"]),
            vec![],
        ] {
            assert!(bridge_parts(&text, &bad).is_err());
        }
    }

    #[test]
    fn stop_before_or_during_query_prevents_synthesis() {
        let stop = Arc::new(AtomicBool::new(true));
        assert!(
            synthesize_chunk(
                &VoiceEndpoint {
                    port: 0,
                    token: None
                },
                VoiceSource::Direct,
                0,
                "猫",
                &stop
            )
            .unwrap()
            .is_none()
        );
        stop.store(false, Ordering::Release);
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let cancel = stop.clone();
        let worker = thread::spawn(move || {
            let (mut socket, _) = listener.accept().unwrap();
            drop(listener);
            let mut request = BufReader::new(&socket).lines();
            assert!(
                request
                    .next()
                    .unwrap()
                    .unwrap()
                    .starts_with("POST /audio_query?")
            );
            while !request.next().unwrap().unwrap().is_empty() {}
            cancel.store(true, Ordering::Release);
            socket
                .write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\n{}")
                .unwrap();
        });
        assert!(
            synthesize_chunk(
                &VoiceEndpoint { port, token: None },
                VoiceSource::Direct,
                0,
                "猫",
                &stop
            )
            .unwrap()
            .is_none()
        );
        worker.join().unwrap();
    }

    fn s(items: &[&str]) -> Vec<String> {
        items.iter().map(|v| (*v).to_string()).collect()
    }

    #[test]
    fn parse_args_validates_paths_versions_and_flags() {
        assert_eq!(parse_args(&s(&["--help"])), Ok(CliCommand::Help));
        assert_eq!(parse_args(&s(&["devices"])), Ok(CliCommand::Devices));

        let abs = if cfg!(windows) {
            "C:\\soda\\bin"
        } else {
            "/opt/soda/bin"
        };
        let ok = parse_args(&s(&[
            "speak",
            "--python",
            abs,
            "--assets-dir",
            abs,
            "--runtime-dir",
            abs,
            "--data-dir",
            abs,
            "--core-version",
            "0.17.1",
            "--speaker",
            "8",
            "--text",
            "こんにちは",
            "--device",
            "0",
        ]));
        assert!(ok.is_ok(), "{ok:?}");

        for bad in [
            &[][..],
            &["bogus"],
            &["devices", "extra"],
            &[
                "speak",
                "--python",
                "relative/python",
                "--assets-dir",
                abs,
                "--runtime-dir",
                abs,
                "--data-dir",
                abs,
                "--core-version",
                "0.17.1",
                "--speaker",
                "8",
                "--text",
                "hi",
            ],
            &[
                "speak",
                "--python",
                abs,
                "--assets-dir",
                abs,
                "--runtime-dir",
                abs,
                "--data-dir",
                abs,
                "--core-version",
                "0.17.1",
                "--speaker",
                "8",
                "--text",
                "   ",
            ],
            &[
                "speak",
                "--python",
                abs,
                "--assets-dir",
                abs,
                "--runtime-dir",
                abs,
                "--data-dir",
                abs,
                "--core-version",
                "0.17.1",
                "--speaker",
                "8",
                "--text",
                "hi",
                "--device",
                "abc",
            ],
        ] {
            let err = parse_args(&s(bad)).unwrap_err();
            assert_eq!(err.exit_code(), 2, "case {bad:?} got {err:?}");
        }
    }

    #[test]
    fn wav_parser_accepts_valid_pcm_and_rejects_corrupt() {
        let wav = encode_wav_pcm16_mono(&vec![0u8; 3200]).unwrap();
        let parsed = ParsedWav::parse(&wav).unwrap();
        assert_eq!(parsed.sample_rate, 16_000);
        assert_eq!(parsed.channels, 1);
        assert_eq!(parsed.duration_ms(), 100);

        assert!(ParsedWav::parse(b"NOT_A_WAV").is_err());
        assert!(ParsedWav::parse(&wav[..44]).is_err()); // empty data
        assert!(ParsedWav::parse(&wav[..20]).is_err()); // truncated
    }

    #[test]
    fn percent_encoding_handles_utf8_japanese() {
        assert_eq!(percent_encode_query("abc-1.2_~"), "abc-1.2_~");
        assert_eq!(
            percent_encode_query("テスト"),
            "%E3%83%86%E3%82%B9%E3%83%88"
        );
    }
}
