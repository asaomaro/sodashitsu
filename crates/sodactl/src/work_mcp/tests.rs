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
    serve(input, &mut out).unwrap();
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
