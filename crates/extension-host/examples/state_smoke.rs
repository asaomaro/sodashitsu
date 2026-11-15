//! Production disabled-state model only; no filesystem, processes or credentials.
use sodashitsu_extension_host::state::{
    DisabledKeys, KEYS_MAX, StateError, StateLoad, parse_state_json,
};
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let project = format!("project:{}:demo", "a".repeat(64));
    let known = vec!["user:demo".into(), project.clone()];
    let keys = DisabledKeys::default()
        .plan_set("user:demo", true, &known)?
        .plan_set(&project, true, &known)?;
    let StateLoad::Ok(restored) = parse_state_json(&keys.to_json()) else {
        panic!("current roundtrip failed")
    };
    assert_eq!(restored, keys);
    assert_eq!(
        restored.iter().collect::<Vec<_>>(),
        vec!["user:demo", &project]
    );
    let enabled = restored.plan_set("user:demo", false, &known)?;
    assert!(!enabled.contains("user:demo"));
    assert!(enabled.contains(&project));
    assert_eq!(
        keys.plan_set("user:invalid:extra", true, &known),
        Err(StateError::InvalidKey)
    );
    let all: Vec<String> = (0..KEYS_MAX)
        .map(|n| format!("project:{n:064x}:demo"))
        .collect();
    let text = serde_json::json!({"schema_version":1,"disabled":all}).to_string();
    let StateLoad::Ok(full) = parse_state_json(&text) else {
        panic!("bounded state failed")
    };
    let evicted = full.plan_set("user:demo", true, &known)?;
    assert_eq!(evicted.iter().count(), KEYS_MAX);
    assert!(!evicted.contains(&format!("project:{:064x}:demo", 0)));
    for text in [
        r#"{"version":1,"disabled":[]}"#,
        r#"{"schema_version":2,"disabled":[]}"#,
        r#"{"schema_version":1,"disabled":["user:a","user:a"]}"#,
        r#"{"schema_version":1,"disabled":[],"disabled":[]}"#,
    ] {
        assert!(matches!(parse_state_json(text), StateLoad::Fail(_)));
    }
    println!(
        "native extension state smoke: pass (current schema/keys/roundtrip/enable/retention/strict reject)"
    );
    Ok(())
}
