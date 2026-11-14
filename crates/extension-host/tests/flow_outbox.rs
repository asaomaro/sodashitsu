use sodashitsu_extension_host::flow::{
    Delivery, Enqueued, OUT_QUEUE_BYTES, OUT_QUEUE_LINES, Outbox,
};
fn bounded(q: &Outbox) {
    let s = q.stats();
    assert!(s.bytes <= OUT_QUEUE_BYTES);
    assert!(s.lines <= OUT_QUEUE_LINES);
}
fn drain(q: &mut Outbox) -> Vec<String> {
    let mut out = Vec::new();
    while q.front().is_some() {
        out.push(q.ack_front().unwrap());
        bounded(q);
    }
    out
}
#[test]
fn original_queue_traces() {
    let fixture: serde_json::Value = serde_json::from_str(include_str!(
        "../../../fixtures/extensions/flow-control.json"
    ))
    .unwrap();
    let cases = fixture["queues"].as_array().unwrap();
    assert_eq!(cases.len(), 4);
    for (i, case) in cases.iter().enumerate() {
        let mut q = Outbox::default();
        let mut output = Vec::new();
        for op in case["ops"].as_array().unwrap() {
            if op["drain"] == true {
                output.extend(drain(&mut q));
            } else {
                let delivery = match op["policy"].as_str().unwrap() {
                    "required" => Delivery::Required,
                    "droppable" => Delivery::Droppable,
                    "panes" => Delivery::Panes,
                    _ => panic!("unknown policy"),
                };
                q.enqueue(op["text"].as_str().unwrap().into(), delivery)
                    .unwrap();
            }
            bounded(&q);
        }
        output.extend(drain(&mut q));
        let expected: Vec<_> = case["output"]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v.as_str().unwrap())
            .collect();
        assert_eq!(output, expected, "case {i}");
        assert_eq!(q.stats().stop_required, case["stopped"].as_bool().unwrap());
    }
}
#[test]
fn utf8_and_lf_are_counted_and_invalid_lf_preserves_state() {
    let mut q = Outbox::default();
    q.enqueue("操".into(), Delivery::Required).unwrap();
    assert_eq!(q.stats().bytes, 4);
    let before = q.stats();
    assert!(q.enqueue("x\ny".into(), Delivery::Required).is_err());
    assert_eq!(q.stats(), before);
    assert_eq!(q.front(), Some("操"));
    assert_eq!(q.front(), Some("操"));
    assert_eq!(q.stats(), before);
    assert_eq!(q.ack_front().as_deref(), Some("操"));
    assert_eq!(q.stats().bytes, 0);
    assert!(q.ack_front().is_none());
}
#[test]
fn exact_byte_capacity_and_required_overflow_are_explicit_and_sticky() {
    let mut q = Outbox::default();
    assert_eq!(
        q.enqueue("a".repeat(OUT_QUEUE_BYTES - 1), Delivery::Required)
            .unwrap(),
        Enqueued::Queued
    );
    assert_eq!(q.stats().bytes, OUT_QUEUE_BYTES);
    assert_eq!(
        q.enqueue("".into(), Delivery::Droppable).unwrap(),
        Enqueued::Dropped
    );
    bounded(&q);
    assert_eq!(
        q.enqueue("x".into(), Delivery::Required).unwrap(),
        Enqueued::StopRequired
    );
    q.ack_front();
    assert_eq!(
        q.enqueue("after".into(), Delivery::Required).unwrap(),
        Enqueued::StopRequired
    );
    let mut q = Outbox::default();
    assert_eq!(
        q.enqueue("x".repeat(OUT_QUEUE_BYTES), Delivery::Droppable)
            .unwrap(),
        Enqueued::Dropped
    );
    bounded(&q);
}
#[test]
fn oversized_coalesce_preserves_old_snapshot_and_bounds() {
    let mut q = Outbox::default();
    q.enqueue("old".into(), Delivery::Panes).unwrap();
    q.enqueue("r".repeat(OUT_QUEUE_BYTES - 5), Delivery::Required)
        .unwrap();
    let before = q.stats();
    assert_eq!(before.bytes, OUT_QUEUE_BYTES);
    assert_eq!(
        q.enqueue("larger".into(), Delivery::Panes).unwrap(),
        Enqueued::Dropped
    );
    assert_eq!(q.stats().bytes, before.bytes);
    assert_eq!(q.stats().pending_drops, 1);
    assert_eq!(q.front(), Some("old"));
    bounded(&q);
}
#[test]
fn coalesce_replaces_in_place_without_counting_drop() {
    let mut q = Outbox::default();
    q.enqueue("first".into(), Delivery::Required).unwrap();
    q.enqueue("old".into(), Delivery::Panes).unwrap();
    q.enqueue("last".into(), Delivery::Required).unwrap();
    assert_eq!(
        q.enqueue("new".into(), Delivery::Panes).unwrap(),
        Enqueued::Replaced
    );
    assert_eq!(drain(&mut q), ["first", "new", "last"]);
    assert_eq!(q.stats().pending_drops, 0);
}
#[test]
fn drop_marker_count_is_recovered_when_the_marker_is_evicted() {
    let mut q = Outbox::default();
    for i in 0..OUT_QUEUE_LINES {
        q.enqueue(format!("event{i}"), Delivery::Droppable).unwrap();
    }
    q.enqueue("overflow".into(), Delivery::Droppable).unwrap();
    assert_eq!(q.stats().pending_drops, 1);
    q.ack_front();
    q.front();
    assert_eq!(q.stats().pending_drops, 0); // Marker now at back.
    // Large required response evicts all droppable entries, including the marker.
    q.enqueue("r".repeat(OUT_QUEUE_BYTES - 1), Delivery::Required)
        .unwrap();
    bounded(&q);
    assert_eq!(q.stats().pending_drops, 512);
    let output = drain(&mut q);
    assert_eq!(output.len(), 2);
    assert_eq!(output[1], "{\"type\":\"ext.dropped\",\"count\":512}");
}
#[cfg(feature = "process")]
#[test]
fn transport_and_outbox_capacity_constants_match() {
    assert_eq!(
        OUT_QUEUE_BYTES,
        sodashitsu_extension_host::process::INPUT_BYTES
    );
    assert_eq!(
        OUT_QUEUE_LINES,
        sodashitsu_extension_host::process::INPUT_LINES
    );
}

#[test]
fn queue_does_not_retain_unused_string_capacity() {
    let mut q = Outbox::default();
    let mut text = String::with_capacity(16 * 1024 * 1024);
    text.push('x');
    q.enqueue(text, Delivery::Required).unwrap();
    assert_eq!(q.stats().bytes, 2);
    let returned = q.ack_front().unwrap();
    assert!(
        returned.capacity() <= 1024,
        "retained excess allocation: {}",
        returned.capacity()
    );
}

#[test]
fn upstream_drops_merge_with_saturated_queue_without_losing_counts() {
    let mut q = Outbox::default();
    for _ in 0..OUT_QUEUE_LINES {
        q.enqueue("x".into(), Delivery::Required).unwrap();
    }
    q.note_dropped(27);
    assert_eq!(q.stats().pending_drops, 27);
    let lines = drain(&mut q);
    assert_eq!(lines.len(), OUT_QUEUE_LINES + 1);
    assert!(lines[..OUT_QUEUE_LINES].iter().all(|line| line == "x"));
    assert_eq!(
        lines.last().unwrap(),
        r#"{"type":"ext.dropped","count":27}"#
    );
    assert_eq!(q.stats().pending_drops, 0);
    assert_eq!(q.stats().bytes, 0);
}
