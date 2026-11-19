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
fn activation_result_requires_the_exact_outcome_and_acknowledges_only_this_request() {
    use crate::operator::{LaunchFailure, Location};

    for result in [
        Activation::Launched(Location {
            workspace: id(5),
            tab: id(6),
            pane: id(7),
            run: id(8),
        }),
        Activation::Failed(LaunchFailure::EngineUnavailable),
        Activation::Unknown,
    ] {
        let request = Request::Finish {
            workspace_id: id(1),
            request_id: id(2),
            claim: Claim::new([0x12; 32]).unwrap(),
            result,
        };
        let encoded = request.encode().unwrap();
        assert!(matches!(Request::parse(encoded.as_bytes()).unwrap(),
            Request::Finish { result: actual, .. } if actual == result));
        assert!(!format!("{request:?}").contains(&"12".repeat(32)));
        let ack = Reply::Finished {
            workspace_id: id(1),
            request_id: id(2),
        }
        .encode_for(&request)
        .unwrap();
        assert!(matches!(
            request.parse_reply(ack.as_bytes()).unwrap(),
            Reply::Finished { .. }
        ));
        assert!(!ack.contains("claim") && !ack.contains("location"));
        let wrong = json!({"action":"finish", "workspace_id":id(1), "request_id":id(3)});
        assert!(request.parse_reply(wrong.to_string().as_bytes()).is_err());
        let check = json!({"action":"check", "workspace_id":id(1), "request_id":id(2)});
        assert!(request.parse_reply(check.to_string().as_bytes()).is_err());
    }
    for result in [
        json!({"state":"launched"}),
        json!({"state":"pending"}),
        json!({"state":"failed", "failure":"free text"}),
        json!({"state":"unknown", "location":null}),
        json!({"state":"failed", "failure":"capacity", "claim":"spoofed"}),
    ] {
        let request = json!({"action":"finish", "workspace_id":id(1), "request_id":id(2),
                             "claim":"12".repeat(32), "result":result});
        assert!(Request::parse(request.to_string().as_bytes()).is_err());
    }
}

#[test]
fn terminal_activation_states_are_not_available_from_the_public_page() {
    let request = Request::List {
        workspace_id: id(1),
        after_request_id: None,
    };
    for state in [
        State::Launched,
        State::Unknown,
        State::LaunchFailed(crate::operator::LaunchFailure::Capacity),
    ] {
        let mut row = summary(2);
        row.state = state;
        assert_eq!(Summary::from_value(row.to_value()).unwrap(), row);
        let reply = Reply::Listed {
            workspace_id: id(1),
            requests: vec![row],
            next_after_request_id: None,
        };
        assert!(reply.encode_for(&request).is_err());
    }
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

#[test]
fn take_prompt_correlates_the_run_and_bounds_an_escaped_snapshot() {
    let request = Request::TakePrompt {
        workspace_id: id(1),
        request_id: id(2),
        run_id: PromptRunId(id(3)),
        claim: Claim::new([0x45; 32]).unwrap(),
    };
    let wire = request.encode().unwrap();
    assert!(
        matches!(Request::parse(wire.as_bytes()).unwrap(), Request::TakePrompt {
        workspace_id, request_id, run_id, ..
    } if workspace_id == id(1) && request_id == id(2) && run_id.0 == id(3))
    );
    assert!(!format!("{request:?}").contains(&"45".repeat(32)));
    assert!(!format!("{request:?}").contains(&id(3).to_string()));

    let text = format!(
        "private text{}",
        "\u{1}".repeat(INSTRUCTION_BYTES - "private text".len())
    );
    let reply = |delivery| Reply::Prompt {
        workspace_id: id(1),
        request_id: id(2),
        run_id: PromptRunId(id(3)),
        delivery,
    };
    let loaded = reply(Some(PromptDelivery {
        instruction_id: id(9),
        instruction: Instruction::new(text.clone().into_boxed_str()).unwrap(),
    }));
    assert!(!format!("{loaded:?}").contains("private text"));
    assert!(!format!("{loaded:?}").contains(&id(3).to_string()));
    let encoded = loaded.encode_for(&request).unwrap();
    assert!(encoded.len() < CLAIM_REPLY_BYTES && encoded.len() > INSTRUCTION_BYTES * 5);
    assert!(matches!(request.parse_reply(encoded.as_bytes()).unwrap(),
        Reply::Prompt { delivery: Some(PromptDelivery { instruction_id, instruction }), .. }
        if instruction_id == id(9) && instruction.as_str() == text));

    let empty = reply(None).encode_for(&request).unwrap();
    assert!(matches!(
        request.parse_reply(empty.as_bytes()).unwrap(),
        Reply::Prompt { delivery: None, .. }
    ));
    let valid: Value = serde_json::from_str(&empty).unwrap();
    for (field, value) in [
        ("workspace_id", json!(id(4))),
        ("request_id", json!(id(4))),
        ("run_id", json!(id(4))),
        ("claim", json!("unexpected")),
        (
            "instruction",
            json!({"instruction_id":id(9),"text":"x".repeat(INSTRUCTION_BYTES + 1)}),
        ),
        (
            "instruction",
            json!({"instruction_id":id(9),"text":"valid","path":"private"}),
        ),
    ] {
        let mut invalid = valid.clone();
        invalid[field] = value;
        assert!(request.parse_reply(invalid.to_string().as_bytes()).is_err());
    }
    let mut missing = valid;
    missing.as_object_mut().unwrap().remove("instruction");
    assert!(request.parse_reply(missing.to_string().as_bytes()).is_err());
}

#[test]
fn finish_prompt_reports_fixed_outcomes_for_the_exact_handoff() {
    for result in [
        PromptOutcome::Sent,
        PromptOutcome::Failed,
        PromptOutcome::Unknown,
    ] {
        let request = Request::FinishPrompt {
            workspace_id: id(1),
            request_id: id(2),
            run_id: PromptRunId(id(3)),
            instruction_id: id(4),
            claim: Claim::new([0x56; 32]).unwrap(),
            result,
        };
        let encoded = request.encode().unwrap();
        assert!(matches!(Request::parse(encoded.as_bytes()).unwrap(),
            Request::FinishPrompt { run_id, instruction_id, result: parsed, .. }
            if run_id.0 == id(3) && instruction_id == id(4) && parsed == result));
        let debug = format!("{request:?}");
        assert!(!debug.contains(&"56".repeat(32)) && !debug.contains(&id(3).to_string()));
        let reply = Reply::PromptFinished {
            workspace_id: id(1),
            request_id: id(2),
            run_id: PromptRunId(id(3)),
            instruction_id: id(4),
        };
        assert!(!format!("{reply:?}").contains(&id(3).to_string()));
        let ack = reply.encode_for(&request).unwrap();
        assert!(matches!(request.parse_reply(ack.as_bytes()).unwrap(),
            Reply::PromptFinished { instruction_id, .. } if instruction_id == id(4)));
        let value: Value = serde_json::from_str(&ack).unwrap();
        for key in [
            "workspace_id",
            "request_id",
            "run_id",
            "instruction_id",
            "claim",
            "result",
            "body",
        ] {
            let mut wrong = value.clone();
            wrong[key] = json!(id(9));
            assert!(request.parse_reply(wrong.to_string().as_bytes()).is_err());
        }
        let mut wrong: Value = serde_json::from_str(&encoded).unwrap();
        wrong["result"] = json!("input complete with arbitrary private note");
        assert!(Request::parse(wrong.to_string().as_bytes()).is_err());
    }
}

#[test]
fn prompt_check_only_correlates_the_exact_handed_off_target() {
    let check = Request::CheckPrompt {
        workspace_id: id(1),
        request_id: id(2),
        run_id: PromptRunId(id(3)),
        instruction_id: id(4),
        claim: Claim::new([0xbb; 32]).unwrap(),
    };
    let raw = check.encode().unwrap();
    assert_eq!(
        Request::parse(raw.as_bytes()).unwrap().encode().unwrap(),
        raw
    );
    let mut wrong: Value = serde_json::from_str(&raw).unwrap();
    wrong["result"] = json!("sent");
    assert!(matches!(
        Request::parse(wrong.to_string().as_bytes()),
        Err(Error::Invalid)
    ));
    let current = Reply::PromptCurrent {
        workspace_id: id(1),
        request_id: id(2),
        run_id: PromptRunId(id(3)),
        instruction_id: id(4),
    };
    let response = current.encode_for(&check).unwrap();
    assert!(
        matches!(check.parse_reply(response.as_bytes()), Ok(Reply::PromptCurrent { instruction_id, .. }) if instruction_id == id(4))
    );
    assert!(response.len() < CHECK_REPLY_BYTES);
    assert!(!response.contains("claim") && !response.contains("text"));
    let mut mismatch: Value = serde_json::from_str(&response).unwrap();
    for key in ["workspace_id", "request_id", "run_id", "instruction_id"] {
        let mut wrong = mismatch.clone();
        wrong[key] = json!(id(7));
        assert!(
            matches!(
                check.parse_reply(wrong.to_string().as_bytes()),
                Err(Error::Invalid)
            ),
            "{key}"
        );
    }
    mismatch["action"] = json!("finish_prompt");
    assert!(matches!(
        check.parse_reply(mismatch.to_string().as_bytes()),
        Err(Error::Invalid)
    ));
}
