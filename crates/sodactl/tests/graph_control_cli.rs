use futures_util::{SinkExt, StreamExt};
use serde_json::{Value, json};
use std::{
    io::Read,
    process::{Command, Output, Stdio},
    time::{Duration, Instant},
};
use tokio::{net::TcpListener, time::timeout};
use tokio_tungstenite::{
    accept_hdr_async,
    tungstenite::{
        Message,
        handshake::server::{Request, Response},
    },
};

const A: &str = "22222222-2222-4222-8222-222222222222";
const B: &str = "33333333-3333-4333-8333-333333333333";
const APP: &str = "22222223-2222-4222-8222-222222222222";
const L: &str = "11111111-1111-4111-8111-111111111111";
const L2: &str = "11111112-1111-4111-8111-111111111111";
const NEW: &str = "aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa";
const WAIT: Duration = Duration::from_secs(5);

fn trigger() -> Value {
    json!({"kind":"trigger","on":"done","prompt":"次の結果を確認して、続きの作業をしてください。\n\n{output}","output_lines":80,"when_busy":"wait"})
}
fn link(id: &str, from: &str, to: &str, rule: Value) -> Value {
    json!({"id":id,"from":from,"to":to,"rule":rule,"limit":10,"paused":false,"used":0,"user_paused":false,"limit_reached":false})
}
fn state(links: Vec<Value>) -> Value {
    json!({"revision":7,"paused":false,"links":links})
}
fn projection() -> Value {
    json!({"workspaces":[{"workspace_id":"55555555-5555-4555-8555-555555555555","label":"w","group_id":null,"tabs":[{"tab_id":"66666666-6666-4666-8666-666666666666","label":"t","panes":[
        {"pane_id":A,"label":null,"kind":"terminal","run_id":null,"agent":null,"subagents":null},
        {"pane_id":B,"label":null,"kind":"terminal","run_id":null,"agent":null,"subagents":null},
        {"pane_id":APP,"label":null,"kind":"app","run_id":null,"agent":null,"subagents":null}
    ]}]}]})
}
#[derive(Clone)]
enum Reply {
    Apply,
    Reject(&'static str),
    Disconnect,
    Mismatch,
    WrongRevision,
    NoUpdate,
}
fn apply(before: &Value, op: &Value) -> Value {
    let mut next = before.clone();
    next["revision"] = json!(before["revision"].as_u64().unwrap() + 1);
    match op["op"].as_str().unwrap() {
        "add" => next["links"].as_array_mut().unwrap().push(json!({"id":NEW,"from":op["from"],"to":op["to"],"rule":op["rule"],"limit":op["limit"],"paused":false,"used":0,"user_paused":false,"limit_reached":false})),
        "edit" => { let l = next["links"].as_array_mut().unwrap().iter_mut().find(|l| l["id"] == op["id"]).unwrap(); l["rule"] = op["rule"].clone(); l["limit"] = op["limit"].clone(); l["limit_reached"] = json!(l["used"].as_u64().unwrap() >= l["limit"].as_u64().unwrap()); l["paused"] = json!(l["user_paused"].as_bool().unwrap() || l["limit_reached"].as_bool().unwrap()); },
        "remove" => next["links"].as_array_mut().unwrap().retain(|l| l["id"] != op["id"]),
        "pause_link" => { let l = next["links"].as_array_mut().unwrap().iter_mut().find(|l| l["id"] == op["id"]).unwrap(); if op["paused"] == false && (l["user_paused"] == true || l["limit_reached"] == true) && l["rule"]["kind"] != "supervise" { l["used"] = json!(0); l["limit_reached"] = json!(false); } l["user_paused"] = op["paused"].clone(); l["paused"] = json!(op["paused"].as_bool().unwrap() || l["limit_reached"].as_bool().unwrap()); },
        "pause_all" => next["paused"] = op["paused"].clone(),
        other => panic!("unexpected operation {other}"),
    }
    next
}
async fn run(args: Vec<String>, before: Value, response: Reply) -> (Output, Vec<Value>) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let origin = format!("http://{}", listener.local_addr().unwrap());
    let expected_origin = origin.clone();
    let peer = tokio::spawn(async move {
        let (tcp, _) = timeout(WAIT, listener.accept()).await.unwrap().unwrap();
        let mut ws = timeout(
            WAIT,
            accept_hdr_async(tcp, move |req: &Request, mut res: Response| {
                assert_eq!(req.uri().path(), "/api/v1/ws");
                assert_eq!(req.headers()["origin"], expected_origin);
                assert_eq!(
                    req.headers()["cookie"],
                    format!("soda_rust_session={}", "A".repeat(43))
                );
                assert_eq!(
                    req.headers()["sec-websocket-protocol"],
                    sodashitsu_management_client::PROTOCOL
                );
                res.headers_mut().insert(
                    "sec-websocket-protocol",
                    sodashitsu_management_client::PROTOCOL.parse().unwrap(),
                );
                Ok(res)
            }),
        )
        .await
        .unwrap()
        .unwrap();
        ws.send(Message::Text(
            json!({"event":"welcome","connection_id":L})
                .to_string()
                .into(),
        ))
        .await
        .unwrap();
        let mut updates = Vec::new();
        loop {
            let Some(Ok(message)) = timeout(WAIT, ws.next())
                .await
                .expect("client must finish without retry")
            else {
                break;
            };
            if message.is_close() {
                break;
            }
            let request: Value = serde_json::from_str(&message.into_text().unwrap()).unwrap();
            let id = request["id"].clone();
            let result = match request["method"].as_str().unwrap() {
                "graph_links_get" => {
                    assert!(request["params"].is_null());
                    json!({"id":id,"result":before})
                }
                "graph_read" => {
                    assert!(request["params"].is_null());
                    json!({"id":id,"result":projection()})
                }
                "graph_links_update" => {
                    assert!(!matches!(response, Reply::NoUpdate), "unexpected update");
                    let params = &request["params"];
                    assert_eq!(params["base_revision"], before["revision"]);
                    let ops = params["operations"].as_array().unwrap();
                    assert_eq!(ops.len(), 1);
                    updates.push(ops[0].clone());
                    assert_eq!(updates.len(), 1, "update automatically retried");
                    match response {
                        Reply::Disconnect => break,
                        Reply::Reject(code) => json!({"id":id,"error":{"code":code}}),
                        Reply::Mismatch => {
                            let mut next = apply(&before, &ops[0]);
                            next["links"][0]["paused"] = json!(false);
                            json!({"id":id,"result":next})
                        }
                        Reply::WrongRevision => {
                            let mut next = apply(&before, &ops[0]);
                            next["revision"] = json!(99);
                            json!({"id":id,"result":next})
                        }
                        Reply::Apply => json!({"id":id,"result":apply(&before, &ops[0])}),
                        Reply::NoUpdate => unreachable!(),
                    }
                }
                other => panic!("unexpected method {other}"),
            };
            ws.send(Message::Text(result.to_string().into()))
                .await
                .unwrap();
        }
        updates
    });
    let child = tokio::task::spawn_blocking(move || {
        let mut command = Command::new(env!("CARGO_BIN_EXE_sodactl"));
        command
            .env_clear()
            .env("SODA_SESSION", "A".repeat(43))
            .args(args)
            .args(["--url", &origin])
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        let mut child = command.spawn().unwrap();
        let mut stdout = child.stdout.take().unwrap();
        let mut stderr = child.stderr.take().unwrap();
        let read_stdout = std::thread::spawn(move || {
            let mut bytes = Vec::new();
            stdout.read_to_end(&mut bytes).unwrap();
            bytes
        });
        let read_stderr = std::thread::spawn(move || {
            let mut bytes = Vec::new();
            stderr.read_to_end(&mut bytes).unwrap();
            bytes
        });
        let deadline = Instant::now() + WAIT;
        loop {
            if child.try_wait().unwrap().is_some() {
                break;
            }
            if Instant::now() >= deadline {
                let _ = child.kill();
                panic!("CLI timed out");
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        let status = child.wait().unwrap();
        Output {
            status,
            stdout: read_stdout.join().unwrap(),
            stderr: read_stderr.join().unwrap(),
        }
    });
    let out = timeout(WAIT + Duration::from_secs(2), child)
        .await
        .unwrap()
        .unwrap();
    let updates = timeout(WAIT + Duration::from_secs(2), peer)
        .await
        .unwrap()
        .unwrap();
    (out, updates)
}
fn argv(args: &[&str]) -> Vec<String> {
    args.iter().map(|s| s.to_string()).collect()
}
fn observed(out: &Output) -> Value {
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(out.stderr.is_empty());
    let value: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(value["phase"], "observed");
    value["result"].clone()
}
fn failed(out: &Output, exit: i32, phase: &str, code: &str) {
    assert_eq!(out.status.code(), Some(exit));
    assert!(out.stdout.is_empty());
    assert_eq!(
        serde_json::from_slice::<Value>(&out.stderr).unwrap(),
        json!({"phase":phase,"code":code})
    );
}

#[tokio::test]
async fn seven_operations_and_three_kinds_preserve_settings() {
    for (kind, expected) in [
        ("trigger", trigger()),
        ("supervise", json!({"kind":"supervise"})),
        (
            "approval",
            json!({"kind":"approval","mode":"notify","output_lines":40}),
        ),
    ] {
        let (out, ops) = run(
            argv(&["graph", "link", "add", A, B, "--kind", kind]),
            state(vec![]),
            Reply::Apply,
        )
        .await;
        let result = observed(&out);
        assert_eq!(ops[0]["rule"], expected);
        assert_eq!(ops[0]["limit"], 10);
        assert_eq!(result["links"][0]["id"], NEW);
    }
    let (out, ops) = run(
        argv(&["graph", "link", "add", A, B]),
        state(vec![]),
        Reply::Apply,
    )
    .await;
    observed(&out);
    assert_eq!(ops[0]["rule"], trigger());
    let original = state(vec![link(L, A, B, trigger())]);
    let (out, ops) = run(
        argv(&[
            "graph", "link", "set", "1111", "--on", "blocked", "--limit", "3",
        ]),
        original.clone(),
        Reply::Apply,
    )
    .await;
    let result = observed(&out);
    let mut expected = trigger();
    expected["on"] = json!("blocked");
    assert_eq!(ops[0]["rule"], expected);
    assert_eq!(result["links"][0]["limit"], 3);
    for (args, expected_op, expected_paused) in [
        (vec!["graph", "link", "pause", L], "pause_link", Some(true)),
        (
            vec!["graph", "link", "resume", L],
            "pause_link",
            Some(false),
        ),
        (vec!["graph", "pause"], "pause_all", Some(true)),
        (vec!["graph", "resume"], "pause_all", Some(false)),
        (vec!["graph", "link", "rm", L], "remove", None),
    ] {
        let (out, ops) = run(argv(&args), original.clone(), Reply::Apply).await;
        observed(&out);
        assert_eq!(ops[0]["op"], expected_op);
        if let Some(paused) = expected_paused {
            assert_eq!(ops[0]["paused"], paused);
        }
    }
}

#[tokio::test]
async fn ambiguous_missing_and_incompatible_targets_are_not_updated() {
    let before = state(vec![
        link(L, A, B, trigger()),
        link(L2, B, A, json!({"kind":"supervise"})),
    ]);
    for (args, code) in [
        (vec!["graph", "link", "rm", "1111"], "target_ambiguous"),
        (vec!["graph", "link", "rm", "9999"], "target_not_found"),
        (
            vec!["graph", "link", "set", L, "--mode", "notify"],
            "invalid_arguments",
        ),
        (
            vec!["graph", "link", "add", "2222", B, "--kind", "trigger"],
            "target_ambiguous",
        ),
        (
            vec!["graph", "link", "add", APP, B, "--kind", "trigger"],
            "target_not_found",
        ),
    ] {
        let (out, updates) = run(argv(&args), before.clone(), Reply::NoUpdate).await;
        failed(&out, 2, "not_sent", code);
        assert!(updates.is_empty());
    }
}

#[tokio::test]
async fn rejected_disconnected_and_wrong_results_are_distinguished() {
    let before = state(vec![link(L, A, B, trigger())]);
    for (reply, exit, phase, code) in [
        (
            Reply::Reject("revision_conflict"),
            1,
            "rejected",
            "revision_conflict",
        ),
        (
            Reply::Reject("authentication_required"),
            3,
            "rejected",
            "auth_rejected",
        ),
        (
            Reply::Reject("invalid_request"),
            1,
            "rejected",
            "invalid_request",
        ),
        (Reply::Disconnect, 1, "unobserved", "outcome_unknown"),
        (Reply::Mismatch, 1, "unobserved", "outcome_unknown"),
        (Reply::WrongRevision, 1, "unobserved", "outcome_unknown"),
    ] {
        let (out, updates) = run(argv(&["graph", "link", "pause", L]), before.clone(), reply).await;
        failed(&out, exit, phase, code);
        assert_eq!(updates.len(), 1);
    }
}

#[tokio::test]
async fn large_prompt_and_many_reply_nodes_fit_update_method_limits() {
    // Each rule contributes several JSON nodes: 100 valid distinct links exceed 512 nodes.
    let links = (0..100)
        .map(|i| {
            let id = format!("{:08x}-0000-4000-8000-000000000001", i + 1000);
            let from = format!("{:08x}-0000-4000-8000-000000000002", i + 1000);
            let to = format!("{:08x}-0000-4000-8000-000000000003", i + 1000);
            link(&id, &from, &to, json!({"kind":"supervise"}))
        })
        .collect();
    let prompt = "x".repeat(8192);
    let args = vec![
        "graph".into(),
        "link".into(),
        "add".into(),
        A.into(),
        B.into(),
        "--kind".into(),
        "trigger".into(),
        "--prompt".into(),
        prompt.clone(),
    ];
    let (out, ops) = run(args, state(links), Reply::Apply).await;
    let result = observed(&out);
    assert_eq!(ops[0]["rule"]["prompt"], prompt);
    assert_eq!(result["links"].as_array().unwrap().len(), 101);
}
