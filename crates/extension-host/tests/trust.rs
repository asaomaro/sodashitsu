#![cfg(feature = "trust")]
use serde_json::{Value, json};
use sodashitsu_extension_host::{
    registration::{Entry, Scope},
    state::{DisabledKeys, StateLoad, parse_state_json},
    trust::*,
};
fn root() -> String {
    std::env::current_dir().unwrap().to_str().unwrap().into()
}
fn raw(id: &str) -> Value {
    json!({"id":id,"execution":{"kind":"native","program":std::env::current_dir().unwrap().join("not-executed")}})
}
fn project(id: &str) -> Entry {
    Entry::from_value(raw(id), Scope::Project).unwrap()
}
fn approve(doc: &Document, e: &Entry, ms: u64) -> Document {
    doc.plan(Change::Approve {
        root: &root(),
        entry: e,
        expected: fingerprint(Some(&root()), e).unwrap(),
        at_ms: ms,
    })
    .unwrap()
}
#[test]
fn digest_and_instance_key_are_strict_native_values() {
    let e = project("demo");
    let digest = fingerprint(Some(&root()), &e).unwrap();
    assert_eq!(Digest::from_hex(&digest.to_hex()), Some(digest));
    for text in [
        "",
        "a",
        &"a".repeat(63),
        &"G".repeat(64),
        &"A".repeat(64),
        &"1".repeat(65),
    ] {
        assert!(Digest::from_hex(text).is_none());
    }
    assert_eq!(format!("{digest:?}"), "Digest([redacted])");
    let key = instance_key(Some(&root()), &e).unwrap();
    let keys = DisabledKeys::default()
        .plan_set(&key, true, std::slice::from_ref(&key))
        .unwrap();
    assert!(keys.contains(&key));
    assert!(matches!(
        parse_state_json(&keys.to_json()),
        StateLoad::Ok(_)
    ));
    let user = Entry::from_value(raw("demo"), Scope::User).unwrap();
    assert_eq!(instance_key(None, &user).unwrap(), "user:demo");
    assert_ne!(fingerprint(None, &user).unwrap(), digest);
    assert_eq!(user.to_json().unwrap(), e.to_json().unwrap());
    assert_eq!(fingerprint(None, &e), Err(Error::Scope));
    assert_eq!(fingerprint(Some(&root()), &user), Err(Error::Scope));
}
#[cfg(unix)]
#[test]
fn fingerprint_has_a_fixed_independently_computed_sha256_vector() {
    let e = Entry::from_value(
        json!({"id":"demo","execution":{"kind":"native","program":"/bin/fixture"}}),
        Scope::Project,
    )
    .unwrap();
    assert_eq!(
        fingerprint(Some("/project"), &e).unwrap().to_hex(),
        "9af2e8a352ee5d696e65adadcbface3de84fb6caf6dea32a237d62cd0e0115a2"
    );
    assert_eq!(
        instance_key(Some("/project"), &e).unwrap(),
        "project:ea0135bca5e3bd815f5b7b8f8c83d86f584697bc29e0cc3b30937153abef2844:demo"
    );
}
#[test]
fn every_registration_field_and_scope_root_are_bound_by_fingerprint() {
    let mut base = raw("demo");
    base["main_view"] = json!({"title":"main","display":"main","mobile_display":"mobile","terminal_display":"tui","requires_project":false});
    base["views"] = json!([{"id":"info","title":"info","placements":["right"],"targets":["tab","pane"],"assistant":false,"requires_project":false,"terminal":"text"}]);
    let e = Entry::from_value(base.clone(), Scope::Project).unwrap();
    let expected = fingerprint(Some(&root()), &e).unwrap();
    let base = e.to_value();
    let changes = [
        ("/id", json!("changed")),
        (
            "/execution/program",
            json!(std::env::current_dir().unwrap().join("changed")),
        ),
        ("/execution/args", json!(["changed"])),
        ("/description", json!("changed")),
        ("/enabled", json!(false)),
        ("/allow", json!(["agent-start"])),
        ("/on_unresponsive", json!("block")),
        ("/main_view/title", json!("changed")),
        ("/main_view/display", json!("changed")),
        ("/main_view/mobile_display", Value::Null),
        ("/main_view/terminal_display", Value::Null),
        ("/main_view/requires_project", json!(true)),
        ("/views/0/id", json!("changed")),
        ("/views/0/title", json!("changed")),
        ("/views/0/placements", json!(["left"])),
        ("/views/0/targets", json!(["pane"])),
        ("/views/0/assistant", json!(true)),
        ("/views/0/requires_project", json!(true)),
        ("/views/0/terminal", json!("markdown")),
    ];
    for (pointer, value) in changes {
        let mut changed = base.clone();
        *changed.pointer_mut(pointer).unwrap() = value;
        let changed = Entry::from_value(changed, Scope::Project).unwrap();
        assert_ne!(
            fingerprint(Some(&root()), &changed).unwrap(),
            expected,
            "{pointer}"
        );
    }
    assert_ne!(
        fingerprint(
            Some(
                std::env::current_dir()
                    .unwrap()
                    .join("other")
                    .to_str()
                    .unwrap()
            ),
            &e
        )
        .unwrap(),
        expected
    );
    let mut node = raw("demo");
    node["execution"] = json!({"kind":"javascript","script":std::env::current_dir().unwrap().join("script"),"args":[]});
    let first = Entry::from_value(node.clone(), Scope::Project).unwrap();
    let hash = fingerprint(Some(&root()), &first).unwrap();
    assert_ne!(hash, fingerprint(Some(&root()), &project("demo")).unwrap());
    node["execution"]["node"] = json!(std::env::current_dir().unwrap().join("node"));
    assert_ne!(
        fingerprint(
            Some(&root()),
            &Entry::from_value(node, Scope::Project).unwrap()
        )
        .unwrap(),
        hash
    );
    let mut user = raw("demo");
    let first = Entry::from_value(user.clone(), Scope::User).unwrap();
    user["cwd"] = json!(root());
    assert_ne!(
        fingerprint(None, &first).unwrap(),
        fingerprint(None, &Entry::from_value(user, Scope::User).unwrap()).unwrap()
    );
}
#[test]
fn canonical_defaults_and_permission_order_do_not_change_fingerprint() {
    let mut value = raw("demo");
    value["allow"] = json!(["script-html", "agent-start"]);
    let a = Entry::from_value(value.clone(), Scope::Project).unwrap();
    value["allow"] = json!(["agent-start", "script-html"]);
    let b = Entry::from_value(value, Scope::Project).unwrap();
    assert_eq!(
        fingerprint(Some(&root()), &a).unwrap(),
        fingerprint(Some(&root()), &b).unwrap()
    );
    assert_eq!(
        fingerprint(Some(&root()), &a).unwrap(),
        fingerprint(
            Some(&root()),
            &Entry::from_value(a.to_value(), Scope::Project).unwrap()
        )
        .unwrap()
    );
}
#[test]
fn explicit_deny_overrides_the_same_grant_without_using_time_order() {
    let e = project("demo");
    let digest = fingerprint(Some(&root()), &e).unwrap();
    let granted = approve(&Document::default(), &e, u64::MAX);
    assert!(matches!(
        granted.lookup(&root(), e.id(), digest),
        Lookup::Approved
    ));
    let denied = granted
        .plan(Change::Deny {
            root: &root(),
            id: e.id(),
            digest,
            at_ms: 0,
        })
        .unwrap();
    assert!(matches!(
        denied.lookup(&root(), e.id(), digest),
        Lookup::Denied
    ));
    assert_eq!(denied.records()[0].decision().at_ms(), 0);
    assert!(matches!(
        denied.records()[0].decision(),
        Decision::Denied {
            previous: Some(_),
            ..
        }
    ));
    assert!(matches!(
        granted.lookup(&root(), e.id(), digest),
        Lookup::Approved
    ));
    let restored = Document::parse(denied.to_json().unwrap().as_bytes()).unwrap();
    assert_eq!(restored, denied);
    let regranted = approve(&denied, &e, 1);
    assert!(matches!(
        regranted.lookup(&root(), e.id(), digest),
        Lookup::Approved
    ));
}
#[test]
fn lookup_is_observation_and_previous_never_becomes_a_grant_after_replacement() {
    let a = project("demo");
    let mut value = a.to_value();
    value["description"] = json!("changed");
    let b = Entry::from_value(value, Scope::Project).unwrap();
    let da = fingerprint(Some(&root()), &a).unwrap();
    let db = fingerprint(Some(&root()), &b).unwrap();
    let granted = approve(&Document::default(), &a, 20);
    assert!(matches!(
        granted.lookup(&root(), a.id(), db),
        Lookup::Pending {
            previous: Some(_),
            denied_before: false
        }
    ));
    assert!(matches!(
        granted.lookup(&root(), a.id(), da),
        Lookup::Approved
    ));
    let denied = granted
        .plan(Change::Deny {
            root: &root(),
            id: a.id(),
            digest: db,
            at_ms: 10,
        })
        .unwrap();
    assert!(matches!(denied.lookup(&root(), a.id(), db), Lookup::Denied));
    assert!(matches!(
        denied.lookup(&root(), a.id(), da),
        Lookup::Pending {
            previous: Some(_),
            denied_before: true
        }
    ));
    let replaced = approve(&denied, &b, 0);
    assert!(matches!(
        replaced.lookup(&root(), a.id(), da),
        Lookup::Pending {
            previous: Some(_),
            denied_before: false
        }
    ));
    assert!(matches!(
        replaced.lookup(&root(), b.id(), db),
        Lookup::Approved
    ));
}
#[test]
fn revoke_variants_preserve_denials_and_identity_order() {
    let a = project("a");
    let b = project("b");
    let doc = approve(&approve(&Document::default(), &a, 1), &b, 2);
    let doc = approve(&doc, &a, 3);
    assert_eq!(
        doc.records().iter().map(Record::id).collect::<Vec<_>>(),
        vec!["a", "b"]
    );
    let digest = fingerprint(Some(&root()), &a).unwrap();
    let denied = doc
        .plan(Change::Deny {
            root: &root(),
            id: "a",
            digest,
            at_ms: 4,
        })
        .unwrap();
    assert_eq!(
        denied
            .plan(Change::RevokeApproved {
                root: &root(),
                id: "a"
            })
            .unwrap(),
        denied
    );
    let only_denial = denied
        .plan(Change::RevokeApproved {
            root: &root(),
            id: "b",
        })
        .unwrap();
    assert_eq!(only_denial.records().len(), 1);
    assert!(matches!(
        only_denial.lookup(&root(), "a", digest),
        Lookup::Denied
    ));
    assert!(
        only_denial
            .plan(Change::Revoke {
                root: &root(),
                id: "a"
            })
            .unwrap()
            .records()
            .is_empty()
    );
    assert_eq!(
        doc.plan(Change::Revoke {
            root: &root(),
            id: "missing"
        })
        .unwrap(),
        doc
    );
}
#[test]
fn malformed_decisions_snapshots_versions_and_numeric_timestamps_are_rejected() {
    let e = project("demo");
    let doc = approve(&Document::default(), &e, u64::MAX);
    let value = doc.to_value();
    assert_eq!(
        Document::parse(doc.to_json().unwrap().as_bytes())
            .unwrap()
            .records()[0]
            .decision()
            .at_ms(),
        u64::MAX
    );
    for (pointer, new) in [
        ("/records/0/decision/at_ms", json!(1.0)),
        ("/records/0/decision/at_ms", json!(-1)),
        ("/records/0/decision/at_ms", json!("2026-11-15")),
        ("/records/0/decision/digest", json!("A".repeat(64))),
        ("/records/0/decision/digest", json!("0".repeat(64))),
        ("/records/0/decision/entry/id", json!("wrong")),
        ("/records/0/decision/entry/enabled", json!(false)),
        ("/records/0/decision/state", json!("unknown")),
        ("/schema_version", json!(1.0)),
    ] {
        let mut changed = value.clone();
        *changed.pointer_mut(pointer).unwrap() = new;
        assert!(
            Document::parse(changed.to_string().as_bytes()).is_err(),
            "{pointer}"
        );
    }
    let mut changed = value.clone();
    changed["records"][0]["approved"] = json!({});
    assert_eq!(
        Document::parse(changed.to_string().as_bytes()).unwrap_err(),
        Error::Shape
    );
    let mut duplicate = value.clone();
    let record = duplicate["records"][0].clone();
    duplicate["records"].as_array_mut().unwrap().push(record);
    assert_eq!(
        Document::parse(duplicate.to_string().as_bytes()).unwrap_err(),
        Error::Value
    );
    for text in [
        r#"{"version":1,"records":[]}"#,
        r#"{"schema_version":1,"records":[],"records":[]}"#,
        r#"{"schema_version":1,"records":[],"extra":true}"#,
    ] {
        assert!(Document::parse(text.as_bytes()).is_err());
    }
    assert_eq!(
        Document::parse(br#"{"schema_version":2,"records":[]}"#).unwrap_err(),
        Error::Version
    );
    let denied = doc
        .plan(Change::Deny {
            root: &root(),
            id: "demo",
            digest: fingerprint(Some(&root()), &e).unwrap(),
            at_ms: 0,
        })
        .unwrap();
    let mut value = denied.to_value();
    value["records"][0]["decision"]
        .as_object_mut()
        .unwrap()
        .remove("previous");
    assert_eq!(
        Document::parse(value.to_string().as_bytes()).unwrap_err(),
        Error::Shape
    );
}
#[test]
fn invalid_changes_and_capacity_failure_leave_all_existing_records_unchanged() {
    let e = project("demo");
    let digest = fingerprint(Some(&root()), &e).unwrap();
    let mut doc = Document::default();
    for n in 0..RECORDS_MAX {
        doc = doc
            .plan(Change::Deny {
                root: &root(),
                id: &format!("a{n}"),
                digest,
                at_ms: n as u64,
            })
            .unwrap();
    }
    let before = doc.to_json().unwrap();
    assert_eq!(
        doc.plan(Change::Deny {
            root: &root(),
            id: "extra",
            digest,
            at_ms: 0
        })
        .unwrap_err(),
        Error::Limit
    );
    assert_eq!(doc.to_json().unwrap(), before);
    let replaced = doc
        .plan(Change::Deny {
            root: &root(),
            id: "a0",
            digest,
            at_ms: u64::MAX,
        })
        .unwrap();
    assert_eq!(replaced.records().len(), RECORDS_MAX);
    assert_eq!(replaced.records()[1..], doc.records()[1..]);
    let wrong = Digest::from_hex(&"0".repeat(64)).unwrap();
    assert_eq!(
        doc.plan(Change::Approve {
            root: &root(),
            entry: &e,
            expected: wrong,
            at_ms: 0
        })
        .unwrap_err(),
        Error::Mismatch
    );
    for badroot in ["", "relative", "/bad\0root"] {
        assert!(
            doc.plan(Change::Deny {
                root: badroot,
                id: "demo",
                digest,
                at_ms: 0
            })
            .is_err()
        );
    }
    for id in ["", "Upper", "-bad", "a:b"] {
        assert_eq!(
            doc.plan(Change::Deny {
                root: &root(),
                id,
                digest,
                at_ms: 0
            })
            .unwrap_err(),
            Error::Value
        );
    }
    let user = Entry::from_value(raw("demo"), Scope::User).unwrap();
    assert_eq!(
        doc.plan(Change::Approve {
            root: &root(),
            entry: &user,
            expected: digest,
            at_ms: 0
        })
        .unwrap_err(),
        Error::Scope
    );
    assert_eq!(doc.to_json().unwrap(), before);
}
#[test]
fn parser_byte_depth_and_node_budgets_and_debug_are_explicit() {
    let empty = Document::default().to_json().unwrap();
    let padded = format!("{}{}", empty, " ".repeat(FILE_BYTES - empty.len()));
    assert!(Document::parse(padded.as_bytes()).is_ok());
    assert_eq!(
        Document::parse((padded + " ").as_bytes()).unwrap_err(),
        Error::Limit
    );
    let deep = format!("{}0{}", "[".repeat(12), "]".repeat(12));
    assert_eq!(Document::parse(deep.as_bytes()).unwrap_err(), Error::Limit);
    let wide = Value::Array(vec![Value::Null; 65_536]).to_string();
    assert!(wide.len() < FILE_BYTES);
    assert_eq!(Document::parse(wide.as_bytes()).unwrap_err(), Error::Limit);
    for bytes in [
        b"{".as_slice(),
        b"\xff",
        b"\xef\xbb\xbf{}",
        br#"{"x":"\ud800"}"#,
        br#"{"x":1e400}"#,
    ] {
        assert_eq!(Document::parse(bytes).unwrap_err(), Error::InvalidJson);
    }
    let e = project("private-id");
    let doc = approve(&Document::default(), &e, 0);
    let debug = format!(
        "{doc:?} {:?} {:?}",
        doc.records()[0],
        doc.records()[0].decision()
    );
    assert!(!debug.contains("private-id"));
    assert!(!debug.contains(&root()));
    assert!(!debug.contains("not-executed"));
}
#[test]
fn canonical_snapshot_expansion_is_checked_after_native_entry_validation() {
    let mut records = vec![];
    let mut expanded = vec![];
    for n in 0..160 {
        let mut value = raw(&format!("a{n}"));
        value["views"] = json!(
            (0..16)
                .map(
                    |v| json!({"id":format!("v{v}"),"title":"x".repeat(80),"placements":["right"]})
                )
                .collect::<Vec<_>>()
        );
        let e = Entry::from_value(value.clone(), Scope::Project).unwrap();
        let digest = fingerprint(Some(&root()), &e).unwrap();
        records.push(json!({"root":root(),"id":e.id(),"decision":{"state":"approved","digest":digest.to_hex(),"at_ms":0,"entry":value}}));
        expanded.push(json!({"root":root(),"id":e.id(),"decision":{"state":"approved","digest":digest.to_hex(),"at_ms":0,"entry":e.to_value()}}));
    }
    let input = json!({"schema_version":1,"records":records}).to_string();
    let expanded = json!({"schema_version":1,"records":expanded});
    assert!(input.len() < FILE_BYTES);
    assert!(expanded.to_string().len() > FILE_BYTES);
    sodashitsu_protocol::json::validate(
        &expanded,
        sodashitsu_protocol::json::Limits {
            max_depth: 12,
            ..Default::default()
        },
    )
    .unwrap();
    assert_eq!(Document::parse(input.as_bytes()).unwrap_err(), Error::Limit);
}
