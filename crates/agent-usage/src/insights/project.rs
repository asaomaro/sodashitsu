//! Per-line projection. Input values are ephemeral; returned data is sanitized.
use super::{Counts, Cursor, Event, Kind, Payload, Role, Sample, Session, Status};
use serde_json::Value;
use sha2::{Digest, Sha256};
const MAX: u64 = 1_000_000_000_000;

pub(crate) fn hash(data: &str) -> String {
    Sha256::digest(data.as_bytes())[..12]
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}
pub(crate) fn session_key(kind: Kind, account: &str, raw: &str) -> String {
    format!(
        "{}:{account}:{}",
        match kind {
            Kind::Claude => "claude",
            Kind::Codex => "codex",
            Kind::Copilot => "copilot",
            Kind::Muse => "muse",
            Kind::Agy => "agy",
        },
        hash(raw)
    )
}
pub(crate) fn safe_label(s: Option<&str>) -> String {
    let Some(s) = s.filter(|s| s.len() <= 4096) else {
        return "不明".into();
    };
    let mut result = String::new();
    let mut units = 0;
    for c in s.chars().filter(|c| !c.is_control()) {
        if units + c.len_utf16() > 128 {
            break;
        }
        units += c.len_utf16();
        result.push(c);
    }
    if result.is_empty() {
        "不明".into()
    } else {
        result
    }
}
fn model(value: &Value) -> Option<String> {
    let value = value.as_str()?;
    if value.is_empty()
        || value.encode_utf16().count() > 64
        || !value.as_bytes()[0].is_ascii_alphanumeric()
    {
        return None;
    }
    let (base, suffix) = value
        .split_once('[')
        .map_or((value, None), |(base, suffix)| (base, Some(suffix)));
    if !base
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || b"._:-".contains(&b))
    {
        return None;
    }
    if suffix.is_some_and(|s| {
        s.strip_suffix(']').is_none_or(|s| {
            !(1..=8).contains(&s.len()) || !s.bytes().all(|b| b.is_ascii_alphanumeric())
        })
    }) {
        return None;
    }
    Some(value.to_owned())
}
fn number(v: Option<&Value>) -> Option<u64> {
    v?.as_u64().filter(|v| *v <= MAX)
}
fn optional(v: Option<&Value>) -> Option<u64> {
    match v {
        None | Some(Value::Null) => Some(0),
        v => number(v),
    }
}
fn time(row: &Value, copilot: bool) -> Option<i64> {
    let value = if copilot {
        row.get("timestamp")
            .filter(|v| !v.is_null())
            .or_else(|| row.get("created_at"))
    } else {
        row.get("timestamp")
    };
    value.and_then(crate::timestamp)
}
fn valid_id(s: Option<&str>) -> Option<&str> {
    s.filter(|s| !s.is_empty() && s.encode_utf16().count() <= 256)
}
fn safe_project(session: &mut Session, cwd: &str) {
    let parts: Vec<_> = cwd.split(['/', '\\']).filter(|s| !s.is_empty()).collect();
    session.project = hash(cwd);
    session.project_label = safe_label(parts.last().copied());
}
fn push(
    session: &Session,
    cursor: &Cursor,
    events: &mut Vec<Event>,
    id: &str,
    at: i64,
    payload: Payload,
) {
    if events.len() <= 8192 {
        events.push(Event {
            id: hash(&format!("{}:{id}", session.id)),
            session: session.id.clone(),
            at_ms: at,
            model: cursor.model.clone(),
            payload,
        });
    }
}
fn tool(
    session: &Session,
    cursor: &Cursor,
    events: &mut Vec<Event>,
    id: &str,
    name: &str,
    input: &Value,
    at: i64,
) {
    let lower = name.to_ascii_lowercase();
    let mut inferred = false;
    let mut output = safe_label(Some(name));
    let category = if name.starts_with("mcp__") || name.starts_with("mcp_") {
        "mcp"
    } else if lower == "skill" {
        output = safe_label(input.get("skill").and_then(Value::as_str).or(Some(name)));
        "skill"
    } else if (lower == "read" || lower == "read_file")
        && input
            .get("file_path")
            .or_else(|| input.get("path"))
            .or_else(|| input.get("Path"))
            .and_then(Value::as_str)
            .is_some_and(|p| p.ends_with("/SKILL.md") || p.ends_with("\\SKILL.md"))
    {
        let p = input
            .get("file_path")
            .or_else(|| input.get("path"))
            .or_else(|| input.get("Path"))
            .and_then(Value::as_str)
            .unwrap();
        output = safe_label(p.split(['/', '\\']).rev().nth(1));
        inferred = true;
        "skill"
    } else if ["bash", "shell", "exec_command", "run_command", "terminal"].contains(&lower.as_str())
    {
        "shell"
    } else if ["read", "write", "edit", "patch", "file"]
        .iter()
        .any(|s| lower.contains(s))
    {
        "file"
    } else if ["search", "grep", "glob", "find", "web"]
        .iter()
        .any(|s| lower.contains(s))
    {
        "search"
    } else if ["spawn", "agent", "task", "delegate"]
        .iter()
        .any(|s| lower.contains(s))
    {
        "agent"
    } else {
        "other"
    };
    push(
        session,
        cursor,
        events,
        &format!("tool:{id}"),
        at,
        Payload::Tool {
            name: output,
            category: category.into(),
            inferred,
            nested: false,
            status: Status::Unknown,
        },
    );
    // Nested extraction remains deliberately limited to source text; never retain it.
    if (name == "exec" || name == "functions.exec") && input.is_string() {
        let text = input.as_str().unwrap();
        let bytes = text.as_bytes();
        let mut i = 0;
        let mut found = 0;
        while i < bytes.len() && found < 64 {
            let prefix = if text[i..].starts_with("tools.") {
                6
            } else if text[i..].starts_with("functions.") {
                10
            } else {
                i += text[i..].chars().next().unwrap().len_utf8();
                continue;
            };
            if i > 0 && (bytes[i - 1].is_ascii_alphanumeric() || bytes[i - 1] == b'_') {
                i += prefix;
                continue;
            }
            let begin = i + prefix;
            let mut end = begin;
            if bytes
                .get(end)
                .is_none_or(|b| !b.is_ascii_alphabetic() && *b != b'_')
            {
                i = begin;
                continue;
            }
            while bytes
                .get(end)
                .is_some_and(|b| b.is_ascii_alphanumeric() || *b == b'_')
            {
                end += 1;
            }
            let mut after = end;
            while bytes.get(after).is_some_and(|b| b.is_ascii_whitespace()) {
                after += 1;
            }
            if bytes.get(after) == Some(&b'(') {
                let name = &text[begin..end];
                let lower = name.to_ascii_lowercase();
                let category = if ["bash", "shell", "exec_command", "run_command", "terminal"]
                    .contains(&lower.as_str())
                {
                    "shell"
                } else if ["read", "write", "edit", "patch", "file"]
                    .iter()
                    .any(|s| lower.contains(s))
                {
                    "file"
                } else if ["search", "grep", "glob", "find", "web"]
                    .iter()
                    .any(|s| lower.contains(s))
                {
                    "search"
                } else if ["spawn", "agent", "task", "delegate"]
                    .iter()
                    .any(|s| lower.contains(s))
                {
                    "agent"
                } else {
                    "other"
                };
                push(
                    session,
                    cursor,
                    events,
                    &format!("nested:{id}:{i}"),
                    at,
                    Payload::Tool {
                        name: safe_label(Some(name)),
                        category: category.into(),
                        inferred: true,
                        nested: true,
                        status: Status::Unknown,
                    },
                );
                found += 1;
            }
            i = end;
        }
    }
}
pub(super) fn muse_projection(
    session_id: &sodashitsu_protocol::agent_report::MuseSessionId,
    value: &Value,
) -> super::MuseProjection {
    let mut out = super::MuseProjection {
        tools: Vec::new(),
        limited: false,
    };
    if value["session"]["sessionId"].as_str() != Some(session_id.as_str()) {
        out.limited = true;
        return out;
    }
    let history = &value["history"];
    let items = if history["mode"] == "inline" {
        history["items"].as_array()
    } else {
        history["snapshot"]["state"]["items"].as_array()
    };
    if history["mode"] == "anchoredSnapshot" {
        out.limited = true;
    }
    let Some(items) = items else {
        out.limited = true;
        return out;
    };
    if items.len() > 500 {
        out.limited = true;
    }
    let dummy = Session {
        id: "muse-projection".into(),
        label: "x".into(),
        first_observed_ms: None,
        kind: Kind::Muse,
        account: "x".into(),
        account_label: "x".into(),
        project: "x".into(),
        project_label: "x".into(),
        role: Role::Main,
        parent: None,
    };
    let cursor = Cursor {
        file_key: "x".into(),
        session: "x".into(),
        device: 0,
        inode: 0,
        size: 0,
        mtime_sec: 0,
        mtime_nsec: 0,
        ctime_sec: 0,
        ctime_nsec: 0,
        offset: 0,
        head_hash: String::new(),
        header_hash: String::new(),
        checkpoint_hash: String::new(),
        skipping: false,
        model: "不明".into(),
        previous: None,
        invalid: 0,
        oversized: 0,
        muse_hint: false,
        muse_offset: None,
        muse_attempt_ms: None,
        muse_limited: false,
    };
    for item in items.iter().take(500) {
        if item["kind"] != "toolCall" {
            continue;
        }
        let (Some(id), Some(name), Some(at)) = (
            valid_id(item["itemId"].as_str()),
            item["tool"].as_str(),
            crate::timestamp(&item["recordedAt"]),
        ) else {
            out.limited = true;
            continue;
        };
        let input = item["args"]
            .as_str()
            .and_then(|s| serde_json::from_str(s).ok())
            .unwrap_or(Value::Null);
        let mut events = Vec::new();
        tool(&dummy, &cursor, &mut events, id, name, &input, at);
        if out
            .tools
            .len()
            .saturating_add(events.len())
            .saturating_add(1)
            > 8192
        {
            out.limited = true;
            break;
        }
        for event in events {
            if let Payload::Tool {
                name,
                category,
                inferred,
                nested,
                status,
            } = event.payload
            {
                out.tools.push(super::MuseTool {
                    key: event.id,
                    at_ms: at,
                    payload: super::MuseToolPayload::Tool {
                        name,
                        category,
                        inferred,
                        nested,
                        status,
                    },
                });
            }
        }
        let status = match item["status"].as_str() {
            Some("completed") => Some(Status::Success),
            Some("failed") => Some(Status::Failed),
            _ => None,
        };
        if let Some(status) = status {
            out.tools.push(super::MuseTool {
                key: hash(&format!("{}:tool:{id}", dummy.id)),
                at_ms: at,
                payload: super::MuseToolPayload::ToolResult { status },
            });
        }
    }
    out
}

pub(crate) fn muse_events(
    session: &Session,
    cursor: &Cursor,
    projection: super::MuseProjection,
    events: &mut Vec<Event>,
) {
    let mut cursor = cursor.clone();
    if cursor.model.is_empty() {
        cursor.model = "不明".into();
    }
    for tool in projection.tools {
        let payload = match tool.payload {
            super::MuseToolPayload::Tool {
                name,
                category,
                inferred,
                nested,
                status,
            } => Payload::Tool {
                name,
                category,
                inferred,
                nested,
                status,
            },
            super::MuseToolPayload::ToolResult { status } => Payload::ToolResult { status },
        };
        push(session, &cursor, events, &tool.key, tool.at_ms, payload);
    }
}

pub(crate) fn provider_line(
    session: &mut Session,
    cursor: &mut Cursor,
    row: &Value,
    raw_id: &str,
    events: &mut Vec<Event>,
) {
    match session.kind {
        Kind::Muse => {
            let Some(id) = sodashitsu_protocol::agent_report::SessionId::parse(raw_id) else {
                return;
            };
            if crate::conversation::muse_matches(row, &id)
                && row["payload_type"] == "runtime.session.metadata"
                && row["payload"]["kind"] == "metadata"
            {
                if let Some(cwd) = row["payload"]["record"]["workspace_root"].as_str() {
                    safe_project(session, cwd);
                }
            }
            if crate::conversation::muse_matches(row, &id)
                && row["payload_type"] == "runtime.session"
                && row["payload"]["kind"] == "run"
            {
                if let (Some(kind @ ("started" | "terminal")), Some(raw), Some(at)) = (
                    row["payload"]["event"]["kind"].as_str(),
                    valid_id(row["id"].as_str()),
                    row["recorded_at"]
                        .as_i64()
                        .filter(|v| {
                            v.unsigned_abs() <= sodashitsu_protocol::agent_usage::MAX_TOKENS
                        })
                        .map(|v| v.div_euclid(1000)),
                ) {
                    session.first_observed_ms =
                        Some(session.first_observed_ms.map_or(at, |old| old.min(at)));
                    push(
                        session,
                        cursor,
                        events,
                        &format!("activity:{raw}"),
                        at,
                        Payload::Activity { name: kind.into() },
                    );
                }
            }
            if let Some(v) = crate::muse::numeric_row(row, &id) {
                cursor.model = v
                    .model
                    .map(|m| m.as_str().to_owned())
                    .unwrap_or_else(|| "不明".into());
                session.first_observed_ms = Some(
                    session
                        .first_observed_ms
                        .map_or(v.at_ms, |old| old.min(v.at_ms)),
                );
                push(
                    session,
                    cursor,
                    events,
                    &format!("usage:{}", v.id),
                    v.at_ms,
                    Payload::Response {
                        counts: Counts {
                            input: v.input - v.cache,
                            output: v.output,
                            cache_read: v.cache,
                            cache_write: 0,
                        },
                        explicit_codex: false,
                    },
                );
            }
        }
        Kind::Agy => {
            if let Some(m) = crate::model(row.get("model")) {
                cursor.model = m.as_str().to_owned();
            }
            if let Some(cwd) = row["cwd"].as_str() {
                safe_project(session, cwd);
            }
            if let (Some(kind @ ("USER_INPUT" | "PLANNER_RESPONSE")), Some(at)) =
                (row["type"].as_str(), crate::timestamp(&row["created_at"]))
            {
                if let Some(raw) =
                    valid_id(row["id"].as_str().or_else(|| row["created_at"].as_str()))
                {
                    session.first_observed_ms =
                        Some(session.first_observed_ms.map_or(at, |old| old.min(at)));
                    push(
                        session,
                        cursor,
                        events,
                        &format!("activity:{kind}:{raw}"),
                        at,
                        Payload::Activity { name: kind.into() },
                    );
                }
            }
            if let Some(v) = crate::agy::numeric_row(row) {
                if let Some(m) = v.model {
                    cursor.model = m.as_str().to_owned();
                }
                session.first_observed_ms = Some(
                    session
                        .first_observed_ms
                        .map_or(v.at_ms, |old| old.min(v.at_ms)),
                );
                push(
                    session,
                    cursor,
                    events,
                    &format!("usage:{}:{}", v.step, v.created),
                    v.at_ms,
                    Payload::Response {
                        counts: Counts {
                            input: v.input,
                            output: v.output,
                            cache_read: v.cache,
                            cache_write: 0,
                        },
                        explicit_codex: false,
                    },
                );
            }
            if row["type"] == "PLANNER_RESPONSE" && row["status"] == "DONE" {
                if let (Some(step), Some(at), Some(calls)) = (
                    row["step_index"]
                        .as_u64()
                        .filter(|n| *n <= sodashitsu_protocol::agent_usage::MAX_TOKENS),
                    crate::timestamp(&row["created_at"]),
                    row["tool_calls"].as_array(),
                ) {
                    for (index, item) in calls.iter().take(64).enumerate() {
                        if let Some(name) = item["name"].as_str() {
                            tool(
                                session,
                                cursor,
                                events,
                                &format!("step:{step}:{index}"),
                                name,
                                &item["args"],
                                at,
                            );
                        }
                    }
                }
            }
        }
        _ => line(session, cursor, row, events),
    }
}

pub(crate) fn line(
    session: &mut Session,
    cursor: &mut Cursor,
    row: &Value,
    events: &mut Vec<Event>,
) {
    let kind = session.kind;
    let p = &row["payload"];
    if matches!(kind, Kind::Codex)
        && (row["type"] == "session_meta" || row["type"] == "turn_context")
    {
        if let Some(at) = time(row, false) {
            session.first_observed_ms =
                Some(session.first_observed_ms.map_or(at, |old| old.min(at)));
        }
    }
    if matches!(kind, Kind::Codex) && row["type"] == "session_meta" {
        if let Some(cwd) = p["cwd"].as_str() {
            safe_project(session, cwd);
        }
        let parent = p["source"]["subagent"]["thread_spawn"]["parent_thread_id"]
            .as_str()
            .or_else(|| p["parent_thread_id"].as_str());
        if let Some(parent) =
            parent.filter(|p| sodashitsu_protocol::agent_report::SessionId::parse(p).is_some())
        {
            session.parent = Some(session_key(kind, &session.account, parent));
            session.role = Role::Sub;
        } else if p["thread_source"] == "subagent" || p["source"]["subagent"].is_object() {
            session.role = Role::Sub;
        } else if p["source"] == "cli"
            || p["thread_source"] == "cli"
            || p["thread_source"] == "user"
        {
            session.role = Role::Main;
        }
        return;
    }
    if matches!(kind, Kind::Codex) && row["type"] == "turn_context" {
        if let Some(m) = model(&p["model"]) {
            cursor.model = m;
        }
        return;
    }
    if matches!(kind, Kind::Claude) && row["isSidechain"] == true && session.role != Role::Sub {
        return;
    }
    if matches!(kind, Kind::Claude) {
        if let Some(cwd) = row["cwd"].as_str() {
            safe_project(session, cwd);
        }
    }
    let Some(at) = time(row, matches!(kind, Kind::Copilot)) else {
        cursor.invalid += 1;
        return;
    };
    session.first_observed_ms = Some(session.first_observed_ms.map_or(at, |old| old.min(at)));
    match kind {
        Kind::Claude => {
            let m = &row["message"];
            if row["type"] == "assistant" {
                if m["model"] == "<synthetic>" {
                    return;
                }
                if let Some(m) = model(&m["model"]) {
                    cursor.model = m;
                }
                let u = &m["usage"];
                if let (Some(id), Some(input), Some(output), Some(cache_read), Some(cache_write)) = (
                    valid_id(m["id"].as_str()),
                    number(u.get("input_tokens")),
                    number(u.get("output_tokens")),
                    optional(u.get("cache_read_input_tokens")),
                    optional(u.get("cache_creation_input_tokens")),
                ) {
                    push(
                        session,
                        cursor,
                        events,
                        &format!("usage:{id}"),
                        at,
                        Payload::Response {
                            counts: Counts {
                                input,
                                output,
                                cache_read,
                                cache_write,
                            },
                            explicit_codex: false,
                        },
                    );
                }
            }
            if let Some(parts) = m["content"].as_array() {
                for part in parts {
                    match part["type"].as_str() {
                        Some("tool_use") => {
                            if let (Some(id), Some(name)) =
                                (valid_id(part["id"].as_str()), part["name"].as_str())
                            {
                                tool(session, cursor, events, id, name, &part["input"], at);
                            }
                        }
                        Some("tool_result") => {
                            if let Some(id) = valid_id(part["tool_use_id"].as_str()) {
                                let status = if part["is_error"] == true {
                                    Status::Failed
                                } else {
                                    Status::Success
                                };
                                push(
                                    session,
                                    cursor,
                                    events,
                                    &format!("tool:{id}"),
                                    at,
                                    Payload::ToolResult { status },
                                );
                            }
                        }
                        _ => (),
                    }
                }
            }
        }
        Kind::Copilot => {
            let data = &row["data"];
            match row["type"].as_str() {
                Some("session.usage_record") => {
                    let u = &data["usage"];
                    if let (
                        Some(id),
                        Some(input),
                        Some(output),
                        Some(cache_read),
                        Some(cache_write),
                    ) = (
                        valid_id(row["id"].as_str()),
                        number(u.get("inputTokens")),
                        number(u.get("outputTokens")),
                        optional(u.get("cacheReadTokens")),
                        optional(u.get("cacheWriteTokens")),
                    ) {
                        if let Some(input) = input
                            .checked_sub(cache_read)
                            .and_then(|n| n.checked_sub(cache_write))
                        {
                            if let Some(m) = model(&u["model"]) {
                                cursor.model = m;
                            }
                            push(
                                session,
                                cursor,
                                events,
                                &format!("usage:{id}"),
                                at,
                                Payload::Response {
                                    counts: Counts {
                                        input,
                                        output,
                                        cache_read,
                                        cache_write,
                                    },
                                    explicit_codex: false,
                                },
                            );
                        } else {
                            cursor.invalid += 1;
                        }
                    } else {
                        cursor.invalid += 1;
                    }
                }
                Some("tool.execution_start") => {
                    if let (Some(id), Some(name)) = (
                        valid_id(data["toolCallId"].as_str()),
                        data["toolName"].as_str(),
                    ) {
                        tool(session, cursor, events, id, name, &data["arguments"], at);
                    }
                }
                Some("tool.execution_complete") => {
                    if let Some(id) = valid_id(data["toolCallId"].as_str()) {
                        let status = match data["success"].as_bool() {
                            Some(true) => Status::Success,
                            Some(false) => Status::Failed,
                            None => Status::Unknown,
                        };
                        push(
                            session,
                            cursor,
                            events,
                            &format!("tool:{id}"),
                            at,
                            Payload::ToolResult { status },
                        );
                    }
                }
                Some(name @ ("session.start" | "session.idle" | "user.message")) => {
                    if let Some(id) = valid_id(row["id"].as_str()) {
                        push(
                            session,
                            cursor,
                            events,
                            &format!("activity:{id}"),
                            at,
                            Payload::Activity { name: name.into() },
                        );
                    }
                }
                _ => (),
            }
        }
        Kind::Codex => codex(session, cursor, row, events, at),
        Kind::Muse | Kind::Agy => unreachable!("provider_line handles these providers"),
    }
}
fn codex(session: &Session, cursor: &mut Cursor, row: &Value, events: &mut Vec<Event>, at: i64) {
    let p = &row["payload"];
    if row["type"] == "token_usage_record" {
        let u = &p["usage"];
        if let (Some(id), Some(input), Some(output), Some(cache_read), Some(cache_write)) = (
            valid_id(p["response_id"].as_str()),
            number(u.get("input_tokens")),
            number(u.get("output_tokens")),
            optional(u.get("cached_input_tokens")),
            optional(u.get("cache_write_input_tokens")),
        ) {
            if let Some(input) = input
                .checked_sub(cache_read)
                .and_then(|n| n.checked_sub(cache_write))
            {
                push(
                    session,
                    cursor,
                    events,
                    &format!("usage:{id}"),
                    at,
                    Payload::Response {
                        counts: Counts {
                            input,
                            output,
                            cache_read,
                            cache_write,
                        },
                        explicit_codex: true,
                    },
                );
            } else {
                cursor.invalid += 1;
            }
        } else {
            cursor.invalid += 1;
        }
    }
    if row["type"] == "event_msg" && p["type"] == "token_count" {
        if p["info"].is_null() || p["info"]["total_token_usage"].is_null() {
            return;
        }
        let u = &p["info"]["total_token_usage"];
        if let (Some(input), Some(output), Some(cache_read)) = (
            number(u.get("input_tokens")),
            number(u.get("output_tokens")),
            optional(u.get("cached_input_tokens")),
        ) {
            let current = Sample {
                at_ms: at,
                input,
                output,
                cache_read,
            };
            if let Some(old) = cursor.previous {
                if at >= old.at_ms {
                    if let (Some(i), Some(o), Some(r)) = (
                        input.checked_sub(old.input),
                        output.checked_sub(old.output),
                        cache_read.checked_sub(old.cache_read),
                    ) {
                        if let Some(plain) = i.checked_sub(r) {
                            if i > 0 || o > 0 {
                                push(
                                    session,
                                    cursor,
                                    events,
                                    &format!("cumulative:{at}:{input}:{output}"),
                                    at,
                                    Payload::Cumulative {
                                        counts: Counts {
                                            input: plain,
                                            output: o,
                                            cache_read: r,
                                            cache_write: 0,
                                        },
                                        start_ms: old.at_ms,
                                    },
                                );
                            }
                        } else {
                            cursor.invalid += 1;
                        }
                    } else {
                        cursor.invalid += 1;
                    }
                } else {
                    cursor.invalid += 1;
                }
            }
            cursor.previous = Some(current);
        } else {
            cursor.invalid += 1;
        }
    }
    if row["type"] == "event_msg" {
        if let Some(name) = p["type"].as_str().filter(|s| {
            [
                "task_started",
                "task_complete",
                "turn_aborted",
                "task_failed",
            ]
            .contains(s)
        }) {
            let id = p["turn_id"]
                .as_str()
                .map(str::to_owned)
                .unwrap_or_else(|| at.to_string());
            push(
                session,
                cursor,
                events,
                &format!("activity:{name}:{id}"),
                at,
                Payload::Activity { name: name.into() },
            );
        }
    }
    if row["type"] == "response_item" {
        if let Some(id) = valid_id(p["call_id"].as_str()) {
            match p["type"].as_str() {
                Some("function_call" | "custom_tool_call") => {
                    if let Some(name) = p["name"].as_str() {
                        let raw = p
                            .get("arguments")
                            .or_else(|| p.get("input"))
                            .unwrap_or(&Value::Null);
                        let parsed = raw
                            .as_str()
                            .and_then(|s| serde_json::from_str::<Value>(s).ok());
                        tool(
                            session,
                            cursor,
                            events,
                            id,
                            name,
                            parsed.as_ref().unwrap_or(raw),
                            at,
                        );
                    }
                }
                Some("function_call_output" | "custom_tool_call_output") => {
                    let raw = &p["output"];
                    let parsed = raw
                        .as_str()
                        .and_then(|s| serde_json::from_str::<Value>(s).ok());
                    let value = parsed.as_ref().unwrap_or(raw);
                    let code = value
                        .get("exit_code")
                        .or_else(|| value.get("metadata").and_then(|v| v.get("exit_code")))
                        .and_then(Value::as_i64);
                    let status = if code == Some(0) {
                        Status::Success
                    } else if code.is_some() || value["isError"] == true {
                        Status::Failed
                    } else {
                        Status::Unknown
                    };
                    push(
                        session,
                        cursor,
                        events,
                        &format!("tool:{id}"),
                        at,
                        Payload::ToolResult { status },
                    );
                }
                _ => (),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    pub(super) fn fixture(kind: Kind) -> (Session, Cursor) {
        let session = Session {
            id: "hashed".into(),
            label: "12345678".into(),
            first_observed_ms: None,
            kind,
            account: "account".into(),
            account_label: "config".into(),
            project: "project".into(),
            project_label: "project".into(),
            role: Role::Main,
            parent: None,
        };
        let cursor = Cursor {
            file_key: "file".into(),
            session: "hashed".into(),
            device: 1,
            inode: 1,
            size: 0,
            mtime_sec: 0,
            mtime_nsec: 0,
            ctime_sec: 0,
            ctime_nsec: 0,
            offset: 0,
            head_hash: String::new(),
            header_hash: String::new(),
            checkpoint_hash: String::new(),
            skipping: false,
            model: "不明".into(),
            previous: Some(Sample {
                at_ms: 0,
                input: 0,
                output: 0,
                cache_read: 0,
            }),
            invalid: 0,
            oversized: 0,
            muse_hint: false,
            muse_offset: None,
            muse_attempt_ms: None,
            muse_limited: false,
        };
        (session, cursor)
    }
    #[test]
    fn codex_metadata_and_turn_context_contribute_only_valid_times() {
        let (mut session, mut cursor) = fixture(Kind::Codex);
        let mut events = Vec::new();
        line(
            &mut session,
            &mut cursor,
            &json!({"type":"session_meta","timestamp":"2021-01-01T00:00:00Z","payload":{}}),
            &mut events,
        );
        line(
            &mut session,
            &mut cursor,
            &json!({"type":"turn_context","timestamp":"2020-01-01T00:00:00Z","payload":{}}),
            &mut events,
        );
        line(
            &mut session,
            &mut cursor,
            &json!({"type":"turn_context","timestamp":"invalid","payload":{}}),
            &mut events,
        );
        assert_eq!(
            session.first_observed_ms,
            Some(
                "2020-01-01T00:00:00Z"
                    .parse::<jiff::Timestamp>()
                    .unwrap()
                    .as_millisecond()
            )
        );
        assert_eq!(cursor.invalid, 0);
        assert!(events.is_empty());
    }
    #[test]
    fn copilot_rejects_overlapping_cache_and_projects_no_input_text() {
        let (mut session, mut cursor) = fixture(Kind::Copilot);
        let mut events = Vec::new();
        let row = json!({"id":"a","timestamp":"2026-01-01T00:00:00Z","type":"session.usage_record","data":{"usage":{"inputTokens":100,"outputTokens":20,"cacheReadTokens":40,"cacheWriteTokens":10}}});
        line(&mut session, &mut cursor, &row, &mut events);
        assert!(matches!(
            &events[0].payload,
            Payload::Response {
                counts: Counts {
                    input: 50,
                    output: 20,
                    cache_read: 40,
                    cache_write: 10
                },
                ..
            }
        ));
        let bad = json!({"id":"b","timestamp":"2026-01-01T00:00:00Z","type":"session.usage_record","data":{"usage":{"inputTokens":3,"outputTokens":1,"cacheReadTokens":4}}});
        line(&mut session, &mut cursor, &bad, &mut events);
        assert_eq!(events.len(), 1);
        assert_eq!(cursor.invalid, 1);
        let tool_row = json!({"id":"tool","timestamp":"2026-01-01T00:00:00Z","type":"tool.execution_start","data":{"toolCallId":"call","toolName":"bash","arguments":{"command":"secret text"}}});
        line(&mut session, &mut cursor, &tool_row, &mut events);
        assert!(
            !serde_json::to_string(&events)
                .unwrap()
                .contains("secret text")
        );
    }
    #[test]
    fn codex_response_and_cumulative_are_distinct() {
        let (mut session, mut cursor) = fixture(Kind::Codex);
        let mut events = Vec::new();
        line(
            &mut session,
            &mut cursor,
            &json!({"type":"token_usage_record","timestamp":"2026-01-01T00:00:00Z","payload":{"response_id":"r","usage":{"input_tokens":100,"output_tokens":20,"cached_input_tokens":50}}}),
            &mut events,
        );
        line(
            &mut session,
            &mut cursor,
            &json!({"type":"event_msg","timestamp":"2026-01-01T00:00:01Z","payload":{"type":"token_count","info":{"total_token_usage":{"input_tokens":100,"output_tokens":20,"cached_input_tokens":50,"cache_write_input_tokens":19}}}}),
            &mut events,
        );
        assert_eq!(events.len(), 2);
        assert!(matches!(
            &events[0].payload,
            Payload::Response {
                explicit_codex: true,
                ..
            }
        ));
        assert!(matches!(
            &events[1].payload,
            Payload::Cumulative {
                start_ms: 0,
                counts: Counts {
                    input: 50,
                    output: 20,
                    cache_read: 50,
                    cache_write: 0
                }
            }
        ));
    }
}

#[cfg(test)]
mod provider_projection_tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn muse_tool_reply_is_scoped_bounded_and_sanitized() {
        let id = sodashitsu_protocol::agent_report::MuseSessionId::parse(
            "01991b28-c400-7000-8000-000000000001",
        )
        .unwrap();
        let item = json!({"kind":"toolCall","itemId":"call-1","tool":"Bash","args":"{\"command\":\"PRIVATE_COMMAND\"}","recordedAt":"2026-01-01T00:00:00Z","status":"completed"});
        let mut reply =
            json!({"session":{"sessionId":id.as_str()},"history":{"mode":"inline","items":[item]}});
        let value = muse_projection(&id, &reply);
        assert!(!value.limited);
        assert_eq!(value.tools.len(), 2);
        assert_eq!(value.tools[0].key, value.tools[1].key);
        assert!(matches!(
            &value.tools[0].payload,
            super::super::MuseToolPayload::Tool { .. }
        ));
        assert!(matches!(
            &value.tools[1].payload,
            super::super::MuseToolPayload::ToolResult {
                status: Status::Success
            }
        ));
        if let super::super::MuseToolPayload::Tool { name, category, .. } = &value.tools[0].payload
        {
            assert!(!name.contains("PRIVATE_COMMAND"));
            assert!(!category.contains("PRIVATE_COMMAND"));
        } else {
            panic!("missing tool")
        }
        reply["session"]["sessionId"] = json!("01991b28-c400-7000-8000-000000000002");
        let wrong = muse_projection(&id, &reply);
        assert!(wrong.limited);
        assert!(wrong.tools.is_empty());
        reply["session"]["sessionId"] = json!(id.as_str());
        let items = reply["history"]["items"].as_array_mut().unwrap();
        let first = items[0].clone();
        items.resize(501, first);
        let capped = muse_projection(&id, &reply);
        assert!(capped.limited);
        assert!(capped.tools.len() <= 1000);
    }
    #[test]
    fn agy_tools_are_independent_of_numeric_fields_and_keep_original_index() {
        let mut cursor = super::tests::fixture(Kind::Agy).1;
        let mut session = super::tests::fixture(Kind::Agy).0;
        let calls: Vec<Value> = (0..66)
            .map(|i| {
                if i == 1 {
                    json!({"args":{}})
                } else {
                    json!({"name":"Bash","args":{"command":"private"}})
                }
            })
            .collect();
        let row = json!({"type":"PLANNER_RESPONSE","status":"DONE","step_index":3,"created_at":"2026-01-01T00:00:00Z","tool_calls":calls});
        let mut events = Vec::new();
        provider_line(&mut session, &mut cursor, &row, "unused", &mut events);
        assert_eq!(
            events
                .iter()
                .filter(|v| matches!(&v.payload, Payload::Tool { .. }))
                .count(),
            63
        );
        assert!(
            !events
                .iter()
                .any(|v| matches!(&v.payload, Payload::Response { .. }))
        );
        assert!(
            events
                .iter()
                .any(|v| v.id == hash(&format!("{}:tool:step:3:2", session.id)))
        );
    }
}
