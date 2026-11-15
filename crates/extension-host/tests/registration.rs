#![cfg(feature = "registration")]
use serde_json::{Value, json};
use sodashitsu_extension_host::registration::*;
fn program() -> String {
    std::env::current_dir()
        .unwrap()
        .join("native-fixture")
        .to_str()
        .unwrap()
        .into()
}
fn raw() -> Value {
    json!({"id":"demo","execution":{"kind":"native","program":program()}})
}
fn entry(value: Value) -> Result<Entry> {
    Entry::from_value(value, Scope::User)
}
fn doc(value: Value, scope: Scope) -> Result<Document> {
    Document::parse(value.to_string().as_bytes(), scope)
}
#[test]
fn native_and_node_are_distinct_and_do_not_interpret_argv() {
    let mut value = raw();
    value["execution"]["args"] = json!(["$(literal); space", "line\nsecond", "操舵室😀"]);
    let native = entry(value).unwrap();
    match native.execution() {
        Execution::Native { program: exe, args } => {
            assert_eq!(exe, &program());
            assert_eq!(args[0], "$(literal); space");
            assert_eq!(args[1], "line\nsecond");
        }
        _ => panic!("runtime"),
    }
    let node=entry(json!({"id":"js","execution":{"kind":"javascript","script":program(),"node":program(),"args":["--native-argument"]}})).unwrap();
    assert!(matches!(node.execution(), Execution::Javascript { .. }));
    assert_eq!(entry(node.to_value()).unwrap(), node);
    assert!(entry(json!({"id":"old","command":"node old.js"})).is_err());
    assert!(entry(json!({"id":"old","execution":{"kind":"legacy","command":"echo old"}})).is_err());
}
#[test]
fn defaults_option_nulls_and_canonical_permission_order_are_explicit() {
    let first = entry(raw()).unwrap();
    assert_eq!(first.description(), None);
    assert!(first.enabled());
    assert!(first.views().is_empty());
    assert_eq!(first.on_unresponsive(), Unresponsive::Pass);
    let canonical = first.to_value();
    for name in ["description", "main_view", "cwd"] {
        assert!(canonical[name].is_null());
    }
    assert_eq!(entry(canonical).unwrap(), first);
    let mut with_empty = raw();
    with_empty["description"] = json!("");
    assert_eq!(entry(with_empty).unwrap().description(), Some(""));
    let mut value = raw();
    value["allow"] = json!(["script-html", "desktop-agent", "agent-start"]);
    assert_eq!(
        entry(value).unwrap().to_value()["allow"],
        json!(["agent-start", "desktop-agent", "script-html"])
    );
    let node =
        entry(json!({"id":"js","execution":{"kind":"javascript","script":program()}})).unwrap();
    assert!(node.to_value()["execution"]["node"].is_null());
    for field in ["enabled", "allow", "views", "on_unresponsive"] {
        let mut value = raw();
        value[field] = Value::Null;
        assert_eq!(entry(value).unwrap_err(), Error::Shape);
    }
    for field in ["main_view", "cwd", "description"] {
        let mut value = raw();
        value[field] = Value::Null;
        assert!(entry(value).is_ok());
    }
    let mut value = raw();
    value["execution"]["args"] = Value::Null;
    assert_eq!(entry(value).unwrap_err(), Error::Shape);
}
#[test]
fn main_screen_and_additional_views_keep_separate_normal_functions() {
    let mut value = raw();
    value["main_view"] = json!({"title":"主画面😀","display":"Main_1","mobile_display":"Mobile","terminal_display":"Tui","requires_project":true});
    value["views"] = json!([{"id":"details","title":"情報","placements":["right","band-top","float"],"assistant":true,"requires_project":true,"terminal":"markdown"}]);
    let first = entry(value).unwrap();
    assert_eq!(first.main_view().unwrap().display, "Main_1");
    assert_eq!(first.views()[0].targets, vec![Target::Tab, Target::Pane]);
    assert_eq!(first.views()[0].terminal, Some(TerminalFormat::Markdown));
    assert_eq!(entry(first.to_value()).unwrap(), first);
    for field in ["targets", "assistant", "requires_project"] {
        let mut value = first.to_value();
        value["views"][0][field] = Value::Null;
        assert_eq!(entry(value).unwrap_err(), Error::Shape);
    }
    let mut value = first.to_value();
    value["views"][0]["terminal"] = Value::Null;
    assert!(entry(value).is_ok());
    let mut value = first.to_value();
    value["main_view"]["requires_project"] = Value::Null;
    assert_eq!(entry(value).unwrap_err(), Error::Shape);
    let mut value = first.to_value();
    value["main_view"]["mobile_display"] = Value::Null;
    assert!(entry(value).is_ok());
}
#[test]
fn all_shapes_reject_unknown_fields_old_aliases_and_duplicate_json_keys() {
    for field in ["command", "tabView", "onUnresponsive", "unexpected"] {
        let mut value = raw();
        value[field] = json!("private");
        assert_eq!(entry(value).unwrap_err(), Error::Shape);
    }
    let mut value = raw();
    value["execution"]["script"] = json!(program());
    assert_eq!(entry(value).unwrap_err(), Error::Shape);
    for (field, value) in [
        ("main_view", json!({"title":"t","display":"a","extra":true})),
        (
            "views",
            json!([{"id":"a","title":"t","placements":["right"],"terminal":{"format":"text"}}]),
        ),
    ] {
        let mut v = raw();
        v[field] = value;
        assert_eq!(entry(v).unwrap_err(), Error::Shape);
    }
    let value = raw().to_string();
    let dup = format!("{},\"id\":\"another\"}}", value.strip_suffix('}').unwrap());
    assert_eq!(
        Entry::parse(dup.as_bytes(), Scope::User).unwrap_err(),
        Error::InvalidJson
    );
    for value in [
        json!({"version":1,"extensions":[]}),
        json!({"schema_version":1.0,"extensions":[]}),
        json!({"schema_version":1,"extensions":[],"extra":0}),
    ] {
        assert!(doc(value, Scope::User).is_err());
    }
    assert_eq!(
        doc(json!({"schema_version":2,"extensions":[]}), Scope::User).unwrap_err(),
        Error::Version
    );
}
#[test]
fn paths_scope_and_text_follow_native_rules() {
    let mut value = raw();
    value["cwd"] = json!(std::env::current_dir().unwrap().to_str().unwrap());
    assert!(entry(value.clone()).is_ok());
    assert_eq!(
        Entry::from_value(value, Scope::Project).unwrap_err(),
        Error::Scope
    );
    assert_eq!(
        Entry::from_value(raw(), Scope::Project).unwrap().scope(),
        Scope::Project
    );
    for path in ["", "relative/program", "/bad\0path", "/bad\npath"] {
        let mut value = raw();
        value["execution"]["program"] = json!(path);
        assert!(entry(value).is_err());
    }
    for id in ["", "Upper", "-bad", "a:b", "😀"] {
        let mut value = raw();
        value["id"] = json!(id);
        assert_eq!(entry(value).unwrap_err(), Error::Value);
    }
    let mut value = raw();
    value["description"] = json!("😀".repeat(200));
    assert!(entry(value.clone()).is_ok());
    value["description"] = json!("😀".repeat(201));
    assert_eq!(entry(value).unwrap_err(), Error::Limit);
    let mut value = raw();
    value["description"] = json!("private\nsecret");
    assert_eq!(entry(value).unwrap_err(), Error::Value);
    let mut value = raw();
    value["execution"]["args"] = json!(["a\0b"]);
    assert_eq!(entry(value).unwrap_err(), Error::Value);
    let mut value = raw();
    value["execution"]["program"] = json!(format!("/{}", "a".repeat(PATH_BYTES)));
    assert_eq!(entry(value).unwrap_err(), Error::Limit);
}
#[test]
fn arg_count_individual_and_total_byte_limits_have_exact_boundaries() {
    let mut value = raw();
    value["execution"]["args"] = json!(vec!["a".repeat(ARG_BYTES); 4]);
    assert!(entry(value.clone()).is_ok());
    value["execution"]["args"]
        .as_array_mut()
        .unwrap()
        .push(json!("a"));
    assert_eq!(entry(value).unwrap_err(), Error::Limit);
    let mut value = raw();
    value["execution"]["args"] = json!(["a".repeat(ARG_BYTES + 1)]);
    assert_eq!(entry(value).unwrap_err(), Error::Limit);
    let mut value = raw();
    value["execution"]["args"] = json!(vec![""; ARGS_MAX]);
    assert!(entry(value.clone()).is_ok());
    value["execution"]["args"]
        .as_array_mut()
        .unwrap()
        .push(json!(""));
    assert_eq!(entry(value).unwrap_err(), Error::Limit);
}
#[test]
fn view_and_permission_collections_are_finite_unique_and_typed() {
    for allow in [json!(["unknown"]), json!(["agent-start", "agent-start"])] {
        let mut value = raw();
        value["allow"] = allow;
        assert!(entry(value).is_err());
    }
    let base = json!({"id":"a","title":"😀".repeat(80),"placements":["right"]});
    let mut value = raw();
    value["views"] = json!([base]);
    let first = entry(value.clone()).unwrap();
    assert_eq!(first.views().len(), 1);
    value["views"][0]["title"] = json!("😀".repeat(81));
    assert_eq!(entry(value).unwrap_err(), Error::Limit);
    for placements in [json!([]), json!(["right", "right"]), json!(["unknown"])] {
        let mut value = first.to_value();
        value["views"][0]["placements"] = placements;
        assert!(entry(value).is_err());
    }
    for targets in [json!([]), json!(["tab", "tab"]), json!(["unknown"])] {
        let mut value = first.to_value();
        value["views"][0]["targets"] = targets;
        assert!(entry(value).is_err());
    }
    let mut value = first.to_value();
    let duplicate = value["views"][0].clone();
    value["views"].as_array_mut().unwrap().push(duplicate);
    assert_eq!(entry(value).unwrap_err(), Error::Value);
    let mut value = raw();
    value["views"] = json!(
        (0..VIEWS_MAX)
            .map(|i| json!({"id":format!("a{i}"),"title":"t","placements":["right"]}))
            .collect::<Vec<_>>()
    );
    assert!(entry(value.clone()).is_ok());
    value["views"]
        .as_array_mut()
        .unwrap()
        .push(json!({"id":"extra","title":"t","placements":["right"]}));
    assert_eq!(entry(value).unwrap_err(), Error::Limit);
}
#[test]
fn document_roundtrip_entry_count_duplicates_and_borrowed_getters_are_consistent() {
    let entries: Vec<Value> = (0..ENTRIES_MAX)
        .map(|i| {
            let mut v = raw();
            v["id"] = json!(format!("a{i}"));
            v
        })
        .collect();
    let value = json!({"schema_version":1,"extensions":entries});
    let first = doc(value.clone(), Scope::User).unwrap();
    assert_eq!(first.entries().len(), ENTRIES_MAX);
    assert_eq!(
        Document::parse(first.to_json().unwrap().as_bytes(), Scope::User).unwrap(),
        first
    );
    let mut too_many = value;
    too_many["extensions"].as_array_mut().unwrap().push(raw());
    assert_eq!(doc(too_many, Scope::User).unwrap_err(), Error::Limit);
    assert_eq!(
        doc(
            json!({"schema_version":1,"extensions":[raw(),raw()]}),
            Scope::User
        )
        .unwrap_err(),
        Error::Value
    );
    let empty = doc(json!({"schema_version":1,"extensions":[]}), Scope::Project).unwrap();
    assert!(empty.entries().is_empty());
    let e = &first.entries()[0];
    assert_eq!(e.id(), "a0");
    assert_eq!(e.cwd(), None);
    assert!(e.allow().is_empty());
    assert!(e.main_view().is_none());
}
#[test]
fn parser_limits_standard_json_and_debug_do_not_leak_input() {
    for bytes in [
        b"{".as_slice(),
        b"\xff",
        b"\xef\xbb\xbf{}",
        br#"{"id":"\ud800"}"#,
        br#"{"id":1e400}"#,
    ] {
        assert_eq!(
            Entry::parse(bytes, Scope::User).unwrap_err(),
            Error::InvalidJson
        );
    }
    let valid = raw().to_string();
    let padded = format!("{}{}", valid, " ".repeat(FILE_BYTES - valid.len()));
    assert!(Entry::parse(padded.as_bytes(), Scope::User).is_ok());
    assert_eq!(
        Entry::parse((padded + " ").as_bytes(), Scope::User).unwrap_err(),
        Error::Limit
    );
    let deep = format!("{}0{}", "[".repeat(8), "]".repeat(8));
    assert_eq!(
        Entry::parse(deep.as_bytes(), Scope::User).unwrap_err(),
        Error::Limit
    );
    let nodes = Value::Array(vec![Value::Null; 4096]);
    assert_eq!(
        Entry::from_value(nodes, Scope::User).unwrap_err(),
        Error::Limit
    );
    let mut value = raw();
    value["description"] = json!("private-secret");
    let e = entry(value).unwrap();
    assert!(!format!("{e:?} {:?}", e.execution()).contains("private-secret"));
    assert!(!format!("{e:?} {:?}", e.execution()).contains(&program()));
}
#[test]
fn canonical_default_expansion_is_bounded_even_for_valid_input_shape() {
    // Many minimal views acquire targets/flags/null defaults on output.
    let mut e = raw();
    e["description"] = json!("x".repeat(200));
    e["execution"]["args"] = json!(["x".repeat(512)]);
    let views: Vec<_> = (0..VIEWS_MAX)
        .map(|i| json!({"id":format!("v{i}"),"title":"x".repeat(80),"placements":["right"]}))
        .collect();
    e["views"] = json!(views);
    let mut entries = vec![e; ENTRIES_MAX];
    for (i, e) in entries.iter_mut().enumerate() {
        e["id"] = json!(format!("a{i}"));
    }
    let validated: Vec<_> = entries
        .iter()
        .cloned()
        .map(|value| entry(value).unwrap())
        .collect();
    let expanded = serde_json::to_vec(&json!({"schema_version":1,"extensions":validated})).unwrap();
    assert!(expanded.len() > FILE_BYTES);
    let input = json!({"schema_version":1,"extensions":entries}).to_string();
    assert!(input.len() < FILE_BYTES);
    assert_eq!(
        Document::parse(input.as_bytes(), Scope::User).unwrap_err(),
        Error::Limit
    );
}
