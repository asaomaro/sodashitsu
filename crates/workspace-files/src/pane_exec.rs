//! Command values for an authenticated local operator pane.
use crate::{Id, RelativePath, Version, pane_git_status::parse};
use serde_json::{Value, json};
use sodashitsu_protocol::pane_invocation::Failure;
pub use sodashitsu_protocol::project_exec::{CommandText, State, Timeout};
use sodashitsu_protocol::{
    json::{self as wire, Limits},
    pane_invocation,
    project_exec::{REPLY_BYTES, START_BYTES},
};

const CONTROL_BYTES: usize = 4 * 1024;
pub const REPLY_LINE_BYTES: usize = REPLY_BYTES + 1;
const REPLY_LIMITS: Limits = limits(REPLY_BYTES);

const fn limits(bytes: usize) -> Limits {
    Limits {
        input_bytes: bytes,
        output_bytes: bytes,
        max_depth: 4,
        max_nodes: 32,
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Start,
    Status,
    Cancel,
}

impl Kind {
    pub fn from_operation(operation: &pane_invocation::Operation) -> Option<Self> {
        match operation {
            pane_invocation::Operation::ProjectExecStart => Some(Self::Start),
            pane_invocation::Operation::ProjectExecStatus => Some(Self::Status),
            pane_invocation::Operation::ProjectExecCancel => Some(Self::Cancel),
            _ => None,
        }
    }

    pub fn operation(self) -> pane_invocation::Operation {
        match self {
            Self::Start => pane_invocation::Operation::ProjectExecStart,
            Self::Status => pane_invocation::Operation::ProjectExecStatus,
            Self::Cancel => pane_invocation::Operation::ProjectExecCancel,
        }
    }

    fn text(self) -> &'static str {
        match self {
            Self::Start => "start",
            Self::Status => "status",
            Self::Cancel => "cancel",
        }
    }

    pub fn changes_state(self) -> bool {
        self != Self::Status
    }

    fn request_limits(self) -> Limits {
        limits(if self == Self::Start {
            START_BYTES
        } else {
            CONTROL_BYTES
        })
    }

    pub fn request_line_bytes(self) -> usize {
        self.request_limits().input_bytes + 1
    }
}

#[derive(Clone, PartialEq, Eq)]
pub enum Operation {
    Start {
        command: CommandText,
        directory: RelativePath,
        timeout: Timeout,
    },
    Status,
    Cancel,
}

impl Operation {
    pub fn kind(&self) -> Kind {
        match self {
            Self::Start { .. } => Kind::Start,
            Self::Status => Kind::Status,
            Self::Cancel => Kind::Cancel,
        }
    }

    pub fn input_version(&self) -> Option<Version> {
        if let Self::Start {
            command,
            directory,
            timeout,
        } = self
        {
            Some(input_version(command, directory, *timeout))
        } else {
            None
        }
    }
}

pub fn input_version(command: &CommandText, directory: &RelativePath, timeout: Timeout) -> Version {
    let mut bytes = b"sodashitsu-project-exec-v1".to_vec();
    for part in [command.as_str(), directory.as_str()] {
        bytes.extend_from_slice(&(part.len() as u64).to_be_bytes());
        bytes.extend_from_slice(part.as_bytes());
    }
    bytes.extend_from_slice(&timeout.duration().as_millis().to_be_bytes());
    Version::of(&bytes)
}

#[derive(Clone, PartialEq, Eq)]
pub struct Request {
    pub exec_id: Id,
    pub operation: Operation,
    pub expected_input: Option<Version>,
}

#[derive(Clone, PartialEq, Eq)]
pub enum Reply {
    State(State),
    Rejected(Failure),
}

impl Request {
    pub fn parse(kind: Kind, line: &[u8]) -> Option<Self> {
        let fields = if kind == Kind::Start { 6 } else { 3 };
        let limits = kind.request_limits();
        let (mut message, expected_input) = if let Some(message) = parse(line, limits, fields) {
            (message, None)
        } else if kind != Kind::Start {
            let message = parse(line, limits, fields + 1)?;
            let expected = Version::parse(message["expected_input"].as_str()?).ok()?;
            (message, Some(expected))
        } else {
            return None;
        };
        let exec_id = matching_header(kind, &message)?;
        let operation = match kind {
            Kind::Start => {
                let Value::String(command) = message["command"].take() else {
                    return None;
                };
                Operation::Start {
                    command: CommandText::new(command.into_boxed_str()).ok()?,
                    directory: RelativePath::parse(message["directory"].as_str()?).ok()?,
                    timeout: Timeout::from_millis(message["timeout_ms"].as_u64()?).ok()?,
                }
            }
            Kind::Status => Operation::Status,
            Kind::Cancel => Operation::Cancel,
        };
        Some(Self {
            exec_id,
            operation,
            expected_input,
        })
    }

    fn header(&self) -> Value {
        json!({"version":1,"action":self.operation.kind().text(),"exec_id":self.exec_id})
    }

    pub fn encode(&self) -> Option<Vec<u8>> {
        let mut document = self.header();
        if let Operation::Start {
            command,
            directory,
            timeout,
        } = &self.operation
        {
            if self.expected_input.is_some() {
                return None;
            }
            document["command"] = json!(command.as_str());
            document["directory"] = json!(directory);
            document["timeout_ms"] = json!(timeout.duration().as_millis());
        } else if let Some(expected) = &self.expected_input {
            document["expected_input"] = json!(expected);
        }
        encode(&document, self.operation.kind().request_limits())
    }

    pub fn encode_reply(&self, reply: &Reply) -> Option<Vec<u8>> {
        let mut document = self.header();
        match reply {
            Reply::State(state) => document["result"] = state.to_value().ok()?,
            Reply::Rejected(failure) => document["error"] = json!(failure.code()),
        }
        encode(&document, REPLY_LIMITS)
    }

    pub fn parse_reply(&self, line: &[u8]) -> Option<Reply> {
        let mut message = parse(line, REPLY_LIMITS, 4)?;
        if matching_header(self.operation.kind(), &message)? != self.exec_id {
            return None;
        }
        if let Some(error) = message.get("error") {
            return Failure::from_code(error.as_str()?).map(Reply::Rejected);
        }
        State::from_value(message["result"].take())
            .ok()
            .map(Reply::State)
    }
}

fn matching_header(kind: Kind, message: &Value) -> Option<Id> {
    if message["action"].as_str()? != kind.text() {
        return None;
    }
    Id::parse(message["exec_id"].as_str()?).ok()
}

fn encode(value: &Value, limits: Limits) -> Option<Vec<u8>> {
    let mut bytes = wire::encode(value, limits).ok()?.into_bytes();
    bytes.push(b'\n');
    Some(bytes)
}

#[cfg(test)]
mod tests;
