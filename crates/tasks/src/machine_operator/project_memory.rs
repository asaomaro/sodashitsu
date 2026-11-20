//! Private, scoped memo requests for an operator job in the remote project.
use super::{Claim, encode, parse, project_edit::Scope};
use crate::{Error, Id, Result, codec};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};
use sodashitsu_protocol::{
    json::{self as document, Limits},
    work_memory::{self as memo, Action},
};
use sodashitsu_workspace_files::Version;
use std::sync::Arc;

pub mod pane;

const OBSERVE_PATH: &str = "/api/v1/internal/work/operator-project-memory/observe";
const WRITE_PATH: &str = "/api/v1/internal/work/operator-project-memory/write";
pub const SMALL_BYTES: usize = 16 * 1024;
pub const LARGE_BYTES: usize = memo::HTTP_BYTES;
const REPLY_LIMITS: Limits = Limits {
    input_bytes: LARGE_BYTES,
    output_bytes: LARGE_BYTES,
    max_depth: 6,
    max_nodes: memo::FILE_COUNT + 32,
};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Observe,
    Write,
}

impl Kind {
    pub fn for_action(action: &Action) -> Self {
        match action {
            Action::Write { .. } => Self::Write,
            _ => Self::Observe,
        }
    }

    pub fn from_path(path: &str) -> Option<Self> {
        match path {
            OBSERVE_PATH => Some(Self::Observe),
            WRITE_PATH => Some(Self::Write),
            _ => None,
        }
    }

    pub const fn path(self) -> &'static str {
        match self {
            Self::Observe => OBSERVE_PATH,
            Self::Write => WRITE_PATH,
        }
    }

    pub const fn request_bytes(self) -> usize {
        match self {
            Self::Observe => SMALL_BYTES,
            Self::Write => LARGE_BYTES,
        }
    }
}

pub struct Request {
    pub scope: Scope,
    pub operation_id: Id,
    pub claim: Claim,
    pub action: Arc<Action>,
}

impl Request {
    pub fn parse(kind: Kind, bytes: &[u8]) -> Result<Self> {
        let value = parse(bytes, kind.request_bytes())?;
        let scope = Scope::parse(&value)?;
        let mut fields = object(value)?;
        remove_scope(&mut fields);
        let operation_id = codec::id(&fields.remove("operation_id").ok_or(Error::Invalid)?)?;
        let claim = Claim::parse(&fields.remove("claim").ok_or(Error::Invalid)?)?;
        let action = Action::parse_fields(fields).map_err(memory_error)?;
        if Kind::for_action(&action) != kind {
            return Err(Error::Invalid);
        }
        Ok(Self {
            scope,
            operation_id,
            claim,
            action: Arc::new(action),
        })
    }

    pub fn encode(&self) -> Result<String> {
        let mut fields = self.action.to_fields();
        fields.extend(object(self.scope.value())?);
        fields.insert("claim".into(), json!(self.claim.0.encode()));
        fields.insert("operation_id".into(), json!(self.operation_id));
        encode(
            &Value::Object(fields),
            Kind::for_action(&self.action).request_bytes(),
        )
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Failure {
    NotFound,
    Conflict,
    ResourceLimit,
    InvalidRequest,
    Unauthorized,
    Busy,
    Unavailable,
    OutcomeUnknown,
}

impl Failure {
    pub fn code(self) -> &'static str {
        match self {
            Self::NotFound => "not_found",
            Self::Conflict => "conflict",
            Self::ResourceLimit => "resource_limit",
            Self::InvalidRequest => "invalid_request",
            Self::Unauthorized => "unauthorized",
            Self::Busy => "busy",
            Self::Unavailable => "unavailable",
            Self::OutcomeUnknown => "outcome_unknown",
        }
    }
}

pub type ResultBody = std::result::Result<memo::Reply, Failure>;

pub fn encode_reply(request: &Request, outcome: &ResultBody) -> Result<String> {
    let mut fields = object(request.scope.value())?;
    fields.insert("operation_id".into(), json!(request.operation_id));
    fields.insert("action".into(), json!(request.action.name()));
    if let Some(name) = request.action.selected_name() {
        fields.insert("name".into(), json!(name.as_str()));
    }
    fields.insert("result".into(), to_result(&request.action, outcome)?);
    encode_reply_value(&Value::Object(fields))
}

pub fn parse_reply(request: &Request, bytes: &[u8]) -> Result<ResultBody> {
    let value = parse_reply_value(bytes)?;
    if Scope::parse(&value)? != request.scope {
        return Err(Error::Invalid);
    }
    let mut fields = object(value)?;
    remove_scope(&mut fields);
    let operation_id = fields.remove("operation_id").ok_or(Error::Invalid)?;
    let action = fields.remove("action").ok_or(Error::Invalid)?;
    let selected = fields.remove("name");
    if codec::id(&operation_id)? != request.operation_id
        || codec::text(&action)? != request.action.name()
        || selected
            != request
                .action
                .selected_name()
                .map(|name| json!(name.as_str()))
    {
        return Err(Error::Invalid);
    }
    let result = fields.remove("result").ok_or(Error::Invalid)?;
    if !fields.is_empty() {
        return Err(Error::Invalid);
    }
    parse_result(&request.action, result)
}

fn encode_reply_value(value: &Value) -> Result<String> {
    document::encode(value, REPLY_LIMITS).map_err(|_| Error::Limit)
}

fn parse_reply_value(bytes: &[u8]) -> Result<Value> {
    document::parse(bytes, REPLY_LIMITS).map_err(|error| match error {
        document::Error::InvalidJson | document::Error::DuplicateKey => Error::Invalid,
        _ => Error::Limit,
    })
}

fn to_result(action: &Action, outcome: &ResultBody) -> Result<Value> {
    match outcome {
        Ok(reply) => {
            verify_reply(action, reply)?;
            let (_, fields) = reply.to_fields().map_err(memory_error)?;
            Ok(json!({ "ok": fields }))
        }
        Err(Failure::OutcomeUnknown) if Kind::for_action(action) != Kind::Write => {
            Err(Error::Invalid)
        }
        Err(reason) => Ok(json!({ "error": reason })),
    }
}

fn parse_result(action: &Action, result: Value) -> Result<ResultBody> {
    let mut fields = object(result)?;
    if fields.len() != 1 {
        return Err(Error::Invalid);
    }
    if let Some(body) = fields.remove("ok") {
        let reply = memo::Reply::parse_fields(action, object(body)?).map_err(memory_error)?;
        verify_reply(action, &reply)?;
        return Ok(Ok(reply));
    }
    let reason = fields.remove("error").ok_or(Error::Invalid)?;
    let reason = serde_json::from_value(reason).map_err(|_| Error::Invalid)?;
    if reason == Failure::OutcomeUnknown && Kind::for_action(action) != Kind::Write {
        return Err(Error::Invalid);
    }
    Ok(Err(reason))
}

fn verify_reply(action: &Action, reply: &memo::Reply) -> Result<()> {
    let matching = match (action, reply) {
        (Action::List, memo::Reply::Listed(_)) => true,
        (
            Action::Read { name: selected },
            memo::Reply::Read {
                name,
                text,
                content_version,
            },
        )
        | (
            Action::Write {
                name: selected,
                text,
                ..
            },
            memo::Reply::Written {
                name,
                content_version,
            },
        ) => {
            name == selected
                && Version::of(text.as_str().as_bytes()).as_str() == content_version.as_str()
        }
        _ => false,
    };
    matching.then_some(()).ok_or(Error::Invalid)
}

fn object(value: Value) -> Result<Map<String, Value>> {
    match value {
        Value::Object(fields) => Ok(fields),
        _ => Err(Error::Invalid),
    }
}

fn remove_scope(fields: &mut Map<String, Value>) {
    for key in ["workspace_id", "request_id", "run_id"] {
        fields.remove(key);
    }
}

fn memory_error(error: memo::Error) -> Error {
    match error {
        memo::Error::Invalid => Error::Invalid,
        memo::Error::Limit => Error::Limit,
    }
}

#[cfg(test)]
mod tests;
