use super::*;
use crate::{RelativePath, Target, extension_operator::Create};
use sodashitsu_protocol::agent_report::Engine;

fn id(number: u8) -> Id {
    Id::parse(&format!("a22c2981-68f1-4f63-8863-{number:012x}")).unwrap()
}

fn summary(number: u8) -> Summary {
    Summary {
        request_id: id(number),
        workspace_id: id(1),
        origin: Create::new(
            Target::new(id(99), id(100)),
            Engine::Claude,
            RelativePath::parse(".soda/task.md").unwrap(),
        )
        .unwrap(),
        extension: "test-app".into(),
        state: State::Pending,
    }
}

fn request() -> Request {
    Request::Claim {
        workspace_id: id(1),
        request_id: id(2),
    }
}

#[test]
fn typed_requests_round_trip_with_bounded_secret_and_distinct_actions() {
    for message in [
        Request::List {
            workspace_id: id(1),
            after_request_id: None,
        },
        Request::List {
            workspace_id: id(1),
            after_request_id: Some(id(2)),
        },
        request(),
        Request::Check {
            workspace_id: id(1),
            request_id: id(2),
            claim: Claim::new([0x12; 32]).unwrap(),
        },
    ] {
        let encoded = message.encode().unwrap();
        assert_eq!(
            Request::parse(encoded.as_bytes())
                .unwrap()
                .encode()
                .unwrap(),
            encoded
        );
    }
    assert!(Claim::new([0; 32]).is_err());
}

#[test]
fn malformed_requests_cannot_change_the_action_or_target() {
    let check =
        json!({"action":"check","workspace_id":id(1),"request_id":id(2),"claim":"12".repeat(32)});
    for (key, invalid) in [
        ("action", json!("execute")),
        (
            "workspace_id",
            json!("00000000-0000-0000-0000-000000000000"),
        ),
        ("request_id", json!("A22C2981-68F1-4F63-8863-000000000002")),
        ("claim", json!("1A".repeat(32))),
        ("claim", json!("00".repeat(32))),
        ("claim", json!("123")),
        ("instruction", json!("leaked")),
    ] {
        let mut value = check.clone();
        value[key] = invalid;
        assert!(
            matches!(
                Request::parse(value.to_string().as_bytes()),
                Err(Error::Invalid)
            ),
            "{key}"
        );
    }
    let duplicate = check.to_string().replace(
        r#""action":"check""#,
        r#""action":"claim","action":"check""#,
    );
    assert!(matches!(
        Request::parse(duplicate.as_bytes()),
        Err(Error::Invalid)
    ));
    let positional = json!(["claim", id(1), id(2)]);
    assert!(matches!(
        Request::parse(positional.to_string().as_bytes()),
        Err(Error::Invalid)
    ));
    let null_cursor = json!({"action":"list","workspace_id":id(1),"after_request_id":null});
    assert!(matches!(
        Request::parse(null_cursor.to_string().as_bytes()),
        Err(Error::Invalid)
    ));
    assert!(matches!(
        Request::parse(&vec![b' '; REQUEST_BYTES + 1]),
        Err(Error::Limit)
    ));
}

#[test]
fn list_is_public_bounded_sorted_and_correlated_even_when_empty() {
    let list = Request::List {
        workspace_id: id(1),
        after_request_id: Some(id(4)),
    };
    let records = (5..=8).map(summary).collect::<Vec<_>>();
    let reply = Reply::Listed {
        workspace_id: id(1),
        requests: records.clone(),
        next_after_request_id: Some(id(8)),
    };
    let encoded = reply.encode_for(&list).unwrap();
    assert!(!encoded.contains("\"claim\"") && !encoded.contains("\"instruction\""));
    let Reply::Listed {
        requests,
        next_after_request_id,
        ..
    } = list.parse_reply(encoded.as_bytes()).unwrap()
    else {
        panic!("wanted a list");
    };
    assert_eq!(requests, records);
    assert_eq!(next_after_request_id, Some(id(8)));
    let value: Value = serde_json::from_str(&encoded).unwrap();
    for (key, replacement) in [
        ("workspace_id", json!(id(4))),
        ("next_after_request_id", json!(id(7))),
        ("instruction", json!("private")),
        ("claim", json!("12".repeat(32))),
        ("requests", json!([summary(4).to_value()])),
        (
            "requests",
            json!([summary(5).to_value(), summary(5).to_value()]),
        ),
    ] {
        let mut invalid = value.clone();
        invalid[key] = replacement;
        assert!(
            list.parse_reply(invalid.to_string().as_bytes()).is_err(),
            "{key}"
        );
    }
    let empty = Reply::Listed {
        workspace_id: id(2),
        requests: vec![],
        next_after_request_id: None,
    };
    assert!(matches!(empty.encode_for(&list), Err(Error::Invalid)));
    let mut wrong_scope = summary(5);
    wrong_scope.workspace_id = id(6);
    let mixed = Reply::Listed {
        workspace_id: id(1),
        requests: vec![wrong_scope],
        next_after_request_id: None,
    };
    assert!(matches!(mixed.encode_for(&list), Err(Error::Invalid)));
}

#[test]
fn claim_transfers_the_exact_utf8_bytes_and_debug_is_redacted() {
    let requested = request();
    let literal = "private instruction 🗾\n'$(literal)'\u{1}";
    let secret = Claim::new([0x36; 32]).unwrap();
    let reply = Reply::Claimed {
        request: summary(2),
        instruction: Instruction::new(literal.into()).unwrap(),
        claim: secret,
    };
    assert!(!format!("{reply:?}").contains("private instruction"));
    assert!(!format!("{reply:?}").contains(&"36".repeat(32)));
    let raw = reply.encode_for(&requested).unwrap();
    let Reply::Claimed {
        request,
        instruction,
        claim,
    } = requested.parse_reply(raw.as_bytes()).unwrap()
    else {
        panic!("wanted a claim");
    };
    assert_eq!(request, summary(2));
    assert_eq!(instruction.as_str(), literal);
    assert_eq!(*claim.bytes(), [0x36; 32]);

    let wrong_id = Request::Claim {
        workspace_id: id(1),
        request_id: id(3),
    };
    let wrong_workspace = Request::Claim {
        workspace_id: id(5),
        request_id: id(2),
    };
    for wrong in [wrong_id, wrong_workspace] {
        assert!(matches!(reply.encode_for(&wrong), Err(Error::Invalid)));
        assert!(matches!(
            wrong.parse_reply(raw.as_bytes()),
            Err(Error::Invalid)
        ));
    }
    let mut not_pending = summary(2);
    not_pending.state = State::Rejected;
    let invalid = Reply::Claimed {
        request: not_pending,
        instruction: Instruction::new(literal.into()).unwrap(),
        claim: Claim::new([0x36; 32]).unwrap(),
    };
    assert!(matches!(
        invalid.encode_for(&requested),
        Err(Error::Invalid)
    ));
}

#[test]
fn maximum_escaped_instruction_fits_the_claim_but_has_its_own_byte_limit() {
    let requested = request();
    let exact = "\u{1}".repeat(INSTRUCTION_BYTES);
    let response = Reply::Claimed {
        request: summary(2),
        instruction: Instruction::new(exact.clone().into_boxed_str()).unwrap(),
        claim: Claim::new([0x42; 32]).unwrap(),
    };
    let raw = response.encode_for(&requested).unwrap();
    assert!(raw.len() > 6 * INSTRUCTION_BYTES && raw.len() < CLAIM_REPLY_BYTES);
    let Reply::Claimed { instruction, .. } = requested.parse_reply(raw.as_bytes()).unwrap() else {
        panic!("wanted a maximum escaped instruction");
    };
    assert_eq!(instruction.as_str(), exact);
    assert!(matches!(
        Instruction::new(("📁".repeat(INSTRUCTION_BYTES / 4) + "!").into()),
        Err(Error::Limit)
    ));
    assert!(matches!(
        Instruction::new(" \n".into()),
        Err(Error::Invalid)
    ));
    assert!(matches!(
        Instruction::new("before\0after".into()),
        Err(Error::Invalid)
    ));
    assert!(matches!(
        requested.parse_reply(&vec![b' '; CLAIM_REPLY_BYTES + 1]),
        Err(Error::Limit)
    ));
}

#[test]
fn check_reply_addresses_only_the_expected_record_and_never_echoes_the_claim() {
    let request = Request::Check {
        workspace_id: id(1),
        request_id: id(2),
        claim: Claim::new([0x39; 32]).unwrap(),
    };
    assert!(!format!("{request:?}").contains(&"39".repeat(32)));
    let reply = Reply::Current {
        workspace_id: id(1),
        request_id: id(2),
    };
    let raw = reply.encode_for(&request).unwrap();
    assert!(!raw.contains("\"claim\"") && !raw.contains("\"instruction\""));
    assert!(matches!(
        request.parse_reply(raw.as_bytes()),
        Ok(Reply::Current { .. })
    ));
    let invalid = json!({"action":"check","workspace_id":id(1),"request_id":id(3)});
    assert!(matches!(
        request.parse_reply(invalid.to_string().as_bytes()),
        Err(Error::Invalid)
    ));
    let unrelated = Request::List {
        workspace_id: id(1),
        after_request_id: None,
    };
    assert!(matches!(
        unrelated.parse_reply(raw.as_bytes()),
        Err(Error::Invalid)
    ));
}
