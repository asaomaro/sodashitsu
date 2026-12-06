//! Narrow ordinary desktop viewer wire. Source and authority are owned elsewhere.
use crate::json::{self, Error, Limits};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

pub const CONTROL_BYTES: usize = 16 * 1024;
pub const HELPER_LINE_BYTES: usize = 3 * 1024 * 1024;
pub const JPEG_BYTES: usize = 2 * 1024 * 1024;
pub const HEADER_BYTES: usize = 2048;
pub const MAX_SAFE: u64 = 9_007_199_254_740_991;
const LIMITS: Limits = Limits {
    input_bytes: CONTROL_BYTES,
    output_bytes: CONTROL_BYTES,
    max_depth: 8,
    max_nodes: 128,
};

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Options {
    pub width: u16,
    pub fps: u8,
    pub quality: u8,
}
impl Options {
    pub fn valid(&self) -> bool {
        (320..=1920).contains(&self.width)
            && (1..=30).contains(&self.fps)
            && (20..=90).contains(&self.quality)
    }
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
#[serde(tag = "kind", rename_all = "lowercase", deny_unknown_fields)]
pub enum Input {
    Pointer {
        x: f64,
        y: f64,
        event: PointerEvent,
        button: u8,
    },
    Wheel {
        delta: i16,
    },
    Key {
        code: String,
        down: bool,
    },
    Text {
        text: String,
    },
}
#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum PointerEvent {
    Move,
    Down,
    Up,
}
fn key(code: &str) -> bool {
    let numeric = |prefix: &str, range: std::ops::RangeInclusive<u8>| {
        code.strip_prefix(prefix)
            .and_then(|n| n.parse::<u8>().ok())
            .is_some_and(|n| range.contains(&n) && n.to_string().as_str() == &code[prefix.len()..])
    };
    (code.len() == 4 && code.starts_with("Key") && code.as_bytes()[3].is_ascii_uppercase())
        || (code.len() == 6 && code.starts_with("Digit") && code.as_bytes()[5].is_ascii_digit())
        || numeric("F", 1..=24)
        || numeric("Numpad", 0..=9)
        || matches!(
            code,
            "Escape"
                | "Minus"
                | "Equal"
                | "Backspace"
                | "Tab"
                | "BracketLeft"
                | "BracketRight"
                | "Enter"
                | "ControlLeft"
                | "ControlRight"
                | "Semicolon"
                | "Quote"
                | "Backquote"
                | "ShiftLeft"
                | "ShiftRight"
                | "Backslash"
                | "Comma"
                | "Period"
                | "Slash"
                | "AltLeft"
                | "AltRight"
                | "Space"
                | "CapsLock"
                | "NumLock"
                | "ScrollLock"
                | "NumpadMultiply"
                | "NumpadSubtract"
                | "NumpadAdd"
                | "NumpadDecimal"
                | "ZenkakuHankaku"
                | "IntlBackslash"
                | "IntlRo"
                | "Lang3"
                | "Lang4"
                | "Convert"
                | "KanaMode"
                | "NonConvert"
                | "NumpadEnter"
                | "NumpadDivide"
                | "PrintScreen"
                | "Home"
                | "ArrowUp"
                | "PageUp"
                | "ArrowLeft"
                | "ArrowRight"
                | "End"
                | "ArrowDown"
                | "PageDown"
                | "Insert"
                | "Delete"
                | "AudioVolumeMute"
                | "AudioVolumeDown"
                | "AudioVolumeUp"
                | "NumpadEqual"
                | "Pause"
                | "NumpadComma"
                | "IntlYen"
                | "MetaLeft"
                | "MetaRight"
                | "ContextMenu"
                | "BrowserStop"
                | "MediaStop"
                | "MediaPlayPause"
                | "MediaTrackNext"
                | "MediaTrackPrevious"
                | "LaunchMail"
                | "BrowserFavorites"
                | "BrowserBack"
                | "BrowserForward"
                | "BrowserRefresh"
                | "BrowserHome"
                | "BrowserSearch"
                | "MediaSelect"
        )
}
impl Input {
    pub fn valid(&self) -> bool {
        match self {
            Self::Pointer { x, y, button, .. } => {
                x.is_finite()
                    && y.is_finite()
                    && (0.0..=1.0).contains(x)
                    && (0.0..=1.0).contains(y)
                    && *button <= 4
            }
            Self::Wheel { delta } => (-1200..=1200).contains(delta),
            Self::Key { code, .. } => code.len() <= 32 && key(code),
            Self::Text { text } => {
                !text.is_empty()
                    && text.encode_utf16().count() <= 1024
                    && text.chars().all(|c| {
                        c == '\r' || c == '\n' || c == '\t' || (!c.is_control() && c != '\u{7f}')
                    })
            }
        }
    }
}
#[derive(Clone, Debug, Deserialize, PartialEq)]
#[serde(tag = "type", rename_all = "lowercase", deny_unknown_fields)]
pub enum ViewerMessage {
    Start {
        #[serde(rename = "machineId")]
        machine_id: String,
        options: Options,
    },
    Control {
        enabled: bool,
    },
    Input {
        seq: u64,
        input: Input,
    },
    Ack {
        seq: u64,
    },
    Release,
    Stop,
}
impl ViewerMessage {
    pub fn parse(bytes: &[u8]) -> Result<Self, Error> {
        let value = json::parse(bytes, LIMITS)?;
        let message: Self = serde_json::from_value(value).map_err(|_| Error::InvalidJson)?;
        let seq_ok = |n: u64| n > 0 && n <= MAX_SAFE;
        let valid = match &message {
            Self::Start {
                machine_id,
                options,
            } => {
                (machine_id == "local"
                    || Uuid::parse_str(machine_id)
                        .is_ok_and(|id| !id.is_nil() && id.to_string() == *machine_id))
                    && options.valid()
            }
            Self::Control { .. } | Self::Release | Self::Stop => true,
            Self::Ack { seq } => seq_ok(*seq),
            Self::Input { seq, input } => seq_ok(*seq) && input.valid(),
        };
        if !valid {
            return Err(Error::InvalidJson);
        }
        Ok(message)
    }
}

/// Accepted full-JPEG metadata; the server must separately probe actual JPEG header dimensions.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct FrameInfo {
    pub seq: u64,
    pub width: u16,
    pub height: u16,
    pub format: String,
    #[serde(rename = "captureMs")]
    pub capture_ms: f64,
    #[serde(rename = "encodeMs")]
    pub encode_ms: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub timing: Option<String>,
    #[serde(rename = "sourceInputSeq", skip_serializing_if = "Option::is_none")]
    pub source_input_seq: Option<u64>,
}
impl FrameInfo {
    pub fn valid(&self, profile_width: u16) -> bool {
        self.seq > 0
            && self.seq <= MAX_SAFE
            && self.width > 0
            && self.width <= 4096
            && self.width <= profile_width
            && self.height > 0
            && self.height <= 2400
            && u32::from(self.width) * u32::from(self.height) <= 8_000_000
            && self.format == "image/jpeg"
            && self.capture_ms.is_finite()
            && (0.0..=60_000.0).contains(&self.capture_ms)
            && self.encode_ms.is_finite()
            && (0.0..=60_000.0).contains(&self.encode_ms)
            && self
                .timing
                .as_deref()
                .is_none_or(|v| matches!(v, "measured" | "encode-only" | "unavailable"))
            && self.source_input_seq.is_none_or(|v| v <= MAX_SAFE)
    }
    pub fn packet(&self, jpeg: &[u8], profile_width: u16) -> Result<Vec<u8>, Error> {
        if !self.valid(profile_width) || jpeg.is_empty() || jpeg.len() > JPEG_BYTES {
            return Err(Error::InvalidJson);
        }
        let header = serde_json::to_vec(self).map_err(|_| Error::InvalidJson)?;
        if header.len() < 2 || header.len() > HEADER_BYTES {
            return Err(Error::OutputLimit);
        }
        let mut bytes = Vec::with_capacity(2 + header.len() + jpeg.len());
        bytes.extend_from_slice(&(header.len() as u16).to_be_bytes());
        bytes.extend_from_slice(&header);
        bytes.extend_from_slice(jpeg);
        Ok(bytes)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn strict_controls() {
        assert!(ViewerMessage::parse(br#"{"type":"start","machineId":"local","options":{"width":1280,"fps":10,"quality":65}}"#).is_ok());
        assert!(ViewerMessage::parse(br#"{"type":"control","enabled":true}"#).is_ok());
        assert!(ViewerMessage::parse(br#"{"type":"input","seq":1,"input":{"kind":"pointer","x":1.1,"y":0,"event":"move","button":0}}"#).is_err());
        assert!(ViewerMessage::parse(br#"{"type":"control","enabled":true,"extra":0}"#).is_err());
        assert!(
            ViewerMessage::parse(
                br#"{"type":"input","seq":0,"input":{"kind":"key","code":"KeyA","down":true}}"#
            )
            .is_err()
        );
    }
}

/// Locally managed default-off source policy. A remote viewer cannot set it.
#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Policy {
    pub enabled: bool,
    #[serde(rename = "allowInput")]
    pub allow_input: bool,
}
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct SettingsSnapshot {
    pub revision: Option<Uuid>,
    pub policy: Policy,
}
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct SetPolicy {
    pub expected_revision: Option<Uuid>,
    pub policy: Policy,
}
