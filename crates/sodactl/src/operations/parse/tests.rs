use super::*;
const ID: &str = "11111111-1111-4111-8111-111111111111";
fn args(values: &[&str]) -> Vec<OsString> {
    values.iter().map(OsString::from).collect()
}
fn list() -> Vec<OsString> {
    args(&[
        "plugin",
        "operations",
        "user:app",
        "--pane",
        "1111",
        "--url",
        "http://127.0.0.1:1234",
    ])
}
fn call() -> Vec<OsString> {
    args(&[
        "plugin",
        "call",
        "user:app",
        "echo",
        "--params",
        "{\"max\":18446744073709551615}",
        "--pane",
        "1111",
        "--url",
        "http://127.0.0.1:1234",
    ])
}
fn rejected(values: &[OsString]) {
    assert!(parse(values).is_err(), "invalid arguments accepted");
}
#[test]
fn network_classification_is_explicit_and_preserves_local_package_dispatch() {
    for action in ["operations", "call", "operation"] {
        assert!(matches(&args(&["plugin", action])));
    }
    for action in [
        "pack", "inspect", "install", "list", "enable", "disable", "remove", "unknown",
    ] {
        assert!(!matches(&args(&["plugin", action])));
    }
    assert!(!matches(&[]));
    assert!(!matches(&args(&["operations"])));
}
#[test]
fn current_targets_and_instance_filter_remain_distinct_values() {
    for (flag, kind) in [
        ("--pane", "pane"),
        ("--tab", "tab"),
        ("--workspace", "workspace"),
        ("--instance", "instance"),
    ] {
        let p = parse(&args(&[
            "plugin",
            "operations",
            "user:app",
            flag,
            "1111",
            "--url",
            "http://[::1]:1234",
        ]))
        .unwrap();
        assert_eq!(
            p.request.value()["target"],
            json!({"kind":kind,"id":"1111","instance_id":null})
        );
    }
    let mut values = list();
    values.extend(args(&["--instance", "2222"]));
    assert_eq!(
        parse(&values).unwrap().request.value()["target"],
        json!({"kind":"pane","id":"1111","instance_id":"2222"})
    );
}
#[test]
fn call_generates_uuid_once_or_retains_supplied_known_id_and_exact_u64() {
    let p = parse(&call()).unwrap();
    let id = p.request.id().unwrap();
    assert_eq!(p.request.id(), Some(id));
    assert_eq!(p.request.value()["params"]["max"].as_u64(), Some(u64::MAX));
    assert_ne!(parse(&call()).unwrap().request.id(), Some(id));
    let mut values = call();
    values.extend(args(&["--operation-id", ID]));
    let p = parse(&values).unwrap();
    assert_eq!(p.request.id().unwrap().to_string(), ID);
    let p = parse(&args(&[
        "plugin",
        "operation",
        ID,
        "--url",
        "https://example.test",
        "--ca-file",
        "/private/ca.pem",
    ]))
    .unwrap();
    assert_eq!(p.request.value(), json!({"operation_id":ID}));
    assert_eq!(p.request.route(), "operation");
}
#[test]
fn duplicate_unknown_missing_and_conflicting_flags_never_build_intent() {
    for extra in [
        vec!["--pane", "2222"],
        vec!["--tab", "2222"],
        vec!["--url", "http://127.0.0.1:1"],
        vec!["--unknown", "x"],
        vec!["--params", "{}"],
        vec!["--operation-id", ID],
        vec!["--ca-file", "/tmp/ca"],
        vec!["--instance"],
        vec!["extra"],
    ] {
        let mut values = list();
        values.extend(args(&extra));
        rejected(&values);
    }
    for value in [
        args(&["plugin", "call"]),
        args(&["plugin", "operations", "x", "--url", "http://127.0.0.1"]),
        args(&["plugin", "operation", "1111", "--url", "http://127.0.0.1"]),
        args(&[
            "plugin",
            "operation",
            ID,
            "--pane",
            "1111",
            "--url",
            "http://127.0.0.1",
        ]),
    ] {
        rejected(&value);
    }
    assert!(
        parse(&args(&[
            "plugin",
            "call",
            "x",
            "echo",
            "--pane",
            "1111",
            "--url",
            "http://127.0.0.1",
        ]))
        .is_ok()
    );
}
#[test]
fn malformed_identity_key_name_and_url_are_non_echoing_input_errors() {
    for prefix in [
        "111",
        "ABCDEF",
        "00000000-0000-0000-0000-000000000000",
        "111111111",
        "11111111_",
    ] {
        let mut v = list();
        v[4] = prefix.into();
        rejected(&v);
    }
    for url in [
        "http://example.test",
        "http://localhost",
        "http://127.0.0.1/a",
        "http://user:DO_NOT_ECHO_ME@127.0.0.1",
        "https://example.test/?q=DO_NOT_ECHO_ME",
        "https://example.test/#x",
        "https://example.test:0",
    ] {
        let mut v = list();
        v[6] = url.into();
        let e = parse(&v).err().unwrap();
        assert_eq!(e.code, 2);
        assert!(!e.message.contains("DO_NOT_ECHO_ME"));
    }
    for key in ["", "x\n", &"x".repeat(2049)] {
        let mut v = list();
        v[2] = key.into();
        rejected(&v);
    }
    for name in ["", "x/y", &"x".repeat(65)] {
        let mut v = call();
        v[3] = name.into();
        rejected(&v);
    }
}
#[test]
fn params_native_json_bounds_and_duplicate_policy_are_checked_before_network() {
    let maximum = format!("{{\"x\":\"{}\"}}", "x".repeat(65528));
    let mut v = call();
    v[5] = maximum.into();
    assert!(parse(&v).is_ok());
    let mut depth = json!(0);
    for _ in 0..8 {
        depth = json!({"x":depth});
    }
    for raw in [
        format!("{{}}{}", " ".repeat(65535)),
        "null".into(),
        "[]".into(),
        "{\"x\":1,\"x\":2}".into(),
        "{\"x\":NaN}".into(),
        format!("{{\"x\":\"{}\"}}", "x".repeat(65529)),
        json!({"x":vec![0;4096]}).to_string(),
        depth.to_string(),
    ] {
        let mut v = call();
        v[5] = raw.into();
        rejected(&v);
    }
}
