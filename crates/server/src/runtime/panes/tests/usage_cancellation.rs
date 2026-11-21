use super::*;
use sodashitsu_agent_usage::Sources;
use std::{fs, time::Duration};
use tokio::{io::AsyncWriteExt, net::TcpStream, time::timeout};

const PATH: &str = "/api/v1/agents/usage";
const QUICK: Duration = Duration::from_secs(2);

async fn setup() -> AgentHttpFixture {
    let f = AgentHttpFixture::new().await;
    let directory = f.root.join(".claude/projects/example");
    fs::create_dir_all(&directory).unwrap();
    let row = json!({"type":"assistant","sessionId":A_SESSION,"message":{
        "id":"msg_test_read","usage":{"input_tokens":13,"output_tokens":1},
    }});
    fs::write(
        directory.join(format!("{A_SESSION}.jsonl")),
        format!("{row}\n"),
    )
    .unwrap();
    f.server
        .shared
        .agent_usage
        .fixture_sources(Sources::new(Some(f.root.clone()), None, None));
    let (address, mut request) = child_scope(&f.server, &f.secret(), f.pane).await;
    request.operation = start(Engine::Claude, A_SESSION);
    assert_eq!(
        invoke(&address, &request).await,
        Reply::ReportAccepted(request.target)
    );
    f
}

async fn reading(f: &AgentHttpFixture, cookie: &str) {
    timeout(QUICK, f.server.shared.agent_usage.wait_for_read_capacity())
        .await
        .unwrap();
    let response = f
        .client
        .post(format!("{}{PATH}", f.server.url()))
        .header("cookie", cookie)
        .json(&f.target())
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let body: Value = response.json().await.unwrap();
    assert_eq!(body["usage"]["tokens"]["total"], 14);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn actual_usage_disconnect_cancels_the_running_worker() {
    let f = setup().await;
    let gate = f.server.shared.agent_usage.read_fixture();
    let data = serde_json::to_string(&f.target()).unwrap();
    let mut peer = TcpStream::connect(f.server.address()).await.unwrap();
    let message = format!(
        "POST {PATH} HTTP/1.1\r\nHost: {}\r\nCookie: {}\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{data}",
        f.server.address(),
        f.cookie,
        data.len(),
    );
    peer.write_all(message.as_bytes()).await.unwrap();
    timeout(QUICK, gate.ready.notified()).await.unwrap();
    peer.set_zero_linger().unwrap();
    drop(peer);
    timeout(QUICK, gate.exited.notified()).await.unwrap();
    reading(&f, &f.cookie).await;
    f.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn actual_usage_logout_cancels_the_running_worker() {
    let f = setup().await;
    let another_login = f
        .client
        .post(format!("{}/api/v1/login", f.server.url()))
        .json(&json!({"token": f.token.expose()}))
        .send()
        .await
        .unwrap();
    assert_eq!(another_login.status(), StatusCode::OK);
    let other_cookie = another_login.headers()["set-cookie"]
        .to_str()
        .unwrap()
        .split(';')
        .next()
        .unwrap();
    let gate = f.server.shared.agent_usage.read_fixture();
    let pending = tokio::spawn(f.post("usage").json(&f.target()).send());
    timeout(QUICK, gate.ready.notified()).await.unwrap();
    let logout = f
        .client
        .post(format!("{}/api/v1/logout", f.server.url()))
        .header("cookie", &f.cookie)
        .send()
        .await
        .unwrap();
    assert_eq!(logout.status(), StatusCode::OK);
    timeout(QUICK, gate.exited.notified()).await.unwrap();
    let response = timeout(QUICK, pending).await.unwrap().unwrap().unwrap();
    assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
    reading(&f, other_cookie).await;
    f.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn actual_usage_deadline_cancels_the_running_worker() {
    let f = setup().await;
    let gate = f.server.shared.agent_usage.read_fixture();
    let pending = tokio::spawn(f.post("usage").json(&f.target()).send());
    timeout(QUICK, gate.ready.notified()).await.unwrap();
    let response = timeout(Duration::from_secs(5), pending)
        .await
        .unwrap()
        .unwrap()
        .unwrap();
    assert_eq!(response.status(), StatusCode::SERVICE_UNAVAILABLE);
    let body: Value = response.json().await.unwrap();
    assert_eq!(body, json!({"error":{"code":"agent_cancelled"}}));
    timeout(QUICK, gate.exited.notified()).await.unwrap();
    reading(&f, &f.cookie).await;
    f.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn copilot_current_http_usage_reads_the_reported_uuid_and_following_appends() {
    const SESSION: &str = "f273b50f-f048-4947-81e0-68c86d4f239d";
    let f = AgentHttpFixture::new().await;
    let home = f.root.join("fixture-home");
    let directory = home.join(".copilot/session-state").join(SESSION);
    fs::create_dir_all(&directory).unwrap();
    let file = directory.join("events.jsonl");
    let begin = json!({"type":"session.start","data":{"sessionId":SESSION}});
    let record = json!({"type":"session.usage_record","data":{"usage":{
        "inputTokens":100,"outputTokens":21,"cacheReadTokens":30,"cacheWriteTokens":10,
        "reasoningTokens":5,"maxPromptTokens":200,"copilotUsage":{"totalNanoAiu":150000000},
    }}});
    let incomplete = json!({"type":"session.usage_record","data":{"usage":{
        "inputTokens":50,"outputTokens":9,"reasoningTokens":2,
    }}});
    fs::write(&file, format!("{begin}\n{record}\n{incomplete}")).unwrap();
    f.server
        .shared
        .agent_usage
        .fixture_sources(Sources::new(Some(home), None, None));

    let (address, mut request) = child_scope(&f.server, &f.secret(), f.pane).await;
    request.operation = Invocation::AgentReport(Event::CopilotStart {
        session: CopilotSessionId::parse(SESSION).unwrap(),
    });
    assert_eq!(
        invoke(&address, &request).await,
        Reply::ReportAccepted(request.target)
    );

    for (suffix, total) in [("", 121), ("\n", 180), ("", 180)] {
        if !suffix.is_empty() {
            use std::io::Write;
            fs::OpenOptions::new()
                .append(true)
                .open(&file)
                .unwrap()
                .write_all(suffix.as_bytes())
                .unwrap();
        }
        let response = f.post("usage").json(&f.target()).send().await.unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        assert_eq!(response.headers()["cache-control"], "no-store");
        let result: Value = response.json().await.unwrap();
        assert_eq!(result["run_id"], f.run.to_string());
        assert_eq!(result["usage"]["engine"], "copilot");
        assert_eq!(result["usage"]["tokens"]["total"], total);
        assert_eq!(
            result["usage"]["credits"],
            json!({"amount":0.15,"unit":"aic"})
        );
        assert_eq!(result["scanning"], false);
        assert_eq!(result["updates_stopped"], false);
    }
    f.finish().await;
}

fn usage_fixture(home: &std::path::Path, id: &str, total: u64) {
    let directory = home.join(".copilot/session-state").join(id);
    fs::create_dir_all(&directory).unwrap();
    let first = json!({"type":"session.start","data":{"sessionId":id}});
    let count = json!({"type":"session.usage_record","timestamp":"2026-11-21T05:00:00Z",
        "data":{"usage":{"inputTokens":total,"outputTokens":0}},
    });
    fs::write(
        directory.join("events.jsonl"),
        format!("{first}\n{count}\n"),
    )
    .unwrap();
}

async fn copilot_report(f: &AgentHttpFixture, pane: Uuid, id: &str) {
    let (address, mut invocation) = child_scope(&f.server, &f.secret(), pane).await;
    invocation.operation = Invocation::AgentReport(Event::CopilotStart {
        session: CopilotSessionId::parse(id).unwrap(),
    });
    assert_eq!(
        invoke(&address, &invocation).await,
        Reply::ReportAccepted(invocation.target)
    );
}

fn refusal(response: Value, code: &str) {
    assert_eq!(response["error"], json!({"code":code}), "{response}");
    assert!(response.get("result").is_none());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn copilot_usage_ws_rechecks_report_during_io_and_run_before_publication() {
    use super::pane_question_ws::Socket;
    const A: &str = "f273b50f-f048-4947-81e0-68c86d4f239d";
    const B: &str = "f273b50f-f048-4947-81e0-68c86d4f239e";
    let f = AgentHttpFixture::new().await;
    for (session, total) in [(A, 180), (B, 97)] {
        usage_fixture(&f.root, session, total);
    }
    let reads = &f.server.shared.agent_usage;
    reads.fixture_sources(Sources::new(Some(f.root.clone()), None, None));
    copilot_report(&f, f.pane, A).await;
    let mut socket = Socket::open(&f, &f.cookie).await;
    let target = serde_json::to_value(f.target()).unwrap();
    let initial = socket.call("agent_usage", Some(target.clone())).await;
    let http: Value = f
        .post("usage")
        .json(&target)
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(initial["result"], http);
    assert_eq!(initial["result"]["usage"]["tokens"]["total"], 180);
    let mut invalid = target.clone();
    invalid["session_id"] = json!(B);
    refusal(
        socket.call("agent_usage", Some(invalid)).await,
        "invalid_request",
    );

    let read = reads.read_fixture();
    let pending = socket.send_call("agent_usage", Some(target.clone())).await;
    timeout(QUICK, read.ready.notified()).await.unwrap();
    copilot_report(&f, f.pane, B).await;
    timeout(QUICK, read.exited.notified()).await.unwrap();
    refusal(socket.reply(pending).await, "agent_changed");
    timeout(QUICK, reads.wait_for_read_capacity())
        .await
        .unwrap();
    let current = socket.call("agent_usage", Some(target.clone())).await;
    assert_eq!(current["result"]["usage"]["tokens"]["total"], 97);

    let publish = reads.publication_fixture();
    let pending = socket.send_call("agent_usage", Some(target)).await;
    timeout(QUICK, publish.ready.notified()).await.unwrap();
    let stopped = f
        .client
        .post(format!("{}/api/v1/panes/{}/stop", f.server.url(), f.pane))
        .header("cookie", &f.cookie)
        .header("soda-connection-id", &socket.id)
        .header("soda-run-id", f.run.to_string())
        .send()
        .await
        .unwrap();
    assert_eq!(stopped.status(), StatusCode::OK);
    publish.resume.notify_one();
    refusal(socket.reply(pending).await, "agent_changed");
    socket.close().await;
    f.finish().await;
}

async fn new_target(f: &AgentHttpFixture, name: &str) -> (Uuid, Value) {
    let cwd = f.root.join(name);
    fs::create_dir(&cwd).unwrap();
    let created = f
        .client
        .post(format!("{}/api/v1/workspaces", f.server.url()))
        .header("cookie", &f.cookie)
        .json(&json!({"cwd":cwd,"shell":"/bin/cat"}))
        .send()
        .await
        .unwrap();
    assert_eq!(created.status(), StatusCode::CREATED);
    let created: Value = created.json().await.unwrap();
    let pane = created["pane_id"]
        .as_str()
        .unwrap()
        .parse::<Uuid>()
        .unwrap();
    let current: Value = f
        .client
        .get(format!("{}/api/v1/panes/{pane}/status", f.server.url()))
        .header("cookie", &f.cookie)
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    (
        pane,
        json!({"workspace_id":created["workspace_id"],"pane_id":pane,"run_id":current["run_id"]}),
    )
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn copilot_usage_ws_capacity_covers_two_distinct_active_records() {
    use super::pane_question_ws::Socket;
    let f = AgentHttpFixture::new().await;
    let reads = &f.server.shared.agent_usage;
    reads.fixture_sources(Sources::new(Some(f.root.clone()), None, None));
    let mut targets = Vec::new();
    for number in 1..=3 {
        let name = format!("usage-{number}");
        let id = format!("00000000-0000-4000-8000-{number:012x}");
        let (pane, target) = new_target(&f, &name).await;
        usage_fixture(&f.root, &id, number);
        copilot_report(&f, pane, &id).await;
        targets.push(target);
    }

    let mut first = Socket::open(&f, &f.cookie).await;
    let mut second = Socket::open(&f, &f.cookie).await;
    let mut third = Socket::open(&f, &f.cookie).await;
    let first_gate = reads.read_fixture();
    first
        .send_call("agent_usage", Some(targets[0].clone()))
        .await;
    timeout(QUICK, first_gate.ready.notified()).await.unwrap();
    let second_gate = reads.read_fixture();
    second
        .send_call("agent_usage", Some(targets[1].clone()))
        .await;
    timeout(QUICK, second_gate.ready.notified()).await.unwrap();
    refusal(
        third.call("agent_usage", Some(targets[2].clone())).await,
        "capacity",
    );

    first.close().await;
    timeout(QUICK, first_gate.exited.notified()).await.unwrap();
    let mut checked = false;
    for _ in 0..10 {
        let reply = third.call("agent_usage", Some(targets[2].clone())).await;
        if let Some(value) = reply.get("result") {
            assert_eq!(value["usage"]["tokens"]["total"], 3);
            checked = true;
            break;
        }
        refusal(reply, "capacity");
        tokio::time::sleep(Duration::from_millis(15)).await;
    }
    assert!(
        checked,
        "the third record did not get the released physical slot"
    );
    second.close().await;
    timeout(QUICK, second_gate.exited.notified()).await.unwrap();
    third.close().await;
    f.finish().await;
}
