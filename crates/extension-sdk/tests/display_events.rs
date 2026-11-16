use serde_json::{Value, json};
use sodashitsu_extension_sdk::codec::{Message, decode};
const P: &str = "11111111-1111-4111-8111-111111111111";
const I: &str = "22222222-2222-4222-8222-222222222222";
const V: &str = "33333333-3333-4333-8333-333333333333";
const O: &str = "44444444-4444-4444-8444-444444444444";
fn closed() -> Value {
    json!({"type":"display.closed","paneId":P,"displayId":I,"version":V,"name":"status","reason":"dismissed","at":"2026-11-17T00:00:00.000Z"})
}
fn action() -> Value {
    json!({"type":"display.action","paneId":P,"displayId":I,"version":V,"operationId":O,"name":"status","action":"save","at":"2026-11-17T00:00:00.000Z"})
}
fn accepted(value: &Value) {
    let Message::Event(event) =
        decode(value.to_string().as_bytes()).expect("current display envelope")
    else {
        panic!("expected event")
    };
    assert_eq!(event.value(), value);
}
fn denied(value: &Value) {
    assert!(
        decode(value.to_string().as_bytes()).is_err(),
        "invalid current display envelope accepted"
    );
}
#[test]
fn current_closed_preserves_target_and_accepts_only_native_reasons() {
    for reason in [
        "closed",
        "dismissed",
        "ttl",
        "pane_closed",
        "out_of_scope",
        "run_stopped",
        "script_disabled",
        "render_failed",
        "navigated",
        "unresponsive",
        "focus_steal",
    ] {
        let mut v = closed();
        v["reason"] = json!(reason);
        accepted(&v);
    }
    let mut v = closed();
    v["reason"] = json!("user");
    denied(&v);
}
#[test]
fn current_action_preserves_target_operation_and_optional_string_data() {
    accepted(&action());
    let mut v = action();
    v["data"] = json!({"title":"日本語\n","__proto__":"literal"});
    accepted(&v);
}
#[test]
fn missing_legacy_alias_unknown_fields_and_bad_target_ids_fail() {
    for mut v in [closed(), action()] {
        for key in ["paneId", "displayId", "version", "name", "at"] {
            let mut missing = v.clone();
            missing.as_object_mut().unwrap().remove(key);
            denied(&missing);
        }
        for key in ["paneId", "displayId", "version"] {
            let mut bad = v.clone();
            bad[key] = json!("00000000-0000-0000-0000-000000000000");
            denied(&bad);
        }
        if v["type"] == "display.action" {
            let mut bad = v.clone();
            bad["operationId"] = json!("00000000-0000-0000-0000-000000000000");
            denied(&bad);
        }
        v["content"] = json!("private payload");
        denied(&v);
    }
    let mut old = closed();
    old.as_object_mut().unwrap().remove("displayId");
    old.as_object_mut().unwrap().remove("version");
    denied(&old);
    let mut v = action();
    v.as_object_mut().unwrap().remove("operationId");
    denied(&v);
    v["operation_id"] = json!(O);
    denied(&v);
}
#[test]
fn display_names_actions_times_and_data_have_current_bounds() {
    for base in [closed(), action()] {
        for (key, value) in [
            ("name", json!("")),
            ("name", json!("日本語")),
            ("name", json!("x".repeat(33))),
            ("at", json!("")),
            ("at", json!("x".repeat(41))),
            ("at", json!("now\u{0085}")),
        ] {
            let mut v = base.clone();
            v[key] = value;
            denied(&v);
        }
    }
    let mut v = action();
    v["name"] = json!("x".repeat(32));
    v["at"] = json!("x".repeat(40));
    v["action"] = json!("x".repeat(64));
    accepted(&v);
    for value in [json!(""), json!("x/y"), json!("x".repeat(65))] {
        v["action"] = value;
        denied(&v);
    }
    v["action"] = json!("save");
    for data in [
        Value::Null,
        json!({"x":1}),
        json!({"":"x"}),
        json!({("界".repeat(65)):"x"}),
        json!({"k":"x".repeat(8185)}),
        json!({"k":"x".repeat(4194305)}),
    ] {
        v["data"] = data;
        denied(&v);
    }
    v["data"] = json!({"k":"x".repeat(8184)});
    accepted(&v);
    v["data"] = json!({("界".repeat(64)):"x"});
    accepted(&v);
    let fields = (0..64)
        .map(|i| (format!("k{i}"), json!("")))
        .collect::<serde_json::Map<_, _>>();
    v["data"] = Value::Object(fields);
    accepted(&v);
    v["data"]["extra"] = json!("");
    denied(&v);
}
