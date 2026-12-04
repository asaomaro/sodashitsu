use futures_util::{SinkExt, StreamExt};
use serde_json::{Value, json};
use std::{
    collections::VecDeque,
    process::{Command, Output, Stdio},
    sync::{
        Arc, Mutex,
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
const APP: &str = "22222223-2222-4222-8222-222222222222";
const RUN: &str = "33333333-3333-4333-8333-333333333333";
const OTHER_RUN: &str = "44444444-4444-4444-8444-444444444444";
const A: &str = "77777777-7777-4777-8777-777777777777";
const B: &str = "88888888-8888-4888-8888-888888888888";
const WAIT: Duration = Duration::from_secs(8);
const OP: &str = "99999999-9999-4999-8999-999999999999";

#[derive(Clone, Copy)]
enum Obs {
    Idle,
    Working,
    UnknownState,
    Other,
    OtherEngine,
    Unrecognized,
    Unknown,
    Old,
    Invalid,
    Unauthorized,
}
fn projection(running: bool, app: bool) -> Value {
    let mut panes = vec![
        json!({"pane_id":P,"label":null,"kind":"terminal","run_id":if running { Some(RUN) } else { None },"agent":null,"subagents":null}),
    ];
    if app {
        panes.push(json!({"pane_id":APP,"label":null,"kind":"app","run_id":null,"agent":null,"subagents":null}));
    }
    json!({"workspaces":[{"workspace_id":W,"label":"w","group_id":null,"tabs":[{"tab_id":T,"label":"t","panes":panes}]}]})
}
fn reply(obs: Obs) -> String {
    if matches!(obs, Obs::Invalid) {
        return "{\"version\":1,\"version\":1}".into();
    }
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_millis() as u64;
    let now = if matches!(obs, Obs::Old) {
        now - 10_000
    } else {
        now
    };
    let (status, agent) = match obs {
        Obs::Working => (
            "observed",
            json!({"id":A,"kind":"codex","state":"working","evidence":"screen_working"}),
        ),
        Obs::Unrecognized => ("unrecognized", Value::Null),
        Obs::Unknown => ("unknown", Value::Null),
        Obs::UnknownState => (
            "observed",
            json!({"id":A,"kind":"codex","state":"unknown","evidence":"none"}),
        ),
        Obs::OtherEngine => (
            "observed",
            json!({"id":A,"kind":"claude","state":"idle","evidence":"screen_idle"}),
        ),
        Obs::Other => (
            "observed",
            json!({"id":B,"kind":"codex","state":"idle","evidence":"screen_idle"}),
        ),
        _ => (
            "observed",
            json!({"id":A,"kind":"codex","state":"idle","evidence":"screen_idle"}),
        ),
    };
    json!({"version":1,"workspace_id":W,"pane_id":P,"run_id":RUN,"observed_at":now,"expires_at":now+5000,"status":status,"agent":agent}).to_string()
}
async fn ws(
    tcp: TcpStream,
    projection: Value,
    origin: String,
    receipt: Value,
    sent: Arc<AtomicUsize>,
) {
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
    if let Some(Ok(message)) = socket.next().await {
        let req: Value = serde_json::from_str(&message.into_text().unwrap()).unwrap();
        assert_eq!(req["method"], "graph_read");
        socket
            .send(Message::Text(
                json!({"id":req["id"],"result":projection})
                    .to_string()
                    .into(),
            ))
            .await
            .unwrap();
    }
    let mut status_count = 0;
    while let Some(Ok(msg)) = socket.next().await {
        if msg.is_close() {
            break;
        }
        let req: Value = serde_json::from_str(&msg.into_text().unwrap()).unwrap();
        if req["method"] == "agent_start_name_status" {
            assert_eq!(req["params"], json!({"operation_id":OP}));
            let status = if receipt.get("fixture_pending").is_some() && status_count == 0 {
                json!({"status":"pending"})
            } else {
                receipt
                    .get("fixture_status")
                    .cloned()
                    .unwrap_or(json!({"status":"bound","agent_id":A}))
            };
            status_count += 1;
            let mut response =
                json!({"target":{"workspace_id":W,"pane_id":P,"run_id":RUN},"operation_id":OP});
            for (key, value) in status.as_object().unwrap() {
                response[key] = value.clone();
            }
            socket
                .send(Message::Text(
                    json!({"id":req["id"],"result":response}).to_string().into(),
                ))
                .await
                .unwrap();
            continue;
        }
        assert_eq!(req["method"], "agent_start");
        assert_eq!(req["params"]["name"], "worker");
        assert!(
            req["params"]["name_wait_ms"]
                .as_u64()
                .is_some_and(|n| n > 0 && n <= 3000)
        );
        sent.fetch_add(1, Ordering::SeqCst);
        if receipt.is_null() {
            break;
        }
        let mut response = receipt.clone();
        response.as_object_mut().unwrap().remove("fixture_status");
        response.as_object_mut().unwrap().remove("fixture_pending");
        socket
            .send(Message::Text(
                json!({"id":req["id"],"result":response}).to_string().into(),
            ))
            .await
            .unwrap();
    }
}
async fn http(mut tcp: TcpStream, observations: Arc<Mutex<VecDeque<Obs>>>, pane_run: &'static str) {
    let mut data = Vec::new();
    let mut buf = [0u8; 4096];
    loop {
        let n = tcp.read(&mut buf).await.unwrap();
        if n == 0 {
            return;
        }
        data.extend_from_slice(&buf[..n]);
        if data.windows(4).any(|x| x == b"\r\n\r\n") {
            break;
        }
    }
    let end = data.windows(4).position(|x| x == b"\r\n\r\n").unwrap() + 4;
    let head = String::from_utf8_lossy(&data[..end]).into_owned();
    let length = head
        .lines()
        .find_map(|line| {
            let (key, value) = line.split_once(':')?;
            key.eq_ignore_ascii_case("content-length")
                .then(|| value.trim().parse::<usize>().unwrap())
        })
        .unwrap_or(0);
    while data.len() < end + length {
        let n = tcp.read(&mut buf).await.unwrap();
        if n == 0 {
            return;
        }
        data.extend_from_slice(&buf[..n]);
    }
    let cookie = head.lines().find_map(|line| {
        let (key, value) = line.split_once(':')?;
        key.eq_ignore_ascii_case("cookie").then_some(value.trim())
    });
    assert_eq!(
        cookie,
        Some(format!("soda_rust_session={}", "A".repeat(43)).as_str())
    );
    let (status, body) = if head.starts_with("POST /api/v1/agents/observe ") {
        let obs = observations
            .lock()
            .unwrap()
            .pop_front()
            .unwrap_or(Obs::Unknown);
        if matches!(obs, Obs::Unauthorized) {
            ("401 Unauthorized", "{}".to_owned())
        } else {
            ("200 OK", reply(obs))
        }
    } else {
        assert!(
            head.starts_with(&format!("GET /api/v1/panes/{P} ")),
            "{head}"
        );
        ("200 OK", json!({"pane_id":P,"run_id":pane_run,"status":"running","pid":123,"exit":null,"error":null,"terminal":{"rows":2,"screen":["first","last"]}}).to_string())
    };
    let response = format!(
        "HTTP/1.1 {status}\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}",
        body.len()
    );
    tcp.write_all(response.as_bytes()).await.unwrap();
}
async fn run(
    args: &[&str],
    projection: Value,
    observations: Vec<Obs>,
    pane_run: &'static str,
    receipt: Value,
) -> (Output, usize) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let origin = format!("http://{}", listener.local_addr().unwrap());
    let server_origin = origin.clone();
    let observations = Arc::new(Mutex::new(VecDeque::from(observations)));
    let sent = Arc::new(AtomicUsize::new(0));
    let server_sent = sent.clone();
    let server = tokio::spawn(async move {
        loop {
            let (tcp, _) = listener.accept().await.unwrap();
            let projection = projection.clone();
            let origin = server_origin.clone();
            let observations = observations.clone();
            let receipt = receipt.clone();
            let sent = server_sent.clone();
            tokio::spawn(async move {
                let mut peek = [0; 1024];
                let n = tcp.peek(&mut peek).await.unwrap();
                let request = String::from_utf8_lossy(&peek[..n]);
                if request.starts_with("GET /api/v1/ws ") {
                    ws(tcp, projection, origin, receipt, sent).await;
                } else {
                    http(tcp, observations, pane_run).await;
                }
            });
        }
    });
    let args: Vec<String> = args.iter().map(|s| s.to_string()).collect();
    let child = tokio::task::spawn_blocking(move || {
        Command::new(env!("CARGO_BIN_EXE_sodactl"))
            .env_clear()
            .env("SODA_SESSION", "A".repeat(43))
            .args(args)
            .args(["--url", &origin])
            .stdin(Stdio::null())
            .output()
            .unwrap()
    });
    let result = timeout(WAIT, child).await.expect("CLI timed out").unwrap();
    server.abort();
    (result, sent.load(Ordering::SeqCst))
}
fn success(out: &Output) -> Value {
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(out.stderr.is_empty());
    serde_json::from_slice(&out.stdout).unwrap()
}
fn failure(out: &Output, code: i32, name: &str) {
    assert_eq!(
        out.status.code(),
        Some(code),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(out.stdout.is_empty());
    let value: Value = serde_json::from_slice(&out.stderr).unwrap();
    assert_eq!(value["error"]["name"], name);
}

fn written() -> Value {
    json!({"target":{"workspace_id":W,"pane_id":P,"run_id":RUN},"engine":"codex","operation_id":OP,"interrupt":{"expected_bytes":1,"write":{"outcome":"written","bytes":1}},"command":{"expected_bytes":12,"write":{"outcome":"written","bytes":12}}})
}
fn parsed(out: &Output, code: i32) -> Value {
    assert_eq!(
        out.status.code(),
        Some(code),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(out.stderr.is_empty());
    serde_json::from_slice(&out.stdout).unwrap()
}
#[tokio::test]
async fn named_start_confirms_bound_and_same_observed_agent() {
    let (out, count) = run(
        &[
            "agent",
            "start",
            P,
            "--engine",
            "codex",
            "--name",
            "worker",
            "--timeout",
            "3000",
        ],
        projection(true, false),
        vec![Obs::Idle],
        RUN,
        written(),
    )
    .await;
    assert_eq!(count, 1);
    let result = parsed(&out, 0);
    assert_eq!(
        result["initial_name"],
        json!({"status":"bound","name":"worker","agent_id":A})
    );
    assert_eq!(result["readiness"]["observation"]["agent"]["id"], A);
}
#[tokio::test]
async fn named_start_keeps_write_and_bound_on_observation_failure() {
    let (out, count) = run(
        &[
            "agent",
            "start",
            P,
            "--engine",
            "codex",
            "--name",
            "worker",
            "--timeout",
            "3000",
        ],
        projection(true, false),
        vec![Obs::Other],
        RUN,
        written(),
    )
    .await;
    assert_eq!(count, 1);
    let result = parsed(&out, 1);
    assert_eq!(result["command"]["write"]["outcome"], "written");
    assert_eq!(result["initial_name"]["agent_id"], A);
    assert_eq!(result["readiness"]["error"], "AgentInstanceChanged");
}
#[tokio::test]
async fn named_start_reports_failure_or_unknown_without_replay() {
    let mut failed = written();
    failed["fixture_status"] = json!({"status":"failed","error":"wrong_engine"});
    let mut invalid = written();
    invalid["operation_id"] = json!(RUN);
    for (receipt, initial, readiness) in [
        (failed, "failed", "failed"),
        (invalid, "unknown", "not_started"),
        (Value::Null, "unknown", "not_started"),
    ] {
        let (out, count) = run(
            &[
                "agent",
                "start",
                P,
                "--engine",
                "codex",
                "--name",
                "worker",
                "--timeout",
                "3000",
            ],
            projection(true, false),
            vec![Obs::Idle],
            RUN,
            receipt,
        )
        .await;
        assert_eq!(count, 1);
        let result = parsed(&out, 1);
        assert_eq!(result["initial_name"]["status"], initial);
        assert_eq!(result["readiness"]["status"], readiness);
    }
}

#[tokio::test]
async fn named_start_pending_waits_for_binding() {
    let mut receipt = written();
    receipt["fixture_pending"] = json!(true);
    let (out, count) = run(
        &[
            "agent",
            "start",
            P,
            "--engine",
            "codex",
            "--name",
            "worker",
            "--timeout",
            "3000",
        ],
        projection(true, false),
        vec![Obs::Idle, Obs::Idle],
        RUN,
        receipt,
    )
    .await;
    assert_eq!(count, 1);
    let result = parsed(&out, 0);
    assert_eq!(result["initial_name"]["agent_id"], A);
}

#[tokio::test]
async fn named_start_pending_deadline_and_foreign_status_remain_unknown() {
    for bad_status in [
        json!({"status":"pending"}),
        json!({"status":"bound","agent_id":A,"operation_id":RUN}),
    ] {
        let mut receipt = written();
        receipt["fixture_status"] = bad_status;
        let (out, count) = run(
            &[
                "agent",
                "start",
                P,
                "--engine",
                "codex",
                "--name",
                "worker",
                "--timeout",
                "800",
            ],
            projection(true, false),
            vec![Obs::Unrecognized],
            RUN,
            receipt,
        )
        .await;
        assert_eq!(count, 1);
        let result = parsed(&out, 1);
        assert_eq!(result["command"]["write"]["outcome"], "written");
        assert_eq!(result["initial_name"]["status"], "unknown");
        assert_eq!(result["readiness"]["error"], "AgentNameOutcomeUnknown");
    }
}
