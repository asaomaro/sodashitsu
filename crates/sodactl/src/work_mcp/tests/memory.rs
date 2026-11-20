use super::*;
use sodashitsu_protocol::work_memory::{Action, TEXT_BYTES};

#[test]
fn memory_tool_parses_scoped_notes_and_keeps_rpc_ids_at_the_size_bound() {
    let version = "a".repeat(64);
    let payload = "\x1b".repeat(TEXT_BYTES);
    let observe_id = "memo-list";
    let request = |request_id, action, mut arguments: Value| {
        arguments["operation"] = json!("memory");
        arguments["action"] = json!(action);
        tool_call(request_id, "remote_work", arguments)
    };
    let frames = vec![
        initialize(json!("init"), PROTOCOL),
        notice("notifications/initialized"),
        request(1, "list", json!({})),
        request(2, "read", json!({"name":"handoff.md"})),
        request(3, "write", json!({"name":"empty.md", "content":""})),
        request(
            4,
            "write",
            json!({"name":"handoff.md", "content":payload, "version":version}),
        ),
        request(5, "read", json!({"name":"handoff.md", "path":"archive"})),
        request(
            6,
            "write",
            json!({"name":"handoff.md", "content":format!("{payload}a")}),
        ),
        request(
            7,
            "write",
            json!({"name":"handoff.md", "content":"*", "version":null}),
        ),
        request(
            8,
            "write",
            json!({"name":"handoff.md", "text":"internal field"}),
        ),
    ];
    let mut called = 0;
    let responses = tool_exchange(frames, |input| {
        let tool::Input::Memory(operation) = input else {
            panic!("expected a memory action");
        };
        called += 1;
        match operation {
            Action::List => assert_eq!(called, 1),
            Action::Read { name } => {
                assert_eq!(called, 2);
                assert_eq!(name.as_str(), "handoff.md");
            }
            Action::Write {
                name,
                text,
                expected_version: None,
            } => {
                assert_eq!(called, 3);
                assert_eq!(name.as_str(), "empty.md");
                assert!(text.as_str().is_empty());
            }
            Action::Write {
                name,
                text,
                expected_version: Some(expected),
            } => {
                assert_eq!(called, 4);
                assert_eq!(name.as_str(), "handoff.md");
                assert_eq!(text.as_str(), payload);
                assert_eq!(expected.as_str(), version);
            }
        }
        (json!({"status":observe_id}), false)
    });
    assert_eq!(called, 4);
    assert_eq!(responses.len(), 9);
    for (index, response) in responses[1..].iter().enumerate() {
        assert_eq!(response["id"], index + 1);
        assert_eq!(response["result"]["isError"], index >= 4);
        if index == 5 {
            assert_eq!(
                tool_value(response),
                json!({
                    "error":{"name":"ProjectMemoryError","message":"resource_limit"},
                })
            );
        } else if index >= 4 {
            assert_eq!(tool_value(response), json!({"error":"invalid_arguments"}));
        }
    }
}
