use super::*;
use sodashitsu_protocol::project_exec::{COMMAND_BYTES, OUTPUT_BYTES, Output};

const EXEC: &str = "10000000-0000-4000-8000-000000000001";
const OTHER: &str = "10000000-0000-4000-8000-000000000002";

fn request(operation: Operation) -> Request {
    Request {
        expected_input: None,
        exec_id: Id::parse(EXEC).unwrap(),
        operation,
    }
}

fn start(command: &str, directory: &str) -> Request {
    request(Operation::Start {
        command: CommandText::new(command.into()).unwrap(),
        directory: RelativePath::parse(directory).unwrap(),
        timeout: Timeout::from_millis(300_000).unwrap(),
    })
}

#[test]
fn panes_accept_exact_actions_and_a_full_escaped_command() {
    let command = format!("!{}", "\u{1}".repeat(COMMAND_BYTES - 1));
    let directory = "\"".repeat(crate::limits::PATH_BYTES);
    let start = start(&command, &directory);
    for (input, kind) in [
        (start, Kind::Start),
        (request(Operation::Status), Kind::Status),
        (request(Operation::Cancel), Kind::Cancel),
    ] {
        let header = kind.operation();
        assert_eq!(Kind::from_operation(&header), Some(kind));
        assert!(header.is_operator_project());
        assert_eq!(kind.changes_state(), kind != Kind::Status);
        let line = input.encode().unwrap();
        assert_eq!(line.iter().filter(|&&byte| byte == b'\n').count(), 1);
        assert!(line.len() <= kind.request_line_bytes());
        assert!(Request::parse(kind, &line).unwrap() == input);
        for other in [Kind::Start, Kind::Status, Kind::Cancel]
            .into_iter()
            .filter(|other| *other != kind)
        {
            assert!(Request::parse(other, &line).is_none());
        }
    }
    assert!(Kind::from_operation(&pane_invocation::Operation::Status).is_none());
}

#[test]
fn panes_reject_untrusted_scope_extra_lines_and_unsafe_inputs() {
    let original = start("exit 0", "a/b");
    let line = original.encode().unwrap();
    let base: Value = serde_json::from_slice(&line).unwrap();
    for (key, value) in [
        ("directory", json!("../other")),
        ("directory", json!("/abs")),
        ("timeout_ms", json!(0)),
        ("timeout_ms", json!(300_001)),
        ("command", json!("bad\0command")),
        ("exec_id", json!("00000000-0000-0000-0000-000000000000")),
        ("workspace_id", json!(OTHER)),
        ("claim", json!("injected")),
    ] {
        let mut message = base.clone();
        message[key] = value;
        let line = encode(&message, Kind::Start.request_limits()).unwrap();
        assert!(Request::parse(Kind::Start, &line).is_none(), "{key}");
    }
    assert!(Request::parse(Kind::Start, &[line.as_slice(), b"\n"].concat()).is_none());
    let extra = &line[1..];
    let duplicate = [format!("{{\"exec_id\":\"{OTHER}\",").as_bytes(), extra].concat();
    assert!(Request::parse(Kind::Start, &duplicate).is_none());
}

#[test]
fn largest_reply_fits_one_line_and_matches_the_operation_and_id() {
    let original = request(Operation::Status);
    let output = Output {
        stdout: "\0".repeat(OUTPUT_BYTES),
        stderr: "\0".repeat(OUTPUT_BYTES),
        stdout_truncated: false,
        stderr_truncated: true,
    };
    let status = Reply::State(State::Exited { code: 19, output });
    let line = original.encode_reply(&status).unwrap();
    assert!(line.len() <= REPLY_LINE_BYTES);
    assert!(!line[..line.len() - 1].contains(&b'\n'));
    assert!(original.parse_reply(&line).unwrap() == status);
    assert!(request(Operation::Cancel).parse_reply(&line).is_none());
    let other = Request {
        expected_input: None,
        exec_id: Id::parse(OTHER).unwrap(),
        operation: Operation::Status,
    };
    assert!(other.parse_reply(&line).is_none());
    let malformed = format!(
        "{{\"version\":1,\"action\":\"status\",\"exec_id\":\"{EXEC}\",\"result\":{{\"status\":\"accepted\",\"code\":19}}}}\n"
    );
    assert!(original.parse_reply(malformed.as_bytes()).is_none());
}

#[test]
fn rejections_correlate_known_unsent_and_uncertain_operations() {
    let original = start("exit 0", "");
    let other = Request {
        expected_input: None,
        exec_id: Id::parse(OTHER).unwrap(),
        operation: original.operation.clone(),
    };
    for reason in [Failure::StalePane, Failure::OutcomeUnknown] {
        let line = original.encode_reply(&Reply::Rejected(reason)).unwrap();
        assert!(original.parse_reply(&line) == Some(Reply::Rejected(reason)));
        assert!(other.parse_reply(&line).is_none());
        assert!(request(Operation::Cancel).parse_reply(&line).is_none());
        assert!(pane_invocation::Reply::parse(&line).is_none());
    }
    assert!(
        original
            .parse_reply(&pane_invocation::Reply::Rejected(Failure::OutcomeUnknown).encode())
            .is_none()
    );
}

#[test]
fn a_followup_checks_exact_start_input_without_carrying_command_text() {
    let original = start("printf A", "paired");
    let expected = original.operation.input_version().unwrap();
    assert_ne!(
        Some(&expected),
        start("printf B", "paired")
            .operation
            .input_version()
            .as_ref()
    );
    assert_ne!(
        Some(&expected),
        start("printf A", "other")
            .operation
            .input_version()
            .as_ref()
    );
    let Operation::Start {
        command, directory, ..
    } = &original.operation
    else {
        unreachable!()
    };
    assert_ne!(
        expected,
        input_version(command, directory, Timeout::from_millis(1).unwrap())
    );
    for kind in [Kind::Status, Kind::Cancel] {
        let mut bound = request(if kind == Kind::Status {
            Operation::Status
        } else {
            Operation::Cancel
        });
        bound.expected_input = Some(expected.clone());
        let line = bound.encode().unwrap();
        assert!(matches!(Request::parse(kind, &line), Some(parsed) if parsed == bound));
        assert!(!String::from_utf8(line).unwrap().contains("printf"));
    }
}

#[test]
fn rejects_lines_and_each_stream_at_their_own_limits() {
    fn overlong(mut line: Vec<u8>, length: usize) -> Vec<u8> {
        assert_eq!(line.pop(), Some(b'\n'));
        line.resize(length, b' ');
        line.push(b'\n');
        line
    }
    for request in [
        start("exit 0", ""),
        request(Operation::Status),
        request(Operation::Cancel),
    ] {
        let kind = request.operation.kind();
        assert!(
            Request::parse(
                kind,
                &overlong(request.encode().unwrap(), kind.request_line_bytes())
            )
            .is_none()
        );
        let reply = request
            .encode_reply(&Reply::State(State::Accepted))
            .unwrap();
        assert!(
            request
                .parse_reply(&overlong(reply, REPLY_LINE_BYTES))
                .is_none()
        );
    }
    let original = request(Operation::Status);
    for stdout_is_too_large in [true, false] {
        let oversized = "x".repeat(OUTPUT_BYTES + 1);
        let (stdout, stderr) = if stdout_is_too_large {
            (oversized, String::new())
        } else {
            (String::new(), oversized)
        };
        let state = State::Exited {
            code: 0,
            output: Output {
                stdout,
                stderr,
                stdout_truncated: false,
                stderr_truncated: false,
            },
        };
        let mut message = original.header();
        message["result"] = serde_json::to_value(&state).unwrap();
        let malformed = encode(&message, REPLY_LIMITS).unwrap();
        assert!(original.parse_reply(&malformed).is_none());
        assert!(original.encode_reply(&Reply::State(state)).is_none());
    }
}
