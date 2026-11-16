#![cfg(all(feature = "runtime", feature = "test-support", target_os = "linux"))]
//! Node SDK and Rust SDK coexist against real current server/grants/PTYs.
mod extension_common;
use extension_common::*;
use serde_json::{Value, json};
use sodashitsu_server::runtime::{Server, ServerHandle};
use std::{
    os::unix::fs::{DirBuilderExt, PermissionsExt},
    path::{Path, PathBuf},
    time::Duration,
};

fn entry(id: &str) -> Value {
    let node =
        PathBuf::from(std::env::var_os("SODA_TEST_NODE").expect("run scripts/smoke --node-sdk"));
    let script = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../packages/extension-sdk/examples/observer.mjs")
        .canonicalize()
        .unwrap();
    assert!(node.is_absolute() && node.is_file());
    json!({"id":id,"execution":{"kind":"javascript","script":script,"node":node}})
}
fn native_entry() -> Value {
    let program =
        PathBuf::from(std::env::var_os("SODA_TEST_SDK_BIN").expect("build Rust SDK observer"));
    assert!(program.is_absolute() && program.is_file());
    json!({"id":"native-sdk","execution":{"kind":"native","program":program}})
}
async fn logs(server: &ServerHandle, cookie: &str, key: &str) -> Vec<Value> {
    let response = operation(server, cookie, "log", Some(json!({"key":key}))).await;
    assert_eq!(response.status(), 200);
    response.json::<Value>().await.unwrap()["lines"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|v| serde_json::from_str(v.as_str().unwrap()).ok())
        .collect()
}
async fn observed(
    server: &ServerHandle,
    cookie: &str,
    key: &str,
    predicate: impl Fn(&[Value]) -> bool,
) -> Vec<Value> {
    tokio::time::timeout(Duration::from_secs(8), async {
        loop {
            let events = logs(server, cookie, key).await;
            if predicate(&events) {
                return events;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .unwrap()
}
async fn verified(server: &ServerHandle, cookie: &str, key: &str) -> Vec<Value> {
    observed(server, cookie, key, |events| {
        events.iter().any(|v| v["event"] == "verified")
    })
    .await
}
fn pid(events: &[Value]) -> u64 {
    events.iter().find(|v| v["event"] == "ready").unwrap()["pid"]
        .as_u64()
        .unwrap()
}
async fn reaped(pid: u64) {
    tokio::time::timeout(Duration::from_secs(5), async {
        while PathBuf::from(format!("/proc/{pid}")).exists() {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    })
    .await
    .unwrap();
}
async fn candidate(server: &ServerHandle, cookie: &str, key: &str) -> Value {
    let response = operation(server, cookie, "candidate", Some(json!({"key":key}))).await;
    assert_eq!(response.status(), 200);
    response.json().await.unwrap()
}
async fn change(
    server: &ServerHandle,
    cookie: &str,
    connection: &str,
    key: &str,
    kind: Value,
) -> Value {
    tokio::time::timeout(Duration::from_secs(8), async {
        loop {
            let current = candidate(server, cookie, key).await;
            let id = sodashitsu_domain::new_id().unwrap();
            let response = client()
                .post(format!("{}/api/v1/extensions/change", server.url()))
                .header("cookie", cookie)
                .header("soda-connection-id", connection)
                .json(
                    &json!({"operation_id":id,"key":key,"digest":current["digest"],"change":kind}),
                )
                .send()
                .await
                .unwrap();
            if response.status() == 429 {
                tokio::time::sleep(Duration::from_millis(10)).await;
                continue;
            }
            assert_eq!(response.status(), 200);
            let terminal = loop {
                let response = operation(
                    server,
                    cookie,
                    "operation",
                    Some(json!({"operation_id":id})),
                )
                .await;
                assert_eq!(response.status(), 200);
                let record: Value = response.json().await.unwrap();
                if !matches!(
                    record["status"].as_str().unwrap(),
                    "queued" | "running" | "uncertain"
                ) {
                    break record;
                }
                tokio::time::sleep(Duration::from_millis(5)).await;
            };
            // Only a retained, explicitly rejected pre-write Busy permits a new intent.
            if terminal["status"] == "rejected" && terminal["error"] == "busy" {
                tokio::time::sleep(Duration::from_millis(10)).await;
                continue;
            }
            assert_eq!(terminal["status"], "succeeded", "{terminal}");
            return terminal;
        }
    })
    .await
    .unwrap()
}
async fn workspace(server: &ServerHandle, cookie: &str, path: &Path) -> Value {
    let response = client()
        .post(format!("{}/api/v1/workspaces", server.url()))
        .header("cookie", cookie)
        .json(&json!({"cwd":path,"shell":"/bin/cat"}))
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), 201);
    let state: Value = client()
        .get(format!("{}/api/v1/state", server.url()))
        .header("cookie", cookie)
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    state["snapshot"]["workspaces"]
        .as_array()
        .unwrap()
        .iter()
        .find(|w| w["cwd"] == path.to_str().unwrap())
        .unwrap()
        .clone()
}
async fn reload(server: &ServerHandle, cookie: &str) {
    assert_eq!(
        admitted_operation(server, cookie, "reload", None)
            .await
            .status(),
        200
    );
}
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn node_and_rust_sdk_coexist_through_controls_and_normal_server_restart() {
    let root = Temp::new();
    root.registration(json!([entry("sdk"), native_entry()]));
    let mut server = Server::start(root.config()).await.unwrap();
    let cookie = login(&mut server).await;
    ready(&server, &cookie).await;
    let first = verified(&server, &cookie, "user:sdk").await;
    let native = verified(&server, &cookie, "user:native-sdk").await;
    assert!(native.iter().any(|v| v["kind"] == "rust-sdk"));
    assert!(
        first
            .iter()
            .any(|v| v["event"] == "ready" && v["kind"] == "node-sdk" && v["root"].is_null())
    );
    let ws = workspace(&server, &cookie, &root.0).await;
    let pane = &ws["tabs"][0]["panes"][0]["id"];
    observed(&server, &cookie, "user:sdk", |events| {
        events.iter().any(|e| {
            e["event"] == "panes"
                && e["panes"].as_array().is_some_and(|a| {
                    a.iter()
                        .any(|p| p["id"] == *pane && p["workspaceId"] == ws["id"])
                })
        })
    })
    .await;
    let before = candidate(&server, &cookie, "user:sdk").await;
    let restarted =
        admitted_operation(&server, &cookie, "restart", Some(json!({"key":"user:sdk"}))).await;
    assert_eq!(restarted.status(), 200);
    reaped(pid(&first)).await;
    let second = verified(&server, &cookie, "user:sdk").await;
    assert_ne!(pid(&first), pid(&second));
    assert_eq!(
        candidate(&server, &cookie, "user:sdk").await["digest"],
        before["digest"]
    );
    let (socket, connection) = screen(&server, &cookie).await;
    change(
        &server,
        &cookie,
        &connection,
        "user:sdk",
        json!({"kind":"enabled","enabled":false}),
    )
    .await;
    reaped(pid(&second)).await;
    assert_eq!(
        candidate(&server, &cookie, "user:sdk").await["disabled_by_user"],
        true
    );
    change(
        &server,
        &cookie,
        &connection,
        "user:sdk",
        json!({"kind":"enabled","enabled":true}),
    )
    .await;
    let third = verified(&server, &cookie, "user:sdk").await;
    assert_eq!(
        pid(&verified(&server, &cookie, "user:native-sdk").await),
        pid(&native)
    );
    drop(socket);
    assert!(server.shutdown().await.unwrap().complete);
    reaped(pid(&third)).await;
    reaped(pid(&native)).await;
    let server = Server::start(root.config()).await.unwrap();
    ready(&server, &cookie).await;
    let restarted = verified(&server, &cookie, "user:sdk").await;
    let native_restart = verified(&server, &cookie, "user:native-sdk").await;
    assert!(server.shutdown().await.unwrap().complete);
    reaped(pid(&restarted)).await;
    reaped(pid(&native_restart)).await;
}
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn node_sdk_project_obeys_real_grant_approval_roots_new_digest_and_revocation() {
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
    let file = project.join(".soda/extensions.json");
    let save = |entry: Value| {
        std::fs::write(
            &file,
            json!({"schema_version":1,"extensions":[entry]}).to_string(),
        )
        .unwrap();
        std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o600)).unwrap();
    };
    save(entry("project-sdk"));
    let mut server = Server::start(root.config()).await.unwrap();
    let cookie = login(&mut server).await;
    ready(&server, &cookie).await;
    let project_ws = workspace(&server, &cookie, &project).await;
    let other_ws = workspace(&server, &cookie, &other).await;
    reload(&server, &cookie).await;
    let rows = list(&server, &cookie).await;
    let row = rows["extensions"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["id"] == "project-sdk")
        .unwrap();
    let key = row["key"].as_str().unwrap();
    assert_eq!(row["decision"], "pending");
    assert!(row["run_id"].is_null());
    assert!(logs(&server, &cookie, key).await.is_empty());
    let current = candidate(&server, &cookie, key).await;
    let denied = client().post(format!("{}/api/v1/extensions/change", server.url()))
        .header("cookie", &cookie)
        .header("soda-connection-id", sodashitsu_domain::new_id().unwrap().to_string())
        .json(&json!({"operation_id":sodashitsu_domain::new_id().unwrap(),"key":key,"digest":current["digest"],"change":{"kind":"approve"}}))
        .send().await.unwrap();
    assert_eq!(denied.status(), 401);

    let (socket, connection) = screen(&server, &cookie).await;
    change(
        &server,
        &cookie,
        &connection,
        key,
        json!({"kind":"approve"}),
    )
    .await;
    let first = verified(&server, &cookie, key).await;
    assert!(
        first
            .iter()
            .any(|v| v["event"] == "ready" && v["root"] == project.to_str().unwrap())
    );
    observed(&server, &cookie, key, |events| {
        events.iter().any(|e| {
            e["event"] == "panes"
                && e["panes"].as_array().is_some_and(|a| {
                    a.len() == 1
                        && a[0]["id"] == project_ws["tabs"][0]["panes"][0]["id"]
                        && a[0]["id"] != other_ws["tabs"][0]["panes"][0]["id"]
                })
        })
    })
    .await;
    let old = candidate(&server, &cookie, key).await;
    let mut updated = entry("project-sdk");
    updated["description"] = json!("new current digest");
    save(updated);
    reload(&server, &cookie).await;
    reaped(pid(&first)).await;
    let fresh = candidate(&server, &cookie, key).await;
    assert_ne!(fresh["digest"], old["digest"]);
    let rows = list(&server, &cookie).await;
    let row = rows["extensions"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["key"] == key)
        .unwrap();
    assert_eq!(row["decision"], "pending");
    assert!(row["run_id"].is_null());
    change(
        &server,
        &cookie,
        &connection,
        key,
        json!({"kind":"approve"}),
    )
    .await;
    let second = verified(&server, &cookie, key).await;
    change(&server, &cookie, &connection, key, json!({"kind":"revoke"})).await;
    reaped(pid(&second)).await;
    let view = list(&server, &cookie).await;
    let row = view["extensions"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["key"] == key)
        .unwrap();
    assert_eq!(row["decision"], "pending");
    assert!(row["run_id"].is_null());
    drop(socket);
    assert!(server.shutdown().await.unwrap().complete);
}
