use super::*;

fn target() -> Target {
    Target::new(
        Uuid::from_u128(1),
        Uuid::from_u128(2),
        Uuid::from_u128(3),
        Uuid::from_u128(4),
    )
    .unwrap()
}

#[test]
fn their_plain_and_application_arrow_bytes_match_the_native_pty_contract() {
    let keys = KeySequence::parse(&["esc", "up", "C-c", "Return"]).unwrap();
    assert_eq!(keys.bytes(false), b"\x1b\x1b[A\x03\r");
    assert_eq!(keys.bytes(true), b"\x1b\x1bOA\x03\r");
    let keys = KeySequence::parse(&["down", "right", "left", "SHIFT+ALt+up", "ctrl+left"]).unwrap();
    assert_eq!(keys.bytes(false), b"\x1b[B\x1b[C\x1b[D\x1b[1;4A\x1b[1;5D");
    assert_eq!(keys.bytes(true), b"\x1bOB\x1bOC\x1bOD\x1b[1;4A\x1b[1;5D");
}

#[test]
fn named_and_modified_keys_match_the_typescript_sequences() {
    let examples: &[(&str, &[u8])] = &[
        ("f1", b"\x1bOP"),
        ("ctrl+F4", b"\x1b[1;5S"),
        ("f5", b"\x1b[15~"),
        ("f6", b"\x1b[17~"),
        ("ctrl+alt+shift+f12", b"\x1b[24;8~"),
        ("Option+Escape", b"\x1b\x1b"),
        ("meta+return", b"\x1b\r"),
        ("alt+BS", b"\x1b\x7f"),
        ("bacKspace", b"\x7f"),
        ("SHIFT+TAB", b"\x1b[Z"),
        ("tab", b"\t"),
        ("ctrl+@", b"\0"),
        ("ctrl+space", b"\0"),
        ("ctrl+?", b"\x7f"),
        ("ctrl+backslash", b"\x1c"),
        ("control+alt+c", b"\x1b\x03"),
        ("B", b"B"),
        ("shift+percent", b"%"),
        ("+", b"+"),
        ("shift+alt+plus", b"\x1b+"),
        ("\u{feff} alt + ね ", "\x1bね".as_bytes()),
        ("🧪", "🧪".as_bytes()),
    ];
    for (key, expected) in examples {
        let keys = KeySequence::parse(&[*key]).unwrap_or_else(|error| panic!("{key}: {error:?}"));
        assert_eq!(keys.bytes(false), *expected, "{key}");
        assert_eq!(keys.bytes(true), *expected, "{key}");
    }
}

#[test]
fn an_invalid_item_rejects_the_entire_sequence_and_the_count_is_bounded() {
    for key in [
        "",
        "ctrl",
        "ctrl++a",
        "mo+enter",
        "ctrl+enter",
        "ctrl+alt+shift+tab",
        "ctrl+ね",
        "ctrl+percent",
        "f13",
        "f01",
        "x+y",
        "ctrl+escape",
        "shift+backspace",
    ] {
        assert_eq!(
            KeySequence::parse(&["Return", key]),
            Err(Invalid::Key(1)),
            "{key}"
        );
    }
    assert_eq!(KeySequence::parse(&[] as &[&str]), Err(Invalid::Count));
    assert_eq!(
        KeySequence::parse(&["up"; MAX_KEYS + 1]),
        Err(Invalid::Count)
    );
    let keys = KeySequence::parse(&["ctrl+alt+shift+f12"; MAX_KEYS]).unwrap();
    assert_eq!(keys.bytes(false).len(), 7 * MAX_KEYS);
    assert_eq!(keys.bytes(true), keys.bytes(false));
}

#[test]
fn the_request_requires_canonical_distinct_current_ids_and_only_named_keys() {
    let target = target();
    let raw = target.parameters(&["up".into(), "esc".into()]);
    assert_eq!(
        Request::parse(&raw).unwrap(),
        Request {
            target,
            keys: KeySequence::parse(&["up", "esc"]).unwrap()
        }
    );
    for (field, value) in [
        ("workspace_id", json!(Uuid::nil())),
        ("pane_id", json!(Uuid::from_u128(1))),
        ("agent_id", json!("00000000000000000000000000000004")),
        ("extra", json!(true)),
    ] {
        let mut invalid = raw.clone();
        invalid[field] = value;
        assert_eq!(Request::parse(&invalid), Err(Invalid::Shape), "{field}");
    }
    let mut invalid = raw.clone();
    invalid["keys"] = json!(["enter", true]);
    assert_eq!(Request::parse(&invalid), Err(Invalid::Key(1)));
}

#[test]
fn receipts_match_a_single_target_and_verified_byte_count() {
    let target = target();
    let bytes = 7;
    for write in [
        Outcome::Written { bytes },
        Outcome::Partial { bytes: 3 },
        Outcome::Unwritten,
        Outcome::Unknown,
    ] {
        let raw = serde_json::to_value(Reply { target, write }).unwrap();
        assert_eq!(Reply::outcome(&raw, target, bytes), Some(write));
        let wrong = Target {
            run_id: Uuid::from_u128(5),
            ..target
        };
        assert_eq!(Reply::outcome(&raw, wrong, bytes), None);
        let mut invalid = raw.clone();
        invalid["write"]["extra"] = json!(true);
        assert_eq!(Reply::outcome(&invalid, target, bytes), None);
    }
    for write in [
        Outcome::Written { bytes: 6 },
        Outcome::Partial { bytes: 0 },
        Outcome::Partial { bytes },
    ] {
        let raw = serde_json::to_value(Reply { target, write }).unwrap();
        assert_eq!(Reply::outcome(&raw, target, bytes), None);
    }
}
