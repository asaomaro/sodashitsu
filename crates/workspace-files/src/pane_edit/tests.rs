use super::*;
use crate::{Effect, ErrorCode};

fn identifier(suffix: u8) -> Id {
    Id::parse(&format!("3aca9f7e-b179-4c0f-b9b7-5c3bc09b6e{suffix:02x}")).unwrap()
}

fn save(path: FilePath, text: Text) -> Request {
    Request::Save {
        path,
        document_id: identifier(1),
        version: Version::of(b"previous"),
        text,
    }
}

#[test]
fn edit_lines_keep_worst_case_body_within_only_the_two_large_budgets() {
    let text = Text::try_from("\x1b".repeat(limits::TEXT_BYTES)).unwrap();
    let path = path(&"\"".repeat(PATH_BYTES)).unwrap();
    let version = Version::of(text.as_str().as_bytes());
    let read = Request::Read(path.clone());
    let save = save(path.clone(), text.clone());
    let save_line = save.encode().unwrap();
    assert!(save_line.len() > limits::TEXT_BYTES * 6);
    assert_eq!(Request::parse(Kind::Save, &save_line), Some(save));
    assert!(Request::parse(Kind::Read, &save_line).is_none());
    assert!(Request::parse(Kind::Status, &save_line).is_none());

    let reply = Reply::Read {
        path,
        document_id: Some(identifier(1)),
        version,
        text: text.clone(),
    };
    let reply_line = reply.encode_for(&read).unwrap();
    assert!(reply_line.len() > limits::TEXT_BYTES * 6);
    assert!(matches!(
        Reply::parse_for(&read, &reply_line),
        Some(Reply::Read { text: received, .. }) if received == text
    ));
    assert!(Reply::parse_for(&read, &reply_line[..reply_line.len() - 1]).is_none());
    assert!(Kind::Status.reply_line_bytes() < reply_line.len());
    assert!(Kind::Save.reply_line_bytes() < reply_line.len());
}

#[test]
fn edit_payloads_reject_unexpected_fields_duplicate_keys_and_invalid_values() {
    assert!(path("../note").is_none());
    assert!(path(".git/config").is_none());
    assert!(path(&"a".repeat(PATH_BYTES + 1)).is_none());
    let valid = path("note").unwrap();
    let line = br#"{"version":1,"path":"note","path":"other"}"#;
    assert!(Request::parse(Kind::Read, &[line.as_slice(), b"\n"].concat()).is_none());
    let line = br#"{"version":1,"path":"note","extra":[]}"#;
    assert!(Request::parse(Kind::Read, &[line.as_slice(), b"\n"].concat()).is_none());
    let mut line = save(valid.clone(), Text::parse("").unwrap())
        .encode()
        .unwrap();
    let mut value = parse_line(&line, Kind::Save.request_line_bytes()).unwrap();
    value["text"] = json!("x".repeat(limits::TEXT_BYTES + 1));
    assert!(
        Request::parse(
            Kind::Save,
            &encode_line(&value, Kind::Save.request_line_bytes()).unwrap()
        )
        .is_none()
    );
    line = encode_line(
        &json!({"version":2,"path":"note"}),
        Kind::Read.request_line_bytes(),
    )
    .unwrap();
    assert!(Request::parse(Kind::Read, &line).is_none());

    let readonly = Reply::Read {
        path: valid.clone(),
        document_id: None,
        version: Version::of(b""),
        text: Text::parse("").unwrap(),
    };
    let read = Request::Read(valid);
    let good = readonly.encode_for(&read).unwrap();
    let mut value = parse_line(&good, Kind::Read.reply_line_bytes()).unwrap();
    value["result"]["text"] = json!("altered");
    let tampered = encode_line(&value, Kind::Read.reply_line_bytes()).unwrap();
    assert!(Reply::parse_for(&read, &tampered).is_none());
    value["result"]["text"] = json!("");
    value["result"]
        .as_object_mut()
        .unwrap()
        .remove("document_id");
    assert!(
        Reply::parse_for(
            &read,
            &encode_line(&value, Kind::Read.reply_line_bytes()).unwrap()
        )
        .is_none()
    );
    assert!(Reply::parse_for(&Request::Read(path("other").unwrap()), &good).is_none());
}

#[test]
fn edit_status_correlates_the_document_path_and_successful_version() {
    let path = path("note").unwrap();
    let now = Text::parse("new\r\n日本語").unwrap();
    let write = save(path.clone(), now.clone());
    let accepted = WriteStatus::new(
        identifier(1),
        path.clone(),
        State::Saved,
        Effect::Replaced,
        false,
        None,
        Some(Version::of(now.as_str().as_bytes())),
    )
    .unwrap();
    let line = Reply::Status(accepted).encode_for(&write).unwrap();
    let status = Request::Status {
        path: path.clone(),
        document_id: identifier(1),
    };
    assert!(matches!(
        Reply::parse_for(&status, &line),
        Some(Reply::Status(status)) if *status.state() == State::Saved
    ));
    let wrong_id = Request::Status {
        path: path.clone(),
        document_id: identifier(2),
    };
    assert!(Reply::parse_for(&wrong_id, &line).is_none());
    let different_content = save(path.clone(), Text::parse("different").unwrap());
    assert!(Reply::parse_for(&different_content, &line).is_none());
    let idle = WriteStatus::new(
        identifier(1),
        path.clone(),
        State::Idle,
        Effect::None,
        false,
        None,
        None,
    )
    .unwrap();
    assert!(Reply::Status(idle).encode_for(&write).is_none());
    let unknown = WriteStatus::new(
        identifier(1),
        path,
        State::Unknown,
        Effect::Unknown,
        false,
        Some(ErrorCode::FileResultUnknown),
        None,
    )
    .unwrap();
    let unknown = Reply::Status(unknown).encode_for(&status).unwrap();
    assert!(matches!(
        Reply::parse_for(&status, &unknown),
        Some(Reply::Status(status)) if *status.effect() == Effect::Unknown
    ));
}
