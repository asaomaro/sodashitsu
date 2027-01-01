//! Linux adapters for the engines' official stdin events.
use super::Failure;
use sodashitsu_protocol::agent_report::ReportedEngine;
use std::ffi::OsString;

pub(super) fn matches(args: &[OsString]) -> bool {
    args.first().is_some_and(|arg| arg == "agent")
        && args.get(1).is_some_and(|arg| arg == "report-hook")
}

pub(super) fn run(args: &[OsString]) -> Result<(), Failure> {
    let after = args.len() == 5 && args[4] == "--after";
    let subagent_stop = args.len() == 5 && args[4] == "--subagent-stop";
    if !(args.len() == 4 || after || subagent_stop)
        || args[2] != "--engine"
        || ((after || subagent_stop) && args[3] != "cursor")
    {
        return Err(Failure::input(
            "expected sodactl agent report-hook --engine claude|codex|copilot|agy|muse|grok|cursor",
        ));
    }
    let engine = args[3]
        .to_str()
        .and_then(|value| {
            if value == "cursor-agent" {
                Some(ReportedEngine::Cursor)
            } else {
                ReportedEngine::parse(value)
            }
        })
        .ok_or_else(|| Failure::input("unknown agent hook engine"))?;
    #[cfg(target_os = "linux")]
    if after {
        linux::report_after();
    } else if subagent_stop {
        linux::report_subagent_stop();
    } else {
        linux::report(engine);
    }
    #[cfg(not(target_os = "linux"))]
    non_linux::report(engine);
    Ok(())
}

#[cfg(not(target_os = "linux"))]
mod non_linux {
    use super::ReportedEngine;
    use sodashitsu_protocol::json::{Limits, parse};
    use std::{
        io::{Read, Write},
        net::{SocketAddr, TcpStream},
        time::Duration,
    };

    const MAX_INPUT_BYTES: usize = 128 * 1024;
    const IO_TIMEOUT: Duration = Duration::from_millis(500);

    pub(super) fn report(engine: ReportedEngine) {
        let (Ok(url), Ok(token), Ok(pane_id)) = (
            std::env::var("SODA_HOOK_URL"),
            std::env::var("SODA_HOOK_TOKEN"),
            std::env::var("SODA_PANE_ID"),
        ) else {
            return;
        };
        if url.is_empty() || token.is_empty() || pane_id.is_empty() {
            return;
        }
        let mut input = Vec::new();
        let mut handle = std::io::stdin().take((MAX_INPUT_BYTES + 1) as u64);
        if handle.read_to_end(&mut input).is_err() || input.is_empty() || input.len() > MAX_INPUT_BYTES {
            return;
        }
        let Ok(value) = parse(
            &input,
            Limits {
                input_bytes: MAX_INPUT_BYTES,
                output_bytes: MAX_INPUT_BYTES,
                max_depth: 16,
                max_nodes: 2048,
            },
        ) else {
            return;
        };
        let Some(object) = value.as_object() else {
            return;
        };
        let event = match object.get("hook_event_name").and_then(|v| v.as_str()) {
            Some("SessionStart") => "SessionStart",
            Some("SessionEnd") => "SessionEnd",
            None if matches!(
                engine,
                ReportedEngine::Agy
                    | ReportedEngine::Copilot
                    | ReportedEngine::Grok
                    | ReportedEngine::Cursor
            ) =>
            {
                "SessionStart"
            }
            _ => return,
        };
        let session_id = match engine {
            ReportedEngine::Agy => object
                .get("conversationId")
                .or_else(|| object.get("session_id"))
                .or_else(|| object.get("sessionId"))
                .and_then(|v| v.as_str()),
            _ => object
                .get("session_id")
                .or_else(|| object.get("sessionId"))
                .and_then(|v| v.as_str()),
        };
        let session_id = session_id.unwrap_or("");
        if event == "SessionStart" && session_id.is_empty() {
            return;
        }
        let Some(rest) = url.strip_prefix("http://") else {
            return;
        };
        let (host_port, path) = match rest.find('/') {
            Some(idx) => (&rest[..idx], &rest[idx..]),
            None => (rest, "/"),
        };
        let Ok(addr) = host_port.parse::<SocketAddr>() else {
            return;
        };
        if !addr.ip().is_loopback() {
            return;
        }
        let cwd = object
            .get("cwd")
            .and_then(|v| v.as_str())
            .map(str::to_owned)
            .or_else(|| {
                std::env::current_dir()
                    .ok()
                    .and_then(|p| p.to_str().map(str::to_owned))
            });
        let body = serde_json::json!({
            "paneId": pane_id,
            "engine": engine.as_str(),
            "event": event,
            "sessionId": session_id,
            "cwd": cwd,
        })
        .to_string();
        let request = format!(
            "POST {path} HTTP/1.1\r\nHost: {host_port}\r\nContent-Type: application/json\r\nX-Soda-Hook-Token: {token}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
            body.len()
        );
        if let Ok(mut stream) = TcpStream::connect_timeout(&addr, IO_TIMEOUT) {
            let _ = stream.set_write_timeout(Some(IO_TIMEOUT));
            let _ = stream.set_read_timeout(Some(IO_TIMEOUT));
            if stream.write_all(request.as_bytes()).is_ok() {
                let _ = stream.flush();
                let mut sink = [0u8; 256];
                let _ = stream.read(&mut sink);
            }
        }
    }
}

#[cfg(target_os = "linux")]
mod linux {
    use super::ReportedEngine;
    use crate::pane_invocation;
    use nix::{
        errno::Errno,
        poll::{PollFd, PollFlags, PollTimeout, poll},
        unistd::read,
    };
    use sodashitsu_protocol::{
        agent_report::{
            AgySessionId, ClaudeTurnActivity, CodexTurnActivity, CopilotSessionId, CursorSessionId,
            Engine, Event, GrokSessionId, InputActivity, MuseSessionId, SessionId, Source, TurnId,
        },
        json::{Limits, parse},
        pane_invocation::Operation,
        subagent_report::{Event as ChildEvent, Id, Kind},
    };
    use std::{
        fs::{self, File, OpenOptions},
        io,
        os::{
            fd::{AsFd, AsRawFd, BorrowedFd},
            unix::fs::{FileTypeExt, OpenOptionsExt},
        },
        time::{Duration, Instant},
    };

    const INPUT_BYTES: usize = 32 * 1024;
    const STOP_INPUT_BYTES: usize = 128 * 1024;
    const DEADLINE: Duration = Duration::from_millis(500);

    fn nonblocking_pipe(fd: BorrowedFd<'_>) -> Option<File> {
        let path = format!("/proc/self/fd/{}", fd.as_raw_fd());
        if !fs::metadata(&path).ok()?.file_type().is_fifo() {
            return None;
        }
        // Reopening gives this hook its own status flags, even when the input
        // pipe's read end was inherited by a second reader.
        OpenOptions::new()
            .read(true)
            .custom_flags(nix::libc::O_NONBLOCK)
            .open(path)
            .ok()
    }

    fn read_input(fd: BorrowedFd<'_>, deadline: Instant, limit: usize) -> Option<Vec<u8>> {
        let mut data = Vec::new();
        let mut buffer = [0; 4096];
        loop {
            let remaining = deadline.checked_duration_since(Instant::now())?;
            let wait = PollTimeout::try_from(remaining).ok()?;
            let mut fds = [PollFd::new(fd, PollFlags::POLLIN)];
            match poll(&mut fds, wait) {
                Ok(0) | Err(Errno::EINTR) => continue,
                Ok(_) => {}
                Err(_) => return None,
            }
            if !fds[0]
                .revents()?
                .intersects(PollFlags::POLLIN | PollFlags::POLLHUP)
                || Instant::now() >= deadline
            {
                return None;
            }
            let take = buffer.len().min(limit + 1 - data.len());
            let n = match read(fd, &mut buffer[..take]) {
                Err(Errno::EINTR | Errno::EAGAIN) => continue,
                Ok(0) => return Some(data),
                Ok(n) => n,
                Err(_) => return None,
            };
            if data.len() + n > limit {
                return None;
            }
            data.extend_from_slice(&buffer[..n]);
        }
    }

    fn parse_hook(input: &[u8], engine: ReportedEngine, limit: usize) -> Option<Event> {
        let value = parse(
            input,
            Limits {
                input_bytes: limit,
                output_bytes: limit,
                max_depth: 16,
                max_nodes: 2048,
            },
        )
        .ok()?;
        let object = value.as_object()?;
        if engine == ReportedEngine::Muse {
            if object.get("hook_event_name")?.as_str()? != "SessionStart" {
                return None;
            }
            let session = MuseSessionId::parse(object.get("session_id")?.as_str()?)?;
            let source = match object.get("source") {
                Some(v) => Source::parse(v.as_str()?)?,
                None => Source::Startup,
            };
            return Some(Event::MuseStart { session, source });
        }
        if engine == ReportedEngine::Agy {
            let id = object.get("conversationId")?.as_str()?;
            for key in ["session_id", "sessionId"] {
                if let Some(other) = object.get(key) {
                    if other.as_str() != Some(id) {
                        return None;
                    }
                }
            }
            if let Some(name) = object.get("hook_event_name") {
                if name.as_str()? != "SessionStart" {
                    return None;
                }
            }
            return Some(Event::AgyStart {
                session: AgySessionId::parse(id)?,
            });
        }
        let ReportedEngine::Core(engine) = engine else {
            let snake = object.get("session_id");
            let camel = object.get("sessionId");
            let id = snake.or(camel)?.as_str()?;
            if snake.is_some() && camel.is_some_and(|value| value.as_str() != Some(id)) {
                return None;
            }
            return match engine {
                ReportedEngine::Copilot => Some(Event::CopilotStart {
                    session: CopilotSessionId::parse(id)?,
                }),
                ReportedEngine::Grok => Some(Event::GrokStart {
                    session: GrokSessionId::parse(id)?,
                }),
                ReportedEngine::Cursor => Some(Event::CursorStart {
                    session: CursorSessionId::parse(id)?,
                }),
                _ => None,
            };
        };
        let session = SessionId::parse(object.get("session_id")?.as_str()?)?;
        let name = object.get("hook_event_name")?.as_str()?;
        // These official events can carry the final assistant response.
        // Only their validated session, turn and activity leave this adapter.
        if input.len() > INPUT_BYTES
            && !matches!(
                (engine, name),
                (Engine::Claude, "SubagentStop" | "Stop") | (Engine::Codex, "Stop")
            )
        {
            return None;
        }
        match name {
            "SessionStart" => Some(Event::Start {
                engine,
                session,
                source: match object.get("source") {
                    Some(v) => Source::parse(v.as_str()?)?,
                    None => Source::Startup,
                },
            }),
            "SessionEnd" => Some(Event::End { engine, session }),
            "Notification"
                if engine == Engine::Claude
                    && object.get("notification_type")?.as_str()? == "idle_prompt" =>
            {
                Some(Event::InputActivity {
                    engine,
                    session,
                    state: InputActivity::Waiting,
                })
            }
            "Stop" if engine == Engine::Claude => {
                object.get("stop_hook_active")?.as_bool()?;
                Some(Event::ClaudeTurn {
                    session,
                    prompt: sodashitsu_protocol::pane_invocation::parse_id(
                        object.get("prompt_id")?.as_str()?,
                    )?,
                    activity: ClaudeTurnActivity::Stopped,
                })
            }
            "Stop" if engine == Engine::Codex => Some(Event::CodexTurn {
                session,
                turn: TurnId::parse(object.get("turn_id")?.as_str()?)?,
                activity: if object.get("stop_hook_active")?.as_bool()? {
                    CodexTurnActivity::Continued
                } else {
                    CodexTurnActivity::Stopped
                },
            }),
            "UserPromptSubmit" => {
                if engine == Engine::Claude
                    && let Some(prompt) = object
                        .get("prompt_id")
                        .and_then(|v| v.as_str())
                        .and_then(sodashitsu_protocol::pane_invocation::parse_id)
                {
                    return Some(Event::ClaudeTurn {
                        session,
                        prompt,
                        activity: ClaudeTurnActivity::Submitted,
                    });
                }
                if engine == Engine::Codex
                    && let Some(turn) = object
                        .get("turn_id")
                        .and_then(|id| TurnId::parse(id.as_str()?))
                {
                    return Some(Event::CodexTurn {
                        session,
                        turn,
                        activity: CodexTurnActivity::Submitted,
                    });
                }
                Some(Event::InputActivity {
                    engine,
                    session,
                    state: InputActivity::Resumed,
                })
            }
            "PreToolUse" if engine == Engine::Claude => Some(Event::InputActivity {
                engine,
                session,
                state: InputActivity::Resumed,
            }),
            "SubagentStart" | "SubagentStop" if engine == Engine::Claude => {
                let id = Id::parse(object.get("agent_id")?.as_str()?)?;
                let event = if name == "SubagentStart" {
                    ChildEvent::Start {
                        id,
                        kind: Kind::parse(object.get("agent_type")?.as_str()?)?,
                    }
                } else {
                    ChildEvent::Stop { id }
                };
                Some(Event::Subagent { session, event })
            }
            _ => None,
        }
    }

    fn read_hook(fd: BorrowedFd<'_>, engine: ReportedEngine, deadline: Instant) -> Option<Event> {
        let limit = match engine {
            ReportedEngine::Copilot
            | ReportedEngine::Agy
            | ReportedEngine::Muse
            | ReportedEngine::Grok
            | ReportedEngine::Cursor => INPUT_BYTES,
            ReportedEngine::Core(_) => STOP_INPUT_BYTES,
        };
        let input = read_input(fd, deadline, limit)?;
        parse_hook(&input, engine, limit)
    }

    fn hook_truthy(value: &serde_json::Value) -> bool {
        match value {
            serde_json::Value::Null => false,
            serde_json::Value::Bool(v) => *v,
            serde_json::Value::Number(v) => v.as_f64().is_some_and(|n| n != 0.0),
            serde_json::Value::String(v) => !v.is_empty(),
            serde_json::Value::Array(_) | serde_json::Value::Object(_) => true,
        }
    }
    fn parse_after(input: &[u8]) -> Option<sodashitsu_protocol::cursor_usage_report::Report> {
        use sodashitsu_protocol::{
            agent_report::CursorSessionId,
            cursor_usage_report::{Counters, Effort, GenerationId, ModelLabel, Report},
        };
        let value = parse(
            input,
            Limits {
                input_bytes: INPUT_BYTES,
                output_bytes: INPUT_BYTES,
                max_depth: 16,
                max_nodes: 2048,
            },
        )
        .ok()?;
        let row = value.as_object()?;
        for key in ["subagent_id", "agent_id"] {
            if row.get(key).is_some_and(|v| !v.is_null()) {
                return None;
            }
        }
        let id = row
            .get("conversation_id")?
            .as_str()
            .filter(|id| !id.is_empty())?;
        for key in ["session_id", "sessionId"] {
            if let Some(value) = row.get(key).filter(|v| hook_truthy(v)) {
                if value.as_str() != Some(id) {
                    return None;
                }
            }
        }
        if row
            .get("parent_conversation_id")
            .is_some_and(|value| !value.is_null() && value.as_str() != Some(id))
        {
            return None;
        }
        let session = CursorSessionId::parse(id)?;
        let generation = GenerationId::parse(row.get("generation_id")?.as_str()?)?;
        let keys = [
            "input_tokens",
            "output_tokens",
            "cache_read_tokens",
            "cache_write_tokens",
        ];
        let count = keys.iter().filter(|key| row.contains_key(**key)).count();
        let counters = if count == 0 {
            None
        } else if count == 4 {
            let counters = Counters {
                input: row.get(keys[0])?.as_u64()?,
                output: row.get(keys[1])?.as_u64()?,
                cache_read: row.get(keys[2])?.as_u64()?,
                cache_write: row.get(keys[3])?.as_u64()?,
            };
            if !counters.valid() {
                return None;
            }
            Some(counters)
        } else {
            return None;
        };
        let raw_model = row
            .get("model_id")
            .filter(|v| hook_truthy(v))
            .or_else(|| row.get("model"))
            .and_then(|v| v.as_str());
        let model = raw_model.and_then(|value| {
            let clean = value
                .chars()
                .map(|c| if c.is_control() { ' ' } else { c })
                .collect::<String>();
            let mut text = clean.trim().to_owned();
            while text.len() > 200 || text.encode_utf16().count() > 200 {
                text.pop()?;
            }
            ModelLabel::parse(text.trim())
        });
        let effort = row
            .get("model_params")
            .and_then(|v| v.as_array())
            .filter(|v| v.len() <= 32)
            .and_then(|params| {
                let matches = params
                    .iter()
                    .filter(|p| p["id"] == "effort")
                    .collect::<Vec<_>>();
                if matches.len() != 1 {
                    return None;
                }
                Effort::parse(matches[0]["value"].as_str()?)
            });
        let report = Report {
            session,
            generation,
            counters,
            model,
            effort,
        };
        report.has_observation().then_some(report)
    }
    fn parse_cursor_child_effort(
        row: &serde_json::Map<String, serde_json::Value>,
    ) -> Option<sodashitsu_protocol::cursor_usage_report::Effort> {
        row.get("model_params")
            .and_then(|v| v.as_array())
            .filter(|v| v.len() <= 32)
            .and_then(|params| {
                let matches = params
                    .iter()
                    .filter(|p| p["id"] == "effort")
                    .collect::<Vec<_>>();
                if matches.len() != 1 {
                    return None;
                }
                sodashitsu_protocol::cursor_usage_report::Effort::parse(
                    matches[0]["value"].as_str()?,
                )
            })
    }

    fn parse_cursor_child_model(
        row: &serde_json::Map<String, serde_json::Value>,
    ) -> Option<sodashitsu_protocol::cursor_usage_report::ModelLabel> {
        let selected = row
            .get("model_id")
            .filter(|v| hook_truthy(v))
            .or_else(|| row.get("model"))
            .and_then(|v| v.as_str())?;
        sodashitsu_protocol::cursor_usage_report::ModelLabel::parse(selected)
    }

    fn parse_cursor_child_after(
        input: &[u8],
    ) -> Option<sodashitsu_protocol::cursor_child_report::Report> {
        use sodashitsu_protocol::{
            agent_report::CursorSessionId, cursor_child_report::Report,
            cursor_usage_report::GenerationId,
        };
        let value = parse(
            input,
            Limits {
                input_bytes: INPUT_BYTES,
                output_bytes: INPUT_BYTES,
                max_depth: 16,
                max_nodes: 2048,
            },
        )
        .ok()?;
        let row = value.as_object()?;
        if let Some(name) = row.get("hook_event_name") {
            if name.as_str()? != "afterAgentResponse" {
                return None;
            }
        }
        let child_str = row.get("conversation_id")?.as_str()?;
        let child = CursorSessionId::parse(child_str)?;
        for key in ["session_id", "sessionId"] {
            if let Some(v) = row.get(key) {
                if !v.is_null() && v.as_str() != Some(child_str) {
                    return None;
                }
            }
        }
        if let Some(v) = row.get("child_conversation_id") {
            if !v.is_null() && v.as_str() != Some(child_str) {
                return None;
            }
        }
        let parent = match row.get("parent_conversation_id") {
            None | Some(serde_json::Value::Null) => None,
            Some(v) => {
                let s = v.as_str()?;
                if s == child_str {
                    None
                } else {
                    Some(CursorSessionId::parse(s)?)
                }
            }
        };
        let generation = GenerationId::parse(row.get("generation_id")?.as_str()?)?;
        let model = parse_cursor_child_model(row);
        let effort = parse_cursor_child_effort(row);
        Some(Report::Observation {
            child,
            parent,
            generation,
            model,
            effort,
        })
    }

    fn parse_cursor_subagent_stop(
        input: &[u8],
    ) -> Option<sodashitsu_protocol::cursor_child_report::Report> {
        use sodashitsu_protocol::{
            agent_report::CursorSessionId,
            cursor_child_report::{ChildType, LogicalId, Report, TerminalStatus},
            cursor_usage_report::GenerationId,
        };
        let value = parse(
            input,
            Limits {
                input_bytes: STOP_INPUT_BYTES,
                output_bytes: STOP_INPUT_BYTES,
                max_depth: 16,
                max_nodes: 2048,
            },
        )
        .ok()?;
        let row = value.as_object()?;
        if row.get("hook_event_name")?.as_str()? != "subagentStop" {
            return None;
        }
        let parent = CursorSessionId::parse(row.get("parent_conversation_id")?.as_str()?)?;
        let child_str = row.get("child_conversation_id")?.as_str()?;
        let child = CursorSessionId::parse(child_str)?;
        if parent == child {
            return None;
        }
        let logical_id = LogicalId::parse(row.get("subagent_id")?.as_str()?)?;
        let child_type = ChildType::parse(row.get("subagent_type")?.as_str()?)?;
        let status = TerminalStatus::parse(row.get("status")?.as_str()?)?;
        let generation = match row.get("generation_id") {
            None | Some(serde_json::Value::Null) => None,
            Some(v) => Some(GenerationId::parse(v.as_str()?)?),
        };
        let settings_observed = row.get("conversation_id").and_then(|v| v.as_str())
            == Some(child_str)
            && ["session_id", "sessionId"].into_iter().all(|k| {
                row.get(k)
                    .is_none_or(|v| v.is_null() || v.as_str() == Some(child_str))
            });
        let (model, effort) = if settings_observed {
            (
                parse_cursor_child_model(row),
                parse_cursor_child_effort(row),
            )
        } else {
            (None, None)
        };
        Some(Report::Stop {
            parent,
            child,
            logical_id,
            child_type,
            status,
            generation,
            settings_observed,
            model,
            effort,
        })
    }

    fn fit_cursor_child(
        request: &mut sodashitsu_protocol::pane_invocation::Request,
        mut report: sodashitsu_protocol::cursor_child_report::Report,
    ) -> bool {
        use sodashitsu_protocol::{cursor_child_report::Report, pane_invocation::LINE_BYTES};
        let (model, effort) = match &mut report {
            Report::Observation { model, effort, .. } | Report::Stop { model, effort, .. } => {
                (model.take(), effort.take())
            }
        };
        request.operation = Operation::CursorChildReport(report);
        if request.encode().len() > LINE_BYTES {
            return false;
        }
        if let Some(m) = model {
            if let Operation::CursorChildReport(
                Report::Observation { model, .. } | Report::Stop { model, .. },
            ) = &mut request.operation
            {
                *model = Some(m);
            }
            if request.encode().len() > LINE_BYTES {
                if let Operation::CursorChildReport(
                    Report::Observation { model, .. } | Report::Stop { model, .. },
                ) = &mut request.operation
                {
                    *model = None;
                }
            }
        }
        if let Some(e) = effort {
            if let Operation::CursorChildReport(
                Report::Observation { effort, .. } | Report::Stop { effort, .. },
            ) = &mut request.operation
            {
                *effort = Some(e);
            }
            if request.encode().len() > LINE_BYTES {
                if let Operation::CursorChildReport(
                    Report::Observation { effort, .. } | Report::Stop { effort, .. },
                ) = &mut request.operation
                {
                    *effort = None;
                }
            }
        }
        request.encode().len() <= LINE_BYTES
    }

    pub(super) fn report_after() {
        let deadline = Instant::now() + DEADLINE;
        let Some((address, mut request)) = pane_invocation::linux::scope() else {
            return;
        };
        let Some(input) = nonblocking_pipe(io::stdin().as_fd()) else {
            return;
        };
        let Some(bytes) = read_input(input.as_fd(), deadline, INPUT_BYTES) else {
            return;
        };
        if let Some(report) = parse_after(&bytes) {
            if fit_after(&mut request, report) {
                let _ = pane_invocation::linux::call(&address, &request, deadline);
            }
        }
        if let Some(child_report) = parse_cursor_child_after(&bytes) {
            if fit_cursor_child(&mut request, child_report) {
                let _ = pane_invocation::linux::call(&address, &request, deadline);
            }
        }
    }

    pub(super) fn report_subagent_stop() {
        let deadline = Instant::now() + DEADLINE;
        let Some((address, mut request)) = pane_invocation::linux::scope() else {
            return;
        };
        let Some(input) = nonblocking_pipe(io::stdin().as_fd()) else {
            return;
        };
        let Some(bytes) = read_input(input.as_fd(), deadline, STOP_INPUT_BYTES) else {
            return;
        };
        let Some(report) = parse_cursor_subagent_stop(&bytes) else {
            return;
        };
        if !fit_cursor_child(&mut request, report) {
            return;
        }
        let _ = pane_invocation::linux::call(&address, &request, deadline);
    }

    fn fit_after(
        request: &mut sodashitsu_protocol::pane_invocation::Request,
        mut report: sodashitsu_protocol::cursor_usage_report::Report,
    ) -> bool {
        use sodashitsu_protocol::pane_invocation::LINE_BYTES;
        let model = report.model.take();
        let effort = report.effort.take();
        request.operation = Operation::CursorUsageReport(report);
        if request.encode().len() > LINE_BYTES {
            return false;
        }
        if let Some(model) = model {
            let mut candidate = model.as_str().to_owned();
            loop {
                if let Operation::CursorUsageReport(report) = &mut request.operation {
                    report.model = sodashitsu_protocol::cursor_usage_report::ModelLabel::parse(
                        candidate.trim(),
                    );
                }
                if request.encode().len() <= LINE_BYTES {
                    break;
                }
                if candidate.pop().is_none() {
                    break;
                }
            }
        }
        if let Some(effort) = effort {
            if let Operation::CursorUsageReport(report) = &mut request.operation {
                report.effort = Some(effort);
            }
            if request.encode().len() > LINE_BYTES {
                if let Operation::CursorUsageReport(report) = &mut request.operation {
                    report.effort = None;
                }
            }
        }
        matches!(&request.operation, Operation::CursorUsageReport(report) if report.has_observation())
    }

    fn environment_route(present: [bool; 4], muse_start: bool) -> u8 {
        if present.iter().all(|v| *v) {
            1
        } else if present.iter().all(|v| !*v) && muse_start {
            2
        } else {
            0
        }
    }

    pub(super) fn report(engine: ReportedEngine) {
        let deadline = Instant::now() + DEADLINE;
        // Preserve the existing non-Muse early scope check.
        let normal_scope = if engine == ReportedEngine::Muse {
            None
        } else {
            match pane_invocation::linux::scope() {
                Some(scope) => Some(scope),
                None => return,
            }
        };
        let Some(input) = nonblocking_pipe(io::stdin().as_fd()) else {
            return;
        };
        let Some(event) = read_hook(input.as_fd(), engine, deadline) else {
            return;
        };
        if let Event::MuseStart { session, .. } = &event {
            // Vendor-provided values are checked only if present; they never
            // supply identity or a missing pane credential.
            if let Some(id) = std::env::var_os("MUSE_SESSION_ID") {
                if id
                    .to_str()
                    .and_then(MuseSessionId::parse)
                    .is_none_or(|v| v != *session)
                {
                    return;
                }
            }
            if let Some(id) = std::env::var_os("MUSE_THREAD_ID") {
                if id
                    .to_str()
                    .and_then(MuseSessionId::parse)
                    .is_none_or(|v| v != *session)
                {
                    return;
                }
            }
        }
        use sodashitsu_protocol::pane_invocation::{CAPABILITY_ENV, PANE_ENV, RUN_ENV, SOCKET_ENV};
        let present = [SOCKET_ENV, PANE_ENV, RUN_ENV, CAPABILITY_ENV]
            .map(|key| std::env::var_os(key).is_some());
        let scope = if engine != ReportedEngine::Muse {
            normal_scope
        } else if environment_route(present, matches!(event, Event::MuseStart { .. })) == 1 {
            pane_invocation::linux::scope()
        } else if environment_route(present, matches!(event, Event::MuseStart { .. })) == 2 {
            sodashitsu_agent_observation::muse_reporter(std::process::id(), deadline)
                .and_then(|p| p.pane_environment(deadline).ok())
                .and_then(|v| {
                    pane_invocation::linux::scope_values(v.socket, v.pane, v.run, v.capability)
                })
        } else {
            None
        };
        let Some((address, mut request)) = scope else {
            return;
        };
        request.operation = Operation::AgentReport(event);
        let _ = pane_invocation::linux::call(&address, &request, deadline);
    }

    #[cfg(test)]
    mod tests {
        use super::*;
        #[test]
        fn cursor_after_rejects_empty_input_and_empty_fitted_report() {
            use sodashitsu_protocol::pane_invocation::{Capability, Request, Target};
            use uuid::Uuid;
            let id = "12345678-1234-4234-8234-123456789abc";
            let mut row = serde_json::json!({"conversation_id":id,"generation_id":"g"});
            assert!(parse_after(row.to_string().as_bytes()).is_none());
            row["model_id"] = serde_json::json!("fixture");
            let mut report = parse_after(row.to_string().as_bytes()).unwrap();
            report.model = None;
            let mut request = Request::status(
                Target {
                    pane_id: Uuid::from_u128(1),
                    run_id: Uuid::from_u128(2),
                },
                Capability::new([1; 32]),
            );
            assert!(!fit_after(&mut request, report));
        }

        #[test]
        fn cursor_after_requires_parent_and_fits_actual_envelope() {
            use sodashitsu_protocol::pane_invocation::{Capability, LINE_BYTES, Request, Target};
            use uuid::Uuid;
            let id = "12345678-1234-4234-8234-123456789abc";
            let mut row = serde_json::json!({"conversation_id":id,"session_id":id,"generation_id":"g".repeat(128),"input_tokens":100,"output_tokens":20,"cache_read_tokens":10,"cache_write_tokens":5,"model_id":"界".repeat(100),"model_params":[{"id":"effort","value":"high"}]});
            let report = parse_after(row.to_string().as_bytes()).unwrap();
            let mut request = Request::status(
                Target {
                    pane_id: Uuid::from_u128(1),
                    run_id: Uuid::from_u128(2),
                },
                Capability::new([1; 32]),
            );
            assert!(fit_after(&mut request, report));
            let wire = request.encode();
            assert!(wire.len() <= LINE_BYTES);
            assert!(Request::parse(&wire).is_some());
            row.as_object_mut().unwrap().remove("conversation_id");
            assert!(parse_after(row.to_string().as_bytes()).is_none());
            row["conversation_id"] = serde_json::json!(id);
            row["session_id"] = serde_json::json!("12345678-1234-4234-8234-123456789abd");
            assert!(parse_after(row.to_string().as_bytes()).is_none());
        }
        #[test]
        fn new_provider_hook_rejects_conflicting_session_keys() {
            let id = "12345678-1234-4234-8234-123456789abc";
            for engine in [ReportedEngine::Grok, ReportedEngine::Cursor] {
                let valid = serde_json::json!({"session_id":id,"sessionId":id});
                assert!(parse_hook(valid.to_string().as_bytes(), engine, INPUT_BYTES).is_some());
                let invalid = serde_json::json!({"session_id":id,"sessionId":"12345678-1234-4234-8234-123456789abd"});
                assert!(parse_hook(invalid.to_string().as_bytes(), engine, INPUT_BYTES).is_none());
            }
        }
        use nix::unistd::{pipe, write};

        #[test]
        fn muse_hook_and_environment_route_are_strict() {
            let id = "0191d3b6-9a39-7c48-8d9a-5f15a3d2ac00";
            let parse = |value: serde_json::Value| {
                parse_hook(
                    value.to_string().as_bytes(),
                    ReportedEngine::Muse,
                    INPUT_BYTES,
                )
            };
            assert!(matches!(
                parse(
                    serde_json::json!({"session_id":id,"source":"startup","hook_event_name":"SessionStart"})
                ),
                Some(Event::MuseStart { .. })
            ));
            assert!(parse(serde_json::json!({"session_id":"f273b50f-f048-4947-81e0-68c86d4f239d","source":"startup","hook_event_name":"SessionStart"})).is_none());
            assert!(
                parse(
                    serde_json::json!({"session_id":id,"source":"startup","hook_event_name":"Stop"})
                )
                .is_none()
            );
            assert!(matches!(
                parse(
                    serde_json::json!({"session_id":id,"source":"resume","hook_event_name":"SessionStart"})
                ),
                Some(Event::MuseStart {
                    source: Source::Resume,
                    ..
                })
            ));
            assert!(parse(serde_json::json!({"session_id":id})).is_none());
            assert_eq!(environment_route([true; 4], true), 1);
            assert_eq!(environment_route([false; 4], true), 2);
            assert_eq!(environment_route([false; 4], false), 0);
            for mask in 1..15 {
                let present = std::array::from_fn(|i| mask & (1 << i) != 0);
                assert_eq!(environment_route(present, true), 0);
            }
            assert!(parse(serde_json::json!({"session_id":id,"source":"invalid","hook_event_name":"SessionStart"})).is_none());
            assert!(parse(serde_json::json!({"session_id":id,"source":"startup"})).is_none());
        }

        #[test]
        fn agy_hook_only_reports_official_conversation_id_and_rejects_conflicts() {
            let id = "f273b50f-f048-4947-81e0-68c86d4f239d";
            let parse = |v: serde_json::Value| {
                parse_hook(
                    &serde_json::to_vec(&v).unwrap(),
                    ReportedEngine::Agy,
                    INPUT_BYTES,
                )
            };
            assert!(
                matches!(parse(serde_json::json!({"conversationId":id,"cwd":"private"})), Some(Event::AgyStart { session }) if session.as_str()==id)
            );
            assert!(parse(serde_json::json!({"session_id":id})).is_none());
            assert!(parse(serde_json::json!({"conversationId":id,"sessionId":"other"})).is_none());
            assert!(
                parse(serde_json::json!({"conversationId":id,"hook_event_name":"Stop"})).is_none()
            );
            assert!(
                parse(serde_json::json!({"conversationId":"00000000-0000-0000-0000-000000000000"}))
                    .is_none()
            );
        }

        fn nonblocking(fd: BorrowedFd<'_>) -> bool {
            let info = fs::read_to_string(format!("/proc/self/fdinfo/{}", fd.as_raw_fd())).unwrap();
            let flags = info
                .lines()
                .find_map(|line| line.strip_prefix("flags:"))
                .unwrap();
            u32::from_str_radix(flags.trim(), 8).unwrap() & nix::libc::O_NONBLOCK as u32 != 0
        }

        #[test]
        fn copilot_start_uses_either_official_uuid_field_and_discards_other_fields() {
            let lower = "f273b50f-f048-4947-81e0-68c86d4f239d";
            let upper = lower.to_ascii_uppercase();
            let mixed = "F273b50F-f048-4947-81e0-68c86D4f239d";
            for (input, expected) in [
                (
                    serde_json::json!({"session_id":lower,"cwd":"/tmp/fake","source":"fork"}),
                    lower,
                ),
                (
                    serde_json::json!({"sessionId":upper,"transcript_path":"/tmp/fake"}),
                    upper.as_str(),
                ),
                (
                    serde_json::json!({"sessionId":mixed,"session_id":mixed}),
                    mixed,
                ),
            ] {
                let event = parse_hook(
                    &serde_json::to_vec(&input).unwrap(),
                    ReportedEngine::Copilot,
                    INPUT_BYTES,
                );
                assert!(
                    matches!(event, Some(Event::CopilotStart { session }) if session.as_str() == expected)
                );
            }
            for input in [
                serde_json::json!({}),
                serde_json::json!({"sessionId":""}),
                serde_json::json!({"sessionId":null,"session_id":lower}),
                serde_json::json!({"sessionId":upper,"session_id":lower}),
                serde_json::json!({"sessionId":lower.replace('-', "")}),
                serde_json::json!({"session_id":"00000000-0000-0000-0000-000000000000"}),
            ] {
                assert!(
                    parse_hook(
                        &serde_json::to_vec(&input).unwrap(),
                        ReportedEngine::Copilot,
                        INPUT_BYTES,
                    )
                    .is_none(),
                    "{input}"
                );
            }
            let duplicate = format!(r#"{{"sessionId":"{lower}","sessionId":"{lower}"}}"#);
            assert!(
                parse_hook(duplicate.as_bytes(), ReportedEngine::Copilot, INPUT_BYTES).is_none()
            );
            let (input, output) = pipe().unwrap();
            let payload = format!(r#"{{"sessionId":"{lower}"}}"#);
            assert_eq!(write(&output, payload.as_bytes()).unwrap(), payload.len());
            drop(output);
            assert!(matches!(
                read_hook(input.as_fd(), ReportedEngine::Copilot, Instant::now() + DEADLINE),
                Some(Event::CopilotStart { session }) if session.as_str() == lower
            ));
        }

        #[test]
        fn official_input_activity_keeps_only_the_engine_and_session() {
            use sodashitsu_protocol::pane_invocation::{Capability, Request, Target};
            let notification = serde_json::json!({
                "hook_event_name":"Notification", "session_id":"agent_session",
                "notification_type":"idle_prompt", "message":"private message",
                "cwd":"/tmp/private-project", "transcript_path":"/tmp/private-transcript",
            });
            let encode = |value: &serde_json::Value, engine: Engine| {
                parse_hook(
                    &serde_json::to_vec(value).unwrap(),
                    engine.into(),
                    STOP_INPUT_BYTES,
                )
            };
            let event = encode(&notification, Engine::Claude).unwrap();
            assert!(
                matches!(event, Event::InputActivity { engine: Engine::Claude, state: InputActivity::Waiting, ref session } if session.as_str() == "agent_session")
            );
            let mut request = Request::status(
                Target {
                    pane_id: uuid::Uuid::from_u128(1),
                    run_id: uuid::Uuid::from_u128(2),
                },
                Capability::new([0x17; sodashitsu_protocol::pane_invocation::CAPABILITY_BYTES]),
            );
            request.operation = Operation::AgentReport(event);
            let wire = String::from_utf8(request.encode()).unwrap();
            for private in ["private message", "private-project", "private-transcript"] {
                assert!(!wire.contains(private));
            }
            assert!(encode(&notification, Engine::Codex).is_none());
            for invalid in [
                serde_json::json!("permission_prompt"),
                serde_json::json!("auth_success"),
                serde_json::Value::Null,
            ] {
                let mut altered = notification.clone();
                altered["notification_type"] = invalid;
                assert!(encode(&altered, Engine::Claude).is_none());
            }
            let mut submission = serde_json::json!({
                "hook_event_name":"UserPromptSubmit","session_id":"agent_session",
                "prompt":"private prompt",
            });
            for engine in [Engine::Claude, Engine::Codex] {
                let event = encode(&submission, engine).unwrap();
                assert!(
                    matches!(event, Event::InputActivity { engine: actual, state: InputActivity::Resumed, .. } if actual == engine)
                );
                request.operation = Operation::AgentReport(event);
                assert!(
                    !String::from_utf8(request.encode())
                        .unwrap()
                        .contains("private prompt")
                );
            }
            submission["prompt"] = serde_json::Value::String("x".repeat(INPUT_BYTES));
            assert!(encode(&submission, Engine::Claude).is_none());
            assert!(
                encode(
                    &serde_json::json!({"hook_event_name":"Stop","session_id":"agent_session"}),
                    Engine::Claude
                )
                .is_none()
            );
        }

        #[test]
        fn claude_parent_stop_and_submit_keep_only_real_uuid_and_no_private_text() {
            use sodashitsu_protocol::pane_invocation::{Capability, Request, Target};
            let id = "00000000-0000-0000-0000-000000000001";
            let parse_event = |v: &serde_json::Value| {
                parse_hook(
                    &serde_json::to_vec(v).unwrap(),
                    Engine::Claude.into(),
                    STOP_INPUT_BYTES,
                )
            };
            let submit = serde_json::json!({"hook_event_name":"UserPromptSubmit","session_id":"session","prompt_id":id,"prompt":"secret prompt","cwd":"/private"});
            assert!(matches!(
                parse_event(&submit),
                Some(Event::ClaudeTurn {
                    activity: ClaudeTurnActivity::Submitted,
                    ..
                })
            ));
            for active in [false, true] {
                let stop = serde_json::json!({"hook_event_name":"Stop","session_id":"session","prompt_id":id,"stop_hook_active":active,"last_assistant_message":"secret answer","transcript_path":"/private"});
                let event = parse_event(&stop).unwrap();
                assert!(matches!(
                    event,
                    Event::ClaudeTurn {
                        activity: ClaudeTurnActivity::Stopped,
                        ..
                    }
                ));
                let mut req = Request::status(
                    Target {
                        pane_id: uuid::Uuid::from_u128(1),
                        run_id: uuid::Uuid::from_u128(2),
                    },
                    Capability::new([0x17; sodashitsu_protocol::pane_invocation::CAPABILITY_BYTES]),
                );
                req.operation = Operation::AgentReport(event);
                let wire = String::from_utf8(req.encode()).unwrap();
                assert!(wire.contains(id));
                assert!(!wire.contains("secret"));
                assert!(!wire.contains("/private"));
            }
            let mut old = submit.clone();
            old.as_object_mut().unwrap().remove("prompt_id");
            assert!(matches!(
                parse_event(&old),
                Some(Event::InputActivity {
                    state: InputActivity::Resumed,
                    ..
                })
            ));
            old["prompt_id"] = serde_json::json!("broken");
            assert!(matches!(
                parse_event(&old),
                Some(Event::InputActivity {
                    state: InputActivity::Resumed,
                    ..
                })
            ));
            let stop = serde_json::json!({"hook_event_name":"Stop","session_id":"session","stop_hook_active":false});
            assert!(parse_event(&stop).is_none());
        }
        #[test]
        fn codex_stop_preserves_only_correlation_and_has_a_bounded_large_payload() {
            use sodashitsu_protocol::pane_invocation::{Capability, Request, Target};
            let mut stop = serde_json::json!({
                "hook_event_name":"Stop", "session_id":"private_session", "turn_id":"private_turn",
                "stop_hook_active":false, "last_assistant_message":"", "transcript_path":"redacted-path"
            });
            let header = serde_json::to_vec(&stop).unwrap().len();
            stop["last_assistant_message"] =
                serde_json::Value::String("x".repeat(STOP_INPUT_BYTES - header));
            let input = serde_json::to_vec(&stop).unwrap();
            assert_eq!(input.len(), STOP_INPUT_BYTES);
            let accepted = parse_hook(&input, Engine::Codex.into(), STOP_INPUT_BYTES);
            assert!(
                accepted.is_some(),
                "the largest valid Codex Stop is accepted"
            );
            assert!(parse_hook(&input, Engine::Claude.into(), STOP_INPUT_BYTES).is_none());
            let mut oversize = input.clone();
            oversize.push(b' ');
            assert!(parse_hook(&oversize, Engine::Codex.into(), STOP_INPUT_BYTES).is_none());
            stop["hook_event_name"] = serde_json::json!("UserPromptSubmit");
            assert!(
                parse_hook(
                    &serde_json::to_vec(&stop).unwrap(),
                    Engine::Codex.into(),
                    STOP_INPUT_BYTES
                )
                .is_none()
            );

            let mut request = Request::status(
                Target {
                    pane_id: uuid::Uuid::from_u128(1),
                    run_id: uuid::Uuid::from_u128(2),
                },
                Capability::new([0x17; sodashitsu_protocol::pane_invocation::CAPABILITY_BYTES]),
            );
            request.operation = Operation::AgentReport(accepted.unwrap());
            let wire = String::from_utf8(request.encode()).unwrap();
            assert!(wire.contains("\"turn_id\":\"private_turn\""));
            assert!(wire.contains("\"activity\":\"stopped\""));
            assert!(!wire.contains("last_assistant_message"));
            assert!(!wire.contains("redacted-path"));
            assert!(wire.len() < 1024);

            let mut short = serde_json::json!({
                "hook_event_name":"Stop", "session_id":"private_session", "turn_id":"private_turn",
                "stop_hook_active":true
            });
            let decode = |json: &serde_json::Value| {
                parse_hook(
                    &serde_json::to_vec(json).unwrap(),
                    Engine::Codex.into(),
                    STOP_INPUT_BYTES,
                )
            };
            assert!(matches!(
                decode(&short),
                Some(Event::CodexTurn {
                    activity: CodexTurnActivity::Continued,
                    ..
                })
            ));
            short["stop_hook_active"] = serde_json::json!("false");
            assert!(decode(&short).is_none());
            short["hook_event_name"] = serde_json::json!("UserPromptSubmit");
            assert!(matches!(
                decode(&short),
                Some(Event::CodexTurn {
                    activity: CodexTurnActivity::Submitted,
                    ..
                })
            ));
        }

        #[test]
        fn long_codex_stop_reaches_the_adapter_from_a_real_pipe() {
            use std::io::Write;
            let bytes = serde_json::to_vec(&serde_json::json!({
                "hook_event_name":"Stop", "session_id":"session", "turn_id":"turn",
                "stop_hook_active":false, "last_assistant_message":"x".repeat(INPUT_BYTES),
            }))
            .unwrap();
            let (read, write) = pipe().unwrap();
            let input = nonblocking_pipe(read.as_fd()).unwrap();
            let writing = std::thread::spawn(move || File::from(write).write_all(&bytes));
            let event = read_hook(
                input.as_fd(),
                Engine::Codex.into(),
                Instant::now() + DEADLINE,
            );
            drop(input);
            drop(read);
            let _ = writing.join().unwrap();
            assert!(
                matches!(
                    event,
                    Some(Event::CodexTurn {
                        activity: CodexTurnActivity::Stopped,
                        ..
                    })
                ),
                "large Codex Stop reached the reporting adapter"
            );
        }

        #[test]
        fn reopened_input_stays_nonblocking_after_a_shared_reader_drains_the_pipe() {
            let (original, writer) = pipe().unwrap();
            let owned = nonblocking_pipe(original.as_fd()).unwrap();
            assert!(nonblocking(owned.as_fd()));
            assert!(!nonblocking(original.as_fd()));
            write(&writer, b"{").unwrap();
            let mut buffer = [0];
            assert_eq!(read(&original, &mut buffer), Ok(1));
            assert_eq!(read(&owned, &mut buffer), Err(Errno::EAGAIN));
            drop(writer);
            assert_eq!(read(&owned, &mut buffer), Ok(0));
        }
    }
}
