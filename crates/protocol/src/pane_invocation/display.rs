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
    Send,
    Wait,
}

impl Operation {
    pub(super) fn parse(header: &str) -> Option<Self> {
        Some(match header {
            "display.features" => Self::Features,
            "display.list" => Self::List,
            "display.set" => Self::Set,
            "display.close" => Self::Close,
            "display.send" => Self::Send,
            "display.wait" => Self::Wait,
            _ => return None,
        })
    }

    pub fn header(self) -> &'static str {
        match self {
            Self::Features => "display.features",
            Self::List => "display.list",
            Self::Set => "display.set",
            Self::Close => "display.close",
            Self::Send => "display.send",
            Self::Wait => "display.wait",
        }
    }

    pub fn needs_body(self) -> bool {
        !matches!(self, Self::Features | Self::List)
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

pub const SEND_LINE_BYTES: usize = 64 * 1024 + SMALL_BODY_BYTES;
pub const WAIT_MIN_MS: u64 = 1_000;
pub const WAIT_DEFAULT_MS: u64 = 30_000;
pub const WAIT_MAX_MS: u64 = 60_000;
pub const WAIT_NAMES: usize = 8;

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize)]
pub struct Version {
    pub id: uuid::Uuid,
    pub version: uuid::Uuid,
}

impl Version {
    pub fn take(fields: &mut serde_json::Map<String, Value>) -> Option<Self> {
        Some(Self {
            id: super::parse_id(fields.remove("id")?.as_str()?)?,
            version: super::parse_id(fields.remove("version")?.as_str()?)?,
        })
    }
}

#[derive(Clone, Debug, serde::Serialize)]
pub struct Wait {
    pub after: u64,
    pub timeout_ms: u64,
    pub names: Vec<String>,
    #[serde(flatten, skip_serializing_if = "Option::is_none")]
    pub expected: Option<Version>,
}

impl Wait {
    pub fn parse(line: &[u8]) -> Option<Self> {
        let mut input = parse_body(line, SMALL_BODY_BYTES, 4, 32)?;
        let fields = input.as_object_mut()?;
        let expected = if fields.contains_key("id") || fields.contains_key("version") {
            Some(Version::take(fields)?)
        } else {
            None
        };
        let after = fields.remove("after")?.as_u64()?;
        let timeout_ms = fields
            .remove("timeout_ms")
            .map_or(Some(WAIT_DEFAULT_MS), |value| value.as_u64())?;
        let names: Vec<String> = match fields.remove("names") {
            Some(Value::Array(names)) if names.len() <= WAIT_NAMES => names
                .into_iter()
                .map(|name| match name {
                    Value::String(name) if !name.is_empty() && name.len() <= 32 => Some(name),
                    _ => None,
                })
                .collect::<Option<_>>()?,
            Some(_) => return None,
            None => Vec::new(),
        };
        (fields.is_empty()
            && (WAIT_MIN_MS..=WAIT_MAX_MS).contains(&timeout_ms)
            && (expected.is_none() || names.is_empty()))
        .then_some(Self {
            after,
            timeout_ms,
            names,
            expected,
        })
    }

    pub fn encode(&self) -> Vec<u8> {
        super::encode(json!(self))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use uuid::Uuid;

    #[test]
    fn wait_requires_one_bounded_current_cursor_and_one_complete_version() {
        let id = Uuid::from_u128(1);
        let version = Uuid::from_u128(2);
        let wait = Wait {
            after: 64,
            timeout_ms: WAIT_MIN_MS,
            names: vec![],
            expected: Some(Version { id, version }),
        };
        let parsed = Wait::parse(&wait.encode()).unwrap();
        assert_eq!((parsed.after, parsed.expected), (wait.after, wait.expected));
        let unpinned = Wait {
            names: vec!["status".to_owned()],
            expected: None,
            ..wait
        };
        let parsed = Wait::parse(&unpinned.encode()).unwrap();
        assert_eq!(parsed.names, ["status"]);
        for invalid in [
            super::super::encode(json!({"after": 0, "id": id})),
            super::super::encode(json!({"after": 0, "paneId": id})),
            super::super::encode(json!({"after": 0, "timeout_ms": 999})),
            super::super::encode(json!({"after": 0, "timeout_ms": 60001})),
            super::super::encode(json!({"after": 0, "names": vec!["x"; WAIT_NAMES + 1]})),
            super::super::encode(json!({"after": 0, "names": ["x"], "id": id, "version": version})),
            b"{\"after\":1,\"after\":2}\n".to_vec(),
        ] {
            assert!(Wait::parse(&invalid).is_none());
        }
    }
}
