use super::*;
use sodashitsu_protocol::work_memory::{ContentVersion, Name, Reply, TEXT_BYTES, Text};

fn id(last: usize) -> Id {
    Id::parse(&format!("10000000-0000-4000-8000-{last:012}")).unwrap()
}

fn request(action: Action) -> Request {
    Request {
        scope: Scope {
            workspace_id: id(1),
            request_id: id(2),
            run_id: id(3),
        },
        operation_id: id(4),
        claim: Claim::new([17; 32]).unwrap(),
        action: Arc::new(action),
    }
}

fn note() -> Name {
    Name::new("handoff.md".to_owned()).unwrap()
}

#[test]
fn project_memory_scopes_maximum_escaped_write_and_canonical_version() {
    let payload = "\x1b".repeat(TEXT_BYTES);
    let write = request(Action::Write {
        name: note(),
        text: Text::new(payload.clone()).unwrap(),
        expected_version: None,
    });
    let raw = write.encode().unwrap();
    assert!(raw.len() > SMALL_BYTES && raw.len() < LARGE_BYTES);
    let decoded = Request::parse(Kind::Write, raw.as_bytes()).unwrap();
    let Action::Write {
        name,
        text,
        expected_version: None,
    } = &*decoded.action
    else {
        panic!("expected creation with null internal expected_version");
    };
    assert_eq!(decoded.operation_id, write.operation_id);
    assert_eq!(name.as_str(), "handoff.md");
    assert_eq!(text.as_str(), payload);
    assert!(matches!(
        Request::parse(Kind::Observe, raw.as_bytes()),
        Err(Error::Limit)
    ));
    let mut raw: Value = serde_json::from_str(&raw).unwrap();
    raw["text"] = json!(format!("{payload}a"));
    assert!(matches!(
        Request::parse(Kind::Write, raw.to_string().as_bytes()),
        Err(Error::Limit)
    ));
    raw["text"] = json!("allowed");
    raw["pane_id"] = json!(id(8));
    assert!(matches!(
        Request::parse(Kind::Write, raw.to_string().as_bytes()),
        Err(Error::Invalid)
    ));
    raw.as_object_mut().unwrap().remove("pane_id");
    raw["expected_version"] = json!("A".repeat(64));
    assert!(matches!(
        Request::parse(Kind::Write, raw.to_string().as_bytes()),
        Err(Error::Invalid)
    ));
}

#[test]
fn project_memory_correlates_replies_and_known_refusal() {
    let text = "B-only memo";
    let read = request(Action::Read { name: note() });
    let reply = Ok(Reply::Read {
        name: note(),
        text: Text::new(text.to_owned()).unwrap(),
        content_version: ContentVersion::new(Version::of(text.as_bytes()).as_str().to_owned())
            .unwrap(),
    });
    let raw = encode_reply(&read, &reply).unwrap();
    assert!(!raw.contains("claim"));
    assert!(matches!(
        parse_reply(&read, raw.as_bytes()),
        Ok(Ok(Reply::Read { text: body, .. })) if body.as_str() == text
    ));
    for (field, other) in [
        ("workspace_id", json!(id(5))),
        ("request_id", json!(id(5))),
        ("run_id", json!(id(5))),
        ("operation_id", json!(id(5))),
        ("action", json!("write")),
        ("name", json!("other.md")),
    ] {
        let mut value: Value = serde_json::from_str(&raw).unwrap();
        value[field] = other;
        assert!(
            matches!(
                parse_reply(&read, value.to_string().as_bytes()),
                Err(Error::Invalid)
            ),
            "{field}"
        );
    }
    let mut value: Value = serde_json::from_str(&raw).unwrap();
    value["result"]["ok"]["text"] = json!("replacement");
    assert!(matches!(
        parse_reply(&read, value.to_string().as_bytes()),
        Err(Error::Invalid)
    ));

    let write = request(Action::Write {
        name: note(),
        text: Text::new(text.to_owned()).unwrap(),
        expected_version: None,
    });
    for reason in [
        Failure::Conflict,
        Failure::ResourceLimit,
        Failure::OutcomeUnknown,
    ] {
        let raw = encode_reply(&write, &Err(reason)).unwrap();
        assert!(matches!(parse_reply(&write, raw.as_bytes()), Ok(Err(found)) if found == reason));
    }
    assert!(matches!(
        encode_reply(&read, &Err(Failure::OutcomeUnknown)),
        Err(Error::Invalid)
    ));
    let mismatched = Ok(Reply::Written {
        name: note(),
        content_version: ContentVersion::new(Version::of(b"wrong").as_str().to_owned()).unwrap(),
    });
    assert!(matches!(
        encode_reply(&write, &mismatched),
        Err(Error::Invalid)
    ));
}

#[test]
fn project_memory_lists_the_full_ordered_capacity_in_one_reply() {
    let query = request(Action::List);
    for count in [0, 1, sodashitsu_protocol::work_memory::FILE_COUNT] {
        let entries = (0..count)
            .map(|index| Name::new(format!("note-{index:03}.md")).unwrap())
            .collect::<Vec<_>>();
        let raw = encode_reply(&query, &Ok(Reply::Listed(entries.clone())))
            .unwrap_or_else(|error| panic!("could not encode {count} entries: {error:?}"));
        assert!(matches!(
            parse_reply(&query, raw.as_bytes()),
            Ok(Ok(Reply::Listed(parsed))) if parsed == entries
        ));
    }
}
#[test]
fn project_memory_pane_requires_one_typed_line_and_preserves_known_refusal() {
    use super::pane;
    let list = Action::List;
    let raw = pane::encode_request(&list).unwrap();
    assert!(matches!(
        pane::parse_request(Kind::Observe, &raw),
        Ok(Action::List)
    ));
    assert!(matches!(
        pane::parse_request(Kind::Write, &raw),
        Err(Error::Invalid)
    ));
    assert!(matches!(
        pane::parse_request(Kind::Observe, &raw[..raw.len() - 1]),
        Err(Error::Invalid)
    ));
    let mut second = raw.clone();
    second.extend_from_slice(&raw);
    assert!(matches!(
        pane::parse_request(Kind::Observe, &second),
        Err(Error::Invalid)
    ));
    let write = Action::Write {
        name: note(),
        text: Text::new("".into()).unwrap(),
        expected_version: None,
    };
    let raw = pane::encode_reply(&write, &Err(Failure::Conflict)).unwrap();
    assert!(matches!(
        pane::parse_reply(&write, &raw),
        Ok(Err(Failure::Conflict))
    ));
    assert!(matches!(
        pane::parse_reply(&list, &raw),
        Err(Error::Invalid)
    ));
}
