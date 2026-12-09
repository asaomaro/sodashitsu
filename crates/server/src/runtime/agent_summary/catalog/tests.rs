use super::*;
use serde_json::{Value, json};
use std::{
    fs,
    os::unix::{
        fs::{PermissionsExt, symlink},
        net::{UnixListener, UnixStream},
    },
    path::Path,
};
use tokio_tungstenite::tungstenite::{Message, accept};

// These tests share the production-wide two-channel admission limit.
use super::codex::TEST_CONTROL_LOCK as CODEX_CHANNEL_TEST;

fn encoded(options: Options) -> Value {
    serde_json::to_value(options).unwrap()
}

fn executable(path: &Path, script: &str) {
    fs::write(path, script).unwrap();
    fs::set_permissions(path, fs::Permissions::from_mode(0o700)).unwrap();
}

fn control_fixture(home: &Path) -> UnixListener {
    fs::set_permissions(home, fs::Permissions::from_mode(0o700)).unwrap();
    let control = home.join("app-server-control");
    let daemon = home.join("app-server-daemon");
    fs::create_dir(&control).unwrap();
    fs::create_dir(&daemon).unwrap();
    let socket = home.join("codex-control.sock");
    let listener = UnixListener::bind(&socket).unwrap();
    fs::set_permissions(&socket, fs::Permissions::from_mode(0o600)).unwrap();
    listener.set_nonblocking(true).unwrap();
    symlink(&socket, control.join("app-server-control.sock")).unwrap();
    fs::write(
        daemon.join("daemon.pid"),
        json!({"pid":std::process::id()}).to_string(),
    )
    .unwrap();
    listener
}

fn accept_fixture(listener: &UnixListener) -> UnixStream {
    let deadline = Instant::now() + Duration::from_secs(4);
    let stream = loop {
        match listener.accept() {
            Ok((stream, _)) => break stream,
            Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                assert!(Instant::now() < deadline, "the consumer did not connect");
                std::thread::sleep(Duration::from_millis(10));
            }
            Err(error) => panic!("{error}"),
        }
    };
    stream.set_nonblocking(false).unwrap();
    stream
        .set_read_timeout(Some(Duration::from_secs(4)))
        .unwrap();
    stream
}

#[tokio::test]
async fn model_catalog_claude_sends_only_initialize_and_reads_effort_metadata() {
    let root = tempfile::tempdir().unwrap();
    let claude = root.path().join("claude");
    executable(
        &claude,
        r#"#!/usr/bin/python3
import json, os, sys
from pathlib import Path
assert Path.cwd() == Path(os.environ['HOME']) == Path(os.environ['CLAUDE_CONFIG_DIR'])
assert Path.cwd().stat().st_mode & 0o077 == 0
assert not set(os.environ).intersection(['SODA_SESSION','SODACTL_TEST_CATALOG','CODEX_THREAD_ID'])
assert '--no-session-persistence' in sys.argv
assert sys.argv[sys.argv.index('--tools') + 1] == ''
assert '--strict-mcp-config' in sys.argv
req = json.loads(sys.stdin.readline())
assert req == dict(type='control_request', request_id='sodashitsu-model-options', request=dict(subtype='initialize'))
Path(__file__).with_name('initialized').write_text('1')
print(json.dumps(dict(type='control_response', response=dict(request_id=req['request_id'], subtype='success',
    response=dict(models=[
        dict(value='model-a', displayName='Example\nmodel', supportsEffort=True,
             supportedEffortLevels=['low', 'xhigh', 'xhigh', 'invalid']),
        dict(value='model-b', supportsEffort=False, supportedEffortLevels=['high']),
    ])))), flush=True)
assert not sys.stdin.readline(), 'unexpected prompt or session request'
"#,
    );
    let catalog = Catalog::default();
    catalog.set_fixture(claude, root.path().join("unused"));
    let options = encoded(catalog.read(Engine::Claude).await.unwrap());
    assert_eq!(options["kind"], "claude");
    assert!(options["checked_at_ms"].as_u64().unwrap() > 0);
    assert_eq!(options["source"], "cli");
    assert_eq!(
        options["models"],
        json!([
            {"id":"model-a","label":"Example model","efforts":["low","xhigh"]},
            {"id":"model-b","label":"model-b","efforts":[]},
        ])
    );
    assert_eq!(
        fs::read_to_string(root.path().join("initialized")).unwrap(),
        "1"
    );
}

#[tokio::test]
async fn model_catalog_codex_existing_socket_uses_only_bounded_read_requests() {
    let _test_channel = CODEX_CHANNEL_TEST.lock().await;
    let root = tempfile::tempdir().unwrap();
    let home = root.path();
    let listener = control_fixture(home);
    let peer = tokio::task::spawn_blocking(move || {
        let stream = accept_fixture(&listener);
        let mut socket = accept(stream).unwrap();
        let init: Value = serde_json::from_str(socket.read().unwrap().to_text().unwrap()).unwrap();
        assert_eq!(init["method"], "initialize");
        socket
            .send(Message::Text(
                json!({"id":init["id"],"result":{"userAgent":"fixture"}})
                    .to_string()
                    .into(),
            ))
            .unwrap();
        let initialized: Value =
            serde_json::from_str(socket.read().unwrap().to_text().unwrap()).unwrap();
        assert_eq!(initialized, json!({"method":"initialized","params":{}}));
        for (index, (cursor, result)) in [
            (None, json!({"nextCursor":"next","data":[
                {"model":"live-a","displayName":"Live A","supportedReasoningEfforts":[{"reasoningEffort":"high"}]},
                {"model":"hidden","hidden":true}
            ]})),
            (Some("next"), json!({"nextCursor":null,"data":[
                {"model":"live-a","displayName":"Duplicate","supportedReasoningEfforts":[]},
                {"model":"live-b","displayName":"Live B","supportedReasoningEfforts":[{"reasoningEffort":"ultra"}]}
            ]})),
        ].into_iter().enumerate() {
            let row: Value = serde_json::from_str(socket.read().unwrap().to_text().unwrap()).unwrap();
            assert_eq!(row["method"], "model/list");
            assert_eq!(row["params"]["limit"], 128);
            assert_eq!(row["params"]["includeHidden"], false);
            assert_eq!(row["params"]["cursor"].as_str(), cursor);
            assert_eq!(row["id"], index + 2);
            socket.send(Message::Text(json!({"id":row["id"],"result":result}).to_string().into())).unwrap();
        }
        // The consumer drops its private channel after the last page.
        assert!(socket.read().is_err());
    });
    let catalog = Catalog::default();
    catalog.set_fixture(home.join("must-not-start"), home.to_owned());
    let result = encoded(catalog.read(Engine::Codex).await.unwrap());
    assert_eq!(result["source"], "cli", "{result}");
    assert_eq!(
        result["models"],
        json!([
            {"id":"live-a","label":"Live A","efforts":["high"]},
            {"id":"live-b","label":"Live B","efforts":["ultra"]},
        ])
    );
    peer.await.unwrap();
}

#[tokio::test]
async fn model_catalog_codex_cache_is_machine_local_bounded_and_nofollow() {
    let _test_channel = CODEX_CHANNEL_TEST.lock().await;
    let local = tempfile::tempdir().unwrap();
    let other = tempfile::tempdir().unwrap();
    let cache = |slug| {
        json!({"models":[
        {"slug":slug,"display_name":"Saved model","supported_reasoning_levels":[{"effort":"medium"}]},
        {"slug":"hidden","visibility":"hide"},
    ]}).to_string()
    };
    let local_cache = local.path().join("models_cache.json");
    let other_cache = other.path().join("models_cache.json");
    fs::write(&local_cache, cache("local")).unwrap();
    fs::write(&other_cache, cache("another-machine")).unwrap();
    let catalog = Catalog::default();
    catalog.set_fixture(local.path().join("must-not-start"), local.path().to_owned());
    let options = encoded(catalog.read(Engine::Codex).await.unwrap());
    assert_eq!(options["source"], "local-cache");
    assert_eq!(
        options["models"],
        json!([{"id":"local","label":"Saved model","efforts":["medium"]}])
    );
    fs::set_permissions(&local_cache, fs::Permissions::from_mode(0o666)).unwrap();
    assert_eq!(
        encoded(catalog.read(Engine::Codex).await.unwrap())["source"],
        "unavailable"
    );
    fs::set_permissions(&local_cache, fs::Permissions::from_mode(0o600)).unwrap();
    fs::write(&local_cache, vec![b' '; MAX_BYTES + 1]).unwrap();
    assert_eq!(
        encoded(catalog.read(Engine::Codex).await.unwrap())["source"],
        "unavailable"
    );
    fs::rename(&local_cache, local.path().join("oversized")).unwrap();
    symlink(other_cache, &local_cache).unwrap();
    let options = encoded(catalog.read(Engine::Codex).await.unwrap());
    assert_eq!(options["source"], "unavailable");
    assert_eq!(options["models"], json!([]));
}

#[tokio::test]
async fn model_catalog_claude_bounds_output_and_reaps_the_deadline_child() {
    let root = tempfile::tempdir().unwrap();
    let executable_path = root.path().join("claude");
    executable(
        &executable_path,
        r#"#!/usr/bin/python3
import sys
sys.stdin.readline()
sys.stderr.buffer.write(b'x' * (2 * 1024 * 1024 + 65536))
sys.stderr.flush()
"#,
    );
    let catalog = Catalog::default();
    catalog.set_fixture(executable_path.clone(), root.path().join("unused"));
    let before = Instant::now();
    let excess = encoded(catalog.read(Engine::Claude).await.unwrap());
    assert_eq!(excess["source"], "unavailable");
    assert!(before.elapsed() < MAX_TIME);
    executable(
        &executable_path,
        r#"#!/usr/bin/python3
import os, sys, time
from pathlib import Path
sys.stdin.readline()
Path(__file__).with_name('pid').write_text(str(os.getpid()))
time.sleep(60)
"#,
    );
    let before = Instant::now();
    let timed_out = encoded(catalog.read(Engine::Claude).await.unwrap());
    assert_eq!(timed_out["source"], "unavailable");
    assert!(before.elapsed() >= MAX_TIME);
    let pid = fs::read_to_string(root.path().join("pid"))
        .unwrap()
        .parse::<u32>()
        .unwrap();
    tokio::time::timeout(Duration::from_secs(2), async {
        while crate::runtime::agent_summary::fixture_process_alive(pid) {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .unwrap();
}

#[tokio::test]
async fn model_catalog_codex_reserves_time_for_cache_after_slow_live_pages() {
    let _test_channel = CODEX_CHANNEL_TEST.lock().await;
    let root = tempfile::tempdir().unwrap();
    let home = root.path();
    let listener = control_fixture(home);
    fs::write(
        home.join("models_cache.json"),
        json!({
            "models":[{"slug":"fallback","display_name":"Fallback","supported_reasoning_levels":[]}]
        })
        .to_string(),
    )
    .unwrap();
    let peer = tokio::task::spawn_blocking(move || {
        let mut socket = accept(accept_fixture(&listener)).unwrap();
        let init: Value = serde_json::from_str(socket.read().unwrap().to_text().unwrap()).unwrap();
        std::thread::sleep(Duration::from_millis(2450));
        socket
            .send(Message::Text(
                json!({"id":init["id"],"result":{"userAgent":"slow"}})
                    .to_string()
                    .into(),
            ))
            .unwrap();
        socket.read().unwrap(); // initialized
        for cursor in ["first", "second"] {
            let page: Value =
                serde_json::from_str(socket.read().unwrap().to_text().unwrap()).unwrap();
            assert_eq!(page["method"], "model/list");
            std::thread::sleep(Duration::from_millis(2450));
            socket
                .send(Message::Text(
                    json!({"id":page["id"],"result":{"data":[],"nextCursor":cursor}})
                        .to_string()
                        .into(),
                ))
                .unwrap();
        }
        socket.read().unwrap(); // Third page receives no response.
        assert!(socket.read().is_err());
    });
    let catalog = Catalog::default();
    catalog.set_fixture(home.join("must-not-start"), home.to_owned());
    let started = Instant::now();
    let options = encoded(catalog.read(Engine::Codex).await.unwrap());
    assert!(started.elapsed() < MAX_TIME);
    assert_eq!(options["source"], "local-cache", "{options}");
    assert_eq!(options["models"][0]["id"], "fallback");
    peer.await.unwrap();
}

#[tokio::test]
async fn codex_child_status_only_reads_loaded_threads_and_never_infers_flags() {
    let _test_channel = CODEX_CHANNEL_TEST.lock().await;
    use sodashitsu_persist::operation::{OperationPool, Outcome};
    const PARENT: &str = "11111111-1111-4111-8111-111111111111";
    const FIRST: &str = "22222222-2222-4222-8222-222222222222";
    const SECOND: &str = "33333333-3333-4333-8333-333333333333";
    const THIRD: &str = "44444444-4444-4444-8444-444444444444";
    let home = tempfile::tempdir().unwrap();
    let listener = control_fixture(home.path());
    let peer = tokio::task::spawn_blocking(move || {
        let mut ws = accept(accept_fixture(&listener)).unwrap();
        let init: Value = serde_json::from_str(ws.read().unwrap().to_text().unwrap()).unwrap();
        assert_eq!(init["method"], "initialize");
        assert_eq!(
            init["params"]["clientInfo"]["name"],
            "sodashitsu-subagent-status"
        );
        ws.send(Message::Text(
            json!({"id":init["id"],"result":{"userAgent":"fixture"}})
                .to_string()
                .into(),
        ))
        .unwrap();
        let note: Value = serde_json::from_str(ws.read().unwrap().to_text().unwrap()).unwrap();
        assert_eq!(note["method"], "initialized");
        let loaded: Value = serde_json::from_str(ws.read().unwrap().to_text().unwrap()).unwrap();
        assert_eq!(loaded["method"], "thread/loaded/list");
        ws.send(Message::Text(
            json!({"id":loaded["id"],"result":{"data":[PARENT,FIRST,SECOND,THIRD]}})
                .to_string()
                .into(),
        ))
        .unwrap();
        for (id, status) in [
            (FIRST, json!({"type":"active","activeFlags":[]})),
            (SECOND, json!({"type":"idle"})),
            (THIRD, json!({"type":"active","activeFlags":["waiting"]})),
        ] {
            let request: Value =
                serde_json::from_str(ws.read().unwrap().to_text().unwrap()).unwrap();
            assert_eq!(request["method"], "thread/read");
            assert_eq!(
                request["params"],
                json!({"threadId":id,"includeTurns":false})
            );
            ws.send(Message::Text(
                json!({"id":request["id"],"result":{"thread":{"id":id,"status":status}}})
                    .to_string()
                    .into(),
            ))
            .unwrap();
        }
        assert!(ws.read().is_err()); // No mutations, discovery or model requests.
    });
    let path = home.path().to_owned();
    let operation = OperationPool::new()
        .start(Duration::from_secs(4), move |ctx| {
            Ok(codex::child_status(
                ctx,
                &path,
                PARENT,
                &[FIRST.into(), SECOND.into(), THIRD.into()],
            ))
        })
        .unwrap();
    match operation.wait().await {
        Outcome::Finished(Ok(states)) => assert_eq!(states, vec!["working", "idle", "unknown"]),
        other => panic!("{other:?}"),
    }
    peer.await.unwrap();
}

#[tokio::test]
async fn codex_child_status_rejects_daemon_replacement_and_does_not_discover_home() {
    let _test_channel = CODEX_CHANNEL_TEST.lock().await;
    use sodashitsu_persist::operation::{OperationPool, Outcome};
    const PARENT: &str = "11111111-1111-4111-8111-111111111111";
    const CHILD: &str = "22222222-2222-4222-8222-222222222222";
    let home = tempfile::tempdir().unwrap();
    let listener = control_fixture(home.path());
    let pid_file = home.path().join("app-server-daemon/daemon.pid");
    let peer = tokio::task::spawn_blocking(move || {
        let mut ws = accept(accept_fixture(&listener)).unwrap();
        let init: Value = serde_json::from_str(ws.read().unwrap().to_text().unwrap()).unwrap();
        ws.send(Message::Text(
            json!({"id":init["id"],"result":{"userAgent":"fixture"}})
                .to_string()
                .into(),
        ))
        .unwrap();
        let _ = ws.read().unwrap();
        let loaded: Value = serde_json::from_str(ws.read().unwrap().to_text().unwrap()).unwrap();
        ws.send(Message::Text(
            json!({"id":loaded["id"],"result":{"data":[PARENT,CHILD]}})
                .to_string()
                .into(),
        ))
        .unwrap();
        let read: Value = serde_json::from_str(ws.read().unwrap().to_text().unwrap()).unwrap();
        assert_eq!(read["method"], "thread/read");
        fs::write(pid_file, format!("{} ", json!({"pid":std::process::id()}))).unwrap();
        ws.send(Message::Text(
            json!({"id":read["id"],"result":{"thread":{"id":CHILD,"status":{"type":"idle"}}}})
                .to_string()
                .into(),
        ))
        .unwrap();
    });
    let path = home.path().to_owned();
    let absent = path.join("no-configured-home");
    let operation = OperationPool::new()
        .start(Duration::from_secs(4), move |ctx| {
            let missing = codex::child_status(ctx, &absent, PARENT, &[CHILD.into()]);
            let replaced = codex::child_status(ctx, &path, PARENT, &[CHILD.into()]);
            Ok((missing, replaced))
        })
        .unwrap();
    match operation.wait().await {
        Outcome::Finished(Ok((missing, replaced))) => {
            assert_eq!(missing, vec!["unknown"]);
            assert_eq!(replaced, vec!["unknown"]);
        }
        other => panic!("{other:?}"),
    }
    peer.await.unwrap();
}

#[tokio::test]
async fn codex_child_status_rejects_changed_socket_link() {
    let _test_channel = CODEX_CHANNEL_TEST.lock().await;
    use sodashitsu_persist::operation::{OperationPool, Outcome};
    const PARENT: &str = "11111111-1111-4111-8111-111111111111";
    const CHILD: &str = "22222222-2222-4222-8222-222222222222";
    let home = tempfile::tempdir().unwrap();
    let listener = control_fixture(home.path());
    let control = home
        .path()
        .join("app-server-control/app-server-control.sock");
    let other = home.path().join("replacement.sock");
    let replacement = UnixListener::bind(&other).unwrap();
    fs::set_permissions(&other, fs::Permissions::from_mode(0o600)).unwrap();
    let peer = tokio::task::spawn_blocking(move || {
        let _replacement = replacement;
        let mut ws = accept(accept_fixture(&listener)).unwrap();
        let init: Value = serde_json::from_str(ws.read().unwrap().to_text().unwrap()).unwrap();
        ws.send(Message::Text(
            json!({"id":init["id"],"result":{"userAgent":"fixture"}})
                .to_string()
                .into(),
        ))
        .unwrap();
        let _ = ws.read().unwrap();
        let loaded: Value = serde_json::from_str(ws.read().unwrap().to_text().unwrap()).unwrap();
        ws.send(Message::Text(
            json!({"id":loaded["id"],"result":{"data":[PARENT,CHILD]}})
                .to_string()
                .into(),
        ))
        .unwrap();
        let read: Value = serde_json::from_str(ws.read().unwrap().to_text().unwrap()).unwrap();
        fs::remove_file(&control).unwrap();
        symlink(other, control).unwrap();
        ws.send(Message::Text(
            json!({"id":read["id"],"result":{"thread":{"id":CHILD,"status":{"type":"idle"}}}})
                .to_string()
                .into(),
        ))
        .unwrap();
    });
    let path = home.path().to_owned();
    let operation = OperationPool::new()
        .start(Duration::from_secs(4), move |ctx| {
            Ok(codex::child_status(ctx, &path, PARENT, &[CHILD.into()]))
        })
        .unwrap();
    match operation.wait().await {
        Outcome::Finished(Ok(states)) => assert_eq!(states, vec!["unknown"]),
        other => panic!("{other:?}"),
    }
    peer.await.unwrap();
}

#[tokio::test]
async fn codex_empty_children_do_not_open_control_socket() {
    let _test_channel = CODEX_CHANNEL_TEST.lock().await;
    use sodashitsu_persist::operation::{OperationPool, Outcome};
    let home = tempfile::tempdir().unwrap();
    let listener = control_fixture(home.path());
    let path = home.path().to_owned();
    let operation = OperationPool::new()
        .start(Duration::from_secs(4), move |ctx| {
            Ok(codex::child_status(
                ctx,
                &path,
                "11111111-1111-4111-8111-111111111111",
                &[],
            ))
        })
        .unwrap();
    match operation.wait().await {
        Outcome::Finished(Ok(states)) => assert!(states.is_empty()),
        other => panic!("{other:?}"),
    }
    assert!(
        listener
            .accept()
            .is_err_and(|error| error.kind() == std::io::ErrorKind::WouldBlock)
    );
}

#[tokio::test]
async fn codex_direct_probe_rejects_parent_managed_child_and_never_sends_mutation() {
    use sodashitsu_persist::operation::{OperationPool, Outcome};
    let _test_channel = CODEX_CHANNEL_TEST.lock().await;
    const PARENT: &str = "11111111-1111-4111-8111-111111111111";
    const CHILD: &str = "22222222-2222-4222-8222-222222222222";
    let home = tempfile::tempdir().unwrap();
    let listener = control_fixture(home.path());
    let child_path = home.path().join("owned-child.jsonl");
    let observed_path = child_path.clone();
    let peer = tokio::task::spawn_blocking(move || {
        let mut ws = accept(accept_fixture(&listener)).unwrap();
        let init: Value = serde_json::from_str(ws.read().unwrap().to_text().unwrap()).unwrap();
        assert_eq!(init["method"], "initialize");
        assert_eq!(
            init["params"]["clientInfo"]["name"],
            "sodashitsu-subagent-input"
        );
        ws.send(Message::Text(
            json!({"id":init["id"],"result":{"userAgent":"fixture"}})
                .to_string()
                .into(),
        ))
        .unwrap();
        let note: Value = serde_json::from_str(ws.read().unwrap().to_text().unwrap()).unwrap();
        assert_eq!(note["method"], "initialized");
        let loaded: Value = serde_json::from_str(ws.read().unwrap().to_text().unwrap()).unwrap();
        assert_eq!(loaded["method"], "thread/loaded/list");
        ws.send(Message::Text(
            json!({"id":loaded["id"],"result":{"data":[PARENT,CHILD]}})
                .to_string()
                .into(),
        ))
        .unwrap();
        let read: Value = serde_json::from_str(ws.read().unwrap().to_text().unwrap()).unwrap();
        assert_eq!(read["method"], "thread/read");
        ws.send(Message::Text(json!({"id":read["id"],"result":{"thread":{"id":CHILD,"path":observed_path,"canAcceptDirectInput":false,"status":{"type":"idle"}}}}).to_string().into())).unwrap();
        assert!(ws.read().is_err());
    });
    let path = home.path().to_owned();
    let op = OperationPool::new()
        .start(Duration::from_secs(4), move |ctx| {
            Ok(codex::DirectChannel::open(ctx, &path)
                .and_then(|mut ch| ch.probe(PARENT, CHILD, &child_path))
                .is_none())
        })
        .unwrap();
    match op.wait().await {
        Outcome::Finished(Ok(rejected)) => assert!(rejected),
        other => panic!("{other:?}"),
    }
    peer.await.unwrap();
}

#[tokio::test]
async fn muse_catalog_keeps_owner_after_caller_abort_and_shares_pending_refresh() {
    const CHILD: &str = "SODA_TEST_MUSE_CATALOG_CACHE_CHILD";
    if std::env::var_os(CHILD).is_none() {
        let root = tempfile::tempdir().unwrap();
        let home = root.path().join("home");
        let bin = root.path().join("bin");
        fs::create_dir_all(&home).unwrap();
        fs::create_dir_all(&bin).unwrap();
        executable(
            &bin.join("muse"),
            r##"#!/usr/bin/python3
import json, os, sys, time
from pathlib import Path
root = Path(__file__).parent
assert sys.argv[1:] == ['serve', '--disable-shell', '--disable-write']
assert os.environ.get('MUSE_NO_AUTO_UPDATE') == '1'
assert os.environ.get('MUSE_LOGIN') == '0'
assert not any(k.startswith(('SODA_', 'SODACTL_')) for k in os.environ)
with (root / 'calls').open('a') as out:
    out.write('started\n')
request = json.loads(sys.stdin.readline())
assert request['id'] == 1 and request['method'] == 'initialize'
print(json.dumps({'jsonrpc':'2.0','id':1,'result':{}}), flush=True)
notice = json.loads(sys.stdin.readline())
assert notice['method'] == 'initialized' and notice['params'] == {}
request = json.loads(sys.stdin.readline())
assert request['id'] == 2 and request['method'] == 'model/list' and request['params'] == {}
(root / 'awaiting').write_text('1')
deadline = time.monotonic() + 7
while not (root / 'release').exists():
    if time.monotonic() >= deadline:
        raise TimeoutError('release not observed')
    time.sleep(0.01)
print(json.dumps({'jsonrpc':'2.0','id':2,'result':{'models':[{'modelId':'fixture-model','displayLabel':'Fixture','variants':['high']}]}}), flush=True)
"##,
        );
        let name = concat!(
            module_path!(),
            "::muse_catalog_keeps_owner_after_caller_abort_and_shares_pending_refresh"
        );
        let (_, name) = name.split_once("::").unwrap();
        let mut child = tokio::process::Command::new(std::env::current_exe().unwrap())
            .args(["--exact", name, "--test-threads=1"])
            .env(CHILD, root.path())
            .env("HOME", &home)
            .env("PATH", &bin)
            .env_remove("XDG_CONFIG_HOME")
            .env_remove("MUSE_AUTH_PATH")
            .kill_on_drop(true)
            .spawn()
            .unwrap();
        let status = tokio::time::timeout(Duration::from_secs(20), child.wait())
            .await
            .expect("isolated catalog test timed out")
            .unwrap();
        assert!(status.success(), "isolated catalog test failed: {status}");
        return;
    }

    let root = PathBuf::from(std::env::var_os(CHILD).unwrap());
    let bin = root.join("bin");
    let catalog = Catalog::default();
    let first_catalog = catalog.clone();
    let first =
        tokio::spawn(async move { first_catalog.read_refresh(RunnerKind::Muse, true).await });
    tokio::time::timeout(Duration::from_secs(5), async {
        while !bin.join("awaiting").exists() {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .expect("first metadata request did not reach model/list");
    first.abort();
    assert!(matches!(first.await, Err(error) if error.is_cancelled()));

    let second_catalog = catalog.clone();
    let (entered, started) = tokio::sync::oneshot::channel();
    let second = tokio::spawn(async move {
        let _ = entered.send(());
        second_catalog.read_refresh(RunnerKind::Muse, true).await
    });
    started.await.unwrap();
    assert!(
        !second.is_finished(),
        "second refresh should wait for the in-flight query"
    );
    assert_eq!(
        fs::read_to_string(bin.join("calls"))
            .unwrap()
            .lines()
            .count(),
        1
    );
    fs::write(bin.join("release"), b"1").unwrap();
    let options = tokio::time::timeout(Duration::from_secs(5), second)
        .await
        .unwrap()
        .unwrap()
        .unwrap();
    assert_eq!(
        encoded(options)["models"],
        json!([{"id":"fixture-model","label":"Fixture","efforts":["high"]}])
    );
    let cached = catalog.read_refresh(RunnerKind::Muse, false).await.unwrap();
    assert_eq!(encoded(cached)["source"], "cli");
    assert_eq!(
        fs::read_to_string(bin.join("calls"))
            .unwrap()
            .lines()
            .count(),
        1
    );
    let refreshed = tokio::time::timeout(
        Duration::from_secs(5),
        catalog.read_refresh(RunnerKind::Muse, true),
    )
    .await
    .unwrap()
    .unwrap();
    assert_eq!(encoded(refreshed)["models"][0]["id"], "fixture-model");
    assert_eq!(
        fs::read_to_string(bin.join("calls"))
            .unwrap()
            .lines()
            .count(),
        2
    );
}
