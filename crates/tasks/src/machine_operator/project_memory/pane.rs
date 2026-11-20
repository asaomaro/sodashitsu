//! A scoped, one-operation NDJSON exchange after the pane handshake.
use super::{
    Kind, LARGE_BYTES, ResultBody, encode, encode_reply_value, object, parse, parse_reply_value,
    parse_result, to_result,
};
use crate::{Error, Result, codec};
use serde_json::{Value, json};
use sodashitsu_protocol::{pane_invocation::Operation, work_memory::Action};

pub const REPLY_LINE_BYTES: usize = LARGE_BYTES + 1;

impl Kind {
    pub fn pane_operation(self) -> Operation {
        match self {
            Self::Observe => Operation::ProjectMemoryObserve,
            Self::Write => Operation::ProjectMemoryWrite,
        }
    }

    pub fn from_pane_operation(operation: &Operation) -> Option<Self> {
        match operation {
            Operation::ProjectMemoryObserve => Some(Self::Observe),
            Operation::ProjectMemoryWrite => Some(Self::Write),
            _ => None,
        }
    }

    pub const fn request_line_bytes(self) -> usize {
        self.request_bytes() + 1
    }
}

pub fn encode_request(action: &Action) -> Result<Vec<u8>> {
    let mut fields = action.to_fields();
    fields.insert("version".into(), json!(1));
    line(
        Value::Object(fields),
        Kind::for_action(action).request_bytes(),
    )
}

pub fn parse_request(kind: Kind, request: &[u8]) -> Result<Action> {
    let maximum = kind.request_bytes();
    let mut fields = object(parse(
        super::super::pane_frame(request, maximum + 1)?,
        maximum,
    )?)?;
    if fields.remove("version").and_then(|v| v.as_u64()) != Some(1) {
        return Err(Error::Invalid);
    }
    let action = Action::parse_fields(fields).map_err(super::memory_error)?;
    if Kind::for_action(&action) != kind {
        return Err(Error::Invalid);
    }
    Ok(action)
}

pub fn encode_reply(action: &Action, reply: &ResultBody) -> Result<Vec<u8>> {
    let mut encoded = encode_reply_value(
        &json!({"version": 1, "action": action.name(), "result": to_result(action, reply)?}),
    )?
    .into_bytes();
    encoded.push(b'\n');
    Ok(encoded)
}

pub fn parse_reply(action: &Action, reply: &[u8]) -> Result<ResultBody> {
    let input = super::super::pane_frame(reply, REPLY_LINE_BYTES)?;
    let mut value = parse_reply_value(input)?;
    codec::exact_keys(&value, &["version", "action", "result"])?;
    if value["version"].as_u64() != Some(1) || value["action"].as_str() != Some(action.name()) {
        return Err(Error::Invalid);
    }
    parse_result(action, value["result"].take())
}

fn line(value: Value, bound: usize) -> Result<Vec<u8>> {
    let mut encoded = encode(&value, bound)?.into_bytes();
    encoded.push(b'\n');
    Ok(encoded)
}
