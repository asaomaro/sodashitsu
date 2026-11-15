#![cfg(feature = "json")]
use serde_json::json;
use sodashitsu_extension_host::state::*;
fn load(text: &str) -> DisabledKeys {
    match parse_state_json(text) {
        StateLoad::Ok(keys) => keys,
        other => panic!("{other:?}"),
    }
}
fn project(n: usize) -> String {
    format!("project:{n:064x}:test")
}
#[test]
fn current_state_roundtrip_order_and_redacted_debug() {
    let keys =
        load(&json!({"schema_version":1,"disabled":["user:b",project(1),"user:a"]}).to_string());
    assert_eq!(
        keys.iter().collect::<Vec<_>>(),
        vec!["user:b", &project(1), "user:a"]
    );
    assert_eq!(load(&keys.to_json()), keys);
    assert!(keys.contains("user:a"));
    assert!(!keys.contains("user:missing"));
    assert!(!format!("{keys:?}").contains("user:"));
    assert_eq!(
        serde_json::from_str::<serde_json::Value>(&keys.to_json()).unwrap()["schema_version"],
        1
    );
}
#[test]
fn only_current_shape_and_unique_standard_strings_are_accepted() {
    for text in [
        "{}",
        "null",
        r#"{"version":1,"disabled":[]}"#,
        r#"{"schema_version":2,"disabled":[]}"#,
        r#"{"schema_version":1.0,"disabled":[]}"#,
        r#"{"schema_version":1,"disabled":null}"#,
        r#"{"schema_version":1,"disabled":[],"extra":true}"#,
        r#"{"schema_version":1,"disabled":[],"disabled":[]}"#,
        r#"{"schema_version":1,"disabled":["user:a","user:\u0061"]}"#,
        r#"{"schema_version":1,"disabled":["\ud800"]}"#,
        r#"{"schema_version":1,"disabled":[42]}"#,
        r#"{"schema_version":1,"disabled":[["user:a"]]}"#,
        "\u{feff}{\"schema_version\":1,\"disabled\":[]}",
    ] {
        let StateLoad::Fail(problem) = parse_state_json(text) else {
            panic!("accepted invalid input")
        };
        assert_eq!(problem, "extension-state.json: invalid current state");
        assert!(!problem.contains(text));
    }
}
#[test]
fn key_grammar_is_native_bounded_and_used_for_both_inputs() {
    let max = format!("project:{}:{}", "f".repeat(64), "a".repeat(64));
    assert_eq!(max.len(), KEY_BYTES_MAX);
    assert!(
        DisabledKeys::default()
            .plan_set(&max, true, std::slice::from_ref(&max))
            .unwrap()
            .contains(&max)
    );
    for key in [
        "",
        "user:",
        "user:A",
        "user:a:b",
        "user:😀",
        "user:a\n",
        "project:x:a",
        "user:-a",
    ] {
        assert_eq!(
            DisabledKeys::default().plan_set(key, true, &[]),
            Err(StateError::InvalidKey)
        );
        assert_eq!(
            DisabledKeys::default().plan_set("user:a", true, &[key.into()]),
            Err(StateError::InvalidKey)
        );
        assert!(matches!(
            parse_state_json(&json!({"schema_version":1,"disabled":[key]}).to_string()),
            StateLoad::Fail(_)
        ));
    }
    let too_long = format!("user:{}", "a".repeat(65));
    assert_eq!(
        DisabledKeys::default().plan_set(&too_long, true, &[]),
        Err(StateError::InvalidKey)
    );
    let known = vec!["user:a".into(); KNOWN_KEYS_MAX];
    assert!(
        DisabledKeys::default()
            .plan_set("user:a", true, &known)
            .is_ok()
    );
    let mut over = known;
    over.push("user:b".into());
    assert_eq!(
        DisabledKeys::default().plan_set("user:a", true, &over),
        Err(StateError::Limit)
    );
}
#[test]
fn normal_updates_deduplicate_and_drop_missing_user_but_keep_missing_project() {
    let known = vec!["user:a".into(), "user:b".into()];
    let keys =
        load(&json!({"schema_version":1,"disabled":["user:old",project(1),"user:a"]}).to_string());
    let next = keys.plan_set("user:b", true, &known).unwrap();
    assert_eq!(
        next.iter().collect::<Vec<_>>(),
        vec![&project(1), "user:a", "user:b"]
    );
    assert_eq!(next.plan_set("user:b", true, &known).unwrap(), next);
    let enabled = next.plan_set("user:a", false, &known).unwrap();
    assert!(!enabled.contains("user:a"));
    assert_eq!(keys.iter().count(), 3);
}
#[test]
fn retention_evicts_oldest_unknown_project_and_never_silently_evicts_known() {
    let all: Vec<String> = (0..KEYS_MAX).map(project).collect();
    let keys = load(&json!({"schema_version":1,"disabled":all}).to_string());
    let next = keys.plan_set("user:a", true, &["user:a".into()]).unwrap();
    assert!(!next.contains(&project(0)));
    assert!(next.contains(&project(1)));
    assert_eq!(next.iter().count(), KEYS_MAX);
    let mut known = all;
    known.push("user:a".into());
    assert_eq!(
        keys.plan_set("user:a", true, &known),
        Err(StateError::Limit)
    );
    assert_eq!(keys.iter().count(), KEYS_MAX);
}
#[test]
fn parser_byte_node_and_collection_limits_are_finite() {
    let exact=json!({"schema_version":1,"disabled":(0..KEYS_MAX).map(|i|format!("user:a{i}")).collect::<Vec<_>>()}).to_string();
    assert_eq!(load(&exact).iter().count(), KEYS_MAX);
    let padded = format!("{}{}", exact, " ".repeat(FILE_BYTES - exact.len()));
    assert_eq!(load(&padded).iter().count(), KEYS_MAX);
    assert!(matches!(
        parse_state_json(&(padded + " ")),
        StateLoad::Fail(_)
    ));
    let over=json!({"schema_version":1,"disabled":(0..=KEYS_MAX).map(|i|format!("user:a{i}")).collect::<Vec<_>>()}).to_string();
    assert!(matches!(parse_state_json(&over), StateLoad::Fail(_)));
}
