#![cfg(all(
    feature = "runtime",
    feature = "test-support",
    target_os = "linux",
    target_env = "gnu"
))]
//! Parent integration: actual packaged SDKs, local CLI, server and real WS grants.
mod extension_common;
use extension_common::*;
use serde_json::{Value, json};
use sodashitsu_extension_package::{Builder, Manifest};
use sodashitsu_server::runtime::{Server, ServerHandle};
use std::{
    ffi::OsString,
    fs,
    os::unix::fs::DirBuilderExt,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    time::Duration,
};

fn directory(path: &Path) {
    fs::DirBuilder::new().mode(0o700).create(path).unwrap();
}
fn bundle(root: &Temp, id: &str, native: bool, version: &str) -> PathBuf {
    let (execution, files, data) = if native {
        let binary = PathBuf::from(
            std::env::var_os("SODA_TEST_SDK_BIN").expect("run scripts/smoke --extensions"),
        );
        assert!(binary.is_absolute());
        (
            json!({"kind":"native","entry":"observer","target":{"os":"linux","arch":std::env::consts::ARCH}}),
            vec!["observer".to_owned()],
            vec![fs::read(binary).unwrap()],
        )
    } else {
        let source = std::env::var_os("SODA_TEST_NODE_SDK_ROOT")
            .map(PathBuf::from)
            .unwrap_or_else(|| {
                PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../packages/extension-sdk")
            });
        let files: Vec<String> = [
            "package.json",
            "index.d.ts",
            "examples/observer.mjs",
            "src/index.mjs",
            "src/app.mjs",
            "src/artifact.mjs",
            "src/error.mjs",
            "src/json.mjs",
            "src/wire.mjs",
            "src/session.mjs",
            "src/stdio.mjs",
        ]
        .into_iter()
        .map(str::to_owned)
        .collect();
        let data = files
            .iter()
            .map(|name| fs::read(source.join(name)).unwrap())
            .collect();
        (
            json!({"kind":"javascript","entry":"examples/observer.mjs"}),
            files,
            data,
        )
    };
    let manifest=Manifest::parse(json!({"schema_version":1,"id":id,"version":version,"name":"actual SDK package","description":"parent integration","execution":execution,"files":files.iter().map(|path|json!({"path":path,"executable":native})).collect::<Vec<_>>()} ).to_string().as_bytes()).unwrap();
    let mut builder = Builder::new(manifest);
    for (path, data) in files.iter().zip(data) {
        builder.push(path, &data).unwrap();
    }
    let path = root.0.join(format!("{id}-{version}.sodaplugin"));
    fs::write(&path, builder.finish().unwrap()).unwrap();
    path
}
async fn cli(root: &Temp, args: Vec<OsString>) -> Value {
    let binary = PathBuf::from(
        std::env::var_os("SODA_TEST_SODACTL_BIN").expect("run scripts/smoke --extensions"),
    );
    assert!(binary.is_absolute());
    let directory = root.0.clone();
    tokio::task::spawn_blocking(move || {
        let output = Command::new(binary)
            .args(args)
            .current_dir(&directory)
            .env_clear()
            .env("HOME", &directory)
            .env("PATH", "/usr/bin:/bin")
            .env("LANG", "C.UTF-8")
            .stdin(Stdio::null())
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        assert!(output.stderr.is_empty());
        serde_json::from_slice(&output.stdout).unwrap()
    })
    .await
    .unwrap()
}
async fn install(root: &Temp, input: &Path, scope: &Path, project: bool) -> Value {
    cli(
        root,
        vec![
            "plugin".into(),
            "install".into(),
            input.as_os_str().into(),
            if project {
                "--project-dir".into()
            } else {
                "--state-dir".into()
            },
            scope.as_os_str().into(),
        ],
    )
    .await
}
async fn manage(root: &Temp, kind: &str, id: &str, scope: &Path, project: bool) -> Value {
    cli(
        root,
        vec![
            "plugin".into(),
            kind.into(),
            id.into(),
            if project {
                "--project-dir".into()
            } else {
                "--state-dir".into()
            },
            scope.as_os_str().into(),
        ],
    )
    .await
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
            let lines = logs(server, cookie, key).await;
            if predicate(&lines) {
                return lines;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .unwrap()
}
async fn verified(server: &ServerHandle, cookie: &str, key: &str) -> Vec<Value> {
    observed(server, cookie, key, |lines| {
        lines.iter().any(|v| v["event"] == "verified")
    })
    .await
}
fn pid(lines: &[Value]) -> u64 {
    lines.iter().find(|v| v["event"] == "ready").unwrap()["pid"]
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
async fn reload(server: &ServerHandle, cookie: &str) {
    assert_eq!(
        admitted_operation(server, cookie, "reload", None)
            .await
            .status(),
        200
    );
}
async fn row(server: &ServerHandle, cookie: &str, id: &str) -> Value {
    tokio::time::timeout(Duration::from_secs(6), async {
        loop {
            let view = list(server, cookie).await;
            if let Some(row) = view["extensions"]
                .as_array()
                .unwrap()
                .iter()
                .find(|v| v["id"] == id)
            {
                return row.clone();
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .unwrap()
}
async fn candidate(server: &ServerHandle, cookie: &str, key: &str) -> Value {
    let response = operation(server, cookie, "candidate", Some(json!({"key":key}))).await;
    assert_eq!(response.status(), 200);
    response.json().await.unwrap()
}
async fn submit(
    server: &ServerHandle,
    cookie: &str,
    connection: &str,
    body: Value,
) -> reqwest::Response {
    client()
        .post(format!("{}/api/v1/extensions/change", server.url()))
        .header("cookie", cookie)
        .header("soda-connection-id", connection)
        .json(&body)
        .send()
        .await
        .unwrap()
}
async fn terminal(server: &ServerHandle, cookie: &str, id: &Value) -> Value {
    tokio::time::timeout(Duration::from_secs(8), async {
        loop {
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
                return record;
            }
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    })
    .await
    .unwrap()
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
            let response = submit(
                server,
                cookie,
                connection,
                json!({"operation_id":id,"key":key,"digest":current["digest"],"change":kind}),
            )
            .await;
            if response.status() == 429 {
                tokio::time::sleep(Duration::from_millis(10)).await;
                continue;
            }
            assert_eq!(response.status(), 200);
            let record = terminal(server, cookie, &json!(id)).await;
            if record["status"] == "rejected" && record["error"] == "busy" {
                continue;
            }
            assert_eq!(record["status"], "succeeded", "{record}");
            return record;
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

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn actual_packaged_rust_and_node_user_code_requires_enable_and_rechecks_restart_and_startup()
{
    let root = Temp::new();
    let state = root.config().state_dir;
    directory(&state);
    let rust = bundle(&root, "rust-package", true, "1.0.0");
    let node = bundle(&root, "node-package", false, "1.0.0");
    install(&root, &rust, &state, false).await;
    let node_install = install(&root, &node, &state, false).await;
    let mut server = Server::start(root.config()).await.unwrap();
    let cookie = login(&mut server).await;
    ready(&server, &cookie).await;
    for id in ["rust-package", "node-package"] {
        let current = row(&server, &cookie, id).await;
        assert_eq!(current["configured_enabled"], false);
        assert!(current["run_id"].is_null());
        manage(&root, "enable", id, &state, false).await;
    }
    reload(&server, &cookie).await;
    let first_rust = verified(&server, &cookie, "user:rust-package").await;
    let first_node = verified(&server, &cookie, "user:node-package").await;
    assert!(
        first_rust
            .iter()
            .any(|v| v["event"] == "ready" && v["kind"] == "rust-sdk" && v["root"].is_null())
    );
    assert!(
        first_node
            .iter()
            .any(|v| v["event"] == "ready" && v["kind"] == "node-sdk" && v["root"].is_null())
    );
    let ws = workspace(&server, &cookie, &root.0).await;
    let pane = ws["tabs"][0]["panes"][0]["id"].clone();
    for key in ["user:rust-package", "user:node-package"] {
        observed(&server, &cookie, key, |events| {
            events.iter().any(|v| {
                v["event"] == "panes"
                    && v["panes"]
                        .as_array()
                        .is_some_and(|a| a.iter().any(|p| p["id"] == pane))
            })
        })
        .await;
    }
    let entry = state
        .join("packages")
        .join(node_install["install_id"].as_str().unwrap())
        .join("payload/examples/observer.mjs");
    let original = fs::read(&entry).unwrap();
    let marker = root.0.join("MUST-NOT-RUN");
    fs::write(&entry,format!("import {{writeFileSync}} from 'node:fs';writeFileSync({},'bad');setInterval(()=>{{}},1000);",serde_json::to_string(&marker).unwrap())).unwrap();
    let response = admitted_operation(
        &server,
        &cookie,
        "restart",
        Some(json!({"key":"user:node-package"})),
    )
    .await;
    assert!(!response.status().is_success());
    reaped(pid(&first_node)).await;
    assert!(row(&server, &cookie, "node-package").await["run_id"].is_null());
    assert!(!marker.exists());
    fs::write(&entry, &original).unwrap();
    assert_eq!(
        admitted_operation(
            &server,
            &cookie,
            "restart",
            Some(json!({"key":"user:node-package"}))
        )
        .await
        .status(),
        200
    );
    let second_node = verified(&server, &cookie, "user:node-package").await;
    assert!(server.shutdown().await.unwrap().complete);
    reaped(pid(&first_rust)).await;
    reaped(pid(&second_node)).await;
    let server = Server::start(root.config()).await.unwrap();
    ready(&server, &cookie).await;
    let final_rust = verified(&server, &cookie, "user:rust-package").await;
    let final_node = verified(&server, &cookie, "user:node-package").await;
    assert!(server.shutdown().await.unwrap().complete);
    reaped(pid(&final_rust)).await;
    reaped(pid(&final_node)).await;
    assert!(!marker.exists());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn actual_packaged_project_code_obeys_current_screen_approval_update_and_revocation() {
    for native in [true, false] {
        let root = Temp::new();
        let state = root.config().state_dir;
        directory(&state);
        let project = root.0.join("project");
        let other = root.0.join("other");
        for path in [&project, &other] {
            directory(path);
            directory(&path.join(".git"));
            fs::write(path.join(".git/HEAD"), b"ref: refs/heads/main\n").unwrap();
        }
        let archive = bundle(&root, "project-package", native, "1.0.0");
        install(&root, &archive, &project, true).await;
        manage(&root, "enable", "project-package", &project, true).await;
        let mut server = Server::start(root.config()).await.unwrap();
        let cookie = login(&mut server).await;
        ready(&server, &cookie).await;
        let project_ws = workspace(&server, &cookie, &project).await;
        let other_ws = workspace(&server, &cookie, &other).await;
        reload(&server, &cookie).await;
        let current = row(&server, &cookie, "project-package").await;
        let key = current["key"].as_str().unwrap().to_owned();
        assert_eq!(current["decision"], "pending");
        assert!(current["run_id"].is_null());
        assert!(logs(&server, &cookie, &key).await.is_empty());
        let before = candidate(&server, &cookie, &key).await;
        let forged=submit(&server,&cookie,&sodashitsu_domain::new_id().unwrap().to_string(),json!({"operation_id":sodashitsu_domain::new_id().unwrap(),"key":key,"digest":before["digest"],"change":{"kind":"approve"}})).await;
        assert_eq!(forged.status(), 401);
        let (socket, connection) = screen(&server, &cookie).await;
        change(
            &server,
            &cookie,
            &connection,
            &key,
            json!({"kind":"approve"}),
        )
        .await;
        let first = verified(&server, &cookie, &key).await;
        assert!(
            first
                .iter()
                .any(|v| v["event"] == "ready" && v["root"] == project.to_str().unwrap())
        );
        observed(&server, &cookie, &key, |events| {
            events.iter().any(|v| {
                v["event"] == "panes"
                    && v["panes"].as_array().is_some_and(|a| {
                        a.len() == 1
                            && a[0]["id"] == project_ws["tabs"][0]["panes"][0]["id"]
                            && a[0]["id"] != other_ws["tabs"][0]["panes"][0]["id"]
                    })
            })
        })
        .await;
        let old = candidate(&server, &cookie, &key).await;
        let updated = bundle(&root, "project-package", native, "2.0.0");
        let installed = install(&root, &updated, &project, true).await;
        assert_eq!(installed["enabled"], false);
        reload(&server, &cookie).await;
        reaped(pid(&first)).await;
        manage(&root, "enable", "project-package", &project, true).await;
        reload(&server, &cookie).await;
        let fresh = candidate(&server, &cookie, &key).await;
        assert_ne!(fresh["digest"], old["digest"]);
        let current = row(&server, &cookie, "project-package").await;
        assert_eq!(current["decision"], "pending");
        assert!(current["run_id"].is_null());
        let stale = sodashitsu_domain::new_id().unwrap();
        let response=submit(&server,&cookie,&connection,json!({"operation_id":stale,"key":key,"digest":old["digest"],"change":{"kind":"approve"}})).await;
        assert_eq!(response.status(), 200);
        let rejected = terminal(&server, &cookie, &json!(stale)).await;
        assert_eq!(rejected["status"], "rejected");
        assert_eq!(rejected["effect"], "none");
        change(
            &server,
            &cookie,
            &connection,
            &key,
            json!({"kind":"approve"}),
        )
        .await;
        let second = verified(&server, &cookie, &key).await;
        change(
            &server,
            &cookie,
            &connection,
            &key,
            json!({"kind":"revoke"}),
        )
        .await;
        reaped(pid(&second)).await;
        assert!(row(&server, &cookie, "project-package").await["run_id"].is_null());
        drop(socket);
        assert!(server.shutdown().await.unwrap().complete);
    }
}
