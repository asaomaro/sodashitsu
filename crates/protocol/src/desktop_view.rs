//! Narrow ordinary desktop viewer wire. Source and authority are owned elsewhere.
use crate::json::{self, Error, Limits};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

pub const CONTROL_BYTES: usize = 16 * 1024;
pub const CLIPBOARD_BYTES: usize = 8192 * 6 + 1024;
pub const CLIPBOARD_UTF16: usize = 8192;
pub const HELPER_LINE_BYTES: usize = 3 * 1024 * 1024;
pub const JPEG_BYTES: usize = 2 * 1024 * 1024;
pub const HEADER_BYTES: usize = 2048;
pub const AUDIO_MAGIC: [u8; 4] = *b"SDAU";
pub const AUDIO_MAX_BYTES: usize = 8192;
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
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub monitor: Option<String>,
}
impl Options {
    pub fn valid(&self) -> bool {
        (320..=1920).contains(&self.width)
            && (1..=30).contains(&self.fps)
            && (20..=90).contains(&self.quality)
            && self
                .monitor
                .as_deref()
                .is_none_or(|m| !m.is_empty() && m.len() <= 128 && !m.contains('\0'))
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
    #[serde(rename = "clipboard_grant")]
    ClipboardGrant {
        enabled: bool,
    },
    #[serde(rename = "audio_control")]
    AudioControl {
        enabled: bool,
    },
    Clipboard {
        id: u64,
        operation: ClipboardOperation,
        #[serde(default)]
        text: Option<String>,
    },
    Release,
    Stop,
}
#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum ClipboardOperation {
    Read,
    Write,
    Cancel,
}
fn clipboard_text(text: &str) -> bool {
    text.encode_utf16().count() <= CLIPBOARD_UTF16
}

impl ViewerMessage {
    pub fn parse(bytes: &[u8]) -> Result<Self, Error> {
        let value = json::parse(
            bytes,
            Limits {
                input_bytes: CLIPBOARD_BYTES,
                output_bytes: CLIPBOARD_BYTES,
                ..LIMITS
            },
        )?;
        let has_text = value.get("text").is_some();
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
            Self::Control { .. }
            | Self::Release
            | Self::Stop
            | Self::ClipboardGrant { .. }
            | Self::AudioControl { .. } => true,
            Self::Clipboard {
                id,
                operation,
                text,
            } => {
                seq_ok(*id)
                    && match operation {
                        ClipboardOperation::Write => text.as_deref().is_some_and(clipboard_text),
                        ClipboardOperation::Read | ClipboardOperation::Cancel => !has_text,
                    }
            }
            Self::Ack { seq } => seq_ok(*seq),
            Self::Input { seq, input } => seq_ok(*seq) && input.valid(),
        };
        let long_allowed = matches!(
            &message,
            Self::Clipboard {
                operation: ClipboardOperation::Write,
                ..
            }
        );
        if !valid || (bytes.len() > CONTROL_BYTES && !long_allowed) {
            return Err(Error::InvalidJson);
        }
        Ok(message)
    }
}

/// Strict clipboard result envelope shared by helper and remote proxy.
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct ClipboardResult {
    #[serde(rename = "type")]
    pub kind: String,
    pub id: u64,
    pub ok: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
}
impl ClipboardResult {
    pub fn parse(bytes: &[u8]) -> Result<Self, Error> {
        let value = json::parse(
            bytes,
            Limits {
                input_bytes: CLIPBOARD_BYTES,
                output_bytes: CLIPBOARD_BYTES,
                ..LIMITS
            },
        )?;
        let has_text = value.get("text").is_some();
        let result: Self = serde_json::from_value(value).map_err(|_| Error::InvalidJson)?;
        if result.kind != "clipboard_result"
            || result.id == 0
            || result.id > MAX_SAFE
            || (has_text && result.text.is_none())
            || (result.text.is_some() && !result.ok)
            || result
                .text
                .as_deref()
                .is_some_and(|text| !clipboard_text(text))
        {
            return Err(Error::InvalidJson);
        }
        Ok(result)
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

/// Binary desktop system-audio packet (`"SDAU"`, 24-byte header + stereo S16LE PCM payload).
/// Matches `web/adopted/packages/protocol/src/desktopAudio.ts`.
pub struct AudioPacket;
impl AudioPacket {
    pub fn encode(
        generation: u32,
        seq: u32,
        timestamp_ms: u64,
        data: &[u8],
    ) -> Result<Vec<u8>, Error> {
        if generation == 0
            || seq == 0
            || timestamp_ms > MAX_SAFE
            || data.is_empty()
            || data.len() > AUDIO_MAX_BYTES
            || data.len() % 4 != 0
        {
            return Err(Error::InvalidJson);
        }
        let mut out = Vec::with_capacity(24 + data.len());
        out.extend_from_slice(&AUDIO_MAGIC);
        out.extend_from_slice(&[1, 0, 0, 0]);
        out.extend_from_slice(&generation.to_be_bytes());
        out.extend_from_slice(&seq.to_be_bytes());
        out.extend_from_slice(&(timestamp_ms as f64).to_be_bytes());
        out.extend_from_slice(data);
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn clipboard_wire_has_independent_limit_and_strict_shape() {
        for value in [
            r#"{"type":"clipboard_grant","enabled":true}"#,
            r#"{"type":"clipboard","id":1,"operation":"read"}"#,
            r#"{"type":"clipboard","id":1,"operation":"cancel"}"#,
            r#"{"type":"clipboard","id":1,"operation":"write","text":""}"#,
        ] {
            assert!(ViewerMessage::parse(value.as_bytes()).is_ok());
        }
        for value in [
            r#"{"type":"clipboard","id":0,"operation":"read"}"#,
            r#"{"type":"clipboard","id":1,"operation":"read","text":null}"#,
            r#"{"type":"clipboard","id":1,"operation":"write"}"#,
            r#"{"type":"clipboard","id":1,"operation":"write","text":"\ud800"}"#,
        ] {
            assert!(ViewerMessage::parse(value.as_bytes()).is_err());
        }
        let encode = |text: String| {
            serde_json::to_vec(
                &serde_json::json!({"type":"clipboard","id":1,"operation":"write","text":text}),
            )
            .unwrap()
        };
        assert!(ViewerMessage::parse(&encode("😀".repeat(4096))).is_ok());
        assert!(ViewerMessage::parse(&encode(format!("{}x", "😀".repeat(4096)))).is_err());
        assert!(ViewerMessage::parse(&encode("\u{0001}".repeat(8192))).is_ok());
        assert!(
            ClipboardResult::parse(br#"{"type":"clipboard_result","id":1,"ok":false,"text":"x"}"#)
                .is_err()
        );
        assert!(
            ClipboardResult::parse(br#"{"type":"clipboard_result","id":1,"ok":true,"text":null}"#)
                .is_err()
        );
        assert!(
            ViewerMessage::parse(br#"{"type":"clipboard","id":1,"id":2,"operation":"read"}"#)
                .is_err()
        );
        let disk: Policy = serde_json::from_str(r#"{"enabled":true,"allowInput":false}"#).unwrap();
        assert!(!disk.allow_clipboard);
        assert!(
            serde_json::from_str::<SetPolicy>(
                r#"{"expected_revision":null,"policy":{"enabled":true,"allowInput":false}}"#
            )
            .is_err()
        );
    }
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
    #[test]
    fn strict_audio_control_and_packet_invariants() {
        assert!(ViewerMessage::parse(br#"{"type":"audio_control","enabled":true}"#).is_ok());
        assert!(ViewerMessage::parse(br#"{"type":"audio_control","enabled":false}"#).is_ok());
        assert!(
            ViewerMessage::parse(br#"{"type":"audio_control","enabled":true,"extra":1}"#).is_err()
        );
        let pcm = vec![0u8; 3840];
        let pkt = AudioPacket::encode(1, 1, 1_700_000_000_000, &pcm).unwrap();
        assert_eq!(&pkt[..8], b"SDAU\x01\x00\x00\x00");
        assert_eq!(pkt.len(), 24 + 3840);
        assert!(AudioPacket::encode(0, 1, 0, &pcm).is_err());
        assert!(AudioPacket::encode(1, 0, 0, &pcm).is_err());
        assert!(AudioPacket::encode(1, 1, MAX_SAFE + 1, &pcm).is_err());
        assert!(AudioPacket::encode(1, 1, 0, &[]).is_err());
        assert!(AudioPacket::encode(1, 1, 0, &[0u8; 3]).is_err());
        assert!(AudioPacket::encode(1, 1, 0, &vec![0u8; AUDIO_MAX_BYTES + 4]).is_err());
        let set_default: SetPolicy = serde_json::from_str(
            r#"{"expected_revision":null,"policy":{"enabled":true,"allowInput":false,"allowClipboard":false}}"#,
        )
        .unwrap();
        assert!(!set_default.policy.allow_audio);
        let set_audio: SetPolicy = serde_json::from_str(
            r#"{"expected_revision":null,"policy":{"enabled":true,"allowInput":false,"allowClipboard":false,"allowAudio":true}}"#,
        )
        .unwrap();
        assert!(set_audio.policy.allow_audio);
    }
}

/// Locally managed default-off source policy. A remote viewer cannot set it.
#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Policy {
    pub enabled: bool,
    #[serde(rename = "allowInput")]
    pub allow_input: bool,
    #[serde(rename = "allowClipboard", default)]
    pub allow_clipboard: bool,
    #[serde(rename = "allowAudio", default)]
    pub allow_audio: bool,
    #[serde(rename = "allowMonitors", default)]
    pub allow_monitors: bool,
    #[serde(rename = "allowMicrophone", default)]
    pub allow_microphone: bool,
    #[serde(rename = "microphoneEndpoint", default, skip_serializing_if = "Option::is_none")]
    pub microphone_endpoint: Option<String>,
    #[serde(rename = "allowSystemAudio", default)]
    pub allow_system_audio: bool,
    #[serde(rename = "fileRoot", default, skip_serializing_if = "Option::is_none")]
    pub file_root: Option<String>,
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
    #[serde(deserialize_with = "required_policy")]
    pub policy: Policy,
}
fn required_policy<'de, D: serde::Deserializer<'de>>(deserializer: D) -> Result<Policy, D::Error> {
    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    struct UpdatedPolicy {
        enabled: bool,
        #[serde(rename = "allowInput")]
        allow_input: bool,
        #[serde(rename = "allowClipboard")]
        allow_clipboard: bool,
        #[serde(rename = "allowAudio", default)]
        allow_audio: bool,
        #[serde(rename = "allowMonitors", default)]
        allow_monitors: bool,
        #[serde(rename = "allowMicrophone", default)]
        allow_microphone: bool,
        #[serde(rename = "microphoneEndpoint", default)]
        microphone_endpoint: Option<String>,
        #[serde(rename = "allowSystemAudio", default)]
        allow_system_audio: bool,
        #[serde(rename = "fileRoot", default)]
        file_root: Option<String>,
    }
    let value = UpdatedPolicy::deserialize(deserializer)?;
    let microphone_endpoint = match value.microphone_endpoint {
        Some(s) if s.trim().is_empty() => None,
        Some(s) if s.len() > 512 => {
            return Err(serde::de::Error::custom("microphoneEndpoint too long"));
        }
        other => other,
    };
    let file_root = match value.file_root {
        Some(s) if s.trim().is_empty() => None,
        Some(s) if s.len() > 4096 => {
            return Err(serde::de::Error::custom("fileRoot too long"));
        }
        other => other,
    };
    Ok(Policy {
        enabled: value.enabled,
        allow_input: value.allow_input,
        allow_clipboard: value.allow_clipboard,
        allow_audio: value.allow_audio,
        allow_monitors: value.allow_monitors,
        allow_microphone: value.allow_microphone,
        microphone_endpoint,
        allow_system_audio: value.allow_system_audio,
        file_root,
    })
}
