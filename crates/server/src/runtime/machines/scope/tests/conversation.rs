use super::{
    pane_questions::{browser, close_without_reply, event, protocol, reply, request, send},
    *,
};
use crate::runtime::pane_invocation::test_reporter::prompt_reporter;
use serde_json::{Value, json};
use sodashitsu_agent_usage::Sources;
use sodashitsu_persist::Kind;
use sodashitsu_protocol::agent_report::{Engine, Event, SessionId, Source};
use tokio::sync::Notify;

const METHOD: &str = "agent_conversation";
const SESSION: &str = "isolated-machine-conversation";
const WAIT: Duration = Duration::from_secs(4);

async fn record(f: &AgentHttpFixture, text: &str) -> (Sources, Value) {
    let home = f.root.join("conversation-fixture");
    let directory = home.join(".claude/projects/private");
    std::fs::create_dir_all(&directory).unwrap();
    let content = json!({"sessionId":SESSION,"message":{"role":"user","content":text}});
    std::fs::write(
        directory.join(format!("{SESSION}.jsonl")),
        format!("{content}\n"),
    )
    .unwrap();
    prompt_reporter(f, f.pane, f.run)
        .await
        .send(Event::Start {
            engine: Engine::Claude,
            session: SessionId::parse(SESSION).unwrap(),
            source: Source::Startup,
        })
        .await;
    (
        Sources::new(Some(home), None, None),
        json!({
            "workspace_id":f.workspace,"pane_id":f.pane,"run_id":f.run,"kind":"claude","session_id":SESSION,
        }),
    )
}

#[tokio::test]
async fn scoped_agent_conversation_retires_old_ssh_and_holds_the_current_b_record() {
    let a = AgentHttpFixture::new().await;
    let b = AgentHttpFixture::new().await;
    let (a_records, a_target) = record(&a, "Only this record at A").await;
    let (b_records, b_target) = record(&b, "Only this record at B").await;
    a.server.shared.agent_usage.fixture_sources(a_records);
    let opened = Arc::new(Notify::new());
    let cancelled = Arc::new(Notify::new());
    let grant = caller(&a);
    let (link, mut wire) = attach(&b).await;
    let service = a.server.shared.machines.get().unwrap();
    let epoch = Epoch::new(id()).unwrap();
    let scope = service
        .scopes
        .open(&grant, &epoch, link.clone())
        .await
        .unwrap();
    let mut scoped = browser(&a, &scope).await;
    let mut upgrade = protocol(
        format!("ws://{}/api/v1/ws", a.server.address())
            .into_client_request()
            .unwrap(),
    );
    for (name, value) in [("cookie", a.cookie.as_str()), ("origin", &a.server.url())] {
        upgrade.headers_mut().insert(name, value.parse().unwrap());
    }
    let (mut local, _) = tokio_tungstenite::connect_async(upgrade).await.unwrap();
    assert_eq!(event(&mut local).await["event"], "welcome");
    send(&mut local, request(1, METHOD, b_target.clone())).await;
    let denied = reply(&mut local, 1).await;
    assert_eq!(denied["error"]["code"], "agent_not_found");
    assert!(denied.get("result").is_none());
    send(&mut local, request(2, METHOD, a_target)).await;
    assert_eq!(
        reply(&mut local, 2).await["result"]["messages"][0]["text"],
        "Only this record at A"
    );

    b_records.after_conversation_open_for_test({
        let opened = opened.clone();
        let cancelled = cancelled.clone();
        move |context| {
            opened.notify_one();
            assert_eq!(
                context.wait(Duration::from_secs(8)).unwrap_err().kind,
                Kind::Cancelled
            );
            cancelled.notify_one();
        }
    });
    b.server.shared.agent_usage.fixture_sources(b_records);
    send(&mut scoped, request(3, METHOD, b_target.clone())).await;
    tokio::time::timeout(WAIT, opened.notified()).await.unwrap();
    epoch.invalidate();
    tokio::time::timeout(Duration::from_secs(2), async {
        close_without_reply(&mut scoped).await;
        cancelled.notified().await;
    })
    .await
    .unwrap();
    assert!(scope.check(&grant).is_err());
    tokio::time::timeout(WAIT, b.server.shared.agent_usage.wait_for_read_capacity())
        .await
        .unwrap();

    let fresh_epoch = Epoch::new(id()).unwrap();
    let fresh_scope = service
        .scopes
        .open(&grant, &fresh_epoch, link.clone())
        .await
        .unwrap();
    let mut current = browser(&a, &fresh_scope).await;
    send(&mut current, request(4, METHOD, b_target.clone())).await;
    let current_page = reply(&mut current, 4).await;
    assert_eq!(current_page["result"]["session_id"], SESSION);
    assert_eq!(
        current_page["result"]["messages"][0]["text"],
        "Only this record at B"
    );

    service
        .relay
        .after_next_browser_check(move || fresh_epoch.invalidate());
    send(&mut current, request(5, METHOD, b_target)).await;
    close_without_reply(&mut current).await;
    assert!(fresh_scope.check(&grant).is_err());
    drop(local);
    a.finish().await;
    link.stop();
    assert!(wire.wait().await.complete);
    b.finish().await;
}

#[tokio::test]
async fn scoped_conversation_source_notifies_only_the_current_machine_socket() {
    const WATCH: &str = "agent_conversation_source_watch";
    let a = AgentHttpFixture::new().await;
    let b = AgentHttpFixture::new().await;
    let (_, a_target) = record(&a, "local text").await;
    let (_, b_target) = record(&b, "remote text").await;
    let grant = caller(&a);
    let (link, mut wire) = attach(&b).await;
    let service = a.server.shared.machines.get().unwrap();
    let scope = service
        .scopes
        .open(&grant, &Epoch::new(id()).unwrap(), link.clone())
        .await
        .unwrap();
    let mut peer = browser(&a, &scope).await;
    let subscription = id();
    let watch = |target: &Value, subscription| {
        json!({
            "workspace_id":target["workspace_id"],"pane_id":target["pane_id"],"run_id":target["run_id"],
            "subscription_id":subscription,
        })
    };
    send(&mut peer, request(12, WATCH, watch(&a_target, id()))).await;
    assert_eq!(
        reply(&mut peer, 12).await["error"]["code"],
        "agent_not_found"
    );
    send(
        &mut peer,
        request(13, WATCH, watch(&b_target, subscription)),
    )
    .await;
    assert_eq!(
        reply(&mut peer, 13).await["result"],
        json!({"subscription_id":subscription,"source":{"kind":"claude","session_id":SESSION}})
    );
    let changed_session = "new-b-current-session";
    prompt_reporter(&b, b.pane, b.run)
        .await
        .send(Event::Start {
            engine: Engine::Claude,
            session: SessionId::parse(changed_session).unwrap(),
            source: Source::Startup,
        })
        .await;
    assert_eq!(
        event(&mut peer).await,
        json!({"event":"agent_conversation_source_changed","subscription_id":subscription})
    );
    send(&mut peer, request(14, WATCH, watch(&b_target, id()))).await;
    assert_eq!(
        reply(&mut peer, 14).await["result"]["source"]["session_id"],
        changed_session
    );
    link.stop();
    close_without_reply(&mut peer).await;
    let _ = wire.wait().await;
    a.finish().await;
    b.finish().await;
}

fn fixture_summary_programs(f: &AgentHttpFixture, mode: &str) -> std::path::PathBuf {
    use std::{fs, os::unix::fs::PermissionsExt};
    let programs = f.root.join("bridge-summary-programs");
    fs::create_dir(&programs).unwrap();
    fs::write(programs.join("mode"), mode).unwrap();
    let executables = ["claude", "codex"].map(|name| {
        let path = programs.join(name);
        fs::write(
            &path,
            include_str!("../../../agent_summary/executor/fixture.py"),
        )
        .unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o700)).unwrap();
        path
    });
    f.server
        .shared
        .agent_summaries
        .fixture_programs(executables, programs.join("codex-home"));
    programs
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn scoped_conversation_source_cancels_the_b_generation_from_its_original_socket() {
    use crate::runtime::agent_summary::fixture_process_alive;
    use std::fs;
    const CANCEL: &str = "agent_summary_cancel";

    let a = AgentHttpFixture::new().await;
    let b = AgentHttpFixture::new().await;
    let (sources, mut target) = record(&b, "scoped cancellation fixture").await;
    b.server.shared.agent_usage.fixture_sources(sources);
    let programs = fixture_summary_programs(&b, "hang");
    target["settings"] = json!({"kind":"claude","model":"","effort":""});
    let grant = caller(&a);
    let (link, mut wire) = attach(&b).await;
    let service = a.server.shared.machines.get().unwrap();
    let scope = service
        .scopes
        .open(&grant, &Epoch::new(id()).unwrap(), link.clone())
        .await
        .unwrap();
    let mut owner = browser(&a, &scope).await;
    let mut sibling = browser(&a, &scope).await;
    send(&mut owner, request(41, "agent_summary", target.clone())).await;
    let pids: [u32; 2] = tokio::time::timeout(WAIT, async {
        loop {
            if let Ok(bytes) = fs::read(programs.join("processes")) {
                break serde_json::from_slice(&bytes).unwrap();
            }
            tokio::time::sleep(Duration::from_millis(15)).await;
        }
    })
    .await
    .unwrap();
    let cancellation = json!({"request_id":41});
    send(&mut sibling, request(42, CANCEL, cancellation.clone())).await;
    assert_eq!(
        reply(&mut sibling, 42).await["result"],
        json!({"cancelled":false})
    );
    assert!(pids.into_iter().all(fixture_process_alive));
    send(&mut owner, request(43, CANCEL, cancellation)).await;
    assert_eq!(
        reply(&mut owner, 41).await["error"]["code"],
        "agent_cancelled"
    );
    assert_eq!(
        reply(&mut owner, 43).await["result"],
        json!({"cancelled":true})
    );
    tokio::time::timeout(WAIT, async {
        while pids.into_iter().any(fixture_process_alive) {
            tokio::time::sleep(Duration::from_millis(15)).await;
        }
    })
    .await
    .unwrap();
    fs::write(programs.join("mode"), "normal").unwrap();
    let response = tokio::time::timeout(WAIT, async {
        for id in 50.. {
            send(&mut owner, request(id, "agent_summary", target.clone())).await;
            let response = reply(&mut owner, id).await;
            if response["error"]["code"] != "capacity" {
                return response;
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
        unreachable!()
    })
    .await
    .unwrap();
    assert_eq!(response["result"]["text"], "要約結果", "{response}");
    link.stop();
    close_without_reply(&mut owner).await;
    let _ = wire.wait().await;
    a.finish().await;
    b.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn summary_runner_bridge_cannot_complete_a_success_after_the_first_physical_bytes() {
    use futures_util::SinkExt;
    use tokio_tungstenite::tungstenite::Message;

    let a = AgentHttpFixture::new().await;
    let b = AgentHttpFixture::new().await;
    let (sources, mut target) = record(&b, "first physical frame").await;
    b.server.shared.agent_usage.fixture_sources(sources);
    fixture_summary_programs(&b, "large-success");
    let grant = caller(&a);
    let (link, mut owner) = attach(&b).await;
    let scope = a
        .server
        .shared
        .machines
        .get()
        .unwrap()
        .scopes
        .open(&grant, &Epoch::new(id()).unwrap(), link.clone())
        .await
        .unwrap();
    let stream = scope.open(&grant, ChannelKind::Ws).await.unwrap();
    let request = protocol(
        "ws://machine.invalid/api/v1/ws"
            .into_client_request()
            .unwrap(),
    );
    let (mut wire, _) = tokio_tungstenite::client_async(request, stream)
        .await
        .unwrap();
    let welcome = wire.next().await.unwrap().unwrap();
    let welcome: Value = serde_json::from_str(welcome.to_text().unwrap()).unwrap();
    assert_eq!(welcome["event"], "welcome");
    let mut sibling = browser(&a, &scope).await;

    target["settings"] = json!({"kind":"claude","model":"fixture-model","effort":"medium"});
    wire.send(Message::Text(
        json!({
            "id":1,"method":"agent_summary","params":target,
        })
        .to_string()
        .into(),
    ))
    .await
    .unwrap();
    let mut raw = wire.into_inner();
    let mut header = [0; 10];
    let mut prefix = [0; 128];
    tokio::time::timeout(WAIT, async {
        raw.read_exact(&mut header).await.unwrap();
        raw.read_exact(&mut prefix).await.unwrap();
    })
    .await
    .unwrap();
    assert_eq!(header[..2], [0x81, 127]);
    let length = u64::from_be_bytes(header[2..].try_into().unwrap());
    assert!(length > sodashitsu_machines::limits::CREDIT as u64);
    assert!(String::from_utf8_lossy(&prefix).starts_with("{\"id\":1,\"result\":"));

    prompt_reporter(&b, b.pane, b.run)
        .await
        .send(Event::Start {
            engine: Engine::Claude,
            session: SessionId::parse("source-changed-after-frame-start").unwrap(),
            source: Source::Startup,
        })
        .await;
    let mut tail = Vec::new();
    let _ = tokio::time::timeout(WAIT, raw.read_to_end(&mut tail))
        .await
        .unwrap();
    assert!(
        (prefix.len() + tail.len()) < length as usize,
        "completed a full frame after the current source changed"
    );
    send(
        &mut sibling,
        pane_questions::request(1, "ping", Value::Null),
    )
    .await;
    assert_eq!(reply(&mut sibling, 1).await["result"], json!({"pong":true}));
    link.stop();
    let _ = owner.wait().await;
    a.finish().await;
    b.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn model_catalog_bridge_reads_only_the_serving_machine_and_drops_retired_results() {
    use std::os::unix::fs::PermissionsExt;

    fn cache(fixture: &AgentHttpFixture, name: &str) -> std::path::PathBuf {
        let home = fixture.root.join("model-catalog");
        std::fs::create_dir(&home).unwrap();
        std::fs::write(
            home.join("models_cache.json"),
            json!({"models":[{"slug":name,"display_name":name,"supported_reasoning_levels":[]}]})
                .to_string(),
        )
        .unwrap();
        home
    }

    fn location(fixture: &AgentHttpFixture, engine: &str) -> Value {
        json!({"workspace_id":fixture.workspace,"pane_id":fixture.pane,
            "run_id":fixture.run,"kind":engine})
    }

    let a = AgentHttpFixture::new().await;
    let b = AgentHttpFixture::new().await;
    let a_home = cache(&a, "only-a");
    let b_home = cache(&b, "only-b");
    let (records, conversation_target) = record(&b, "B remains readable during catalog work").await;
    b.server.shared.agent_usage.fixture_sources(records);
    let claude = b_home.join("claude-fixture");
    let started = b_home.join("initialized");
    let release = b_home.join("release");
    std::fs::write(
        &claude,
        r#"#!/usr/bin/python3
import json, os, sys, time
from pathlib import Path
from subprocess import Popen
home = Path(__file__).parent
request = json.loads(sys.stdin.readline())
assert request['request']['subtype'] == 'initialize'
child = Popen(['/usr/bin/sleep', '30'])
(home / 'initialized').write_text(str(child.pid))
while not (home / 'release').exists():
    time.sleep(0.01)
print(json.dumps({'type':'control_response','response':{'request_id':request['request_id'],
    'subtype':'success','response':{'models':[{'value':'old-catalog'}]}}}), flush=True)
sys.stdin.readline()
"#,
    )
    .unwrap();
    std::fs::set_permissions(&claude, std::fs::Permissions::from_mode(0o700)).unwrap();
    a.server
        .shared
        .agent_summaries
        .catalog
        .set_fixture(a_home.join("unused"), a_home);
    b.server
        .shared
        .agent_summaries
        .catalog
        .set_fixture(claude, b_home);

    const CATALOG: &str = "agent_summary_models";
    let grant = caller(&a);
    let (link, mut wire) = attach(&b).await;
    let scopes = &a.server.shared.machines.get().unwrap().scopes;
    let epoch = Epoch::new(id()).unwrap();
    let scope = scopes.open(&grant, &epoch, link.clone()).await.unwrap();
    let mut remote = browser(&a, &scope).await;
    let mut upgrade = protocol(
        format!("ws://{}/api/v1/ws", a.server.address())
            .into_client_request()
            .unwrap(),
    );
    for (name, value) in [("cookie", a.cookie.as_str()), ("origin", &a.server.url())] {
        upgrade.headers_mut().insert(name, value.parse().unwrap());
    }
    let (mut local, _) = tokio_tungstenite::connect_async(upgrade).await.unwrap();
    assert_eq!(event(&mut local).await["event"], "welcome");
    send(&mut local, request(1, CATALOG, location(&a, "codex"))).await;
    let local_options = reply(&mut local, 1).await;
    assert_eq!(local_options["result"]["source"], "local-cache");
    assert_eq!(local_options["result"]["models"][0]["id"], "only-a");
    send(&mut remote, request(2, CATALOG, location(&a, "codex"))).await;
    assert_eq!(
        reply(&mut remote, 2).await["error"]["code"],
        "agent_not_found"
    );
    send(&mut remote, request(3, CATALOG, location(&b, "codex"))).await;
    let remote_options = reply(&mut remote, 3).await;
    assert_eq!(
        remote_options["result"]["source"], "local-cache",
        "{remote_options}"
    );
    assert_eq!(remote_options["result"]["models"][0]["id"], "only-b");
    send(&mut remote, request(4, CATALOG, location(&b, "claude"))).await;
    let child = tokio::time::timeout(WAIT, async {
        loop {
            if let Ok(text) = std::fs::read_to_string(&started)
                && let Ok(pid) = text.parse::<u32>()
            {
                break pid;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .unwrap();
    send(&mut remote, request(6, METHOD, conversation_target)).await;
    assert_eq!(
        reply(&mut remote, 6).await["result"]["messages"][0]["text"],
        "B remains readable during catalog work"
    );
    assert!(crate::runtime::agent_summary::fixture_process_alive(child));
    epoch.invalidate();
    close_without_reply(&mut remote).await;
    std::fs::write(release, "").unwrap();
    tokio::time::timeout(WAIT, async {
        while crate::runtime::agent_summary::fixture_process_alive(child) {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .unwrap();
    let fresh = scopes
        .open(&grant, &Epoch::new(id()).unwrap(), link.clone())
        .await
        .unwrap();
    let mut current = browser(&a, &fresh).await;
    send(&mut current, request(5, CATALOG, location(&b, "codex"))).await;
    assert_eq!(
        reply(&mut current, 5).await["result"]["models"][0]["id"],
        "only-b"
    );
    link.stop();
    let _ = wire.wait().await;
    a.finish().await;
    b.finish().await;
}
