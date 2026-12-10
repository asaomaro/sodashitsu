//! Current native terminal frames. Raw PTY bodies are borrowed without text decoding.
#[cfg(feature = "json")]
pub mod agent_display;
#[cfg(feature = "json")]
pub mod graph_agent;
use std::{error::Error, fmt};
use uuid::Uuid;
/// Default per-connection request budget on the management WebSocket.
pub const MANAGEMENT_REQUESTS_PER_SECOND: u32 = 20;

pub const FRAME_VERSION: u8 = 1;
pub const HEADER_BYTES: usize = 20;
pub const MAX_FRAME_BYTES: usize = 4 * 1024 * 1024;
pub const OUTPUT: u8 = 1;
pub const SNAPSHOT: u8 = 2;
pub const INPUT: u8 = 3;
#[derive(Debug, PartialEq, Eq)]
pub enum Frame<'a> {
    Output {
        pane_id: Uuid,
        chunk: &'a [u8],
    },
    Snapshot {
        pane_id: Uuid,
        cols: u16,
        rows: u16,
        text: &'a str,
    },
    Input {
        pane_id: Uuid,
        bytes: &'a [u8],
    },
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DecodeError {
    LimitExceeded,
    TruncatedHeader,
    InvalidMagic,
    UnsupportedVersion,
    UnknownType,
    InvalidPaneId,
    TruncatedSnapshotHeader,
    InvalidDimensions,
    InvalidUtf8,
}
impl fmt::Display for DecodeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::LimitExceeded => "frame exceeds byte budget",
            Self::TruncatedHeader => "truncated frame header",
            Self::InvalidMagic => "invalid frame magic",
            Self::UnsupportedVersion => "unsupported frame version",
            Self::UnknownType => "unknown frame type",
            Self::InvalidPaneId => "invalid pane UUID",
            Self::TruncatedSnapshotHeader => "truncated snapshot header",
            Self::InvalidDimensions => "invalid snapshot dimensions",
            Self::InvalidUtf8 => "invalid snapshot UTF-8",
        })
    }
}
impl Error for DecodeError {}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EncodeError {
    LimitExceeded,
    InvalidPaneId,
    InvalidDimensions,
}
impl fmt::Display for EncodeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::LimitExceeded => "frame exceeds byte budget",
            Self::InvalidPaneId => "invalid pane UUID",
            Self::InvalidDimensions => "invalid snapshot dimensions",
        })
    }
}
impl Error for EncodeError {}
pub fn decode_frame(frame: &[u8]) -> Result<Frame<'_>, DecodeError> {
    if frame.len() > MAX_FRAME_BYTES {
        return Err(DecodeError::LimitExceeded);
    }
    if frame.len() < HEADER_BYTES {
        return Err(DecodeError::TruncatedHeader);
    }
    if &frame[..2] != b"SD" {
        return Err(DecodeError::InvalidMagic);
    }
    if frame[2] != FRAME_VERSION {
        return Err(DecodeError::UnsupportedVersion);
    }
    if ![OUTPUT, SNAPSHOT, INPUT].contains(&frame[3]) {
        return Err(DecodeError::UnknownType);
    }
    let pane_id = Uuid::from_bytes(
        frame[4..HEADER_BYTES]
            .try_into()
            .expect("fixed UUID header"),
    );
    if pane_id.is_nil() {
        return Err(DecodeError::InvalidPaneId);
    }
    let body = &frame[HEADER_BYTES..];
    match frame[3] {
        OUTPUT => Ok(Frame::Output {
            pane_id,
            chunk: body,
        }),
        INPUT => Ok(Frame::Input {
            pane_id,
            bytes: body,
        }),
        SNAPSHOT => {
            if body.len() < 4 {
                return Err(DecodeError::TruncatedSnapshotHeader);
            }
            let cols = u16::from_le_bytes([body[0], body[1]]);
            let rows = u16::from_le_bytes([body[2], body[3]]);
            if cols == 0 || rows == 0 {
                return Err(DecodeError::InvalidDimensions);
            }
            let text = std::str::from_utf8(&body[4..]).map_err(|_| DecodeError::InvalidUtf8)?;
            Ok(Frame::Snapshot {
                pane_id,
                cols,
                rows,
                text,
            })
        }
        _ => unreachable!("validated frame type"),
    }
}
fn header(kind: u8, pane_id: Uuid, body_len: usize) -> Result<Vec<u8>, EncodeError> {
    if pane_id.is_nil() {
        return Err(EncodeError::InvalidPaneId);
    }
    let len = HEADER_BYTES
        .checked_add(body_len)
        .filter(|len| *len <= MAX_FRAME_BYTES)
        .ok_or(EncodeError::LimitExceeded)?;
    let mut frame = Vec::with_capacity(len);
    frame.extend_from_slice(b"SD");
    frame.extend_from_slice(&[FRAME_VERSION, kind]);
    frame.extend_from_slice(pane_id.as_bytes());
    Ok(frame)
}
pub fn encode_output_frame(pane_id: Uuid, chunk: &[u8]) -> Result<Vec<u8>, EncodeError> {
    let mut frame = header(OUTPUT, pane_id, chunk.len())?;
    frame.extend_from_slice(chunk);
    Ok(frame)
}
pub fn encode_input_frame(pane_id: Uuid, bytes: &[u8]) -> Result<Vec<u8>, EncodeError> {
    let mut frame = header(INPUT, pane_id, bytes.len())?;
    frame.extend_from_slice(bytes);
    Ok(frame)
}
pub fn encode_snapshot_frame(
    pane_id: Uuid,
    cols: u16,
    rows: u16,
    text: &str,
) -> Result<Vec<u8>, EncodeError> {
    if cols == 0 || rows == 0 {
        return Err(EncodeError::InvalidDimensions);
    }
    let len = text
        .len()
        .checked_add(4)
        .ok_or(EncodeError::LimitExceeded)?;
    let mut frame = header(SNAPSHOT, pane_id, len)?;
    frame.extend_from_slice(&cols.to_le_bytes());
    frame.extend_from_slice(&rows.to_le_bytes());
    frame.extend_from_slice(text.as_bytes());
    Ok(frame)
}

#[cfg(feature = "json")]
pub mod agent_conversation;
#[cfg(feature = "json")]
pub mod agent_history;
#[cfg(feature = "json")]
pub mod agent_integrations;
#[cfg(feature = "json")]
pub mod agent_keys;
#[cfg(feature = "json")]
pub mod agent_kind;
#[cfg(feature = "json")]
pub mod agent_names;
#[cfg(feature = "json")]
pub mod agent_prompt;
#[cfg(feature = "json")]
pub mod agent_report;
#[cfg(feature = "json")]
pub mod agent_start;

#[cfg(feature = "json")]
pub mod agent_summary;
#[cfg(feature = "json")]
pub mod agent_transfer;
#[cfg(feature = "json")]
pub mod agent_usage;
#[cfg(feature = "json")]
pub mod agent_usage_accounts;
#[cfg(feature = "json")]
pub mod agent_usage_report;
#[cfg(feature = "json")]
pub mod browser_context;
#[cfg(feature = "json")]
pub mod child_control;
#[cfg(feature = "json")]
pub mod child_transcript;
#[cfg(feature = "json")]
pub mod child_usage;
pub mod clipboard_image;
#[cfg(feature = "json")]
pub mod codex_children;
#[cfg(feature = "json")]
pub mod desktop_conversation;
#[cfg(feature = "json")]
pub mod desktop_reminders;
#[cfg(feature = "json")]
pub mod desktop_view;
#[cfg(feature = "json")]
pub mod dropped_file;
#[cfg(feature = "json")]
pub mod git_diff;
#[cfg(feature = "json")]
pub mod git_history;
#[cfg(feature = "json")]
pub mod graph;
#[cfg(feature = "json")]
pub mod graph_pane;
#[cfg(feature = "json")]
pub mod json;
pub mod local_tui;
#[cfg(feature = "json")]
pub mod notifications;
#[cfg(feature = "json")]
pub mod pane_invocation;
#[cfg(feature = "json")]
pub mod pane_question;
#[cfg(feature = "json")]
pub mod project_exec;
#[cfg(feature = "json")]
pub mod resource_monitor;
#[cfg(feature = "json")]
pub mod session_tools;
#[cfg(feature = "json")]
pub mod subagent_report;
#[cfg(feature = "json")]
pub mod voice_speakers;
#[cfg(feature = "json")]
pub mod web_preview;
#[cfg(feature = "json")]
pub mod work_binding;
#[cfg(feature = "json")]
pub mod work_memory;

#[cfg(feature = "json")]
pub mod terminal_files;

#[cfg(feature = "json")]
pub mod workspace_organization;
#[cfg(feature = "json")]
pub mod worktree_management;

#[cfg(feature = "json")]
pub mod custom_commands;
#[cfg(feature = "json")]
pub mod terminal_launch;

#[cfg(feature = "json")]
pub mod web_preferences;

#[cfg(feature = "json")]
pub mod statusline_wrap;

#[cfg(feature = "json")]
pub mod agent_usage_account_cost;

#[cfg(feature = "json")]
pub mod agent_usage_insights;

#[cfg(feature = "json")]
pub mod agent_usage_analysis;

#[cfg(feature = "json")]
pub mod desktop_cdp;

#[cfg(feature = "json")]
pub mod cursor_child_report;
#[cfg(feature = "json")]
pub mod cursor_usage_report;
