//! Cross-platform native audio recording core (`T10.03.audio-recording`).
//!
//! Captures 16 kHz / 16-bit signed LE mono PCM into a bounded buffer (max 60 s / 1.92 MiB),
//! supports immediate Stop (preserving captured audio for review/save) and Cancel (discarding
//! without writing any file), and saves standard RIFF/WAVE files with non-overwrite & symlink
//! protection.

use serde::Serialize;
use std::{
    fs::{self, OpenOptions},
    io::{self, BufRead, Write},
    path::{Path, PathBuf},
    process::ExitCode,
    sync::{
        Arc,
        atomic::{AtomicU8, Ordering},
    },
    thread,
    time::Duration,
};

pub const SAMPLE_RATE: u32 = 16_000;
pub const CHANNELS: u16 = 1;
pub const BITS_PER_SAMPLE: u16 = 16;
pub const MIN_DURATION_MS: u64 = 200;
pub const MAX_DURATION_MS: u64 = 60_000;
pub const DEFAULT_DURATION_MS: u64 = 5_000;
pub const MAX_PCM_BYTES: usize = (SAMPLE_RATE as usize) * 2 * (MAX_DURATION_MS as usize / 1000);

pub const USAGE: &str = "Usage: soda-desktop-recorder --help\n\
       soda-desktop-recorder devices\n\
       soda-desktop-recorder record [--device INDEX] [--max-ms 200..60000] [--out-wav PATH]\n\
Send 'stop' on stdin during 'record' to finish & keep audio (exit 0), or 'cancel' to discard without saving (exit 0).";

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct DeviceInfo {
    pub index: u32,
    pub id: String,
    pub name: String,
    pub backend: &'static str,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct RecordingSummary {
    pub samples: usize,
    pub duration_ms: u64,
    pub peak_abs: u32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RecordingBuffer {
    pub pcm_bytes: Vec<u8>,
}

impl RecordingBuffer {
    pub fn summary(&self) -> RecordingSummary {
        let samples = self.pcm_bytes.len() / 2;
        let duration_ms = ((samples as u64) * 1000) / (SAMPLE_RATE as u64);
        let mut peak_abs: u32 = 0;
        for pair in self.pcm_bytes.chunks_exact(2) {
            let sample = i16::from_le_bytes([pair[0], pair[1]]);
            let mag = (sample as i32).unsigned_abs();
            if mag > peak_abs {
                peak_abs = mag;
            }
        }
        RecordingSummary {
            samples,
            duration_ms,
            peak_abs,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RecordError {
    Input(&'static str),
    Unavailable(String),
    Failed(String),
}

impl RecordError {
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
            Self::Failed(_) => "record_failed",
        }
    }

    pub fn message(&self) -> &str {
        match self {
            Self::Input(m) => m,
            Self::Unavailable(m) | Self::Failed(m) => m,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum ControlSignal {
    Running = 0,
    Stop = 1,
    Cancel = 2,
}

#[derive(Clone, Default)]
pub struct RecordControl {
    state: Arc<AtomicU8>,
}

impl RecordControl {
    pub fn new() -> Self {
        Self {
            state: Arc::new(AtomicU8::new(ControlSignal::Running as u8)),
        }
    }

    pub fn request_stop(&self) {
        let _ = self.state.compare_exchange(
            ControlSignal::Running as u8,
            ControlSignal::Stop as u8,
            Ordering::AcqRel,
            Ordering::Acquire,
        );
    }

    pub fn request_cancel(&self) {
        self.state
            .store(ControlSignal::Cancel as u8, Ordering::Release);
    }

    pub fn signal(&self) -> ControlSignal {
        match self.state.load(Ordering::Acquire) {
            1 => ControlSignal::Stop,
            2 => ControlSignal::Cancel,
            _ => ControlSignal::Running,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RecordOutcome {
    Completed(RecordingBuffer),
    Stopped(RecordingBuffer),
    Cancelled,
}

/// Encode 16 kHz / 16-bit signed LE mono PCM bytes into a standard 44-byte header RIFF/WAVE blob.
pub fn encode_wav_pcm16_mono(pcm: &[u8]) -> Result<Vec<u8>, RecordError> {
    if pcm.len() > MAX_PCM_BYTES {
        return Err(RecordError::Failed(
            "recorded PCM exceeds 60s maximum buffer".into(),
        ));
    }
    let aligned_len = pcm.len() & !1;
    let data_len = u32::try_from(aligned_len)
        .map_err(|_| RecordError::Failed("recorded PCM length overflow".into()))?;
    let riff_len = 36u32
        .checked_add(data_len)
        .ok_or_else(|| RecordError::Failed("WAV RIFF length overflow".into()))?;
    let byte_rate = SAMPLE_RATE * u32::from(CHANNELS) * u32::from(BITS_PER_SAMPLE / 8);
    let block_align = CHANNELS * (BITS_PER_SAMPLE / 8);

    let mut out = Vec::with_capacity(44 + aligned_len);
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&riff_len.to_le_bytes());
    out.extend_from_slice(b"WAVE");
    out.extend_from_slice(b"fmt ");
    out.extend_from_slice(&16u32.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes()); // PCM
    out.extend_from_slice(&CHANNELS.to_le_bytes());
    out.extend_from_slice(&SAMPLE_RATE.to_le_bytes());
    out.extend_from_slice(&byte_rate.to_le_bytes());
    out.extend_from_slice(&block_align.to_le_bytes());
    out.extend_from_slice(&BITS_PER_SAMPLE.to_le_bytes());
    out.extend_from_slice(b"data");
    out.extend_from_slice(&data_len.to_le_bytes());
    out.extend_from_slice(&pcm[..aligned_len]);
    Ok(out)
}

/// Validate `--out-wav` target before recording or saving:
/// - Empty or NUL path -> Input (exit 2)
/// - Parent directory missing / symlink / non-dir -> Failed (exit 1)
/// - Target already exists (including broken symlink) -> Failed (exit 1)
pub fn validate_out_wav_target(path: &Path) -> Result<(), RecordError> {
    let raw = path.as_os_str().to_string_lossy();
    if raw.trim().is_empty() || raw.contains('\0') {
        return Err(RecordError::Input("out_wav path is empty or contains NUL"));
    }
    let parent = match path.parent() {
        Some(p) if !p.as_os_str().is_empty() => p,
        _ => Path::new("."),
    };
    let parent_meta = fs::symlink_metadata(parent)
        .map_err(|_| RecordError::Failed("out_wav parent directory does not exist".into()))?;
    if parent_meta.file_type().is_symlink() || !parent_meta.is_dir() {
        return Err(RecordError::Failed(
            "out_wav parent must be a real directory (not a symlink)".into(),
        ));
    }
    match fs::symlink_metadata(path) {
        Ok(_) => Err(RecordError::Failed(
            "out_wav target already exists (refusing to overwrite)".into(),
        )),
        Err(err) if err.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(_) => Err(RecordError::Failed(
            "cannot inspect out_wav target path".into(),
        )),
    }
}

/// Atomically create and write a WAV file without overwriting any existing path or following symlinks.
pub fn save_wav_exclusive(path: &Path, wav_bytes: &[u8]) -> Result<(), RecordError> {
    validate_out_wav_target(path)?;
    let mut opts = OpenOptions::new();
    opts.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opts.mode(0o600);
    }
    let mut file = opts
        .open(path)
        .map_err(|e| RecordError::Failed(format!("could not create WAV file exclusively: {e}")))?;
    if let Err(e) = file.write_all(wav_bytes).and_then(|_| file.sync_all()) {
        let _ = fs::remove_file(path);
        return Err(RecordError::Failed(format!("failed writing WAV file: {e}")));
    }
    Ok(())
}

#[cfg(target_os = "windows")]
mod backend {
    use super::*;
    use std::time::Instant;
    use windows_sys::Win32::Media::Audio::{
        CALLBACK_NULL, HWAVEIN, WAVE_FORMAT_PCM, WAVEFORMATEX, WAVEHDR, WAVEINCAPSW, WHDR_DONE,
        waveInAddBuffer, waveInClose, waveInGetDevCapsW, waveInGetNumDevs, waveInOpen,
        waveInPrepareHeader, waveInReset, waveInStart, waveInStop, waveInUnprepareHeader,
    };

    const MMSYSERR_NOERROR: u32 = 0;

    pub const NAME: &str = "windows-wavein";

    pub fn list_devices() -> Result<Vec<DeviceInfo>, RecordError> {
        let count = unsafe { waveInGetNumDevs() };
        if count == 0 {
            return Err(RecordError::Unavailable(
                "no Windows waveIn recording devices found".into(),
            ));
        }
        let mut devices = Vec::with_capacity(count as usize);
        for index in 0..count {
            let mut caps: WAVEINCAPSW = unsafe { std::mem::zeroed() };
            let rc = unsafe {
                waveInGetDevCapsW(
                    index as usize,
                    &mut caps,
                    std::mem::size_of::<WAVEINCAPSW>() as u32,
                )
            };
            if rc != MMSYSERR_NOERROR {
                continue;
            }
            let sz = caps.szPname;
            let nul = sz.iter().position(|&c| c == 0).unwrap_or(sz.len());
            let name = String::from_utf16_lossy(&sz[..nul]).trim().to_string();
            devices.push(DeviceInfo {
                index,
                id: index.to_string(),
                name: if name.is_empty() {
                    format!("Audio Input #{index}")
                } else {
                    name
                },
                backend: NAME,
            });
        }
        if devices.is_empty() {
            return Err(RecordError::Unavailable(
                "no readable Windows waveIn recording devices found".into(),
            ));
        }
        Ok(devices)
    }

    struct WaveInGuard {
        handle: HWAVEIN,
        headers: Vec<Box<WAVEHDR>>,
        prepared_count: usize,
        _buffers: Vec<Box<[u8]>>,
    }

    impl Drop for WaveInGuard {
        fn drop(&mut self) {
            unsafe {
                let _ = waveInReset(self.handle);
                for hdr in self.headers.iter_mut().take(self.prepared_count) {
                    let _ = waveInUnprepareHeader(
                        self.handle,
                        hdr.as_mut(),
                        std::mem::size_of::<WAVEHDR>() as u32,
                    );
                }
                let _ = waveInClose(self.handle);
            }
        }
    }

    pub fn record_pcm(
        device_index: Option<u32>,
        max_duration: Duration,
        control: &RecordControl,
    ) -> Result<RecordOutcome, RecordError> {
        let devices = list_devices()?;
        let chosen = match device_index {
            Some(idx) => devices
                .iter()
                .find(|d| d.index == idx)
                .map(|d| d.index)
                .ok_or_else(|| {
                    RecordError::Failed(format!("recording device index {idx} not found"))
                })?,
            None => devices[0].index,
        };

        let format = WAVEFORMATEX {
            wFormatTag: WAVE_FORMAT_PCM as u16,
            nChannels: CHANNELS,
            nSamplesPerSec: SAMPLE_RATE,
            nAvgBytesPerSec: SAMPLE_RATE * u32::from(CHANNELS) * u32::from(BITS_PER_SAMPLE / 8),
            nBlockAlign: CHANNELS * (BITS_PER_SAMPLE / 8),
            wBitsPerSample: BITS_PER_SAMPLE,
            cbSize: 0,
        };

        let mut handle: HWAVEIN = std::ptr::null_mut();
        let rc = unsafe { waveInOpen(&mut handle, chosen, &format, 0, 0, CALLBACK_NULL) };
        if rc != MMSYSERR_NOERROR || handle.is_null() {
            return Err(RecordError::Failed(format!(
                "waveInOpen failed with code {rc}"
            )));
        }

        const CHUNK_BYTES: usize = 3200; // 100ms at 16 kHz, 16-bit mono
        const NUM_BUFFERS: usize = 4;
        let mut buffers: Vec<Box<[u8]>> = (0..NUM_BUFFERS)
            .map(|_| vec![0u8; CHUNK_BYTES].into_boxed_slice())
            .collect();
        let mut headers: Vec<Box<WAVEHDR>> = buffers
            .iter_mut()
            .map(|buf| {
                let mut hdr: WAVEHDR = unsafe { std::mem::zeroed() };
                hdr.lpData = buf.as_mut_ptr();
                hdr.dwBufferLength = buf.len() as u32;
                Box::new(hdr)
            })
            .collect();

        let mut guard = WaveInGuard {
            handle,
            headers,
            prepared_count: 0,
            _buffers: buffers,
        };

        for idx in 0..guard.headers.len() {
            let prep = unsafe {
                waveInPrepareHeader(
                    guard.handle,
                    guard.headers[idx].as_mut(),
                    std::mem::size_of::<WAVEHDR>() as u32,
                )
            };
            if prep != MMSYSERR_NOERROR {
                return Err(RecordError::Failed(format!(
                    "waveInPrepareHeader failed with code {prep}"
                )));
            }
            guard.prepared_count = idx + 1;
            let add = unsafe {
                waveInAddBuffer(
                    guard.handle,
                    guard.headers[idx].as_mut(),
                    std::mem::size_of::<WAVEHDR>() as u32,
                )
            };
            if add != MMSYSERR_NOERROR {
                return Err(RecordError::Failed(format!(
                    "waveInAddBuffer failed with code {add}"
                )));
            }
        }

        let start_rc = unsafe { waveInStart(guard.handle) };
        if start_rc != MMSYSERR_NOERROR {
            return Err(RecordError::Failed(format!(
                "waveInStart failed with code {start_rc}"
            )));
        }

        let started = Instant::now();
        let mut pcm = Vec::new();
        let mut outcome_kind = ControlSignal::Running;

        loop {
            for hdr in &mut guard.headers {
                if (hdr.dwFlags & WHDR_DONE) != 0 {
                    let n = (hdr.dwBytesRecorded as usize).min(hdr.dwBufferLength as usize);
                    if n > 0 && pcm.len() < MAX_PCM_BYTES {
                        let take = n.min(MAX_PCM_BYTES - pcm.len());
                        let slice =
                            unsafe { std::slice::from_raw_parts(hdr.lpData as *const u8, take) };
                        pcm.extend_from_slice(slice);
                    }
                    hdr.dwFlags &= !WHDR_DONE;
                    hdr.dwBytesRecorded = 0;
                    if control.signal() == ControlSignal::Running
                        && started.elapsed() < max_duration
                        && pcm.len() < MAX_PCM_BYTES
                    {
                        let _ = unsafe {
                            waveInAddBuffer(
                                guard.handle,
                                hdr.as_mut(),
                                std::mem::size_of::<WAVEHDR>() as u32,
                            )
                        };
                    }
                }
            }

            let sig = control.signal();
            if sig != ControlSignal::Running {
                outcome_kind = sig;
                break;
            }
            if started.elapsed() >= max_duration || pcm.len() >= MAX_PCM_BYTES {
                break;
            }
            thread::sleep(Duration::from_millis(20));
        }

        unsafe {
            let _ = waveInStop(guard.handle);
            let _ = waveInReset(guard.handle);
        }
        // Drain any partially filled buffers returned by waveInReset.
        if outcome_kind != ControlSignal::Cancel {
            for hdr in &guard.headers {
                if (hdr.dwFlags & WHDR_DONE) != 0 {
                    let n = (hdr.dwBytesRecorded as usize).min(hdr.dwBufferLength as usize);
                    if n > 0 && pcm.len() < MAX_PCM_BYTES {
                        let take = n.min(MAX_PCM_BYTES - pcm.len());
                        let slice =
                            unsafe { std::slice::from_raw_parts(hdr.lpData as *const u8, take) };
                        pcm.extend_from_slice(slice);
                    }
                }
            }
        }
        drop(guard);

        match outcome_kind {
            ControlSignal::Cancel => Ok(RecordOutcome::Cancelled),
            ControlSignal::Stop => Ok(RecordOutcome::Stopped(RecordingBuffer { pcm_bytes: pcm })),
            ControlSignal::Running => {
                Ok(RecordOutcome::Completed(RecordingBuffer { pcm_bytes: pcm }))
            }
        }
    }
}

#[cfg(target_os = "linux")]
mod backend {
    use super::*;
    use std::{
        io::Read,
        process::{Command, Stdio},
        time::Instant,
    };

    pub const NAME: &str = "linux-audio";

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

    pub fn list_devices() -> Result<Vec<DeviceInfo>, RecordError> {
        let mut devices = Vec::new();
        let has_pulse = std::env::var_os("PULSE_SERVER").is_some()
            || Path::new("/mnt/wslg/PulseServer").exists();
        let has_alsa = Path::new("/dev/snd").is_dir();

        if let Some(_ffmpeg) = find_in_path("ffmpeg") {
            if has_pulse {
                devices.push(DeviceInfo {
                    index: devices.len() as u32,
                    id: "pulse:default".into(),
                    name: "PulseAudio 既定入力 (default)".into(),
                    backend: NAME,
                });
            }
            if has_alsa {
                devices.push(DeviceInfo {
                    index: devices.len() as u32,
                    id: "alsa:default".into(),
                    name: "ALSA 既定入力 (default)".into(),
                    backend: NAME,
                });
            }
        } else if find_in_path("arecord").is_some() && (has_alsa || has_pulse) {
            devices.push(DeviceInfo {
                index: 0,
                id: "alsa:default".into(),
                name: "ALSA 既定入力 (arecord)".into(),
                backend: NAME,
            });
        }

        if devices.is_empty() {
            return Err(RecordError::Unavailable(
                "no Linux audio recording tool/device (ffmpeg/arecord + PulseAudio/ALSA) available"
                    .into(),
            ));
        }
        Ok(devices)
    }

    pub fn record_pcm(
        device_index: Option<u32>,
        max_duration: Duration,
        control: &RecordControl,
    ) -> Result<RecordOutcome, RecordError> {
        let devices = list_devices()?;
        let chosen = match device_index {
            Some(idx) => devices.iter().find(|d| d.index == idx).ok_or_else(|| {
                RecordError::Failed(format!("recording device index {idx} not found"))
            })?,
            None => &devices[0],
        };

        let mut cmd = if let Some(ffmpeg) = find_in_path("ffmpeg") {
            let mut c = Command::new(ffmpeg);
            let (fmt, input) = chosen.id.split_once(':').unwrap_or(("pulse", "default"));
            if fmt == "pulse"
                && std::env::var_os("PULSE_SERVER").is_none()
                && Path::new("/mnt/wslg/PulseServer").exists()
            {
                c.env("PULSE_SERVER", "unix:/mnt/wslg/PulseServer");
            }
            c.args([
                "-loglevel",
                "error",
                "-f",
                fmt,
                "-i",
                input,
                "-ac",
                "1",
                "-ar",
                "16000",
                "-f",
                "s16le",
                "pipe:1",
            ]);
            c
        } else if let Some(arecord) = find_in_path("arecord") {
            let mut c = Command::new(arecord);
            c.args(["-q", "-f", "S16_LE", "-c", "1", "-r", "16000", "-t", "raw"]);
            c
        } else {
            return Err(RecordError::Unavailable(
                "neither ffmpeg nor arecord is installed".into(),
            ));
        };

        let mut child = cmd
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|e| RecordError::Failed(format!("failed to spawn audio recorder: {e}")))?;

        let mut stdout = child
            .stdout
            .take()
            .ok_or_else(|| RecordError::Failed("recorder stdout unavailable".into()))?;
        let pcm_shared = Arc::new(std::sync::Mutex::new(Vec::<u8>::new()));
        let pcm_writer = Arc::clone(&pcm_shared);
        let reader_thread = thread::spawn(move || {
            let mut chunk = [0u8; 4096];
            loop {
                match stdout.read(&mut chunk) {
                    Ok(0) | Err(_) => break,
                    Ok(n) => {
                        let mut guard = pcm_writer.lock().unwrap_or_else(|e| e.into_inner());
                        if guard.len() >= MAX_PCM_BYTES {
                            break;
                        }
                        let take = n.min(MAX_PCM_BYTES - guard.len());
                        guard.extend_from_slice(&chunk[..take]);
                    }
                }
            }
        });

        let started = Instant::now();
        let mut outcome_kind = ControlSignal::Running;
        loop {
            let sig = control.signal();
            if sig != ControlSignal::Running {
                outcome_kind = sig;
                break;
            }
            if let Ok(Some(_)) = child.try_wait() {
                break;
            }
            if started.elapsed() >= max_duration {
                break;
            }
            let reached_cap = pcm_shared
                .lock()
                .map(|g| g.len() >= MAX_PCM_BYTES)
                .unwrap_or(false);
            if reached_cap {
                break;
            }
            thread::sleep(Duration::from_millis(25));
        }

        let _ = child.kill();
        let _ = child.wait();
        let _ = reader_thread.join();

        let pcm = pcm_shared.lock().map(|g| g.clone()).unwrap_or_default();
        match outcome_kind {
            ControlSignal::Cancel => Ok(RecordOutcome::Cancelled),
            ControlSignal::Stop => Ok(RecordOutcome::Stopped(RecordingBuffer { pcm_bytes: pcm })),
            ControlSignal::Running => {
                Ok(RecordOutcome::Completed(RecordingBuffer { pcm_bytes: pcm }))
            }
        }
    }
}

#[cfg(not(any(target_os = "windows", target_os = "linux")))]
mod backend {
    use super::*;

    pub const NAME: &str = "unsupported";

    pub fn list_devices() -> Result<Vec<DeviceInfo>, RecordError> {
        Err(RecordError::Unavailable(
            "native audio recording is not verified on this platform".into(),
        ))
    }

    pub fn record_pcm(
        _device_index: Option<u32>,
        _max_duration: Duration,
        _control: &RecordControl,
    ) -> Result<RecordOutcome, RecordError> {
        Err(RecordError::Unavailable(
            "native audio recording is not verified on this platform".into(),
        ))
    }
}

pub fn backend_name() -> &'static str {
    backend::NAME
}

pub fn list_devices() -> Result<Vec<DeviceInfo>, RecordError> {
    backend::list_devices()
}

pub fn record_pcm(
    device_index: Option<u32>,
    max_duration: Duration,
    control: &RecordControl,
) -> Result<RecordOutcome, RecordError> {
    backend::record_pcm(device_index, max_duration, control)
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RecordArgs {
    pub device: Option<u32>,
    pub max_ms: u64,
    pub out_wav: Option<PathBuf>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CliCommand {
    Help,
    Devices,
    Record(RecordArgs),
}

pub fn parse_args(args: &[String]) -> Result<CliCommand, RecordError> {
    let Some((cmd, rest)) = args.split_first() else {
        return Err(RecordError::Input(USAGE));
    };
    match cmd.as_str() {
        "--help" | "-h" => {
            if rest.is_empty() {
                Ok(CliCommand::Help)
            } else {
                Err(RecordError::Input("unexpected arguments after --help"))
            }
        }
        "devices" => {
            if rest.is_empty() {
                Ok(CliCommand::Devices)
            } else {
                Err(RecordError::Input(
                    "devices does not accept extra arguments",
                ))
            }
        }
        "record" => {
            let mut device: Option<u32> = None;
            let mut max_ms: u64 = DEFAULT_DURATION_MS;
            let mut out_wav: Option<PathBuf> = None;
            let mut i = 0;
            while i < rest.len() {
                let flag = rest[i].as_str();
                if flag == "--help" || flag == "-h" {
                    return Ok(CliCommand::Help);
                }
                let Some(val) = rest.get(i + 1) else {
                    return Err(RecordError::Input("missing value for flag"));
                };
                match flag {
                    "--device" => {
                        device = Some(
                            val.parse::<u32>()
                                .map_err(|_| RecordError::Input("invalid --device index"))?,
                        );
                    }
                    "--max-ms" => {
                        max_ms = val
                            .parse::<u64>()
                            .map_err(|_| RecordError::Input("invalid --max-ms integer"))?;
                    }
                    "--out-wav" => {
                        if val.trim().is_empty() || val.contains('\0') {
                            return Err(RecordError::Input(
                                "out_wav path is empty or contains NUL",
                            ));
                        }
                        out_wav = Some(PathBuf::from(val));
                    }
                    _ => return Err(RecordError::Input("unknown argument for record")),
                }
                i += 2;
            }
            if !(MIN_DURATION_MS..=MAX_DURATION_MS).contains(&max_ms) {
                return Err(RecordError::Input("max_ms must be between 200 and 60000"));
            }
            Ok(CliCommand::Record(RecordArgs {
                device,
                max_ms,
                out_wav,
            }))
        }
        _ => Err(RecordError::Input(
            "unknown subcommand (expected devices or record)",
        )),
    }
}

fn emit_error(err: &RecordError) -> ExitCode {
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
        CliCommand::Devices => match list_devices() {
            Ok(devices) => {
                let payload = serde_json::json!({
                    "backend": backend::NAME,
                    "devices": devices,
                });
                let _ = writeln!(io::stdout().lock(), "{payload}");
                ExitCode::SUCCESS
            }
            Err(err) => emit_error(&err),
        },
        CliCommand::Record(req) => {
            if let Some(wav) = &req.out_wav {
                if let Err(err) = validate_out_wav_target(wav) {
                    return emit_error(&err);
                }
            }
            let control = RecordControl::new();
            let ctl_reader = control.clone();
            let _stdin_watcher = thread::spawn(move || {
                let stdin = io::stdin();
                let mut line = String::new();
                while let Ok(n) = stdin.lock().read_line(&mut line) {
                    if n == 0 {
                        break;
                    }
                    let trimmed = line.trim();
                    if trimmed.eq_ignore_ascii_case("stop") {
                        ctl_reader.request_stop();
                        break;
                    }
                    if trimmed.eq_ignore_ascii_case("cancel") {
                        ctl_reader.request_cancel();
                        break;
                    }
                    line.clear();
                }
            });

            match record_pcm(req.device, Duration::from_millis(req.max_ms), &control) {
                Ok(RecordOutcome::Cancelled) => {
                    let payload = serde_json::json!({
                        "status": "cancelled",
                        "backend": backend::NAME,
                    });
                    let _ = writeln!(io::stdout().lock(), "{payload}");
                    ExitCode::SUCCESS
                }
                Ok(RecordOutcome::Completed(buf)) => {
                    finish_recording("completed", buf, req.out_wav.as_deref())
                }
                Ok(RecordOutcome::Stopped(buf)) => {
                    finish_recording("stopped", buf, req.out_wav.as_deref())
                }
                Err(err) => emit_error(&err),
            }
        }
    }
}

fn finish_recording(
    status: &'static str,
    buf: RecordingBuffer,
    out_wav: Option<&Path>,
) -> ExitCode {
    let summary = buf.summary();
    let saved_path = if let Some(path) = out_wav {
        let wav = match encode_wav_pcm16_mono(&buf.pcm_bytes) {
            Ok(w) => w,
            Err(err) => return emit_error(&err),
        };
        if let Err(err) = save_wav_exclusive(path, &wav) {
            return emit_error(&err);
        }
        Some(path.to_string_lossy().into_owned())
    } else {
        None
    };
    let mut obj = serde_json::Map::new();
    obj.insert("status".into(), serde_json::json!(status));
    obj.insert("backend".into(), serde_json::json!(backend::NAME));
    obj.insert("samples".into(), serde_json::json!(summary.samples));
    obj.insert("duration_ms".into(), serde_json::json!(summary.duration_ms));
    obj.insert("peak_abs".into(), serde_json::json!(summary.peak_abs));
    if let Some(p) = saved_path {
        obj.insert("out_wav".into(), serde_json::json!(p));
    }
    let _ = writeln!(io::stdout().lock(), "{}", serde_json::Value::Object(obj));
    ExitCode::SUCCESS
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s(items: &[&str]) -> Vec<String> {
        items.iter().map(|v| (*v).to_string()).collect()
    }

    #[test]
    fn parse_args_accepts_valid_and_rejects_invalid() {
        assert_eq!(parse_args(&s(&["--help"])), Ok(CliCommand::Help));
        assert_eq!(parse_args(&s(&["devices"])), Ok(CliCommand::Devices));
        assert_eq!(
            parse_args(&s(&["record", "--device", "0", "--max-ms", "1500"])),
            Ok(CliCommand::Record(RecordArgs {
                device: Some(0),
                max_ms: 1500,
                out_wav: None,
            }))
        );
        for bad in [
            &[][..],
            &["bogus"],
            &["devices", "extra"],
            &["record", "--device", "abc"],
            &["record", "--max-ms", "199"],
            &["record", "--max-ms", "60001"],
            &["record", "--out-wav", ""],
            &["record", "--unknown", "1"],
        ] {
            let err = parse_args(&s(bad)).unwrap_err();
            assert_eq!(err.exit_code(), 2, "case {bad:?} got {err:?}");
        }
    }

    #[test]
    fn wav_encoder_and_summary_produce_valid_riff_wave() {
        let mut pcm = Vec::new();
        for sample in [0i16, 1000, -32768, 500] {
            pcm.extend_from_slice(&sample.to_le_bytes());
        }
        let buf = RecordingBuffer {
            pcm_bytes: pcm.clone(),
        };
        let sum = buf.summary();
        assert_eq!(sum.samples, 4);
        assert_eq!(sum.peak_abs, 32768);

        let wav = encode_wav_pcm16_mono(&pcm).unwrap();
        assert_eq!(&wav[0..4], b"RIFF");
        assert_eq!(&wav[8..12], b"WAVE");
        assert_eq!(&wav[12..16], b"fmt ");
        assert_eq!(&wav[36..40], b"data");
        assert_eq!(wav.len(), 44 + 8);
    }

    #[test]
    fn save_wav_exclusive_protects_existing_files_and_missing_parent() {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!(
            "soda-audio-rec-test-{}-{nanos}",
            std::process::id()
        ));
        fs::create_dir_all(&dir).unwrap();
        let wav = encode_wav_pcm16_mono(&[0u8; 32]).unwrap();

        let target = dir.join("rec.wav");
        save_wav_exclusive(&target, &wav).unwrap();
        assert_eq!(fs::read(&target).unwrap(), wav);

        // Second write to same path must fail with exit 1 and keep bytes untouched
        let err = save_wav_exclusive(&target, b"overwrite").unwrap_err();
        assert_eq!(err.exit_code(), 1);
        assert_eq!(fs::read(&target).unwrap(), wav);

        // Missing parent fails with exit 1
        let missing = dir.join("nope").join("rec.wav");
        assert_eq!(
            save_wav_exclusive(&missing, &wav).unwrap_err().exit_code(),
            1
        );

        let _ = fs::remove_dir_all(&dir);
    }
}
