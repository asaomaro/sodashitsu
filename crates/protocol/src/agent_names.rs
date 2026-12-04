//! Bounded runtime names for currently observed agents.
use crate::agent_keys::Target;
use serde::{Deserialize, Deserializer, Serialize, Serializer, de::Error};
use serde_json::{Value, json};
use std::fmt;

pub const SET_METHOD: &str = "agent_name_set";
pub const RESOLVE_METHOD: &str = "agent_name_resolve";
pub const REQUEST_BYTES: usize = 1024;
pub const REPLY_BYTES: usize = 1024;
pub const MAX_NAME_BYTES: usize = 32;

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub struct AgentName {
    bytes: [u8; MAX_NAME_BYTES],
    len: u8,
}
impl AgentName {
    pub fn parse(value: &str) -> Option<Self> {
        let input = value.as_bytes();
        if !(1..=MAX_NAME_BYTES).contains(&input.len())
            || !input[0].is_ascii_lowercase()
            || !input[1..]
                .iter()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(*b, b'-' | b'_'))
        {
            return None;
        }
        let mut bytes = [0; MAX_NAME_BYTES];
        bytes[..input.len()].copy_from_slice(input);
        Some(Self {
            bytes,
            len: input.len() as u8,
        })
    }
    pub fn as_str(&self) -> &str {
        std::str::from_utf8(&self.bytes[..usize::from(self.len)]).expect("ASCII name")
    }
}
impl fmt::Display for AgentName {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}
impl Serialize for AgentName {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(self.as_str())
    }
}
impl<'de> Deserialize<'de> for AgentName {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let value = String::deserialize(d)?;
        Self::parse(&value).ok_or_else(|| D::Error::custom("invalid agent name"))
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct SetRequest {
    pub target: Target,
    pub name: Option<AgentName>,
}
impl SetRequest {
    pub fn parse(value: &Value) -> Option<Self> {
        let fields = value.as_object().filter(|v| v.len() == 5)?;
        let target = Target::read(fields)?;
        let name = match fields.get("name")? {
            Value::Null => None,
            v => Some(serde_json::from_value(v.clone()).ok()?),
        };
        Some(Self { target, name })
    }
    pub fn parameters(self) -> Value {
        json!({"workspace_id":self.target.workspace_id,"pane_id":self.target.pane_id,"run_id":self.target.run_id,"agent_id":self.target.agent_id,"name":self.name})
    }
}
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
pub struct SetReply {
    pub target: Target,
    pub name: Option<AgentName>,
    pub changed: bool,
}
impl SetReply {
    pub fn parse(value: &Value, target: Target) -> Option<Self> {
        let fields = value.as_object().filter(|v| v.len() == 3)?;
        let read = fields.get("target")?.as_object().filter(|v| v.len() == 4)?;
        if Target::read(read)? != target {
            return None;
        }
        let name = match fields.get("name")? {
            Value::Null => None,
            v => Some(serde_json::from_value(v.clone()).ok()?),
        };
        Some(Self {
            target,
            name,
            changed: fields.get("changed")?.as_bool()?,
        })
    }
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ResolveRequest {
    pub name: AgentName,
}
impl ResolveRequest {
    pub fn parse(value: &Value) -> Option<Self> {
        let fields = value.as_object().filter(|v| v.len() == 1)?;
        Some(Self {
            name: serde_json::from_value(fields.get("name")?.clone()).ok()?,
        })
    }
    pub fn parameters(self) -> Value {
        json!({"name":self.name})
    }
}
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
pub struct ResolveReply {
    pub target: Target,
    pub name: AgentName,
}
impl ResolveReply {
    pub fn parse(value: &Value, name: AgentName) -> Option<Self> {
        let fields = value.as_object().filter(|v| v.len() == 2)?;
        let target = Target::read(fields.get("target")?.as_object().filter(|v| v.len() == 4)?)?;
        if serde_json::from_value::<AgentName>(fields.get("name")?.clone()).ok()? != name {
            return None;
        }
        Some(Self { target, name })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn agent_names_contract() {
        for valid in ["a", "a1_-", &"x".repeat(32)] {
            assert!(AgentName::parse(valid).is_some());
        }
        for invalid in ["", "A", "1a", "a.", "ä", &"x".repeat(33)] {
            assert!(AgentName::parse(invalid).is_none());
        }
        let target = Target::new(
            uuid::Uuid::from_u128(1),
            uuid::Uuid::from_u128(2),
            uuid::Uuid::from_u128(3),
            uuid::Uuid::from_u128(4),
        )
        .unwrap();
        let set = SetRequest {
            target,
            name: AgentName::parse("worker"),
        };
        assert_eq!(SetRequest::parse(&set.parameters()), Some(set));
        let mut malformed = set.parameters();
        malformed["extra"] = json!(true);
        assert!(SetRequest::parse(&malformed).is_none());
    }
}
