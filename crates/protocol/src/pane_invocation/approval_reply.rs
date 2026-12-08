//! The single, scoped decision carried by a current pane invocation.
use super::{encode, parse_id, parse_line};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use uuid::Uuid;

pub const OPERATION: &str = "approval_reply";

#[derive(Clone, Copy, Debug, Eq, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Decision {
    Approve,
    Cancel,
}

impl Decision {
    pub fn parse(name: &str) -> Option<Self> {
        match name {
            "approve" => Some(Self::Approve),
            "cancel" => Some(Self::Cancel),
            _ => None,
        }
    }

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Approve => "approve",
            Self::Cancel => "cancel",
        }
    }

    pub const fn byte(self) -> u8 {
        match self {
            Self::Approve => b'\r',
            Self::Cancel => 0x1b,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Request {
    id: Uuid,
    decision: Decision,
}

impl Request {
    pub fn new(id: Uuid, decision: Decision) -> Option<Self> {
        (!id.is_nil()).then_some(Self { id, decision })
    }

    pub fn parse(value: &Value) -> Option<Self> {
        (value.as_object()?.len() == 2).then_some(())?;
        Self::new(
            parse_id(value.get("request_id")?.as_str()?)?,
            Decision::parse(value.get("decision")?.as_str()?)?,
        )
    }

    pub fn id(self) -> Uuid {
        self.id
    }

    pub fn decision(self) -> Decision {
        self.decision
    }

    pub fn parameters(self) -> Value {
        json!({"request_id":self.id,"decision":self.decision.as_str()})
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Outcome {
    Written,
    Unwritten,
    Unknown,
}

impl Outcome {
    pub fn encode(self, request: Request) -> Vec<u8> {
        let mut result = request.parameters();
        result["outcome"] = json!(match self {
            Self::Written => "written",
            Self::Unwritten => "unwritten",
            Self::Unknown => "unknown",
        });
        if self == Self::Written {
            result["bytes"] = json!(1);
        }
        encode(json!({"version":1,"result":result}))
    }

    pub fn parse(line: &[u8], expected: Request) -> Option<Self> {
        let reply = parse_line(line)?;
        if reply.as_object()?.len() != 2 {
            return None;
        }
        let result = reply.get("result")?.as_object()?;
        if parse_id(result.get("request_id")?.as_str()?)? != expected.id
            || Decision::parse(result.get("decision")?.as_str()?)? != expected.decision
        {
            return None;
        }
        match (result.len(), result.get("outcome")?.as_str()?) {
            (4, "written") if result.get("bytes")?.as_u64()? == 1 => Some(Self::Written),
            (3, "unwritten") => Some(Self::Unwritten),
            (3, "unknown") => Some(Self::Unknown),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests;
