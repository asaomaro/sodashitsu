//! Extract one conversation page from a bounded record snapshot.
use crate::parse_line;
use serde_json::Value;
use sodashitsu_protocol::{
    agent_conversation::{MESSAGE_BYTES, MESSAGE_COUNT, Message, Role},
    agent_report::{Engine, ReportedEngine, SessionId},
};
use std::borrow::Cow;

const WINDOW: u64 = 1024 * 1024;
const SCAN_BYTES: u64 = 16 * WINDOW;
const TEXT_UNITS: usize = 8192;
const TIMESTAMP_BYTES: usize = 64;

const GENERATED_USER_PREFIXES: [&str; 4] = [
    "<environment_context>",
    "<permissions instructions>",
    "<turn_aborted>",
    "<local-command-caveat>",
];

#[derive(Debug, PartialEq, Eq)]
pub struct PageContent {
    pub messages: Vec<Message>,
    pub end: u64,
    pub more: bool,
    pub partial: bool,
    pub(crate) history_incomplete: bool,
}

pub(crate) fn text_at_limit(text: &str, limit: usize) -> (&str, bool) {
    let mut units = 0;
    for (index, ch) in text.char_indices() {
        units += ch.len_utf16();
        if units > limit {
            return (&text[..index], true);
        }
    }
    (text, false)
}

fn metadata_marker(value: &Value) -> bool {
    // The source implementation tests this marker with JavaScript truthiness.
    match value {
        Value::Null => false,
        Value::Bool(enabled) => *enabled,
        Value::Number(number) => number.as_f64().is_some_and(|value| value != 0.0),
        Value::String(text) => !text.is_empty(),
        Value::Array(_) | Value::Object(_) => true,
    }
}

pub(crate) fn message_text(value: &Value, engine: Engine) -> Option<(Role, Cow<'_, str>)> {
    if metadata_marker(&value["isMeta"]) {
        return None;
    }
    let payload = match engine {
        Engine::Claude => &value["message"],
        Engine::Codex if value["type"] == "response_item" => &value["payload"],
        Engine::Codex => return None,
    };
    let role = match payload["role"].as_str()? {
        "user" => Role::User,
        "assistant" => Role::Assistant,
        _ => return None,
    };
    let text = match &payload["content"] {
        Value::String(text) => Cow::Borrowed(text.as_str()),
        Value::Array(items) => Cow::Owned(
            items
                .iter()
                .filter(|item| {
                    matches!(
                        item["type"].as_str(),
                        Some("text" | "input_text" | "output_text")
                    )
                })
                .map(|item| item["text"].as_str().unwrap_or_default())
                .collect::<Vec<_>>()
                .join("\n"),
        ),
        _ => return None,
    };
    let trimmed = text.trim_start_matches(|ch: char| ch.is_whitespace() || ch == '\u{feff}');
    if trimmed.is_empty()
        || (role == Role::User
            && GENERATED_USER_PREFIXES
                .iter()
                .any(|prefix| trimmed.starts_with(prefix)))
    {
        return None;
    }
    Some((role, text))
}

pub(crate) fn copilot_message_text(value: &Value) -> Option<(Role, Cow<'_, str>)> {
    let role = match value["type"].as_str()? {
        "user.message" => Role::User,
        "assistant.message" => Role::Assistant,
        _ => return None,
    };
    let payload = &value["data"];
    if metadata_marker(&value["parentToolCallId"]) || metadata_marker(&payload["parentToolCallId"])
    {
        return None;
    }
    let text = payload["content"].as_str()?;
    if text
        .trim_matches(|ch: char| ch.is_whitespace() || ch == '\u{feff}')
        .is_empty()
    {
        return None;
    }
    Some((role, Cow::Borrowed(text)))
}

pub(crate) fn agy_message_text(value: &Value) -> Option<(Role, Cow<'_, str>)> {
    let role = match value["type"].as_str()? {
        "USER_INPUT" => Role::User,
        "PLANNER_RESPONSE" => Role::Assistant,
        _ => return None,
    };
    let text = value["content"].as_str()?;
    if text
        .trim_matches(|ch: char| ch.is_whitespace() || ch == '\u{feff}')
        .is_empty()
    {
        return None;
    }
    Some((role, Cow::Borrowed(text)))
}

pub(crate) fn muse_matches(value: &Value, session: &SessionId) -> bool {
    value["schema_version"] == 1
        && value["payload_schema_version"] == 1
        && value["stream"]["kind"] == "session"
        && value["stream"]["id"].as_str() == Some(session.as_str())
}
pub(crate) fn muse_message_text<'a>(
    value: &'a Value,
    session: &SessionId,
) -> Option<(Role, Cow<'a, str>)> {
    if !muse_matches(value, session) {
        return None;
    }
    let payload = &value["payload"];
    let (role, text) = match value["payload_type"].as_str()? {
        "runtime.user_intent.accepted"
            if payload["surface"] == "main"
                && payload["semantic_kind"]["kind"] == "chat"
                && payload["source_session_id"].as_str() == Some(session.as_str()) =>
        {
            let mut parts = Vec::new();
            for message in payload["model_messages"].as_array()?.iter().take(8) {
                for block in message["content"].as_array().into_iter().flatten().take(16) {
                    if block["kind"] == "text" {
                        if let Some(text) = block["text"].as_str() {
                            parts.push(text);
                        }
                    }
                }
            }
            (Role::User, Cow::Owned(parts.join("\n")))
        }
        "runtime.session"
            if payload["kind"] == "run"
                && payload["event"]["kind"] == "assistant_message_committed" =>
        {
            (
                Role::Assistant,
                Cow::Borrowed(payload["event"]["text"].as_str()?),
            )
        }
        _ => return None,
    };
    if text
        .trim_matches(|c: char| c.is_whitespace() || c == '\u{feff}')
        .is_empty()
    {
        return None;
    }
    Some((role, text))
}
fn text_blocks(value: &Value) -> Option<Cow<'_, str>> {
    let text = value
        .as_array()?
        .iter()
        .take(64)
        .filter(|block| block["type"] == "text")
        .filter_map(|block| block["text"].as_str())
        .collect::<Vec<_>>()
        .join("\n");
    (!text.trim().is_empty()).then_some(Cow::Owned(text))
}

pub(crate) fn grok_message_text(value: &Value) -> Option<(Role, Cow<'_, str>)> {
    let (role, text) = match value["type"].as_str()? {
        "user" if value["synthetic_reason"].is_null() || value["synthetic_reason"] == "human" => {
            (Role::User, text_blocks(&value["content"])?)
        }
        "assistant" => (Role::Assistant, Cow::Borrowed(value["content"].as_str()?)),
        _ => return None,
    };
    (!text.trim().is_empty()).then_some((role, text))
}

pub(crate) fn cursor_message_text(value: &Value) -> Option<(Role, Cow<'_, str>)> {
    let role = match value["role"].as_str()? {
        "user" => Role::User,
        "assistant" => Role::Assistant,
        _ => return None,
    };
    Some((role, text_blocks(&value["message"]["content"])?))
}

pub(crate) fn record(
    value: &Value,
    engine: ReportedEngine,
    session: &SessionId,
    position: u64,
) -> Option<(Message, bool)> {
    let (role, text) = match engine {
        ReportedEngine::Core(engine) => message_text(value, engine)?,
        ReportedEngine::Copilot => copilot_message_text(value)?,
        ReportedEngine::Agy => agy_message_text(value)?,
        ReportedEngine::Muse => muse_message_text(value, session)?,
        ReportedEngine::Grok => grok_message_text(value)?,
        ReportedEngine::Cursor => cursor_message_text(value)?,
    };
    let (text, shortened) = text_at_limit(&text, TEXT_UNITS);
    let at_value = if matches!(
        engine,
        ReportedEngine::Agy | ReportedEngine::Grok | ReportedEngine::Cursor
    ) {
        &value["created_at"]
    } else {
        &value["timestamp"]
    };
    let at = if engine == ReportedEngine::Muse {
        value["recorded_at"]
            .as_i64()
            .filter(|n| n.unsigned_abs() <= sodashitsu_protocol::agent_usage::MAX_TOKENS)
            .and_then(|n| jiff::Timestamp::from_millisecond(n.div_euclid(1000)).ok())
            .map(|t| t.to_string())
    } else {
        at_value
            .as_str()
            .filter(|value| {
                !matches!(
                    engine,
                    ReportedEngine::Agy | ReportedEngine::Grok | ReportedEngine::Cursor
                ) || value.chars().count() <= 100
            })
            .map(|value| value[..value.floor_char_boundary(TIMESTAMP_BYTES)].to_owned())
    };
    Some((
        Message {
            id: format!("{}:{}:{position}", engine.as_str(), session.as_str()),
            role,
            text: text.to_owned(),
            at,
        },
        shortened,
    ))
}

/// Bounded evidence extracted from complete lines at the end of a record.
#[derive(Debug)]
pub struct NotificationExcerpt {
    pub messages: Vec<ExcerptMessage>,
    pub partial: bool,
    pub earlier_omitted: bool,
    pub observed_size: u64,
}

#[derive(Debug)]
pub struct ExcerptMessage {
    pub message: Message,
    pub truncated: bool,
}

pub(crate) fn notification_excerpt(
    engine: ReportedEngine,
    session: &SessionId,
    offset: u64,
    size: u64,
    starts_at_line: bool,
    bytes: &[u8],
) -> NotificationExcerpt {
    let mut partial = false;
    let mut earlier_omitted = offset > 0;
    let start = if !starts_at_line {
        partial = true;
        bytes
            .iter()
            .position(|b| *b == b'\n')
            .map_or(bytes.len(), |i| i + 1)
    } else {
        0
    };
    let mut position = offset + start as u64;
    let mut messages = std::collections::VecDeque::new();
    for raw in bytes[start..].split_inclusive(|b| *b == b'\n') {
        let Some(line) = raw.strip_suffix(b"\n") else {
            partial = true;
            break;
        };
        if let Some(value) = parse_line(line) {
            if let Some((mut message, projected_truncated)) =
                record(&value, engine, session, position)
            {
                let end = message.text.char_indices().nth(650).map(|(i, _)| i);
                let truncated = projected_truncated || end.is_some();
                if let Some(end) = end {
                    message.text.truncate(end);
                }
                messages.push_back(ExcerptMessage { message, truncated });
                if messages.len() > 12 {
                    messages.pop_front();
                    earlier_omitted = true;
                }
            }
        } else {
            partial = true;
        }
        position += raw.len() as u64;
    }
    NotificationExcerpt {
        messages: messages.into(),
        partial,
        earlier_omitted,
        observed_size: size,
    }
}

fn unfinished_at_eof(window_end: u64, size: u64, remaining: &[u8]) -> bool {
    window_end == size && !remaining.is_empty() && !remaining.contains(&b'\n')
}

/// Read a page from an immutable view of a record. The caller verifies the
/// cursor boundary and supplies checked, exact-length reads from the same FD.
pub fn page<E>(
    engine: ReportedEngine,
    session: &SessionId,
    size: u64,
    offset: u64,
    read_exact: impl FnMut(u64, usize) -> Result<Vec<u8>, E>,
) -> Result<PageContent, E> {
    page_with_scan_limit(engine, session, size, offset, SCAN_BYTES, read_exact)
}

pub(crate) fn page_with_scan_limit<E>(
    engine: ReportedEngine,
    session: &SessionId,
    size: u64,
    offset: u64,
    long_record_bytes: u64,
    mut read_exact: impl FnMut(u64, usize) -> Result<Vec<u8>, E>,
) -> Result<PageContent, E> {
    let bytes = read_exact(offset, size.saturating_sub(offset).min(WINDOW) as usize)?;
    let mut result = PageContent {
        messages: Vec::new(),
        end: offset,
        more: false,
        partial: false,
        history_incomplete: false,
    };
    let mut encoded = 0;
    for raw in bytes.split_inclusive(|byte| *byte == b'\n') {
        let Some(line) = raw.strip_suffix(b"\n") else {
            break;
        };
        if let Some(value) = parse_line(line) {
            if let Some((message, shortened)) = record(&value, engine, session, result.end) {
                let additional = message.encoded_bytes() + usize::from(!result.messages.is_empty());
                if encoded + additional > MESSAGE_BYTES {
                    break;
                }
                encoded += additional;
                result.messages.push(message);
                result.partial |= shortened;
                result.history_incomplete |= shortened;
            }
        } else {
            result.partial = true;
            result.history_incomplete = true;
        }
        result.end += raw.len() as u64;
        if result.messages.len() == MESSAGE_COUNT {
            break;
        }
    }

    let window_end = offset + bytes.len() as u64;
    if result.end == offset && window_end < size {
        // The first record extends beyond a whole window. Scan for its
        // newline using one window of memory and a fixed total I/O budget.
        let limit = size.min(offset.saturating_add(long_record_bytes));
        let mut cursor = window_end;
        drop(bytes);
        result.partial = true;
        while cursor < limit {
            let part = read_exact(cursor, (limit - cursor).min(WINDOW) as usize)?;
            if let Some(index) = part.iter().position(|byte| *byte == b'\n') {
                result.end = cursor + index as u64 + 1;
                result.history_incomplete = true;
                result.more = result.end < size
                    && !unfinished_at_eof(cursor + part.len() as u64, size, &part[index + 1..]);
                break;
            }
            cursor += part.len() as u64;
        }
        return Ok(result);
    }

    let remaining = &bytes[(result.end - offset) as usize..];
    let unfinished = unfinished_at_eof(window_end, size, remaining);
    result.partial |= unfinished;
    result.more = result.end < size && !unfinished;
    Ok(result)
}

#[cfg(test)]
mod tests;
