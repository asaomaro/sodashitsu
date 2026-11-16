use serde_json::{Value, json};
use sodashitsu_extension_sdk::{
    ErrorKind,
    codec::{Message, decode},
};
const ID: &str = "11111111-1111-4111-8111-111111111111";
fn event() -> Value {
    json!({"type":"app.call","call_id":ID,"operation":"increment","params":{"amount":u64::MAX},"target":{"workspace_id":ID,"tab_id":ID,"pane_id":ID,"instance_id":ID,"run_id":ID,"registration_version":ID,"extension_key":"user:private-key"}})
}
fn invalid(v: &Value) {
    assert!(
        decode(v.to_string().as_bytes()).is_err(),
        "invalid app envelope accepted"
    );
}
#[test]
fn app_event_exposes_exact_typed_target_and_u64_without_debug_payload() {
    let Message::Event(e) = decode(event().to_string().as_bytes()).unwrap() else {
        panic!()
    };
    let call = e.app_call().unwrap().unwrap();
    assert_eq!(call.call_id().to_string(), ID);
    assert_eq!(call.params()["amount"].as_u64(), Some(u64::MAX));
    assert_eq!(call.target().extension_key().as_str(), "user:private-key");
    assert!(!format!("{e:?} {call:?}").contains("private-key"));
    assert_eq!(call.encode().unwrap(), event().to_string());
}
#[test]
fn app_event_rejects_missing_unknown_alias_and_invalid_target_ids() {
    for key in ["type", "call_id", "operation", "params", "target"] {
        let mut v = event();
        v.as_object_mut().unwrap().remove(key);
        invalid(&v);
    }
    for key in [
        "workspace_id",
        "tab_id",
        "pane_id",
        "instance_id",
        "run_id",
        "registration_version",
        "extension_key",
    ] {
        let mut v = event();
        v["target"].as_object_mut().unwrap().remove(key);
        invalid(&v);
        for value in [
            "",
            "00000000-0000-0000-0000-000000000000",
            "ABCDEFAB-1111-4111-8111-111111111111",
        ] {
            if key == "extension_key" && !value.is_empty() {
                continue;
            }
            let mut v = event();
            v["target"][key] = json!(value);
            invalid(&v);
        }
    }
    for key in ["owner", "callId", "at"] {
        let mut v = event();
        v[key] = json!(ID);
        invalid(&v);
    }
    let mut v = event();
    v["target"]["owner"] = json!("forged");
    invalid(&v);
    let raw = event().to_string().replace(
        "\"operation\":\"increment\"",
        "\"operation\":\"increment\",\"operation\":\"echo\"",
    );
    assert!(decode(raw.as_bytes()).is_err());
}
#[test]
fn app_event_enforces_native_params_and_target_budgets() {
    for params in [
        Value::Null,
        json!([]),
        json!("x"),
        json!({"x":"x".repeat(65529)}),
        json!({"x":vec![0;4096]}),
    ] {
        let mut v = event();
        v["params"] = params;
        invalid(&v);
    }
    let mut nested = json!(0);
    for _ in 0..8 {
        nested = json!({"x":nested});
    }
    let mut v = event();
    v["params"] = nested;
    invalid(&v);
    for name in ["", "x/y", &"x".repeat(65)] {
        let mut v = event();
        v["operation"] = json!(name);
        invalid(&v);
    }
    let mut v = event();
    v["target"]["extension_key"] = json!("x".repeat(2049));
    invalid(&v);
    v["target"]["extension_key"] = json!("x\n");
    invalid(&v);
    let mut v = event();
    v["params"] = json!({"x":"x".repeat(65528)});
    let Message::Event(e) = decode(v.to_string().as_bytes()).unwrap() else {
        panic!()
    };
    assert!(e.app_call().unwrap().is_some());
    assert_eq!(decode(serde_json::to_vec(&json!({"type":"app.call","call_id":ID,"operation":"echo","params":{"x":"x".repeat(65529)},"target":event()["target"]})).unwrap().as_slice()).unwrap_err().kind(), ErrorKind::ObservationLimit);
}
#[test]
fn other_current_events_do_not_produce_app_dto() {
    let Message::Event(e) = decode(br#"{"type":"ext.panes","panes":[]}"#).unwrap() else {
        panic!()
    };
    assert!(e.app_call().unwrap().is_none());
}
#[test]
fn current_host_wire_uses_short_escapes_and_exponents_within_the_same_app_budgets() {
    for params in [
        json!({"text":"\n".repeat(11000)}),
        json!({"numbers":vec![0.000001;3000],"text":"x".repeat(46000)}),
    ] {
        let mut v = event();
        v["params"] = params;
        let call = sodashitsu_extension_sdk::AppCall::from_value(v).unwrap();
        let bytes = call.encode().unwrap();
        assert!(bytes.len() < 65536);
        assert!(bytes.contains("\\n") || bytes.contains("1e-6"));
        let Message::Event(e) = decode(bytes.as_bytes()).unwrap() else {
            panic!()
        };
        assert!(e.app_call().unwrap().is_some());
    }
}
#[test]
fn app_event_individual_wire_byte_budget_applies_before_whitespace_is_discarded() {
    let mut bytes = serde_json::to_vec(&event()).unwrap();
    bytes.resize(sodashitsu_apps::limits::CALL_BYTES, b' ');
    assert!(decode(&bytes).is_ok());
    bytes.push(b' ');
    assert!(matches!(decode(&bytes),Err(e) if e.kind()==ErrorKind::ObservationLimit));
}
