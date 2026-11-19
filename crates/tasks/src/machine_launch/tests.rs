use super::*;
use crate::operator::{LaunchFailure, Location};
use serde_json::Value;

fn id(number: u64) -> Id {
    Id::parse(&format!("e0000000-0000-4000-8000-{number:012x}")).unwrap()
}

fn target(request: u64) -> Target {
    Target {
        scope_id: id(1),
        connection_id: id(2),
        workspace_id: id(3),
        request_id: id(request),
    }
}

fn owner() -> Owner {
    Owner::new([7; 32], id(4))
}

fn accepted(ledger: &mut Ledger, now: u64, operation: u64, request: u64) -> Ticket {
    let Admission::Accepted(receipt, ticket) = ledger
        .begin(now, owner(), id(5), id(operation), target(request))
        .unwrap()
    else {
        panic!("expected new acceptance");
    };
    assert_eq!(
        receipt,
        Receipt {
            operation_id: id(operation),
            request_id: id(request),
            state: State::Accepted
        }
    );
    ticket
}

#[test]
fn public_input_requires_its_own_action_and_current_selection_fields() {
    let launch = json!({
        "action": "launch", "operation_id": id(7), "scope_id": id(1), "connection_id": id(2),
        "workspace_id": id(3), "request_id": id(8),
    });
    let parse = |value: &Value| Request::parse(&serde_json::to_vec(value).unwrap());
    assert_eq!(
        parse(&launch),
        Ok(Request::Launch {
            operation_id: id(7),
            target: target(8)
        })
    );
    assert_eq!(
        parse(&json!({"action":"status", "operation_id":id(7)})),
        Ok(Request::Status {
            operation_id: id(7)
        })
    );
    for key in ["instruction", "program", "claim", "kind", "cwd"] {
        let mut extra = launch.clone();
        extra[key] = json!("a value outside the participant's authority");
        assert_eq!(parse(&extra), Err(Error::Invalid));
    }
    let mut wrong = launch.clone();
    wrong["connection_id"] = json!("00000000-0000-0000-0000-000000000000");
    assert_eq!(parse(&wrong), Err(Error::Invalid));
    assert_eq!(
        parse(&json!({"action":"status","operation_id":id(7),"request_id":id(8)})),
        Err(Error::Invalid)
    );
    let duplicate = format!(
        "{{\"action\":\"status\",\"operation_id\":\"{}\",\"operation_id\":\"{}\"}}",
        id(7).as_uuid(),
        id(7).as_uuid()
    );
    assert_eq!(Request::parse(duplicate.as_bytes()), Err(Error::Invalid));
    assert_eq!(
        Request::parse(&vec![b' '; BODY_BYTES + 1]),
        Err(Error::Limit)
    );
}

#[test]
fn public_receipts_expose_only_the_matching_terminal_result() {
    let process = Location {
        workspace: id(20),
        tab: id(21),
        pane: id(22),
        run: id(23),
    };
    for (state, name, extra) in [
        (State::Accepted, "accepted", None),
        (State::Starting, "starting", None),
        (State::Settled(Activation::Unknown), "unknown", None),
        (
            State::Settled(Activation::Launched(process)),
            "launched",
            Some(("location", process.wire())),
        ),
        (
            State::Settled(Activation::Failed(LaunchFailure::Cancelled)),
            "failed",
            Some(("failure", json!("cancelled"))),
        ),
    ] {
        let receipt = Receipt {
            operation_id: id(7),
            request_id: id(8),
            state,
        };
        let actual: Value = serde_json::from_str(&receipt.encode().unwrap()).unwrap();
        let mut expected = json!({"operation_id":id(7),"request_id":id(8),"state":name});
        if let Some((key, value)) = extra {
            expected[key] = value;
        }
        assert_eq!(actual, expected);
    }
}

#[test]
fn repeated_intent_is_known_only_to_its_original_screen_and_selection() {
    let mut ledger = Ledger::default();
    let ticket = accepted(&mut ledger, 80, 7, 8);
    assert_eq!(ticket.deadline_ms(), 30_080);
    let state = ledger.status(81, owner(), id(7)).unwrap();
    assert!(
        matches!(ledger.begin(81, owner(), id(5), id(7), target(8)), Ok(Admission::Known(value)) if value == state)
    );
    for stranger in [Owner::new([7; 32], id(11)), Owner::new([8; 32], id(4))] {
        assert!(ledger.status(81, stranger, id(7)).is_none());
        assert!(matches!(
            ledger.begin(81, stranger, id(5), id(7), target(8)),
            Err(Error::Changed)
        ));
    }
    let changed = Target {
        connection_id: id(13),
        ..target(8)
    };
    assert!(matches!(
        ledger.begin(81, owner(), id(5), id(7), changed),
        Err(Error::Changed)
    ));
    assert!(matches!(
        ledger.begin(81, owner(), id(5), id(9), changed),
        Err(Error::Changed)
    ));
    assert!(matches!(
        ledger.begin(81, owner(), id(6), id(9), changed),
        Ok(Admission::Accepted(_, _))
    ));
}

#[test]
fn known_unsent_failure_and_a_consumed_or_unconfirmed_claim_have_distinct_ownership() {
    let mut ledger = Ledger::default();
    let first = accepted(&mut ledger, 1, 7, 8);
    let failure = Activation::Failed(LaunchFailure::Cancelled);
    ledger.complete(2, &first, failure).unwrap();
    let next = accepted(&mut ledger, 3, 9, 8);
    assert_eq!(ledger.starting(&next).unwrap().state, State::Starting);
    assert_eq!(ledger.starting(&next), Err(Error::Changed));
    ledger.complete(4, &next, failure).unwrap();
    assert!(matches!(
        ledger.begin(5, owner(), id(5), id(10), target(8)),
        Err(Error::Changed)
    ));
    let unconfirmed = accepted(&mut ledger, 5, 11, 12);
    let result = ledger
        .complete(6, &unconfirmed, Activation::Unknown)
        .unwrap();
    assert_eq!(
        ledger.complete(7, &unconfirmed, Activation::Unknown),
        Ok(result)
    );
    assert!(matches!(
        ledger.begin(7, owner(), id(5), id(13), target(12)),
        Err(Error::Changed)
    ));
    assert_eq!(
        ledger.complete(7, &unconfirmed, failure),
        Err(Error::Changed)
    );
}

#[test]
fn only_started_current_jobs_publish_success_and_old_tickets_cannot_cross_owners() {
    let mut ledger = Ledger::default();
    let ticket = accepted(&mut ledger, 1, 7, 8);
    let result = Activation::Launched(Location {
        workspace: id(20),
        tab: id(21),
        pane: id(22),
        run: id(23),
    });
    assert_eq!(ledger.complete(2, &ticket, result), Err(Error::Changed));
    let mut another = Ledger::default();
    let other_ticket = accepted(&mut another, 1, 7, 8);
    assert_eq!(ledger.starting(&other_ticket), Err(Error::Changed));
    ledger.starting(&ticket).unwrap();
    ledger.complete(3, &ticket, result).unwrap();
    assert_eq!(
        ledger.status(600_002, owner(), id(7)).unwrap().state,
        State::Settled(result)
    );
    assert!(ledger.status(600_003, owner(), id(7)).is_none());
    let replacement = accepted(&mut ledger, 600_004, 7, 8);
    assert_eq!(ledger.starting(&ticket), Err(Error::Changed));
    assert_eq!(
        ledger.starting(&replacement).unwrap().state,
        State::Starting
    );
}

#[test]
fn simultaneous_and_terminal_storage_are_bounded_without_cancelling_owned_jobs() {
    let mut ledger = Ledger::default();
    let one = accepted(&mut ledger, 1, 7, 8);
    let two = accepted(&mut ledger, 1, 9, 10);
    assert!(matches!(
        ledger.begin(30_002, owner(), id(5), id(11), target(12)),
        Err(Error::Busy)
    ));
    assert!(ledger.status(30_002, owner(), id(7)).is_some());
    let failure = Activation::Failed(LaunchFailure::Cancelled);
    ledger.complete(30_003, &one, failure).unwrap();
    ledger.complete(30_003, &two, failure).unwrap();
    for number in 11..109 {
        let ticket = accepted(&mut ledger, 30_004, number, number + 200);
        ledger.complete(30_005, &ticket, failure).unwrap();
    }
    assert!(matches!(
        ledger.begin(30_006, owner(), id(5), id(109), target(12)),
        Err(Error::Busy)
    ));
    accepted(&mut ledger, 630_003, 109, 12);
}
