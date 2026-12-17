//! Native Rust AIDEV plugin for Sodashitsu.
//!
//! Reads `.aidev/` (read-only), manages supervisor and worker agent sessions in
//! `<project>/.soda/aidev/`, exposes 19 semantic operations, and renders the
//! `aidev` app display and `progress` view.

pub mod agents;
pub mod data;
pub mod operations;
pub mod prompts;
pub mod ui;

use std::fmt;
use std::time::{SystemTime, UNIX_EPOCH};
use time::OffsetDateTime;
use time::format_description::well_known::Rfc3339;

/// Unified plugin error distinguishing expected user/validation failures from unexpected faults.
#[derive(Clone, Debug)]
pub struct PluginError {
    pub expected: bool,
    pub code: Option<String>,
    pub message: String,
}

impl PluginError {
    pub fn expected(message: impl Into<String>) -> Self {
        Self {
            expected: true,
            code: None,
            message: message.into(),
        }
    }

    pub fn coded(code: impl Into<String>, message: impl Into<String>) -> Self {
        Self {
            expected: true,
            code: Some(code.into()),
            message: message.into(),
        }
    }

    pub fn internal(message: impl Into<String>) -> Self {
        Self {
            expected: false,
            code: None,
            message: message.into(),
        }
    }

    pub fn public_message(&self) -> String {
        clip_hard(&self.message, 500)
    }
}

impl fmt::Display for PluginError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for PluginError {}

pub type Result<T> = std::result::Result<T, PluginError>;

/// Clip a string to at most `max_chars` Unicode scalar values, appending `…` if truncated.
pub fn clip_ellipsis(input: &str, max_chars: usize) -> String {
    if max_chars == 0 {
        return String::new();
    }
    let mut chars = input.chars();
    let prefix: String = chars.by_ref().take(max_chars).collect();
    if chars.next().is_some() {
        let mut out: String = prefix.chars().take(max_chars.saturating_sub(1)).collect();
        out.push('…');
        out
    } else {
        prefix
    }
}

/// Clip a string to at most `max_chars` Unicode scalar values without ellipsis.
pub fn clip_hard(input: &str, max_chars: usize) -> String {
    input.chars().take(max_chars).collect()
}

/// Current epoch timestamp in milliseconds.
pub fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

/// Format epoch milliseconds as an ISO-8601 UTC string (`YYYY-MM-DDTHH:MM:SS.mmmZ`).
pub fn format_iso(epoch_ms: i64) -> String {
    let nanos = i128::from(epoch_ms) * 1_000_000;
    OffsetDateTime::from_unix_timestamp_nanos(nanos)
        .ok()
        .and_then(|dt| dt.format(&Rfc3339).ok())
        .unwrap_or_else(|| "1970-01-01T00:00:00Z".to_owned())
}

/// Parse an ISO-8601 timestamp into epoch milliseconds.
pub fn parse_iso_ms(text: &str) -> Option<i64> {
    let dt = OffsetDateTime::parse(text.trim(), &Rfc3339).ok()?;
    Some((dt.unix_timestamp_nanos() / 1_000_000) as i64)
}

/// Compact timestamp suitable for prompt filenames (strips `-`, `:`, `.`).
pub fn compact_stamp(epoch_ms: i64) -> String {
    format_iso(epoch_ms).replace(['-', ':', '.'], "")
}
