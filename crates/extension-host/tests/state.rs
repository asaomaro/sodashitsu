#![cfg(feature = "config")]
use serde_json::{Value, json};
use sodashitsu_extension_host::state::*;
use sodashitsu_protocol::raw_json::Utf16String;
fn fixture() -> Value {
    serde_json::from_str(include_str!(
        "../../../fixtures/extensions/config-approval.json"
    ))
    .unwrap()
}
fn normalized(text: &Utf16String) -> Value {
    match text.to_string_strict() {
        Ok(s) => json!(s),
        Err(_) => json!({"$utf16":text.units()}),
    }
}
#[test]
fn original_state_reads_and_surrogates() {
    let f = fixture();
    let cases = f["stateReads"].as_array().unwrap();
    assert_eq!(cases.len(), 9);
    for c in cases {
        let actual = match parse_state_json(c["text"].as_str().unwrap()) {
            StateLoad::Ok(keys) => {
                let serialized = keys.to_json();
                let StateLoad::Ok(roundtrip) = parse_state_json(&serialized) else {
                    panic!("roundtrip failed")
                };
                assert!(keys == roundtrip);
                json!({"ok":true,"disabled":keys.iter().map(normalized).collect::<Vec<_>>()})
            }
            StateLoad::Fail(problem) => json!({"ok":false,"problem":problem}),
        };
        assert_eq!(actual, c["expected"]);
    }
}
#[test]
fn original_state_change_plans() {
    let f = fixture();
    let cases = f["stateMutations"].as_array().unwrap();
    assert_eq!(cases.len(), 7);
    for c in cases {
        let before = c["before"]
            .as_str()
            .map(str::to_owned)
            .unwrap_or_else(|| c["before"].to_string());
        let keys = match parse_state_json(&before) {
            StateLoad::Ok(keys) => keys,
            StateLoad::Fail(_) => DisabledKeys::default(),
        };
        let key = Utf16String::from(c["key"].as_str().unwrap());
        let known: Vec<_> = c["known"]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| Utf16String::from(v.as_str().unwrap()))
            .collect();
        let result = keys.plan_set(&key, c["disabled"].as_bool().unwrap(), &known);
        match result {
            Ok(keys) => {
                assert_eq!(c["result"], json!({"ok":true}));
                assert_eq!(
                    serde_json::from_str::<Value>(&keys.to_json()).unwrap(),
                    c["after"]
                );
            }
            Err(error) => {
                assert_eq!(error, StateError::Limit);
                assert_eq!(c["result"]["ok"], false);
                assert_eq!(error.to_string(), c["result"]["message"].as_str().unwrap());
                assert_eq!(
                    serde_json::from_str::<Value>(&keys.to_json()).unwrap(),
                    c["after"]
                );
            }
        }
    }
}
#[test]
fn codepoint_length_and_empty_key_rejection() {
    let key = "😀".repeat(160);
    let text = json!({"version":1,"disabled":[key,key]}).to_string();
    let StateLoad::Ok(keys) = parse_state_json(&text) else {
        panic!("valid 160 points rejected")
    };
    assert_eq!(keys.iter().count(), 1);
    assert!(keys.contains(&Utf16String::from(key.as_str())));
    assert_eq!(
        keys.plan_set(&Utf16String::from(""), true, &[]),
        Err(StateError::InvalidKey)
    );
    let text = json!({"version":1,"disabled":["😀".repeat(161)]}).to_string();
    assert!(matches!(parse_state_json(&text), StateLoad::Fail(_)));
}
