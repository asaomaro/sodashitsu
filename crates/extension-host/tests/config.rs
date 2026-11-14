#![cfg(feature = "config")]
use serde_json::{Value, json};
use sodashitsu_extension_host::config::{Entry, PathFlavor, Scope, parse_extensions_json};
fn entry_json(e: &Entry) -> Value {
    let mut value = json!({"id":e.id,"command":e.command.to_string_strict().unwrap(),"description":e.description.as_ref().map(|s|s.to_string_strict().unwrap()),"enabled":e.enabled,"allow":e.allow.iter().map(|a|a.as_str()).collect::<Vec<_>>(),"onUnresponsive":e.on_unresponsive.as_str(),"cwd":e.cwd.as_ref().map(|s|s.to_string_strict().unwrap())});
    if let Some(tab) = &e.tab_view {
        let mut v = json!({"title":tab.title.to_string_strict().unwrap(),"display":tab.display});
        if let Some(s) = &tab.mobile_display {
            v["mobileDisplay"] = json!(s);
        }
        if let Some(s) = &tab.terminal_display {
            v["terminalDisplay"] = json!(s);
        }
        if let Some(b) = tab.requires_project {
            v["requiresProject"] = json!(b);
        }
        value["tabView"] = v;
    }
    if let Some(views) = &e.views {
        value["views"]=Value::Array(views.iter().map(|view|{
        let mut v=json!({"id":view.id,"title":view.title.to_string_strict().unwrap(),"placements":view.placements});
        if let Some(b)=view.assistant{v["assistant"]=json!(b);}
if let Some(b)=view.requires_project{v["requiresProject"]=json!(b);}
if let Some(s)=view.terminal{v["terminal"]=json!({"format":s});}
if let Some(a)=&view.targets{v["targets"]=json!(a);}
v
    }).collect());
    }
    value
}
#[test]
fn every_original_config_case() {
    let fixture: Value = serde_json::from_str(include_str!(
        "../../../fixtures/extensions/config-approval.json"
    ))
    .unwrap();
    let cases = fixture["cases"].as_array().unwrap();
    assert_eq!(cases.len(), 157);
    assert_eq!(fixture["edgeCases"].as_array().unwrap().len(), 20);
    for c in cases.iter().chain(fixture["edgeCases"].as_array().unwrap()) {
        let scope = if c["scope"] == "project" {
            Scope::Project
        } else {
            Scope::User
        };
        let result = parse_extensions_json(c["text"].as_str().unwrap(), PathFlavor::Posix, scope);
        assert!(result.warning.is_none());
        let actual = json!({"entries":result.entries.iter().map(|e|entry_json(e.entry())).collect::<Vec<_>>(),"problem":result.problem});
        assert_eq!(actual, c["expected"], "{}", c["name"]);
    }
}
#[test]
fn codepoint_limits_and_no_payload_in_debug() {
    for (command, valid) in [
        (format!("{}😀", "x".repeat(1023)), true),
        (format!("{}😀", "x".repeat(1024)), false),
    ] {
        let text = json!({"extensions":[{"id":"x","command":command}]}).to_string();
        let r = parse_extensions_json(&text, PathFlavor::Posix, Scope::User);
        assert_eq!(r.problem.is_none(), valid);
    }
    let text = r#"{"extensions":[{"id":"x","command":"secret-cmd","description":"secret-desc","cwd":"/secret-path","views":[{"id":"v","title":"secret-title","placements":["right"]}]}]}"#;
    let r = parse_extensions_json(text, PathFlavor::Posix, Scope::User);
    assert!(r.problem.is_none());
    let debug = format!("{r:?}");
    for secret in ["secret-cmd", "secret-desc", "/secret-path", "secret-title"] {
        assert!(!debug.contains(secret));
    }
}
#[test]
fn bounded_input_deep_unknown_and_last_wins() {
    let r = parse_extensions_json(&" ".repeat(65537), PathFlavor::Posix, Scope::User);
    assert!(r.entries.is_empty());
    assert!(r.problem.unwrap().contains("大きすぎます"));
    let text = format!(
        "{{\"extensions\":[{{\"id\":\"x\",\"command\":\"x\",\"unknown\":{}0{}}}]}}",
        "[".repeat(8192),
        "]".repeat(8192)
    );
    let r = parse_extensions_json(&text, PathFlavor::Posix, Scope::User);
    assert_eq!(
        r.problem.as_deref(),
        Some("extensions.json: extensions[0]: 知らない項目です（unknown）")
    );
    let r = parse_extensions_json(
        r#"{"extensions":[{"id":"x","command":null,"command":"x","allow":null,"allow":[] }]}"#,
        PathFlavor::Posix,
        Scope::User,
    );
    assert!(r.problem.is_none());
    assert_eq!(r.entries.len(), 1);
}

#[test]
fn path_flavors_match_original_node_path_variants() {
    let f: Value = serde_json::from_str(include_str!(
        "../../../fixtures/extensions/config-approval.json"
    ))
    .unwrap();
    let cases = f["pathCases"].as_array().unwrap();
    assert_eq!(cases.len(), 18);
    for c in cases {
        let flavor = if c["flavor"] == "windows" {
            PathFlavor::Windows
        } else {
            PathFlavor::Posix
        };
        let r = parse_extensions_json(c["text"].as_str().unwrap(), flavor, Scope::User);
        assert_eq!(
            json!({"entries":r.entries.iter().map(|e|entry_json(e.entry())).collect::<Vec<_>>(),"problem":r.problem}),
            c["expected"],
            "{c}"
        );
    }
}
