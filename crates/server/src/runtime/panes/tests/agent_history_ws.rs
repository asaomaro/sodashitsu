use super::{
    pane_question_ws::{Socket, another_cookie},
    *,
};
use sodashitsu_agent_usage::Sources;
use std::{
    fs,
    sync::{Arc, mpsc},
    time::Duration,
};
use tokio::{sync::Notify, time::timeout};

const METHOD: &str = "agent_sessions";
const QUICK: Duration = Duration::from_secs(3);

fn row(f: &AgentHttpFixture, id: &str, text: &str) {
    let root = f.root.join(".claude/projects/private");
    fs::create_dir_all(&root).unwrap();
    let line = json!({"cwd":"/work/test","message":{"role":"user","content":text}});
    fs::write(root.join(format!("{id}.jsonl")), format!("{line}\n")).unwrap();
}

fn rejected(reply: Value, code: &str) {
    assert_eq!(reply["error"], json!({"code":code}));
    assert!(reply.get("result").is_none());
}

async fn report(f: &AgentHttpFixture, session: &str) {
    let (address, mut invocation) = child_scope(&f.server, &f.secret(), f.pane).await;
    invocation.operation = start(Engine::Claude, session);
    assert_eq!(
        invoke(&address, &invocation).await,
        Reply::ReportAccepted(invocation.target)
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn history_socket_reuses_the_snapshot_and_refreshes_at_the_boundary() {
    let f = AgentHttpFixture::new().await;
    let reads = &f.server.shared.agent_usage;
    reads.fixture_sources(Sources::new(Some(f.root.clone()), None, None));
    row(&f, "first", "動画を作る");
    let mut socket = Socket::open(&f, &f.cookie).await;
    let first = socket
        .call(METHOD, Some(json!({"query":"/WORK/TEST"})))
        .await;
    assert_eq!(first["result"]["sessions"][0]["title"], "動画を作る");
    row(&f, "added", "追加した会話");
    reads.set_catalogue_age_for_test(Duration::from_secs(4));
    let within = socket.call(METHOD, Some(json!({"query":"追加"}))).await;
    assert_eq!(within["result"]["sessions"], json!([]));
    reads.set_catalogue_age_for_test(Duration::from_secs(5));
    let refreshed = socket.call(METHOD, Some(json!({"query":"追加"}))).await;
    assert_eq!(refreshed["result"]["sessions"][0]["session_id"], "added");
    let escaped = socket
        .call(METHOD, Some(json!({"query":"\u{1}".repeat(200)})))
        .await;
    assert_eq!(escaped["result"]["sessions"], json!([]));
    rejected(
        socket
            .call(METHOD, Some(json!({"query":"\u{1}".repeat(201)})))
            .await,
        "invalid_request",
    );
    socket.close().await;
    f.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn history_socket_keeps_its_physical_read_slot_until_the_descriptor_is_released() {
    let f = AgentHttpFixture::new().await;
    row(&f, A_SESSION, "対象会話");
    report(&f, A_SESSION).await;
    let reads = &f.server.shared.agent_usage;
    let opened = Arc::new(Notify::new());
    let cancelled = Arc::new(Notify::new());
    let (release, wait) = mpsc::channel();
    let sources = Sources::new(Some(f.root.clone()), None, None);
    sources.after_catalogue_open_for_test({
        let opened = opened.clone();
        let cancelled = cancelled.clone();
        move |context| {
            opened.notify_one();
            assert!(context.wait(Duration::from_secs(8)).is_err());
            cancelled.notify_one();
            let _ = wait.recv_timeout(Duration::from_secs(8));
        }
    });
    reads.fixture_sources(sources);

    let mut screen = Socket::open(&f, &f.cookie).await;
    let mut other = Socket::open(&f, &f.cookie).await;
    screen.send_call(METHOD, None).await;
    timeout(QUICK, opened.notified()).await.unwrap();
    assert_eq!(screen.call("ping", None).await["result"]["pong"], true);
    rejected(screen.call(METHOD, None).await, "capacity");
    rejected(other.call(METHOD, None).await, "capacity");

    let gate = reads.read_fixture();
    let usage = tokio::spawn(f.post("usage").json(&f.target()).send());
    timeout(QUICK, gate.ready.notified()).await.unwrap();
    let params = json!({
        "workspace_id":f.workspace,"pane_id":f.pane,"run_id":f.run,
        "kind":"claude","session_id":A_SESSION,
    });
    rejected(
        other.call("agent_conversation", Some(params)).await,
        "capacity",
    );

    screen.close().await;
    timeout(QUICK, cancelled.notified()).await.unwrap();
    report(&f, B_SESSION).await;
    assert_eq!(usage.await.unwrap().unwrap().status(), StatusCode::CONFLICT);
    assert!(
        timeout(Duration::from_millis(60), reads.wait_for_read_capacity())
            .await
            .is_err()
    );
    rejected(other.call(METHOD, None).await, "capacity");
    release.send(()).unwrap();
    timeout(QUICK, reads.wait_for_read_capacity())
        .await
        .unwrap();
    let fresh = other.call(METHOD, None).await;
    assert_eq!(fresh["result"]["sessions"][0]["title"], "対象会話");
    other.close().await;
    f.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn history_socket_closes_without_delivering_the_prepared_catalogue_after_logout() {
    let f = AgentHttpFixture::new().await;
    row(&f, "private", "保持した会話");
    let reads = &f.server.shared.agent_usage;
    reads.fixture_sources(Sources::new(Some(f.root.clone()), None, None));
    let other_cookie = another_cookie(&f).await;
    let mut screen = Socket::open(&f, &f.cookie).await;
    let gate = reads.publication_fixture();
    let pending = screen.send_call(METHOD, None).await;
    timeout(QUICK, gate.ready.notified()).await.unwrap();
    let logged_out = f
        .client
        .post(format!("{}/api/v1/logout", f.server.url()))
        .header("cookie", &f.cookie)
        .send()
        .await
        .unwrap();
    assert_eq!(logged_out.status(), StatusCode::OK);
    gate.resume.notify_one();
    screen.closed_without_reply(pending).await;
    let mut fresh = Socket::open(&f, &other_cookie).await;
    let history = fresh.call(METHOD, None).await;
    assert_eq!(history["result"]["sessions"][0]["title"], "保持した会話");
    fresh.close().await;
    f.finish().await;
}
