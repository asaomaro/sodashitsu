//! One typed operation per authenticated operator pane connection.
use super::{Inspection, Operation, REPLY_BYTES, REPLY_LIMITS, REQUEST_BYTES, encode, parse};
use crate::{Error, Result, codec};
use serde_json::{Value, json};
use sodashitsu_protocol::json::{self as wire, Limits};

pub const REQUEST_LINE_BYTES: usize = REQUEST_BYTES + 1;
pub const REPLY_LINE_BYTES: usize = REPLY_BYTES + 1;

fn frame(line: &[u8], limit: usize) -> Result<&[u8]> {
    if line.len() > limit {
        return Err(Error::Limit);
    }
    let raw = line.strip_suffix(b"\n").ok_or(Error::Invalid)?;
    if raw.contains(&b'\n') {
        return Err(Error::Invalid);
    }
    Ok(raw)
}

pub fn parse_request(line: &[u8]) -> Result<Operation> {
    let mut value = parse(frame(line, REQUEST_LINE_BYTES)?, REQUEST_BYTES)?;
    codec::exact_keys(&value, &["version", "operation", "selection"])?;
    if value["version"].as_u64() != Some(1) {
        return Err(Error::Invalid);
    }
    let selection = value["selection"].take();
    Operation::parse(codec::text(&value["operation"])?, selection)
}

pub fn encode_request(operation: &Operation) -> Result<Vec<u8>> {
    let mut line = encode(
        &json!({
            "version": 1, "operation": operation.name(), "selection": operation.selection(),
        }),
        REQUEST_BYTES,
    )?
    .into_bytes();
    line.push(b'\n');
    Ok(line)
}

pub fn parse_reply(operation: &Operation, line: &[u8]) -> Result<Inspection> {
    let mut value = decode(frame(line, REPLY_LINE_BYTES)?, REPLY_LIMITS)?;
    codec::exact_keys(&value, &["version", "operation", "result"])?;
    if value["version"].as_u64() != Some(1) || value["operation"].as_str() != Some(operation.name())
    {
        return Err(Error::Invalid);
    }
    let inspection = Inspection::parse(operation, value["result"].take())?;
    if !inspection.matches(operation) {
        return Err(Error::Invalid);
    }
    Ok(inspection)
}

pub fn encode_reply(operation: &Operation, result: &Inspection) -> Result<Vec<u8>> {
    if !result.matches(operation) {
        return Err(Error::Invalid);
    }
    let mut line = wire::encode(
        &json!({"version": 1, "operation": operation.name(), "result": result.to_value()}),
        REPLY_LIMITS,
    )
    .map_err(|_| Error::Limit)?
    .into_bytes();
    line.push(b'\n');
    Ok(line)
}

fn decode(bytes: &[u8], limits: Limits) -> Result<Value> {
    wire::parse(bytes, limits).map_err(|error| match error {
        wire::Error::InvalidJson | wire::Error::DuplicateKey => Error::Invalid,
        _ => Error::Limit,
    })
}
