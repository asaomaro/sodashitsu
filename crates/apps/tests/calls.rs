use serde_json::{Value, json};
use sodashitsu_apps::{AppCall, CallTarget, Error, ExtensionKey, Id, OperationName, limits};
const IDS: [&str; 7] = [
    "11111111-1111-4111-8111-111111111111",
    "22222222-2222-4222-8222-222222222222",
    "33333333-3333-4333-8333-333333333333",
    "44444444-4444-4444-8444-444444444444",
    "55555555-5555-4555-8555-555555555555",
    "66666666-6666-4666-8666-666666666666",
    "77777777-7777-4777-8777-777777777777",
];
fn target() -> Value {
    json!({"workspace_id":IDS[0],"tab_id":IDS[1],"pane_id":IDS[2],"instance_id":IDS[3],"run_id":IDS[4],"registration_version":IDS[5],"extension_key":"user:fixture"})
}
fn call(params: Value) -> Value {
    json!({"type":"app.call","call_id":IDS[6],"operation":"counter:increment","target":target(),"params":params})
}
fn params(bytes: usize) -> Value {
    let value = json!({"s":"x".repeat(bytes-8)});
    assert_eq!(serde_json::to_vec(&value).unwrap().len(), bytes);
    value
}
#[test]
fn target_roundtrip_preserves_each_fixed_identity_and_registration_version() {
    let value = target();
    let parsed = CallTarget::from_value(value.clone()).unwrap();
    assert_eq!(serde_json::to_value(&parsed).unwrap(), value);
    assert_eq!(parsed.workspace_id().to_string(), IDS[0]);
    assert_eq!(parsed.tab_id().to_string(), IDS[1]);
    assert_eq!(parsed.pane_id().to_string(), IDS[2]);
    assert_eq!(parsed.instance_id().to_string(), IDS[3]);
    assert_eq!(parsed.run_id().to_string(), IDS[4]);
    assert_eq!(parsed.registration_version().to_string(), IDS[5]);
    assert_eq!(parsed.extension_key().as_str(), "user:fixture");
    for field in [
        "workspace_id",
        "tab_id",
        "pane_id",
        "instance_id",
        "run_id",
        "registration_version",
    ] {
        for bad in [
            Value::Null,
            json!("00000000-0000-0000-0000-000000000000"),
            json!("AAAAAAAA-AAAA-4AAA-8AAA-AAAAAAAAAAAA"),
        ] {
            let mut value = target();
            value[field] = bad;
            assert_eq!(CallTarget::from_value(value).unwrap_err(), Error::Invalid);
        }
    }
    let mut unknown = target();
    unknown["owner"] = json!(true);
    assert_eq!(CallTarget::from_value(unknown).unwrap_err(), Error::Invalid);
    let mut missing = target();
    missing.as_object_mut().unwrap().remove("instance_id");
    assert_eq!(CallTarget::from_value(missing).unwrap_err(), Error::Invalid);
}
#[test]
fn opaque_keys_are_bounded_values_not_permissions_or_normalized_paths() {
    for key in ["user:fixture", "opaque/../value", "é".repeat(1024).as_str()] {
        assert_eq!(ExtensionKey::parse(key).unwrap().as_str(), key);
    }
    for key in ["", "bad\nkey", "bad\u{0085}key"] {
        assert_eq!(ExtensionKey::parse(key).unwrap_err(), Error::Invalid);
    }
    assert_eq!(
        ExtensionKey::parse(&"x".repeat(2049)).unwrap_err(),
        Error::Limit
    );
}
#[test]
fn current_event_roundtrips_standard_integer_extremes() {
    let value = call(json!({"u":u64::MAX,"i":i64::MIN}));
    let parsed = AppCall::parse(&serde_json::to_vec(&value).unwrap()).unwrap();
    assert_eq!(parsed.call_id().to_string(), IDS[6]);
    assert_eq!(parsed.operation().as_str(), "counter:increment");
    assert_eq!(parsed.params()["u"].as_u64(), Some(u64::MAX));
    assert_eq!(parsed.params()["i"].as_i64(), Some(i64::MIN));
    assert_eq!(
        serde_json::from_str::<Value>(&parsed.encode().unwrap()).unwrap(),
        value
    );
}
#[test]
fn current_event_rejects_old_aliases_unknown_shape_duplicates_and_nonobject_params() {
    for (field, bad) in [
        ("type", json!("app.result")),
        ("params", json!([])),
        ("params", Value::Null),
        ("operation", json!("bad/name")),
        ("call_id", json!("bad")),
    ] {
        let mut value = call(json!({}));
        value[field] = bad;
        assert!(AppCall::from_value(value).is_err());
    }
    let mut alias = call(json!({}));
    alias.as_object_mut().unwrap().remove("call_id");
    alias["callId"] = json!(IDS[6]);
    assert_eq!(AppCall::from_value(alias).unwrap_err(), Error::Invalid);
    let mut extra = call(json!({}));
    extra["unused"] = json!(true);
    assert_eq!(AppCall::from_value(extra).unwrap_err(), Error::Invalid);
    let raw = serde_json::to_string(&call(json!({"private":1})))
        .unwrap()
        .replace("\"private\":1", "\"private\":1,\"private\":2");
    assert_eq!(AppCall::parse(raw.as_bytes()).unwrap_err(), Error::Invalid);
}
#[test]
fn exact_params_budget_is_separate_from_envelope_overhead() {
    let parsed = AppCall::from_value(call(params(64 * 1024))).unwrap();
    assert!(parsed.encode().unwrap().len() > 64 * 1024);
    assert_eq!(
        AppCall::from_value(call(params(64 * 1024 + 1))).unwrap_err(),
        Error::Limit
    );
    let direct = AppCall::new(
        Id::parse(IDS[6]).unwrap(),
        OperationName::parse("op").unwrap(),
        CallTarget::from_value(target()).unwrap(),
        params(64 * 1024 + 1),
    );
    assert_eq!(direct.unwrap_err(), Error::Limit);
}
#[test]
fn parameter_depth_and_node_limits_count_actual_structure() {
    let mut deep = json!({});
    for _ in 0..7 {
        deep = json!({"a":deep});
    }
    AppCall::from_value(call(deep.clone())).unwrap();
    assert_eq!(
        AppCall::from_value(call(json!({"a":deep}))).unwrap_err(),
        Error::Limit
    );
    AppCall::from_value(call(json!({"a":vec![Value::Null;4094]}))).unwrap();
    assert_eq!(
        AppCall::from_value(call(json!({"a":vec![Value::Null;4095]}))).unwrap_err(),
        Error::Limit
    );
}
#[test]
fn legal_maximum_escaped_key_and_parameters_fit_the_declared_envelope() {
    let mut value = call(params(limits::PARAMS_BYTES));
    value["target"]["extension_key"] = json!("\\".repeat(limits::KEY_BYTES));
    let parsed = AppCall::from_value(value).unwrap();
    let raw = parsed.encode().unwrap();
    assert!(raw.len() <= limits::CALL_BYTES);
    assert_eq!(
        AppCall::parse(raw.as_bytes()).unwrap().params(),
        parsed.params()
    );
}
#[test]
fn event_debug_does_not_expose_key_operation_or_parameters() {
    let mut value = call(json!({"secret":"private-parameters"}));
    value["operation"] = json!("private-operation");
    value["target"]["extension_key"] = json!("private-key");
    let parsed = AppCall::from_value(value).unwrap();
    for debug in [
        format!("{parsed:?}"),
        format!("{:?}", parsed.target()),
        format!("{:?}", parsed.target().extension_key()),
    ] {
        assert!(!debug.contains("private-"));
    }
}
