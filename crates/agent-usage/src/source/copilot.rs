//! Resolve a single Copilot session and verify its first event on the opened record.
use super::{Record, Search, record_metadata_with_limit};
use crate::{MAX_LINE_BYTES, parse_line};
use sodashitsu_persist::{Result, file::BoundedFile, operation::Context};
use sodashitsu_protocol::agent_report::{CopilotSessionId, SessionId};
use std::path::Path;

const HEADER_PREFIX_BYTES: usize = 4096;

pub(super) fn visit<T>(
    context: &Context,
    search: &mut Search,
    root: Option<&Path>,
    session: &SessionId,
    maximum: u64,
    mut use_record: impl FnMut(&mut Search, Record<'_, '_>) -> Result<Option<T>>,
) -> Result<Option<T>> {
    let Some(id) = CopilotSessionId::parse(session.as_str()) else {
        return Ok(None);
    };
    let Some(root) = root else {
        return Ok(None);
    };
    let Some(root) = search.root(context, root)? else {
        return Ok(None);
    };
    let Some(parent) = search.child(context, &root, Path::new(id.as_str()))? else {
        return Ok(None);
    };
    let name = Path::new("events.jsonl");
    let Some(metadata) = record_metadata_with_limit(context, search, &parent, name, maximum)?
    else {
        return Ok(None);
    };
    let policy_limit = usize::try_from(maximum)
        .unwrap_or(usize::MAX)
        .min(usize::MAX - 1);
    let Some(record) =
        Record::open_with_limit(context, search, &parent, name, metadata, policy_limit)?
    else {
        return Ok(None);
    };
    use_record(search, record)
}

pub(super) fn matching_header(
    context: &Context,
    file: &BoundedFile<'_>,
    session: &SessionId,
) -> Result<bool> {
    let size = file.metadata().len.min(MAX_LINE_BYTES as u64) as usize;
    let mut bytes = file.read_window_stable(context, 0, size.min(HEADER_PREFIX_BYTES))?;
    if !bytes.contains(&b'\n') && bytes.len() < size {
        bytes.extend(file.read_window_stable(context, bytes.len() as u64, size - bytes.len())?);
    }
    let Some(newline) = bytes.iter().position(|byte| *byte == b'\n') else {
        return Ok(false);
    };
    Ok(parse_line(&bytes[..newline]).is_some_and(|row| {
        row["type"] == "session.start"
            && row["data"]["sessionId"].as_str() == Some(session.as_str())
    }))
}

pub(super) fn matching_header_budgeted(
    context: &Context,
    search: &mut Search,
    file: &BoundedFile<'_>,
    session: &SessionId,
) -> Result<bool> {
    let size = file.metadata().len.min(MAX_LINE_BYTES as u64) as usize;
    let first = size.min(HEADER_PREFIX_BYTES);
    let Some(mut bytes) = search.window(context, file, 0, first)? else {
        return Ok(false);
    };
    if !bytes.contains(&b'\n') && bytes.len() < size {
        let Some(rest) = search.window(context, file, first as u64, size - first)? else {
            return Ok(false);
        };
        bytes.extend(rest);
    }
    let Some(newline) = bytes.iter().position(|byte| *byte == b'\n') else {
        return Ok(false);
    };
    Ok(parse_line(&bytes[..newline]).is_some_and(|row| {
        row["type"] == "session.start"
            && row["data"]["sessionId"].as_str() == Some(session.as_str())
    }))
}
