use super::*;
use sodashitsu_work_inspection::{Expiry, FilePath, Id as CandidateId, Text, Version};

fn id(n: usize) -> crate::Id {
    crate::Id::parse(&format!("10000000-0000-4000-8000-{n:012}")).unwrap()
}

fn candidate(n: usize) -> CandidateId {
    CandidateId::parse(&id(n).to_string()).unwrap()
}

fn request(operation: Operation) -> Request {
    Request {
        query: Query {
            workspace_id: id(1),
            request_id: id(2),
            run_id: id(3),
            read_id: id(4),
        },
        claim: Claim::new([17; 32]).unwrap(),
        operation,
    }
}

fn selection() -> ReadRequest {
    ReadRequest::new(
        candidate(5),
        candidate(6),
        Some(FilePath::parse("references/steps.md").unwrap()),
    )
    .unwrap()
}

#[test]
fn the_private_request_has_exact_keys_and_literal_selection() {
    let request = request(Operation::Read(selection()));
    let encoded = request.encode().unwrap();
    let roundtrip = Request::parse(encoded.as_bytes()).unwrap();
    assert!(roundtrip.query == request.query);
    let Operation::Read(read) = roundtrip.operation else {
        panic!("expected the selected item");
    };
    let expected = selection();
    assert_eq!(read.catalogue_id(), expected.catalogue_id());
    assert_eq!(read.item_id(), expected.item_id());
    assert_eq!(read.path(), expected.path());
    assert_eq!(roundtrip.claim.bytes(), request.claim.bytes());

    let original: serde_json::Value = serde_json::from_str(&encoded).unwrap();
    for key in ["scope", "target", "kind", "path"] {
        let mut input = original.clone();
        input[key] = json!("untested alternative");
        assert!(matches!(
            Request::parse(input.to_string().as_bytes()),
            Err(Error::Invalid)
        ));
    }
    for bad in [json!("../outside.md"), json!("/notes.md"), json!(false)] {
        let mut input = original.clone();
        input["selection"]["path"] = bad;
        assert!(matches!(
            Request::parse(input.to_string().as_bytes()),
            Err(Error::Invalid)
        ));
    }
    let mut missing = original;
    missing["selection"].as_object_mut().unwrap().remove("path");
    assert!(matches!(
        Request::parse(missing.to_string().as_bytes()),
        Err(Error::Invalid)
    ));
}

#[test]
fn replies_require_the_fixed_origin_operation_workspace_and_selection() {
    let list = request(Operation::List(Kind::Codex));
    let inspected = InspectReply::new(
        candidate(5),
        candidate(1),
        Kind::Codex,
        Expiry::new(1_000_000).unwrap(),
        false,
        vec![],
        0,
        vec![],
        vec![],
    )
    .unwrap();
    let reply = Reply::new(list.query, Inspection::Listed(inspected));
    let encoded = reply.encode_for(&list).unwrap();
    assert!(matches!(
        Reply::parse_for(&list, encoded.as_bytes()).unwrap().inspection,
        Inspection::Listed(result) if result.kind() == &Kind::Codex
    ));
    let mut attack: serde_json::Value = serde_json::from_str(&encoded).unwrap();
    attack["result"]["rules"] = json!([{
        "id":candidate(8), "source":{"role":"project","ancestor":1},
        "path":"AGENTS.md","version":Version::of(b"outside")
    }]);
    assert!(matches!(
        Reply::parse_for(&list, attack.to_string().as_bytes()),
        Err(Error::Invalid)
    ));
    let mut action: serde_json::Value = serde_json::from_str(&encoded).unwrap();
    action["result"]["kind"] = json!("claude");
    assert!(matches!(
        Reply::parse_for(&list, action.to_string().as_bytes()),
        Err(Error::Invalid)
    ));

    let selected = selection();
    let read = request(Operation::Read(selected.clone()));
    let max = "\x1b".repeat(sodashitsu_workspace_files::limits::TEXT_BYTES);
    let document = ReadReply::new(
        *selected.catalogue_id(),
        *selected.item_id(),
        selected.path().clone(),
        Version::of(max.as_bytes()),
        Text::parse(&max).unwrap(),
    )
    .unwrap();
    let saved = Reply::new(read.query, Inspection::Read(document))
        .encode_for(&read)
        .unwrap();
    assert!(matches!(
        Reply::parse_for(&read, saved.as_bytes()).unwrap().inspection,
        Inspection::Read(result) if result.text().as_str() == max
    ));
    let result: serde_json::Value = serde_json::from_str(&saved).unwrap();
    for name in [
        "workspace_id",
        "request_id",
        "run_id",
        "read_id",
        "operation",
    ] {
        let mut wrong = result.clone();
        wrong[name] = json!(id(9));
        assert!(matches!(
            Reply::parse_for(&read, wrong.to_string().as_bytes()),
            Err(Error::Invalid)
        ));
    }
    for (name, value) in [
        ("catalogue_id", json!(candidate(9))),
        ("item_id", json!(candidate(9))),
        ("path", json!("references/other.md")),
    ] {
        let mut wrong = result.clone();
        wrong["result"][name] = value;
        assert!(matches!(
            Reply::parse_for(&read, wrong.to_string().as_bytes()),
            Err(Error::Invalid)
        ));
    }
}

#[test]
fn pane_skill_carries_the_same_selection_in_exactly_one_line() {
    let selected = selection();
    let request = Operation::Read(selected.clone());
    let line = pane::encode_request(&request).unwrap();
    let Operation::Read(parsed) = pane::parse_request(&line).unwrap() else {
        panic!("expected the selected item");
    };
    assert_eq!(parsed.catalogue_id(), selected.catalogue_id());
    assert_eq!(parsed.item_id(), selected.item_id());
    assert_eq!(parsed.path(), selected.path());
    assert!(pane::parse_request(&line[..line.len() - 1]).is_err());
    assert!(pane::parse_request(&[line.as_slice(), &line].concat()).is_err());

    let data = Inspection::Read(
        ReadReply::new(
            *selected.catalogue_id(),
            *selected.item_id(),
            selected.path().clone(),
            Version::of(b"B text"),
            Text::parse("B text").unwrap(),
        )
        .unwrap(),
    );
    let line = pane::encode_reply(&request, &data).unwrap();
    assert!(matches!(
        pane::parse_reply(&request, &line).unwrap(),
        Inspection::Read(result) if result.text().as_str() == "B text"
    ));
    assert!(pane::parse_reply(&Operation::List(Kind::Codex), &line).is_err());
    let mut wrong: serde_json::Value = serde_json::from_slice(&line).unwrap();
    for key in ["catalogue_id", "item_id", "path"] {
        let mut wrong = wrong.clone();
        wrong["result"][key] = if key == "path" {
            json!("elsewhere.md")
        } else {
            json!(candidate(9))
        };
        assert!(pane::parse_reply(&request, format!("{wrong}\n").as_bytes()).is_err());
    }
    wrong["scope"] = json!("different target");
    assert!(pane::parse_reply(&request, format!("{wrong}\n").as_bytes()).is_err());
}
