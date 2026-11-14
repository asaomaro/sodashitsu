#![cfg(feature = "config")]
use serde_json::{Value, json};
use sodashitsu_extension_host::{
    approval::*,
    config::{self, Allow, Entry, PathFlavor, Scope, Unresponsive},
};
use sodashitsu_protocol::raw_json::{Utf16String, parse_raw};
fn fixture() -> Value {
    serde_json::from_str(include_str!(
        "../../../fixtures/extensions/config-approval.json"
    ))
    .unwrap()
}
fn text(value: &Value) -> Utf16String {
    if let Some(s) = value.as_str() {
        Utf16String::from(s)
    } else {
        let units = value["$utf16"].as_array().unwrap();
        let raw = format!(
            "\"{}\"",
            units
                .iter()
                .map(|u| format!("\\u{:04x}", u.as_u64().unwrap()))
                .collect::<String>()
        );
        parse_raw(&raw).unwrap().string_utf16(4096).unwrap()
    }
}
fn validated(value: &Value) -> config::ValidatedEntry {
    let mut v = value.clone();
    for field in [
        "command",
        "description",
        "cwd",
        "allow",
        "onUnresponsive",
        "enabled",
    ] {
        v.as_object_mut().unwrap().remove(field);
    }
    v["command"] = json!("x");
    let mut result = config::parse_extensions_json(
        &json!({"extensions":[v]}).to_string(),
        PathFlavor::Posix,
        Scope::User,
    );
    assert!(result.problem.is_none());
    result.entries.remove(0)
}
fn entry(value: &Value) -> Entry {
    let mut e = validated(value).into_entry();
    e.command = text(&value["command"]);
    e.description = (!value["description"].is_null()).then(|| text(&value["description"]));
    e.enabled = value["enabled"].as_bool().unwrap();
    e.allow = value["allow"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| match v.as_str().unwrap() {
            "script-html" => Allow::ScriptHtml,
            "agent-start" => Allow::AgentStart,
            "desktop-agent" => Allow::DesktopAgent,
            _ => panic!("unknown allow"),
        })
        .collect();
    e.on_unresponsive = if value["onUnresponsive"] == "block" {
        Unresponsive::Block
    } else {
        Unresponsive::Pass
    };
    e.cwd = (!value["cwd"].is_null()).then(|| text(&value["cwd"]));
    e
}
fn records(values: &Value) -> Vec<Record> {
    values
        .as_array()
        .unwrap()
        .iter()
        .map(|v| {
            match parse_approval_json(
                &json!({"version":1,"records":[v]}).to_string(),
                PathFlavor::Posix,
            ) {
                Read::Loaded(mut r) => r.remove(0),
                other => panic!("{other:?}"),
            }
        })
        .collect()
}
fn records_value(records: &[Record]) -> Value {
    serde_json::from_str::<Value>(&records_json(records)).unwrap()["records"].clone()
}
#[test]
fn original_digests_and_instance_keys() {
    let f = fixture();
    let cases = f["digestCases"].as_array().unwrap();
    assert_eq!(cases.len(), 15);
    for c in cases {
        assert_eq!(
            entry_digest(c["root"].as_str().unwrap(), &entry(&c["entry"])).to_hex(),
            c["expected"].as_str().unwrap()
        );
    }
    let keys = f["instanceKeys"].as_array().unwrap();
    assert_eq!(keys.len(), 8);
    for c in keys {
        let scope = if c["scope"] == "user" {
            Scope::User
        } else {
            Scope::Project
        };
        let result = instance_key(scope, c["root"].as_str(), c["id"].as_str().unwrap());
        if c["error"] == true {
            assert_eq!(result, Err(MissingProjectRoot));
        } else {
            assert_eq!(result.unwrap(), c["expected"].as_str().unwrap());
        }
    }
    for invalid in [
        "a".repeat(63),
        "A".repeat(64),
        "g".repeat(64),
        "a".repeat(65),
    ] {
        assert!(Digest::from_hex(&invalid).is_none());
    }
}
#[test]
fn original_lookup_priority_previous_and_list() {
    let f = fixture();
    let cases = f["approvalLookups"].as_array().unwrap();
    assert_eq!(cases.len(), 9);
    for c in cases {
        let set = ApprovalSet {
            records: records(&c["records"]),
            problem: None,
        };
        let lookup = set.lookup(
            c["root"].as_str().unwrap(),
            c["id"].as_str().unwrap(),
            Digest::from_hex(c["digest"].as_str().unwrap()).unwrap(),
        );
        let actual = match lookup {
            Lookup::Approved => json!({"status":"approved"}),
            Lookup::Denied => json!({"status":"denied"}),
            Lookup::None {
                previous,
                denied_before,
            } => {
                let mut v = json!({"status":"none","deniedBefore":denied_before});
                if let Some(p) = previous {
                    v["previous"] = serde_json::from_str(&p.to_json()).unwrap();
                }
                v
            }
        };
        assert_eq!(actual, c["expected"]);
        let headings: Vec<_> = set
            .list()
            .into_iter()
            .map(|h| {
                let mut v = json!({"root":h.root,"id":h.id});
                if let Some(at) = h.approved_at {
                    v["approvedAt"] = json!(at.to_string_strict().unwrap());
                }
                if let Some(at) = h.denied_at {
                    v["deniedAt"] = json!(at.to_string_strict().unwrap());
                }
                v
            })
            .collect();
        assert_eq!(json!(headings), c["list"]);
    }
}
#[test]
fn original_approval_read_schema() {
    let f = fixture();
    let cases = f["approvalReads"].as_array().unwrap();
    assert_eq!(cases.len(), 10);
    for c in cases {
        let set = parse_approval_json(c["text"].as_str().unwrap(), PathFlavor::Posix).into_set();
        assert_eq!(
            json!({"records":records_value(&set.records),"problem":set.problem}),
            c["expected"]
        );
    }
    assert!(matches!(
        parse_approval_json(r#"{"version":1e400,"records":[]}"#, PathFlavor::Posix),
        Read::Future
    ));
    assert!(matches!(
        parse_approval_json(r#"{"version":1e0,"records":[]}"#, PathFlavor::Posix),
        Read::Loaded(_)
    ));
}
#[test]
fn original_retention_and_safe_legacy_refusal() {
    let f = fixture();
    let cases = f["retentionCases"].as_array().unwrap();
    assert_eq!(cases.len(), 3);
    for c in cases {
        let records = records(&c["records"]);
        assert_eq!(records.len(), 257);
        if c["rustPolicy"] == "match" {
            let kept = trim(records).unwrap();
            assert_eq!(
                json!(kept.iter().map(|r| r.id.as_str()).collect::<Vec<_>>()),
                c["expectedIds"]
            );
        } else {
            assert!(trim(records).is_err());
        }
    }
}
#[test]
fn original_mutation_plans() {
    let f = fixture();
    let cases = f["approvalMutations"].as_array().unwrap();
    assert_eq!(cases.len(), 5);
    let mut current = Vec::new();
    for c in cases {
        let e = entry(&c["entry"]);
        let raw =
            json!({"extensions":[{"id":e.id,"command":e.command.to_string_strict().unwrap()}]})
                .to_string();
        let mut parsed = config::parse_extensions_json(&raw, PathFlavor::Posix, Scope::User);
        let e = parsed.entries.remove(0);
        let root = c["root"].as_str().unwrap();
        let id = &e.entry().id;
        let op = &c["op"];
        let change = match op["kind"].as_str().unwrap() {
            "approve" => Change::Approve {
                root,
                entry: &e,
                digest: Digest::from_hex(op["digest"].as_str().unwrap()).unwrap(),
            },
            "deny" => Change::Deny {
                root,
                id,
                digest: Digest::from_hex(op["digest"].as_str().unwrap()).unwrap(),
            },
            "revokeApproved" => Change::RevokeApproved { root, id },
            "revoke" => Change::Revoke { root, id },
            _ => panic!("unknown change"),
        };
        current = plan_change(&current, change, &text(&c["at"])).unwrap();
        assert_eq!(records_value(&current), c["expectedRecords"]);
    }
}
#[test]
fn legacy_utf16_fields_and_codepoint_bounds_roundtrip() {
    let f = fixture();
    let record = f["approvalReads"][1]["expected"]["records"][0].clone();
    for (count, valid) in [(40, true), (41, false)] {
        let mut r = record.clone();
        r["approved"]["at"] = json!("😀".repeat(count));
        let read = parse_approval_json(
            &json!({"version":1,"records":[r]}).to_string(),
            PathFlavor::Posix,
        );
        assert_eq!(matches!(read, Read::Loaded(_)), valid);
    }
    let mut r = record;
    r["approved"]["at"] = json!("marker");
    r["approved"]["entry"]["command"] = json!("😀".repeat(1024));
    let raw = json!({"version":1,"records":[r]})
        .to_string()
        .replace("\"marker\"", r#""\ud800""#);
    let Read::Loaded(records) = parse_approval_json(&raw, PathFlavor::Posix) else {
        panic!("legacy record rejected")
    };
    assert_eq!(records[0].approved.as_ref().unwrap().at.units(), &[0xd800]);
    let serialized = records_json(&records);
    let Read::Loaded(restored) = parse_approval_json(&serialized, PathFlavor::Posix) else {
        panic!("roundtrip rejected")
    };
    assert!(records == restored);
    let debug = format!(
        "{:?}",
        ApprovalSet {
            records,
            problem: None
        }
    );
    assert!(!debug.contains("😀"));
    assert!(!debug.contains("synthetic/project"));
}
