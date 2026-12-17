use serde_json::{Value, json};
use soda_plugin_aidev::agents::{AgentView, AvailableKinds, LogEntry, Settings};
use soda_plugin_aidev::data::{TaskCounts, WorkSummary};
use soda_plugin_aidev::operations::{
    Model, RESULT_MAX_BYTES, TEXT_MAX_BYTES, WorkWithWorker, fit_result, from_ui,
    operation_definitions, summarize, validate_params,
};
use soda_plugin_aidev::ui::{
    app_html, band_html, chunk_items, chunk_text, esc, static_html, terminal_markdown, ui_model,
};
use std::collections::BTreeMap;

#[test]
fn all_19_operations_have_closed_schemas() {
    let ops = operation_definitions();
    assert_eq!(ops.len(), 19);
    let mut names: Vec<&str> = ops.iter().map(|o| o["name"].as_str().unwrap()).collect();
    names.sort();
    assert_eq!(
        names,
        vec![
            "agents-list",
            "backlog-list",
            "log-list",
            "refresh",
            "report",
            "supervisor-prompt",
            "supervisor-resume",
            "supervisor-start",
            "work-agent-prompt",
            "work-agent-read",
            "work-agent-register",
            "work-agents",
            "work-doc",
            "work-get",
            "worker-prompt",
            "worker-report",
            "worker-resume",
            "worker-start",
            "works-list",
        ]
    );
    for op in &ops {
        let schema = &op["input_schema"];
        assert_eq!(schema["type"], "object");
        assert_eq!(schema["additionalProperties"], false);
        let desc = op["description"].as_str().unwrap();
        assert!(desc.chars().count() > 5 && desc.chars().count() <= 500);
        assert!(schema.to_string().len() < 16 * 1024);
    }
}

#[test]
fn validation_slug_text_enums_and_bounds() {
    assert_eq!(TEXT_MAX_BYTES, 16384);
    assert!(validate_params("worker-start", &json!({ "slug": "20261015-aidev-plugin" })).is_ok());
    for bad_slug in [
        "", "-a", ".a", "_a", "a b", "a/b", "../x", "a\\b", "あ", "a;rm",
    ] {
        assert!(
            validate_params("worker-resume", &json!({ "slug": bad_slug })).is_err(),
            "should reject {bad_slug}"
        );
    }
    assert!(validate_params("worker-resume", &json!({ "slug": "a".repeat(129) })).is_err());
    assert!(validate_params("supervisor-prompt", &json!({ "text": "a".repeat(16384) })).is_ok());
    assert!(validate_params("supervisor-prompt", &json!({ "text": "a".repeat(16385) })).is_err());
    assert!(validate_params("supervisor-prompt", &json!({ "text": "あ".repeat(5462) })).is_err());
    assert!(validate_params("supervisor-prompt", &json!({ "text": "   " })).is_err());
    assert!(validate_params("supervisor-prompt", &json!({ "text": "a\x00b" })).is_err());
    assert!(validate_params("supervisor-prompt", &json!({ "text": "a\x1b[31m" })).is_err());
    assert!(
        validate_params(
            "supervisor-prompt",
            &json!({ "text": "改行\nと\tタブは可" })
        )
        .is_ok()
    );

    assert!(
        validate_params(
            "worker-report",
            &json!({ "slug": "a", "status": "question", "message": "m" })
        )
        .is_ok()
    );
    for bad_status in ["", "ok", "DONE", "progress "] {
        assert!(
            validate_params(
                "worker-report",
                &json!({ "slug": "a", "status": bad_status, "message": "m" })
            )
            .is_err()
        );
    }
    assert!(validate_params("report", &json!({ "message": "m", "level": "fatal" })).is_err());
    assert!(validate_params("log-list", &json!({ "limit": 0 })).is_err());
    assert!(validate_params("log-list", &json!({ "limit": 301 })).is_err());
    assert!(validate_params("works-list", &json!({ "all": "yes" })).is_err());
    assert!(validate_params("works-list", &json!({ "extra": 1 })).is_err());
    assert!(validate_params("agents-list", &json!([1])).is_err());
    assert!(validate_params("no-such-op", &json!({})).is_err());
    assert!(validate_params("refresh", &Value::Null).is_ok());
    assert!(validate_params("supervisor-start", &json!({ "model": "claude-opus-4-1" })).is_ok());
    assert!(validate_params("supervisor-start", &json!({ "model": "a b" })).is_err());
    assert!(validate_params("supervisor-start", &json!({ "kind": "gemini" })).is_err());
    assert!(validate_params("work-doc", &json!({ "slug": "a", "name": "../a.md" })).is_err());
    assert!(
        validate_params(
            "work-agent-read",
            &json!({ "slug": "a", "paneId": "abcd", "lines": 201 })
        )
        .is_err()
    );
    assert_eq!(from_ui(&json!({ "fresh": "true" }))["fresh"], json!(true));
    assert_eq!(from_ui(&json!({ "fresh": "false" }))["fresh"], json!(false));
}

#[test]
fn fit_result_truncates_allowed_operations_and_rejects_others() {
    let text = "あ".repeat(200_000);
    let out = fit_result(
        "work-doc",
        json!({ "slug": "a", "name": "design.md", "text": text, "truncated": false, "size": 600_000 }),
        RESULT_MAX_BYTES,
    )
    .unwrap();
    assert!(serde_json::to_vec(&out).unwrap().len() <= RESULT_MAX_BYTES);
    assert_eq!(out["truncated"], true);
    assert!(out["text"].as_str().unwrap().len() > 1000);

    let log: Vec<Value> = (0..300)
        .map(|i| json!({ "at": "t", "from": "app", "kind": "event", "message": format!("{}{i}", "x".repeat(8000)) }))
        .collect();
    let l = fit_result("log-list", json!({ "log": log }), RESULT_MAX_BYTES).unwrap();
    assert!(serde_json::to_vec(&l).unwrap().len() <= RESULT_MAX_BYTES);
    assert_eq!(l["truncated"], true);
    assert!(l["log"][0]["message"].as_str().unwrap().ends_with('0'));

    let err = fit_result(
        "agents-list",
        json!({ "blob": "z".repeat(300_000) }),
        RESULT_MAX_BYTES,
    );
    assert!(err.is_err());
}

fn sample_model() -> Model {
    let worker = AgentView {
        execution: None,
        request_id: None,
        anchor_pane_id: None,
        task_status: None,
        operator_waiting: None,
        slug: Some("a".to_owned()),
        name: "aidev-w-1".to_owned(),
        kind: "claude".to_owned(),
        session_id: "11111111-1111-4111-8111-111111111111".to_owned(),
        pane_id: "pane-w".to_owned(),
        tab_id: "tab-1".to_owned(),
        workspace_id: "ws-1".to_owned(),
        model: String::new(),
        status: "working".to_owned(),
        recorded_status: "running".to_owned(),
        agent_state: Some("working".to_owned()),
        alive: true,
        resumable: false,
        session_pending: false,
        pending: Vec::new(),
        previous_sessions: 0,
        done_at: None,
        started_at: "2026-10-15T00:00:00Z".to_owned(),
        resumed_at: None,
        error: None,
        last_report: Some(None),
        link_errors: Some(Vec::new()),
    };
    let supervisor = AgentView {
        slug: None,
        name: "aidev-sup-1".to_owned(),
        status: "idle".to_owned(),
        agent_state: Some("idle".to_owned()),
        last_report: None,
        link_errors: None,
        ..worker.clone()
    };
    Model {
        project: "sample".to_owned(),
        root: "/proj/sample".to_owned(),
        available: true,
        cli: true,
        truncated: false,
        total: 1,
        current: Some("a".to_owned()),
        works: vec![WorkWithWorker {
            summary: WorkSummary {
                slug: "a".to_owned(),
                state: "active".to_owned(),
                current: "coding".to_owned(),
                next: "test".to_owned(),
                mode: "autonomous".to_owned(),
                profile: "full".to_owned(),
                ticket: String::new(),
                approved: Vec::new(),
                depends_on: Vec::new(),
                deps: "ok".to_owned(),
                tasks: TaskCounts { done: 1, total: 2 },
                is_current: true,
                broken: false,
            },
            worker: Some(worker.clone()),
        }],
        backlog: Vec::new(),
        supervisor: Some(supervisor),
        workers: vec![worker],
        settings: Settings::default(),
        kinds: AvailableKinds {
            operator: None,
            legacy: Some(false),
            unreadable: None,
            reason: None,
            available: vec!["claude".to_owned(), "codex".to_owned()],
            details: BTreeMap::new(),
        },
        log: vec![LogEntry {
            at: "2026-10-15T00:00:00Z".to_owned(),
            from: "worker".to_owned(),
            slug: Some("a".to_owned()),
            kind: "report".to_owned(),
            level: Some("question".to_owned()),
            message: "<img src=x onerror=alert(1)> ![x](https://evil.example/a.png)\n改行"
                .to_owned(),
        }],
        related: Vec::new(),
    }
}

#[test]
fn ui_rendering_escaping_chunking_and_safety() {
    let model = sample_model();
    let s = summarize(&model);
    assert_eq!(
        (
            s.supervisor.as_str(),
            s.active,
            s.working,
            s.blocked,
            s.questions
        ),
        ("idle", 1, 1, 0, 1)
    );
    let md = terminal_markdown(&model);
    assert!(md.starts_with("# aidev — sample"));
    assert!(!md.contains("\n改行"));
    assert!(md.contains("| ● a |"));
    assert!(!md.contains("<img"));
    assert!(!md.contains("](https:"));

    let band = band_html(&model);
    assert!(band.contains("監督: 待機"));
    let html = static_html(&model, "");
    assert!(!html.contains("<img src=x"));
    assert!(html.contains("&lt;img src=x"));
    assert_eq!(
        esc("<a href=\"x\">'&"),
        "&lt;a href=&quot;x&quot;&gt;&#39;&amp;"
    );

    let payload = ui_model(&model);
    assert_eq!(payload.works[0]["ws"], "working");
    assert!(payload.works[0].get("worker").is_none());

    let items: Vec<Value> = (0..200)
        .map(|i| json!({ "slug": format!("work-{i}"), "text": "あ".repeat(100) }))
        .collect();
    let parts = chunk_items(&items, 8000);
    assert!(parts.len() > 1);
    for p in &parts {
        assert!(serde_json::to_vec(p).unwrap().len() <= 8000);
    }
    assert_eq!(parts.iter().map(Vec::len).sum::<usize>(), 200);

    let text = "日本語\"引用\"\n\\".repeat(2000);
    let pieces = chunk_text(&text, 4000);
    assert!(pieces.len() > 1);
    assert_eq!(pieces.concat(), text);

    let app = app_html();
    assert!(!app.contains("innerHTML"));
    assert!(!app.contains("outerHTML"));
    assert!(!app.contains("document.write"));
    assert!(app.contains("soda.onMessage"));
    assert!(app.contains("監督を起動"));
}
