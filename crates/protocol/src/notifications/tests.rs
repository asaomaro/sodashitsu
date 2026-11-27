use super::*;

fn target() -> Target {
    Target {
        workspace_id: Uuid::from_u128(1),
        pane_id: Uuid::from_u128(2),
        run_id: Uuid::from_u128(3),
    }
}

fn decision(id: u128, status: Status) -> Decision {
    Decision {
        target: target(),
        notice_id: Uuid::from_u128(id),
        status,
    }
}

fn update(snapshot: &Snapshot, id: u128, status: Status, at: u64) -> (Snapshot, Record) {
    let decision = decision(id, status);
    snapshot
        .updated(
            decision,
            Notice {
                notice_id: decision.notice_id,
                kind: Kind::Waiting,
                occurred_at: None,
            },
            at,
        )
        .unwrap()
}

#[test]
fn notification_requests_are_exact_and_require_current_target_and_nonnil_ids() {
    let decision = decision(4, Status::Deferred);
    let mut input = serde_json::to_value(target()).unwrap();
    assert_eq!(
        Request::parse(Method::Current, input.clone()),
        Ok(Request::Current(target()))
    );
    assert!(Request::parse(Method::ConfirmOpen, input.clone()).is_err());
    input["notice_id"] = json!(decision.notice_id);
    assert_eq!(
        Request::parse(Method::ConfirmOpen, input.clone()),
        Ok(Request::ConfirmOpen(Open {
            target: target(),
            notice_id: decision.notice_id,
        }))
    );
    input["status"] = json!("deferred");
    assert!(Request::parse(Method::ConfirmOpen, input.clone()).is_err());
    assert_eq!(
        Request::parse(Method::Update, input.clone()),
        Ok(Request::Update(decision))
    );
    assert_eq!(serde_json::to_value(decision).unwrap(), input);
    input["at"] = json!(123);
    assert!(Request::parse(Method::Update, input.clone()).is_err());
    input.as_object_mut().unwrap().remove("at");
    for (field, bad) in [
        ("status", json!("pending")),
        ("notice_id", json!(Uuid::nil())),
        ("run_id", json!("cafebabe")),
        ("workspace_id", Value::Null),
    ] {
        let mut incorrect = input.clone();
        incorrect[field] = bad;
        assert!(Request::parse(Method::Update, incorrect).is_err());
    }
    assert_eq!(Request::parse(Method::State, json!({})), Ok(Request::State));
    assert_eq!(
        Request::parse(Method::Subscribe, json!({})),
        Ok(Request::Subscribe)
    );
    assert!(Request::parse(Method::Subscribe, json!({"run_id": target().run_id})).is_err());
}

#[test]
fn a_notification_receipt_binds_revision_target_and_intent() {
    let deferred = decision(4, Status::Deferred);
    let resolved = decision(4, Status::Resolved);
    let (first, record) = update(&Snapshot::default(), 4, Status::Deferred, 100);
    assert_eq!(deferred.receipt_revision(first.receipt(record)), Ok(1));
    assert!(resolved.receipt_revision(first.receipt(record)).is_err());
    let (second, record) = update(&first, 4, Status::Resolved, 200);
    let receipt = second.receipt(record);
    assert_eq!(resolved.receipt_revision(receipt.clone()), Ok(2));
    assert_eq!(deferred.receipt_revision(receipt.clone()), Ok(2));
    for (field, bad) in [
        ("workspace_id", json!(Uuid::from_u128(5))),
        ("pane_id", json!(Uuid::from_u128(5))),
        ("run_id", json!(Uuid::from_u128(5))),
        ("notice_id", json!(Uuid::from_u128(5))),
        ("kind", json!("other")),
        ("at", json!(MAX_TIMESTAMP_MS + 1)),
    ] {
        let mut wrong = receipt.clone();
        wrong["record"][field] = bad;
        assert!(resolved.receipt_revision(wrong).is_err(), "{field}");
    }
    for revision in [
        json!("0"),
        json!("02"),
        json!(2),
        json!("18446744073709551616"),
    ] {
        let mut wrong = receipt.clone();
        wrong["revision"] = revision;
        assert!(resolved.receipt_revision(wrong).is_err());
    }
    let mut extra = receipt;
    extra["notices"] = json!([]);
    assert!(resolved.receipt_revision(extra).is_err());
}

#[test]
fn notification_late_deferred_retains_resolved_and_commits_a_new_order_and_time() {
    let empty = Snapshot::default();
    assert_eq!(empty.state(100), json!({"revision":"0","notices":[]}));
    let (deferred, first) = update(&empty, 4, Status::Deferred, 100);
    let (resolved, second) = update(&deferred, 4, Status::Resolved, 200);
    let (with_peer, peer) = update(&resolved, 5, Status::Deferred, 250);
    let (late, last) = update(&with_peer, 4, Status::Deferred, 300);
    assert_eq!(first.status, Status::Deferred);
    assert_eq!(second.status, Status::Resolved);
    assert_eq!(last.status, Status::Resolved);
    assert_eq!(last.at, 300);
    assert_eq!(
        late.state(300),
        json!({"revision":"4","notices":[peer,last]})
    );
    assert_eq!(late.receipt(last), json!({"revision":"4","record":last}));
    assert_eq!(
        late.event(300),
        json!({"event":"notification_changed","revision":"4","notices":[peer,last]})
    );
    let (same, refreshed) = update(&late, 4, Status::Resolved, 301);
    assert_eq!(same.receipt(refreshed)["revision"], "5");
    assert_eq!(refreshed.at, 301);
}

#[test]
fn notification_retains_both_decisions_until_exactly_seven_days() {
    let at = 200;
    let (first, _) = update(&Snapshot::default(), 4, Status::Deferred, at);
    let (second, _) = update(&first, 5, Status::Resolved, at);
    let before = at + RETENTION_MS - 1;
    for value in [second.state(before), second.event(before)] {
        assert_eq!(value["notices"].as_array().unwrap().len(), 2);
    }
    for value in [second.state(before + 1), second.event(before + 1)] {
        assert_eq!(value["notices"], json!([]));
        assert_eq!(value["revision"], "2");
    }
    let (after, _) = update(&second, 6, Status::Deferred, before + 1);
    assert_eq!(after.records.len(), 1);
    assert_eq!(after.records[0].notice.notice_id, Uuid::from_u128(6));
    let (new_decision, record) = update(&second, 5, Status::Deferred, before + 1);
    assert_eq!(new_decision.records.as_slice(), &[record]);
    assert_eq!(record.status, Status::Deferred);
}

#[test]
fn notification_caps_ordered_state_and_real_encoded_envelopes() {
    let at = MAX_TIMESTAMP_MS;
    let mut document = Snapshot::default();
    for id in 1..=MAX_RECORDS as u128 {
        (document, _) = update(&document, id, Status::Deferred, at);
    }
    (document, _) = update(&document, 1, Status::Resolved, at);
    let id = MAX_RECORDS as u128 + 1;
    (document, _) = update(&document, id, Status::Resolved, at);
    assert_eq!(document.records.len(), MAX_RECORDS);
    assert_eq!(document.records[0].notice.notice_id, Uuid::from_u128(3));
    assert_eq!(
        document.records[MAX_RECORDS - 2].notice.notice_id,
        Uuid::from_u128(1)
    );
    assert_eq!(
        document.records[MAX_RECORDS - 1].notice.notice_id,
        Uuid::from_u128(id)
    );
    let raw = document.encode().unwrap();
    assert_eq!(Snapshot::parse(raw.as_bytes()), Ok(document.clone()));
    let frames = [
        json!({"id":u32::MAX,"result":document.state(at)}),
        document.event(at),
    ];
    for frame in frames {
        let encoded = wire::encode(&frame, LIMITS).unwrap();
        assert_eq!(wire::parse(encoded.as_bytes(), LIMITS), Ok(frame));
    }
}

#[test]
fn notification_storage_rejects_duplicate_and_invalid_records() {
    let (document, _) = update(&Snapshot::default(), 4, Status::Deferred, 1);
    let mut saved: Value = serde_json::from_str(&document.encode().unwrap()).unwrap();
    saved["revision"] = json!("01");
    assert!(Snapshot::parse(saved.to_string().as_bytes()).is_err());
    saved["revision"] = json!("2");
    let row = saved["notices"][0].clone();
    saved["notices"].as_array_mut().unwrap().push(row);
    assert!(Snapshot::parse(saved.to_string().as_bytes()).is_err());
    saved["notices"].as_array_mut().unwrap().pop();
    saved["notices"][0]["kind"] = json!("done");
    assert!(Snapshot::parse(saved.to_string().as_bytes()).is_err());
    assert!(Snapshot::parse(br#"{"schema":1,"revision":"0","notices":[],"notices":[]}"#).is_err());
}

#[test]
fn notification_eviction_uses_commit_order_even_when_the_clock_has_moved_back() {
    let (mut document, _) = update(&Snapshot::default(), 1, Status::Resolved, 200);
    for id in 2..=MAX_RECORDS as u128 + 1 {
        (document, _) = update(&document, id, Status::Deferred, 100);
    }
    assert_eq!(document.records[0].notice.notice_id, Uuid::from_u128(2));
    assert_eq!(document.records.len(), MAX_RECORDS);
    let (document, record) = update(&document, 1, Status::Deferred, 100);
    assert_eq!(record.status, Status::Deferred);
    assert_eq!(document.records.last(), Some(&record));
    assert_eq!(document.records[0].notice.notice_id, Uuid::from_u128(3));
}

#[test]
fn shared_notification_views_validate_the_current_wire_records() {
    let (current, _) = update(&Snapshot::default(), 4, Status::Deferred, 100);
    let state = current.state(100);
    let event = current.event(100);
    assert_eq!(Snapshot::read_state(state.clone()), Ok(current.clone()));
    assert_eq!(Snapshot::read_event(event.clone()), Ok(current));
    assert_eq!(
        Snapshot::read_state(Snapshot::default().state(0)),
        Ok(Snapshot::default())
    );
    assert!(Snapshot::read_state(event).is_err());
    assert!(Snapshot::read_event(state.clone()).is_err());

    for bad in [
        json!("00"),
        json!("+1"),
        json!("0"),
        json!(1),
        json!("18446744073709551616"),
    ] {
        let mut invalid = state.clone();
        invalid["revision"] = bad;
        assert!(
            Snapshot::read_state(invalid).is_err(),
            "invalid revision accepted"
        );
    }
    let mut duplicate = state.clone();
    duplicate["revision"] = json!("2");
    duplicate["notices"] = json!([state["notices"][0], state["notices"][0]]);
    assert!(Snapshot::read_state(duplicate).is_err());
    let mut excessive = state;
    excessive["revision"] = json!((MAX_RECORDS + 1).to_string());
    excessive["notices"] = json!(vec![excessive["notices"][0].clone(); MAX_RECORDS + 1]);
    assert!(Snapshot::read_state(excessive).is_err());
}

#[test]
fn shared_notification_decisions_require_the_entire_live_identity() {
    let (snapshot, _) = update(&Snapshot::default(), 4, Status::Resolved, 100);
    assert_eq!(snapshot.revision(), 1);
    let live = live::LiveNotice {
        target: target(),
        notice: Notice {
            notice_id: Uuid::from_u128(4),
            kind: Kind::Waiting,
            occurred_at: None,
        },
    };
    assert_eq!(snapshot.decision_for(live), Some(Status::Resolved));
    assert_eq!(
        snapshot.active_decision_for(live, 100 + RETENTION_MS - 1),
        Some(Status::Resolved)
    );
    assert_eq!(snapshot.active_decision_for(live, 100 + RETENTION_MS), None);
    for wrong_target in [
        Target {
            workspace_id: Uuid::from_u128(20),
            ..live.target
        },
        Target {
            pane_id: Uuid::from_u128(21),
            ..live.target
        },
        Target {
            run_id: Uuid::from_u128(22),
            ..live.target
        },
    ] {
        assert_eq!(
            snapshot.decision_for(live::LiveNotice {
                target: wrong_target,
                ..live
            }),
            None
        );
    }
    let later = live::LiveNotice {
        notice: Notice {
            notice_id: Uuid::from_u128(23),
            ..live.notice
        },
        ..live
    };
    assert_eq!(snapshot.decision_for(later), None);
}

#[test]
fn waiting_occurrence_is_optional_for_stored_records_and_validated_when_present() {
    let decision = decision(4, Status::Deferred);
    let make = |occurred_at| Notice {
        notice_id: decision.notice_id,
        kind: Kind::Waiting,
        occurred_at,
    };
    for occurrence in [None, Some(123)] {
        let (snapshot, record) = Snapshot::default()
            .updated(decision, make(occurrence), 456)
            .unwrap();
        assert_eq!(record.notice.occurred_at, occurrence);
        assert_eq!(
            Snapshot::parse(snapshot.encode().unwrap().as_bytes()).unwrap(),
            snapshot
        );
    }
    assert!(!make(Some(MAX_TIMESTAMP_MS + 1)).valid());
    let encoded = Snapshot::default()
        .updated(decision, make(Some(123)), 456)
        .unwrap()
        .0
        .encode()
        .unwrap();
    let mut bad: Value = serde_json::from_str(&encoded).unwrap();
    bad["notices"][0]["occurred_at"] = Value::Null;
    assert!(Snapshot::parse(serde_json::to_string(&bad).unwrap().as_bytes()).is_err());
}
