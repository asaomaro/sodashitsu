use super::{
    pane_question_ws::{Socket, another_cookie},
    *,
};
use crate::runtime::{pane_invocation::test_reporter::prompt_reporter, work_transfer::WireStage};
use base64::{Engine as _, engine::general_purpose::STANDARD};
use sha2::{Digest, Sha256};
use sodashitsu_agent_usage::Sources;
use sodashitsu_protocol::agent_transfer::CHUNK_BYTES;
use std::{fs, path::PathBuf, sync::Arc, time::Duration};
use tokio::{sync::Notify, time::timeout};

const BEGIN: &str = "work_export_start";
const READ: &str = "work_export_read";
const SESSION: &str = "11111111-1111-4111-8111-111111111111";
const NEXT: &str = "22222222-2222-4222-8222-222222222222";
const WAIT: Duration = Duration::from_secs(4);

async fn report(f: &AgentHttpFixture, session: &str) {
    prompt_reporter(f, f.pane, f.run)
        .await
        .send(Event::Start {
            engine: Engine::Claude,
            session: SessionId::parse(session).unwrap(),
            source: Source::Startup,
        })
        .await;
}

async fn fixture() -> (AgentHttpFixture, PathBuf, Vec<u8>) {
    let f = AgentHttpFixture::new().await;
    let dir = f.root.join(".claude/projects/workspace");
    fs::create_dir_all(dir.join("memory")).unwrap();
    let path = dir.join(format!("{SESSION}.jsonl"));
    let row = json!({"sessionId":SESSION,"message":{"role":"user","content":
        format!("task{}", "動".repeat(CHUNK_BYTES / 2))}});
    let original = format!("{row}\n").into_bytes();
    fs::write(&path, [&original[..], b"{\"incomplete\":"].concat()).unwrap();
    fs::write(dir.join("memory/MEMORY.md"), b"keep tests focused").unwrap();
    f.server
        .shared
        .agent_usage
        .fixture_sources(Sources::new(Some(f.root.clone()), None, None));
    report(&f, SESSION).await;
    (f, path, original)
}

fn params(f: &AgentHttpFixture) -> Value {
    json!({"workspace_id":f.workspace,"pane_id":f.pane,"run_id":f.run,"kind":"claude","session_id":SESSION})
}

fn rejected(reply: Value, code: &str) {
    assert_eq!(reply["error"], json!({"code":code}));
    assert!(reply.get("result").is_none());
}

async fn begin(socket: &mut Socket, f: &AgentHttpFixture) -> Value {
    let reply = socket.call(BEGIN, Some(params(f))).await;
    assert!(reply["result"]["id"].is_string(), "{reply}");
    reply["result"]["id"].clone()
}

pub(super) async fn logout(f: &AgentHttpFixture, cookie: &str) {
    let response = f
        .client
        .post(format!("{}/api/v1/logout", f.server.url()))
        .header("cookie", cookie)
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
}

async fn available(f: &AgentHttpFixture, count: usize) {
    timeout(WAIT, async {
        while f.server.shared.work_transfer.available_for_test() != count {
            tokio::task::yield_now().await;
        }
    })
    .await
    .unwrap();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn agent_transfer_socket_has_immutable_chunks_and_protects_socket_owner() {
    let (f, path, original) = fixture().await;
    let mut source = Socket::open(&f, &f.cookie).await;
    let mut foreign = Socket::open(&f, &f.cookie).await;
    let barrier = Arc::new(Notify::new());
    let (release, waiting) = std::sync::mpsc::channel();
    let sources = Sources::new(Some(f.root.clone()), None, None);
    sources.after_conversation_open_for_test({
        let barrier = barrier.clone();
        move |_| {
            barrier.notify_one();
            waiting.recv_timeout(WAIT).unwrap();
        }
    });
    f.server.shared.agent_usage.fixture_sources(sources);
    let id = source.send_call(BEGIN, Some(params(&f))).await;
    timeout(WAIT, barrier.notified()).await.unwrap();
    assert_eq!(source.call("ping", None).await["result"]["pong"], true);
    rejected(source.call(BEGIN, Some(params(&f))).await, "capacity");
    release.send(()).unwrap();
    let reply = source.reply(id).await;
    let snapshot = reply["result"]["id"].clone();
    let digest = Sha256::digest(&original)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect::<String>();
    assert_eq!(reply["result"]["meta"]["sha256"], digest);
    assert_eq!(reply["result"]["meta"]["bytes"], original.len());
    assert_eq!(
        reply["result"]["meta"]["warnings"],
        json!(["incomplete_tail"])
    );
    assert_eq!(
        reply["result"]["meta"]["memories"],
        json!([{"name":"MEMORY.md","bytes":18}])
    );
    let first = json!({"id":snapshot,"offset":0});
    rejected(
        foreign.call(READ, Some(first.clone())).await,
        "agent_not_found",
    );

    fs::write(path, "different original").unwrap();
    let initial = source.call(READ, Some(first.clone())).await;
    assert_eq!(initial["result"]["done"], false);
    let more = source
        .call(READ, Some(json!({"id":snapshot,"offset":CHUNK_BYTES})))
        .await;
    assert_eq!(more["result"]["done"], true);
    let restore = [initial, more]
        .into_iter()
        .flat_map(|response| {
            STANDARD
                .decode(response["result"]["data"].as_str().unwrap())
                .unwrap()
        })
        .collect::<Vec<_>>();
    assert_eq!(restore, original);
    let repeated = source.call(READ, Some(first)).await;
    assert_eq!(
        STANDARD
            .decode(repeated["result"]["data"].as_str().unwrap())
            .unwrap(),
        restore[..CHUNK_BYTES],
    );
    let end = source
        .call(READ, Some(json!({"id":snapshot,"offset":restore.len()})))
        .await;
    assert_eq!(end["result"], json!({"done":true,"data":""}));
    rejected(
        source
            .call(READ, Some(json!({"id":snapshot,"offset":restore.len()+1})))
            .await,
        "invalid_request",
    );
    let note = source
        .call(
            READ,
            Some(json!({"id":snapshot,"offset":0,"memory":"MEMORY.md"})),
        )
        .await;
    assert_eq!(
        STANDARD
            .decode(note["result"]["data"].as_str().unwrap())
            .unwrap(),
        b"keep tests focused"
    );

    source.close().await;
    foreign.close().await;
    f.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn agent_transfer_socket_cannot_register_a_snapshot_after_the_report_changes() {
    let (f, _, _) = fixture().await;
    let mut socket = Socket::open(&f, &f.cookie).await;
    let (ready, proceed) = f
        .server
        .shared
        .work_transfer
        .pause_wire_for_test(WireStage::Acceptance);
    let awaiting = socket.send_call(BEGIN, Some(params(&f))).await;
    timeout(WAIT, ready).await.unwrap().unwrap();
    assert_eq!(f.server.shared.work_transfer.available_for_test(), 3);
    report(&f, NEXT).await;
    proceed.send(()).unwrap();
    rejected(socket.reply(awaiting).await, "agent_changed");
    available(&f, 4).await;
    socket.close().await;
    f.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn agent_transfer_socket_drops_only_its_snapshots_if_flush_is_cancelled() {
    let (f, _, _) = fixture().await;
    let mut socket = Socket::open(&f, &f.cookie).await;
    let other_cookie = another_cookie(&f).await;
    let mut foreign = Socket::open(&f, &other_cookie).await;
    let valid = begin(&mut foreign, &f).await;
    begin(&mut socket, &f).await;
    let (ready, proceed) = f
        .server
        .shared
        .work_transfer
        .pause_wire_for_test(WireStage::Flush);
    socket.send_call(BEGIN, Some(params(&f))).await;
    timeout(WAIT, ready).await.unwrap().unwrap();
    assert_eq!(f.server.shared.work_transfer.available_for_test(), 1);
    logout(&f, &f.cookie).await;
    proceed.send(()).unwrap();
    available(&f, 3).await;
    drop(socket);
    assert!(
        foreign
            .call(READ, Some(json!({"id":valid,"offset":0})))
            .await
            .get("result")
            .is_some()
    );
    foreign.close().await;
    f.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn agent_transfer_socket_does_not_publish_a_prepared_chunk_to_a_revoked_connection() {
    let (f, _, _) = fixture().await;
    let mut socket = Socket::open(&f, &f.cookie).await;
    let id = begin(&mut socket, &f).await;
    let (ready, proceed) = f
        .server
        .shared
        .work_transfer
        .pause_wire_for_test(WireStage::Acceptance);
    let awaiting = socket
        .send_call(READ, Some(json!({"id":id,"offset":0})))
        .await;
    timeout(WAIT, ready).await.unwrap().unwrap();
    logout(&f, &f.cookie).await;
    proceed.send(()).unwrap();
    socket.closed_without_reply(awaiting).await;
    available(&f, 4).await;
    f.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn agent_transfer_socket_withholds_a_ready_chunk_when_its_report_changes() {
    let (f, _, _) = fixture().await;
    let mut socket = Socket::open(&f, &f.cookie).await;
    let snapshot = begin(&mut socket, &f).await;
    let (ready, proceed) = f
        .server
        .shared
        .work_transfer
        .pause_wire_for_test(WireStage::Acceptance);
    let awaiting = socket
        .send_call(READ, Some(json!({"id":snapshot,"offset":0})))
        .await;
    timeout(WAIT, ready).await.unwrap().unwrap();
    report(&f, NEXT).await;
    proceed.send(()).unwrap();
    rejected(socket.reply(awaiting).await, "agent_changed");
    let next = socket
        .call(
            READ,
            Some(json!({"id":snapshot,"offset":0,"memory":"MEMORY.md"})),
        )
        .await;
    rejected(next, "agent_changed");
    assert_eq!(socket.call("ping", None).await["result"]["pong"], true);
    socket.close().await;
    available(&f, 4).await;
    f.finish().await;
}

#[tokio::test]
async fn agent_transfer_socket_receives_its_deadline_while_actual_io_still_owns_the_slot() {
    let (f, _, _) = fixture().await;
    let mut socket = Socket::open(&f, &f.cookie).await;
    let entered = Arc::new(Notify::new());
    let (release, waiting) = std::sync::mpsc::channel();
    let sources = Sources::new(Some(f.root.clone()), None, None);
    sources.after_conversation_open_for_test({
        let entered = entered.clone();
        move |_| {
            entered.notify_one();
            let _ = waiting.recv_timeout(WAIT);
        }
    });
    f.server.shared.agent_usage.fixture_sources(sources);
    tokio::time::pause();
    let waiting = socket.send_call(BEGIN, Some(params(&f))).await;
    entered.notified().await;
    tokio::time::advance(crate::runtime::work_transfer::START_TIME + Duration::from_secs(1)).await;
    rejected(socket.reply(waiting).await, "transfer_timeout");
    assert_eq!(f.server.shared.work_transfer.available_for_test(), 3);
    assert_eq!(socket.call("ping", None).await["result"]["pong"], true);
    assert!(begin(&mut socket, &f).await.is_string());
    assert_eq!(f.server.shared.work_transfer.available_for_test(), 2);
    release.send(()).unwrap();
    available(&f, 3).await;
    tokio::time::resume();
    socket.close().await;
    f.finish().await;
}
