//! Strict, bounded messages from the fixed Linux Portal helper.
use super::frame;
use serde::{Deserialize, Serialize};
use sodashitsu_protocol::{
    desktop_view::{HELPER_LINE_BYTES, MAX_SAFE},
    json::{self, Limits},
};
#[derive(Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Capabilities {
    pub keys: Vec<String>,
    pub text: bool,
    #[serde(rename = "pointerButtons")]
    pub pointer_buttons: Vec<u8>,
    pub wheel: bool,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Ready {
    #[serde(rename = "type")]
    kind: String,
    title: String,
    width: u32,
    height: u32,
    backend: String,
    #[serde(rename = "allowInput")]
    allow_input: bool,
    #[serde(rename = "allowClipboard")]
    allow_clipboard: bool,
    #[serde(rename = "inputCapabilities")]
    input_capabilities: Capabilities,
    #[serde(rename = "extendedInput")]
    extended_input: bool,
    // The fixed Portal helper reports GstVideo availability even when agent
    // regions were not enabled. Parse it, but do not advertise it downstream.
    #[serde(rename = "agentRegions", default)]
    agent_regions: bool,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Control {
    #[serde(rename = "type")]
    kind: String,
    seq: u64,
    enabled: bool,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct InputAck {
    #[serde(rename = "type")]
    kind: String,
    seq: u64,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Idle {
    #[serde(rename = "type")]
    kind: String,
    backend: String,
    seq: u64,
    counter: u64,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Failure {
    #[serde(rename = "type")]
    kind: String,
    backend: String,
    code: String,
}
pub(super) enum Message {
    Ready {
        title: String,
        width: u32,
        height: u32,
        backend: String,
        allow_input: bool,
        allow_clipboard: bool,
        capabilities: Capabilities,
        extended_input: bool,
    },
    Frame {
        seq: u64,
        packet: Vec<u8>,
    },
    Control {
        seq: u64,
        enabled: bool,
    },
    InputAck(u64),
    ClipboardResult(sodashitsu_protocol::desktop_view::ClipboardResult),
    Idle,
    Failure,
}
fn seq(value: u64) -> bool {
    value > 0 && value <= MAX_SAFE
}
pub(super) fn parse(
    line: &[u8],
    profile_width: u16,
    expected_frame: u64,
    policy_input: bool,
    policy_clipboard: bool,
) -> Result<Message, ()> {
    let value = json::parse(
        line,
        Limits {
            input_bytes: HELPER_LINE_BYTES,
            output_bytes: HELPER_LINE_BYTES,
            max_depth: 8,
            max_nodes: 512,
        },
    )
    .map_err(|_| ())?;
    let kind = value.get("type").and_then(|v| v.as_str()).ok_or(())?;
    match kind {
        "ready" => {
            let v: Ready = serde_json::from_value(value).map_err(|_| ())?;
            let c = &v.input_capabilities;
            let _ = v.agent_regions;
            if v.kind != "ready"
                || !matches!(v.backend.as_str(), "linux-portal" | "linux-x11")
                || v.title.chars().count() > 256
                || v.width == 0
                || v.width > 32768
                || v.height == 0
                || v.height > 32768
                || v.allow_clipboard && !policy_clipboard
                || v.allow_input && !policy_input
                || c.keys.len() > 256
                || c.keys
                    .iter()
                    .any(|key| key.is_empty() || key.len() > 32 || !key.is_ascii())
                || c.pointer_buttons.len() > 5
                || c.pointer_buttons.iter().any(|button| *button > 4)
            {
                return Err(());
            }
            Ok(Message::Ready {
                title: v.title,
                width: v.width,
                height: v.height,
                backend: v.backend,
                allow_input: v.allow_input,
                allow_clipboard: v.allow_clipboard,
                capabilities: v.input_capabilities,
                extended_input: v.extended_input,
            })
        }
        "clipboard_result" => {
            let result =
                sodashitsu_protocol::desktop_view::ClipboardResult::parse(line).map_err(|_| ())?;
            Ok(Message::ClipboardResult(result))
        }
        "frame" => {
            let (seq, packet) = frame::packet(value, profile_width, expected_frame)?;
            Ok(Message::Frame { seq, packet })
        }
        "control" => {
            let v: Control = serde_json::from_value(value).map_err(|_| ())?;
            if v.kind != "control" || !seq(v.seq) {
                return Err(());
            }
            Ok(Message::Control {
                seq: v.seq,
                enabled: v.enabled,
            })
        }
        "input_ack" => {
            let v: InputAck = serde_json::from_value(value).map_err(|_| ())?;
            if v.kind != "input_ack" || !seq(v.seq) {
                return Err(());
            }
            Ok(Message::InputAck(v.seq))
        }
        "platform_idle" => {
            let v: Idle = serde_json::from_value(value).map_err(|_| ())?;
            if v.kind != "platform_idle"
                || !matches!(v.backend.as_str(), "linux-portal" | "linux-x11")
                || !seq(v.seq)
                || !seq(v.counter)
            {
                return Err(());
            }
            Ok(Message::Idle)
        }
        "platform_failure" => {
            let v: Failure = serde_json::from_value(value).map_err(|_| ())?;
            if v.kind != "platform_failure"
                || !matches!(v.backend.as_str(), "linux-portal" | "linux-x11")
                || !matches!(
                    v.code.as_str(),
                    "dependencies"
                        | "unsupported"
                        | "permission_denied"
                        | "permission_cancelled"
                        | "backend_failure"
                        | "source_changed"
                )
            {
                return Err(());
            }
            Ok(Message::Failure)
        }
        _ => Err(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn clipboard_capability_requires_policy_and_results_are_closed() {
        let ready = br#"{"type":"ready","title":"Linux / Portal","width":1280,"height":720,"backend":"linux-portal","allowInput":false,"allowClipboard":true,"inputCapabilities":{"keys":[],"text":false,"pointerButtons":[],"wheel":false},"extendedInput":true}"#;
        assert!(parse(ready, 1280, 1, false, false).is_err());
        assert!(matches!(
            parse(ready, 1280, 1, false, true),
            Ok(Message::Ready {
                allow_clipboard: true,
                ..
            })
        ));
        assert!(matches!(
            parse(
                br#"{"type":"clipboard_result","id":1,"ok":true,"text":"hello"}"#,
                1280,
                1,
                false,
                true
            ),
            Ok(Message::ClipboardResult(_))
        ));
        assert!(
            parse(
                br#"{"type":"clipboard_result","id":1,"ok":false,"text":"no"}"#,
                1280,
                1,
                false,
                true
            )
            .is_err()
        );
    }
    #[test]
    fn portal_ready_accepts_gst_video_marker_without_exposing_regions() {
        let ready = br#"{"type":"ready","title":"Linux / Portal","width":1920,"height":1080,"backend":"linux-portal","allowInput":false,"allowClipboard":false,"inputCapabilities":{"keys":[],"text":false,"pointerButtons":[],"wheel":false},"extendedInput":true,"agentRegions":true}"#;
        assert!(matches!(
            parse(ready, 1280, 1, false, false),
            Ok(Message::Ready {
                allow_input: false,
                ..
            })
        ));
    }
}
