use serde_json::{Value, json};
use soda_plugin_aidev::agents::{
    AgentsManager, OpContext, PaneInfo, SodaCallOptions, SodaRunner, TaskCaller, launch_args,
    load_settings, read_ledger, session_id_ok, supervisor_name, worker_name,
};
use soda_plugin_aidev::data::BoxFuture;
use soda_plugin_aidev::{PluginError, Result, now_ms};
use std::collections::HashMap;
use std::path::Path;
use std::sync::Arc;
use tempfile::TempDir;
use tokio::sync::Mutex;
use uuid::Uuid;

struct MockSoda {
    calls: Arc<Mutex<Vec<Vec<String>>>>,
    handler: Arc<dyn Fn(&[String]) -> Result<Value> + Send + Sync>,
}

impl SodaRunner for MockSoda {
    fn call<'a>(
        &'a self,
        _root: &'a Path,
        args: Vec<String>,
        _opts: SodaCallOptions,
    ) -> BoxFuture<'a, Result<Value>> {
        let calls = self.calls.clone();
        let handler = self.handler.clone();
        Box::pin(async move {
            calls.lock().await.push(args.clone());
            handler(&args)
        })
    }
}

struct MockTaskCaller {
    calls: Arc<Mutex<Vec<(String, Value)>>>,
    states: Arc<Mutex<HashMap<String, Value>>>,
}

impl TaskCaller for MockTaskCaller {
    fn call<'a>(&'a self, method: &'a str, params: Value) -> BoxFuture<'a, Result<Value>> {
        let calls = self.calls.clone();
        let states = self.states.clone();
        let method = method.to_owned();
        Box::pin(async move {
            calls.lock().await.push((method.clone(), params.clone()));
            if method == "task.kinds" {
                return Ok(json!({
                    "kinds": [
                        { "kind": "claude", "available": true },
                        { "kind": "codex", "available": true }
                    ]
                }));
            }
            if method == "task.start" {
                let req_id = Uuid::new_v4().to_string();
                let s = json!({
                    "requestId": req_id,
                    "status": "pending",
                    "kind": params["kind"]
                });
                states.lock().await.insert(req_id, s.clone());
                return Ok(s);
            }
            let req_id = params["requestId"].as_str().unwrap_or("");
            let mut map = states.lock().await;
            let Some(s) = map.get_mut(req_id) else {
                return Err(PluginError::expected("request expired"));
            };
            if method == "task.status" {
                return Ok(s.clone());
            }
            if method == "task.prompt" {
                s["instruction"] = json!({ "state": "queued" });
                return Ok(s.clone());
            }
            Err(PluginError::expected(format!("unknown method {method}")))
        })
    }
}

#[test]
fn session_id_and_names_and_launch_args() {
    let valid_uuid = "11111111-1111-4111-8111-111111111111";
    let valid_bob = "0123456789abcdef0123456789abcdef";
    assert!(session_id_ok("claude", valid_uuid));
    assert!(session_id_ok("codex", valid_uuid));
    assert!(session_id_ok("copilot", valid_uuid));
    assert!(!session_id_ok("bob", valid_uuid));
    assert!(session_id_ok("bob", valid_bob));
    assert!(!session_id_ok("unknown", valid_uuid));

    let sup = supervisor_name("/proj/a");
    assert!(sup.starts_with("aidev-sup-"));
    assert!(sup.len() <= 32);
    let w = worker_name("/proj/a", "20261015-my-feature");
    assert!(w.starts_with("aidev-w-"));
    assert!(w.len() <= 32);

    let mut s = soda_plugin_aidev::agents::Settings::default();
    s.permission_mode = "acceptEdits".to_owned();
    s.codex_permission = "workspace-write".to_owned();

    assert_eq!(
        launch_args(&s, "claude", valid_uuid, false, "sonnet", "/proj"),
        vec![
            "--session-id",
            valid_uuid,
            "--model",
            "sonnet",
            "--permission-mode",
            "acceptEdits"
        ]
    );
    assert_eq!(
        launch_args(&s, "codex", valid_uuid, true, "gpt-5", "/proj"),
        vec![
            "resume",
            valid_uuid,
            "-C",
            "/proj",
            "-m",
            "gpt-5",
            "-s",
            "workspace-write",
            "-a",
            "on-request"
        ]
    );
    assert_eq!(
        launch_args(&s, "copilot", valid_uuid, true, "m1", "/proj"),
        vec![
            format!("--resume={valid_uuid}"),
            "--model".into(),
            "m1".into()
        ]
    );
    assert_eq!(
        launch_args(&s, "bob", valid_bob, true, "ignored-model", "/proj"),
        vec!["--resume", valid_bob]
    );
}

#[tokio::test]
async fn server_mode_supervisor_and_worker_lifecycle() {
    let dir = TempDir::new().unwrap();
    let calls = Arc::new(Mutex::new(Vec::new()));
    let soda = Arc::new(MockSoda {
        calls: calls.clone(),
        handler: Arc::new(|args| {
            let cmd = args.first().map(String::as_str).unwrap_or("");
            let sub = args.get(1).map(String::as_str).unwrap_or("");
            match (cmd, sub) {
                ("agent", "integrations") => Ok(json!({
                    "agents": {
                        "claude": { "installed": true, "needsUpdate": false, "cliDetected": true },
                        "codex": { "installed": true, "needsUpdate": false, "cliDetected": true },
                        "copilot": { "installed": false, "needsUpdate": false, "cliDetected": false },
                        "bob": { "installed": false, "needsUpdate": false, "cliDetected": false }
                    }
                })),
                ("snapshot", _) => Ok(json!({
                    "panes": [
                        { "id": "pane-1", "tabId": "tab-1", "virtual": false, "status": "running" }
                    ]
                })),
                ("pane", "split") => Ok(json!({
                    "pane": { "id": "pane-2", "tabId": "tab-1", "virtual": false }
                })),
                ("agent", "start") => {
                    let pane_idx = args.iter().position(|a| a == "--pane").unwrap() + 1;
                    let kind_idx = args.iter().position(|a| a == "--kind").unwrap() + 1;
                    Ok(json!({
                        "agent": {
                            "paneId": args[pane_idx],
                            "name": args[2],
                            "kind": args[kind_idx],
                            "instanceId": "inst-1",
                            "tabId": "tab-1"
                        }
                    }))
                }
                ("agent", "get") => Ok(json!({
                    "agent": {
                        "paneId": args[2],
                        "name": "aidev-sup",
                        "kind": "claude",
                        "instanceId": "inst-1",
                        "tabId": "tab-1"
                    }
                })),
                ("agent", "prompt") => Ok(json!({ "ok": true })),
                ("graph", "link") => Ok(json!({ "ok": true })),
                _ => Ok(json!({})),
            }
        }),
    });

    let mgr = AgentsManager::new(soda, None);
    let ctx = OpContext {
        root: dir.path().to_path_buf(),
        tab_id: "tab-1".to_owned(),
        workspace_id: "ws-1".to_owned(),
        pane_id: "app-pane".to_owned(),
        panes: Vec::new(),
    };

    let started = mgr
        .start_supervisor(dir.path(), &ctx, "", "", false)
        .await
        .unwrap();
    assert_eq!(started["status"], "started");
    let ledger = read_ledger(dir.path()).await.unwrap();
    let sup = ledger.supervisor.as_ref().unwrap();
    assert_eq!(sup.kind, "claude");
    assert_eq!(sup.pane_id, "pane-1");
    assert!(session_id_ok("claude", &sup.session_id));
    assert!(sup.pending.is_empty());

    // Starting supervisor again when stopped without fresh must reject because resumable
    assert!(
        mgr.start_supervisor(dir.path(), &ctx, "", "", false)
            .await
            .is_err()
    );

    // With supervisor alive in ctx.panes, start a worker
    let mut ctx_live = ctx.clone();
    ctx_live.panes.push(PaneInfo {
        id: "pane-1".to_owned(),
        tab_id: "tab-1".to_owned(),
        workspace_id: "ws-1".to_owned(),
        project_dir: dir.path().to_string_lossy().to_string(),
        virtual_pane: false,
        agent: Some("claude".to_owned()),
        agent_state: Some("idle".to_owned()),
        label: String::new(),
    });
    let w = mgr
        .start_worker(
            dir.path(),
            &ctx_live,
            "20261015-feat",
            "実装して",
            "",
            "",
            false,
        )
        .await
        .unwrap();
    assert_eq!(w["status"], "started");
    assert_eq!(w["slug"], "20261015-feat");

    // Report from worker (question relays to supervisor)
    let rep = mgr
        .report_worker(
            dir.path(),
            &ctx_live,
            "20261015-feat",
            "question",
            "確認してください",
        )
        .await
        .unwrap();
    assert_eq!(rep["status"], "recorded");
    assert_eq!(rep["relayed"], true);
}

#[tokio::test]
async fn operator_mode_lifecycle_never_calls_local_sodactl() {
    let dir = TempDir::new().unwrap();
    let local_calls = Arc::new(Mutex::new(Vec::new()));
    let soda = Arc::new(MockSoda {
        calls: local_calls.clone(),
        handler: Arc::new(|_| Err(PluginError::expected("B CLI must not run"))),
    });
    let task_calls = Arc::new(Mutex::new(Vec::new()));
    let states = Arc::new(Mutex::new(HashMap::new()));
    let tc = Arc::new(MockTaskCaller {
        calls: task_calls.clone(),
        states: states.clone(),
    });
    let mgr = AgentsManager::new(soda, Some(tc));
    let ctx = OpContext {
        root: dir.path().to_path_buf(),
        tab_id: "app-tab".to_owned(),
        workspace_id: "workspace".to_owned(),
        pane_id: "app".to_owned(),
        panes: Vec::new(),
    };

    mgr.save_settings(dir.path(), &json!({ "execution": "operator" }))
        .await
        .unwrap();
    assert_eq!(load_settings(dir.path()).await.execution, "operator");

    // Reject unsupported kind or model in operator mode
    assert!(
        mgr.save_settings(dir.path(), &json!({ "workerKind": "bob" }))
            .await
            .is_err()
    );
    assert!(
        mgr.start_supervisor(dir.path(), &ctx, "", "some-model", false)
            .await
            .is_err()
    );

    let kinds = mgr.available_kinds(dir.path(), None).await.unwrap();
    assert_eq!(kinds.available, vec!["claude", "codex"]);

    let r = mgr
        .start_supervisor(dir.path(), &ctx, "codex", "", false)
        .await
        .unwrap();
    assert_eq!(r["status"], "pending");
    let req_id = r["supervisor"]["requestId"].as_str().unwrap().to_owned();

    // Duplicate start while pending returns already without calling task.start again
    let r2 = mgr
        .start_supervisor(dir.path(), &ctx, "codex", "", false)
        .await
        .unwrap();
    assert_eq!(r2["status"], "already");
    assert_eq!(
        task_calls
            .lock()
            .await
            .iter()
            .filter(|(m, _)| m == "task.start")
            .count(),
        1
    );

    // Mark supervisor online
    {
        let mut map = states.lock().await;
        let s = map.get_mut(&req_id).unwrap();
        s["status"] = json!("launched");
        s["connection"] = json!("online");
        s["agent"] = json!({
            "paneId": "A-pane",
            "state": "idle",
            "updatedAt": now_ms()
        });
    }
    let ov = mgr.overview(dir.path(), &[], 60).await.unwrap();
    assert!(ov.supervisor.unwrap().alive);

    let p = mgr
        .prompt_supervisor(dir.path(), &ctx, "接続先で続けて", "ui")
        .await
        .unwrap();
    assert_eq!(p["status"], "pending");

    let w = mgr
        .start_worker(
            dir.path(),
            &ctx,
            "20261021-test",
            "仕様をまとめて",
            "codex",
            "",
            false,
        )
        .await
        .unwrap();
    assert_eq!(w["worker"]["execution"], "operator");
    assert!(
        mgr.resume_worker(dir.path(), &ctx, "20261021-test")
            .await
            .is_err()
    );
    assert_eq!(mgr.finish_done(dir.path(), &ctx).await.unwrap(), 0);
    assert!(
        mgr.related(dir.path(), &[], false)
            .await
            .unwrap()
            .is_empty()
    );
    assert_eq!(mgr.capture_sessions(dir.path()).await.unwrap(), 0);
    assert!(local_calls.lock().await.is_empty());
}
