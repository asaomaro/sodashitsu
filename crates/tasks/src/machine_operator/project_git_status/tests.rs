use super::*;

fn id(value: u8) -> Id {
    Id::parse(&format!("3aca9f7e-b179-4c0f-b9b7-5c3bc09b6e{value:02x}")).unwrap()
}

fn request() -> Request {
    Request {
        query: Query {
            workspace_id: id(1),
            request_id: id(2),
            run_id: id(3),
            read_id: id(4),
        },
        claim: Claim::new([0x22; 32]).unwrap(),
    }
}

#[test]
fn git_status_accepts_only_the_fixed_query_and_correlates_all_identifiers() {
    let request = request();
    let encoded = request.encode().unwrap();
    let decoded = Request::parse(encoded.as_bytes()).unwrap();
    assert!(decoded.query == request.query);
    assert_eq!(decoded.claim.bytes(), request.claim.bytes());
    let mut envelope: Value = serde_json::from_str(&encoded).unwrap();
    for field in ["args", "path", "cwd", "environment"] {
        envelope[field] = json!("other");
        assert!(Request::parse(envelope.to_string().as_bytes()).is_err());
        envelope.as_object_mut().unwrap().remove(field);
    }
    let mut duplicate = encoded;
    duplicate.pop();
    duplicate.push_str(",\"read_id\":\"3aca9f7e-b179-4c0f-b9b7-5c3bc09b6e04\"}");
    assert!(Request::parse(duplicate.as_bytes()).is_err());

    let changes = Changes::parse(b" M note\0A  stage\0?? nested/\0", None).unwrap();
    let reply = Reply::new(request.query, changes);
    let encoded = reply.encode_for(&request).unwrap();
    assert!(!encoded.contains("claim"));
    assert_eq!(
        Reply::parse_for(&request, encoded.as_bytes())
            .unwrap()
            .changes(),
        reply.changes()
    );
    let mut changed: Value = serde_json::from_str(&encoded).unwrap();
    for key in ["workspace_id", "request_id", "run_id", "read_id"] {
        let original = changed[key].take();
        changed[key] = json!(id(5));
        assert!(Reply::parse_for(&request, changed.to_string().as_bytes()).is_err());
        changed[key] = original;
    }
    changed["result"]["files"][0]["path"] = json!("../outside");
    assert!(Reply::parse_for(&request, changed.to_string().as_bytes()).is_err());
}

#[test]
fn git_status_distinguishes_an_untouched_repo_from_no_repo_and_bounds_rows() {
    let request = request();
    let none = Reply::new(request.query, Changes::NotRepository);
    let empty = Reply::new(request.query, Changes::parse(b"", None).unwrap());
    let none_text = none.encode_for(&request).unwrap();
    let empty_text = empty.encode_for(&request).unwrap();
    assert_ne!(none_text, empty_text);
    assert_eq!(
        Reply::parse_for(&request, none_text.as_bytes())
            .unwrap()
            .changes(),
        none.changes()
    );
    assert_eq!(
        Reply::parse_for(&request, empty_text.as_bytes())
            .unwrap()
            .changes(),
        empty.changes()
    );

    let rows: Vec<_> = (0..files::limits::LIST_ENTRIES)
        .map(|id| json!({"path":format!("file-{id}"),"status":"??"}))
        .collect();
    let mut body = request.query.value();
    body["result"] = json!({"status":"changes","files":rows});
    assert!(Reply::parse_for(&request, body.to_string().as_bytes()).is_ok());
    body["result"]["files"]
        .as_array_mut()
        .unwrap()
        .push(json!({"path":"other","status":"??"}));
    assert!(Reply::parse_for(&request, body.to_string().as_bytes()).is_err());
}
