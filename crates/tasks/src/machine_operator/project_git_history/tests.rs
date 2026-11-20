use super::*;
use crate::{Id, machine_operator::Claim};
use serde_json::{Value, json};
use sodashitsu_protocol::git_history::{GIT_BYTES, MAX_COMMITS};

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
        claim: Claim::new([42; 32]).unwrap(),
    }
}

fn commit(index: usize) -> Value {
    json!({
        "id": format!("{index:040x}"),
        "parents": [format!("{:040x}", index + MAX_COMMITS)],
        "subject": "変更",
        "decorations": "refs/heads/main",
    })
}

#[test]
fn history_reply_is_bounded_and_fully_correlated() {
    let request = request();
    let mut request_json: Value = serde_json::from_str(&request.encode().unwrap()).unwrap();
    for option in ["path", "revision", "args"] {
        request_json[option] = json!("foreign");
        assert!(Request::parse(request_json.to_string().as_bytes()).is_err());
        request_json.as_object_mut().unwrap().remove(option);
    }
    let rows: Vec<_> = (1..=MAX_COMMITS).map(commit).collect();
    let history_json = json!({"status":"history","commits":rows,"truncated":true});
    let history = History::from_value(&history_json).unwrap();
    let text = Reply::new(request.query, history)
        .encode_for(&request)
        .unwrap();
    assert_eq!(
        Reply::parse_for(&request, text.as_bytes())
            .unwrap()
            .history()
            .to_value(),
        history_json
    );
    let reply_json: Value = serde_json::from_str(&text).unwrap();
    assert!(reply_json.get("claim").is_none());
    for id_field in ["workspace_id", "request_id", "run_id", "read_id"] {
        let mut foreign = reply_json.clone();
        foreign[id_field] = json!(id(5));
        assert!(Reply::parse_for(&request, foreign.to_string().as_bytes()).is_err());
    }
    let mut beyond_limit = reply_json.clone();
    beyond_limit["result"]["commits"]
        .as_array_mut()
        .unwrap()
        .push(commit(MAX_COMMITS + 1));
    assert_eq!(
        Reply::parse_for(&request, beyond_limit.to_string().as_bytes()).err(),
        Some(Error::Limit)
    );
    assert!(Reply::parse_for(&request, &vec![b' '; REPLY_BYTES + 1]).is_err());
}

#[test]
fn history_rejects_inconsistent_empty_records_and_ids() {
    for mut valid in [
        json!({"status":"history","commits":[commit(1)],"truncated":false}),
        json!({"status":"not_repository","commits":[],"truncated":false}),
        json!({"status":"history","commits":[],"truncated":false}),
    ] {
        assert_eq!(History::from_value(&valid).unwrap().to_value(), valid);
        valid["truncated"] = json!(true);
        assert!(History::from_value(&valid).is_err());
    }
    for (field, malformed) in [
        ("id", json!("too short")),
        ("parents", json!([format!("{:064x}", 2)])),
        ("parents", json!([format!("{:040x}", 1)])),
        (
            "parents",
            json!([format!("{:040x}", 2), format!("{:040x}", 2)]),
        ),
        ("subject", json!("bad\nrecord")),
        ("decorations", json!("bad\tref")),
        ("unknown", json!(true)),
    ] {
        let mut row = commit(1);
        row[field] = malformed;
        assert!(
            History::from_value(&json!({"status":"history","commits":[row],"truncated":false}))
                .is_err()
        );
    }
    let duplicate = json!({"status":"history","commits":[commit(1),commit(1)],"truncated":false});
    assert!(History::from_value(&duplicate).is_err());
}

#[test]
fn private_history_allows_normalization_to_expand_beyond_the_git_output_limit() {
    let request = request();
    let raw_subject_bytes = GIT_BYTES / 2;
    let mut raw = format!("{:040x}\0\0", 1).into_bytes();
    raw.extend(std::iter::repeat_n(0xff, raw_subject_bytes));
    raw.extend_from_slice(b"\0\0");
    assert!(raw.len() < GIT_BYTES);
    let history = History::parse(&raw).unwrap();
    let reply = Reply::new(request.query, history)
        .encode_for(&request)
        .unwrap();
    assert!((GIT_BYTES + 1..REPLY_BYTES).contains(&reply.len()));
    let parsed = Reply::parse_for(&request, reply.as_bytes()).unwrap();
    let value = parsed.history().to_value();
    let subject = value["commits"][0]["subject"].as_str().unwrap();
    assert_eq!(subject.len(), raw_subject_bytes * '\u{fffd}'.len_utf8());
    assert!(subject.chars().all(|character| character == '\u{fffd}'));
}
