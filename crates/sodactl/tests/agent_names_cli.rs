use futures_util::{SinkExt, StreamExt};
use serde_json::{Value, json};
use std::{
    process::{Command, Output, Stdio},
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    },
    time::{Duration, SystemTime, UNIX_EPOCH},
};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::{TcpListener, TcpStream},
    time::timeout,
};
use tokio_tungstenite::{
    accept_hdr_async,
    tungstenite::{
        Message,
        handshake::server::{Request, Response},
    },
};

const W: &str = "55555555-5555-4555-8555-555555555555";
const T: &str = "66666666-6666-4666-8666-666666666666";
const P: &str = "22222222-2222-4222-8222-222222222222";
const R: &str = "33333333-3333-4333-8333-333333333333";
const A: &str = "77777777-7777-4777-8777-777777777777";
const B: &str = "88888888-8888-4888-8888-888888888888";
fn target() -> Value {
    json!({"workspace_id":W,"pane_id":P,"run_id":R,"agent_id":A})
}
fn projection() -> Value {
    json!({"workspaces":[{"workspace_id":W,"label":"w","group_id":null,"tabs":[{"tab_id":T,"label":"t","panes":[{"pane_id":P,"label":null,"kind":"terminal","run_id":R,"agent":null,"subagents":null}]}]}]})
}
#[derive(Clone, Copy)]
enum Scenario {
    Changed,
    Clear,
    Idempotent,
    WrongName,
    WrongTarget,
    Lost,
    Conflict,
    Timeout,
    NameRace,
    NameOk,
    NameMissing,
}
async fn websocket(tcp: TcpStream, origin: String, scenario: Scenario, sent: Arc<AtomicUsize>) {
    let mut socket = accept_hdr_async(tcp, move |req: &Request, mut res: Response| {
        assert_eq!(req.headers()["origin"], origin);
        assert_eq!(
            req.headers()["cookie"],
            format!("soda_rust_session={}", "A".repeat(43))
        );
        res.headers_mut().insert(
            "sec-websocket-protocol",
            sodashitsu_management_client::PROTOCOL.parse().unwrap(),
        );
        Ok(res)
    })
    .await
    .unwrap();
    socket
        .send(Message::Text(
            json!({"event":"welcome","connection_id":B})
                .to_string()
                .into(),
        ))
        .await
        .unwrap();
    while let Some(Ok(message)) = socket.next().await {
        if message.is_close() {
            break;
        }
        let request: Value = serde_json::from_str(&message.into_text().unwrap()).unwrap();
        let method = request["method"].as_str().unwrap();
        let result = match method {
            "graph_read" => projection(),
            "agent_name_resolve" => {
                assert_eq!(request["params"], json!({"name":"worker"}));
                if matches!(scenario, Scenario::NameMissing) {
                    socket
                        .send(Message::Text(
                            json!({"id":request["id"],"error":{"code":"agent_name_not_found"}})
                                .to_string()
                                .into(),
                        ))
                        .await
                        .unwrap();
                    continue;
                }
                json!({"target":target(),"name":"worker"})
            }
            "agent_name_set" => {
                let name = if matches!(scenario, Scenario::Clear) {
                    Value::Null
                } else {
                    json!("renamed")
                };
                assert_eq!(
                    request["params"],
                    json!({"workspace_id":W,"pane_id":P,"run_id":R,"agent_id":A,"name":name})
                );
                sent.fetch_add(1, Ordering::SeqCst);
                if matches!(scenario, Scenario::Lost) {
                    break;
                }
                if matches!(scenario, Scenario::Timeout) {
                    tokio::time::sleep(Duration::from_secs(12)).await;
                    break;
                }
                if matches!(scenario, Scenario::Conflict) {
                    socket
                        .send(Message::Text(
                            json!({"id":request["id"],"error":{"code":"agent_name_conflict"}})
                                .to_string()
                                .into(),
                        ))
                        .await
                        .unwrap();
                    continue;
                }
                let mut receipt = json!({"target":target(),"name":name,"changed":!matches!(scenario, Scenario::Idempotent)});
                if matches!(scenario, Scenario::WrongName) {
                    receipt["name"] = json!("other");
                }
                if matches!(scenario, Scenario::WrongTarget) {
                    receipt["target"]["agent_id"] = json!(B);
                }
                receipt
            }
            _ => panic!("unexpected method {method}"),
        };
        socket
            .send(Message::Text(
                json!({"id":request["id"],"result":result})
                    .to_string()
                    .into(),
            ))
            .await
            .unwrap();
    }
}
async fn observation(mut tcp: TcpStream, scenario: Scenario) {
    let mut raw = Vec::new();
    let mut buffer = [0; 4096];
    loop {
        let n = tcp.read(&mut buffer).await.unwrap();
        if n == 0 {
            return;
        }
        raw.extend_from_slice(&buffer[..n]);
        if raw.windows(4).any(|x| x == b"\r\n\r\n") {
            break;
        }
    }
    let end = raw.windows(4).position(|x| x == b"\r\n\r\n").unwrap() + 4;
    let head = String::from_utf8_lossy(&raw[..end]).into_owned();
    assert!(head.starts_with("POST /api/v1/agents/observe "), "{head}");
    assert!(
        head.to_ascii_lowercase().contains(
            &format!("cookie: soda_rust_session={}", "A".repeat(43)).to_ascii_lowercase()
        )
    );
    let length = head
        .lines()
        .find_map(|line| {
            let (key, value) = line.split_once(':')?;
            key.eq_ignore_ascii_case("content-length")
                .then(|| value.trim().parse::<usize>().unwrap())
        })
        .unwrap_or(0);
    while raw.len() < end + length {
        let n = tcp.read(&mut buffer).await.unwrap();
        if n == 0 {
            return;
        }
        raw.extend_from_slice(&buffer[..n]);
    }
    assert_eq!(
        serde_json::from_slice::<Value>(&raw[end..end + length]).unwrap(),
        json!({"workspace_id":W,"pane_id":P,"run_id":R})
    );
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_millis() as u64;
    let id = if matches!(scenario, Scenario::NameRace) {
        B
    } else {
        A
    };
    let body = json!({"version":1,"workspace_id":W,"pane_id":P,"run_id":R,"observed_at":now,"expires_at":now+5000,"status":"observed","agent":{"id":id,"kind":"codex","state":"idle","evidence":"screen_idle"}}).to_string();
    let response = format!(
        "HTTP/1.1 200 OK\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}",
        body.len()
    );
    tcp.write_all(response.as_bytes()).await.unwrap();
}
async fn run(scenario: Scenario, selector: &str, clear: bool) -> (Output, usize) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let origin = format!("http://{}", listener.local_addr().unwrap());
    let sent = Arc::new(AtomicUsize::new(0));
    let server_sent = sent.clone();
    let server_origin = origin.clone();
    let server = tokio::spawn(async move {
        loop {
            let (tcp, _) = listener.accept().await.unwrap();
            let origin = server_origin.clone();
            let sent = server_sent.clone();
            tokio::spawn(async move {
                let mut peek = [0; 1024];
                let n = tcp.peek(&mut peek).await.unwrap();
                if String::from_utf8_lossy(&peek[..n]).starts_with("GET /api/v1/ws ") {
                    websocket(tcp, origin, scenario, sent).await;
                } else {
                    observation(tcp, scenario).await;
                }
            });
        }
    });
    let selector = selector.to_owned();
    let child = tokio::task::spawn_blocking(move || {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_sodactl"));
        cmd.env_clear()
            .env("SODA_SESSION", "A".repeat(43))
            .args(["agent", "rename", &selector]);
        if clear {
            cmd.arg("--clear");
        } else {
            cmd.args(["--name", "renamed"]);
        }
        cmd.args(["--url", &origin])
            .stdin(Stdio::null())
            .output()
            .unwrap()
    });
    let out = timeout(Duration::from_secs(16), child)
        .await
        .expect("CLI timed out")
        .unwrap();
    server.abort();
    (out, sent.load(Ordering::SeqCst))
}
fn success(out: &Output) -> Value {
    assert_eq!(
        out.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(out.stderr.is_empty());
    assert_eq!(out.stdout.iter().filter(|&&b| b == b'\n').count(), 1);
    serde_json::from_slice(&out.stdout).unwrap()
}
fn failure(out: &Output, name: &str) {
    assert_eq!(
        out.status.code(),
        Some(1),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(out.stdout.is_empty());
    let body: Value = serde_json::from_slice(&out.stderr).unwrap();
    assert_eq!(body["error"]["name"], name);
}
#[tokio::test]
async fn agent_names_cli_set_clear_and_idempotent() {
    for (scenario, selector, clear, name, changed) in [
        (Scenario::Changed, P, false, json!("renamed"), true),
        (Scenario::Clear, P, true, Value::Null, true),
        (Scenario::Idempotent, P, false, json!("renamed"), false),
        (Scenario::NameOk, "@worker", false, json!("renamed"), true),
    ] {
        let (out, count) = run(scenario, selector, clear).await;
        assert_eq!(count, 1);
        assert_eq!(
            success(&out),
            json!({"target":target(),"name":name,"changed":changed})
        );
    }
}
#[tokio::test]
async fn agent_names_cli_failures_do_not_retarget_or_retry() {
    for (scenario, selector, expected, count) in [
        (Scenario::WrongName, P, "AgentNameOutcomeUnknown", 1),
        (Scenario::WrongTarget, P, "AgentNameOutcomeUnknown", 1),
        (Scenario::Lost, P, "AgentNameOutcomeUnknown", 1),
        (Scenario::Conflict, P, "AgentNameConflict", 1),
        (Scenario::NameRace, "@worker", "AgentInstanceChanged", 0),
        (Scenario::NameMissing, "@worker", "AgentNameNotFound", 0),
    ] {
        let (out, sent) = run(scenario, selector, false).await;
        assert_eq!(sent, count);
        failure(&out, expected);
    }
}
#[tokio::test]
async fn agent_names_cli_deadline_after_send_is_unknown() {
    let (out, sent) = run(Scenario::Timeout, P, false).await;
    assert_eq!(sent, 1);
    failure(&out, "AgentNameOutcomeUnknown");
}
