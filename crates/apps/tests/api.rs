use serde_json::{Value, json};
use sodashitsu_apps::*;
fn id() -> Id {
    Id::new().unwrap()
}
fn selection() -> Value {
    json!({"extension_key":"opaque:private-key","run_id":id(),"digest":"a".repeat(64)})
}
fn config(change: Value) -> Value {
    json!({"operation_id":id(),"expected_revision":1,"change":change})
}
fn selector() -> Value {
    json!({"kind":"pane","id":"1234","instance_id":null})
}
fn call() -> Value {
    json!({"call_id":id(),"extension_key":"opaque:private-key","target":selector(),"operation":"private.operation","params":{"secret":"private-params","n":u64::MAX}})
}
#[test]
fn strict_config_variants_roundtrip_without_generating_replacement_target_ids() {
    let workspace = id();
    let pane = id();
    let tab = id();
    let instance = id();
    for change in [
        json!({"kind":"create","label":"App","workspace_id":workspace,"selection":selection()}),
        json!({"kind":"set_perspective","tab_id":tab,"perspective":"terminal"}),
        json!({"kind":"add_view","tab_id":tab,"pane_id":pane,"view_id":"side","target":"tab","placement":"float","selection":selection()}),
        json!({"kind":"remove_view","instance_id":instance}),
        json!({"kind":"move_view","instance_id":instance,"placement":"band-top","selection":selection()}),
        json!({"kind":"set_project","workspace_id":workspace,"project_dir":null}),
        json!({"kind":"close_pane","pane_id":pane}),
        json!({"kind":"close_tab","tab_id":tab}),
    ] {
        let value = config(change);
        let bytes = serde_json::to_vec(&value).unwrap();
        let parsed = ConfigRequest::parse(&bytes).unwrap();
        assert_eq!(serde_json::to_value(&parsed).unwrap(), value);
        assert_eq!(
            parsed.operation_id().to_string(),
            value["operation_id"].as_str().unwrap()
        );
        assert_eq!(parsed.expected_revision().get(), 1);
    }
}
#[test]
fn config_fields_selection_and_revision_are_required_current_values() {
    let base =
        config(json!({"kind":"create","label":"App","workspace_id":id(),"selection":selection()}));
    for path in ["", "/change", "/change/selection"] {
        for key in base.pointer(path).unwrap().as_object().unwrap().keys() {
            let mut bad = base.clone();
            bad.pointer_mut(path)
                .unwrap()
                .as_object_mut()
                .unwrap()
                .remove(key);
            assert!(
                ConfigRequest::from_value(bad).is_err(),
                "missing {path}/{key}"
            );
        }
        let mut bad = base.clone();
        bad.pointer_mut(path)
            .unwrap()
            .as_object_mut()
            .unwrap()
            .insert("alias".into(), json!(true));
        assert!(ConfigRequest::from_value(bad).is_err());
    }
    for v in [
        json!(0),
        json!(1.0),
        json!("1"),
        json!(limits::SOURCE_REVISION_MAX + 1),
    ] {
        let mut bad = base.clone();
        bad["expected_revision"] = v;
        assert!(ConfigRequest::from_value(bad).is_err());
    }
    for digest in ["A".repeat(64), "0".repeat(63), "g".repeat(64)] {
        let mut bad = base.clone();
        bad["change"]["selection"]["digest"] = json!(digest);
        assert!(ConfigRequest::from_value(bad).is_err());
    }
    assert!(SourceRevision::new(limits::SOURCE_REVISION_MAX).is_ok());
}
#[test]
fn config_project_path_and_view_names_are_native_bounded_and_do_not_execute() {
    for p in [
        "relative".to_owned(),
        "/private\npath".into(),
        format!("/{}", "x".repeat(sodashitsu_domain::MAX_PROJECT_BYTES)),
    ] {
        assert!(
            ConfigRequest::from_value(config(
                json!({"kind":"set_project","workspace_id":id(),"project_dir":p})
            ))
            .is_err()
        );
    }
    let p = std::env::temp_dir().to_str().unwrap().to_owned();
    assert!(
        ConfigRequest::from_value(config(
            json!({"kind":"set_project","workspace_id":id(),"project_dir":p})
        ))
        .is_ok()
    );
    for name in ["Upper", "_prefix", "bad.name", ""] {
        assert!(ConfigRequest::from_value(config(json!({"kind":"add_view","tab_id":id(),"pane_id":id(),"view_id":name,"target":"pane","placement":"right","selection":selection()}))).is_err());
    }
}
#[test]
fn canonical_prefix_references_are_bounded_without_implicit_coercion() {
    let current = id();
    let full = current.to_string();
    for n in [4, 8, 9, 36] {
        let prefix = IdPrefix::parse(&full[..n]).unwrap();
        assert!(prefix.matches(current));
        assert_eq!(prefix.as_str(), &full[..n]);
    }
    for v in [
        "123",
        "123X",
        "12345678x",
        "1234 ",
        "00000000-0000-0000-0000-000000000000",
    ] {
        assert!(IdPrefix::parse(v).is_err());
    }
    let mut uppercase = full.clone();
    uppercase.replace_range(..1, "A");
    assert!(IdPrefix::parse(&uppercase).is_err());
    for kind in ["workspace", "tab", "pane", "instance"] {
        let value = json!({"kind":kind,"id":"abcd","instance_id":"abcd-"});
        assert!(Selector::from_value(value).is_err());
    }
    for kind in ["workspace", "tab", "pane", "instance"] {
        let value = json!({"kind":kind,"id":"abcd","instance_id":"1234"});
        assert!(Selector::from_value(value).is_ok());
    }
    let mut value = selector();
    value.as_object_mut().unwrap().remove("instance_id");
    assert!(Selector::from_value(value).is_err());
}
#[test]
fn call_intent_preserves_exact_parameters_and_target_but_requires_all_fields() {
    let base = call();
    let parsed = CallRequest::parse(&serde_json::to_vec(&base).unwrap()).unwrap();
    assert_eq!(parsed.params()["n"].as_u64(), Some(u64::MAX));
    assert_eq!(parsed.operation().as_str(), "private.operation");
    assert_eq!(parsed.target().kind(), SelectorKind::Pane);
    assert_eq!(serde_json::to_value(&parsed).unwrap(), base);
    for key in ["call_id", "extension_key", "target", "operation", "params"] {
        let mut bad = base.clone();
        bad.as_object_mut().unwrap().remove(key);
        assert!(CallRequest::from_value(bad).is_err());
    }
    for v in [json!([]), json!(null), json!("text")] {
        let mut bad = base.clone();
        bad["params"] = v;
        assert!(CallRequest::from_value(bad).is_err());
    }
    let mut bad = base;
    bad["target"]["run_id"] = json!(id());
    assert!(
        CallRequest::from_value(bad).is_err(),
        "caller must not supply a run owner"
    );
}
#[test]
fn call_params_use_their_own_budget_and_allow_maximum_payload_envelope_margin() {
    let mut v = call();
    v["params"] = json!({"v":"x".repeat(limits::PARAMS_BYTES-8)});
    assert_eq!(
        serde_json::to_vec(&v["params"]).unwrap().len(),
        limits::PARAMS_BYTES
    );
    assert!(CallRequest::from_value(v.clone()).is_ok());
    v["params"]["v"] = json!("x".repeat(limits::PARAMS_BYTES - 7));
    assert!(matches!(CallRequest::from_value(v), Err(Error::Limit)));
    let mut nodes = call();
    nodes["params"] = json!({"v":vec![0;limits::PARAMS_NODES]});
    assert!(matches!(CallRequest::from_value(nodes), Err(Error::Limit)));
}
#[test]
fn duplicate_raw_fields_and_unknown_aliases_are_not_accepted_as_new_requests() {
    let raw = format!(
        "{{\"call_id\":\"{}\",\"extension_key\":\"opaque:private-key\",\"target\":{},\"operation\":\"x\",\"params\":{{}},\"params\":{{}}}}",
        id(),
        selector()
    );
    assert!(CallRequest::parse(raw.as_bytes()).is_err());
    let raw = format!(
        "{{\"operation_id\":\"{}\",\"expected_revision\":1,\"expected_revision\":1,\"change\":{{\"kind\":\"close_pane\",\"pane_id\":\"{}\"}}}}",
        id(),
        id()
    );
    assert!(ConfigRequest::parse(raw.as_bytes()).is_err());
    let mut v = call();
    v["callId"] = v["call_id"].clone();
    assert!(CallRequest::from_value(v).is_err());
}
#[test]
fn public_schema_and_result_json_preserve_uint64_through_outer_json_strings() {
    let register=Register::from_value(json!({"operations":[{"name":"sample","description":"private-description","input_schema":{"const":u64::MAX}}]})).unwrap();
    let op = PublicOperation::from_definition(&register.operations()[0]).unwrap();
    let outer = serde_json::to_value(&op).unwrap();
    let schema: Value = serde_json::from_str(outer["input_schema_json"].as_str().unwrap()).unwrap();
    assert_eq!(schema["const"].as_u64(), Some(u64::MAX));
    assert_eq!(op.name().as_str(), "sample");
    let text = JsonText::result(&json!({"n":u64::MAX,"secret":"private-result"})).unwrap();
    let outer = serde_json::to_value(&text).unwrap();
    let result: Value = serde_json::from_str(outer.as_str().unwrap()).unwrap();
    assert_eq!(result["n"].as_u64(), Some(u64::MAX));
    assert!(JsonText::schema(&json!([])).is_err());
    assert!(JsonText::schema(&json!({"v":"x".repeat(limits::SCHEMA_BYTES)})).is_err());
    assert!(JsonText::result(&json!("x".repeat(limits::RESULT_BYTES))).is_err());
    assert!(!format!("{op:?} {text:?}").contains("private-"));
}
#[test]
fn debug_does_not_disclose_config_keys_paths_or_call_params() {
    let request = ConfigRequest::from_value(config(
        json!({"kind":"create","label":"App","workspace_id":id(),"selection":selection()}),
    ))
    .unwrap();
    let path = ConfigRequest::from_value(config(
        json!({"kind":"set_project","workspace_id":id(),"project_dir":"/private-project"}),
    ))
    .unwrap();
    let call = CallRequest::from_value(call()).unwrap();
    let output = format!("{request:?} {path:?} {call:?}");
    for secret in [
        "private-key",
        "private-project",
        "private-params",
        "private.operation",
    ] {
        assert!(!output.contains(secret));
    }
}
#[test]
fn semantic_key_is_a_required_immutable_reference_and_instance_is_a_current_selector_kind() {
    let value = call();
    let first = CallRequest::from_value(value.clone()).unwrap();
    let mut changed = value.clone();
    changed["extension_key"] = json!("other:key");
    let other = CallRequest::from_value(changed).unwrap();
    assert_ne!(first, other);
    for key in ["", "bad\nkey"] {
        let mut bad = value.clone();
        bad["extension_key"] = json!(key);
        assert!(CallRequest::from_value(bad).is_err());
    }
    let mut bad = value;
    bad["extension_key"] = json!("x".repeat(limits::KEY_BYTES + 1));
    assert!(CallRequest::from_value(bad).is_err());
    let selector =
        Selector::from_value(json!({"kind":"instance","id":"abcd","instance_id":null})).unwrap();
    assert_eq!(selector.kind(), SelectorKind::Instance);
}

#[test]
fn perspective_change_is_strictly_tagged_and_requires_a_valid_tab_and_mode() {
    let tab = id();
    for mode in ["app", "terminal"] {
        let value = config(json!({"kind":"set_perspective","tab_id":tab,"perspective":mode}));
        assert_eq!(
            serde_json::to_value(ConfigRequest::from_value(value.clone()).unwrap()).unwrap(),
            value
        );
    }
    for bad in [json!(null), json!("unknown"), json!(false)] {
        assert!(
            ConfigRequest::from_value(config(
                json!({"kind":"set_perspective","tab_id":tab,"perspective":bad})
            ))
            .is_err()
        );
    }
}

#[test]
fn builtin_configuration_is_strict_and_has_no_fake_selection() {
    for change in [
        json!({"kind":"create_builtin","workspace_id":id(),"label":"開発"}),
        json!({"kind":"add_builtin_view","tab_id":id(),"pane_id":id(),"view_id":"files","placement":"left"}),
        json!({"kind":"move_builtin_view","instance_id":id(),"placement":"float"}),
    ] {
        let request = config(change);
        assert_eq!(
            serde_json::to_value(ConfigRequest::from_value(request.clone()).unwrap()).unwrap(),
            request
        );
    }
    assert!(ConfigRequest::from_value(config(json!({"kind":"add_builtin_view","tab_id":id(),"pane_id":id(),"view_id":"development","placement":"left"}))).is_err());
    assert!(ConfigRequest::from_value(config(json!({"kind":"add_builtin_view","tab_id":id(),"pane_id":id(),"view_id":"files","target":"pane","placement":"left"}))).is_err());
    assert!(ConfigRequest::from_value(config(json!({"kind":"create_builtin","workspace_id":id(),"label":"開発","selection":selection()}))).is_err());
}
