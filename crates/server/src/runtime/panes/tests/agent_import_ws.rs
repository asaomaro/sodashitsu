use super::{
    pane_question_ws::{Socket, another_cookie},
    transfer_ws::logout,
    *,
};
use crate::runtime::work_transfer::WireStage;
use base64::{Engine as _, engine::general_purpose::STANDARD};
use sodashitsu_protocol::agent_transfer::{CHUNK_BYTES, IMPORT_CHUNK_REQUEST_BYTES};
use sodashitsu_workspace_files::Version;
use std::{fs, path::PathBuf, sync::Arc, time::Duration};
use tokio::time::timeout;

#[path = "agent_import_ws/native_install.rs"]
mod native_install;

const START: &str = "work_import_start";
const CHUNK: &str = "work_import_chunk";
const FINISH: &str = "work_import_finish";
const SESSION: &str = "11111111-1111-4111-8111-111111111111";
const NOTE: &[u8] = b"keep tests focused";
const WAIT: Duration = Duration::from_secs(4);

fn transcript(engine: &str) -> Vec<u8> {
    let message = "動".repeat(CHUNK_BYTES / 2);
    let row = json!({"type":"user","sessionId":SESSION,"cwd":"/source",
        "message":{"role":"user","content":format!("task{message}")}});
    let header = json!({"timestamp":"2026-10-19T00:00:00Z","type":"session_meta",
        "payload":{"id":SESSION,"cwd":"/source","originator":"codex-tui","cli_version":"0.162.0",
        "source":"cli","model_provider":"openai"}});
    let remote = json!({"timestamp":"2026-10-19T00:00:01Z","type":"response_item",
        "payload":{"type":"message","role":"user","content":[{"type":"input_text",
        "text":format!("remote task{message}")}]}});
    if engine == "codex" {
        format!("{header}\n{remote}\n").into_bytes()
    } else {
        format!("{row}\n").into_bytes()
    }
}

fn params(f: &AgentHttpFixture, engine: &str, record: &[u8]) -> Value {
    let memories = if engine == "codex" {
        json!([])
    } else {
        json!([{"name":"MEMORY.md","bytes":NOTE.len()}])
    };
    json!({"workspace_id":f.workspace,"expected_folder":f.root.join("project"),"meta":{
        "kind":engine,"session_id":SESSION,"source_pane_id":f.pane,
        "sha256":Version::of(record),"bytes":record.len(),"memories":memories,"warnings":[]
    }})
}

async fn begin(socket: &mut Socket, params: Value) -> (Value, String) {
    let reply = socket.call(START, Some(params)).await;
    let id = reply["result"]["id"].clone();
    assert!(id.is_string(), "{reply}");
    let directory = reply["result"]["directory"].as_str().unwrap().to_owned();
    (id, directory)
}

fn chunk(id: &Value, offset: usize, bytes: &[u8]) -> Value {
    json!({"id":id,"offset":offset,"data":STANDARD.encode(bytes)})
}

async fn push(socket: &mut Socket, id: &Value, engine: &str, record: &[u8]) {
    let mut offset = 0;
    for bytes in record.chunks(CHUNK_BYTES) {
        let params = chunk(id, offset, bytes);
        offset += bytes.len();
        let reply = socket.call(CHUNK, Some(params)).await;
        assert_eq!(reply["result"]["offset"], offset, "{reply}");
    }
    if engine == "claude" {
        let mut params = chunk(id, 0, NOTE);
        params["memory"] = json!("MEMORY.md");
        let reply = socket.call(CHUNK, Some(params)).await;
        assert_eq!(reply["result"]["offset"], NOTE.len(), "{reply}");
    }
}

fn failed(reply: Value, code: &str) {
    assert_eq!(reply["error"], json!({"code":code}), "{reply}");
    assert!(reply.get("result").is_none());
}

async fn archive_note(f: &AgentHttpFixture, cookie: &str, directory: &str) -> Value {
    let scope: Value = f
        .client
        .post(format!("{}/api/v1/files/scope", f.server.url()))
        .header("cookie", cookie)
        .json(&json!({"workspace_id":f.workspace}))
        .send()
        .await
        .unwrap()
        .error_for_status()
        .unwrap()
        .json()
        .await
        .unwrap();
    f.client
        .post(format!("{}/api/v1/files/read", f.server.url()))
        .header("cookie", cookie)
        .json(&json!({"scope_id":scope["scope_id"],"path":format!("{directory}/SODASHITSU-HANDOFF.md")}))
        .send().await.unwrap().error_for_status().unwrap().json().await.unwrap()
}

fn location(f: &AgentHttpFixture, directory: &str) -> PathBuf {
    f.root.join("project").join(directory)
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn real_upload_websocket_archives_both_engines_on_the_selected_project() {
    let f = AgentHttpFixture::with_nested_project().await;
    let mut ws = Socket::open(&f, &f.cookie).await;
    let mut stranger = Socket::open(&f, &f.cookie).await;
    for engine in ["claude", "codex"] {
        let record = transcript(engine);
        let (id, directory) = begin(&mut ws, params(&f, engine, &record)).await;
        let first = chunk(&id, 0, &record[..CHUNK_BYTES]);
        assert!(first.to_string().len() > 16 * 1024);
        failed(stranger.call(CHUNK, Some(first)).await, "agent_not_found");
        failed(
            ws.call(CHUNK, Some(chunk(&id, 1, &record[..1]))).await,
            "invalid_request",
        );
        failed(
            ws.call(CHUNK, Some(json!({"id":id,"offset":0,"data":"/x=="})))
                .await,
            "invalid_request",
        );
        failed(
            ws.call(FINISH, Some(json!({"id":id}))).await,
            "invalid_request",
        );
        assert!(!location(&f, &directory).exists());
        push(&mut ws, &id, engine, &record).await;
        let result = ws.call(FINISH, Some(json!({"id":id}))).await;
        assert_eq!(result["result"]["directory"], directory, "{result}");
        let path = location(&f, &directory);
        assert_eq!(fs::read(path.join("transcript.jsonl")).unwrap(), record);
        if engine == "claude" {
            assert_eq!(fs::read(path.join("MEMORY.md")).unwrap(), NOTE);
        } else {
            assert!(!path.join("MEMORY.md").exists());
        }
        let note = archive_note(&f, &f.cookie, &directory).await;
        let note = note["text"].as_str().unwrap();
        assert!(note.contains(f.root.join("project").to_str().unwrap()));
        assert!(note.contains(SESSION) && note.contains(engine));
        failed(
            ws.call(FINISH, Some(json!({"id":id}))).await,
            "agent_not_found",
        );
    }
    stranger.close().await;
    ws.close().await;
    f.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn real_upload_websocket_returns_only_the_receipt_after_an_uncertain_sync() {
    let f = AgentHttpFixture::with_nested_project().await;
    let mut ws = Socket::open(&f, &f.cookie).await;
    let record = transcript("codex");
    let (id, directory) = begin(&mut ws, params(&f, "codex", &record)).await;
    push(&mut ws, &id, "codex", &record).await;
    f.server.shared.work_transfer.fail_upload_sync_for_test();
    failed(
        ws.call(FINISH, Some(json!({"id":id}))).await,
        "transfer_sync_unknown",
    );
    assert_eq!(
        fs::read(location(&f, &directory).join("transcript.jsonl")).unwrap(),
        record
    );
    assert!(
        archive_note(&f, &f.cookie, &directory).await["text"]
            .as_str()
            .unwrap()
            .contains(id.as_str().unwrap())
    );
    failed(
        ws.call(FINISH, Some(json!({"id":id}))).await,
        "agent_not_found",
    );
    ws.close().await;
    f.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn real_upload_websocket_reports_nothing_after_the_finished_owner_loses_its_connection() {
    let f = AgentHttpFixture::with_nested_project().await;
    let mut ws = Socket::open(&f, &f.cookie).await;
    let other = another_cookie(&f).await;
    let record = transcript("codex");
    let (id, directory) = begin(&mut ws, params(&f, "codex", &record)).await;
    push(&mut ws, &id, "codex", &record).await;
    let (arrived, send) = f
        .server
        .shared
        .work_transfer
        .pause_wire_for_test(WireStage::Acceptance);
    let request = ws.send_call(FINISH, Some(json!({"id":id}))).await;
    timeout(WAIT, arrived).await.unwrap().unwrap();
    let target = location(&f, &directory);
    assert_eq!(fs::read(target.join("transcript.jsonl")).unwrap(), record);
    logout(&f, &f.cookie).await;
    send.send(()).unwrap();
    ws.closed_without_reply(request).await;
    let note = archive_note(&f, &other, &directory).await;
    assert!(note["text"].as_str().unwrap().contains(SESSION));
    assert_eq!(fs::read_dir(target.parent().unwrap()).unwrap().count(), 1);
    f.finish().await;
}

fn switch_project(f: &AgentHttpFixture) {
    let alternate = f.root.join("another-project");
    fs::create_dir(&alternate).unwrap();
    let shared = &f.server.shared;
    let source = shared.panes.source();
    let old = source.current().unwrap();
    let mut updated = old.snapshot().clone();
    updated.workspaces[0].project_dir = Some(alternate.to_str().unwrap().to_owned());
    source
        .publish_fixture(
            &old,
            Arc::new(sodashitsu_domain::SessionDocument::new(updated).unwrap()),
            &shared.clients,
        )
        .unwrap();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn real_upload_websocket_does_not_publish_after_workspace_configuration_changes() {
    let f = AgentHttpFixture::with_nested_project().await;
    let mut ws = Socket::open(&f, &f.cookie).await;
    let record = transcript("codex");
    let (id, directory) = begin(&mut ws, params(&f, "codex", &record)).await;
    push(&mut ws, &id, "codex", &record).await;
    let (arrived, release) = f.server.shared.work_transfer.pause_import_finish_for_test();
    let request = ws.send_call(FINISH, Some(json!({"id":id}))).await;
    timeout(WAIT, arrived).await.unwrap().unwrap();
    switch_project(&f);
    release.send(()).unwrap();
    failed(ws.reply(request).await, "agent_changed");
    assert!(!location(&f, &directory).exists());
    assert!(!f.root.join("another-project").join(&directory).exists());
    ws.close().await;
    f.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn real_upload_websocket_keeps_the_large_input_exception_method_specific() {
    let f = AgentHttpFixture::with_nested_project().await;
    let mut socket = Socket::open(&f, &f.cookie).await;
    let bad = socket
        .send_call("ping", Some(json!({"data":"a".repeat(CHUNK_BYTES)})))
        .await;
    socket.closed_without_reply(bad).await;

    let mut socket = Socket::open(&f, &f.cookie).await;
    let (id, directory) = begin(&mut socket, params(&f, "codex", &transcript("codex"))).await;
    let bad = socket
        .send_call(
            CHUNK,
            Some(json!({"id":id,"offset":0,
        "data":"a".repeat(IMPORT_CHUNK_REQUEST_BYTES)})),
        )
        .await;
    socket.closed_without_reply(bad).await;
    assert!(!location(&f, &directory).exists());
    f.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "started by the isolated OpenSSH smoke"]
async fn import_openssh_fixture_backend() {
    async fn reached(path: &std::path::Path) {
        timeout(Duration::from_secs(45), async {
            while !path.is_file() {
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
        })
        .await
        .expect("waiting for isolated OpenSSH controller");
    }

    let root = PathBuf::from(std::env::var_os("SODA_IMPORT_FIXTURE").expect("smoke directory"));
    let mut server = crate::runtime::Server::start(crate::runtime::Config {
        state_dir: root.join("B"),
        listen: "127.0.0.1:0".parse().unwrap(),
        tls: None,
    })
    .await
    .unwrap();
    let token = server.take_initial_token().unwrap();
    let ready = json!({"url": server.url(), "token": token.expose()});
    fs::write(root.join("ready.tmp"), ready.to_string()).unwrap();
    fs::rename(root.join("ready.tmp"), root.join("ready")).unwrap();

    reached(&root.join("arm")).await;
    let broker = &server.shared.work_transfer;
    let (entered, release) = broker.pause_import_finish_for_test();
    let observer = broker.observe_import_peer_for_test();
    fs::write(root.join("armed"), []).unwrap();
    timeout(WAIT, entered).await.unwrap().unwrap();
    let peer = timeout(WAIT, observer).await.unwrap().unwrap();
    assert!(peer.current());
    fs::write(root.join("validated"), []).unwrap();

    timeout(Duration::from_secs(12), peer.ended())
        .await
        .unwrap();
    fs::write(root.join("physical-ended"), []).unwrap();
    reached(&root.join("release")).await;
    release.send(()).unwrap();
    timeout(WAIT, async {
        while broker.available_for_test() != 4 {
            tokio::task::yield_now().await;
        }
    })
    .await
    .unwrap();
    fs::write(root.join("settled"), []).unwrap();
    reached(&root.join("stop")).await;
    assert!(server.shutdown().await.unwrap().complete);
}
