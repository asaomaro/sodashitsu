//! Correlated private documents for an already authorized operator project.
use super::{Claim, REQUEST_BYTES, encode, parse, project_edit::Scope};
use crate::{Error, Id, Result, codec};
use serde_json::json;
use sodashitsu_protocol::project_exec::{self as common, START_BYTES};
use sodashitsu_workspace_files::{self as files, RelativePath, Version};

pub use common::{
    COMMAND_BYTES, CommandText, MAX_TIMEOUT, OUTPUT_BYTES, Output, REPLY_BYTES, State, Timeout,
};

fn value_error(error: common::Error) -> Error {
    match error {
        common::Error::Invalid => Error::Invalid,
        common::Error::Limit => Error::Limit,
    }
}

const START_PATH: &str = "/api/v1/internal/work/operator-project-exec/start";
const STATUS_PATH: &str = "/api/v1/internal/work/operator-project-exec/status";
const CANCEL_PATH: &str = "/api/v1/internal/work/operator-project-exec/cancel";
const START_FIELDS: &[&str] = &[
    "workspace_id",
    "request_id",
    "run_id",
    "claim",
    "exec_id",
    "command",
    "directory",
    "timeout_ms",
];
const CONTROL_FIELDS: &[&str] = &["workspace_id", "request_id", "run_id", "claim", "exec_id"];
const BOUND_CONTROL_FIELDS: &[&str] = &[
    "workspace_id",
    "request_id",
    "run_id",
    "claim",
    "exec_id",
    "expected_input",
];
const REPLY_FIELDS: &[&str] = &["workspace_id", "request_id", "run_id", "exec_id", "result"];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Start,
    Status,
    Cancel,
}

impl Kind {
    pub const fn path(self) -> &'static str {
        match self {
            Self::Start => START_PATH,
            Self::Status => STATUS_PATH,
            Self::Cancel => CANCEL_PATH,
        }
    }

    pub fn from_path(path: &str) -> Option<Self> {
        match path {
            START_PATH => Some(Self::Start),
            STATUS_PATH => Some(Self::Status),
            CANCEL_PATH => Some(Self::Cancel),
            _ => None,
        }
    }

    pub const fn request_bytes(self) -> usize {
        match self {
            Self::Start => START_BYTES,
            Self::Status | Self::Cancel => REQUEST_BYTES,
        }
    }

    fn fields(self, bound: bool) -> &'static [&'static str] {
        match self {
            Self::Start => START_FIELDS,
            Self::Status | Self::Cancel if bound => BOUND_CONTROL_FIELDS,
            Self::Status | Self::Cancel => CONTROL_FIELDS,
        }
    }
}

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
}

pub struct Request {
    pub scope: Scope,
    pub claim: Claim,
    pub exec_id: Id,
    pub operation: Operation,
    pub expected_input: Option<Version>,
}

impl Request {
    pub fn parse(kind: Kind, bytes: &[u8]) -> Result<Self> {
        let mut value = parse(bytes, kind.request_bytes())?;
        let bound = value.get("expected_input").is_some();
        codec::bounded_keys(&value, kind.fields(bound), kind.request_bytes())?;
        let expected_input = if bound {
            Some(
                Version::parse(codec::text(&value["expected_input"])?)
                    .map_err(|_| Error::Invalid)?,
            )
        } else {
            None
        };
        let scope = Scope::parse(&value)?;
        let claim = Claim::parse(&value["claim"])?;
        let exec_id = codec::id(&value["exec_id"])?;
        let operation =
            match kind {
                Kind::Start => {
                    let serde_json::Value::String(command) = value["command"].take() else {
                        return Err(Error::Invalid);
                    };
                    let directory = RelativePath::parse(codec::text(&value["directory"])?)
                        .map_err(|error| match error {
                            files::Error::Limit => Error::Limit,
                            _ => Error::Invalid,
                        })?;
                    Operation::Start {
                        command: CommandText::new(command.into_boxed_str()).map_err(value_error)?,
                        directory,
                        timeout: Timeout::from_millis(
                            value["timeout_ms"].as_u64().ok_or(Error::Invalid)?,
                        )
                        .map_err(value_error)?,
                    }
                }
                Kind::Status => Operation::Status,
                Kind::Cancel => Operation::Cancel,
            };
        Ok(Self {
            scope,
            claim,
            exec_id,
            operation,
            expected_input,
        })
    }

    pub fn encode(&self) -> Result<String> {
        let mut value = self.scope.value();
        value["claim"] = json!(self.claim.0.encode());
        value["exec_id"] = json!(self.exec_id);
        if let Operation::Start {
            command,
            directory,
            timeout,
        } = &self.operation
        {
            if self.expected_input.is_some() {
                return Err(Error::Invalid);
            }
            value["command"] = json!(command.as_str());
            value["directory"] = json!(directory);
            value["timeout_ms"] = json!(timeout.duration().as_millis());
        } else if let Some(expected) = &self.expected_input {
            value["expected_input"] = json!(expected);
        }
        encode(&value, self.operation.kind().request_bytes())
    }
}

pub struct Reply {
    pub scope: Scope,
    pub exec_id: Id,
    pub result: State,
}

impl Reply {
    pub fn encode_for(&self, request: &Request) -> Result<String> {
        self.check_for(request)?;
        let mut value = self.scope.value();
        value["exec_id"] = json!(self.exec_id);
        value["result"] = self.result.to_value().map_err(value_error)?;
        encode(&value, REPLY_BYTES)
    }

    pub fn parse_for(request: &Request, bytes: &[u8]) -> Result<Self> {
        let mut value = parse(bytes, REPLY_BYTES)?;
        codec::bounded_keys(&value, REPLY_FIELDS, REPLY_BYTES)?;
        let result = State::from_value(value["result"].take()).map_err(value_error)?;
        let reply = Self {
            scope: Scope::parse(&value)?,
            exec_id: codec::id(&value["exec_id"])?,
            result,
        };
        reply.check_for(request)?;
        Ok(reply)
    }

    fn check_for(&self, request: &Request) -> Result<()> {
        if self.scope != request.scope || self.exec_id != request.exec_id {
            return Err(Error::Invalid);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests;
