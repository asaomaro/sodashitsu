use serde_json::{Value, json};
use sodashitsu_domain::{
    Error, MAX_DOCUMENT_BYTES, MAX_JSON_DEPTH, MAX_JSON_NODES, SessionDocument,
};
fn oracle() -> Value {
    serde_json::from_str(include_str!("../../../tools/compat/session/oracle.json")).unwrap()
}
fn equal_json(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Number(a), Value::Number(b)) => a.as_f64() == b.as_f64(),
        (Value::Array(a), Value::Array(b)) => {
            a.len() == b.len() && a.iter().zip(b).all(|(a, b)| equal_json(a, b))
        }
        (Value::Object(a), Value::Object(b)) => {
            a.len() == b.len()
                && a.iter()
                    .all(|(k, a)| b.get(k).is_some_and(|b| equal_json(a, b)))
        }
        _ => a == b,
    }
}
#[test]
fn frozen_schema_acceptance_and_normalization() {
    let oracle = oracle();
    let cases = oracle["cases"].as_array().unwrap();
    assert!(cases.len() >= 324);
    for c in cases {
        let raw = serde_json::to_vec(&c["input"]).unwrap();
        let actual = SessionDocument::parse(&raw);
        assert_eq!(
            actual.is_ok(),
            c["accepted"].as_bool().unwrap(),
            "{}: {:?}",
            c["name"],
            actual
        );
        if let Ok(actual) = actual {
            assert!(
                equal_json(actual.as_value(), &c["output"]),
                "{}\nactual {}\nexpected {}",
                c["name"],
                actual.as_value(),
                c["output"]
            );
            let encoded = actual.to_json();
            let reparsed = SessionDocument::parse(&encoded).unwrap();
            assert!(
                equal_json(actual.as_value(), reparsed.as_value()),
                "{}",
                c["name"]
            );
            assert_eq!(actual.clone().into_value(), *actual.as_value());
        }
    }
}
fn sample() -> Value {
    oracle()["cases"][0]["input"].clone()
}
#[test]
fn byte_depth_and_node_budgets_include_unknown_values() {
    assert_eq!(
        SessionDocument::parse(&vec![b' '; MAX_DOCUMENT_BYTES + 1]),
        Err(Error::LimitExceeded)
    );
    let mut v = sample();
    v["extra"] = Value::String("x".repeat(MAX_DOCUMENT_BYTES / 2));
    assert!(SessionDocument::parse(&serde_json::to_vec(&v).unwrap()).is_ok());
    let nested = format!(
        "{}0{}",
        "[".repeat(MAX_JSON_DEPTH + 1),
        "]".repeat(MAX_JSON_DEPTH + 1)
    );
    assert_eq!(
        SessionDocument::parse(nested.as_bytes()),
        Err(Error::LimitExceeded)
    );
    let raw = format!(
        "{{\"extra\":{},\"schema\":1,\"savedAt\":\"\",\"workspaces\":[],\"focus\":null}}",
        format_args!(
            "{}0{}",
            "[".repeat(MAX_JSON_DEPTH - 1),
            "]".repeat(MAX_JSON_DEPTH - 1)
        )
    );
    assert!(SessionDocument::parse(raw.as_bytes()).is_ok());
    let raw = raw.replacen("[0]", "[[0]]", 1);
    assert_eq!(
        SessionDocument::parse(raw.as_bytes()),
        Err(Error::LimitExceeded)
    );
    v["extra"] = Value::Array(vec![Value::Null; MAX_JSON_NODES]);
    assert_eq!(
        SessionDocument::parse(&serde_json::to_vec(&v).unwrap()),
        Err(Error::LimitExceeded)
    );
    v["extra"] = json!("{[\\\"quoted brackets do not increase depth]}");
    assert!(SessionDocument::parse(&serde_json::to_vec(&v).unwrap()).is_ok());
}
#[test]
fn malformed_json_errors_do_not_expose_values() {
    for raw in [
        b"secret".as_slice(),
        b"{",
        b"[]",
        b"null",
        b"{}",
        b"{\"schema\":1e400}",
        b"\xff",
        br#"{"schema":1,"savedAt":"\ud800","workspaces":[],"focus":null}"#,
    ] {
        let error = SessionDocument::parse(raw).unwrap_err();
        assert!(!format!("{error:?} {error}").contains("secret"));
    }
}
#[test]
fn duplicate_keys_and_binary64_match_json_parse() {
    let raw=br#"{"schema":2,"schema":1,"savedAt":"","workspaces":[{"id":"legacy","label":"","cwd":"","activeTabId":"","tabs":[{"id":"","label":"","focusedPaneId":"","zoomedPaneId":null,"layout":{"type":"split","id":"","dir":"right","ratio":9007199254740993,"a":{"type":"pane","paneId":""},"b":{"type":"pane","paneId":""}},"panes":[]}]}],"focus":null}"#;
    let d = SessionDocument::parse(raw).unwrap();
    assert_eq!(d.as_value()["schema"], 1);
    assert_eq!(d.as_value()["workspaces"][0]["id"], "legacy");
    assert_eq!(
        d.as_value()["workspaces"][0]["tabs"][0]["layout"]["ratio"].as_f64(),
        Some(9007199254740992.0)
    );
}

#[test]
fn explicit_source_json_boundary_differences_fail_closed() {
    let oracle = oracle();
    let differences = oracle["differences"].as_array().unwrap();
    assert_eq!(differences.len(), 2);
    for d in differences {
        assert_eq!(d["sourceAccepted"], true);
        assert_eq!(
            SessionDocument::parse(d["raw"].as_str().unwrap().as_bytes()),
            Err(Error::InvalidJson),
            "{}",
            d["name"]
        );
    }
}
