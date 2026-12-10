use super::*;
use crate::agent_report::Engine;

fn session(engine: Engine, id: &str, title: &str, cwd: Option<String>) -> Session {
    Session {
        engine: engine.into(),
        session_id: ResumeSessionId::parse(id).unwrap(),
        title: title.to_owned(),
        cwd,
        updated_at: 1,
    }
}

fn listing(catalogue: &Catalogue, params: Value) -> Value {
    let request = ListRequest::parse(params).unwrap();
    let reply = catalogue.encode(1, &request).unwrap();
    serde_json::from_str::<Value>(&reply).unwrap()["result"].clone()
}

#[test]
fn kind_and_query_find_titles_paths_engines_and_session_ids() {
    let catalogue = Catalogue {
        sessions: vec![
            session(
                Engine::Claude,
                "session-1",
                "動画を作る",
                Some("/work/test".to_owned()),
            ),
            session(Engine::Codex, "session-2", "別の会話", None),
        ],
        partial: false,
    };
    for query in ["動画", "/WORK/TEST", "CLAUDE", "SESSION-1"] {
        let result = listing(&catalogue, json!({"kind":"claude","query":query}));
        assert_eq!(result["sessions"].as_array().unwrap().len(), 1);
        assert_eq!(result["sessions"][0]["session_id"], "session-1");
        assert_eq!(result["sessions"][0]["cwd"], "/work/test");
        assert_eq!(result["sessions"][0]["updated_at"], 1);
        assert_eq!(result["partial"], false);
    }
    let no_match = listing(&catalogue, json!({"query":"検索対象外文"}));
    assert_eq!(no_match["sessions"], json!([]));
    let codex = listing(&catalogue, json!({"kind":"codex"}));
    assert_eq!(codex["sessions"].as_array().unwrap().len(), 1);
    assert_eq!(codex["sessions"][0]["session_id"], "session-2");
    assert_eq!(codex["sessions"][0]["cwd"], Value::Null);
}

#[test]
fn listing_stops_at_count_or_encoded_frame_capacity() {
    let mut catalogue = Catalogue {
        sessions: (0..201)
            .map(|i| session(Engine::Claude, &format!("session-{i}"), "title", None))
            .collect(),
        partial: false,
    };
    for (params, expected) in [(json!({}), 100), (json!({"limit":200}), 200)] {
        let result = listing(&catalogue, params);
        assert_eq!(result["sessions"].as_array().unwrap().len(), expected);
        assert_eq!(
            result["sessions"][expected - 1]["session_id"],
            format!("session-{}", expected - 1)
        );
        assert_eq!(result["partial"], true);
    }

    // Control characters consume six bytes each in JSON even with a bounded cwd.
    for row in &mut catalogue.sessions {
        row.cwd = Some("\u{1}".repeat(4096));
    }
    let request = ListRequest::parse(json!({"limit":200})).unwrap();
    let encoded = catalogue.encode(u32::MAX, &request).unwrap();
    assert!(encoded.len() < FRAME_BYTES);
    let reply: Value = serde_json::from_str(&encoded).unwrap();
    let sessions = reply["result"]["sessions"].as_array().unwrap();
    assert!(!sessions.is_empty());
    assert!(sessions.len() < 200);
    assert_eq!(reply["result"]["partial"], true);
    assert_eq!(
        sessions.last().unwrap()["session_id"],
        format!("session-{}", sessions.len() - 1)
    );
}

#[test]
fn requests_reject_unknown_fields_nulls_and_cli_shaped_identifiers() {
    assert!(ListRequest::parse(json!({"query":"😀".repeat(100)})).is_ok());
    for value in [
        json!({"query":"😀".repeat(101)}),
        json!({"limit":0}),
        json!({"limit":201}),
        json!({"limit":null}),
        json!({"kind":null}),
        json!({"kind":"other"}),
        json!({"path":"candidate.jsonl"}),
    ] {
        assert!(ListRequest::parse(value).is_err());
    }
    let requested = json!({
        "workspace_id":Uuid::from_u128(1),"pane_id":Uuid::from_u128(2),
        "run_id":Uuid::from_u128(3),"kind":"claude","session_id":"session-1",
    });
    let request = ResumeRequest::parse(requested.clone()).unwrap();
    assert_eq!(request.session_id.as_str(), "session-1");
    assert_eq!(request.engine, Engine::Claude.into());
    for (field, value) in [
        ("session_id", json!("--help")),
        ("session_id", json!("path/record.jsonl")),
        ("pane_id", json!(Uuid::nil())),
        ("kind", json!(null)),
        ("args", json!(["shell"])),
        ("cwd", json!("/unrelated")),
    ] {
        let mut invalid = requested.clone();
        invalid[field] = value;
        assert!(ResumeRequest::parse(invalid).is_err(), "{field}");
    }
}

#[test]
fn catalogue_does_not_advertise_an_unusable_resume_id() {
    assert!(ResumeSessionId::parse("--help").is_none());
    let catalogue = Catalogue {
        sessions: vec![session(Engine::Claude, "current-id", "usable", None)],
        partial: false,
    };
    let listed = listing(&catalogue, json!({}));
    let row = &listed["sessions"][0];
    let request = ResumeRequest::parse(json!({
        "workspace_id":Uuid::from_u128(1),"pane_id":Uuid::from_u128(2),
        "run_id":Uuid::from_u128(3),"kind":row["kind"],"session_id":row["session_id"],
    }))
    .unwrap();
    assert_eq!(request.session_id.as_session_id().as_str(), "current-id");
}

#[test]
fn copilot_uuid_is_validated_for_its_kind() {
    let id = "f273b50f-f048-4947-81e0-68c86d4f239d";
    let request = json!({"workspace_id":Uuid::from_u128(1),"pane_id":Uuid::from_u128(2),"run_id":Uuid::from_u128(3),"kind":"copilot","session_id":id});
    assert!(ResumeRequest::parse(request.clone()).is_ok());
    for bad in ["--help", "f273b50f", "00000000-0000-0000-0000-000000000000"] {
        let mut v = request.clone();
        v["session_id"] = json!(bad);
        assert!(ResumeRequest::parse(v).is_err());
    }
    let rows = Catalogue {
        sessions: vec![
            Session {
                engine: ReportedEngine::Copilot,
                session_id: ResumeSessionId::parse(id).unwrap(),
                title: "Copilot task".into(),
                cwd: None,
                updated_at: 2,
            },
            session(Engine::Claude, "claude-id", "other", None),
        ],
        partial: false,
    };
    assert_eq!(
        listing(&rows, json!({}))["sessions"]
            .as_array()
            .unwrap()
            .len(),
        2
    );
    assert_eq!(
        listing(&rows, json!({"kind":"copilot","query":"TASK"}))["sessions"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
}
