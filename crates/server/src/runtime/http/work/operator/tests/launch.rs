use super::*;
use futures_util::SinkExt;
use std::{os::unix::fs::PermissionsExt, path::Path};
use tokio_tungstenite::tungstenite::Message;
use uuid::Uuid;

const ENGINE: &str = "#!/bin/sh\nprintf '%s\\n' \"$PWD\" \"$SODA_PANE_ID\" \"$SODA_PANE_RUN_ID\" \"$$\" \"$#\" \"${SODA_TOKEN-unset}\" \"${SODA_SESSION-unset}\" \"$TERM\" > operator-marker.new\nif test -t 0 && test -t 1; then printf 'tty\\n' >> operator-marker.new; fi\n/bin/mv operator-marker.new operator-marker\nexec /bin/cat\n";

fn engine(f: &AgentHttpFixture, content: Option<&str>) {
    let dir = f.root.join("bin");
    fs::create_dir_all(&dir).unwrap();
    if let Some(content) = content {
        let executable = dir.join("codex");
        fs::write(&executable, content).unwrap();
        fs::set_permissions(executable, fs::Permissions::from_mode(0o755)).unwrap();
    }
    f.server
        .shared
        .operator_requests
        .set_launch_path_for_test(dir.into_os_string());
}

async fn accept(f: &AgentHttpFixture, id: &str) -> Value {
    let pending = result(post(f, Some(&f.cookie), None), &create(f), StatusCode::OK).await;
    let request = &pending["request"]["request_id"];
    let claimed = result(
        post(f, Some(&f.cookie), Some(id)),
        &json!({"action":"claim","request_id":request}),
        StatusCode::OK,
    )
    .await;
    json!({"action":"launch","request_id":request,"claim":claimed["claim"]})
}

async fn retry(f: &AgentHttpFixture, id: &str, launch: &Value) -> Value {
    let reply = result(post(f, Some(&f.cookie), Some(id)), launch, StatusCode::OK).await;
    assert!(reply.get("claim").is_none());
    reply["request"].clone()
}

async fn settled(f: &AgentHttpFixture, launch: &Value) -> Value {
    tokio::time::timeout(WAIT, async {
        loop {
            let response = post(f, Some(&f.cookie), None)
                .json(&json!({"action":"list","workspace_id":f.workspace}))
                .send()
                .await
                .unwrap();
            let status = response.status();
            let listed: Value = response.json().await.unwrap();
            if status == StatusCode::CONFLICT && listed["error"]["code"] == "work_changed" {
                // A concurrent topology publication temporarily withholds this
                // read; only the read is retried.
                tokio::time::sleep(Duration::from_millis(5)).await;
                continue;
            }
            assert_eq!(status, StatusCode::OK);
            let current = listed["requests"]
                .as_array()
                .unwrap()
                .iter()
                .find(|row| row["request_id"] == launch["request_id"])
                .unwrap();
            if current["state"] != "starting" {
                return current.clone();
            }
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    })
    .await
    .unwrap()
}

async fn close(f: &AgentHttpFixture, mut ws: Socket, id: &str) {
    ws.close(None).await.unwrap();
    drop(ws);
    tokio::time::timeout(WAIT, async {
        while f.server.shared.clients.is_live_connection(id) {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    })
    .await
    .unwrap();
}

fn tabs(f: &AgentHttpFixture) -> sodashitsu_domain::Workspace {
    let document = f.server.shared.panes.source().current().unwrap();
    document.snapshot().workspaces[0].clone()
}

async fn pane(f: &AgentHttpFixture, pane: &Value, action: &str) -> reqwest::Response {
    f.client
        .request(
            if action == "status" {
                reqwest::Method::GET
            } else {
                reqwest::Method::POST
            },
            format!(
                "{}/api/v1/panes/{}/{action}",
                f.server.url(),
                pane.as_str().unwrap()
            ),
        )
        .header("cookie", &f.cookie)
        .send()
        .await
        .unwrap()
}

async fn edit(f: &AgentHttpFixture, edit: &Value) -> Value {
    let response = f
        .client
        .post(format!("{}/api/v1/workspace-operations", f.server.url()))
        .header("cookie", &f.cookie)
        .json(edit)
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    response.json().await.unwrap()
}

async fn marker(root: &Path) -> Vec<String> {
    tokio::time::timeout(WAIT, async {
        loop {
            if let Ok(marker) = fs::read_to_string(root.join("operator-marker")) {
                return marker.lines().map(str::to_owned).collect();
            }
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    })
    .await
    .unwrap()
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn actual_operator_launch_once_after_commit_and_supports_other_panes() {
    let f = AgentHttpFixture::with_project().await;
    engine(&f, Some(ENGINE));
    let (ws, id) = socket(&f, &f.cookie).await;
    let (foreign, other_id) = socket(&f, &f.cookie).await;
    let launch = accept(&f, &id).await;
    result(
        post(&f, Some(&f.cookie), Some(&other_id)),
        &launch,
        StatusCode::NOT_FOUND,
    )
    .await;
    let (entered, release) = f.server.shared.panes.pause_next_operator_activation(false);
    let (first, repeat) = tokio::join!(retry(&f, &id, &launch), retry(&f, &id, &launch));
    assert_eq!(first["state"], "starting");
    assert_eq!(repeat, first);
    tokio::time::timeout(WAIT, entered).await.unwrap().unwrap();
    let selected = tabs(&f).tabs[1].clone();
    let pane_id = json!(selected.focused_pane_id);
    assert_eq!(tabs(&f).tabs.len(), 2);
    assert!(!f.root.join("operator-marker").exists());
    {
        use sodashitsu_protocol::local_tui::{
            ArrangementScreen, TabManagementFocus, TransferDestination, TransferRejection,
            TransferReply, TransferRequest, TransferResult,
        };
        let secret = f.secret();
        let grant = f
            .server
            .shared
            .clients
            .connection(&f.server.shared.auth, secret.clone(), id.parse().unwrap())
            .unwrap();
        let document = f.server.shared.panes.source().current().unwrap();
        let screen = ArrangementScreen {
            workspace_id: f.workspace,
            tab_id: selected.id,
            selected_pane_id: selected.focused_pane_id,
            layout_digest: sodashitsu_domain::terminal_layout_digest(
                &selected.layout,
                selected.zoomed_pane_id,
                [selected.focused_pane_id],
            )
            .unwrap(),
            visible_runs: vec![],
            input: None,
            saved_focus: document
                .snapshot()
                .focus
                .as_ref()
                .map(|v| TabManagementFocus {
                    workspace_id: v.workspace_id,
                    tab_id: v.tab_id,
                    pane_id: v.pane_id,
                }),
        };
        let call = async |request| {
            f.server
                .shared
                .panes
                .call(
                    secret.clone(),
                    crate::runtime::panes::Operation::TransferTerminalPane(request, grant.clone()),
                )
                .await
                .unwrap()
        };
        let begun: TransferReply =
            serde_json::from_value(call(TransferRequest::Begin { screen }).await).unwrap();
        let TransferReply::Ok {
            result: TransferResult::Begun {
                source, targets, ..
            },
        } = begun
        else {
            panic!("{begun:?}")
        };
        let choice = targets
            .iter()
            .find(|t| t.workspace_id == f.workspace)
            .unwrap()
            .choices
            .iter()
            .find(|c| matches!(c.destination, TransferDestination::NewTab { .. }))
            .unwrap();
        assert_eq!(choice.disabled, Some(TransferRejection::Busy));
        let prepared: TransferReply = serde_json::from_value(
            call(TransferRequest::Prepare {
                source,
                destination: choice.destination.clone(),
                choice_digest: choice.digest,
            })
            .await,
        )
        .unwrap();
        assert!(matches!(
            prepared,
            TransferReply::Rejected {
                code: TransferRejection::Busy
            }
        ));
    }
    assert_eq!(
        pane(&f, &pane_id, "start").await.status(),
        StatusCode::TOO_MANY_REQUESTS
    );
    let other_pane = edit(
        &f,
        &json!({
            "op":"add_tab","workspace_id":f.workspace,"cwd":f.root,"shell":"/bin/cat",
        }),
    )
    .await;
    let other_status: Value = pane(&f, &other_pane["pane_id"], "status")
        .await
        .json()
        .await
        .unwrap();
    assert_eq!(other_status["status"], "running");
    let source: Value = pane(&f, &json!(f.pane), "status")
        .await
        .json()
        .await
        .unwrap();
    assert_eq!(source["run_id"], json!(f.run));
    close(&f, ws, &id).await;
    release.send(()).unwrap();
    let receipt = settled(&f, &launch).await;
    assert_eq!(receipt["state"], "launched");
    let location = &receipt["location"];
    assert_eq!(
        (
            location["workspace_id"].clone(),
            location["tab_id"].clone(),
            location["pane_id"].clone()
        ),
        (json!(f.workspace), json!(selected.id), pane_id.clone()),
    );
    let observed = marker(&f.root).await;
    let status: Value = pane(&f, &pane_id, "status").await.json().await.unwrap();
    assert_eq!(status["status"], "running");
    assert_eq!(status["run_id"], location["run_id"]);
    assert_eq!(
        observed,
        [
            fs::canonicalize(&f.root)
                .unwrap()
                .to_string_lossy()
                .into_owned(),
            pane_id.as_str().unwrap().to_owned(),
            location["run_id"].as_str().unwrap().to_owned(),
            status["pid"].to_string(),
            "0".into(),
            "unset".into(),
            "unset".into(),
            "xterm-256color".into(),
            "tty".into(),
        ]
    );
    close(&f, foreign, &other_id).await;
    let config = f.config.clone();
    assert!(f.server.shutdown().await.unwrap().complete);
    let restarted = Server::start(config).await.unwrap();
    let status_url = format!(
        "{}/api/v1/panes/{}/status",
        restarted.url(),
        pane_id.as_str().unwrap()
    );
    let status: Value = f
        .client
        .get(status_url)
        .header("cookie", &f.cookie)
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(status["status"], "not_running");
    assert!(status["run_id"].is_null());
    let listed: Value = f
        .client
        .post(format!("{}{PATH}", restarted.url()))
        .header("cookie", &f.cookie)
        .json(&json!({"action":"list","workspace_id":f.workspace}))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(listed["requests"], json!([]));
    assert!(restarted.shutdown().await.unwrap().complete);
    fs::remove_dir_all(f.root).unwrap();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn actual_operator_launch_disconnect_before_commit_leaves_only_an_ordinary_shell() {
    let f = AgentHttpFixture::with_project().await;
    engine(&f, Some(ENGINE));
    let (ws, id) = socket(&f, &f.cookie).await;
    let launch = accept(&f, &id).await;
    let (entered, release) = f.server.shared.files.pause_next_domain_publication();
    assert_eq!(retry(&f, &id, &launch).await["state"], "starting");
    tokio::time::timeout(WAIT, entered).await.unwrap().unwrap();
    close(&f, ws, &id).await;
    release.send(()).unwrap();
    let receipt = settled(&f, &launch).await;
    assert_eq!(receipt["failure"], "cancelled");
    assert!(receipt.get("location").is_none());
    assert!(!f.root.join("operator-marker").exists());
    let pane_id = json!(tabs(&f).tabs[1].focused_pane_id);
    assert_eq!(pane(&f, &pane_id, "start").await.status(), StatusCode::OK);
    assert!(!f.root.join("operator-marker").exists());
    f.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn actual_operator_launch_reaps_a_child_if_its_reserved_tab_was_closed() {
    let f = AgentHttpFixture::with_project().await;
    engine(&f, Some(ENGINE));
    let (ws, id) = socket(&f, &f.cookie).await;
    let launch = accept(&f, &id).await;
    let (entered, release) = f.server.shared.panes.pause_next_operator_activation(true);
    assert_eq!(retry(&f, &id, &launch).await["state"], "starting");
    tokio::time::timeout(WAIT, entered).await.unwrap().unwrap();
    let observed = marker(&f.root).await;
    let pid = &observed[3];
    assert!(Path::new("/proc").join(pid).exists());
    let tab = tabs(&f).tabs[1].clone();
    assert_eq!(
        json!(tab.focused_pane_id),
        json!(Uuid::parse_str(&observed[1]).unwrap())
    );
    edit(
        &f,
        &json!({"op":"close_tab","tab_id":tab.id,"expected_pane_ids":[tab.focused_pane_id]}),
    )
    .await;
    release.send(()).unwrap();
    let receipt = settled(&f, &launch).await;
    assert_eq!(receipt["failure"], "cancelled");
    assert!(!Path::new("/proc").join(pid).exists());
    assert_eq!(tabs(&f).tabs.len(), 1);
    close(&f, ws, &id).await;
    f.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn actual_operator_launch_reports_missing_engine_and_os_spawn_failure() {
    let f = AgentHttpFixture::with_project().await;
    engine(&f, None);
    let (ws, id) = socket(&f, &f.cookie).await;
    let launch = accept(&f, &id).await;
    assert_eq!(retry(&f, &id, &launch).await["state"], "starting");
    let receipt = settled(&f, &launch).await;
    assert_eq!(receipt["failure"], "engine_unavailable");
    assert_eq!(tabs(&f).tabs.len(), 1);
    engine(&f, Some("#!/nonexistent-soda-interpreter\n"));
    let launch = accept(&f, &id).await;
    assert_eq!(retry(&f, &id, &launch).await["state"], "starting");
    let receipt = settled(&f, &launch).await;
    assert_eq!(receipt["failure"], "spawn_failed");
    assert_eq!(receipt, retry(&f, &id, &launch).await);
    assert_eq!(tabs(&f).tabs.len(), 2);
    let pane_id = json!(tabs(&f).tabs[1].focused_pane_id);
    assert_eq!(pane(&f, &pane_id, "start").await.status(), StatusCode::OK);
    close(&f, ws, &id).await;
    f.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn actual_operator_launch_rejects_project_replaced_before_os_spawn() {
    let f = AgentHttpFixture::with_nested_project().await;
    engine(&f, Some(ENGINE));
    let (ws, id) = socket(&f, &f.cookie).await;
    let launch = accept(&f, &id).await;
    let (entered, release) = f.server.shared.panes.pause_next_operator_activation(false);
    assert_eq!(retry(&f, &id, &launch).await["state"], "starting");
    tokio::time::timeout(WAIT, entered).await.unwrap().unwrap();
    let project = f.root.join("project");
    let previous = f.root.join("previous-project");
    fs::rename(&project, &previous).unwrap();
    fs::create_dir(&project).unwrap();
    release.send(()).unwrap();

    let receipt = settled(&f, &launch).await;
    assert_eq!(receipt["state"], "failed");
    assert_eq!(receipt["failure"], "project_changed");
    assert!(!previous.join("operator-marker").exists());
    assert!(!project.join("operator-marker").exists());
    let pane_id = json!(tabs(&f).tabs[1].focused_pane_id);
    let status: Value = pane(&f, &pane_id, "status").await.json().await.unwrap();
    assert_eq!(status["status"], "not_running");
    assert!(status["run_id"].is_null());
    close(&f, ws, &id).await;
    f.finish().await;
}

async fn call_socket(ws: &mut Socket, request: Value) -> Value {
    ws.send(Message::Text(request.to_string().into()))
        .await
        .unwrap();
    tokio::time::timeout(Duration::from_secs(2), async {
        loop {
            let frame = ws.next().await.unwrap().unwrap();
            if let Message::Text(data) = frame {
                let payload: Value = serde_json::from_str(&data).unwrap();
                if payload["id"] == request["id"] {
                    return payload;
                }
            }
        }
    })
    .await
    .unwrap()
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn actual_operator_save_wait_keeps_other_pane_subscription_input_and_stop_available() {
    let f = AgentHttpFixture::with_project().await;
    engine(&f, Some(ENGINE));
    let (ws, id) = socket(&f, &f.cookie).await;
    let (mut viewer, viewer_id) = socket(&f, &f.cookie).await;
    let other = edit(
        &f,
        &json!({
            "op":"add_tab", "workspace_id":f.workspace, "cwd":f.root, "shell":"/bin/cat",
        }),
    )
    .await;
    let other_pane = &other["pane_id"];
    let status: Value = pane(&f, other_pane, "status").await.json().await.unwrap();
    let other_run = &status["run_id"];
    let launch = accept(&f, &id).await;
    let before = fs::read(f.config.state_dir.join("session.json")).unwrap();
    let (entered, release) = f.server.shared.files.pause_next_domain_save();
    assert_eq!(retry(&f, &id, &launch).await["state"], "starting");
    tokio::time::timeout(WAIT, entered).await.unwrap().unwrap();
    let subscribed = call_socket(
        &mut viewer,
        json!({
            "id":1, "method":"pane_subscribe", "params":{"pane_id":other_pane,"run_id":other_run},
        }),
    )
    .await;
    assert_eq!(subscribed["result"], json!({"subscribed":true}));
    let input = call_socket(&mut viewer, json!({
        "id":2, "method":"pane_input", "params":{"pane_id":other_pane,"run_id":other_run,"data_base64":"bGl2ZQo"},
    })).await;
    assert_eq!(input["result"]["accepted_bytes"], 5);
    let stopped = tokio::time::timeout(
        Duration::from_secs(2),
        f.client
            .post(format!(
                "{}/api/v1/panes/{}/stop",
                f.server.url(),
                other_pane.as_str().unwrap()
            ))
            .header("cookie", &f.cookie)
            .header("soda-connection-id", &viewer_id)
            .header("soda-run-id", other_run.as_str().unwrap())
            .send(),
    )
    .await
    .unwrap()
    .unwrap();
    assert_eq!(stopped.status(), StatusCode::OK);
    let result: Value = stopped.json().await.unwrap();
    assert_eq!(result["stopped"], true);
    assert_eq!(result["exit"]["leader_reaped"], true);
    assert_eq!(
        fs::read(f.config.state_dir.join("session.json")).unwrap(),
        before
    );
    assert!(!f.root.join("operator-marker").exists());
    release.send(()).unwrap();
    assert_eq!(settled(&f, &launch).await["state"], "launched");
    close(&f, viewer, &viewer_id).await;
    close(&f, ws, &id).await;
    f.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn actual_operator_save_timeout_is_reported_when_current_storage_is_verified() {
    let f = AgentHttpFixture::with_project().await;
    engine(&f, Some(ENGINE));
    let (ws, id) = socket(&f, &f.cookie).await;
    let launch = accept(&f, &id).await;
    let session = f.config.state_dir.join("session.json");
    let before = fs::read(&session).unwrap();
    let (entered, release) = f.server.shared.files.pause_next_domain_save();
    assert_eq!(retry(&f, &id, &launch).await["state"], "starting");
    tokio::time::timeout(WAIT, entered).await.unwrap().unwrap();
    tokio::time::sleep(Duration::from_millis(5200)).await;
    assert_eq!(fs::read(&session).unwrap(), before);
    release.send(()).unwrap();
    let receipt = settled(&f, &launch).await;
    assert_eq!(receipt["state"], "failed");
    assert_eq!(receipt["failure"], "save_failed");
    assert_eq!(receipt, retry(&f, &id, &launch).await);
    assert_eq!(fs::read(&session).unwrap(), before);
    assert_eq!(tabs(&f).tabs.len(), 1);
    assert!(!f.root.join("operator-marker").exists());
    let alive: Value = pane(&f, &json!(f.pane), "status")
        .await
        .json()
        .await
        .unwrap();
    assert_eq!(alive["run_id"], json!(f.run));
    assert_eq!(alive["status"], "running");
    let subsequent = accept(&f, &id).await;
    assert_eq!(retry(&f, &id, &subsequent).await["state"], "starting");
    assert_eq!(settled(&f, &subsequent).await["state"], "launched");
    close(&f, ws, &id).await;
    f.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn actual_operator_save_faults_if_the_unmodified_storage_no_longer_matches() {
    let mut f = AgentHttpFixture::with_project().await;
    engine(&f, Some(ENGINE));
    let (ws, id) = socket(&f, &f.cookie).await;
    let launch = accept(&f, &id).await;
    let session = f.config.state_dir.join("session.json");
    let (entered, release) = f.server.shared.files.pause_next_domain_save();
    assert_eq!(retry(&f, &id, &launch).await["state"], "starting");
    tokio::time::timeout(WAIT, entered).await.unwrap().unwrap();
    let mut snapshot = f.server.shared.panes.current().unwrap().snapshot().clone();
    snapshot.workspaces[0].label = "externally replaced".into();
    let outside = SessionDocument::new(snapshot).unwrap().to_json().unwrap();
    fs::write(&session, &outside).unwrap();
    release.send(()).unwrap();
    let mut status = f.server.shared.clients.subscribe();
    tokio::time::timeout(
        WAIT,
        status.wait_for(|status| *status == crate::runtime::lifecycle::Status::Fault),
    )
    .await
    .unwrap()
    .unwrap();
    assert_eq!(fs::read(&session).unwrap(), outside);
    assert!(!f.root.join("operator-marker").exists());
    drop(ws);
    let _ = tokio::time::timeout(WAIT, f.server.wait()).await.unwrap();
    fs::remove_dir_all(f.root).unwrap();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn actual_operator_save_faults_if_recovery_reads_a_replaced_state_file() {
    let mut f = AgentHttpFixture::with_project().await;
    engine(&f, Some(ENGINE));
    let (ws, id) = socket(&f, &f.cookie).await;
    let launch = accept(&f, &id).await;
    let session = f.config.state_dir.join("session.json");
    let (saving, finish_save) = f.server.shared.files.pause_next_domain_save();
    let (opened, finish_read) = f.server.shared.files.pause_next_recovery_read();
    assert_eq!(retry(&f, &id, &launch).await["state"], "starting");
    tokio::time::timeout(WAIT, saving).await.unwrap().unwrap();
    tokio::time::sleep(Duration::from_millis(5200)).await;
    finish_save.send(()).unwrap();
    tokio::time::timeout(WAIT, opened).await.unwrap().unwrap();

    let mut snapshot = SessionDocument::parse(&fs::read(&session).unwrap())
        .unwrap()
        .snapshot()
        .clone();
    snapshot.workspaces[0].label = "replaced during recovery".into();
    let outside = SessionDocument::new(snapshot).unwrap().to_json().unwrap();
    let replacement = f.config.state_dir.join("replacement.json");
    fs::write(&replacement, &outside).unwrap();
    fs::set_permissions(&replacement, fs::Permissions::from_mode(0o600)).unwrap();
    fs::rename(&replacement, &session).unwrap();
    let mut status = f.server.shared.clients.subscribe();
    finish_read.send(()).unwrap();

    tokio::time::timeout(
        WAIT,
        status.wait_for(|status| *status == crate::runtime::lifecycle::Status::Fault),
    )
    .await
    .expect("a detached state file must fault the service")
    .unwrap();
    assert_eq!(fs::read(&session).unwrap(), outside);
    assert!(!f.root.join("operator-marker").exists());
    drop(ws);
    let _ = tokio::time::timeout(WAIT, f.server.wait()).await.unwrap();
    fs::remove_dir_all(f.root).unwrap();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn terminal_operation_admitted_behind_pending_operator_save_does_not_wait_for_disk() {
    let f = AgentHttpFixture::with_project().await;
    engine(&f, Some(ENGINE));
    let (ws, id) = socket(&f, &f.cookie).await;
    let (mut viewer, viewer_id) = socket(&f, &f.cookie).await;
    let launch = accept(&f, &id).await;
    let tab = tabs(&f).tabs[0].id;

    let (editing, finish_edit) = f.server.shared.files.pause_next_domain_publication();
    let rename = tokio::spawn(
        f.client
            .post(format!("{}/api/v1/workspace-operations", f.server.url()))
            .header("cookie", &f.cookie)
            .json(&json!({"op":"rename_tab","tab_id":tab,"label":"before"}))
            .send(),
    );
    tokio::time::timeout(WAIT, editing).await.unwrap().unwrap();
    let (saving, finish_save) = f.server.shared.files.pause_next_domain_save();
    assert_eq!(retry(&f, &id, &launch).await["state"], "starting");
    let hub = &f.server.shared.panes;
    tokio::time::timeout(WAIT, async {
        while hub.operator_queue_for_test().0 != 1 {
            tokio::task::yield_now().await;
        }
    })
    .await
    .unwrap();

    let (pane, run) = (f.pane, f.run);
    let pending = tokio::spawn(async move {
        let result = call_socket(
            &mut viewer,
            json!({
                "id":1, "method":"pane_subscribe", "params":{"pane_id":pane,"run_id":run},
            }),
        )
        .await;
        (viewer, result)
    });
    tokio::time::timeout(WAIT, async {
        while hub.operator_queue_for_test() != (1, 1) {
            tokio::task::yield_now().await;
        }
    })
    .await
    .unwrap();

    finish_edit.send(()).unwrap();
    assert_eq!(rename.await.unwrap().unwrap().status(), StatusCode::OK);
    tokio::time::timeout(WAIT, saving).await.unwrap().unwrap();
    let (viewer, received) = tokio::time::timeout(WAIT, pending).await.unwrap().unwrap();
    assert_eq!(received["result"], json!({"subscribed":true}));
    assert_eq!(hub.operator_queue_for_test(), (1, 0));
    finish_save.send(()).unwrap();
    assert_eq!(settled(&f, &launch).await["state"], "launched");
    assert_eq!(hub.operator_queue_for_test(), (0, 0));
    close(&f, viewer, &viewer_id).await;
    close(&f, ws, &id).await;
    f.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn terminal_input_admitted_before_operator_save_ends_reaches_the_pty_first() {
    use crate::runtime::storage::OperatorRoutingPoint::{BeforeDrain, BeforeRelease};

    let f = AgentHttpFixture::with_project().await;
    engine(&f, Some(ENGINE));
    let (ws, id) = socket(&f, &f.cookie).await;
    let (mut viewer, viewer_id) = socket(&f, &f.cookie).await;
    let shell = f.root.join("record-input-order");
    fs::write(&shell, "#!/bin/sh\nstty -echo\n: > order-ready\nIFS= read -r first\nIFS= read -r second\nprintf '%s\\n' \"$first\" \"$second\" > order.new\n/bin/mv order.new order\nexec /bin/cat\n").unwrap();
    fs::set_permissions(&shell, fs::Permissions::from_mode(0o700)).unwrap();
    let other = edit(
        &f,
        &json!({"op":"add_tab","workspace_id":f.workspace,"cwd":f.root,"shell":shell}),
    )
    .await;
    tokio::time::timeout(WAIT, async {
        while !f.root.join("order-ready").exists() {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    })
    .await
    .expect("real shell must start reading its terminal");
    let other_pane = other["pane_id"].clone();
    let status: Value = pane(&f, &other_pane, "status").await.json().await.unwrap();
    let other_run = status["run_id"].clone();
    let launch = accept(&f, &id).await;
    let hub = &f.server.shared.panes;
    let files = &f.server.shared.files;
    let (before_release, release) = files.pause_operator_routing(BeforeRelease);
    let (before_drain, drain) = files.pause_operator_routing(BeforeDrain);
    assert_eq!(retry(&f, &id, &launch).await["state"], "starting");
    tokio::time::timeout(WAIT, before_release)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(hub.operator_queue_for_test(), (1, 0));

    let request = json!({
        "id":1, "method":"pane_input", "params":{
            "pane_id":other_pane,"run_id":other_run,"data_base64":"bGl2ZQo"
        },
    });
    let older = tokio::spawn(async move {
        let received = call_socket(&mut viewer, request).await;
        (viewer, received)
    });
    tokio::time::timeout(WAIT, async {
        while hub.operator_queue_for_test() != (1, 1) {
            tokio::task::yield_now().await;
        }
    })
    .await
    .expect("older input must enter the live terminal queue");
    release.send(()).unwrap();
    tokio::time::timeout(WAIT, before_drain)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(hub.operator_queue_for_test(), (0, 1));
    assert_eq!(hub.main_queue_len_for_test(), 0);

    let input = f
        .client
        .post(format!(
            "{}/api/v1/panes/{}/input",
            f.server.url(),
            other_pane.as_str().unwrap()
        ))
        .header("cookie", &f.cookie)
        .header("soda-connection-id", &viewer_id)
        .header("soda-run-id", other_run.as_str().unwrap())
        .header("content-type", "application/octet-stream")
        .body("shared\n");
    let newer = tokio::spawn(input.send());
    tokio::time::timeout(WAIT, async {
        while hub.main_queue_len_for_test() != 1 {
            tokio::task::yield_now().await;
        }
    })
    .await
    .expect("newer input must enter the shared queue");
    drain.send(()).unwrap();

    let (viewer, received) = older.await.unwrap();
    assert_eq!(received["result"]["accepted_bytes"], 5);
    let reply = newer.await.unwrap().unwrap();
    assert_eq!(reply.status(), StatusCode::ACCEPTED);
    let reply: Value = reply.json().await.unwrap();
    assert_eq!(reply["accepted_bytes"], 7);
    let order = tokio::time::timeout(WAIT, async {
        loop {
            if let Ok(order) = fs::read_to_string(f.root.join("order")) {
                break order;
            }
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    })
    .await
    .expect("real shell must read both inputs");
    assert_eq!(
        order, "live\nshared\n",
        "the real PTY saw inputs out of order"
    );
    assert_eq!(settled(&f, &launch).await["state"], "launched");
    close(&f, viewer, &viewer_id).await;
    close(&f, ws, &id).await;
    f.finish().await;
}
