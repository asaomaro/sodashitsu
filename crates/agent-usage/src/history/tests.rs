use super::*;
use serde_json::json;
use sodashitsu_protocol::agent_report::Engine;

#[test]
fn claude_uses_the_first_displayable_user_message_and_recorded_project() {
    let session = SessionId::parse("session-1").unwrap();
    let rows = [
        json!({"cwd":"/work/test","message":{"role":"user","content":[{"type":"tool_result","content":"省略"}]}}),
        json!({"isMeta":true,"message":{"role":"user","content":"メタ"}}),
        json!({"message":{"role":"assistant","content":"応答"}}),
        json!({"message":{"role":"user","content":"動画を作る\t\n 次の工程"}}),
        json!({"cwd":"/alternate","message":{"role":"user","content":"検索対象外文"}}),
    ];
    let bytes = rows.map(|line| line.to_string()).join("\n");
    let header = header(Engine::Claude.into(), &session, bytes.as_bytes());
    assert_eq!(header.title, "動画を作る 次の工程");
    assert_eq!(header.cwd.as_deref(), Some("/work/test"));
}

#[test]
fn codex_extracts_the_header_cwd_without_treating_generated_input_as_a_title() {
    let session = SessionId::parse("12345678-session").unwrap();
    let rows = [
        json!({"type":"session_meta","payload":{"cwd":"/work/codex","id":session.as_str()}}),
        json!({"type":"response_item","payload":{"role":"user","content":[{"type":"input_text","text":"<environment_context>generated</environment_context>"}]}}),
        json!({"type":"response_item","payload":{"role":"user","content":[{"type":"input_text","text":"質問"}]}}),
    ];
    let bytes = rows.clone().map(|line| line.to_string()).join("\n");
    let result = header(Engine::Codex.into(), &session, bytes.as_bytes());
    assert_eq!(result.title, "質問");
    assert_eq!(result.cwd.as_deref(), Some("/work/codex"));

    let bytes = format!("{}\n{}\n{}", rows[0], rows[1], " ".repeat(HEADER_BYTES));
    let beyond_limit = format!("{bytes}\n{}", rows[2]);
    let result = header(Engine::Codex.into(), &session, beyond_limit.as_bytes());
    assert_eq!(result.title, "12345678");
    assert_eq!(result.cwd.as_deref(), Some("/work/codex"));
}

#[test]
fn title_and_cwd_truncate_at_scalar_boundaries() {
    let session = SessionId::parse("short").unwrap();
    let text = format!("{}😀", "文".repeat(149));
    let path = format!("/{}🦀", "猫".repeat(4094));
    let row = json!({"cwd":path,"message":{"role":"user","content":text}});
    let result = header(Engine::Claude.into(), &session, row.to_string().as_bytes());
    assert_eq!(result.title, "文".repeat(149));
    assert_eq!(result.cwd.unwrap(), format!("/{}", "猫".repeat(4094)));
    let empty = header(Engine::Claude.into(), &session, b"");
    assert_eq!(empty.title, "short");
    assert!(empty.cwd.is_none());
}

#[test]
fn copilot_title_uses_parent_message_and_no_invented_nested_cwd() {
    let session = SessionId::parse("f273b50f-f048-4947-81e0-68c86d4f239d").unwrap();
    let rows = [
        json!({"type":"session.start","data":{"sessionId":session.as_str(),"context":{"cwd":"/ignored"}}}),
        json!({"type":"user.message","data":{"content":"child","parentToolCallId":"tool"}}),
        json!({"type":"user.message","parentToolCallId":"tool","data":{"content":"child2"}}),
        json!({"type":"user.message","data":{"content":"real   title"}}),
    ];
    let result = header(
        ReportedEngine::Copilot,
        &session,
        rows.map(|v| v.to_string()).join("\n").as_bytes(),
    );
    assert_eq!(result.title, "real title");
    assert_eq!(result.cwd, None);
}

#[test]
fn agy_title_and_cwd_use_raw_provider_rows() {
    let id = SessionId::parse("11111111-1111-4111-8111-111111111111").unwrap();
    let row = json!({"type":"USER_INPUT","created_at":"2026-10-15T12:00:00Z","content":"依頼  次","cwd":"/fixture"});
    let result = header(ReportedEngine::Agy, &id, row.to_string().as_bytes());
    assert_eq!(result.title, "依頼 次");
    assert_eq!(result.cwd.as_deref(), Some("/fixture"));
}

#[test]
fn muse_cwd_only_uses_matching_current_metadata() {
    let id = ReportedEngine::Muse
        .parse_session("01991b28-c400-7000-8000-000000000001")
        .unwrap();
    let mut row = json!({"schema_version":1,"payload_schema_version":1,"stream":{"kind":"session","id":id.as_str()},"payload_type":"runtime.session.metadata","payload":{"kind":"metadata","record":{"workspace_root":"/fixture"}}});
    let valid = row.to_string();
    row["stream"]["id"] = json!("01991b28-c400-7000-8000-000000000002");
    row["payload"]["record"]["workspace_root"] = json!("/wrong-session");
    let wrong = row.to_string();
    row["stream"]["id"] = json!(id.as_str());
    row["payload_schema_version"] = json!(2);
    let unknown = row.to_string();
    let generic = json!({"schema_version":1,"payload_schema_version":1,"stream":{"kind":"session","id":id.as_str()},"cwd":"/legacy","type":"session_meta","payload":{"cwd":"/legacy-nested"}}).to_string();
    let prefix = format!("{wrong}\n{unknown}\n{generic}\n{valid}\n");
    assert_eq!(
        header(ReportedEngine::Muse, &id, prefix.as_bytes())
            .cwd
            .as_deref(),
        Some("/fixture")
    );
    let prefix = format!("{wrong}\n{unknown}\n{generic}\n");
    assert_eq!(
        header(ReportedEngine::Muse, &id, prefix.as_bytes()).cwd,
        None
    );
}
