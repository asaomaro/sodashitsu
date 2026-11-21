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
    input["notice_id"] = json!(decision.notice_id);
    input["status"] = json!("deferred");
    assert_eq!(
        Request::parse(Method::Update, input.clone()),
        Ok(Request::Update(decision))
    );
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
