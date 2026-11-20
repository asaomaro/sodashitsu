use super::*;
use serde_json::json;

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
    let header = header(Engine::Claude, &session, bytes.as_bytes());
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
    let result = header(Engine::Codex, &session, bytes.as_bytes());
    assert_eq!(result.title, "質問");
    assert_eq!(result.cwd.as_deref(), Some("/work/codex"));

    let bytes = format!("{}\n{}\n{}", rows[0], rows[1], " ".repeat(HEADER_BYTES));
    let beyond_limit = format!("{bytes}\n{}", rows[2]);
    let result = header(Engine::Codex, &session, beyond_limit.as_bytes());
    assert_eq!(result.title, "12345678");
    assert_eq!(result.cwd.as_deref(), Some("/work/codex"));
}

#[test]
fn title_and_cwd_truncate_at_scalar_boundaries() {
    let session = SessionId::parse("short").unwrap();
    let text = format!("{}😀", "文".repeat(149));
    let path = format!("/{}🦀", "猫".repeat(4094));
    let row = json!({"cwd":path,"message":{"role":"user","content":text}});
    let result = header(Engine::Claude, &session, row.to_string().as_bytes());
    assert_eq!(result.title, "文".repeat(149));
    assert_eq!(result.cwd.unwrap(), format!("/{}", "猫".repeat(4094)));
    let empty = header(Engine::Claude, &session, b"");
    assert_eq!(empty.title, "short");
    assert!(empty.cwd.is_none());
}
