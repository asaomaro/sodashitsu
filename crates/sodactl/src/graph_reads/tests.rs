use super::*;
use serde_json::json;

const FIRST: &str = "11111111-1111-4111-8111-111111111111";
const SECOND: &str = "11111112-1111-4111-8111-111111111111";
const SOURCE: &str = "22222222-2222-4222-8222-222222222222";
const TARGET: &str = "33333333-3333-4333-8333-333333333333";
const ABSENT: &str = "44444444-4444-4444-8444-444444444444";

fn options(args: &[&str]) -> Result<Options, Failure> {
    let args = args.iter().chain(&["--url", "http://127.0.0.1:4100"]);
    Options::parse(&args.map(OsString::from).collect::<Vec<_>>())
}

fn settings() -> Value {
    json!({"revision":3, "paused":false, "links":[
        {"id":FIRST,"from":SOURCE,"to":TARGET,"rule":{"kind":"trigger","on":"done",
          "prompt":"continue","output_lines":null,"when_busy":"wait"},"limit":5,"paused":false,"used":0,"user_paused":false,"limit_reached":false},
        {"id":SECOND,"from":TARGET,"to":ABSENT,"rule":{"kind":"supervise"},"limit":1,"paused":true,"used":0,"user_paused":true,"limit_reached":false}
    ]})
}

fn projection() -> Value {
    json!({"workspaces":[{"workspace_id":"55555555-5555-4555-8555-555555555555",
        "label":"端末\u{202e}\n","group_id":null, "tabs":[{
        "tab_id":"66666666-6666-4666-8666-666666666666", "label":"Graph",
        "panes":[
            {"pane_id":SOURCE,"label":"Source","kind":"terminal","run_id":null,
                "agent":null,"subagents":null},
            {"pane_id":TARGET,"label":null,"kind":"terminal","run_id":"77777777-7777-4777-8777-777777777777",
                "agent":"claude","subagents":{"count":0,"count_incomplete":false}},
            {"pane_id":ABSENT,"label":"App","kind":"app","run_id":null,
                "agent":null,"subagents":null}
        ]
    }]}]})
}

#[test]
fn distinguishes_canonical_ids_prefixes_and_argument_errors() {
    for (raw, expected) in [("1", 1), ("6400", 6400)] {
        assert!(matches!(
            options(&["history", "--json", FIRST, "--limit", raw]).unwrap().query,
            Query::History { line: Some(IdSelector::Exact(_)), limit: Some(limit) } if limit == expected
        ));
    }
    let settings = Settings::decode(settings()).unwrap();
    let prefix = "11111111-11";
    assert!(matches!(
        IdSelector::parse(prefix).unwrap(),
        IdSelector::Prefix(_)
    ));
    assert_eq!(
        resolve_prefix(&settings, prefix).unwrap().0.to_string(),
        FIRST
    );
    assert_eq!(
        resolve_prefix(&settings, "9999").unwrap_err().name,
        "GraphLinkNotFound"
    );
    assert_eq!(
        resolve_prefix(&settings, "1111").unwrap_err().name,
        "GraphLinkAmbiguous"
    );
    for args in [
        vec!["history", "111"],
        vec!["history", "11111111a"],
        vec!["history", "00000000-0000-0000-0000-000000000000"],
        vec!["history", "--limit", "0"],
        vec!["history", "--limit", "6401"],
        vec!["history", "--limit", "+1"],
        vec!["history", "--limit", "1", "--limit", "2"],
        vec!["show", FIRST],
        vec!["show", "--limit", "9"],
        vec!["show", "--json", "--json"],
    ] {
        assert_eq!(options(&args).err().unwrap().code, 2, "{args:?}");
    }
}

#[test]
fn fork_source_rejects_a_prefix_shared_by_a_terminal_and_an_app() {
    let mut graph = projection();
    let app = "33333334-3333-4333-8333-333333333333";
    graph["workspaces"][0]["tabs"][0]["panes"][2]["pane_id"] = json!(app);
    let graph = Projection::decode(graph).unwrap();
    let prefix = IdSelector::parse("3333").unwrap();
    assert_eq!(
        graph
            .terminal(&prefix, PaneSelection::AllPanes)
            .unwrap_err()
            .name,
        "AgentTargetAmbiguous"
    );
    assert_eq!(
        graph
            .terminal(&prefix, PaneSelection::Terminals)
            .unwrap()
            .pane_id()
            .to_string(),
        TARGET
    );
    let exact = IdSelector::parse(app).unwrap();
    assert_eq!(
        graph
            .terminal(&exact, PaneSelection::AllPanes)
            .unwrap_err()
            .message,
        "the selected pane is not a terminal"
    );
}

#[test]
fn show_keeps_stopped_terminal_endpoints_and_escapes_table_labels() {
    let settings_raw = settings();
    let projection_raw = projection();
    let show = Show::new(
        Settings::decode(settings_raw.clone()).unwrap(),
        Projection::decode(projection_raw.clone()).unwrap(),
    );
    let result = serde_json::to_value(&show).unwrap();
    assert_eq!(result["links"], json!([settings_raw["links"][0]]));
    assert_eq!(result["workspaces"], projection_raw["workspaces"]);
    let table = show.table();
    assert!(table.contains(&format!("{SOURCE} stopped")));
    assert!(table.contains(&format!("{TARGET} claude")));
    assert!(table.contains(&format!("{ABSENT} app")));
    assert!(table.contains(&format!(
        "{FIRST} trigger {SOURCE} -> {TARGET} active limit=5"
    )));
    assert!(!table.contains(SECOND));
    assert!(table.contains(r#""端末\u{202e}\n""#));
    assert!(!table.contains('\u{202e}'));
}

#[test]
fn projection_and_settings_reject_duplicate_or_malformed_entities() {
    let mut malformed = projection();
    let pane = &mut malformed["workspaces"][0]["tabs"][0]["panes"][0];
    pane["pane_id"] = json!(TARGET);
    assert!(Projection::decode(malformed).is_none());
    let mut malformed = projection();
    malformed["workspaces"][0]["tabs"][0]["panes"][0]
        .as_object_mut()
        .unwrap()
        .remove("subagents");
    assert!(Projection::decode(malformed).is_none());
    let mut malformed = projection();
    malformed["workspaces"][0]["group_id"] = json!(TARGET);
    assert!(Projection::decode(malformed).is_none());
    let mut malformed = projection();
    malformed["workspaces"][0]["tabs"][0]["panes"][1]["agent"] = json!("codex");
    assert!(Projection::decode(malformed).is_none());
    let mut malformed = settings();
    malformed["links"][0]["rule"]["output_lines"] = json!(501);
    assert!(Settings::decode(malformed).is_none());
    let mut malformed = settings();
    malformed["links"][0]["storage"] = json!({});
    assert!(Settings::decode(malformed).is_none());
    let mut malformed = settings();
    malformed["links"][1]["id"] = json!(FIRST);
    assert!(Settings::decode(malformed).is_none());
}

#[test]
fn history_preserves_values_and_validates_current_contract_before_printing() {
    let preview = format!("\u{1b}{}\u{2067}", "漢".repeat(90));
    let waiting = json!({"link_id":FIRST,"at_ms":9,"result":"waiting"});
    let result = json!({"runs":[
        {"link_id":FIRST,"at_ms":10,"result":"sent","text":preview},
        waiting,
        {"link_id":FIRST,"at_ms":9,"result":"failed","reason":"partial"},
        {"link_id":FIRST,"at_ms":1,"result":"skipped","reason":"busy_timeout"}
    ]});
    let id = Some(Id(parse_id(FIRST).unwrap()));
    let valid = History::decode(result.clone(), id, 4).unwrap();
    assert_eq!(serde_json::to_value(&valid).unwrap(), result);
    let table = history_table(&valid);
    assert!(table.contains(r#"sent  "\u{1b}"#));
    assert!(table.contains("…\""));
    assert!(table.contains("failed  partial"));
    assert!(!table.contains('\u{1b}'));
    assert!(!table.contains('\u{2067}'));
    assert!(History::decode(result.clone(), id, 3).is_none());
    assert!(History::decode(result.clone(), Some(Id(parse_id(SECOND).unwrap())), 4).is_none());
    for row in [
        json!({"link_id":FIRST,"at_ms":2,"result":"waiting","text":null}),
        json!({"link_id":FIRST,"at_ms":2,"result":"waiting","unknown":false}),
        json!({"link_id":FIRST,"at_ms":2,"result":"sent","text":"漢".repeat(201)}),
        json!({"link_id":FIRST,"at_ms":2,"result":"failed","reason":"paused"}),
        json!({"link_id":FIRST,"at_ms":2,"result":"skipped","reason":"anything"}),
        json!({"link_id":FIRST,"at_ms":8_640_000_000_000_001u64,"result":"waiting"}),
    ] {
        assert!(
            History::decode(json!({"runs":[row]}), id, 1).is_none(),
            "{row}"
        );
    }
    let mut out_of_order = result;
    out_of_order["runs"].as_array_mut().unwrap().swap(0, 1);
    assert!(History::decode(out_of_order, id, 4).is_none());
    assert!(History::decode(json!({"runs": vec![waiting; 51]}), None, MAX_HISTORY).is_none());
    let empty = History::decode(json!({"runs":[]}), id, 1).unwrap();
    assert_eq!(history_table(&empty), "(no runs)\n");
}

#[test]
fn settings_requires_consistent_public_usage_and_pause_causes() {
    let original = settings();
    assert!(Settings::decode(original.clone()).is_some());
    for field in ["used", "user_paused", "limit_reached"] {
        let mut missing = original.clone();
        missing["links"][0].as_object_mut().unwrap().remove(field);
        assert!(Settings::decode(missing).is_none());
    }
    for (field, value) in [
        ("used", json!(101)),
        ("user_paused", json!(true)),
        ("limit_reached", json!(true)),
    ] {
        let mut invalid = original.clone();
        invalid["links"][0][field] = value;
        assert!(Settings::decode(invalid).is_none());
    }
    let mut lowered = original;
    lowered["links"][0]["used"] = json!(6);
    lowered["links"][0]["limit_reached"] = json!(true);
    lowered["links"][0]["user_paused"] = json!(true);
    lowered["links"][0]["paused"] = json!(true);
    assert!(Settings::decode(lowered).is_some());
}
