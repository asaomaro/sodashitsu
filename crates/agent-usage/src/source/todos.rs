//! Read bounded current todo snapshots from an already selected conversation.
use super::{Record, Search, Sources, copilot, expected_io_error, record_metadata_with_limit};
use crate::{MAX_LINE_BYTES, READ_BYTES, parse_line};
use serde_json::Value;
use sodashitsu_persist::{Error, Kind, Result, Stage, operation::Context};
use sodashitsu_protocol::{
    agent_conversation::FILE_BYTES,
    agent_report::{Engine, ReportedEngine, SessionId},
    session_tools::{TodoContent, TodoItem, TodoReason, TodoState, TodoStatus},
};
use std::path::Path;

const TASK_BYTES: usize = 64 * 1024;
const OUTPUT_BYTES: usize = 480 * 1024;

fn unavailable(reason: TodoReason, partial: bool) -> TodoContent {
    TodoContent {
        state: TodoState::Unavailable,
        partial,
        items: Vec::new(),
        reason: Some(reason),
    }
}
fn available(items: Vec<TodoItem>, partial: bool) -> TodoContent {
    TodoContent {
        state: TodoState::Available,
        partial,
        items,
        reason: None,
    }
}
fn bounded(s: &str, max: usize, partial: &mut bool) -> String {
    if s.len() <= max {
        return s.to_owned();
    }
    *partial = true;
    let mut end = max;
    while !s.is_char_boundary(end) {
        end -= 1;
    }
    s[..end].to_owned()
}
fn item_id(row: &Value, fallback: &str, partial: &mut bool) -> Option<String> {
    let id = match row.get("id") {
        Some(Value::String(s)) => s.clone(),
        Some(Value::Number(n)) => n.to_string(),
        None => fallback.to_owned(),
        _ => {
            *partial = true;
            return None;
        }
    };
    if id.is_empty() {
        *partial = true;
        return None;
    }
    Some(bounded(&id, 100, partial))
}
fn item(
    row: &Value,
    fallback: &str,
    description_allowed: bool,
    partial: &mut bool,
) -> Option<TodoItem> {
    let text = ["content", "step", "subject", "text", "title"]
        .iter()
        .find_map(|k| row.get(*k).and_then(Value::as_str));
    let status = match row.get("status").and_then(Value::as_str) {
        Some("pending") => TodoStatus::Pending,
        Some("in_progress" | "inProgress") => TodoStatus::InProgress,
        Some("completed") => TodoStatus::Completed,
        _ => {
            *partial = true;
            return None;
        }
    };
    let Some(text) = text else {
        *partial = true;
        return None;
    };
    let id = item_id(row, fallback, partial)?;
    let description = if description_allowed {
        match row.get("description") {
            Some(Value::String(s)) => Some(bounded(s, 4000, partial)),
            None => None,
            _ => {
                *partial = true;
                None
            }
        }
    } else {
        None
    };
    Some(TodoItem {
        id,
        text: bounded(text, 4000, partial),
        status,
        description,
    })
}
fn normalize(rows: &Value, partial: &mut bool) -> Option<Vec<TodoItem>> {
    let Some(rows) = rows.as_array() else {
        *partial = true;
        return None;
    };
    let mut items = Vec::new();
    if rows.len() > 500 {
        *partial = true;
    }
    for (i, row) in rows.iter().take(500).enumerate() {
        if let Some(item) = item(row, &i.to_string(), false, partial) {
            items.push(item);
        }
    }
    if !rows.is_empty() && items.is_empty() {
        return None;
    }
    Some(items)
}
// Provider snapshots retain the last row for each normalized ID, including an
// invalid replacement. Normalization and output limits remain shared.
fn provider_normalize(rows: &Value, partial: &mut bool) -> Option<Vec<TodoItem>> {
    let Some(rows) = rows.as_array() else {
        *partial = true;
        return None;
    };
    if rows.len() > 500 {
        *partial = true;
    }
    let mut slots: Vec<(String, Option<TodoItem>)> = Vec::new();
    for (i, row) in rows.iter().take(500).enumerate() {
        let fallback = i.to_string();
        let Some(id) = item_id(row, &fallback, partial) else {
            continue;
        };
        let value = item(row, &fallback, false, partial);
        if let Some(index) = slots.iter().position(|(previous, _)| *previous == id) {
            slots[index].1 = value;
        } else {
            slots.push((id, value));
        }
    }
    let result: Vec<TodoItem> = slots.into_iter().filter_map(|(_, item)| item).collect();
    if !rows.is_empty() && result.is_empty() {
        return None;
    }
    Some(result)
}

// Outer None means unrelated; Some(None) is a recognizable but invalid snapshot.
pub(super) fn snapshot(
    row: &Value,
    engine: ReportedEngine,
    session: &SessionId,
    partial: &mut bool,
) -> Option<Option<Vec<TodoItem>>> {
    match engine {
        ReportedEngine::Agy => {
            if row["type"] != "PLANNER_RESPONSE" {
                return None;
            }
            let tools = row.get("tool_calls")?.as_array()?;
            let mut found = None;
            for tool in tools {
                if !matches!(
                    tool["name"].as_str(),
                    Some("TodoWrite" | "write_todos" | "update_todo" | "update_plan")
                ) {
                    continue;
                }
                let args = match tool.get("args") {
                    Some(Value::String(s)) => serde_json::from_str::<Value>(s).ok(),
                    Some(value) => Some(value.clone()),
                    None => None,
                };
                found = Some(match args {
                    Some(args) => provider_normalize(
                        args.get("todos")
                            .filter(|v| !v.is_null())
                            .or_else(|| args.get("plan").filter(|v| !v.is_null()))
                            .or_else(|| args.get("items"))
                            .unwrap_or(&Value::Null),
                        partial,
                    ),
                    None => {
                        *partial = true;
                        None
                    }
                });
            }
            found
        }
        ReportedEngine::Muse => {
            if !crate::conversation::muse_matches(row, session) {
                return None;
            }
            let payload = &row["payload"];
            let event = if row["payload_type"] == "runtime.session" && payload["kind"] == "run" {
                &payload["event"]
            } else {
                return None;
            };
            if event["kind"] != "todo_snapshot_updated" {
                return None;
            }
            Some(provider_normalize(&event["items"], partial))
        }
        ReportedEngine::Core(Engine::Claude) => {
            if row.get("isSidechain").and_then(Value::as_bool) == Some(true) {
                return None;
            }
            let blocks = row.get("message")?.get("content")?.as_array()?;
            let mut found = None;
            for block in blocks {
                if block["type"] == "tool_use" && block["name"] == "TodoWrite" {
                    found = Some(normalize(&block["input"]["todos"], partial));
                }
            }
            found
        }
        ReportedEngine::Core(Engine::Codex) => {
            let p = &row["payload"];
            if row["type"] != "response_item"
                || p["type"] != "function_call"
                || !p["name"]
                    .as_str()
                    .is_some_and(|s| s == "update_plan" || s.ends_with(".update_plan"))
            {
                return None;
            }
            let args = p["arguments"]
                .as_str()
                .and_then(|s| serde_json::from_str::<Value>(s).ok());
            Some(match args {
                Some(args) => normalize(&args["plan"], partial),
                None => {
                    *partial = true;
                    None
                }
            })
        }
        ReportedEngine::Copilot => {
            if row.get("agentId").is_some_and(|v| !v.is_null())
                || row["type"] != "tool.execution_start"
            {
                return None;
            }
            let d = &row["data"];
            if !matches!(
                d["toolName"].as_str(),
                Some("TodoWrite" | "write_todos" | "update_todo" | "update_plan")
            ) {
                return None;
            }
            let args = if let Some(s) = d["arguments"].as_str() {
                serde_json::from_str::<Value>(s).ok()
            } else {
                Some(d["arguments"].clone())
            };
            Some(match args {
                Some(args) => normalize(
                    args.get("todos")
                        .or_else(|| args.get("plan"))
                        .or_else(|| args.get("items"))
                        .unwrap_or(&Value::Null),
                    partial,
                ),
                None => {
                    *partial = true;
                    None
                }
            })
        }
        ReportedEngine::Grok | ReportedEngine::Cursor => {
            if row["schema_version"] == 1 && row["payload_schema_version"] == 1 {
                let event = row["payload"]
                    .get("event")
                    .filter(|v| !v.is_null())
                    .or_else(|| row["payload"]["record"].get("fact"));
                if let Some(event) = event.filter(|e| e["kind"] == "todo_snapshot_updated") {
                    return Some(provider_normalize(&event["items"], partial));
                }
            }
            if row["type"] == "tool.execution_start" {
                let d = &row["data"];
                if matches!(
                    d["toolName"].as_str(),
                    Some("TodoWrite" | "write_todos" | "update_todo" | "update_plan")
                ) {
                    let args = match d.get("arguments") {
                        Some(Value::String(s)) => serde_json::from_str::<Value>(s).ok(),
                        Some(v) => Some(v.clone()),
                        None => None,
                    };
                    return Some(match args {
                        Some(args) => provider_normalize(
                            args.get("todos")
                                .filter(|v| !v.is_null())
                                .or_else(|| args.get("plan").filter(|v| !v.is_null()))
                                .or_else(|| args.get("items"))
                                .unwrap_or(&Value::Null),
                            partial,
                        ),
                        None => {
                            *partial = true;
                            None
                        }
                    });
                }
            } else if row["type"] == "PLANNER_RESPONSE" {
                if let Some(tools) = row.get("tool_calls").and_then(Value::as_array) {
                    let mut found = None;
                    for tool in tools {
                        if !matches!(
                            tool["name"].as_str(),
                            Some("TodoWrite" | "write_todos" | "update_todo" | "update_plan")
                        ) {
                            continue;
                        }
                        let args = match tool.get("args") {
                            Some(Value::String(s)) => serde_json::from_str::<Value>(s).ok(),
                            Some(v) => Some(v.clone()),
                            None => None,
                        };
                        found = Some(match args {
                            Some(args) => provider_normalize(
                                args.get("todos")
                                    .filter(|v| !v.is_null())
                                    .or_else(|| args.get("plan").filter(|v| !v.is_null()))
                                    .or_else(|| args.get("items"))
                                    .unwrap_or(&Value::Null),
                                partial,
                            ),
                            None => {
                                *partial = true;
                                None
                            }
                        });
                    }
                    if found.is_some() {
                        return found;
                    }
                }
            }
            if let Some(blocks) = row
                .get("message")
                .and_then(|m| m.get("content"))
                .and_then(Value::as_array)
            {
                let mut found = None;
                for block in blocks {
                    if block["type"] == "tool_use" && block["name"] == "TodoWrite" {
                        found = Some(provider_normalize(&block["input"]["todos"], partial));
                    }
                }
                if found.is_some() {
                    return found;
                }
            }
            let p = &row["payload"];
            if row["type"] == "response_item"
                && p["type"] == "function_call"
                && p["name"]
                    .as_str()
                    .is_some_and(|s| s == "update_plan" || s.ends_with(".update_plan"))
            {
                let args = p["arguments"]
                    .as_str()
                    .and_then(|s| serde_json::from_str::<Value>(s).ok());
                return Some(match args {
                    Some(args) => provider_normalize(&args["plan"], partial),
                    None => {
                        *partial = true;
                        None
                    }
                });
            }
            None
        }
    }
}
fn cap_output(items: &mut Vec<TodoItem>, partial: &mut bool) {
    let mut bytes = 0;
    items.retain(|item| {
        let size = serde_json::to_vec(item).map_or(OUTPUT_BYTES + 1, |s| s.len() + 1);
        if bytes + size > OUTPUT_BYTES {
            *partial = true;
            false
        } else {
            bytes += size;
            true
        }
    });
}

impl Sources {
    pub fn todos(
        &self,
        context: &Context,
        engine: ReportedEngine,
        session: &SessionId,
    ) -> Result<TodoContent> {
        let result = self.with_conversation_record(
            context,
            engine,
            session,
            FILE_BYTES,
            |search, record| {
                if engine == ReportedEngine::Copilot
                    && !copilot::matching_header_budgeted(context, search, &record.file, session)?
                {
                    if !record.still_named(context, search)? {
                        return Err(Error::new(Kind::IdentityChanged, Stage::Read));
                    }
                    return Ok(unavailable(TodoReason::Unreadable, search.partial));
                }
                let size = record.file.metadata().len;
                let budget = READ_BYTES - search.bytes;
                let len = (size as usize).min(budget);
                let offset = size - len as u64;
                let Some(bytes) = search.window(context, &record.file, offset, len)? else {
                    if !record.still_named(context, search)? {
                        return Err(Error::new(Kind::IdentityChanged, Stage::Read));
                    }
                    return Ok(unavailable(TodoReason::Limited, true));
                };
                let mut partial = offset != 0;
                let mut start = 0;
                if offset != 0 {
                    // Conservatively discard the first potentially cut line; no extra unbudgeted read.
                    start = bytes
                        .iter()
                        .position(|b| *b == b'\n')
                        .map_or(bytes.len(), |i| i + 1);
                }
                let complete = bytes.iter().rposition(|b| *b == b'\n').map_or(0, |i| i + 1);
                if complete != bytes.len() {
                    partial = true;
                }
                let mut found = None;
                if start < complete {
                    for line in bytes[start..complete]
                        .split(|b| *b == b'\n')
                        .rev()
                        .filter(|l| !l.is_empty())
                    {
                        context.ensure_live()?;
                        if line.len() > MAX_LINE_BYTES {
                            partial = true;
                            continue;
                        }
                        let Some(row) = parse_line(line) else {
                            partial = true;
                            continue;
                        };
                        if let Some(snapshot) = snapshot(&row, engine, session, &mut partial) {
                            found = Some(snapshot);
                            break;
                        }
                    }
                }
                let mut tasks_unreadable = false;
                if engine == ReportedEngine::Core(Engine::Claude) {
                    match tasks(context, search, &record, session, &mut partial)? {
                        TaskRead::Absent => {}
                        TaskRead::Items(items) => found = Some(Some(items)),
                        TaskRead::Unreadable => tasks_unreadable = true,
                    }
                }
                if !record.still_named(context, search)? {
                    return Err(Error::new(Kind::IdentityChanged, Stage::Read));
                }
                if tasks_unreadable {
                    return Ok(unavailable(TodoReason::Unreadable, true));
                }
                let mut result = match found {
                    Some(Some(items)) => available(items, partial),
                    Some(None) => unavailable(TodoReason::Limited, true),
                    None if offset != 0 || partial || search.partial => {
                        unavailable(TodoReason::Limited, true)
                    }
                    None if matches!(
                        engine,
                        ReportedEngine::Copilot
                            | ReportedEngine::Agy
                            | ReportedEngine::Muse
                            | ReportedEngine::Grok
                            | ReportedEngine::Cursor
                    ) =>
                    {
                        unavailable(TodoReason::Unsupported, false)
                    }
                    None => available(Vec::new(), false),
                };
                cap_output(&mut result.items, &mut result.partial);
                Ok(result)
            },
        );
        match result {
            Ok((Some(mut content), partial)) => {
                content.partial |= partial;
                Ok(content)
            }
            Ok((None, true)) => Ok(unavailable(TodoReason::Unreadable, true)),
            Ok((None, false)) => Ok(unavailable(TodoReason::NoRecord, false)),
            Err(error)
                if expected_io_error(error)
                    && !matches!(error.kind, Kind::IdentityChanged | Kind::ParentChanged) =>
            {
                Ok(unavailable(TodoReason::Unreadable, true))
            }
            Err(error) => Err(error),
        }
    }
}

enum TaskRead {
    Absent,
    Items(Vec<TodoItem>),
    Unreadable,
}

fn tasks(
    context: &Context,
    search: &mut Search,
    record: &Record<'_, '_>,
    session: &SessionId,
    partial: &mut bool,
) -> Result<TaskRead> {
    let Some(config) = record.parent.path().parent().and_then(Path::parent) else {
        *partial = true;
        return Ok(TaskRead::Unreadable);
    };
    let Some(root) = search.root(context, config)? else {
        return Ok(if search.partial {
            TaskRead::Unreadable
        } else {
            TaskRead::Absent
        });
    };
    let Some(tasks) = search.child(context, &root, Path::new("tasks"))? else {
        return Ok(if search.partial {
            TaskRead::Unreadable
        } else {
            TaskRead::Absent
        });
    };
    let Some(dir) = search.child(context, &tasks, Path::new(session.as_str()))? else {
        return Ok(if search.partial {
            TaskRead::Unreadable
        } else {
            TaskRead::Absent
        });
    };
    let names = search.names(context, &dir)?;
    let mut count = 0usize;
    let mut total = 0usize;
    let mut items = Vec::new();
    for name in names {
        let Some(name_str) = name.to_str() else {
            continue;
        };
        let Some(stem) = name_str.strip_suffix(".json") else {
            continue;
        };
        if stem.is_empty()
            || !stem
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
        {
            continue;
        }
        count += 1;
        if count > 500 {
            *partial = true;
            break;
        }
        let path = Path::new(&name);
        let Some(meta) =
            record_metadata_with_limit(context, search, &dir, path, TASK_BYTES as u64)?
        else {
            *partial = true;
            continue;
        };
        let length = meta.len as usize;
        if total + length > READ_BYTES {
            *partial = true;
            break;
        }
        total += length;
        let Some(file) = Record::open_with_limit(context, search, &dir, path, meta, TASK_BYTES)?
        else {
            *partial = true;
            continue;
        };
        let data = match file.file.read_window_stable(context, 0, length) {
            Ok(data) => data,
            Err(error) if expected_io_error(error) => {
                *partial = true;
                continue;
            }
            Err(error) => return Err(error),
        };
        if !file.still_named(context, search)? {
            *partial = true;
            continue;
        }
        match parse_line(&data).and_then(|row| item(&row, stem, true, partial)) {
            Some(value) => items.push(value),
            None => *partial = true,
        }
    }
    dir.verify_current(context)?;
    tasks.verify_current(context)?;
    root.verify_current(context)?;
    if count == 0 {
        Ok(if search.partial {
            TaskRead::Unreadable
        } else {
            TaskRead::Absent
        })
    } else if items.is_empty() {
        *partial = true;
        Ok(TaskRead::Unreadable)
    } else {
        Ok(TaskRead::Items(items))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn provider_duplicate_invalid_latest_does_not_restore_prior_value() {
        let session = ReportedEngine::Muse
            .parse_session("01991b28-c400-7000-8000-000000000001")
            .unwrap();
        let rows = json!([
            {"id":"x","text":"obsolete","status":"pending"},
            {"id":"keep","text":"current","status":"inProgress"},
            {"id":"x","text":"invalid latest","status":"unknown"}
        ]);
        let agy = json!({"type":"PLANNER_RESPONSE","tool_calls":[{"name":"TodoWrite","args":{"todos":rows}}]});
        let muse = json!({"schema_version":1,"payload_schema_version":1,"stream":{"kind":"session","id":session.as_str()},"payload_type":"runtime.session","payload":{"kind":"run","event":{"kind":"todo_snapshot_updated","items":rows}}});
        for (row, engine) in [(agy, ReportedEngine::Agy), (muse, ReportedEngine::Muse)] {
            let mut partial = false;
            let items = snapshot(&row, engine, &session, &mut partial)
                .unwrap()
                .unwrap();
            assert!(partial);
            assert_eq!(items.len(), 1);
            assert_eq!(items[0].text, "current");
        }
        let all_bad = json!([{"id":"x","text":"old","status":"pending"},{"id":"x","text":"bad","status":"invalid"}]);
        let mut partial = false;
        assert!(provider_normalize(&all_bad, &mut partial).is_none());
        assert!(partial);
        // Numeric/string IDs and different long IDs can normalize to the same ID.
        for (first, last) in [
            (json!(7), json!("7")),
            (
                json!("a".repeat(100) + "first"),
                json!("a".repeat(100) + "last"),
            ),
        ] {
            let rows = json!([{"id":first,"text":"old","status":"pending"}, {"id":last,"text":"bad","status":"invalid"}]);
            let mut partial = false;
            assert!(provider_normalize(&rows, &mut partial).is_none());
            assert!(partial);
        }
    }

    #[test]
    fn recognizes_current_snapshots_and_empty() {
        let mut partial = false;
        let claude = json!({"message":{"content":[{"type":"tool_use","name":"TodoWrite","input":{"todos":[]}}]}});
        assert!(
            snapshot(
                &claude,
                ReportedEngine::Core(Engine::Claude),
                &SessionId::parse("session").unwrap(),
                &mut partial
            )
            .unwrap()
            .unwrap()
            .is_empty()
        );
        let codex = json!({"type":"response_item","payload":{"type":"function_call","name":"update_plan","arguments":"{\"plan\":[{\"step\":\"check\",\"status\":\"completed\"}]}"}});
        assert_eq!(
            snapshot(
                &codex,
                ReportedEngine::Core(Engine::Codex),
                &SessionId::parse("session").unwrap(),
                &mut partial
            )
            .unwrap()
            .unwrap()[0]
                .text,
            "check"
        );
        let copilot = json!({"type":"tool.execution_start","data":{"toolName":"write_todos","arguments":{"items":[{"text":"work","status":"pending"}]}}});
        assert_eq!(
            snapshot(
                &copilot,
                ReportedEngine::Copilot,
                &SessionId::parse("session").unwrap(),
                &mut partial
            )
            .unwrap()
            .unwrap()[0]
                .text,
            "work"
        );
        assert!(!partial);
    }
    #[test]
    fn ignores_children_and_marks_invalid_snapshot() {
        let mut partial = false;
        let child = json!({"agentId":"child","type":"tool.execution_start","data":{"toolName":"write_todos","arguments":{"items":[]}}});
        assert!(
            snapshot(
                &child,
                ReportedEngine::Copilot,
                &SessionId::parse("session").unwrap(),
                &mut partial
            )
            .is_none()
        );
        let child = json!({"isSidechain":true,"message":{"content":[{"type":"tool_use","name":"TodoWrite","input":{"todos":[]}}]}});
        assert!(
            snapshot(
                &child,
                ReportedEngine::Core(Engine::Claude),
                &SessionId::parse("session").unwrap(),
                &mut partial
            )
            .is_none()
        );
        assert!(normalize(&json!([{"content":"bad","status":"unknown"}]), &mut partial).is_none());
        assert!(partial);
    }

    #[test]
    fn provider_todos_scope_snapshot_and_invalid_newer() {
        let session = SessionId::parse("0191d3b6-9a39-7c48-8d9a-5f15a3d2ac00").unwrap();
        let mut partial = false;
        let agy = json!({"type":"PLANNER_RESPONSE","tool_calls":[{"name":"TodoWrite","args":{"todos":[{"id":"x","text":"old","status":"pending"},{"id":"x","text":"new","status":"inProgress"}]}}]});
        let items = snapshot(&agy, ReportedEngine::Agy, &session, &mut partial)
            .unwrap()
            .unwrap();
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].text, "new");
        let mut bad = agy.clone();
        bad["tool_calls"][0]["args"] = json!("{bad}");
        assert!(
            snapshot(&bad, ReportedEngine::Agy, &session, &mut partial)
                .unwrap()
                .is_none()
        );
        assert!(partial);
        let mut muse = json!({"schema_version":1,"payload_schema_version":1,"stream":{"kind":"session","id":session.as_str()},"payload_type":"runtime.session","payload":{"kind":"run","event":{"kind":"todo_snapshot_updated","items":[]}}});
        assert!(
            snapshot(&muse, ReportedEngine::Muse, &session, &mut partial)
                .unwrap()
                .unwrap()
                .is_empty()
        );
        muse["stream"]["id"] = json!("other");
        assert!(snapshot(&muse, ReportedEngine::Muse, &session, &mut partial).is_none());
        muse["stream"]["id"] = json!(session.as_str());
        muse["schema_version"] = json!(2);
        assert!(snapshot(&muse, ReportedEngine::Muse, &session, &mut partial).is_none());
    }

    #[test]
    fn description_is_only_used_for_standard_tasks_and_output_is_bounded() {
        let row = json!({"content":"work","status":"pending","description":"detail"});
        let mut partial = false;
        assert!(
            normalize(&json!([row.clone()]), &mut partial).unwrap()[0]
                .description
                .is_none()
        );
        assert_eq!(
            item(&row, "1", true, &mut partial)
                .unwrap()
                .description
                .as_deref(),
            Some("detail")
        );
        let mut items: Vec<_> = (0..500)
            .map(|i| TodoItem {
                id: i.to_string(),
                text: "x".repeat(4000),
                status: TodoStatus::Pending,
                description: None,
            })
            .collect();
        cap_output(&mut items, &mut partial);
        assert!(partial);
        assert!(!items.is_empty() && items.len() < 500);
        assert!(serde_json::to_vec(&items).unwrap().len() <= OUTPUT_BYTES);
    }
}

#[cfg(test)]
mod file_tests {
    use super::*;
    use crate::source::tests::{Temporary, run};
    use serde_json::json;
    use std::{fs, os::unix::fs::symlink};

    #[tokio::test]
    async fn latest_explicit_invalid_snapshot_never_restores_an_older_list() {
        let home = Temporary::new();
        let project = home.0.join(".claude/projects/example");
        fs::create_dir_all(&project).unwrap();
        let block =
            |todos: Value| json!({"type":"tool_use","name":"TodoWrite","input":{"todos":todos}});
        let old = block(json!([{"content":"old","status":"pending"}]));
        let invalid = block(json!([{"content":"bad","status":"invalid"}]));
        let valid_subset =
            block(json!([{"content":"new","status":"completed"},{"status":"invalid"}]));
        let row = |blocks: Vec<Value>| json!({"message":{"content":blocks}}).to_string();
        fs::write(
            project.join("separate.jsonl"),
            format!(
                "{}\n{}\n",
                row(vec![old.clone()]),
                row(vec![invalid.clone()])
            ),
        )
        .unwrap();
        fs::write(
            project.join("same.jsonl"),
            format!("{}\n", row(vec![old.clone(), invalid])),
        )
        .unwrap();
        fs::write(
            project.join("subset.jsonl"),
            format!("{}\n{}\n", row(vec![old]), row(vec![valid_subset])),
        )
        .unwrap();
        let roots = Sources::new(Some(home.0.clone()), None, None);
        run(move |context| {
            for id in ["separate", "same"] {
                let result = roots.todos(
                    context,
                    Engine::Claude.into(),
                    &SessionId::parse(id).unwrap(),
                )?;
                assert_eq!(result.state, TodoState::Unavailable);
                assert_eq!(result.reason, Some(TodoReason::Limited));
                assert!(result.partial && result.items.is_empty());
            }
            let result = roots.todos(
                context,
                Engine::Claude.into(),
                &SessionId::parse("subset").unwrap(),
            )?;
            assert_eq!(result.state, TodoState::Available);
            assert!(result.partial);
            assert_eq!(result.items.len(), 1);
            assert_eq!(result.items[0].text, "new");
            Ok(())
        })
        .await;
    }

    #[tokio::test]
    async fn provider_records_use_latest_validated_snapshot_and_exact_muse_stream() {
        let home = Temporary::new();
        let agy_id = "11111111-1111-4111-8111-111111111111";
        let agy_dir = home
            .0
            .join(".gemini/antigravity-cli/brain")
            .join(agy_id)
            .join(".system_generated/logs");
        fs::create_dir_all(&agy_dir).unwrap();
        let agy_path = agy_dir.join("transcript.jsonl");
        let old = json!({"type":"PLANNER_RESPONSE","tool_calls":[{"name":"TodoWrite","args":{"todos":[{"text":"old","status":"pending"}]}}]});
        let invalid =
            json!({"type":"PLANNER_RESPONSE","tool_calls":[{"name":"update_plan","args":"{bad}"}]});
        fs::write(&agy_path, format!("{old}\n{invalid}\n")).unwrap();
        let muse_id = "01991b28-c400-7000-8000-000000000001";
        let date = "2025/09/05";
        let muse_dir = home
            .0
            .join(".local/share/muse/sessions")
            .join(date)
            .join(muse_id);
        fs::create_dir_all(&muse_dir).unwrap();
        let muse_path = muse_dir.join("session.jsonl");
        let muse = |stream: &str, items: Value| json!({"schema_version":1,"payload_schema_version":1,"stream":{"kind":"session","id":stream},"payload_type":"runtime.session","payload":{"kind":"run","event":{"kind":"todo_snapshot_updated","items":items}}});
        fs::write(
            &muse_path,
            format!(
                "{}\n{}\n",
                muse(muse_id, json!([])),
                muse("other", json!([{"text":"foreign","status":"pending"}]))
            ),
        )
        .unwrap();
        let roots = Sources::new(Some(home.0.clone()), None, None);
        run(move |context| {
            let agy = ReportedEngine::Agy.parse_session(agy_id).unwrap();
            let muse = ReportedEngine::Muse.parse_session(muse_id).unwrap();
            let invalid = roots.todos(context, ReportedEngine::Agy, &agy)?;
            assert_eq!(invalid.state, TodoState::Unavailable);
            assert_eq!(invalid.reason, Some(TodoReason::Limited));
            assert!(invalid.partial && invalid.items.is_empty());
            let empty = roots.todos(context, ReportedEngine::Muse, &muse)?;
            assert_eq!(empty.state, TodoState::Available);
            assert!(empty.items.is_empty());
            fs::write(&agy_path, "{}\n").unwrap();
            let absent = roots.todos(context, ReportedEngine::Agy, &agy)?;
            assert_eq!(absent.state, TodoState::Unavailable);
            assert_eq!(absent.reason, Some(TodoReason::Unsupported));
            Ok(())
        })
        .await;
    }

    #[tokio::test]
    async fn task_files_override_record_and_remain_unchanged() {
        let home = Temporary::new();
        let project = home.0.join(".claude/projects/example");
        let tasks = home.0.join(".claude/tasks/session");
        fs::create_dir_all(&project).unwrap();
        fs::create_dir_all(&tasks).unwrap();
        let log = format!(
            "{}\n",
            json!({"message":{"content":[{"type":"tool_use","name":"TodoWrite","input":{"todos":[{"content":"old","status":"pending"}]}}]}})
        );
        let record = project.join("session.jsonl");
        fs::write(&record, &log).unwrap();
        let task = tasks.join("1.json");
        let original =
            json!({"id":"1","subject":"current","description":"detail","status":"completed"})
                .to_string();
        fs::write(&task, &original).unwrap();
        symlink(&record, tasks.join("bad.json")).unwrap();
        let roots = Sources::new(Some(home.0.clone()), None, None);
        let result = run(move |context| {
            roots.todos(
                context,
                Engine::Claude.into(),
                &SessionId::parse("session").unwrap(),
            )
        })
        .await;
        assert_eq!(result.state, TodoState::Available);
        assert!(result.partial);
        assert_eq!(result.items.len(), 1);
        assert_eq!(result.items[0].text, "current");
        assert_eq!(fs::read_to_string(task).unwrap(), original);
        assert_eq!(fs::read_to_string(record).unwrap(), log);
    }

    #[tokio::test]
    async fn latest_empty_and_bad_newer_record() {
        let home = Temporary::new();
        let project = home.0.join(".claude/projects/example");
        fs::create_dir_all(&project).unwrap();
        let row = |todos: Value| {
            json!({"message":{"content":[{"type":"tool_use","name":"TodoWrite","input":{"todos":todos}}]}}).to_string()
        };
        fs::write(
            project.join("session.jsonl"),
            format!(
                "{}\n{}\n{{bad}}\n",
                row(json!([{"content":"old","status":"pending"}])),
                row(json!([]))
            ),
        )
        .unwrap();
        let roots = Sources::new(Some(home.0.clone()), None, None);
        let result = run(move |context| {
            roots.todos(
                context,
                Engine::Claude.into(),
                &SessionId::parse("session").unwrap(),
            )
        })
        .await;
        assert_eq!(result.state, TodoState::Available);
        assert!(result.partial);
        assert!(result.items.is_empty());
    }

    #[tokio::test]
    async fn replacement_after_open_cannot_publish_the_old_record() {
        let home = Temporary::new();
        let project = home.0.join(".claude/projects/example");
        fs::create_dir_all(&project).unwrap();
        let record = project.join("session.jsonl");
        fs::write(&record, format!("{}\n", json!({"message":{"content":[{"type":"tool_use","name":"TodoWrite","input":{"todos":[]}}]}}))).unwrap();
        let retired = project.join("retired.jsonl");
        let roots = Sources::new(Some(home.0.clone()), None, None);
        roots.after_conversation_open_for_test(move |_| {
            fs::rename(&record, &retired).unwrap();
            fs::write(&retired, "changed old record bytes").unwrap();
            fs::write(&record, "{}\n").unwrap();
        });
        let failed = run(move |context| {
            Ok(matches!(roots.todos(context, Engine::Claude.into(), &SessionId::parse("session").unwrap()), Err(error) if error.kind == Kind::IdentityChanged))
        }).await;
        assert!(failed);
    }

    #[tokio::test]
    async fn incomplete_window_is_limited_but_complete_empty_is_available() {
        let home = Temporary::new();
        let project = home.0.join(".claude/projects/example");
        fs::create_dir_all(&project).unwrap();
        // Complete, short JSON lines fill more than the shared window without a snapshot.
        let line = format!("{}\n", json!({"message":"x".repeat(1024)}));
        let count = READ_BYTES / line.len() + 2;
        fs::write(project.join("large.jsonl"), line.repeat(count)).unwrap();
        fs::write(project.join("empty.jsonl"), "{}\n").unwrap();
        let roots = Sources::new(Some(home.0.clone()), None, None);
        run(move |context| {
            let large = roots.todos(
                context,
                Engine::Claude.into(),
                &SessionId::parse("large").unwrap(),
            )?;
            assert_eq!(large.state, TodoState::Unavailable);
            assert_eq!(large.reason, Some(TodoReason::Limited));
            assert!(large.partial);
            let empty = roots.todos(
                context,
                Engine::Claude.into(),
                &SessionId::parse("empty").unwrap(),
            )?;
            assert_eq!(empty.state, TodoState::Available);
            assert!(!empty.partial);
            assert!(empty.items.is_empty());
            Ok(())
        })
        .await;
    }

    #[tokio::test]
    async fn grok_and_cursor_read_common_todo_snapshots_and_mark_absent_as_unsupported() {
        let home = Temporary::new();
        let grok_id = "11111111-1111-4111-8111-111111111111";
        let grok_empty_id = "22222222-2222-4222-8222-222222222222";
        let grok_none_id = "33333333-3333-4333-8333-333333333333";
        let cursor_id = "44444444-4444-4444-8444-444444444444";
        let cursor_invalid_id = "55555555-5555-4555-8555-555555555555";

        let grok_group = home.0.join(".grok/sessions/g1");
        fs::create_dir_all(grok_group.join(grok_id)).unwrap();
        fs::create_dir_all(grok_group.join(grok_empty_id)).unwrap();
        fs::create_dir_all(grok_group.join(grok_none_id)).unwrap();
        fs::write(
            grok_group.join(grok_id).join("chat_history.jsonl"),
            format!(
                "{}\n{}\n",
                json!({"type":"assistant","content":"working"}),
                json!({"message":{"content":[{"type":"tool_use","name":"TodoWrite","input":{"todos":[{"id":"1","content":"check grok","status":"inProgress"}]}}]}})
            ),
        )
        .unwrap();
        fs::write(
            grok_group.join(grok_empty_id).join("chat_history.jsonl"),
            format!(
                "{}\n",
                json!({"type":"response_item","payload":{"type":"function_call","name":"update_plan","arguments":"{\"plan\":[]}"}})
            ),
        )
        .unwrap();
        fs::write(
            grok_group.join(grok_none_id).join("chat_history.jsonl"),
            format!("{}\n", json!({"type":"user","content":"no todos here"})),
        )
        .unwrap();

        let cursor_group = home.0.join(".cursor/projects/p1/agent-transcripts");
        fs::create_dir_all(cursor_group.join(cursor_id)).unwrap();
        fs::create_dir_all(cursor_group.join(cursor_invalid_id)).unwrap();
        fs::write(
            cursor_group
                .join(cursor_id)
                .join(format!("{cursor_id}.jsonl")),
            format!(
                "{}\n",
                json!({"type":"tool.execution_start","data":{"toolName":"write_todos","arguments":{"todos":[{"id":"a","text":"cursor step","status":"completed"}]}}})
            ),
        )
        .unwrap();
        // Valid older snapshot followed by an invalid newer snapshot must fail closed.
        fs::write(
            cursor_group
                .join(cursor_invalid_id)
                .join(format!("{cursor_invalid_id}.jsonl")),
            format!(
                "{}\n{}\n",
                json!({"message":{"content":[{"type":"tool_use","name":"TodoWrite","input":{"todos":[{"id":"old","content":"stale","status":"pending"}]}}]}}),
                json!({"message":{"content":[{"type":"tool_use","name":"TodoWrite","input":{"todos":"not-an-array"}}]}})
            ),
        )
        .unwrap();

        let roots = Sources::new(Some(home.0.clone()), None, None);
        run(move |context| {
            let grok = roots.todos(
                context,
                ReportedEngine::Grok,
                &ReportedEngine::Grok.parse_session(grok_id).unwrap(),
            )?;
            assert_eq!(grok.state, TodoState::Available);
            assert!(!grok.partial);
            assert_eq!(grok.items.len(), 1);
            assert_eq!(grok.items[0].text, "check grok");
            assert_eq!(grok.items[0].status, TodoStatus::InProgress);

            let grok_empty = roots.todos(
                context,
                ReportedEngine::Grok,
                &ReportedEngine::Grok.parse_session(grok_empty_id).unwrap(),
            )?;
            assert_eq!(grok_empty.state, TodoState::Available);
            assert!(!grok_empty.partial);
            assert!(grok_empty.items.is_empty());

            let grok_none = roots.todos(
                context,
                ReportedEngine::Grok,
                &ReportedEngine::Grok.parse_session(grok_none_id).unwrap(),
            )?;
            assert_eq!(grok_none.state, TodoState::Unavailable);
            assert_eq!(grok_none.reason, Some(TodoReason::Unsupported));
            assert!(!grok_none.partial);

            let cursor = roots.todos(
                context,
                ReportedEngine::Cursor,
                &ReportedEngine::Cursor.parse_session(cursor_id).unwrap(),
            )?;
            assert_eq!(cursor.state, TodoState::Available);
            assert_eq!(cursor.items.len(), 1);
            assert_eq!(cursor.items[0].text, "cursor step");
            assert_eq!(cursor.items[0].status, TodoStatus::Completed);

            let cursor_invalid = roots.todos(
                context,
                ReportedEngine::Cursor,
                &ReportedEngine::Cursor
                    .parse_session(cursor_invalid_id)
                    .unwrap(),
            )?;
            assert_eq!(cursor_invalid.state, TodoState::Unavailable);
            assert_eq!(cursor_invalid.reason, Some(TodoReason::Limited));
            assert!(cursor_invalid.partial);

            // Ambiguous duplicate Grok directory fails closed as Unreadable.
            fs::create_dir_all(home.0.join(".grok/sessions/g2").join(grok_id)).unwrap();
            let dup = roots.todos(
                context,
                ReportedEngine::Grok,
                &ReportedEngine::Grok.parse_session(grok_id).unwrap(),
            )?;
            assert_eq!(dup.state, TodoState::Unavailable);
            assert_eq!(dup.reason, Some(TodoReason::Unreadable));
            Ok(())
        })
        .await;
    }
}
