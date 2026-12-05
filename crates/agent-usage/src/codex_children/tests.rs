use super::*;

fn line(value: Value) -> Vec<u8> {
    format!("{value}\n").into_bytes()
}
fn activity(event: &str, child: &str, kind: &str, timestamp: &str) -> Value {
    json!({"type":"event_msg","timestamp":timestamp,"payload":{"type":"item_completed","thread_id":"parent","item":{"type":"SubAgentActivity","id":event,"agent_thread_id":child,"kind":kind,"agent_path":"/root/worker","model":"gpt-test","reasoning_effort":"high"}}})
}
const FIRST: &str = "2026-01-01T00:00:01Z";
const LATER: &str = "2026-01-01T00:00:03Z";

#[test]
fn folds_owned_start_terminal_interaction_and_duplicate_facts() {
    let mut scan = Scan::new("parent");
    scan.consume(&line(
        json!({"type":"session_meta","payload":{"id":"parent","cwd":"/private/project"}}),
    ));
    assert_eq!(scan.parent_cwd(), Some("/private/project"));
    assert!(scan.snapshot().is_none());
    let start = activity("one", "child", "started", FIRST);
    scan.consume(&line(start.clone()));
    scan.consume(&line(start));
    let snapshot = scan.snapshot().unwrap();
    assert_eq!(snapshot.count, 1);
    assert_eq!(snapshot.items[0].description.as_deref(), Some("worker"));
    assert_eq!(snapshot.items[0].reasoning_effort.as_deref(), Some("high"));
    assert_eq!(snapshot.items[0].state, None);
    scan.consume(&line(activity("end", "child", "completed", LATER)));
    assert_eq!(scan.snapshot().unwrap().count, 0);
    let terminal = scan.terminals().unwrap();
    assert_eq!(terminal.len(), 1);
    assert_eq!(terminal[0].terminal_status, "completed");
    scan.consume(&line(activity("again", "child", "interacted", LATER)));
    let snapshot = scan.snapshot().unwrap();
    assert_eq!(snapshot.count_basis, Some("alive"));
    assert_eq!(snapshot.items[0].state, Some("unknown"));
    assert!(scan.terminals().unwrap().is_empty());
    scan.consume(&line(activity("future", "child", "something-new", LATER)));
    assert!(scan.snapshot().is_none());
}

#[test]
fn first_header_and_strict_lifecycle_are_not_invented() {
    let mut scan = Scan::new("parent");
    scan.consume(b"null\n");
    scan.consume(&line(
        json!({"type":"session_meta","payload":{"id":"parent","cwd":"/must-not-appear"}}),
    ));
    assert_eq!(scan.parent_cwd(), None);
    scan.consume(&line(activity("one", "child", "started", FIRST)));
    scan.consume(&line(activity(
        "end",
        "child",
        "completed",
        "2025-01-01T00:00:00Z",
    )));
    assert_eq!(scan.snapshot().unwrap().count, 0);
    assert!(scan.terminals().unwrap().is_empty());
    let mut malformed = activity("bad", "child", "started", FIRST);
    malformed["payload"]["item"]["id"] = json!("bad/id");
    scan.consume(&line(malformed));
    assert!(scan.snapshot().is_none());
    assert!(scan.terminals().is_none());
}

#[test]
fn stream_keeps_fragments_and_proves_oversized_irrelevant_json() {
    let mut scan = Scan::new("parent");
    let row = line(activity("one", "child", "started", FIRST));
    scan.consume(&row[..row.len() - 1]);
    assert!(scan.partial());
    assert!(scan.snapshot().is_none());
    scan.consume(b"\n");
    assert!(!scan.partial());
    assert_eq!(scan.snapshot().unwrap().count, 1);
    let huge = format!(
        "{{\"type\":\"response_item\",\"payload\":{{\"text\":\"{}\"}}}}\n",
        "é".repeat(MAX_LINE)
    );
    for chunk in huge.as_bytes().chunks(173) {
        scan.consume(chunk);
    }
    assert!(!scan.invalid());
    assert_eq!(scan.snapshot().unwrap().count, 1);
    let mut bad = Scan::new("parent");
    let huge = format!(
        "{{\"type\":\"event_msg\",\"payload\":{{\"type\":\"item_completed\",\"item\":{{\"type\":\"SubAgentActivity\",\"x\":\"{}\"}}}}}}\n",
        "x".repeat(MAX_LINE)
    );
    bad.consume(huge.as_bytes());
    assert!(bad.invalid());
}

#[test]
fn oversized_syntax_utf8_duplicate_discriminators_and_late_types_fail_closed() {
    for suffix in [
        "\\q\"}}\n",
        "\"},\"type\":\"response_item\"}\n",
        "\"}} trailing\n",
    ] {
        let mut scan = Scan::new("parent");
        let text = format!(
            "{{\"type\":\"response_item\",\"payload\":{{\"text\":\"{}{suffix}",
            "x".repeat(MAX_LINE)
        );
        scan.consume(text.as_bytes());
        assert!(scan.invalid());
    }
    let mut invalid = Scan::new("parent");
    let mut bytes = format!(
        "{{\"type\":\"response_item\",\"payload\":\"{}",
        "x".repeat(MAX_LINE)
    )
    .into_bytes();
    bytes.extend_from_slice(&[0xff, b'"', b'}', b'\n']);
    invalid.consume(&bytes);
    assert!(invalid.invalid());
    let mut late = Scan::new("parent");
    let text = format!(
        "{{\"irrelevant\":\"{}\",\"type\":\"response_item\"}}\n",
        "x".repeat(MAX_LINE)
    );
    late.consume(text.as_bytes());
    assert!(late.invalid());
}

#[test]
fn envelope_syntax_and_utf8_are_independent_of_chunk_boundaries() {
    let values = [
        json!(null),
        json!(true),
        json!(false),
        json!(0),
        json!(-1),
        json!(1.25e-10),
        json!("猫🙂\\\"\n\t"),
        json!([]),
        json!({}),
        json!([null,{"x":[1,"a"]}]),
    ];
    for size in [1, 2, 3, 7, 64, 4096] {
        for value in &values {
            let input=json!({"timestamp":"2026-11-07","type":"response_item","payload":{"type":"message","content":value},"metadata":{}}).to_string();
            let mut envelope = Envelope::default();
            for chunk in input.as_bytes().chunks(size) {
                assert!(envelope.feed(chunk));
            }
            assert!(envelope.finish());
        }
        for invalid in [
            r#"{"type":"response_item","payload":[1,]}"#,
            r#"{"type":"response_item","payload":{"x":}}"#,
            r#"{"type":"response_item","payload":{"x":true false}}"#,
            r#"{"type":"response_item","payload":"bad\q"}"#,
            r#"{"type":"response_item","payload":"bad\u00xy"}"#,
            r#"{"type":"response_item","payload":01}"#,
            r#"{"type":"response_item","payload":1e}"#,
            r#"{"type":"response_item"} {}"#,
            r#"{"type":"response_item","\u0074ype":"event_msg"}"#,
            r#"{"type":"event_msg","payload":{"type":"item_completed","item":{"type":"SubAgentActivity"}}}"#,
        ] {
            let mut envelope = Envelope::default();
            let mut okay = true;
            for chunk in invalid.as_bytes().chunks(size) {
                if !envelope.feed(chunk) {
                    okay = false;
                    break;
                }
            }
            assert!(!(okay && envelope.finish()), "{invalid}");
        }
    }
}

#[test]
fn provider_shape_retains_formal_only_terminal_evidence() {
    // Redacted, fixed provider-shaped records; no host or user state.
    let parent = "01a1b40b-3f14-79e2-b1e4-34b3b507468c";
    let child = "01a1b40b-4c9a-7bb1-ac8b-3400a49e52d8";
    let record = |event: &str, kind: &str, timestamp: &str| json!({"timestamp":timestamp,"ordinal":15,"type":"event_msg","payload":{"type":"item_completed","thread_id":parent,"turn_id":"01a1b40b-40de-7121-9c1f-9e4e2b6af123","item":{"type":"SubAgentActivity","model":"gpt-6-luna","reasoning_effort":"low","id":event,"kind":kind,"agent_thread_id":child,"agent_path":"/root/probe_child"},"started_at_ms":1794022001828_u64,"completed_at_ms":1794022001830_u64}});
    let mut scan = Scan::new(parent);
    scan.consume(&line(record(
        "call_one",
        "started",
        "2026-11-07T03:26:41.830Z",
    )));
    let active = scan.snapshot().unwrap();
    assert_eq!(active.count, 1);
    assert_eq!(active.items[0].id, child);
    assert_eq!(active.items[0].depth, 1);
    assert_eq!(active.items[0].reasoning_effort_basis, Some("creation"));
    scan.consume(&line(record(
        "call_end",
        "completed",
        "2026-11-07T03:26:44.552Z",
    )));
    let facts = scan.terminals().unwrap();
    assert_eq!(facts.len(), 1);
    assert_eq!(facts[0].started_at_ms, 1794022001830);
    assert_eq!(facts[0].ended_at_ms, 1794022004552);
    assert_eq!(facts[0].terminal_status, "completed");
}

#[test]
fn bounded_members_and_deduplication_fail_closed_when_exhausted() {
    let mut members = Scan::new("parent");
    for n in 0..=MAX {
        members.consume(&line(activity(
            &format!("event-{n}"),
            &format!("child-{n}"),
            "started",
            FIRST,
        )));
    }
    assert!(members.snapshot().is_none());
    assert!(members.terminals().is_none());
    let mut events = Scan::new("parent");
    events.consume(&line(activity("initial", "child", "started", FIRST)));
    for n in 0..MAX_IDS {
        events.consume(&line(activity(
            &format!("event-{n}"),
            "child",
            "interacted",
            LATER,
        )));
    }
    assert!(events.snapshot().is_none());
    assert!(events.terminals().is_none());
}
