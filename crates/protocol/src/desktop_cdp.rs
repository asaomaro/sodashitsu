//! Strict viewer/companion CDP relay messages. Never expose CDP methods/URLs.
use crate::json::{self, Error, Limits};
use serde::{Deserialize, Serialize};
use uuid::Uuid;
pub const VIEWER_BYTES: usize = 40_000;
pub const FIRST_BYTES: usize = 2048;
pub const FRAME_BYTES: usize = 3 * 1024 * 1024;
pub const WS_BYTES: usize = 4 * 1024 * 1024;
pub const MAX_SAFE: u64 = 9_007_199_254_740_991;
fn parse<T: serde::de::DeserializeOwned>(bytes: &[u8], limit: usize) -> Result<T, Error> {
    let value = json::parse(
        bytes,
        Limits {
            input_bytes: limit,
            output_bytes: limit,
            max_depth: 8,
            max_nodes: 256,
        },
    )?;
    serde_json::from_value(value).map_err(|_| Error::InvalidJson)
}
fn valid_uuid(id: Uuid) -> bool {
    !id.is_nil()
}
fn hex64(value: &str) -> bool {
    value.len() == 64
        && value
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}
fn text(value: &str, max: usize) -> bool {
    value.encode_utf16().count() <= max
}
fn id(value: u64) -> bool {
    value > 0 && value <= MAX_SAFE
}
#[derive(Clone, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase", deny_unknown_fields)]
pub enum Input {
    Pointer {
        event: PointerEvent,
        x: f64,
        y: f64,
        button: Button,
        buttons: u8,
        modifiers: u8,
        #[serde(rename = "clickCount")]
        click_count: u8,
        #[serde(rename = "deltaX")]
        delta_x: f64,
        #[serde(rename = "deltaY")]
        delta_y: f64,
    },
    Key {
        event: KeyEvent,
        key: String,
        code: String,
        modifiers: u8,
        repeat: bool,
    },
    Text {
        text: String,
    },
}
#[derive(Clone, Copy, Serialize, Deserialize)]
pub enum PointerEvent {
    #[serde(rename = "mousePressed")]
    Pressed,
    #[serde(rename = "mouseReleased")]
    Released,
    #[serde(rename = "mouseMoved")]
    Moved,
    #[serde(rename = "mouseWheel")]
    Wheel,
}
#[derive(Clone, Copy, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Button {
    None,
    Left,
    Middle,
    Right,
}
#[derive(Clone, Copy, Serialize, Deserialize)]
pub enum KeyEvent {
    #[serde(rename = "keyDown")]
    Down,
    #[serde(rename = "keyUp")]
    Up,
}
impl Input {
    fn valid(&self) -> bool {
        match self {
            Self::Pointer {
                x,
                y,
                buttons,
                modifiers,
                click_count,
                delta_x,
                delta_y,
                ..
            } => {
                x.is_finite()
                    && y.is_finite()
                    && (0.0..=32768.0).contains(x)
                    && (0.0..=32768.0).contains(y)
                    && *buttons <= 7
                    && *modifiers <= 15
                    && *click_count <= 3
                    && delta_x.is_finite()
                    && delta_y.is_finite()
                    && (-10000.0..=10000.0).contains(delta_x)
                    && (-10000.0..=10000.0).contains(delta_y)
            }
            Self::Key {
                key,
                code,
                modifiers,
                ..
            } => text(key, 64) && text(code, 64) && *modifiers <= 15,
            Self::Text { text: value } => !value.is_empty() && text(value, 8192),
        }
    }
}
fn required_option<'de, D: serde::Deserializer<'de>>(
    value: D,
) -> Result<Option<Viewport>, D::Error> {
    Option::<Viewport>::deserialize(value)
}
#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Viewport {
    pub width: u16,
    pub height: u16,
}
impl Viewport {
    fn valid(&self) -> bool {
        (160..=4096).contains(&self.width) && (120..=2400).contains(&self.height)
    }
}
#[derive(Clone, Serialize, Deserialize)]
#[serde(tag = "type", deny_unknown_fields)]
pub enum Viewer {
    #[serde(rename = "invite")]
    Invite,
    #[serde(rename = "launch")]
    Launch,
    #[serde(rename = "launchTargets")]
    LaunchTargets,
    #[serde(rename = "launchConnect")]
    LaunchConnect {
        #[serde(rename = "targetId")]
        target_id: String,
    },
    #[serde(rename = "connect")]
    Connect {
        #[serde(rename = "deviceId")]
        device_id: Uuid,
    },
    #[serde(rename = "forget")]
    Forget {
        #[serde(rename = "deviceId")]
        device_id: Uuid,
    },
    #[serde(rename = "control")]
    Control { enabled: bool },
    #[serde(rename = "input")]
    Input { input: Input },
    #[serde(rename = "viewport")]
    Viewport {
        #[serde(deserialize_with = "required_option")]
        size: Option<Viewport>,
    },
    #[serde(rename = "ack")]
    Ack { seq: u64 },
    #[serde(rename = "stop")]
    Stop,
}
impl Viewer {
    pub fn parse(bytes: &[u8]) -> Result<Self, Error> {
        let value: Self = parse(bytes, VIEWER_BYTES)?;
        let good = match &value {
            Self::Connect { device_id } | Self::Forget { device_id } => valid_uuid(*device_id),
            Self::LaunchConnect { target_id } => {
                !target_id.is_empty()
                    && target_id.len() <= 256
                    && target_id
                        .bytes()
                        .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
            }
            Self::Input { input } => input.valid(),
            Self::Viewport { size } => size.as_ref().is_none_or(Viewport::valid),
            Self::Ack { seq } => id(*seq),
            _ => true,
        };
        if good {
            Ok(value)
        } else {
            Err(Error::InvalidJson)
        }
    }
}
#[derive(Deserialize)]
#[serde(tag = "type", deny_unknown_fields)]
pub enum Bridge {
    #[serde(rename = "hello")]
    Hello {
        token: String,
        title: String,
        #[serde(rename = "allowInput")]
        allow_input: bool,
        #[serde(default, rename = "allowFit")]
        allow_fit: bool,
        #[serde(default)]
        remember: bool,
    },
    #[serde(rename = "resume")]
    Resume {
        #[serde(rename = "deviceId")]
        device_id: Uuid,
        secret: String,
        title: String,
        #[serde(rename = "allowInput")]
        allow_input: bool,
        #[serde(default, rename = "allowFit")]
        allow_fit: bool,
    },
    #[serde(rename = "stopped")]
    Stopped {
        #[serde(rename = "shareId")]
        share_id: Uuid,
    },
    #[serde(rename = "frame")]
    Frame {
        #[serde(default, rename = "shareId")]
        share_id: Option<Uuid>,
        seq: u64,
        width: u16,
        height: u16,
        data: String,
    },
}
impl Bridge {
    pub fn parse(bytes: &[u8], first: bool) -> Result<Self, Error> {
        let value: Self = parse(bytes, if first { FIRST_BYTES } else { WS_BYTES })?;
        let good = match &value {
            Self::Hello { token, title, .. } => first && hex64(token) && text(title, 256),
            Self::Resume {
                device_id,
                secret,
                title,
                ..
            } => first && valid_uuid(*device_id) && hex64(secret) && text(title, 256),
            Self::Stopped { share_id } => !first && valid_uuid(*share_id),
            Self::Frame {
                share_id,
                seq,
                width,
                height,
                data,
            } => {
                !first
                    && share_id.is_none_or(valid_uuid)
                    && id(*seq)
                    && *width > 0
                    && *height > 0
                    && *width <= 32768
                    && *height <= 32768
                    && data.len() >= 4
                    && data.len() <= FRAME_BYTES
            }
        };
        if good {
            Ok(value)
        } else {
            Err(Error::InvalidJson)
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn first_frame_and_input_are_strict() {
        assert!(Bridge::parse(br#"{"type":"hello","token":"0000000000000000000000000000000000000000000000000000000000000000","title":"x","allowInput":false}"#,true).is_ok());
        assert!(Bridge::parse(&vec![b' '; FIRST_BYTES + 1], true).is_err());
        assert!(
            Viewer::parse(br#"{"type":"input","input":{"kind":"text","text":"ok","extra":1}}"#)
                .is_err()
        );
        assert!(
            Viewer::parse(br#"{"type":"control","enabled":true,"method":"Runtime.evaluate"}"#)
                .is_err()
        );
        assert!(Viewer::parse(br#"{"type":"viewport"}"#).is_err());
    }
}
