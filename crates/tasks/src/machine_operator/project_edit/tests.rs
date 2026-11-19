use super::*;

const FIRST: &str = "b7faa0ae-1ce4-4b86-a041-162387e814d0";
const SECOND: &str = "3ecdf663-4804-4d10-b924-609581e32023";

fn scope() -> Scope {
    Scope {
        workspace_id: Id::parse(FIRST).unwrap(),
        request_id: Id::parse(SECOND).unwrap(),
        run_id: Id::parse(FIRST).unwrap(),
    }
}

fn request(operation: Operation) -> Request {
    Request {
        scope: scope(),
        claim: Claim::new([77; 32]).unwrap(),
        operation,
    }
}

fn read(path: &FilePath) -> Request {
    request(Operation::Read {
        read_id: Id::parse(SECOND).unwrap(),
        path: path.clone(),
    })
}

fn read_reply(path: &FilePath, text: Text) -> Reply {
    let version = Version::of(text.as_str().as_bytes());
    Reply::Read {
        scope: scope(),
        read_id: Id::parse(SECOND).unwrap(),
        path: path.clone(),
        text,
        version,
        document_id: Some(files::Id::parse(FIRST).unwrap()),
    }
}

#[test]
fn project_edit_largest_text_fits_only_its_own_request_and_reply_budget() {
    let path = [
        "\"".repeat(255),
        "\"".repeat(255),
        "\"".repeat(255),
        "\"".repeat(252),
        "xyz".into(),
    ]
    .join("/");
    assert_eq!(path.len(), project_read::PATH_BYTES);
    let path = FilePath::parse(&path).unwrap();
    let largest_text = "\x01".repeat(files::limits::TEXT_BYTES);
    let text = Text::parse(&largest_text).unwrap();
    let save = request(Operation::Save {
        document_id: files::Id::parse(FIRST).unwrap(),
        path: path.clone(),
        version: Version::of(b"original"),
        text: text.clone(),
    });
    let encoded = save.encode().unwrap();
    assert!(encoded.len() > files::limits::TEXT_BYTES * 6);
    assert!(encoded.len() < Kind::Save.request_bytes());
    let parsed = Request::parse(Kind::Save, encoded.as_bytes()).unwrap();
    let Operation::Save {
        text: saved_text,
        path: saved_path,
        ..
    } = parsed.operation
    else {
        panic!("expected save");
    };
    assert_eq!(saved_text, text);
    assert_eq!(saved_path, path);
    assert!(Request::parse(Kind::Read, encoded.as_bytes()).is_err());
    assert!(Request::parse(Kind::Status, encoded.as_bytes()).is_err());

    let read = read(&path);
    let reply = read_reply(&path, text.clone()).encode_for(&read).unwrap();
    assert!(reply.len() > files::limits::TEXT_BYTES * 6);
    assert!(reply.len() < Kind::Read.reply_bytes());
    let Reply::Read { text: received, .. } = Reply::parse_for(&read, reply.as_bytes()).unwrap()
    else {
        panic!("expected read");
    };
    assert_eq!(received, text);
    let too_long = format!("{largest_text}\u{1}");
    let mut unsupported = serde_json::from_str::<Value>(&encoded).unwrap();
    unsupported["text"] = json!(too_long);
    let raw = serde_json::to_vec(&unsupported).unwrap();
    assert!(matches!(
        Request::parse(Kind::Save, &raw),
        Err(Error::Limit)
    ));
}

#[test]
fn project_edit_routes_and_requests_require_current_exact_fields() {
    let path = FilePath::parse("docs/note").unwrap();
    let read = read(&path);
    let valid = read.encode().unwrap();
    let parsed = Request::parse(Kind::Read, valid.as_bytes()).unwrap();
    assert!(parsed.scope == read.scope);
    assert_eq!(parsed.claim.bytes(), read.claim.bytes());
    for kind in [Kind::Read, Kind::Save, Kind::Status] {
        assert_eq!(Kind::from_path(kind.path()), Some(kind));
    }
    assert!(Kind::from_path(super::super::PATH).is_none());
    assert!(Kind::from_path(&format!("{}/", Kind::Read.path())).is_none());
    let base: Value = serde_json::from_str(&valid).unwrap();
    for (field, replacement) in [
        ("run_id", json!("00000000-0000-0000-0000-000000000000")),
        ("read_id", json!(42)),
        ("path", json!("../note")),
        ("path", json!("")),
        ("path", json!("a".repeat(1025))),
        ("claim", json!("0".repeat(64))),
        ("extra", json!(true)),
    ] {
        let mut other = base.clone();
        other[field] = replacement;
        assert!(
            Request::parse(Kind::Read, &serde_json::to_vec(&other).unwrap()).is_err(),
            "{field}"
        );
    }
    let duplicated = format!("{{\"path\":\"another\",{}", &valid[1..]);
    assert!(Request::parse(Kind::Read, duplicated.as_bytes()).is_err());
}

#[test]
fn project_edit_replies_require_the_same_scope_versions_and_document() {
    let path = FilePath::parse("docs/note").unwrap();
    let read = read(&path);
    let read_bytes = read_reply(&path, Text::parse("original").unwrap())
        .encode_for(&read)
        .unwrap();
    let mut inconsistent = read_reply(&path, Text::parse("original").unwrap());
    let Reply::Read { version, .. } = &mut inconsistent else {
        unreachable!()
    };
    *version = Version::of(b"another");
    assert!(inconsistent.encode_for(&read).is_err());
    let base: Value = serde_json::from_str(&read_bytes).unwrap();
    for (field, replacement) in [
        ("workspace_id", json!(SECOND)),
        ("request_id", json!(FIRST)),
        ("run_id", json!(SECOND)),
        ("read_id", json!(FIRST)),
        ("path", json!("docs/other")),
        ("text", json!("changed")),
        ("claim", json!("0".repeat(64))),
    ] {
        let mut other = base.clone();
        other[field] = replacement;
        assert!(
            Reply::parse_for(&read, &serde_json::to_vec(&other).unwrap()).is_err(),
            "{field}"
        );
    }
    let document_id = files::Id::parse(FIRST).unwrap();
    let reply = Reply::Status {
        scope: scope(),
        status: WriteStatus::new(
            document_id,
            path.clone(),
            files::State::Saved,
            files::Effect::Replaced,
            false,
            None,
            Some(Version::of(b"changed")),
        )
        .unwrap(),
    };
    let status = request(Operation::Status {
        document_id,
        path: path.clone(),
    });
    let status_bytes = reply.encode_for(&status).unwrap();
    for (text, accepted) in [("changed", true), ("other", false)] {
        let save = request(Operation::Save {
            document_id,
            path: path.clone(),
            version: Version::of(b"original"),
            text: Text::parse(text).unwrap(),
        });
        assert_eq!(
            Reply::parse_for(&save, status_bytes.as_bytes()).is_ok(),
            accepted
        );
        assert_eq!(reply.encode_for(&save).is_ok(), accepted);
    }
    let wrong = request(Operation::Status {
        document_id: files::Id::parse(SECOND).unwrap(),
        path,
    });
    assert!(Reply::parse_for(&status, status_bytes.as_bytes()).is_ok());
    assert!(Reply::parse_for(&wrong, status_bytes.as_bytes()).is_err());
    let mut wrong_effect: Value = serde_json::from_str(&status_bytes).unwrap();
    wrong_effect["status"]["effect"] = json!("none");
    assert!(Reply::parse_for(&status, &serde_json::to_vec(&wrong_effect).unwrap()).is_err());
}
