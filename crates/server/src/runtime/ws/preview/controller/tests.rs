use super::*;
use serde_json::{Value, json};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::TcpStream,
    time::{Duration, timeout},
};

const PARENT: &str = "https://operator.test";

fn key(owner: u128, viewer: u128) -> Key {
    Key {
        owner: Uuid::from_u128(owner),
        viewer: Uuid::from_u128(viewer),
        remote: None,
    }
}

fn mixed_key(owner: u128, viewer: u128) -> Key {
    Key {
        remote: (viewer % 2 == 0).then(|| RemoteView {
            machine_id: Uuid::from_u128(40),
            scope_id: Uuid::from_u128(owner + 100),
            connection_id: Uuid::from_u128(41),
            view_id: Uuid::from_u128(viewer + 200),
        }),
        ..key(owner, viewer)
    }
}

fn helper(slots: &mut Slots, item: Key) -> (Arc<HelperSlot>, bool) {
    slots.reserve_helper(item, PARENT, true, None).unwrap()
}

#[test]
fn the_controller_enforces_the_four_independent_capacity_boundaries() {
    let mut slots = Slots::default();
    for owner in 1..=16 {
        for viewer in 1..=2 {
            assert!(
                slots
                    .reserve_probe(mixed_key(owner, viewer), PARENT)
                    .unwrap()
                    .1
            );
        }
        assert!(matches!(
            slots.reserve_probe(key(owner, 3), PARENT),
            Err(Failure::Busy)
        ));
    }
    assert!(matches!(
        slots.reserve_probe(key(17, 1), PARENT),
        Err(Failure::Busy)
    ));
    let (prior, duplicate) = slots.reserve_probe(key(1, 1), PARENT).unwrap();
    assert!(!duplicate);
    assert!(Arc::ptr_eq(&prior, &slots.probes[&key(1, 1)]));

    for owner in 1..=4 {
        for viewer in 1..=8 {
            assert!(helper(&mut slots, mixed_key(owner, viewer)).1);
        }
        assert!(matches!(
            slots.reserve_helper(key(owner, 9), PARENT, true, None),
            Err(Failure::Busy)
        ));
    }
    assert!(matches!(
        slots.reserve_helper(key(5, 1), PARENT, true, None),
        Err(Failure::Busy)
    ));
    let (prior, created) = helper(&mut slots, key(1, 1));
    assert!(!created);
    assert!(Arc::ptr_eq(&prior, &slots.helpers[&key(1, 1)]));
}

#[tokio::test]
async fn closing_slots_retain_capacity_until_the_same_instance_is_retired() {
    let mut slots = Slots::default();
    let subject = key(1, 1);
    let (old, _) = slots.reserve_probe(subject, PARENT).unwrap();
    slots.reserve_probe(key(1, 2), PARENT).unwrap();
    old.stop();
    assert!(matches!(
        slots.reserve_probe(subject, PARENT),
        Err(Failure::Cancelled)
    ));
    assert!(matches!(
        slots.reserve_probe(key(1, 3), PARENT),
        Err(Failure::Busy)
    ));
    assert!(!*old.task.done.borrow());
    remove(&mut slots.probes, subject, &old);
    old.task.finished();
    let (replacement, _) = slots.reserve_probe(subject, PARENT).unwrap();
    remove(&mut slots.probes, subject, &old);
    assert!(Arc::ptr_eq(&replacement, &slots.probes[&subject]));
    old.task.wait().await;

    let (old, _) = helper(&mut slots, subject);
    for viewer in 2..=8 {
        helper(&mut slots, key(1, viewer));
    }
    old.stop();
    assert!(matches!(
        slots.reserve_helper(subject, PARENT, true, None),
        Err(Failure::Cancelled)
    ));
    assert!(matches!(
        slots.reserve_helper(key(1, 9), PARENT, true, None),
        Err(Failure::Busy)
    ));
    assert!(!*old.done.borrow());
    remove(&mut slots.helpers, subject, &old);
    old.finished();
    let (replacement, _) = helper(&mut slots, subject);
    remove(&mut slots.helpers, subject, &old);
    assert!(Arc::ptr_eq(&replacement, &slots.helpers[&subject]));
    old.wait().await;
}

#[tokio::test(start_paused = true)]
async fn the_deadline_is_fixed_at_reservation_and_ends_at_equality() {
    let mut slots = Slots::default();
    let subject = key(1, 1);
    let reserved_at = Instant::now();
    let (first, _) = slots.reserve_probe(subject, PARENT).unwrap();
    assert_eq!(first.expires, reserved_at + Duration::from_secs(30));
    tokio::time::advance(Duration::from_secs(29)).await;
    let (same, created) = slots.reserve_probe(subject, PARENT).unwrap();
    assert!(!created && Arc::ptr_eq(&first, &same));
    assert_eq!(same.expires, first.expires);
    tokio::time::advance(Duration::from_secs(1)).await;
    assert!(matches!(
        slots.reserve_probe(subject, PARENT),
        Err(Failure::Cancelled)
    ));
    assert!(matches!(
        Probe::listen(first.binding.clone(), first.expires).await,
        Err(HelperError::InvalidInput(_))
    ));
}

async fn issued(slots: &mut Slots, key: Key) -> (Arc<ProbeSlot>, Probe, Proof) {
    let slot = slots.reserve_probe(key, PARENT).unwrap().0;
    let probe = Probe::listen(slot.binding.clone(), slot.expires)
        .await
        .unwrap();
    let host = probe.locator().origin().strip_prefix("http://").unwrap();
    let port = host.rsplit_once(':').unwrap().1.parse::<u16>().unwrap();
    let mut client = TcpStream::connect((std::net::Ipv4Addr::LOCALHOST, port))
        .await
        .unwrap();
    client
        .write_all(format!("GET /probe HTTP/1.1\r\nHost: {host}\r\n\r\n").as_bytes())
        .await
        .unwrap();
    let mut body = Vec::new();
    timeout(Duration::from_secs(2), client.read_to_end(&mut body))
        .await
        .unwrap()
        .unwrap();
    let document = String::from_utf8(body).unwrap();
    let script = document
        .split_once("parent.postMessage(")
        .expect("probe page")
        .1;
    let object = script.split_once("},").expect("probe message").0;
    let payload: Value = serde_json::from_str(&format!("{object}}}")).expect("probe payload");
    let proof =
        Proof::parse(json!({"id":payload["id"], "secret":payload["secret"]})).expect("valid proof");
    *slot.handle.lock().unwrap() = Some(probe.handle());
    (slot, probe, proof)
}

#[tokio::test]
async fn the_same_valid_proof_survives_capacity_and_replay_cannot_join_an_existing_helper() {
    let mut slots = Slots::default();
    let subject = key(1, 9);
    let (probe_slot, mut process, evidence) = issued(&mut slots, subject).await;
    let (_, new) = helper(&mut slots, key(1, 1));
    assert!(new);
    for id in 2..=8 {
        helper(&mut slots, key(1, id));
    }
    assert!(matches!(
        slots.reserve_helper(key(5, 9), PARENT, false, Some(&evidence)),
        Err(Failure::Unauthorized)
    ));
    assert!(matches!(
        slots.reserve_helper(subject, PARENT, false, Some(&evidence)),
        Err(Failure::Busy)
    ));

    let done = slots.helpers[&key(1, 1)].clone();
    done.stop();
    assert!(matches!(
        slots.reserve_helper(subject, PARENT, false, Some(&evidence)),
        Err(Failure::Busy)
    ));
    remove(&mut slots.helpers, key(1, 1), &done);
    done.finished();
    let (started, created) = slots
        .reserve_helper(subject, PARENT, false, Some(&evidence))
        .unwrap();
    assert!(created);
    assert!(matches!(
        slots.reserve_helper(subject, PARENT, false, Some(&evidence)),
        Err(Failure::Unauthorized)
    ));
    process.wait().await;
    remove(&mut slots.probes, subject, &probe_slot);
    probe_slot.task.finished();

    let (_, mut next, new_proof) = issued(&mut slots, subject).await;
    let (same, created) = slots
        .reserve_helper(subject, PARENT, false, Some(&new_proof))
        .unwrap();
    assert!(!created);
    assert!(Arc::ptr_eq(&same, &started));
    assert!(matches!(
        slots.reserve_helper(subject, PARENT, false, Some(&new_proof)),
        Err(Failure::Unauthorized)
    ));
    next.wait().await;
}
