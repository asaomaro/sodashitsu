//! Short headers for display calls over the authenticated current-pane socket.
use super::Failure;
use crate::json::{self, Limits};
use serde_json::{Value, json};

pub const REPLY_BYTES: usize = 64 * 1024;
pub const SMALL_BODY_BYTES: usize = 2048;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Operation {
    Features,
    List,
    Set,
    Close,
}

impl Operation {
    pub(super) fn parse(header: &str) -> Option<Self> {
        Some(match header {
            "display.features" => Self::Features,
            "display.list" => Self::List,
            "display.set" => Self::Set,
            "display.close" => Self::Close,
            _ => return None,
        })
    }

    pub fn header(self) -> &'static str {
        match self {
            Self::Features => "display.features",
            Self::List => "display.list",
            Self::Set => "display.set",
            Self::Close => "display.close",
        }
    }

    pub fn needs_body(self) -> bool {
        matches!(self, Self::Set | Self::Close)
    }
}

pub fn encode_result(value: Value) -> Vec<u8> {
    super::encode(json!({"version": 1, "result": value}))
}

pub fn parse_result(line: &[u8]) -> Option<Result<Value, Failure>> {
    let message = parse_body(line, REPLY_BYTES, 12, 8192)?;
    let fields = message.as_object()?;
    if fields.len() != 2 || fields.get("version")?.as_u64()? != 1 {
        return None;
    }
    if let Some(result) = fields.get("result").filter(|value| value.is_object()) {
        return Some(Ok(result.clone()));
    }
    let error = fields.get("error")?.as_object()?;
    if error.len() != 1 {
        return None;
    }
    Some(Err(Failure::from_code(error.get("code")?.as_str()?)?))
}

pub fn parse_body(line: &[u8], limit: usize, depth: usize, nodes: usize) -> Option<Value> {
    if line.len() > limit {
        return None;
    }
    let body = line.strip_suffix(b"\n")?;
    if body.contains(&b'\n') {
        return None;
    }
    json::parse(
        body,
        Limits {
            input_bytes: limit,
            output_bytes: limit,
            max_depth: depth,
            max_nodes: nodes,
        },
    )
    .ok()
}
