//! Validated display hints. These values never authorize filesystem access.
use std::{
    fmt,
    path::{Path, PathBuf},
    sync::Arc,
};

pub const TITLE_BYTES: usize = 4096;
pub const CWD_URI_BYTES: usize = 16 * 1024;
pub const CWD_PATH_BYTES: usize = 4096;
pub const CLIPBOARD_BYTES: usize = 64 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InvalidMetadata {
    TooLarge,
    InvalidText,
    InvalidUri,
    InvalidPath,
    InvalidProgress,
}
impl fmt::Display for InvalidMetadata {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::TooLarge => "metadata exceeds its byte limit",
            Self::InvalidText => "invalid metadata text",
            Self::InvalidUri => "invalid current-directory file URI",
            Self::InvalidPath => "invalid current-directory path",
            Self::InvalidProgress => "invalid progress value",
        })
    }
}
impl std::error::Error for InvalidMetadata {}

#[derive(Clone, PartialEq, Eq)]
pub struct CwdHint {
    uri: Arc<str>,
}
impl fmt::Debug for CwdHint {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("CwdHint { file_uri: <redacted> }")
    }
}
fn decoded_path(path: &str) -> Result<String, InvalidMetadata> {
    let bytes = path.as_bytes();
    let mut decoded = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' {
            let hex = |v: u8| (v as char).to_digit(16).map(|n| n as u8);
            let high = bytes.get(i + 1).and_then(|&v| hex(v));
            let low = bytes.get(i + 2).and_then(|&v| hex(v));
            let (Some(high), Some(low)) = (high, low) else {
                return Err(InvalidMetadata::InvalidUri);
            };
            decoded.push(high * 16 + low);
            i += 3;
        } else {
            decoded.push(bytes[i]);
            i += 1;
        }
    }
    let value = String::from_utf8(decoded).map_err(|_| InvalidMetadata::InvalidUri)?;
    if value.chars().any(char::is_control) {
        return Err(InvalidMetadata::InvalidUri);
    }
    Ok(value)
}
impl CwdHint {
    pub fn from_uri(value: &str) -> Result<Self, InvalidMetadata> {
        if value.len() > CWD_URI_BYTES {
            return Err(InvalidMetadata::TooLarge);
        }
        if !value
            .get(..7)
            .is_some_and(|p| p.eq_ignore_ascii_case("file://"))
            || value
                .chars()
                .any(|c| c.is_control() || c == ' ' || c == '\\')
        {
            return Err(InvalidMetadata::InvalidUri);
        }
        // Parse the original path first: URL canonicalization must not hide an invalid escape.
        decoded_path(value)?;
        let uri = url::Url::parse(value).map_err(|_| InvalidMetadata::InvalidUri)?;
        if uri.scheme() != "file"
            || !uri.username().is_empty()
            || uri.password().is_some()
            || uri.port().is_some()
            || uri.query().is_some()
            || uri.fragment().is_some()
            || !uri.path().starts_with('/')
            || uri.as_str().len() > CWD_URI_BYTES
        {
            return Err(InvalidMetadata::InvalidUri);
        }
        decoded_path(uri.path())?;
        Ok(Self {
            uri: Arc::from(uri.as_str()),
        })
    }
    pub fn from_path(path: &Path) -> Result<Self, InvalidMetadata> {
        let text = path.to_str().ok_or(InvalidMetadata::InvalidPath)?;
        if text.len() > CWD_PATH_BYTES {
            return Err(InvalidMetadata::TooLarge);
        }
        if !path.is_absolute() || text.chars().any(char::is_control) {
            return Err(InvalidMetadata::InvalidPath);
        }
        let uri = url::Url::from_directory_path(path).map_err(|_| InvalidMetadata::InvalidPath)?;
        Self::from_uri(uri.as_str())
    }
    pub fn uri(&self) -> &str {
        &self.uri
    }
    /// Lexical conversion only; remote-host URIs can return None on this OS.
    pub fn local_path(&self) -> Option<PathBuf> {
        url::Url::parse(&self.uri).ok()?.to_file_path().ok()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProgressState {
    Normal,
    Error,
    Indeterminate,
    Paused,
}

/// Exact OSC values used by the foreground observer, separate from numeric progress.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProgressHint {
    Active,
    Cleared,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Progress {
    state: ProgressState,
    percent: Option<u8>,
}
impl Progress {
    pub fn new(state: u8, percent: Option<u8>) -> Result<Option<Self>, InvalidMetadata> {
        if percent.is_some_and(|v| v > 100) {
            return Err(InvalidMetadata::InvalidProgress);
        }
        let state = match state {
            0 => return Ok(None),
            1 if percent.is_some() => ProgressState::Normal,
            2 => ProgressState::Error,
            3 => ProgressState::Indeterminate,
            4 => ProgressState::Paused,
            _ => return Err(InvalidMetadata::InvalidProgress),
        };
        Ok(Some(Self {
            state,
            percent: if state == ProgressState::Indeterminate {
                None
            } else {
                percent
            },
        }))
    }
    pub fn state(self) -> ProgressState {
        self.state
    }
    pub fn percent(self) -> Option<u8> {
        self.percent
    }
}

#[derive(Clone, PartialEq, Eq)]
pub struct Metadata {
    title: Arc<str>,
    title_ignored_control: bool,
    progress: Option<Progress>,
    progress_hint: Option<ProgressHint>,
    progress_raw: Option<Arc<str>>,
    cwd: Option<CwdHint>,
    clipboard: Option<Arc<str>>,
    pending_clipboard: Option<String>,
}
impl Default for Metadata {
    fn default() -> Self {
        Self {
            title: Arc::from(""),
            title_ignored_control: false,
            progress: None,
            progress_hint: None,
            progress_raw: None,
            cwd: None,
            clipboard: None,
            pending_clipboard: None,
        }
    }
}
impl fmt::Debug for Metadata {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Metadata")
            .field("title_bytes", &self.title.len())
            .field("progress", &self.progress)
            .field("has_cwd", &self.cwd.is_some())
            .finish()
    }
}
impl Metadata {
    pub fn title(&self) -> &str {
        &self.title
    }
    pub fn progress(&self) -> Option<Progress> {
        self.progress
    }
    pub fn cwd(&self) -> Option<&CwdHint> {
        self.cwd.as_ref()
    }
    pub fn clipboard(&self) -> Option<&str> {
        self.clipboard.as_deref()
    }
    pub(crate) fn set_clipboard(&mut self, text: String) {
        if !text.is_empty() && text.len() <= CLIPBOARD_BYTES {
            self.clipboard = Some(Arc::from(text.as_str()));
            self.pending_clipboard = Some(text);
        }
    }
    pub(crate) fn take_pending_clipboard(&mut self) -> Option<String> {
        self.pending_clipboard.take()
    }
    pub fn into_observation_hints(self) -> (Option<Arc<str>>, Option<ProgressHint>) {
        (
            (!self.title_ignored_control).then_some(self.title),
            self.progress_hint,
        )
    }
    /// Display-only hints matching herdr: sanitized title and raw OSC 9;4 payload (`4;...`).
    pub fn into_display_hints(self) -> (Option<Arc<str>>, Option<Arc<str>>) {
        let title = (!self.title.is_empty()).then_some(self.title);
        let progress = self.progress_raw.or_else(|| {
            self.progress_hint.map(|hint| match hint {
                ProgressHint::Active => Arc::from("4;1;-1"),
                ProgressHint::Cleared => Arc::from("4;0;0"),
            })
        });
        (title, progress)
    }
    pub(crate) fn set_title(&mut self, title: String, ignored_control: bool) {
        if title.len() <= TITLE_BYTES && !title.chars().any(char::is_control) {
            self.title = Arc::from(title);
            self.title_ignored_control = ignored_control;
        }
    }
    pub(crate) fn set_progress(&mut self, state: u8, percent: Option<u8>) {
        if let Ok(progress) = Progress::new(state, percent) {
            self.progress_hint = None;
            self.progress = progress;
            self.progress_raw = Some(Arc::from(match percent {
                Some(pct) => format!("4;{state};{pct}"),
                None => format!("4;{state}"),
            }));
        }
    }
    pub(crate) fn set_progress_hint(&mut self, active: bool) {
        self.progress_hint = Some(if active {
            ProgressHint::Active
        } else {
            ProgressHint::Cleared
        });
        self.progress_raw = Some(Arc::from(if active { "4;1;-1" } else { "4;0;0" }));
    }
    pub(crate) fn set_cwd_uri(&mut self, uri: &str) {
        if let Ok(cwd) = CwdHint::from_uri(uri) {
            self.cwd = Some(cwd);
        }
    }
    pub(crate) fn set_cwd_path(&mut self, raw: &str) {
        let raw = if raw.len() >= 2 && raw.starts_with('"') && raw.ends_with('"') {
            &raw[1..raw.len() - 1]
        } else {
            raw
        };
        if let Ok(cwd) = CwdHint::from_path(Path::new(raw)) {
            self.cwd = Some(cwd);
        }
    }
}
