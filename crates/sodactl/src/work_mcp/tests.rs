use super::*;

fn initialize(id: Value, revision: &str) -> Value {
    json!({
        "jsonrpc":"2.0","id":id,"method":"initialize",
        "params":{"protocolVersion":revision,"capabilities":{},"clientInfo":{"name":"fixture","version":"1"}},
    })
}

fn request(id: Value, method: &str) -> Value {
    json!({"jsonrpc":"2.0","id":id,"method":method})
}

fn notice(method: &str) -> Value {
    json!({"jsonrpc":"2.0","method":method})
}

fn responses(input: &[u8]) -> Vec<Value> {
    let mut out = Vec::new();
    serve(input, &mut out, |_| panic!("unexpected tool call")).unwrap();
    assert!(out.is_empty() || out.ends_with(b"\n"));
    String::from_utf8(out)
        .unwrap()
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect()
}

fn exchange(messages: Vec<Value>) -> Vec<Value> {
    let lines = messages
        .into_iter()
        .map(|message| message.to_string() + "\n")
        .collect::<String>();
    responses(lines.as_bytes())
}

#[test]
fn stdio_negotiates_and_preserves_frame_ids() {
    let replies = exchange(vec![
        request(json!("first"), "ping"),
        initialize(json!("init"), "future-client-revision"),
        request(json!(2), "tools/list"),
        notice("notifications/initialized"),
        notice("notifications/cancelled"),
        request(json!(3), "tools/list"),
        request(json!(-4), "missing/method"),
        initialize(json!("duplicate"), PROTOCOL),
    ]);
    assert_eq!(replies.len(), 6);
    assert_eq!(
        replies[0],
        json!({"jsonrpc":"2.0","id":"first","result":{}})
    );
    assert_eq!(replies[1]["id"], "init");
    assert_eq!(replies[1]["result"]["protocolVersion"], PROTOCOL);
    assert_eq!(replies[1]["result"]["capabilities"], json!({"tools":{}}));
    assert_eq!(
        replies[1]["result"]["serverInfo"]["name"],
        "sodashitsu-remote-work"
    );
    assert_eq!(replies[2]["id"], 2);
    assert_eq!(replies[2]["error"]["code"], -32000);
    assert_eq!(replies[3]["id"], 3);
    assert!(replies[3]["result"]["tools"].is_array());
    assert_eq!(replies[4]["id"], -4);
    assert_eq!(replies[4]["error"]["code"], -32601);
    assert_eq!(replies[5]["error"]["code"], -32600);
}

#[test]
fn malformed_frames_are_bounded_and_cannot_turn_into_requests() {
    let mut input = vec![b' '; INPUT_BYTES + 1];
    input.push(b'\n');
    input.extend_from_slice(b"\xff\n");
    input.extend_from_slice(b"{\"jsonrpc\":\"2.0\",\"id\":1,\"id\":2,\"method\":\"ping\"}\n");
    input.extend_from_slice(b"{\"jsonrpc\":\"2.0\",\"id\":9007199254740992,\"method\":\"ping\"}\n");
    input.extend_from_slice(b"{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"ping\",\"params\":2}\n");
    input.extend_from_slice(b"{\"jsonrpc\":\"2.0\",\"id\":\"good\",\"method\":\"ping\"}\n");
    input.extend_from_slice(b"{\"jsonrpc\":\"2.0\",\"id\":\"partial\",\"method\":\"ping\"}");
    let replies = responses(&input);
    assert_eq!(replies.len(), 6);
    for (reply, expected) in replies[..5]
        .iter()
        .zip([-32700, -32700, -32700, -32600, -32602])
    {
        assert_eq!(reply["error"]["code"], expected);
    }
    assert!(replies[..4].iter().all(|reply| reply["id"].is_null()));
    assert_eq!(replies[4]["id"], 1);
    assert_eq!(replies[5], json!({"jsonrpc":"2.0","id":"good","result":{}}));
}

#[test]
fn structural_limits_and_utf8_id_bytes_hold_across_frames() {
    let mut deep = json!({});
    for _ in 0..=LIMITS.max_depth {
        deep = json!({"child":deep});
    }
    let many = vec![0; LIMITS.max_nodes + 1];
    let mut deep_request = request(json!(1), "ping");
    deep_request["params"] = json!({"_meta":deep});
    let mut large_request = request(json!(2), "ping");
    large_request["params"] = json!({"_meta":{"list":many}});
    let valid_id = format!("{}ab", "日".repeat(42));
    assert_eq!(valid_id.len(), 128);
    let replies = exchange(vec![
        deep_request,
        large_request,
        request(json!(format!("{valid_id}c")), "ping"),
        request(json!(valid_id), "ping"),
    ]);
    assert_eq!(replies.len(), 4);
    for (reply, expected) in replies[..3].iter().zip([-32700, -32700, -32600]) {
        assert_eq!(reply["error"]["code"], expected);
        assert!(reply["id"].is_null());
    }
    assert_eq!(
        replies[3],
        json!({"jsonrpc":"2.0","id":valid_id,"result":{}})
    );
}

const EXEC_ID: &str = "10000000-0000-4000-8000-000000000001";

fn tool_call(id: i64, name: &str, arguments: Value) -> Value {
    json!({
        "jsonrpc":"2.0","id":id,"method":"tools/call",
        "params":{"name":name,"arguments":arguments},
    })
}

fn tool_exchange(
    messages: Vec<Value>,
    handler: impl FnMut(wire::Request) -> (Value, bool),
) -> Vec<Value> {
    let input = messages
        .into_iter()
        .map(|message| message.to_string() + "\n")
        .collect::<String>();
    let mut out = Vec::new();
    serve(input.as_bytes(), &mut out, handler).unwrap();
    let text = String::from_utf8(out).unwrap();
    assert!(text.ends_with('\n'));
    text.lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect()
}

fn tool_value(reply: &Value) -> Value {
    assert_eq!(reply["result"]["content"][0]["type"], "text");
    serde_json::from_str(reply["result"]["content"][0]["text"].as_str().unwrap()).unwrap()
}

#[test]
fn only_initialized_explicit_tool_calls_can_start_or_cancel() {
    let start = json!({
        "operation":"exec","action":"start","exec_id":EXEC_ID,
        "command":"printf remote","cwd":"test dir","timeout_ms":900,
    });
    let mut invalid = start.clone();
    invalid["machine_id"] = json!("substitute target");
    let mut invalid_path = start.clone();
    invalid_path["cwd"] = json!("../other");
    let mut invalid_id = start.clone();
    invalid_id["exec_id"] = json!("00000000-0000-0000-0000-000000000000");
    let mut invalid_deadline = start.clone();
    invalid_deadline["timeout_ms"] = json!(300_001);
    let id_only = |action| json!({"operation":"exec","action":action,"exec_id":EXEC_ID});

    let mut kinds = Vec::new();
    let replies = tool_exchange(
        vec![
            tool_call(1, "remote_work", start.clone()),
            initialize(json!(2), PROTOCOL),
            notice("notifications/initialized"),
            request(json!(3), "tools/list"),
            tool_call(4, "elsewhere", start.clone()),
            tool_call(5, "remote_work", invalid),
            tool_call(6, "remote_work", invalid_id),
            tool_call(7, "remote_work", invalid_path),
            tool_call(8, "remote_work", invalid_deadline),
            tool_call(9, "remote_work", start),
            json!({"jsonrpc":"2.0","method":"notifications/cancelled","params":{"requestId":9}}),
            tool_call(10, "remote_work", id_only("status")),
            tool_call(11, "remote_work", id_only("cancel")),
        ],
        |command| {
            assert_eq!(command.exec_id.to_string(), EXEC_ID);
            assert!(command.expected_input.is_none());
            let kind = command.operation.kind();
            if let wire::Operation::Start {
                command,
                directory,
                timeout,
            } = command.operation
            {
                assert_eq!(command.as_str(), "printf remote");
                assert_eq!(directory.as_str(), "test dir");
                assert_eq!(timeout.duration().as_millis(), 900);
            }
            kinds.push(kind);
            let result = if kind == wire::Kind::Start {
                "outcome_unknown"
            } else {
                "accepted"
            };
            (
                json!({"exec_id":EXEC_ID,"result":{"status":result}}),
                kind == wire::Kind::Start,
            )
        },
    );
    assert_eq!(
        kinds,
        [wire::Kind::Start, wire::Kind::Status, wire::Kind::Cancel]
    );
    assert_eq!(replies.len(), 11);
    assert_eq!(replies[0]["error"]["code"], -32000);
    assert_eq!(replies[2]["result"]["tools"][0]["name"], "remote_work");
    assert_eq!(replies[3]["error"]["code"], -32602);
    for reply in &replies[4..8] {
        assert_eq!(reply["result"]["isError"], true);
        assert_eq!(tool_value(reply), json!({"error":"invalid_arguments"}));
    }
    assert_eq!(replies[8]["id"], 9);
    assert_eq!(replies[8]["result"]["isError"], true);
    assert_eq!(
        tool_value(&replies[8]),
        json!({"exec_id":EXEC_ID,"result":{"status":"outcome_unknown"}})
    );
    assert_eq!(replies[10]["id"], 11);
    assert_eq!(replies[10]["result"]["isError"], false);
}

#[test]
fn largest_tool_output_can_be_wrapped_in_one_json_rpc_frame() {
    use sodashitsu_protocol::project_exec::{OUTPUT_BYTES, Output};
    let state = wire::State::Exited {
        code: 0,
        output: Output {
            stdout: "\0".repeat(OUTPUT_BYTES),
            stderr: "\0".repeat(OUTPUT_BYTES),
            stdout_truncated: true,
            stderr_truncated: false,
        },
    };
    let expected = state.to_value().unwrap();
    let replies = tool_exchange(
        vec![
            initialize(json!(1), PROTOCOL),
            notice("notifications/initialized"),
            tool_call(
                2,
                "remote_work",
                json!({"operation":"exec","action":"status","exec_id":EXEC_ID}),
            ),
        ],
        |_| (json!({"exec_id":EXEC_ID,"result":expected}), false),
    );
    assert_eq!(replies.len(), 2);
    assert_eq!(
        tool_value(&replies[1]),
        json!({"exec_id":EXEC_ID,"result":expected})
    );
}

#[test]
fn malformed_envelope_preserves_only_a_readable_id_and_does_not_dispatch() {
    let mut extra = tool_call(
        42,
        "remote_work",
        json!({"operation":"exec","action":"cancel","exec_id":EXEC_ID}),
    );
    extra["unsupported"] = json!(true);
    let replies = tool_exchange(
        vec![
            initialize(json!("init"), PROTOCOL),
            notice("notifications/initialized"),
            json!({"jsonrpc":"2.0","id":"bad-method","method":42}),
            extra,
            json!({"jsonrpc":"2.0","id":true,"method":"ping"}),
            request(json!("next"), "ping"),
        ],
        |_| panic!("invalid envelope called the execution transport"),
    );
    for (reply, id) in replies[1..4]
        .iter()
        .zip([json!("bad-method"), json!(42), Value::Null])
    {
        assert_eq!(reply["id"], id);
        assert_eq!(reply["error"]["code"], -32600);
    }
    assert_eq!(replies[4], json!({"jsonrpc":"2.0","id":"next","result":{}}));
}
