use serde_json::{Value, json};
use sodashitsu_extension_package::Manifest;
use std::path::Path;
use std::process::Stdio;
use tempfile::TempDir;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::process::Command;
use uuid::Uuid;

#[test]
fn native_manifest_parses_and_validates() {
    let manifest_path = Path::new(env!("CARGO_MANIFEST_DIR")).join("soda-plugin.json");
    let bytes = std::fs::read(&manifest_path).expect("read soda-plugin.json");
    let manifest = Manifest::parse(&bytes)
        .expect("manifest must pass sodashitsu-extension-package validation");
    assert_eq!(manifest.id(), "aidev");
    assert_eq!(manifest.version(), "0.1.0");
    assert_eq!(manifest.kind(), "native");
    assert_eq!(manifest.entry(), "soda-plugin-aidev");
}

#[tokio::test]
async fn binary_ndjson_handshake_registers_19_operations_and_handles_app_call() {
    let bin = env!("CARGO_BIN_EXE_soda-plugin-aidev");
    let proj = TempDir::new().unwrap();
    std::fs::create_dir_all(proj.path().join(".aidev/works/20261001-demo")).unwrap();
    std::fs::write(
        proj.path().join(".aidev/works/20261001-demo/state.yml"),
        "current: coding\nmode: autonomous\n",
    )
    .unwrap();
    std::fs::write(proj.path().join(".aidev/current"), "20261001-demo\n").unwrap();

    let mut child = Command::new(bin)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true)
        .spawn()
        .expect("spawn soda-plugin-aidev");

    let mut stdin = child.stdin.take().unwrap();
    let stdout = child.stdout.take().unwrap();
    let mut lines = BufReader::new(stdout).lines();

    let run_id = Uuid::new_v4();
    let pane_id = Uuid::new_v4();
    let instance_id = Uuid::new_v4();
    let tab_id = Uuid::new_v4();
    let ws_id = Uuid::new_v4();

    // Send ext.hello per Sodashitsu Rust SDK protocol
    let hello = json!({
        "type": "ext.hello",
        "v": 1,
        "runId": run_id.to_string(),
        "extension": { "scope": "user", "id": "aidev" },
        "allow": ["script-html", "agent-start"],
        "onUnresponsive": "pass",
        "methods": [
            "ext.features",
            "ext.panes",
            "display.set",
            "display.send",
            "display.close",
            "app.register",
            "app.result"
        ],
        "events": ["ext.panes", "app.call", "display.action", "display.closed"],
        "display": {
            "features": ["panel", "band", "html", "markdown", "script-html"],
            "scriptEnabled": true,
            "limits": {}
        },
        "limits": {
            "lineBytes": 4194304,
            "requestsPerSec": 100,
            "inputBytesPerSec": 8388608,
            "outQueueLines": 64,
            "displays": 32,
            "displayBytes": 262144
        }
    });
    stdin
        .write_all(format!("{hello}\n").as_bytes())
        .await
        .unwrap();
    stdin.flush().await.unwrap();

    // Expect app.register request
    let line1 = lines.next_line().await.unwrap().expect("app.register line");
    let req1: Value = serde_json::from_str(&line1).unwrap();
    assert_eq!(req1["method"], "app.register");
    assert_eq!(req1["params"]["operations"].as_array().unwrap().len(), 19);
    let reg_version = Uuid::new_v4();
    let reply1 = json!({
        "type": "ext.result",
        "id": req1["id"],
        "ok": true,
        "result": { "key": "user:aidev", "version": reg_version.to_string() }
    });
    stdin
        .write_all(format!("{reply1}\n").as_bytes())
        .await
        .unwrap();
    stdin.flush().await.unwrap();

    // Expect ext.panes request
    let line2 = lines.next_line().await.unwrap().expect("ext.panes line");
    let req2: Value = serde_json::from_str(&line2).unwrap();
    assert_eq!(req2["method"], "ext.panes");
    let panes = json!([{
        "id": pane_id.to_string(),
        "tabId": tab_id.to_string(),
        "workspaceId": ws_id.to_string(),
        "projectDir": proj.path().to_string_lossy(),
        "content": {
            "kind": "app",
            "binding": {
                "extension_key": "user:aidev",
                "id": instance_id.to_string()
            }
        },
        "views": []
    }]);
    let reply2 = json!({
        "type": "ext.result",
        "id": req2["id"],
        "ok": true,
        "result": panes
    });
    stdin
        .write_all(format!("{reply2}\n").as_bytes())
        .await
        .unwrap();
    stdin.flush().await.unwrap();

    // Respond to initial display.set calls (aidev + aidev-terminal)
    for _ in 0..2 {
        let line = lines.next_line().await.unwrap().expect("display.set line");
        let req: Value = serde_json::from_str(&line).unwrap();
        assert_eq!(req["method"], "display.set");
        let reply = json!({
            "type": "ext.result",
            "id": req["id"],
            "ok": true,
            "result": { "display": { "id": Uuid::new_v4().to_string(), "version": 1 } }
        });
        stdin
            .write_all(format!("{reply}\n").as_bytes())
            .await
            .unwrap();
        stdin.flush().await.unwrap();
    }

    // Send app.call for works-list
    let call_id = Uuid::new_v4();
    let app_call = json!({
        "type": "app.call",
        "call_id": call_id.to_string(),
        "operation": "works-list",
        "params": {},
        "target": {
            "workspace_id": ws_id.to_string(),
            "tab_id": tab_id.to_string(),
            "pane_id": pane_id.to_string(),
            "instance_id": instance_id.to_string(),
            "run_id": run_id.to_string(),
            "registration_version": reg_version.to_string(),
            "extension_key": "user:aidev"
        }
    });
    stdin
        .write_all(format!("{app_call}\n").as_bytes())
        .await
        .unwrap();
    stdin.flush().await.unwrap();

    // Expect app.result
    let line_res = lines.next_line().await.unwrap().expect("app.result line");
    let req_res: Value = serde_json::from_str(&line_res).unwrap();
    assert_eq!(req_res["method"], "app.result");
    assert_eq!(req_res["params"]["call_id"], call_id.to_string());
    assert_eq!(req_res["params"]["ok"], true);
    let works = req_res["params"]["result"]["works"].as_array().unwrap();
    assert_eq!(works.len(), 1);
    assert_eq!(works[0]["slug"], "20261001-demo");

    // Acknowledge app.result and close stdin for clean shutdown
    let ack = json!({
        "type": "ext.result",
        "id": req_res["id"],
        "ok": true,
        "result": {}
    });
    stdin
        .write_all(format!("{ack}\n").as_bytes())
        .await
        .unwrap();
    stdin.flush().await.unwrap();
    drop(stdin);

    let status = tokio::time::timeout(std::time::Duration::from_secs(5), child.wait())
        .await
        .expect("process should exit cleanly")
        .unwrap();
    assert!(status.success(), "expected clean exit, got {status}");
}
