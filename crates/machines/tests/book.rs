use sodashitsu_machines::{
    Book, Change, ChangeRequest, Failure, OperationRef, Record, SaveEffect, Status, limits,
};
use uuid::Uuid;
fn id(n: u128) -> Uuid {
    Uuid::from_u128(0xa0000000000040008000000000000000 | n)
}
fn reference(n: u128) -> OperationRef {
    OperationRef::new(id(1), id(n)).unwrap()
}
fn request(n: u128) -> ChangeRequest {
    ChangeRequest::new(reference(n), id(2), Change::Disable { machine_id: id(3) }).unwrap()
}
const OWNER: [u8; 32] = [7; 32];
#[test]
fn known_operation_is_deduplicated_by_actual_owner_runtime_and_exact_intent() {
    let mut b = Book::new(id(1)).unwrap();
    let a = b.accept(OWNER, request(10), None, 0).unwrap();
    assert!(a.fresh);
    assert_eq!(a.record.machine_id(), Some(id(3)));
    let a = b.accept(OWNER, request(10), None, 1).unwrap();
    assert!(!a.fresh);
    assert_eq!(b.len(), 1);
    let other =
        ChangeRequest::new(reference(10), id(2), Change::Enable { machine_id: id(3) }).unwrap();
    assert!(b.accept(OWNER, other, None, 2).is_err());
    assert!(b.observe(&[8; 32], reference(10), 2).is_err());
    assert!(b.request_cancel(&[8; 32], reference(10), 2).is_err());
    assert!(b.observe(&OWNER, reference(999), 2).is_err());
    assert_eq!(b.len(), 1);
    let old = ChangeRequest::new(
        OperationRef::new(id(4), id(10)).unwrap(),
        id(2),
        Change::Disable { machine_id: id(3) },
    )
    .unwrap();
    assert!(b.accept(OWNER, old, None, 0).is_err());
    assert!(
        b.observe(&OWNER, OperationRef::new(id(4), id(10)).unwrap(), 0)
            .is_err()
    );
}
#[test]
fn add_machine_id_is_minted_once_and_not_replaced_by_duplicate_proposal() {
    let mut b = Book::new(id(1)).unwrap();
    let q = ChangeRequest::new(
        reference(10),
        id(2),
        Change::Add {
            label: "PC".into(),
            target: sodashitsu_machines::Target::parse("h").unwrap(),
            remote_state_dir: sodashitsu_machines::RemoteDirectory::parse("/s").unwrap(),
        },
    )
    .unwrap();
    assert!(b.accept(OWNER, q.clone(), None, 0).is_err());
    let first = b.accept(OWNER, q.clone(), Some(id(3)), 0).unwrap();
    let again = b.accept(OWNER, q, Some(id(4)), 1).unwrap();
    assert_eq!(first.record, again.record);
    assert!(!again.fresh);
    assert_eq!(b.len(), 1);
}
#[test]
fn cancellation_is_an_intent_and_cannot_erase_a_saved_effect() {
    let mut b = Book::new(id(1)).unwrap();
    b.accept(OWNER, request(10), None, 0).unwrap();
    assert!(
        b.request_cancel(&OWNER, reference(10), 1)
            .unwrap()
            .cancel_allowed()
    );
    assert_eq!(
        b.observe(&OWNER, reference(10), 1).unwrap().status(),
        Status::Accepted
    );
    assert!(b.cancellation_requested(&OWNER, reference(10)).unwrap());
    assert!(b.checking(&OWNER, reference(10)).is_err());
    b.cancelled(&OWNER, reference(10)).unwrap();
    assert_eq!(
        b.observe(&OWNER, reference(10), 1).unwrap().status(),
        Status::Cancelled
    );
    b.accept(OWNER, request(11), None, 0).unwrap();
    b.checking(&OWNER, reference(11)).unwrap();
    b.saving(&OWNER, reference(11)).unwrap();
    assert!(b.request_cancel(&OWNER, reference(11), 1).is_err());
    b.publish(&OWNER, reference(11), SaveEffect::Replaced)
        .unwrap();
    assert!(b.cancelled(&OWNER, reference(11)).is_err());
    assert!(
        b.fail(
            &OWNER,
            reference(11),
            Failure::Unavailable,
            SaveEffect::None,
            false
        )
        .is_err()
    );
    b.succeed(&OWNER, reference(11)).unwrap();
    let r = b.observe(&OWNER, reference(11), 1).unwrap();
    assert_eq!(r.status(), Status::Succeeded);
    assert_eq!(r.save_effect(), SaveEffect::Replaced);
    assert!(!r.cancel_allowed());
}
#[test]
fn unknown_save_or_cleanup_never_becomes_cancelled_or_known_failure() {
    let mut b = Book::new(id(1)).unwrap();
    b.accept(OWNER, request(10), None, 0).unwrap();
    b.checking(&OWNER, reference(10)).unwrap();
    b.saving(&OWNER, reference(10)).unwrap();
    b.publish(&OWNER, reference(10), SaveEffect::Unknown)
        .unwrap();
    assert_eq!(
        b.observe(&OWNER, reference(10), 1).unwrap().status(),
        Status::Unknown
    );
    assert!(b.cancelled(&OWNER, reference(10)).is_err());
    assert!(b.succeed(&OWNER, reference(10)).is_err());
    for (n, effect, cleanup) in [
        (11, SaveEffect::Replaced, false),
        (12, SaveEffect::None, true),
    ] {
        b.accept(OWNER, request(n), None, 0).unwrap();
        b.checking(&OWNER, reference(n)).unwrap();
        b.fail(&OWNER, reference(n), Failure::Unavailable, effect, cleanup)
            .unwrap();
        let r = b.observe(&OWNER, reference(n), 1).unwrap();
        assert_eq!(r.status(), Status::Unknown);
        assert_eq!(r.save_effect(), effect);
        assert_eq!(r.cleanup_incomplete(), cleanup);
    }
}
#[test]
fn expiry_does_not_extend_on_observe_or_cancel_and_active_resources_pin_capacity() {
    let mut b = Book::new(id(1)).unwrap();
    for n in 10..18 {
        b.accept(OWNER, request(n), None, 0).unwrap();
    }
    assert!(b.accept(OWNER, request(18), None, 1).is_err());
    b.observe(&OWNER, reference(10), limits::RECEIPT_MS - 1)
        .unwrap();
    b.request_cancel(&OWNER, reference(10), limits::RECEIPT_MS - 1)
        .unwrap();
    assert!(
        b.observe(&OWNER, reference(10), limits::RECEIPT_MS)
            .is_err()
    );
    assert!(
        b.accept(OWNER, request(10), None, limits::RECEIPT_MS)
            .is_err()
    );
    b.reap(limits::RECEIPT_MS);
    assert_eq!(b.len(), 8);
    assert!(
        b.accept(OWNER, request(18), None, limits::RECEIPT_MS)
            .is_err()
    );
    b.cancelled(&OWNER, reference(10)).unwrap();
    b.reap(limits::RECEIPT_MS);
    assert_eq!(b.len(), 8);
    b.settled(&OWNER, reference(10)).unwrap();
    b.reap(limits::RECEIPT_MS);
    assert_eq!(b.len(), 7);
    b.accept(OWNER, request(18), None, limits::RECEIPT_MS)
        .unwrap();
}
#[test]
fn global_and_per_owner_limits_are_independent_without_eviction() {
    let mut b = Book::new(id(1)).unwrap();
    for owner in 1..=8 {
        for n in 10..18 {
            b.accept([owner; 32], request(n), None, 0).unwrap();
        }
    }
    assert_eq!(b.len(), 64);
    assert!(b.accept([9; 32], request(10), None, 0).is_err());
    assert!(b.accept([1; 32], request(18), None, 0).is_err());
    assert!(b.observe(&[1; 32], reference(10), 0).is_ok());
}
#[test]
fn known_record_strict_roundtrip_rejects_incoherent_state_and_aliases() {
    let mut b = Book::new(id(1)).unwrap();
    let r = b.accept(OWNER, request(10), None, 0).unwrap().record;
    assert_eq!(Record::parse(&r.encode().unwrap()).unwrap(), r);
    let s = String::from_utf8(r.encode().unwrap()).unwrap();
    for bad in [
        s.replace("\"cancel_allowed\":true", "\"cancel_allowed\":false"),
        s.replace("\"error\":null", "\"error\":\"unavailable\""),
        s.replace("\"save_effect\":\"none\"", "\"save_effect\":\"replaced\""),
        s.replace(
            "\"cleanup_incomplete\":false",
            "\"cleanup_incomplete\":true",
        ),
        s.replace("\"status\":\"accepted\"", "\"status\":\"complete\""),
        s.replace("\"error\":null,", ""),
        s.replace("\"error\":null", "\"error\":null,\"error\":null"),
    ] {
        assert!(Record::parse(bad.as_bytes()).is_err(), "{bad}");
    }
    b.checking(&OWNER, reference(10)).unwrap();
    b.fail(
        &OWNER,
        reference(10),
        Failure::Unavailable,
        SaveEffect::None,
        false,
    )
    .unwrap();
    let r = b.observe(&OWNER, reference(10), 0).unwrap();
    assert_eq!(r.status(), Status::Failed);
    assert_eq!(Record::parse(&r.encode().unwrap()).unwrap(), r);
    assert!(b.succeed(&OWNER, reference(10)).is_err());
}
#[test]
fn state_transitions_do_not_invent_save_or_settlement() {
    let mut b = Book::new(id(1)).unwrap();
    b.accept(OWNER, request(10), None, 0).unwrap();
    assert!(b.succeed(&OWNER, reference(10)).is_err());
    assert!(b.saving(&OWNER, reference(10)).is_err());
    assert!(b.settled(&OWNER, reference(10)).is_err());
    assert!(
        b.publish(&OWNER, reference(10), SaveEffect::Replaced)
            .is_err()
    );
    b.checking(&OWNER, reference(10)).unwrap();
    assert!(b.checking(&OWNER, reference(10)).is_err());
    b.publish(&OWNER, reference(10), SaveEffect::None).unwrap();
    b.succeed(&OWNER, reference(10)).unwrap();
    b.settled(&OWNER, reference(10)).unwrap();
    b.reap(limits::RECEIPT_MS);
    assert!(b.is_empty());
}
