//! The one-request protocol for a local client invoking its current pane.
use crate::web_preview;
use crate::{
    agent_report::Event,
    json::{self, Limits},
};
use serde_json::{Value, json as value};
use uuid::Uuid;

pub mod approval_reply;
pub mod display;
pub mod project_read;

pub const SOCKET_ENV: &str = "SODA_PANE_SOCKET";
pub const PANE_ENV: &str = "SODA_PANE_ID";
pub const RUN_ENV: &str = "SODA_PANE_RUN_ID";
pub const CAPABILITY_ENV: &str = "SODA_PANE_CAPABILITY";
pub const LINE_BYTES: usize = 1024;
pub const CAPABILITY_BYTES: usize = 32;
const SOCKET_PREFIX: &str = "sodashitsu-pane-";

pub fn parse_id(input: &str) -> Option<Uuid> {
    let id = Uuid::parse_str(input).ok()?;
    (!id.is_nil() && id.to_string() == input).then_some(id)
}

pub fn socket_name(instance: Uuid) -> String {
    format!("{SOCKET_PREFIX}{instance}")
}

pub fn valid_socket_name(name: &str) -> bool {
    name.strip_prefix(SOCKET_PREFIX)
        .and_then(parse_id)
        .is_some()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Target {
    pub pane_id: Uuid,
    pub run_id: Uuid,
}

pub struct Capability([u8; CAPABILITY_BYTES]);

impl Capability {
    pub fn new(bytes: [u8; CAPABILITY_BYTES]) -> Self {
        Self(bytes)
    }

    pub fn parse(input: &str) -> Option<Self> {
        if input.len() != CAPABILITY_BYTES * 2 {
            return None;
        }
        let digit = |b: u8| match b {
            b'0'..=b'9' => Some(b - b'0'),
            b'a'..=b'f' => Some(b - b'a' + 10),
            _ => None,
        };
        let mut decoded = [0; CAPABILITY_BYTES];
        for (dst, pair) in decoded.iter_mut().zip(input.as_bytes().chunks_exact(2)) {
            *dst = digit(pair[0])? << 4 | digit(pair[1])?;
        }
        Some(Self(decoded))
    }

    pub fn bytes(&self) -> &[u8; CAPABILITY_BYTES] {
        &self.0
    }

    pub fn encode(&self) -> String {
        let mut out = String::with_capacity(CAPABILITY_BYTES * 2);
        const HEX: &[u8; 16] = b"0123456789abcdef";
        for byte in self.0 {
            out.push(char::from(HEX[usize::from(byte >> 4)]));
            out.push(char::from(HEX[usize::from(byte & 15)]));
        }
        out
    }
}

pub struct Request {
    pub target: Target,
    pub capability: Capability,
    pub operation: Operation,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SplitDirection {
    Right,
    Down,
}

impl SplitDirection {
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "right" => Some(Self::Right),
            "down" => Some(Self::Down),
            _ => None,
        }
    }

    fn as_str(self) -> &'static str {
        match self {
            Self::Right => "right",
            Self::Down => "down",
        }
    }
}

pub enum Operation {
    Status,
    Split {
        direction: SplitDirection,
        session: String,
    },
    AgentReport(Event),
    AgentUsageReport(crate::agent_usage_report::Report),
    CursorUsageReport(crate::cursor_usage_report::Report),
    CursorChildReport(crate::cursor_child_report::Report),
    AgentSessionNotes,
    AgentSessionTodos,
    ApprovalReply(approval_reply::Request),
    Ask,
    Display(display::Operation),
    Preview(web_preview::Command),
    PreviewOpen(web_preview::pane_open::Request),
    ProjectRead,
    ProjectList,
    ProjectSearch,
    ProjectEditRead,
    ProjectEditSave,
    ProjectEditStatus,
    ProjectExecStart,
    ProjectExecStatus,
    ProjectExecCancel,
    ProjectGitStatus,
    ProjectGitHistory,
    ProjectGitWorktreeDiff,
    ProjectGitCommitDiff,
    ProjectSkill,
    ProjectMemoryObserve,
    ProjectMemoryWrite,
}

impl Operation {
    pub fn is_operator_project(&self) -> bool {
        matches!(
            self,
            Self::ProjectRead
                | Self::ProjectList
                | Self::ProjectSearch
                | Self::ProjectEditRead
                | Self::ProjectEditSave
                | Self::ProjectEditStatus
                | Self::ProjectExecStart
                | Self::ProjectExecStatus
                | Self::ProjectExecCancel
                | Self::ProjectGitStatus
                | Self::ProjectGitHistory
                | Self::ProjectGitCommitDiff
                | Self::ProjectGitWorktreeDiff
                | Self::ProjectSkill
                | Self::ProjectMemoryObserve
                | Self::ProjectMemoryWrite
        )
    }
}

impl Request {
    pub fn status(target: Target, capability: Capability) -> Self {
        Self {
            target,
            capability,
            operation: Operation::Status,
        }
    }

    pub fn parse(line: &[u8]) -> Option<Self> {
        let message = parse_line(line)?;
        let fields = message.as_object()?;
        let operation = match fields.get("operation")?.as_str()? {
            "status" if fields.len() == 5 => Operation::Status,
            "split" if fields.len() == 7 => {
                let direction = SplitDirection::parse(fields.get("direction")?.as_str()?)?;
                let session = fields.get("session")?.as_str()?.to_owned();
                if session.len() != 43 {
                    return None;
                }
                Operation::Split { direction, session }
            }
            "ask" if fields.len() == 5 => Operation::Ask,
            "agent_session_notes" if fields.len() == 5 => Operation::AgentSessionNotes,
            "agent_session_todos" if fields.len() == 5 => Operation::AgentSessionTodos,
            approval_reply::OPERATION if fields.len() == 6 => {
                Operation::ApprovalReply(approval_reply::Request::parse(fields.get("params")?)?)
            }
            "operator_project_read" if fields.len() == 5 => Operation::ProjectRead,
            "operator_project_list" if fields.len() == 5 => Operation::ProjectList,
            "operator_project_search" if fields.len() == 5 => Operation::ProjectSearch,
            "operator_project_edit_read" if fields.len() == 5 => Operation::ProjectEditRead,
            "operator_project_edit_save" if fields.len() == 5 => Operation::ProjectEditSave,
            "operator_project_edit_status" if fields.len() == 5 => Operation::ProjectEditStatus,
            "operator_project_exec_start" if fields.len() == 5 => Operation::ProjectExecStart,
            "operator_project_exec_status" if fields.len() == 5 => Operation::ProjectExecStatus,
            "operator_project_exec_cancel" if fields.len() == 5 => Operation::ProjectExecCancel,
            "operator_project_skill" if fields.len() == 5 => Operation::ProjectSkill,
            "operator_project_memory_observe" if fields.len() == 5 => {
                Operation::ProjectMemoryObserve
            }
            "operator_project_memory_write" if fields.len() == 5 => Operation::ProjectMemoryWrite,
            "operator_project_git_status" if fields.len() == 5 => Operation::ProjectGitStatus,
            "operator_project_git_history" if fields.len() == 5 => Operation::ProjectGitHistory,
            "operator_project_git_commit_diff" if fields.len() == 5 => {
                Operation::ProjectGitCommitDiff
            }
            "operator_project_git_worktree_diff" if fields.len() == 5 => {
                Operation::ProjectGitWorktreeDiff
            }
            "cursor_usage_report" if fields.len() == 6 => Operation::CursorUsageReport(
                crate::cursor_usage_report::Report::parse(fields.get("report")?)?,
            ),
            "cursor_child_report" if fields.len() == 6 => Operation::CursorChildReport(
                crate::cursor_child_report::Report::parse(fields.get("report")?)?,
            ),
            "agent_usage_report" if fields.len() == 6 => Operation::AgentUsageReport(
                crate::agent_usage_report::Report::parse(fields.get("report")?)?,
            ),
            "agent_report" if fields.len() == 6 => {
                Operation::AgentReport(Event::parse(fields.get("event")?)?)
            }
            web_preview::pane_open::METHOD if fields.len() == 6 => Operation::PreviewOpen(
                web_preview::pane_open::Request::parse(fields.get("params")?.clone()).ok()?,
            ),
            name if fields.len() == 6 => Operation::Preview(
                web_preview::Command::parse(
                    web_preview::Method::parse(name)?,
                    fields.get("params")?.clone(),
                )
                .ok()?,
            ),
            name if fields.len() == 5 => Operation::Display(display::Operation::parse(name)?),
            _ => return None,
        };
        Some(Self {
            target: target(&message)?,
            capability: Capability::parse(fields.get("capability")?.as_str()?)?,
            operation,
        })
    }

    pub fn encode(&self) -> Vec<u8> {
        let operation = match &self.operation {
            Operation::Status => "status",
            Operation::Split { .. } => "split",
            Operation::AgentReport(_) => "agent_report",
            Operation::AgentUsageReport(_) => "agent_usage_report",
            Operation::CursorUsageReport(_) => "cursor_usage_report",
            Operation::CursorChildReport(_) => "cursor_child_report",
            Operation::AgentSessionNotes => "agent_session_notes",
            Operation::AgentSessionTodos => "agent_session_todos",
            Operation::ApprovalReply(_) => approval_reply::OPERATION,
            Operation::Ask => "ask",
            Operation::Display(operation) => operation.header(),
            Operation::Preview(command) => command.method().as_str(),
            Operation::PreviewOpen(_) => web_preview::pane_open::METHOD,
            Operation::ProjectRead => "operator_project_read",
            Operation::ProjectList => "operator_project_list",
            Operation::ProjectSearch => "operator_project_search",
            Operation::ProjectEditRead => "operator_project_edit_read",
            Operation::ProjectEditSave => "operator_project_edit_save",
            Operation::ProjectEditStatus => "operator_project_edit_status",
            Operation::ProjectExecStart => "operator_project_exec_start",
            Operation::ProjectExecStatus => "operator_project_exec_status",
            Operation::ProjectExecCancel => "operator_project_exec_cancel",
            Operation::ProjectGitStatus => "operator_project_git_status",
            Operation::ProjectGitHistory => "operator_project_git_history",
            Operation::ProjectGitWorktreeDiff => "operator_project_git_worktree_diff",
            Operation::ProjectGitCommitDiff => "operator_project_git_commit_diff",
            Operation::ProjectSkill => "operator_project_skill",
            Operation::ProjectMemoryObserve => "operator_project_memory_observe",
            Operation::ProjectMemoryWrite => "operator_project_memory_write",
        };
        let mut message = value!({
            "version": 1, "operation": operation, "pane_id": self.target.pane_id.to_string(),
            "run_id": self.target.run_id.to_string(), "capability": self.capability.encode(),
        });
        match &self.operation {
            Operation::Split { direction, session } => {
                message["direction"] = value!(direction.as_str());
                message["session"] = value!(session);
            }
            Operation::AgentReport(event) => message["event"] = event.encode(),
            Operation::AgentUsageReport(report) => {
                message["report"] = serde_json::to_value(report).expect("report serialization")
            }
            Operation::CursorUsageReport(report) => message["report"] = report.wire(),
            Operation::CursorChildReport(report) => message["report"] = report.wire(),
            Operation::ApprovalReply(request) => message["params"] = request.parameters(),
            Operation::Preview(command) => message["params"] = command.params(),
            Operation::PreviewOpen(request) => message["params"] = request.params(),
            _ => {}
        }
        encode(message)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Failure {
    InvalidRequest,
    Unauthorized,
    StalePane,
    Busy,
    Unavailable,
    NotFound,
    Conflict,
    OutcomeUnknown,
}

impl Failure {
    pub fn code(self) -> &'static str {
        match self {
            Self::InvalidRequest => "invalid_request",
            Self::Unauthorized => "unauthorized",
            Self::StalePane => "stale_pane",
            Self::Busy => "busy",
            Self::Unavailable => "unavailable",
            Self::NotFound => "not_found",
            Self::Conflict => "conflict",
            Self::OutcomeUnknown => "outcome_unknown",
        }
    }

    pub fn from_code(code: &str) -> Option<Self> {
        Some(match code {
            "invalid_request" => Self::InvalidRequest,
            "unauthorized" => Self::Unauthorized,
            "stale_pane" => Self::StalePane,
            "busy" => Self::Busy,
            "unavailable" => Self::Unavailable,
            "not_found" => Self::NotFound,
            "conflict" => Self::Conflict,
            "outcome_unknown" => Self::OutcomeUnknown,
            _ => return None,
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reply {
    Running(Target),
    Split(Target),
    ReportAccepted(Target),
    Rejected(Failure),
}

impl Reply {
    pub fn parse(line: &[u8]) -> Option<Self> {
        let message = parse_line(line)?;
        let fields = message.as_object()?;
        if fields.len() != 2 {
            return None;
        }
        if let Some(result) = fields.get("result") {
            let fields = result.as_object()?;
            if fields.len() != 3 {
                return None;
            }
            let target = target(result)?;
            if fields.get("status").and_then(Value::as_str) == Some("running") {
                return Some(Self::Running(target));
            }
            if fields.get("split").and_then(Value::as_bool) == Some(true) {
                return Some(Self::Split(target));
            }
            return (fields.get("accepted").and_then(Value::as_bool) == Some(true))
                .then_some(Self::ReportAccepted(target));
        }
        let error = fields.get("error")?.as_object()?;
        if error.len() != 1 {
            return None;
        }
        Some(Self::Rejected(Failure::from_code(
            error.get("code")?.as_str()?,
        )?))
    }

    pub fn encode(self) -> Vec<u8> {
        match self {
            Self::Running(target) => encode(value!({
                "version": 1, "result": {
                    "pane_id": target.pane_id.to_string(), "run_id": target.run_id.to_string(), "status": "running",
                }
            })),
            Self::Split(target) => encode(value!({
                "version": 1, "result": {
                    "pane_id": target.pane_id.to_string(), "run_id": target.run_id.to_string(), "split": true,
                }
            })),
            Self::ReportAccepted(target) => encode(value!({
                "version": 1, "result": {
                    "pane_id": target.pane_id.to_string(), "run_id": target.run_id.to_string(), "accepted": true,
                }
            })),
            Self::Rejected(failure) => {
                encode(value!({"version": 1, "error": {"code": failure.code()}}))
            }
        }
    }
}

fn parse_line(line: &[u8]) -> Option<Value> {
    if line.len() > LINE_BYTES {
        return None;
    }
    let raw = line.strip_suffix(b"\n")?;
    if raw.contains(&b'\n') {
        return None;
    }
    let message = json::parse(
        raw,
        Limits {
            input_bytes: LINE_BYTES,
            output_bytes: LINE_BYTES,
            max_depth: 4,
            // Three bounded quota objects exceed the older 16-node budget.
            max_nodes: 32,
        },
    )
    .ok()?;
    (message.get("version")?.as_u64()? == 1).then_some(message)
}

fn target(value: &Value) -> Option<Target> {
    Some(Target {
        pane_id: parse_id(value.get("pane_id")?.as_str()?)?,
        run_id: parse_id(value.get("run_id")?.as_str()?)?,
    })
}

fn encode(message: Value) -> Vec<u8> {
    let mut line = message.to_string().into_bytes();
    line.push(b'\n');
    line
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::agent_report::{Engine, InputActivity, SessionId, Source};
    use crate::subagent_report as child;

    fn fixture() -> Request {
        Request::status(
            Target {
                pane_id: parse_id("3aca9f7e-b179-4c0f-b9b7-5c3bc09b6eba").unwrap(),
                run_id: parse_id("507dc925-a55b-4771-95db-56b52d4a2196").unwrap(),
            },
            Capability::new([0xad; CAPABILITY_BYTES]),
        )
    }

    #[test]
    fn split_requires_both_credentials_and_a_fixed_direction() {
        let mut sent = fixture();
        let session = "A".repeat(43);
        sent.operation = Operation::Split {
            direction: SplitDirection::Down,
            session: session.clone(),
        };
        let line = sent.encode();
        let decoded = Request::parse(&line).unwrap();
        assert_eq!(decoded.target, sent.target);
        assert_eq!(decoded.capability.bytes(), sent.capability.bytes());
        assert!(matches!(decoded.operation, Operation::Split {
            direction: SplitDirection::Down, session: decoded
        } if decoded == session));

        let message = parse_line(&line).unwrap();
        for field in ["capability", "session", "direction"] {
            let mut invalid = message.clone();
            invalid.as_object_mut().unwrap().remove(field);
            assert!(Request::parse(&encode(invalid)).is_none());
        }
        let mut invalid = message;
        invalid["direction"] = value!("left");
        assert!(Request::parse(&encode(invalid)).is_none());
        let reply = Reply::Split(Target {
            pane_id: Uuid::from_u128(1),
            run_id: Uuid::from_u128(2),
        });
        let line = reply.encode();
        assert_eq!(Reply::parse(&line), Some(reply));
        let response = String::from_utf8(line).unwrap();
        assert!(!response.contains("capability") && !response.contains("session"));
    }

    #[test]
    fn request_and_reply_round_trip_without_returning_the_capability() {
        let sent = fixture();
        let decoded = Request::parse(&sent.encode()).unwrap();
        assert_eq!(decoded.target, sent.target);
        assert_eq!(decoded.capability.bytes(), sent.capability.bytes());
        assert!(matches!(decoded.operation, Operation::Status));
        let reply = Reply::Running(sent.target);
        let line = reply.encode();
        assert_eq!(Reply::parse(&line), Some(reply));
        assert!(!String::from_utf8(line).unwrap().contains("capability"));
        for failure in [
            Failure::InvalidRequest,
            Failure::Unauthorized,
            Failure::StalePane,
            Failure::Busy,
            Failure::Unavailable,
            Failure::NotFound,
            Failure::Conflict,
            Failure::OutcomeUnknown,
        ] {
            let reply = Reply::Rejected(failure);
            assert_eq!(Reply::parse(&reply.encode()), Some(reply));
        }
    }

    #[test]
    fn project_headers_are_closed_and_contain_only_the_existing_pane_credentials() {
        for operation in [
            Operation::ProjectEditRead,
            Operation::ProjectEditSave,
            Operation::ProjectEditStatus,
            Operation::ProjectExecStart,
            Operation::ProjectExecStatus,
            Operation::ProjectExecCancel,
            Operation::ProjectGitStatus,
            Operation::ProjectGitHistory,
            Operation::ProjectGitWorktreeDiff,
            Operation::ProjectGitCommitDiff,
            Operation::ProjectSkill,
            Operation::ProjectMemoryObserve,
            Operation::ProjectMemoryWrite,
        ] {
            let mut request = fixture();
            request.operation = operation;
            let encoded = request.encode();
            let parsed = Request::parse(&encoded).unwrap();
            assert!(parsed.operation.is_operator_project());
            assert_eq!(parsed.encode(), encoded);
            let mut fields: Value = serde_json::from_slice(&encoded).unwrap();
            fields["path"] = value!("note.md");
            assert!(Request::parse(&encode(fields)).is_none());
        }
        assert!(!Operation::Status.is_operator_project());
        assert!(!Operation::Ask.is_operator_project());
    }

    #[test]
    fn input_activity_is_a_closed_local_report_without_payload() {
        for state in [InputActivity::Waiting, InputActivity::Resumed] {
            let mut request = fixture();
            request.operation = Operation::AgentReport(Event::InputActivity {
                engine: Engine::Claude,
                session: SessionId::parse("parent_a").unwrap(),
                state,
            });
            let encoded = request.encode();
            assert!(matches!(
                Request::parse(&encoded).unwrap().operation,
                Operation::AgentReport(Event::InputActivity { engine: Engine::Claude, session, state: decoded })
                if decoded == state && session.as_str() == "parent_a"
            ));
            let mut value: Value = serde_json::from_slice(&encoded).unwrap();
            value["event"]["prompt"] = serde_json::json!("must not be transported");
            assert!(Request::parse(&encode(value.clone())).is_none());
            value["event"].as_object_mut().unwrap().remove("prompt");
            for invalid in [Value::Null, serde_json::json!("ready"), Value::Bool(true)] {
                value["event"]["state"] = invalid;
                assert!(Request::parse(&encode(value.clone())).is_none());
            }
        }
    }

    #[test]
    fn agent_report_has_a_distinct_bounded_and_strict_wire_shape() {
        let mut request = fixture();
        let session = "s".repeat(128);
        request.operation = Operation::AgentReport(Event::Start {
            engine: Engine::Codex,
            session: SessionId::parse(&session).unwrap(),
            source: Source::Resume,
        });
        let line = String::from_utf8(request.encode()).unwrap();
        assert!(line.len() <= LINE_BYTES);
        let decoded = Request::parse(line.as_bytes()).unwrap();
        assert_eq!(decoded.target, request.target);
        assert!(matches!(decoded.operation,
            Operation::AgentReport(Event::Start { engine: Engine::Codex, source: Source::Resume, session: id })
                if id.as_str() == session));
        for (original, replacement) in [
            ("agent_report", "status"),
            ("\"engine\":\"codex\"", "\"engine\":\"unknown\""),
            ("\"engine\":\"codex\"", "\"engine\":\"codex\",\"pid\":1"),
            (
                "\"engine\":\"codex\"",
                "\"engine\":\"claude\",\"engine\":\"codex\"",
            ),
            ("\"source\":\"resume\"", "\"source\":null"),
            ("\"source\":\"resume\",", ""),
            ("\"type\":\"start\"", "\"type\":\"end\""),
            ("\"version\":1", "\"version\":2"),
            ("\"version\":1", "\"version\":1,\"extra\":null"),
        ] {
            assert!(line.contains(original));
            assert!(
                Request::parse(line.replace(original, replacement).as_bytes()).is_none(),
                "replacement must be rejected: {replacement}"
            );
        }
        assert!(Request::parse(line.replace(&session, &"s".repeat(129)).as_bytes()).is_none());

        request.operation = Operation::AgentReport(Event::End {
            engine: Engine::Claude,
            session: SessionId::parse("other_session").unwrap(),
        });
        assert!(
            matches!(Request::parse(&request.encode()).unwrap().operation,
            Operation::AgentReport(Event::End { engine: Engine::Claude, session }) if session.as_str() == "other_session")
        );
        let reply = Reply::ReportAccepted(request.target);
        let line = String::from_utf8(reply.encode()).unwrap();
        assert_eq!(Reply::parse(line.as_bytes()), Some(reply));
        assert!(!line.contains("other_session") && !line.contains("capability"));
        for replacement in [
            "\"accepted\":false",
            "\"accepted\":1",
            "\"accepted\":true,\"status\":\"running\"",
        ] {
            assert!(
                Reply::parse(line.replace("\"accepted\":true", replacement).as_bytes()).is_none()
            );
        }
    }

    #[test]
    fn request_rejects_unknown_duplicate_or_noncanonical_inputs() {
        let valid = String::from_utf8(fixture().encode()).unwrap();
        for (old, new) in [
            ("\"version\":1", "\"version\":2"),
            ("\"version\":1", "\"version\":1.0"),
            ("\"version\":1", "\"version\":1,\"version\":1"),
            ("\"version\":1", "\"version\":1,\"extra\":null"),
            ("\"operation\":\"status\"", "\"operation\":\"input\""),
            (
                "3aca9f7e-b179-4c0f-b9b7-5c3bc09b6eba",
                "3ACA9F7E-B179-4C0F-B9B7-5C3BC09B6EBA",
            ),
            (
                "507dc925-a55b-4771-95db-56b52d4a2196",
                "00000000-0000-0000-0000-000000000000",
            ),
        ] {
            assert!(valid.contains(old));
            assert!(Request::parse(valid.replace(old, new).as_bytes()).is_none());
        }
        let invalid = fixture();
        let bad_capability = invalid.capability.encode().to_ascii_uppercase();
        let noncanonical = valid.replace(&invalid.capability.encode(), &bad_capability);
        assert!(Request::parse(noncanonical.as_bytes()).is_none());
        let mut oversized = valid.trim_end().as_bytes().to_vec();
        oversized.resize(LINE_BYTES, b' ');
        oversized.push(b'\n');
        assert!(Request::parse(&oversized).is_none());
        oversized.remove(LINE_BYTES - 1);
        assert!(Request::parse(&oversized).is_some());
        assert!(Request::parse(valid.trim_end().as_bytes()).is_none());
        assert!(Request::parse(format!("{valid}{valid}").as_bytes()).is_none());
        assert!(Request::parse(&[0xff, b'\n']).is_none());
    }

    #[test]
    fn reply_rejects_ambiguous_success_or_unknown_failure() {
        for input in [
            "{\"version\":1,\"result\":{},\"error\":{\"code\":\"busy\"}}\n",
            "{\"version\":1,\"error\":{\"code\":\"new_error\"}}\n",
            "{\"version\":1,\"error\":{\"code\":\"busy\",\"message\":\"details\"}}\n",
            "{\"version\":1,\"error\":{\"code\":\"busy\",\"code\":\"unavailable\"}}\n",
        ] {
            assert!(Reply::parse(input.as_bytes()).is_none());
        }
        let bad_status = String::from_utf8(Reply::Running(fixture().target).encode())
            .unwrap()
            .replace("running", "stopped");
        assert!(Reply::parse(bad_status.as_bytes()).is_none());
        let name = socket_name(fixture().target.run_id);
        assert!(valid_socket_name(&name));
        assert!(!valid_socket_name(&format!("/{name}")));
        assert!(!valid_socket_name(&name.to_ascii_uppercase()));
    }

    #[test]
    fn child_report_accepts_the_maximum_fields_and_only_the_claude_shape() {
        let mut request = fixture();
        let child_id = "x".repeat(128);
        let kind = "\"".repeat(64);
        let parent = || SessionId::parse(&"a".repeat(128)).unwrap();
        let id = || child::Id::parse(&child_id).unwrap();
        request.operation = Operation::AgentReport(Event::Subagent {
            session: parent(),
            event: child::Event::Start {
                id: id(),
                kind: child::Kind::parse(&kind).unwrap(),
            },
        });
        let line = String::from_utf8(request.encode()).unwrap();
        assert!(line.len() <= LINE_BYTES);
        assert!(matches!(
            Request::parse(line.as_bytes()).unwrap().operation,
            Operation::AgentReport(Event::Subagent { session, event: child::Event::Start { id, kind: decoded } })
                if id.as_str() == child_id && decoded.as_str() == kind && session == parent()
        ));
        for (field, replacement) in [
            ("\"engine\":\"claude\"", "\"engine\":\"codex\""),
            ("\"type\":\"subagent_start\"", "\"type\":\"subagent_stop\""),
            ("\"agent_id\":", "\"extra\":"),
            ("\"agent_id\":", "\"agent_id\":\"other\",\"agent_id\":"),
        ] {
            assert!(Request::parse(line.replace(field, replacement).as_bytes()).is_none());
        }
        request.operation = Operation::AgentReport(Event::Subagent {
            session: parent(),
            event: child::Event::Stop { id: id() },
        });
        assert!(matches!(
            Request::parse(&request.encode()).unwrap().operation,
            Operation::AgentReport(Event::Subagent { event: child::Event::Stop { id }, .. })
                if id.as_str() == child_id
        ));
    }
}
