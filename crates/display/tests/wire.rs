use serde_json::{Value, json};
use sodashitsu_display::{
    Action, Command, Content, Data, Error, Format, Id, Kind, Target, Title, limits,
};

const PANE: &str = "11111111-1111-4111-8111-111111111111";
const FACE: &str = "aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa";
const VERSION: &str = "bbbbbbbb-bbbb-4bbb-8bbb-bbbbbbbbbbbb";
fn set() -> Value {
    json!({"paneId":PANE,"name":"status_1-A","kind":"panel","format":"text","content":"hello"})
}
fn parsed(value: &Value) -> sodashitsu_display::Set {
    match Command::from_value("display.set", Some(value)).unwrap() {
        Command::Set(value) => value,
        other => panic!("wrong {other:?}"),
    }
}

#[test]
fn canonical_non_nil_identity_and_target_cannot_adopt_aliases() {
    let id = Id::parse(FACE).unwrap();
    assert_eq!(id.to_string(), FACE);
    assert_eq!(serde_json::to_value(id).unwrap(), FACE);
    for wrong in [
        FACE.to_uppercase(),
        FACE.replace('-', ""),
        format!("urn:uuid:{FACE}"),
        "00000000-0000-0000-0000-000000000000".into(),
        format!("{FACE} "),
    ] {
        assert_eq!(Id::parse(&wrong), Err(Error::Invalid));
    }
    assert_eq!(Id::from_uuid(uuid::Uuid::nil()), Err(Error::Invalid));
    let generated = Id::new().unwrap();
    assert_eq!(Id::parse(&generated.to_string()).unwrap(), generated);
    let target = Target::from_value(&json!({"pane_id":PANE,"id":FACE,"version":VERSION})).unwrap();
    assert_eq!(target.pane(), Id::parse(PANE).unwrap());
    assert_eq!(target.id(), id);
    assert_eq!(target.version().to_string(), VERSION);
    for wrong in [
        json!({"paneId":PANE,"id":FACE,"version":VERSION}),
        json!({"pane_id":PANE,"id":FACE,"version":VERSION,"owner":"forged"}),
        json!({"pane_id":PANE,"id":FACE,"version":null}),
    ] {
        assert!(Target::from_value(&wrong).is_err());
    }
}

#[test]
fn current_set_owns_bounded_utf8_and_uses_explicit_optional_defaults() {
    let original = set();
    let value = parsed(&original);
    assert_eq!(value.pane().to_string(), PANE);
    assert_eq!(value.name().as_str(), "status_1-A");
    assert_eq!(value.kind(), Kind::Panel);
    assert_eq!(value.format(), Format::Text);
    assert_eq!(value.content().as_str(), "hello");
    assert_eq!(value.size(), 320);
    assert!(value.title().is_none());
    assert_eq!(value.ttl_ms(), None);
    assert!(!value.collapsed());
    let detailed = json!({"paneId":PANE,"name":"x","kind":"band","format":"script-html",
        "content":"","title":"日本語🧭","size":96,"ttlMs":1000,"collapsed":true});
    let value = parsed(&detailed);
    assert_eq!(value.size(), 96);
    assert_eq!(value.title().unwrap().as_str(), "日本語🧭");
    assert_eq!(value.content().bytes(), 0);
    assert_eq!(value.ttl_ms(), Some(1000));
    assert!(value.collapsed());
    assert_eq!(value.format(), Format::ScriptHtml);
    drop(detailed);
    assert_eq!(value.title().unwrap().as_str(), "日本語🧭");
}

#[test]
fn strict_fields_unknown_formats_and_null_optionals_have_no_fallback() {
    let mut cases = Vec::new();
    for (key, value) in [
        ("format", json!("future")),
        ("kind", json!("terminal")),
        ("size", json!(160.0)),
        ("size", json!(159)),
        ("size", json!(801)),
        ("ttlMs", json!(999)),
        ("ttlMs", json!(86_400_001u64)),
        ("ttlMs", json!(-1)),
        ("title", Value::Null),
        ("collapsed", json!("false")),
        ("name", json!("../x")),
        ("name", json!("日本")),
        ("name", json!("")),
        ("content", Value::Null),
        ("ttl_ms", json!(1000)),
        ("owner", json!("forged")),
    ] {
        let mut input = set();
        input[key] = value;
        cases.push(input);
    }
    let mut missing = set();
    missing.as_object_mut().unwrap().remove("content");
    cases.push(missing);
    for input in cases {
        assert!(
            Command::from_value("display.set", Some(&input)).is_err(),
            "{input}"
        );
    }
    assert_eq!(
        Command::from_value("display.unknown", None).unwrap_err(),
        Error::Unsupported
    );
    assert!(Command::from_value("display.set", None).is_err());
}

#[test]
fn duplicate_keys_invalid_utf8_and_oversized_encoded_requests_are_rejected() {
    let duplicate = format!(
        r#"{{"paneId":"{PANE}","name":"a","name":"b","kind":"panel","format":"text","content":"x"}}"#
    );
    assert_eq!(
        Command::parse("display.set", duplicate.as_bytes()).unwrap_err(),
        Error::Invalid
    );
    assert_eq!(
        Command::parse("display.features", b"{\"x\":\"\xff\"}").unwrap_err(),
        Error::Invalid
    );
    assert!(Command::parse("display.features", b"{} {}").is_err());
    let mut escaped = set();
    escaped["content"] = json!("\0".repeat(limits::CONTENT_BYTES));
    assert_eq!(
        Command::from_value("display.set", Some(&escaped)).unwrap_err(),
        Error::Limit
    );
    assert_eq!(
        Command::parse("display.set", &vec![b' '; limits::REQUEST_BYTES + 1]).unwrap_err(),
        Error::Limit
    );
}

#[test]
fn utf8_content_budget_is_bytes_and_title_budget_is_scalars() {
    let content = "界".repeat(limits::CONTENT_BYTES / 3) + &"a".repeat(limits::CONTENT_BYTES % 3);
    assert_eq!(
        Content::new(&content).unwrap().bytes(),
        limits::CONTENT_BYTES
    );
    assert_eq!(
        Content::new(&(content.clone() + "a")).unwrap_err(),
        Error::Limit
    );
    let mut input = set();
    input["content"] = json!(content);
    assert_eq!(parsed(&input).content().bytes(), limits::CONTENT_BYTES);
    input["content"] = json!(input["content"].as_str().unwrap().to_owned() + "a");
    assert_eq!(
        Command::from_value("display.set", Some(&input)).unwrap_err(),
        Error::Limit
    );
    assert!(Title::parse(&"🧭".repeat(80)).is_ok());
    assert_eq!(Title::parse(&"🧭".repeat(81)), Err(Error::Limit));
    for title in ["new\nline", "\u{202e}hidden", "\u{2066}hidden", "\u{7f}"] {
        assert_eq!(Title::parse(title), Err(Error::Invalid));
    }
}

#[test]
fn title_rejects_all_bidi_controls_but_allows_normal_rtl_and_joiners() {
    for control in [
        0x061c, 0x200e, 0x200f, 0x202a, 0x202b, 0x202c, 0x202d, 0x202e, 0x2066, 0x2067, 0x2068,
        0x2069,
    ] {
        let title = format!("a{}b", char::from_u32(control).unwrap());
        assert_eq!(Title::parse(&title), Err(Error::Invalid), "U+{control:04X}");
        let mut input = set();
        input["title"] = json!(title);
        assert_eq!(
            Command::from_value("display.set", Some(&input)).unwrap_err(),
            Error::Invalid,
            "U+{control:04X}"
        );
    }
    for title in ["العربية", "עברית", "a\u{200c}b", "a\u{200d}b"] {
        assert_eq!(Title::parse(title).unwrap().as_str(), title);
    }
}

#[test]
fn close_features_and_list_have_unambiguous_current_shapes() {
    assert!(matches!(
        Command::from_value("display.features", None).unwrap(),
        Command::Features
    ));
    assert!(matches!(
        Command::parse("display.features", b"{}").unwrap(),
        Command::Features
    ));
    for bad in [Value::Null, json!({"wait":true})] {
        assert!(Command::from_value("display.features", Some(&bad)).is_err());
    }
    assert!(matches!(
        Command::from_value("display.list", Some(&json!({"paneId":PANE}))).unwrap(),
        Command::List(_)
    ));
    for bad in [
        json!({"paneId":PANE}),
        json!({"paneId":PANE,"all":false}),
        json!({"paneId":PANE,"name":"x","all":true}),
    ] {
        assert!(Command::from_value("display.close", Some(&bad)).is_err());
    }
    for good in [
        json!({"paneId":PANE,"name":"x"}),
        json!({"paneId":PANE,"all":true}),
    ] {
        assert!(matches!(
            Command::from_value("display.close", Some(&good)).unwrap(),
            Command::Close(_)
        ));
    }
}

#[test]
fn send_preserves_null_integer_precision_and_escaped_byte_limits() {
    for value in [
        Value::Null,
        json!(u64::MAX),
        json!(i64::MIN),
        json!({"array":[true,null,1.25],"__proto__":"ordinary"}),
    ] {
        let data = Data::from_value(&value).unwrap();
        assert_eq!(
            serde_json::from_str::<Value>(&data.to_json().unwrap()).unwrap(),
            value
        );
        let command = Command::from_value(
            "display.send",
            Some(&json!({"paneId":PANE,"name":"x","data":value})),
        )
        .unwrap();
        assert!(matches!(command, Command::Send(_)));
    }
    let exact = Value::String("\n".repeat(limits::SEND_BYTES / 2 - 1));
    assert_eq!(
        Data::from_value(&exact).unwrap().bytes(),
        limits::SEND_BYTES
    );
    let large = Value::String("\n".repeat(limits::SEND_BYTES / 2));
    assert_eq!(Data::from_value(&large).unwrap_err(), Error::Limit);
}

#[test]
fn send_data_node_and_depth_budgets_apply_to_public_values() {
    let mut value = Value::Null;
    for _ in 1..limits::DATA_DEPTH {
        value = json!([value]);
    }
    assert!(Data::from_value(&value).is_ok());
    assert_eq!(Data::from_value(&json!([value])).unwrap_err(), Error::Limit);
    assert!(Data::from_value(&json!(vec![Value::Null; limits::DATA_NODES - 1])).is_ok());
    assert_eq!(
        Data::from_value(&json!(vec![Value::Null; limits::DATA_NODES])).unwrap_err(),
        Error::Limit
    );
}

#[test]
fn action_uses_only_bounded_named_string_fields_and_preserves_absence() {
    let empty = Action::from_value(&json!({"action":"start:job-1"})).unwrap();
    assert!(empty.data().is_none());
    let explicit = Action::from_value(&json!({"action":"go","data":{}})).unwrap();
    assert!(explicit.data().unwrap().is_empty());
    for bad in [
        json!({"action":"x","data":null}),
        json!({"action":"x","data":{"x":1}}),
        json!({"action":"x","data":{"":"v"}}),
        json!({"action":"x","extra":true}),
        json!({"action":"bad name"}),
    ] {
        assert!(Action::from_value(&bad).is_err());
    }
    let mut fields = serde_json::Map::new();
    for n in 0..64 {
        fields.insert(n.to_string(), json!("v"));
    }
    assert!(Action::from_value(&json!({"action":"x","data":fields})).is_ok());
    fields.insert("extra".into(), json!("v"));
    assert_eq!(
        Action::from_value(&json!({"action":"x","data":fields})).unwrap_err(),
        Error::Limit
    );
    assert!(Action::from_value(&json!({"action":"x","data":{"界".repeat(64):"v"}})).is_ok());
    assert!(Action::from_value(&json!({"action":"x","data":{"界".repeat(65):"v"}})).is_err());
}

#[test]
fn action_encoded_data_budget_includes_escaping_and_punctuation() {
    let exact = json!({"action":"x","data":{"x":"\n".repeat((limits::ACTION_BYTES-8)/2)}});
    assert!(Action::from_value(&exact).is_ok());
    let too_large = json!({"action":"x","data":{"x":"\n".repeat((limits::ACTION_BYTES-8)/2+1)}});
    assert_eq!(Action::from_value(&too_large).unwrap_err(), Error::Limit);
}

#[test]
fn debug_and_limits_do_not_leak_content_titles_or_action_data() {
    let mut input = set();
    input["content"] = json!("CONTENT-SECRET");
    input["title"] = json!("TITLE-SECRET");
    let action =
        Action::from_value(&json!({"action":"go","data":{"secret":"ACTION-SECRET"}})).unwrap();
    let data = Data::from_value(&json!({"secret":"DATA-SECRET"})).unwrap();
    let debug = format!("{:?} {action:?} {data:?}", parsed(&input));
    for secret in [
        "CONTENT-SECRET",
        "TITLE-SECRET",
        "ACTION-SECRET",
        "DATA-SECRET",
    ] {
        assert!(!debug.contains(secret));
    }
    let caps = limits::wire();
    assert_eq!(caps["contentBytes"], limits::CONTENT_BYTES);
    assert_eq!(caps["ownerSlots"], 32);
    assert!(caps.get("waitMaxMs").is_none());
    assert!(caps.get("features").is_none());
}

#[test]
fn placement_is_typed_optional_and_kind_checked() {
    use sodashitsu_display::{Dock, Edge};
    let mut panel = set();
    assert_eq!(parsed(&panel).dock(), None);
    for (value, expected) in [
        ("right", Dock::Right),
        ("left", Dock::Left),
        ("top", Dock::Top),
        ("bottom", Dock::Bottom),
        ("float", Dock::Float),
    ] {
        panel["dock"] = json!(value);
        assert_eq!(parsed(&panel).dock(), Some(expected));
    }
    for value in [json!(null), json!("center"), json!(1)] {
        panel["dock"] = value;
        assert!(Command::from_value("display.set", Some(&panel)).is_err());
    }
    panel.as_object_mut().unwrap().remove("dock");
    panel["edge"] = json!("top");
    assert!(Command::from_value("display.set", Some(&panel)).is_err());
    panel["kind"] = json!("band");
    for (value, expected) in [("top", Edge::Top), ("bottom", Edge::Bottom)] {
        panel["edge"] = json!(value);
        assert_eq!(parsed(&panel).edge(), Some(expected));
    }
    panel["dock"] = json!("right");
    assert!(Command::from_value("display.set", Some(&panel)).is_err());
    panel.as_object_mut().unwrap().remove("dock");
    panel["edge"] = json!(null);
    assert!(Command::from_value("display.set", Some(&panel)).is_err());
}
