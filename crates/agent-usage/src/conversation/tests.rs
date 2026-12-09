use super::*;
use serde_json::json;
use sodashitsu_protocol::agent_conversation::{Cursor, FRAME_BYTES, Page};

fn row(value: Value) -> Vec<u8> {
    let mut line = serde_json::to_vec(&value).unwrap();
    line.push(b'\n');
    line
}

fn claude(text: impl Into<String>) -> Vec<u8> {
    row(json!({"message":{"role":"user","content":text.into()}}))
}

fn load(bytes: &[u8], engine: Engine, session: &SessionId, offset: u64) -> PageContent {
    page(
        engine.into(),
        session,
        bytes.len() as u64,
        offset,
        |at, len| {
            let at = at as usize;
            Ok::<_, std::convert::Infallible>(bytes[at..at + len].to_vec())
        },
    )
    .unwrap()
}

// Keep the inputs and expected page split from ConversationService.test.ts in
// the fixed TypeScript reference. Byte positions include skipped records.
#[test]
fn reads_the_same_hundred_and_five_messages_in_order() {
    let session = SessionId::parse("session-1").unwrap();
    let mut bytes = Vec::new();
    let mut positions = Vec::new();
    for n in 0..105 {
        bytes.extend(row(json!({"message":{"role":"user","content":[
            {"type":"tool_result","content":"do not return this"}
        ]}})));
        positions.push(bytes.len());
        bytes.extend(row(
            json!({"timestamp":"2026-10-11T00:00:00Z","cwd":"/work/test",
            "message":{"role":"user","content":[{"type":"text","text":format!("質問{n}")}]}}),
        ));
    }
    let first = load(&bytes, Engine::Claude, &session, 0);
    assert_eq!(first.messages.len(), 100);
    assert!(first.more && !first.partial);
    assert_eq!(bytes[first.end as usize - 1], b'\n');
    let second = load(&bytes, Engine::Claude, &session, first.end);
    assert_eq!(second.messages.len(), 5);
    assert_eq!(second.end, bytes.len() as u64);
    assert!(!second.more && !second.partial);
    for (n, message) in first.messages.iter().chain(&second.messages).enumerate() {
        assert_eq!(message.id, format!("claude:session-1:{}", positions[n]));
        assert_eq!(message.text, format!("質問{n}"));
        assert_eq!(message.role, Role::User);
        assert_eq!(message.at.as_deref(), Some("2026-10-11T00:00:00Z"));
    }
}

#[test]
fn filters_codex_meta_generated_and_tool_records_using_native_shapes() {
    let session = SessionId::parse("session-1").unwrap();
    let mut bytes = [
        row(json!({"type":"session_meta","payload":{"id":"session-1"}})),
        row(json!({"type":"event_msg","payload":{"role":"user","content":"other event"}})),
        row(json!({"type":"response_item","isMeta":true,"payload":{"role":"assistant","content":"meta"}})),
        row(json!({"type":"response_item","isMeta":"true","payload":{"role":"assistant","content":"string marker"}})),
        row(json!({"type":"response_item","payload":{"role":"user","content":[
            {"type":"function_call_output","text":"private tool output"}
        ]}})),
    ]
    .concat();
    for prefix in GENERATED_USER_PREFIXES {
        bytes.extend(row(json!({"type":"response_item","payload":{"role":"user",
            "content":[{"type":"input_text","text":format!("\u{feff}  {prefix} injected")}]
        }})));
    }
    let user = bytes.len();
    bytes.extend(row(
        json!({"type":"response_item","payload":{"role":"user","content":[
            {"type":"input_text","text":"質問"}
        ]}}),
    ));
    let response = bytes.len();
    bytes.extend(row(
        json!({"type":"response_item","payload":{"role":"assistant","content":[
            {"type":"output_text","text":"回答"},{"type":"image_output","text":"hidden"},
            {"type":"text","text":"次の行"}
        ]}}),
    ));
    let output = load(&bytes, Engine::Codex, &session, 0);
    assert!(!output.partial && !output.more);
    assert_eq!(output.messages.len(), 2);
    assert_eq!(output.messages[0].text, "質問");
    assert_eq!(output.messages[0].id, format!("codex:session-1:{user}"));
    assert_eq!(output.messages[1].role, Role::Assistant);
    assert_eq!(output.messages[1].text, "回答\n次の行");
    assert_eq!(output.messages[1].id, format!("codex:session-1:{response}"));
}

#[test]
fn skips_large_and_malformed_records_and_leaves_an_unfinished_tail_for_append() {
    let session = SessionId::parse("session-1").unwrap();
    let mut bytes = claude("前の質問");
    let large_at = bytes.len() as u64;
    bytes.extend(row(
        json!({"message":{"role":"system","content":"x".repeat(1_500_000)}}),
    ));
    let after_large = bytes.len() as u64;
    bytes.extend(b"broken\n");
    let final_id = bytes.len();
    bytes.extend(claude("後の質問"));
    let after_final = bytes.len() as u64;
    let incomplete = claude("完成する質問");
    bytes.extend(&incomplete[..incomplete.len() - 1]);

    let first = load(&bytes, Engine::Claude, &session, 0);
    assert_eq!(first.end, large_at);
    assert!(first.more && !first.partial);
    assert_eq!(first.messages[0].text, "前の質問");
    let skipped = load(&bytes, Engine::Claude, &session, first.end);
    assert_eq!(skipped.end, after_large);
    assert!(skipped.more && skipped.partial && skipped.messages.is_empty());
    let final_page = load(&bytes, Engine::Claude, &session, skipped.end);
    assert_eq!(final_page.end, after_final);
    assert!(final_page.partial && !final_page.more);
    assert_eq!(final_page.messages.len(), 1);
    assert_eq!(final_page.messages[0].text, "後の質問");
    assert_eq!(
        final_page.messages[0].id,
        format!("claude:session-1:{final_id}")
    );

    bytes.push(b'\n');
    let appended = load(&bytes, Engine::Claude, &session, final_page.end);
    assert_eq!(appended.end, bytes.len() as u64);
    assert_eq!(appended.messages.len(), 1);
    assert_eq!(appended.messages[0].text, "完成する質問");
    assert!(!appended.partial && !appended.more);
    assert!(
        load(&bytes, Engine::Claude, &session, appended.end)
            .messages
            .is_empty()
    );
}

#[test]
fn oversized_search_never_reads_past_sixteen_mib() {
    let session = SessionId::parse("session-1").unwrap();
    for newline in [SCAN_BYTES - 1, SCAN_BYTES] {
        let mut total = 0;
        let output = page(
            Engine::Claude.into(),
            &session,
            SCAN_BYTES + 8,
            0,
            |at, len| {
                total += len as u64;
                let mut bytes = vec![b'x'; len];
                if (at..at + len as u64).contains(&newline) {
                    bytes[(newline - at) as usize] = b'\n';
                }
                Ok::<_, std::convert::Infallible>(bytes)
            },
        )
        .unwrap();
        assert_eq!(total, SCAN_BYTES);
        assert!(output.partial && output.messages.is_empty());
        if newline < SCAN_BYTES {
            assert_eq!(output.end, SCAN_BYTES);
            assert!(output.more);
        } else {
            assert_eq!(output.end, 0);
            assert!(!output.more);
        }
    }
}

#[test]
fn oversized_record_followed_only_by_an_unfinished_line_has_no_continuation_yet() {
    let session = SessionId::parse("session-1").unwrap();
    let mut bytes = vec![b'x'; WINDOW as usize + 1];
    bytes.push(b'\n');
    let boundary = bytes.len() as u64;
    let incomplete = claude("追記の回答");
    bytes.extend(&incomplete[..incomplete.len() - 1]);
    let page = load(&bytes, Engine::Claude, &session, 0);
    assert_eq!(page.end, boundary);
    assert!(page.partial && page.messages.is_empty());
    assert!(!page.more);
    bytes.push(b'\n');
    let complete = load(&bytes, Engine::Claude, &session, page.end);
    assert_eq!(complete.messages[0].text, "追記の回答");
}

#[test]
fn shortens_text_at_an_intact_unicode_scalar() {
    let session = SessionId::parse("session-1").unwrap();
    let prefix = "か".repeat(TEXT_UNITS - 1);
    let bytes = claude(format!("{prefix}😺残り"));
    let result = load(&bytes, Engine::Claude, &session, 0);
    assert!(result.partial);
    assert_eq!(result.messages[0].text, prefix);
    let bytes = claude("😺".repeat(TEXT_UNITS / 2));
    assert!(!load(&bytes, Engine::Claude, &session, 0).partial);
}

#[test]
fn keeps_the_first_unfitted_message_for_the_next_real_wire_frame() {
    let session = SessionId::parse(&"a".repeat(128)).unwrap();
    let row = claude("\u{1}".repeat(5445));
    let bytes = row.repeat(32);
    assert!(bytes.len() < WINDOW as usize);
    let first = load(&bytes, Engine::Claude, &session, 0);
    assert_eq!(first.messages.len(), 31);
    assert_eq!(first.end, (31 * row.len()) as u64);
    assert!(first.more && !first.partial);
    let next = load(&bytes, Engine::Claude, &session, first.end);
    assert_eq!(next.messages.len(), 1);
    assert!(!next.more && !next.partial);
    let packet = Page {
        engine: Engine::Claude.into(),
        session_id: session,
        messages: first.messages,
        end: Cursor::new(first.end, "0".repeat(64)).unwrap(),
        more: first.more,
        partial: first.partial,
    }
    .encode(u32::MAX)
    .unwrap();
    assert!(packet.len() < FRAME_BYTES);
}

#[test]
fn notification_suffix_limits_and_reports_missing_lines() {
    let session = SessionId::parse("test-session").unwrap();
    let mut data = Vec::new();
    for i in 0..14 {
        let text = if i == 13 {
            "あ".repeat(651)
        } else {
            format!("message {i}")
        };
        let value =
            serde_json::json!({"type":"response_item", "payload":{"role":"user", "content":text}});
        data.extend_from_slice(value.to_string().as_bytes());
        data.push(b'\n');
    }
    data.extend_from_slice(b"unfinished");
    let excerpt = super::notification_excerpt(
        Engine::Codex.into(),
        &session,
        0,
        data.len() as u64,
        true,
        &data,
    );
    assert_eq!(excerpt.messages.len(), 12);
    assert_eq!(excerpt.messages[0].message.text, "message 2");
    assert_eq!(excerpt.messages[11].message.text.chars().count(), 650);
    assert!(excerpt.messages[11].truncated);
    assert!(excerpt.partial);
    assert!(excerpt.earlier_omitted);
    let excerpt = super::notification_excerpt(
        Engine::Codex.into(),
        &session,
        10,
        data.len() as u64,
        false,
        &data[10..],
    );
    assert!(excerpt.partial && excerpt.earlier_omitted);
}

#[test]
fn muse_uses_only_matching_session_stream_rows() {
    let id = SessionId::parse("01991b28-c400-7000-8000-000000000001").unwrap();
    let mut value = json!({"schema_version":1,"payload_schema_version":1,"stream":{"kind":"session","id":id.as_str()},"recorded_at":1792000000000000i64,"payload_type":"runtime.user_intent.accepted","payload":{"surface":"main","semantic_kind":{"kind":"chat"},"source_session_id":id.as_str(),"model_messages":[{"content":[{"kind":"text","text":"依頼"}]}]}});
    assert_eq!(muse_message_text(&value, &id).unwrap().1, "依頼");
    value["stream"]["id"] = json!("01991b28-c400-7000-8000-000000000002");
    assert!(muse_message_text(&value, &id).is_none());
    value["stream"]["id"] = json!(id.as_str());
    value["payload_schema_version"] = json!(2);
    assert!(muse_message_text(&value, &id).is_none());
}

#[test]
fn grok_and_cursor_accept_only_their_user_and_assistant_text_blocks() {
    let grok = serde_json::json!({"type":"user","content":[{"type":"text","text":"first"},{"type":"tool","text":"private"},{"type":"text","text":"second"}]});
    assert_eq!(grok_message_text(&grok).unwrap().1, "first\nsecond");
    let mut synthetic = grok.clone();
    synthetic["synthetic_reason"] = serde_json::json!("tool");
    assert!(grok_message_text(&synthetic).is_none());
    synthetic["synthetic_reason"] = serde_json::json!("human");
    assert!(grok_message_text(&synthetic).is_some());
    let cursor = serde_json::json!({"role":"assistant","message":{"content":[{"type":"text","text":"answer"},{"type":"other","text":"hidden"}]}});
    assert_eq!(cursor_message_text(&cursor).unwrap().1, "answer");
    let blocks = (0..65)
        .map(|_| serde_json::json!({"type":"text","text":"x"}))
        .collect::<Vec<_>>();
    let bounded = serde_json::json!({"role":"user","message":{"content":blocks}});
    assert_eq!(cursor_message_text(&bounded).unwrap().1.lines().count(), 64);
}

#[test]
fn new_source_created_at_is_only_a_bounded_optional_string() {
    let id = "12345678-1234-4234-8234-123456789abc";
    for engine in [ReportedEngine::Grok, ReportedEngine::Cursor] {
        let session = engine.parse_session(id).unwrap();
        let mut row = if engine == ReportedEngine::Grok {
            serde_json::json!({"type":"assistant","content":"answer"})
        } else {
            serde_json::json!({"role":"assistant","message":{"content":[{"type":"text","text":"answer"}]}})
        };
        assert_eq!(record(&row, engine, &session, 0).unwrap().0.at, None);
        row["created_at"] = serde_json::json!("not-normalized");
        assert_eq!(
            record(&row, engine, &session, 0).unwrap().0.at.as_deref(),
            Some("not-normalized")
        );
        row["created_at"] = serde_json::json!("x".repeat(101));
        assert_eq!(record(&row, engine, &session, 0).unwrap().0.at, None);
    }
}
