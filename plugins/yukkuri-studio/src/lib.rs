pub mod audit;
pub mod audit_ui;
pub mod completion;
pub mod delivery;
pub mod import;
pub mod instructions;
pub mod model;
pub mod notifications;
pub mod operation_state;
pub mod path_migrations;
pub mod playlist_routing;
pub mod preview;
pub mod production_controls;
pub mod requests;
pub mod search;
pub mod series;
pub mod session_controls;
pub mod sessions;
pub mod source;
pub mod studio;
pub mod tasks;
pub mod thumbnails;
pub mod ui;
pub mod youtube_feedback;
pub mod youtube_ui;

use sha2::{Digest, Sha256};
use std::fmt;
use std::fs::{Metadata, OpenOptions};
use std::io::Write;
#[cfg(unix)]
use std::os::unix::fs::{MetadataExt, OpenOptionsExt};
use std::path::{Component, Path, PathBuf};
use time::format_description::well_known::Rfc3339;
use time::{OffsetDateTime, UtcOffset};
use uuid::Uuid;

#[derive(Clone, Debug)]
pub struct StudioError {
    pub message: String,
    pub code: Option<String>,
    pub attempted: Option<bool>,
}

impl StudioError {
    pub fn new(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
            code: None,
            attempted: None,
        }
    }

    pub fn with_code(message: impl Into<String>, code: impl Into<String>) -> Self {
        Self {
            message: message.into(),
            code: Some(code.into()),
            attempted: None,
        }
    }

    pub fn with_attempted(message: impl Into<String>, attempted: Option<bool>) -> Self {
        Self {
            message: message.into(),
            code: None,
            attempted,
        }
    }

    pub fn is_enoent(&self) -> bool {
        self.code.as_deref() == Some("ENOENT")
    }
}

impl fmt::Display for StudioError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for StudioError {}

impl From<std::io::Error> for StudioError {
    fn from(err: std::io::Error) -> Self {
        let code = match err.kind() {
            std::io::ErrorKind::NotFound => Some("ENOENT".to_owned()),
            std::io::ErrorKind::AlreadyExists => Some("EEXIST".to_owned()),
            std::io::ErrorKind::TimedOut => Some("ETIMEDOUT".to_owned()),
            _ => None,
        };
        Self {
            message: err.to_string(),
            code,
            attempted: None,
        }
    }
}

impl From<serde_json::Error> for StudioError {
    fn from(err: serde_json::Error) -> Self {
        Self::new(err.to_string())
    }
}

pub type Result<T> = std::result::Result<T, StudioError>;

pub fn now_ms() -> i64 {
    let dt = OffsetDateTime::now_utc();
    (dt.unix_timestamp_nanos() / 1_000_000) as i64
}

pub fn now_iso() -> String {
    format_iso_ms(now_ms())
}

pub fn format_iso_ms(ms: i64) -> String {
    let nanos = (ms as i128) * 1_000_000;
    let dt = OffsetDateTime::from_unix_timestamp_nanos(nanos)
        .unwrap_or_else(|_| OffsetDateTime::UNIX_EPOCH);
    let ms_part = dt.millisecond();
    format!(
        "{:04}-{:02}-{:02}T{:02}:{:02}:{:02}.{:03}Z",
        dt.year(),
        u8::from(dt.month()),
        dt.day(),
        dt.hour(),
        dt.minute(),
        dt.second(),
        ms_part
    )
}

pub fn parse_iso_ms(s: &str) -> Option<i64> {
    if s.is_empty() {
        return None;
    }
    let dt = OffsetDateTime::parse(s, &Rfc3339).ok()?;
    Some((dt.unix_timestamp_nanos() / 1_000_000) as i64)
}

pub fn format_jst(iso: &str) -> Option<String> {
    let ms = parse_iso_ms(iso)?;
    let dt = OffsetDateTime::from_unix_timestamp_nanos((ms as i128) * 1_000_000).ok()?;
    let jst = dt.to_offset(UtcOffset::from_hms(9, 0, 0).ok()?);
    Some(format!(
        "{}/{}/{} {}:{:02}:{:02}",
        jst.year(),
        u8::from(jst.month()),
        jst.day(),
        jst.hour(),
        jst.minute(),
        jst.second()
    ))
}

pub fn format_jst_datetime_local(iso: &str) -> String {
    let Some(ms) = parse_iso_ms(iso) else {
        return String::new();
    };
    let Ok(dt) = OffsetDateTime::from_unix_timestamp_nanos((ms as i128) * 1_000_000) else {
        return String::new();
    };
    let Ok(offset) = UtcOffset::from_hms(9, 0, 0) else {
        return String::new();
    };
    let jst = dt.to_offset(offset);
    format!(
        "{:04}-{:02}-{:02}T{:02}:{:02}",
        jst.year(),
        u8::from(jst.month()),
        jst.day(),
        jst.hour(),
        jst.minute()
    )
}

pub fn sha256_hex(bytes: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(bytes);
    let digest = hasher.finalize();
    let mut out = String::with_capacity(64);
    for b in digest {
        use std::fmt::Write as _;
        let _ = write!(&mut out, "{b:02x}");
    }
    out
}

pub fn is_uuid_ci(s: &str) -> bool {
    let bytes = s.as_bytes();
    if bytes.len() != 36 {
        return false;
    }
    for (i, &b) in bytes.iter().enumerate() {
        if matches!(i, 8 | 13 | 18 | 23) {
            if b != b'-' {
                return false;
            }
        } else if !b.is_ascii_hexdigit() {
            return false;
        }
    }
    true
}

pub fn is_uuid_lower(s: &str) -> bool {
    s.len() == 36
        && s.bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b) || b == b'-')
}

pub fn pid_alive(pid: i32) -> bool {
    if pid <= 0 {
        return false;
    }
    #[cfg(unix)]
    {
        nix::sys::signal::kill(nix::unistd::Pid::from_raw(pid), None).is_ok()
    }
    #[cfg(not(unix))]
    {
        std::process::Command::new("tasklist")
            .args(["/FI", &format!("PID eq {pid}"), "/NH"])
            .output()
            .ok()
            .is_some_and(|o| String::from_utf8_lossy(&o.stdout).contains(&pid.to_string()))
    }
}

pub fn terminate_pid(pid: u32) {
    #[cfg(unix)]
    {
        let _ = nix::sys::signal::kill(
            nix::unistd::Pid::from_raw(pid as i32),
            nix::sys::signal::Signal::SIGTERM,
        );
    }
    #[cfg(not(unix))]
    {
        let _ = std::process::Command::new("taskkill")
            .args(["/PID", &pid.to_string(), "/F"])
            .output();
    }
}

pub fn stat_ino(meta: &Metadata) -> u64 {
    #[cfg(unix)]
    {
        meta.ino()
    }
    #[cfg(not(unix))]
    {
        let _ = meta;
        0
    }
}

pub fn stat_dev(meta: &Metadata) -> u64 {
    #[cfg(unix)]
    {
        meta.dev()
    }
    #[cfg(not(unix))]
    {
        let _ = meta;
        0
    }
}

pub fn open_options_0600() -> OpenOptions {
    let mut opts = OpenOptions::new();
    #[cfg(unix)]
    {
        opts.mode(0o600);
    }
    opts
}

pub fn normalize_lexical(path: &Path) -> PathBuf {
    let mut stack: Vec<Component<'_>> = Vec::new();
    for comp in path.components() {
        match comp {
            Component::CurDir => {}
            Component::ParentDir => match stack.last() {
                Some(Component::Normal(_)) => {
                    stack.pop();
                }
                Some(Component::RootDir) => {}
                _ => stack.push(comp),
            },
            other => stack.push(other),
        }
    }
    let mut out = PathBuf::new();
    for comp in stack {
        out.push(comp.as_os_str());
    }
    if out.as_os_str().is_empty() {
        PathBuf::from(".")
    } else {
        out
    }
}

pub fn resolve_path(base: &Path, input: &str) -> PathBuf {
    let p = Path::new(input);
    if p.is_absolute() {
        normalize_lexical(p)
    } else {
        normalize_lexical(&base.join(p))
    }
}

pub fn relative_path(base: &Path, target: &Path) -> PathBuf {
    let base = normalize_lexical(base);
    let target = normalize_lexical(target);
    let b_comps: Vec<_> = base.components().collect();
    let t_comps: Vec<_> = target.components().collect();
    let mut common = 0;
    while common < b_comps.len() && common < t_comps.len() && b_comps[common] == t_comps[common] {
        common += 1;
    }
    let mut out = PathBuf::new();
    for _ in common..b_comps.len() {
        out.push("..");
    }
    for comp in &t_comps[common..] {
        out.push(comp.as_os_str());
    }
    out
}

pub fn is_within_dir(base: &Path, candidate: &Path) -> bool {
    candidate != base && candidate.starts_with(base)
}

pub fn stat_identity(meta: &Metadata) -> String {
    #[cfg(unix)]
    {
        let mtime_ns = (meta.mtime() as i128) * 1_000_000_000 + (meta.mtime_nsec() as i128);
        let ctime_ns = (meta.ctime() as i128) * 1_000_000_000 + (meta.ctime_nsec() as i128);
        format!(
            "{}:{}:{}:{}:{}",
            meta.dev(),
            meta.ino(),
            meta.len(),
            mtime_ns,
            ctime_ns
        )
    }
    #[cfg(not(unix))]
    {
        let mtime_ns = meta
            .modified()
            .ok()
            .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
            .map(|d| d.as_nanos() as i128)
            .unwrap_or(0);
        let ctime_ns = meta
            .created()
            .ok()
            .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
            .map(|d| d.as_nanos() as i128)
            .unwrap_or(0);
        format!("0:0:{}:{}:{}", meta.len(), mtime_ns, ctime_ns)
    }
}

pub fn stat_mtime_ms(meta: &Metadata) -> i64 {
    #[cfg(unix)]
    {
        meta.mtime() * 1000 + meta.mtime_nsec() / 1_000_000
    }
    #[cfg(not(unix))]
    {
        meta.modified()
            .ok()
            .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
            .map(|d| d.as_millis() as i64)
            .unwrap_or(0)
    }
}

pub fn write_atomic(path: &Path, content: &[u8]) -> Result<()> {
    let tmp = PathBuf::from(format!("{}.{}.tmp", path.display(), Uuid::new_v4()));
    let mut file = open_options_0600()
        .write(true)
        .create_new(true)
        .open(&tmp)?;
    file.write_all(content)?;
    drop(file);
    std::fs::rename(&tmp, path)?;
    Ok(())
}

pub fn write_new_file_0600(path: &Path, content: &[u8]) -> Result<()> {
    let mut file = open_options_0600()
        .write(true)
        .create_new(true)
        .open(path)?;
    file.write_all(content)?;
    Ok(())
}

pub fn escape_html(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            _ => out.push(ch),
        }
    }
    out
}

pub fn studio_exe_path() -> String {
    std::env::current_exe()
        .ok()
        .and_then(|p| p.to_str().map(ToOwned::to_owned))
        .unwrap_or_else(|| "soda-plugin-yukkuri-studio".to_owned())
}

pub fn youtube_api_script_path() -> PathBuf {
    if let Ok(exe) = std::env::current_exe()
        && let Some(dir) = exe.parent()
    {
        let candidate = dir.join("youtube-api.py");
        if candidate.is_file() {
            return candidate;
        }
    }
    let manifest_candidate = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("youtube-api.py");
    if manifest_candidate.is_file() {
        return manifest_candidate;
    }
    PathBuf::from("youtube-api.py")
}
