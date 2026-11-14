//! Existing Sodashitsu terminal frame format. Domain UUID validation is separate.
use std::{borrow::Cow, error::Error, fmt};

pub const OUTPUT: u8 = 1;
pub const SNAPSHOT: u8 = 2;
pub const INPUT: u8 = 3;

#[derive(Debug, PartialEq, Eq)]
pub enum Frame<'a> {
    Output {
        pane_id: Cow<'a, str>,
        chunk: &'a [u8],
    },
    Snapshot {
        pane_id: Cow<'a, str>,
        cols: u16,
        rows: u16,
        text: Cow<'a, str>,
    },
    Input {
        pane_id: Cow<'a, str>,
        bytes: &'a [u8],
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DecodeError {
    TooShort,
    TruncatedPaneId,
    TruncatedSnapshotHeader,
    UnknownType(u8),
}

impl fmt::Display for DecodeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::TooShort => f.write_str("frame too short"),
            Self::TruncatedPaneId => f.write_str("frame truncated (pane id)"),
            Self::TruncatedSnapshotHeader => f.write_str("frame truncated (snapshot header)"),
            Self::UnknownType(kind) => write!(f, "unknown frame type: {kind}"),
        }
    }
}
impl Error for DecodeError {}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EncodeError {
    pane_id: String,
}
impl fmt::Display for EncodeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "pane id too long for frame header: {}", self.pane_id)
    }
}
impl Error for EncodeError {}

// Match JavaScript's default TextDecoder: consume one leading UTF-8 BOM,
// replace malformed sequences. Raw PTY bodies never pass through this function.
fn decode_text(bytes: &[u8]) -> Cow<'_, str> {
    String::from_utf8_lossy(bytes.strip_prefix(&[0xef, 0xbb, 0xbf]).unwrap_or(bytes))
}

pub fn decode_frame(frame: &[u8]) -> Result<Frame<'_>, DecodeError> {
    if frame.len() < 2 {
        return Err(DecodeError::TooShort);
    }
    let body_start = 2 + usize::from(frame[1]);
    if frame.len() < body_start {
        return Err(DecodeError::TruncatedPaneId);
    }
    let pane_id = decode_text(&frame[2..body_start]);
    let body = &frame[body_start..];
    match frame[0] {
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
            Ok(Frame::Snapshot {
                pane_id,
                cols: u16::from_le_bytes([body[0], body[1]]),
                rows: u16::from_le_bytes([body[2], body[3]]),
                text: decode_text(&body[4..]),
            })
        }
        kind => Err(DecodeError::UnknownType(kind)),
    }
}

fn header(kind: u8, pane_id: &str) -> Result<Vec<u8>, EncodeError> {
    let length = u8::try_from(pane_id.len()).map_err(|_| EncodeError {
        pane_id: pane_id.into(),
    })?;
    let mut bytes = Vec::with_capacity(2 + pane_id.len());
    bytes.extend_from_slice(&[kind, length]);
    bytes.extend_from_slice(pane_id.as_bytes());
    Ok(bytes)
}

pub fn encode_output_frame(pane_id: &str, chunk: &[u8]) -> Result<Vec<u8>, EncodeError> {
    let mut frame = header(OUTPUT, pane_id)?;
    frame.extend_from_slice(chunk);
    Ok(frame)
}
pub fn encode_input_frame(pane_id: &str, bytes: &[u8]) -> Result<Vec<u8>, EncodeError> {
    let mut frame = header(INPUT, pane_id)?;
    frame.extend_from_slice(bytes);
    Ok(frame)
}
pub fn encode_snapshot_frame(
    pane_id: &str,
    cols: u16,
    rows: u16,
    text: &str,
) -> Result<Vec<u8>, EncodeError> {
    let mut frame = header(SNAPSHOT, pane_id)?;
    frame.extend_from_slice(&cols.to_le_bytes());
    frame.extend_from_slice(&rows.to_le_bytes());
    frame.extend_from_slice(text.as_bytes());
    Ok(frame)
}

#[cfg(feature = "json")]
pub mod raw_json;

#[cfg(feature = "json-values")]
pub mod json_values;
