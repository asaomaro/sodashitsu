use super::*;
use serde_json::{Value, json};

fn at(millis: u64) -> UtcMillis {
    UtcMillis::new(millis).unwrap()
}

fn workspace() -> Id {
    Id::parse("a1c21809-325a-4190-8012-111111111111").unwrap()
}

fn fixture() -> Value {
    json!({
        "label":"朝の確認","enabled":true,
        "trigger":{"kind":"interval","start_ms":600_000,"every_minutes":4},
        "action":{"kind":"command","workspace_id":workspace(),"command":"  printf '%s' 日本語\n"},
        "timeout_seconds":30,
    })
}

fn parse(value: &Value) -> Result<Draft> {
    Draft::parse(value.to_string().as_bytes())
}

#[test]
fn strict_draft_round_trips_without_changing_the_command_or_its_target() {
    let value = fixture();
    let draft = parse(&value).unwrap();
    assert_eq!(serde_json::to_value(&draft).unwrap(), value);
    assert_eq!(draft.label(), "朝の確認");
    assert!(draft.enabled());
    assert_eq!(draft.timeout(), Duration::from_secs(30));
    let Action::Command {
        workspace_id,
        command,
    } = draft.action()
    else {
        panic!("expected command");
    };
    assert_eq!(*workspace_id, workspace());
    assert_eq!(command, "  printf '%s' 日本語\n");
}

#[test]
fn invalid_time_targets_and_action_shapes_are_rejected() {
    let examples = [
        (
            "trigger",
            json!({"kind":"once","at_ms":253402300800000_u64}),
        ),
        ("trigger", json!({"kind":"once","at_ms":-1})),
        (
            "trigger",
            json!({"kind":"interval","start_ms":0,"every_minutes":0}),
        ),
        (
            "trigger",
            json!({"kind":"interval","start_ms":0,"every_minutes":525601}),
        ),
        (
            "action",
            json!({"kind":"command","workspace_id":"A1C21809-325A-4190-8012-111111111111","command":"echo x"}),
        ),
        (
            "action",
            json!({"kind":"agent","pane_id":"00000000-0000-0000-0000-000000000000","text":"w"}),
        ),
        (
            "action",
            json!({"kind":"agent","pane_id":workspace(),"text":" \n"}),
        ),
        (
            "action",
            json!({"kind":"agent","pane_id":workspace(),"text":"a\0b"}),
        ),
        (
            "action",
            json!({"kind":"agent","pane_id":workspace(),"text":"w","command":"other"}),
        ),
        ("timeout_seconds", json!(0)),
        ("timeout_seconds", json!(86401)),
        ("label", json!("new\nline")),
        ("label", json!("　")),
    ];
    for (key, value) in examples {
        let mut input = fixture();
        input[key] = value;
        assert!(matches!(parse(&input), Err(Error::Invalid)), "{key}");
    }
    let duplicate = fixture().to_string().replacen('{', r#"{"label":"old","#, 1);
    assert!(matches!(
        Draft::parse(duplicate.as_bytes()),
        Err(Error::Invalid)
    ));
    let mut extra = fixture();
    extra["next_run_at"] = json!("old storage");
    assert!(matches!(parse(&extra), Err(Error::Invalid)));
}

#[test]
fn enforces_utf8_body_and_unicode_label_limits() {
    let mut value = fixture();
    value["label"] = json!("📄".repeat(100));
    value["action"]["command"] = json!("字".repeat(5461) + "!");
    assert!(parse(&value).is_ok());
    value["action"]["command"] = json!("字".repeat(5462));
    assert!(matches!(parse(&value), Err(Error::Limit)));
    value["action"]["command"] = json!("ok");
    value["label"] = json!("📄".repeat(101));
    assert!(matches!(parse(&value), Err(Error::Limit)));
    assert!(matches!(
        Draft::parse(&vec![b' '; MAX_DRAFT_BYTES + 1]),
        Err(Error::Limit)
    ));
}

#[test]
fn interval_alignment_checks_exact_and_elapsed_boundaries() {
    let draft = parse(&fixture()).unwrap();
    assert_eq!(draft.initial_time(at(0)), Some(at(600_000)));
    assert_eq!(draft.initial_time(at(600_000)), Some(at(600_000)));
    assert_eq!(draft.following_time(at(600_000)), Some(at(840_000)));
    assert_eq!(draft.initial_time(at(600_001)), Some(at(840_000)));
    assert_eq!(draft.initial_time(at(1_080_000)), Some(at(1_080_000)));
    assert_eq!(draft.following_time(at(1_079_999)), Some(at(1_080_000)));
    assert_eq!(draft.following_time(at(1_080_000)), Some(at(1_320_000)));
    assert_eq!(draft.following_time(at(UtcMillis::MAX)), None);
}

#[test]
fn once_can_be_due_from_a_past_time_and_never_repeats() {
    let job = Draft::new(
        "一度だけ".into(),
        true,
        Trigger::Once { at_ms: at(3) },
        Action::Agent {
            pane_id: workspace(),
            text: "確認してください".into(),
        },
        86_400,
    )
    .unwrap();
    assert_eq!(job.initial_time(at(5)), Some(at(3)));
    assert_eq!(job.following_time(at(5)), None);
    let mut disabled = fixture();
    disabled["enabled"] = json!(false);
    assert_eq!(parse(&disabled).unwrap().initial_time(at(600_000)), None);
    assert_eq!(parse(&disabled).unwrap().following_time(at(600_000)), None);
}

#[test]
fn schedule_definition_requires_objects_at_each_named_boundary() {
    let source = fixture();
    let positional = json!([
        source["label"],
        source["enabled"],
        source["trigger"],
        source["action"],
        source["timeout_seconds"]
    ]);
    assert!(matches!(parse(&positional), Err(Error::Invalid)));
    assert!(serde_json::from_value::<Draft>(positional).is_err());
    for (field, shape) in [
        ("trigger", json!(["once", 0])),
        ("action", json!(["command", workspace(), "echo demo"])),
    ] {
        let mut invalid = source.clone();
        invalid[field] = shape;
        assert!(matches!(parse(&invalid), Err(Error::Invalid)), "{field}");
    }
}

#[test]
fn schedule_definition_drops_oversized_spare_string_capacity() {
    let mut label = String::with_capacity(1024 * 1024);
    label.push_str("label");
    let mut input = String::with_capacity(1024 * 1024);
    input.push_str("content");
    let draft = Draft::new(
        label,
        true,
        Trigger::Once { at_ms: at(1) },
        Action::Command {
            workspace_id: workspace(),
            command: input,
        },
        8,
    )
    .unwrap();
    assert!(draft.0.label.capacity() <= 400);
    let Action::Command { command, .. } = draft.action() else {
        unreachable!()
    };
    assert!(command.capacity() <= MAX_ACTION_BYTES);
}

#[test]
fn direct_serde_draft_rejects_duplicate_definition_and_nested_keys() {
    let source = fixture().to_string();
    assert!(serde_json::from_str::<Draft>(&source).is_ok());
    for (old, duplicate) in [
        (
            r#""label":"朝の確認""#,
            r#""label":"別","label":"朝の確認""#,
        ),
        (r#""kind":"command""#, r#""kind":"agent","kind":"command""#),
        (
            r#""workspace_id":"a1c21809-325a-4190-8012-111111111111""#,
            r#""workspace_id":"a1c21809-325a-4190-8012-000000000001","workspace_id":"a1c21809-325a-4190-8012-111111111111""#,
        ),
    ] {
        assert!(source.contains(old));
        let repeated = source.replace(old, duplicate);
        assert!(serde_json::from_str::<Draft>(&repeated).is_err(), "{old}");
        assert!(matches!(
            Draft::parse(repeated.as_bytes()),
            Err(Error::Invalid)
        ));
    }
}

#[test]
fn agent_schedule_validates_the_text_left_after_nested_paste_markers() {
    let mut value = fixture();
    let set_text = |value: &mut Value, text: &str| {
        value["action"] = json!({"kind":"agent", "pane_id":workspace(), "text":text});
    };
    let first = "\x1b[200~";
    let last = "\x1b[201~";
    let nested = "\x1b[20\x1b[201~1~";
    for text in [
        format!("{first}{nested}{last}"),
        format!("{first} \t\r\n{last}"),
        "hello\u{1b}[D".into(),
        "hello\u{007f}".into(),
        "hello\0world".into(),
    ] {
        set_text(&mut value, &text);
        assert!(matches!(parse(&value), Err(Error::Invalid)), "{text:?}");
    }
    set_text(
        &mut value,
        &format!("{first}先頭\n\t{nested}本文\r\n{last} "),
    );
    let accepted = parse(&value).unwrap();
    assert_eq!(accepted.action().input(), "先頭\n\t本文\r\n ");

    let longest = "🧭".repeat(MAX_ACTION_BYTES / 4);
    set_text(&mut value, &longest);
    assert_eq!(parse(&value).unwrap().action().input(), longest);
    set_text(&mut value, &(longest + "x"));
    assert!(matches!(parse(&value), Err(Error::Limit)));
}
