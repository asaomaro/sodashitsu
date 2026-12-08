use super::{FILE_BYTES, Sources, copilot, todos};
use crate::{
    conversation::{record, text_at_limit},
    parse_line,
};
use sodashitsu_persist::{Error, Kind, Result, Stage, operation::Context};
use sodashitsu_protocol::{
    agent_conversation::Role,
    agent_report::{ReportedEngine, SessionId},
    session_tools::TodoStatus,
};
use std::collections::VecDeque;

#[derive(Debug)]
pub struct ReportMessage {
    pub role: Role,
    pub text: String,
    pub at: Option<String>,
}
#[derive(Debug)]
pub struct ReportTodo {
    pub text: String,
    pub status: TodoStatus,
}
#[derive(Debug)]
pub struct ReportExcerpt {
    pub messages: Vec<ReportMessage>,
    pub todos: Vec<ReportTodo>,
    pub partial: bool,
}

impl Sources {
    pub fn report_excerpt(
        &self,
        context: &Context,
        engine: ReportedEngine,
        session: &SessionId,
    ) -> Result<Option<ReportExcerpt>> {
        let (mut selected, search_partial) = self.with_conversation_record(
            context,
            engine,
            session,
            FILE_BYTES,
            |search, record| {
                if engine == ReportedEngine::Copilot
                    && !copilot::matching_header(context, &record.file, session)?
                {
                    if !record.still_named(context, search)? {
                        return Err(Error::new(Kind::IdentityChanged, Stage::Read));
                    }
                    return Ok(None);
                }
                let size = record.file.metadata().len;
                let offset = size.saturating_sub(256 * 1024);
                let starts_at_line =
                    offset == 0 || record.file.read_window_stable(context, offset - 1, 1)? == b"\n";
                let bytes =
                    record
                        .file
                        .read_window_stable(context, offset, (size - offset) as usize)?;
                let excerpt = project(engine, session, offset, starts_at_line, &bytes);
                if !record.still_named(context, search)? {
                    return Err(Error::new(Kind::IdentityChanged, Stage::Read));
                }
                Ok(Some(excerpt))
            },
        )?;
        if let Some(Some(excerpt)) = &mut selected {
            excerpt.partial |= search_partial;
        }
        Ok(selected.flatten())
    }
}

fn project(
    engine: ReportedEngine,
    session: &SessionId,
    offset: u64,
    starts_at_line: bool,
    bytes: &[u8],
) -> ReportExcerpt {
    let mut partial = offset != 0;
    let start = if starts_at_line {
        0
    } else {
        partial = true;
        bytes
            .iter()
            .position(|b| *b == b'\n')
            .map_or(bytes.len(), |i| i + 1)
    };
    let mut users = VecDeque::new();
    let mut assistants = VecDeque::new();
    let mut latest = None;
    for raw in bytes[start..].split_inclusive(|b| *b == b'\n') {
        let Some(line) = raw.strip_suffix(b"\n") else {
            partial = true;
            break;
        };
        let Some(row) = parse_line(line) else {
            partial = true;
            continue;
        };
        if let Some(found) = todos::snapshot(&row, engine, session, &mut partial) {
            latest = Some(found);
        }
        if let Some((message, previous_truncation)) = record(&row, engine, session, 0) {
            let role = message.role;
            let trimmed = message
                .text
                .trim_start_matches(|ch: char| ch.is_whitespace() || ch == '\u{feff}');
            if [
                "# AGENTS.md",
                "<INSTRUCTIONS>",
                "<skills_instructions>",
                "<environment_context>",
            ]
            .iter()
            .any(|p| trimmed.starts_with(p))
            {
                continue;
            }
            let clean: String=message.text.chars().filter(|c| !matches!(*c,'\u{0000}'..='\u{0008}'|'\u{000b}'|'\u{000c}'|'\u{000e}'..='\u{001f}')).collect();
            let (text, truncated) = text_at_limit(&clean, 800);
            partial |= previous_truncation;
            partial |= truncated;
            let queue = match role {
                Role::User => &mut users,
                Role::Assistant => &mut assistants,
            };
            let at = row["timestamp"]
                .as_str()
                .filter(|v| v.len() <= 64 && crate::timestamp(&row["timestamp"]).is_some())
                .map(str::to_owned);
            queue.push_back(ReportMessage {
                role,
                text: text.to_owned(),
                at,
            });
            if queue.len() > 2 {
                queue.pop_front();
                partial = true;
            }
        }
    }
    let mut result = Vec::new();
    if let Some(Some(items)) = latest {
        for item in items
            .into_iter()
            .filter(|i| i.status != TodoStatus::Completed)
        {
            if result.len() == 4 {
                partial = true;
                break;
            }
            let clean: String=item.text.chars().filter(|c| !matches!(*c,'\u{0000}'..='\u{0008}'|'\u{000b}'|'\u{000c}'|'\u{000e}'..='\u{001f}')).collect();
            let (text, truncated) = text_at_limit(&clean, 300);
            partial |= truncated;
            result.push(ReportTodo {
                text: text.to_owned(),
                status: item.status,
            });
        }
    }
    ReportExcerpt {
        messages: users.into_iter().chain(assistants).collect(),
        todos: result,
        partial,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use sodashitsu_protocol::agent_report::Engine;
    #[test]
    fn complete_suffix_uses_latest_todo_and_filters_instructions() {
        let user = |s: &str| {
            json!({"message":{"role":"user","content":s},"timestamp":"2026-11-02T01:00:00Z"})
                .to_string()
                + "\n"
        };
        let assistant =
            |s: &str| json!({"message":{"role":"assistant","content":s}}).to_string() + "\n";
        let todo=json!({"message":{"content":[{"type":"tool_use","name":"TodoWrite","input":{"todos":[{"content":"open","status":"pending"},{"content":"done","status":"completed"}]}}]}}).to_string()+"\n";
        let input = user("# AGENTS.md secret")
            + &user("first")
            + &assistant("answer")
            + &user("second")
            + &todo
            + "{unfinished";
        let actual = project(
            Engine::Claude.into(),
            &SessionId::parse("example").unwrap(),
            0,
            true,
            input.as_bytes(),
        );
        assert!(actual.partial);
        assert_eq!(actual.messages.len(), 3);
        assert_eq!(actual.messages[0].text, "first");
        assert_eq!(actual.messages[1].text, "second");
        assert_eq!(actual.messages[2].text, "answer");
        assert_eq!(actual.todos.len(), 1);
        assert_eq!(actual.todos[0].text, "open");
        assert_eq!(actual.todos[0].status, TodoStatus::Pending);
        assert!(actual.messages[0].at.is_some());
    }
    #[test]
    fn utf16_limits_and_invalid_latest_snapshot_do_not_resurrect_old() {
        let session = SessionId::parse("example").unwrap();
        let old=json!({"message":{"content":[{"type":"tool_use","name":"TodoWrite","input":{"todos":[{"content":"old","status":"pending"}]}}]}}).to_string()+"\n";
        let bad=json!({"message":{"content":[{"type":"tool_use","name":"TodoWrite","input":{"todos":"bad"}}]}}).to_string()+"\n";
        let message =
            json!({"message":{"role":"assistant","content":"😀".repeat(500)}}).to_string() + "\n";
        let result = project(
            Engine::Claude.into(),
            &session,
            0,
            true,
            (old + &bad + &message).as_bytes(),
        );
        assert!(result.partial);
        assert!(result.todos.is_empty());
        assert_eq!(result.messages[0].text.encode_utf16().count(), 800);
    }
    #[test]
    fn muse_excerpt_uses_only_current_stream_unfinished_todos() {
        let id = "01991b28-c400-7000-8000-000000000001";
        let session = ReportedEngine::Muse.parse_session(id).unwrap();
        let todo = |stream: &str, items: serde_json::Value| {
            json!({"schema_version":1,"payload_schema_version":1,
                "stream":{"kind":"session","id":stream},"payload_type":"runtime.session",
                "payload":{"kind":"run","event":{"kind":"todo_snapshot_updated","items":items}}})
            .to_string()
                + "\n"
        };
        let input = todo(
            id,
            json!([
            {"id":"a","text":"keep","status":"pending"},
            {"id":"b","text":"finished","status":"completed"},
            {"id":"c","text":"working","status":"inProgress"}]),
        ) + &todo(
            "01991b28-c400-7000-8000-000000000002",
            json!([
                {"text":"foreign newer","status":"pending"}]),
        );
        let result = project(ReportedEngine::Muse, &session, 0, true, input.as_bytes());
        assert!(!result.partial);
        assert_eq!(result.todos.len(), 2);
        assert_eq!(result.todos[0].text, "keep");
        assert_eq!(result.todos[0].status, TodoStatus::Pending);
        assert_eq!(result.todos[1].text, "working");
        assert_eq!(result.todos[1].status, TodoStatus::InProgress);
    }

    #[test]
    fn agy_excerpt_uses_tool_calls_and_never_restores_old_after_empty_or_invalid() {
        let session = ReportedEngine::Agy
            .parse_session("11111111-1111-4111-8111-111111111111")
            .unwrap();
        let row = |args: serde_json::Value| {
            json!({"type":"PLANNER_RESPONSE",
            "tool_calls":[{"name":"update_plan","args":args}]})
            .to_string()
                + "\n"
        };
        let old = row(json!({"plan":[{"step":"old","status":"pending"},
            {"step":"done","status":"completed"}]}));
        let previous = project(ReportedEngine::Agy, &session, 0, true, old.as_bytes());
        assert_eq!(previous.todos.len(), 1);
        assert_eq!(previous.todos[0].text, "old");
        let empty = project(
            ReportedEngine::Agy,
            &session,
            0,
            true,
            (old.clone() + &row(json!({"plan":[]}))).as_bytes(),
        );
        assert!(!empty.partial && empty.todos.is_empty());
        let invalid = project(
            ReportedEngine::Agy,
            &session,
            0,
            true,
            (old + &row(json!("{bad}"))).as_bytes(),
        );
        assert!(invalid.partial && invalid.todos.is_empty());
    }

    #[test]
    fn analysis_excerpt_drops_invalid_last_duplicate_for_each_provider() {
        let session = ReportedEngine::Muse
            .parse_session("01991b28-c400-7000-8000-000000000001")
            .unwrap();
        let rows = json!([{"id":"x","text":"obsolete","status":"pending"},
            {"id":"keep","text":"current","status":"pending"},
            {"id":"x","text":"invalid latest","status":"unknown"}]);
        let agy = json!({"type":"PLANNER_RESPONSE","tool_calls":[{"name":"write_todos","args":{"items":rows}}]});
        let muse = json!({"schema_version":1,"payload_schema_version":1,"stream":{"kind":"session","id":session.as_str()},"payload_type":"runtime.session","payload":{"kind":"run","event":{"kind":"todo_snapshot_updated","items":rows}}});
        for (row, engine) in [(agy, ReportedEngine::Agy), (muse, ReportedEngine::Muse)] {
            let input = row.to_string() + "\n";
            let excerpt = project(engine, &session, 0, true, input.as_bytes());
            assert!(excerpt.partial);
            assert_eq!(excerpt.todos.len(), 1);
            assert_eq!(excerpt.todos[0].text, "current");
        }
    }

    #[test]
    fn copilot_messages_and_todos_use_existing_projection() {
        let session = SessionId::parse("example").unwrap();
        let body = json!({"type":"user.message","data":{"content":"hello"}}).to_string() + "\n";
        let todo=json!({"type":"tool.execution_start","data":{"toolName":"write_todos","arguments":{"items":[{"text":"do it","status":"in_progress"}]}}}).to_string()+"\n";
        let result = project(
            ReportedEngine::Copilot,
            &session,
            0,
            true,
            (body + &todo).as_bytes(),
        );
        assert_eq!(result.messages.len(), 1);
        assert_eq!(result.messages[0].text, "hello");
        assert_eq!(result.todos.len(), 1);
        assert_eq!(result.todos[0].status, TodoStatus::InProgress);
    }
}
