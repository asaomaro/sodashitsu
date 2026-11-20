use super::*;
use serde_json::Value;

const WORKSPACE: &str = "10000000-0000-4000-8000-000000000001";
const REQUEST: &str = "10000000-0000-4000-8000-000000000002";
const RUN: &str = "10000000-0000-4000-8000-000000000003";
const EXEC: &str = "10000000-0000-4000-8000-000000000004";
const OTHER: &str = "10000000-0000-4000-8000-000000000005";

fn request(operation: Operation) -> Request {
    Request {
        expected_input: None,
        scope: Scope {
            workspace_id: Id::parse(WORKSPACE).unwrap(),
            request_id: Id::parse(REQUEST).unwrap(),
            run_id: Id::parse(RUN).unwrap(),
        },
        claim: Claim::new([9; 32]).unwrap(),
        exec_id: Id::parse(EXEC).unwrap(),
        operation,
    }
}

fn start(command: String, directory: &str) -> Request {
    request(Operation::Start {
        command: CommandText::new(command.into_boxed_str()).unwrap(),
        directory: RelativePath::parse(directory).unwrap(),
        timeout: Timeout::from_millis(300_000).unwrap(),
    })
}

fn parse_value(kind: Kind, value: &Value) -> Result<Request> {
    Request::parse(kind, &serde_json::to_vec(value).unwrap())
}

fn output(text: String) -> Output {
    Output {
        stdout: text.clone(),
        stderr: text,
        stdout_truncated: true,
        stderr_truncated: false,
    }
}

#[test]
fn guarded_followup_retains_a_canonical_start_input_hash() {
    let mut status = request(Operation::Status);
    let digest = Version::of(b"example input");
    status.expected_input = Some(digest.clone());
    let encoded = status.encode().unwrap();
    let parsed = Request::parse(Kind::Status, encoded.as_bytes()).unwrap();
    assert_eq!(parsed.expected_input, Some(digest));
    let mut bad: Value = serde_json::from_str(&encoded).unwrap();
    for value in [json!(null), json!("short"), json!("A".repeat(64))] {
        bad["expected_input"] = value;
        assert!(parse_value(Kind::Status, &bad).is_err());
    }
    let mut start = start("exit 0".into(), "");
    start.expected_input = status.expected_input;
    assert!(start.encode().is_err());
}

#[test]
fn starts_cover_paths_exact_commands_and_control_escape_at_limits() {
    let command = format!("x{}", "\u{1}".repeat(COMMAND_BYTES - 1));
    for directory in [
        "".to_owned(),
        "nested/日本語".to_owned(),
        "\"".repeat(files::limits::PATH_BYTES),
    ] {
        let original = start(command.clone(), &directory);
        let bytes = original.encode().unwrap();
        let parsed = Request::parse(Kind::Start, bytes.as_bytes()).unwrap();
        assert_eq!(parsed.exec_id, original.exec_id);
        assert!(parsed.scope == original.scope);
        assert_eq!(parsed.claim.bytes(), original.claim.bytes());
        let Operation::Start {
            command: parsed,
            directory: path,
            timeout,
        } = parsed.operation
        else {
            panic!("expected a parsed start");
        };
        assert_eq!(parsed.as_str(), command);
        assert_eq!(path.as_str(), directory);
        assert_eq!(timeout.duration(), MAX_TIMEOUT);
        assert!(!format!("{parsed:?}").contains(&command));
    }
    for kind in [Kind::Start, Kind::Status, Kind::Cancel] {
        assert_eq!(Kind::from_path(kind.path()), Some(kind));
    }
}

#[test]
fn start_rejects_noncanonical_inputs_and_control_calls_reject_start_fields() {
    let base = start("printf result".into(), "sub").encode().unwrap();
    let base: Value = serde_json::from_str(&base).unwrap();
    for (key, value, expected) in [
        ("command", json!(" \n "), Error::Invalid),
        ("command", json!("printf\0hidden"), Error::Invalid),
        (
            "command",
            json!("犬".repeat(COMMAND_BYTES / 3 + 1)),
            Error::Limit,
        ),
        ("directory", json!("../other"), Error::Invalid),
        ("directory", Value::Null, Error::Invalid),
        ("timeout_ms", json!(0), Error::Invalid),
        ("timeout_ms", json!(300_001), Error::Invalid),
        ("timeout_ms", json!(1.5), Error::Invalid),
        ("exec_id", json!("10000000"), Error::Invalid),
        (
            "exec_id",
            json!("00000000-0000-0000-0000-000000000000"),
            Error::Invalid,
        ),
        ("claim", json!("0".repeat(64)), Error::Invalid),
    ] {
        let mut altered = base.clone();
        altered[key] = value;
        assert_eq!(
            parse_value(Kind::Start, &altered).err(),
            Some(expected),
            "{key}"
        );
    }
    assert_eq!(parse_value(Kind::Cancel, &base).err(), Some(Error::Invalid));
    for (kind, operation) in [
        (Kind::Status, Operation::Status),
        (Kind::Cancel, Operation::Cancel),
    ] {
        let bytes = request(operation).encode().unwrap();
        let parsed = Request::parse(kind, bytes.as_bytes()).unwrap();
        assert_eq!(parsed.operation.kind(), kind);
        let duplicate = format!(r#"{{"exec_id":"{OTHER}",{}"#, &bytes[1..]);
        assert_eq!(
            Request::parse(kind, duplicate.as_bytes()).err(),
            Some(Error::Invalid)
        );
        let bigger = " ".repeat(kind.request_bytes()) + &bytes;
        assert_eq!(
            Request::parse(kind, bigger.as_bytes()).err(),
            Some(Error::Limit)
        );
    }
}

#[test]
fn replies_roundtrip_full_bounded_output_and_correlate_every_id() {
    let original = request(Operation::Status);
    for result in [
        State::Accepted,
        State::Exited {
            code: 17,
            output: output("\0".repeat(OUTPUT_BYTES)),
        },
        State::Signalled {
            signal: 15,
            output: output("\u{fffd}".repeat(OUTPUT_BYTES)),
        },
        State::Cancelled {
            output: output("out".into()),
        },
        State::TimedOut {
            output: output("out".into()),
        },
        State::StartFailed,
        State::CaptureFailed,
        State::CleanupFailed,
        State::ResultExpired,
    ] {
        let expected = Reply {
            scope: original.scope,
            exec_id: original.exec_id,
            result,
        };
        let wire = expected.encode_for(&original).unwrap();
        let parsed = Reply::parse_for(&original, wire.as_bytes()).unwrap();
        assert!(parsed.result == expected.result);
        for key in ["workspace_id", "request_id", "run_id", "exec_id"] {
            let mut value: Value = serde_json::from_str(&wire).unwrap();
            value[key] = json!(OTHER);
            let changed = serde_json::to_vec(&value).unwrap();
            assert_eq!(
                Reply::parse_for(&original, &changed).err(),
                Some(Error::Invalid),
                "{key}"
            );
        }
    }
}

#[test]
fn replies_refuse_invalid_status_shape_signal_and_output_size() {
    let original = request(Operation::Status);
    let mut result = Reply {
        scope: original.scope,
        exec_id: original.exec_id,
        result: State::Accepted,
    };
    let encoded = result.encode_for(&original).unwrap();
    let mut changed: Value = serde_json::from_str(&encoded).unwrap();
    for shape in [
        json!({"status":"accepted","code":0}),
        json!({"status":"exited","code":0}),
        json!({"status":"unknown"}),
    ] {
        changed["result"] = shape;
        let wire = serde_json::to_vec(&changed).unwrap();
        assert_eq!(
            Reply::parse_for(&original, &wire).err(),
            Some(Error::Invalid)
        );
    }
    result.result = State::Signalled {
        signal: 0,
        output: output(String::new()),
    };
    assert_eq!(result.encode_for(&original), Err(Error::Invalid));
    for text in [
        "x".repeat(OUTPUT_BYTES + 1),
        "\u{fffd}".repeat(OUTPUT_BYTES + 1),
    ] {
        result.result = State::TimedOut {
            output: output(text),
        };
        assert_eq!(result.encode_for(&original), Err(Error::Limit));
        changed["result"] = serde_json::to_value(&result.result).unwrap();
        let wire = serde_json::to_vec(&changed).unwrap();
        assert_eq!(Reply::parse_for(&original, &wire).err(), Some(Error::Limit));
    }
}
