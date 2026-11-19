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
