//! Real Rust/Node peers. Run through scripts/smoke --extensions, which builds
//! the test-only native binary first. No fixture binary is shipped by the server.
use super::*;
fn native() -> PathBuf {
    let path = PathBuf::from(
        std::env::var_os("SODA_TEST_EXTENSION_BIN")
            .expect("run scripts/smoke --extensions to build the native test peer"),
    );
    assert!(path.is_absolute() && path.is_file());
    path
}
fn node() -> PathBuf {
    if let Some(path) = std::env::var_os("SODA_TEST_NODE") {
        return PathBuf::from(path);
    }
    std::env::split_paths(&std::env::var_os("PATH").unwrap())
        .map(|p| p.join("node"))
        .find(|p| p.is_absolute() && p.is_file())
        .expect("Node.js is required by this explicit integration smoke")
}
fn native_entry(id: &str) -> Value {
    json!({"id":id,"execution":{"kind":"native","program":native(),"args":["server"]}})
}
fn node_entry(id: &str, flood: bool) -> Value {
    let script = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures/process/server-extension.mjs")
        .canonicalize()
        .unwrap();
    json!({"id":id,"execution":{"kind":"javascript","script":script,"node":node(),"args":if flood {vec!["--flood"]} else {vec![]}}})
}
async fn logs(server: &ServerHandle, cookie: &str, key: &str) -> Value {
    let response = operation(server, cookie, "log", Some(json!({"key":key}))).await;
    assert_eq!(response.status(), 200);
    response.json().await.unwrap()
}
fn events(log: &Value) -> Vec<Value> {
    log["lines"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|v| serde_json::from_str(v.as_str().unwrap()).ok())
        .collect()
}
async fn verified(server: &ServerHandle, cookie: &str, key: &str) -> Vec<Value> {
    tokio::time::timeout(Duration::from_secs(6), async {
        loop {
            let events = events(&logs(server, cookie, key).await);
            if events.iter().any(|v| v["event"] == "verified") {
                return events;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .unwrap()
}
fn run(view: &Value, key: &str) -> Option<String> {
    view["extensions"]
        .as_array()
        .unwrap()
        .iter()
        .find(|v| v["key"] == key)
        .and_then(|v| v["run_id"].as_str())
        .map(str::to_owned)
}
async fn changed_run(server: &ServerHandle, cookie: &str, key: &str, old: &str) -> String {
    tokio::time::timeout(Duration::from_secs(6), async {
        loop {
            if let Some(id) = run(&list(server, cookie).await, key)
                && id != old
            {
                return id;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .unwrap()
}
async fn reload(server: &ServerHandle, cookie: &str) {
    // Busy is an explicit unaccepted attempt, never an automatic replay of an
    // accepted unknown outcome. Tests retry only this admission failure.
    tokio::time::timeout(Duration::from_secs(6), async {
        loop {
            let response = operation(server, cookie, "reload", None).await;
            if response.status() == 429 {
                tokio::time::sleep(Duration::from_millis(10)).await;
                continue;
            }
            assert_eq!(response.status(), 200);
            break;
        }
    })
    .await
    .unwrap()
}
fn pid(events: &[Value]) -> u64 {
    events.iter().find(|v| v["event"] == "ready").unwrap()["pid"]
        .as_u64()
        .unwrap()
}
async fn reaped(pid: u64) {
    tokio::time::timeout(Duration::from_secs(4), async {
        while PathBuf::from(format!("/proc/{pid}")).exists() {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    })
    .await
    .unwrap()
}
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn rust_and_node_peers_follow_panes_reloads_restart_cancellation_and_shutdown() {
    let root = Temp::new();
    root.registration(json!([native_entry("rust"), node_entry("node", false)]));
    let mut server = Server::start(root.config()).await.unwrap();
    let cookie = login(&mut server).await;
    ready(&server, &cookie).await;
    let native_events = verified(&server, &cookie, "user:rust").await;
    let node_events = verified(&server, &cookie, "user:node").await;
    for events in [&native_events, &node_events] {
        let event = events.iter().find(|e| e["event"] == "ready").unwrap();
        assert_eq!(event["url"], server.url());
        assert_eq!(event["cwd"], root.config().state_dir.to_str().unwrap());
        assert_eq!(event["home"], root.config().state_dir.to_str().unwrap());
    }
    let before = list(&server, &cookie).await;
    let rust_run = run(&before, "user:rust").unwrap();
    let node_run = run(&before, "user:node").unwrap();
    assert_ne!(rust_run, node_run);
    let response = client()
        .post(format!("{}/api/v1/workspaces", server.url()))
        .header("cookie", &cookie)
        .json(&json!({"cwd":root.0,"shell":"/bin/sh"}))
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), 201);
    let state: Value = client()
        .get(format!("{}/api/v1/state", server.url()))
        .header("cookie", &cookie)
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    let workspace = &state["snapshot"]["workspaces"][0];
    assert!(workspace.is_object());
    let pane = &workspace["tabs"][0]["panes"][0];
    for key in ["user:rust", "user:node"] {
        tokio::time::timeout(Duration::from_secs(6), async {
            loop {
                if events(&logs(&server, &cookie, key).await).iter().any(|e| {
                    e["event"] == "panes"
                        && e["panes"].as_array().is_some_and(|a| {
                            a.iter().any(|p| {
                                p["id"] == pane["id"] && p["workspaceId"] == workspace["id"]
                            })
                        })
                }) {
                    break;
                }
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
        })
        .await
        .unwrap();
    }
    // Cancel only after the controller has accepted and retired this exact run.
    let url = server.url();
    let auth = cookie.clone();
    let request = tokio::spawn(async move {
        loop {
            let response = client()
                .post(format!("{url}/api/v1/extensions/restart"))
                .header("cookie", &auth)
                .json(&json!({"key":"user:rust"}))
                .send()
                .await
                .unwrap();
            if response.status() != StatusCode::TOO_MANY_REQUESTS {
                return response;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    });
    tokio::time::timeout(Duration::from_secs(2), async {
        loop {
            let view = list(&server, &cookie).await;
            if view["extensions"].as_array().unwrap().iter().any(|e| {
                e["key"] == "user:rust"
                    && e["run_id"].is_null()
                    && e["last_exit"]["run_id"] == rust_run
            }) {
                break;
            }
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    })
    .await
    .unwrap();
    request.abort();
    let _ = request.await;
    let new_rust = changed_run(&server, &cookie, "user:rust", &rust_run).await;
    assert_eq!(
        run(&list(&server, &cookie).await, "user:node"),
        Some(node_run.clone())
    );
    reaped(pid(&native_events)).await;
    let mut replacement = verified(&server, &cookie, "user:rust").await;
    root.registration(json!([
        native_entry("rust"),
        node_entry("node", false),
        native_entry("added")
    ]));
    reload(&server, &cookie).await;
    let added = verified(&server, &cookie, "user:added").await;
    assert_eq!(
        run(&list(&server, &cookie).await, "user:rust"),
        Some(new_rust.clone())
    );
    let mut changed = native_entry("rust");
    changed["description"] = json!("updated registration");
    root.registration(json!([
        changed.clone(),
        node_entry("node", false),
        native_entry("added")
    ]));
    reload(&server, &cookie).await;
    changed_run(&server, &cookie, "user:rust", &new_rust).await;
    reaped(pid(&replacement)).await;
    replacement = verified(&server, &cookie, "user:rust").await;
    assert_eq!(
        run(&list(&server, &cookie).await, "user:node"),
        Some(node_run.clone())
    );
    root.registration(json!([changed, native_entry("added")]));
    reload(&server, &cookie).await;
    assert!(run(&list(&server, &cookie).await, "user:node").is_none());
    reaped(pid(&node_events)).await;
    let response = client()
        .delete(format!(
            "{}/api/v1/workspaces/{}",
            server.url(),
            workspace["id"].as_str().unwrap()
        ))
        .header("cookie", &cookie)
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), 200);
    for key in ["user:rust", "user:added"] {
        tokio::time::timeout(Duration::from_secs(5), async {
            loop {
                let entries = events(&logs(&server, &cookie, key).await);
                let last = entries.iter().rev().find(|e| e["event"] == "panes");
                if last.is_some_and(|e| e["panes"] == json!([])) {
                    break;
                }
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
        })
        .await
        .unwrap();
    }
    assert!(server.shutdown().await.unwrap().complete);
    reaped(pid(&replacement)).await;
    reaped(pid(&added)).await;
    Server::start(root.config())
        .await
        .unwrap()
        .shutdown()
        .await
        .unwrap();
}
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn logs_are_bounded_and_spawn_failure_does_not_stop_other_extensions() {
    let root = Temp::new();
    let mut absent = native_entry("missing");
    absent["execution"]["program"] = json!(root.0.join("absent"));
    root.registration(json!([node_entry("flood", true), absent]));
    let mut server = Server::start(root.config()).await.unwrap();
    let cookie = login(&mut server).await;
    ready(&server, &cookie).await;
    verified(&server, &cookie, "user:flood").await;
    let log = logs(&server, &cookie, "user:flood").await;
    assert_eq!(log["lines"].as_array().unwrap().len(), 200);
    assert!(log["dropped"].as_u64().unwrap() > 0);
    assert!(
        log["lines"]
            .as_array()
            .unwrap()
            .iter()
            .all(|v| v.as_str().unwrap().len() <= 4096)
    );
    let view = list(&server, &cookie).await;
    assert!(run(&view, "user:flood").is_some());
    assert!(
        view["extensions"]
            .as_array()
            .unwrap()
            .iter()
            .any(|v| v["key"] == "user:missing" && v["last_exit"]["reason"] == "spawn_failed")
    );
    server.shutdown().await.unwrap();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn project_extensions_require_current_approval_and_only_observe_their_root() {
    use sodashitsu_extension_host::{
        registration::{Document, Scope},
        trust::{self, Change},
    };
    let root = Temp::new();
    let project = root.0.join("project");
    let other = root.0.join("other");
    for path in [&project, &other] {
        std::fs::DirBuilder::new().mode(0o700).create(path).unwrap();
        std::fs::create_dir(path.join(".git")).unwrap();
        std::fs::write(path.join(".git/HEAD"), "ref: refs/heads/main\n").unwrap();
    }
    std::fs::DirBuilder::new()
        .mode(0o700)
        .create(project.join(".soda"))
        .unwrap();
    let config = project.join(".soda/extensions.json");
    let bytes = json!({"schema_version":1,"extensions":[native_entry("project")]}).to_string();
    std::fs::write(&config, &bytes).unwrap();
    std::fs::set_permissions(&config, std::fs::Permissions::from_mode(0o600)).unwrap();
    let registration = Document::parse(bytes.as_bytes(), Scope::Project).unwrap();
    let entry = &registration.entries()[0];
    let project_text = project.to_str().unwrap();
    let key = trust::instance_key(Some(project_text), entry).unwrap();
    let mut server = Server::start(root.config()).await.unwrap();
    let cookie = login(&mut server).await;
    ready(&server, &cookie).await;
    let mut panes = Vec::new();
    for cwd in [&project, &other] {
        let response = client()
            .post(format!("{}/api/v1/workspaces", server.url()))
            .header("cookie", &cookie)
            .json(&json!({"cwd":cwd,"shell":"/bin/sh"}))
            .send()
            .await
            .unwrap();
        assert_eq!(response.status(), 201);
        let state: Value = client()
            .get(format!("{}/api/v1/state", server.url()))
            .header("cookie", &cookie)
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        let workspace = state["snapshot"]["workspaces"]
            .as_array()
            .unwrap()
            .iter()
            .find(|w| w["cwd"] == cwd.to_str().unwrap())
            .unwrap();
        panes.push(workspace["tabs"][0]["panes"][0]["id"].clone());
    }
    reload(&server, &cookie).await;
    let view = list(&server, &cookie).await;
    let pending = view["extensions"]
        .as_array()
        .unwrap()
        .iter()
        .find(|v| v["key"] == key)
        .unwrap();
    assert_eq!(pending["decision"], "pending");
    assert!(pending["run_id"].is_null());
    assert!(
        logs(&server, &cookie, &key).await["lines"]
            .as_array()
            .unwrap()
            .is_empty()
    );
    let approval = trust::Document::default()
        .plan(Change::Approve {
            root: project_text,
            entry,
            expected: trust::fingerprint(Some(project_text), entry).unwrap(),
            at_ms: 1,
        })
        .unwrap();
    let file = root.config().state_dir.join("extension-approvals.json");
    std::fs::write(&file, approval.to_json().unwrap()).unwrap();
    std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o600)).unwrap();
    reload(&server, &cookie).await;
    let observed = verified(&server, &cookie, &key).await;
    let ready = observed.iter().find(|v| v["event"] == "ready").unwrap();
    assert_eq!(ready["cwd"], project_text);
    let snapshot = observed
        .iter()
        .rev()
        .find(|v| v["event"] == "panes")
        .unwrap();
    let scoped = snapshot["panes"].as_array().unwrap();
    assert_eq!(scoped.len(), 1);
    assert_eq!(scoped[0]["id"], panes[0]);
    assert_ne!(scoped[0]["id"], panes[1]);
    std::fs::write(&file, trust::Document::default().to_json().unwrap()).unwrap();
    reload(&server, &cookie).await;
    assert!(run(&list(&server, &cookie).await, &key).is_none());
    reaped(pid(&observed)).await;
    assert_eq!(
        list(&server, &cookie).await["extensions"][0]["decision"],
        "pending"
    );
    server.shutdown().await.unwrap();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn log_observation_does_not_reload_changed_registration_or_replace_its_run() {
    let root = Temp::new();
    root.registration(json!([native_entry("stable")]));
    let mut server = Server::start(root.config()).await.unwrap();
    let cookie = login(&mut server).await;
    ready(&server, &cookie).await;
    verified(&server, &cookie, "user:stable").await;
    // Finish the initial controller maintenance before changing its input.
    tokio::time::sleep(Duration::from_millis(2200)).await;
    let original = run(&list(&server, &cookie).await, "user:stable").unwrap();
    let mut changed = native_entry("stable");
    changed["description"] = json!("manual reload required");
    root.registration(json!([changed]));
    for _ in 0..50 {
        logs(&server, &cookie, "user:stable").await;
        tokio::time::sleep(Duration::from_millis(20)).await;
        assert_eq!(
            run(&list(&server, &cookie).await, "user:stable"),
            Some(original.clone()),
            "read-only log polling changed a run"
        );
    }
    reload(&server, &cookie).await;
    changed_run(&server, &cookie, "user:stable", &original).await;
    server.shutdown().await.unwrap();
}
