//! Correlated private documents for an already authorized operator project.
use super::{Claim, REQUEST_BYTES, encode, parse, project_edit::Scope};
use crate::{Error, Id, Result, codec};
use serde::{Deserialize, Serialize};
use serde_json::json;
use sodashitsu_workspace_files::{self as files, RelativePath};
use std::{fmt, time::Duration};

pub const COMMAND_BYTES: usize = 16 * 1024;
pub const OUTPUT_BYTES: usize = 64 * 1024;
pub const MAX_TIMEOUT: Duration = Duration::from_secs(300);
pub const REPLY_BYTES: usize = 800 * 1024;
const START_BYTES: usize = 112 * 1024;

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

    fn fields(self) -> &'static [&'static str] {
        match self {
            Self::Start => START_FIELDS,
            Self::Status | Self::Cancel => CONTROL_FIELDS,
        }
    }
}

#[derive(Clone, PartialEq, Eq)]
pub struct CommandText(Box<str>);

impl CommandText {
    pub fn new(text: Box<str>) -> Result<Self> {
        if text.len() > COMMAND_BYTES {
            return Err(Error::Limit);
        }
        if text.trim().is_empty() || text.contains('\0') {
            return Err(Error::Invalid);
        }
        Ok(Self(text))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Debug for CommandText {
    fn fmt(&self, output: &mut fmt::Formatter<'_>) -> fmt::Result {
        output.write_str("CommandText([redacted])")
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Timeout(Duration);

impl Timeout {
    pub fn from_millis(milliseconds: u64) -> Result<Self> {
        let value = Duration::from_millis(milliseconds);
        if value.is_zero() || value > MAX_TIMEOUT {
            return Err(Error::Invalid);
        }
        Ok(Self(value))
    }

    pub fn duration(self) -> Duration {
        self.0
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
}

impl Request {
    pub fn parse(kind: Kind, bytes: &[u8]) -> Result<Self> {
        let mut value = parse(bytes, kind.request_bytes())?;
        codec::bounded_keys(&value, kind.fields(), kind.request_bytes())?;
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
                        command: CommandText::new(command.into_boxed_str())?,
                        directory,
                        timeout: Timeout::from_millis(
                            value["timeout_ms"].as_u64().ok_or(Error::Invalid)?,
                        )?,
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
            value["command"] = json!(command.as_str());
            value["directory"] = json!(directory);
            value["timeout_ms"] = json!(timeout.duration().as_millis());
        }
        encode(&value, self.operation.kind().request_bytes())
    }
}

#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Output {
    pub stdout: String,
    pub stderr: String,
    pub stdout_truncated: bool,
    pub stderr_truncated: bool,
}

#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "status", rename_all = "snake_case", deny_unknown_fields)]
pub enum State {
    Accepted,
    Exited { code: u8, output: Output },
    Signalled { signal: u8, output: Output },
    Cancelled { output: Output },
    TimedOut { output: Output },
    StartFailed,
    CaptureFailed,
    CleanupFailed,
    ResultExpired,
}

impl State {
    fn fields(&self) -> usize {
        match self {
            Self::Exited { .. } | Self::Signalled { .. } => 3,
            Self::Cancelled { .. } | Self::TimedOut { .. } => 2,
            _ => 1,
        }
    }

    fn validate(&self) -> Result<()> {
        let output = match self {
            Self::Signalled { signal, .. } if !(1..=64).contains(signal) => {
                return Err(Error::Invalid);
            }
            Self::Exited { output, .. }
            | Self::Signalled { output, .. }
            | Self::Cancelled { output }
            | Self::TimedOut { output } => output,
            _ => return Ok(()),
        };
        for text in [&output.stdout, &output.stderr] {
            // A replacement character can come from one invalid source byte.
            // All other characters require their full UTF-8 width.
            let source_minimum: usize = text
                .chars()
                .map(|ch| {
                    if ch == char::REPLACEMENT_CHARACTER {
                        1
                    } else {
                        ch.len_utf8()
                    }
                })
                .sum();
            if source_minimum > OUTPUT_BYTES {
                return Err(Error::Limit);
            }
        }
        Ok(())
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
        value["result"] = serde_json::to_value(&self.result).map_err(|_| Error::Invalid)?;
        encode(&value, REPLY_BYTES)
    }

    pub fn parse_for(request: &Request, bytes: &[u8]) -> Result<Self> {
        let mut value = parse(bytes, REPLY_BYTES)?;
        codec::bounded_keys(&value, REPLY_FIELDS, REPLY_BYTES)?;
        let result = value["result"].take();
        let fields = result.as_object().ok_or(Error::Invalid)?.len();
        let result: State = serde_json::from_value(result).map_err(|_| Error::Invalid)?;
        if fields != result.fields() {
            return Err(Error::Invalid);
        }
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
        self.result.validate()
    }
}

#[cfg(test)]
mod tests;
