use super::{pane_question_ws::Socket, *};
use std::{fs, os::unix::fs::PermissionsExt, time::Duration};

async fn configure(f: &AgentHttpFixture, socket: &mut Socket, commands: Value) -> Value {
    let path = f.config.state_dir.join("commands.json");
    fs::write(&path, json!({"commands": commands}).to_string()).unwrap();
    fs::set_permissions(&path, fs::Permissions::from_mode(0o600)).unwrap();
    let reply = socket.call("custom_commands_reload", Some(json!({}))).await;
    assert!(reply["result"]["problem"].is_null(), "{reply}");
    assert!(reply["result"]["revision"].is_string(), "{reply}");
    reply["result"]["revision"].clone()
}

fn run(f: &AgentHttpFixture, revision: &Value, id: &str, launch: Uuid) -> Value {
    json!({
        "id": id, "revision": revision,
        "source": {"pane_id": f.pane, "run_id": f.run, "running": true},
        "popup": {"launch_id": launch, "cols": 80, "rows": 24}
    })
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn popup_is_owned_by_connection_and_reaped_on_disconnect() {
    let f = AgentHttpFixture::new().await;
    let mut owner = Socket::open(&f, &f.cookie).await;
    let mut other = Socket::open(&f, &f.cookie).await;
    let marker = f.root.join("popup-pid");
    let command = format!("printf '%s' $$ > '{}'; exec sleep 30", marker.display());
    let revision = configure(
        &f,
        &mut owner,
        json!([{"id":"hold","type":"popup","command":command}]),
    )
    .await;
    let launch = Uuid::new_v4();
    let reply = owner
        .call(
            "custom_command_run",
            Some(run(&f, &revision, "hold", launch)),
        )
        .await;
    assert_eq!(reply["result"]["kind"], "popup", "{reply}");
    assert_eq!(reply["result"]["launch_id"], json!(launch));
    let pane = reply["result"]["pane_id"].clone();
    let run_id = reply["result"]["run_id"].clone();
    let target = json!({"pane_id":pane,"run_id":run_id});
    let subscribed = owner.call("pane_subscribe", Some(target.clone())).await;
    assert_eq!(subscribed["result"]["subscribed"], true, "{subscribed}");
    let denied = other.call("pane_subscribe", Some(target.clone())).await;
    assert!(denied.get("error").is_some(), "{denied}");
    let denied = other
        .call(
            "pane_input",
            Some(json!({"pane_id":pane,"run_id":run_id,"data_base64":"eA"})),
        )
        .await;
    assert!(denied.get("error").is_some(), "{denied}");
    let denied = other
        .call(
            "custom_command_popup_close",
            Some(json!({"launch_id":launch})),
        )
        .await;
    assert!(denied.get("error").is_some(), "{denied}");
    let pid: u32 = tokio::time::timeout(Duration::from_secs(5), async {
        loop {
            if let Ok(text) = fs::read_to_string(&marker) {
                if let Ok(pid) = text.parse() {
                    break pid;
                }
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .unwrap();
    assert!(std::path::Path::new(&format!("/proc/{pid}")).exists());
    owner.close().await;
    tokio::time::timeout(Duration::from_secs(8), async {
        while std::path::Path::new(&format!("/proc/{pid}")).exists() {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    })
    .await
    .expect("popup child must be reaped after its connection closes");
    other.close().await;
    f.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn popup_immediate_exit_reports_launch_even_before_subscribe() {
    let f = AgentHttpFixture::new().await;
    let mut owner = Socket::open(&f, &f.cookie).await;
    let revision = configure(
        &f,
        &mut owner,
        json!([{"id":"quick","type":"popup","command":"exit 7"}]),
    )
    .await;
    let launch = Uuid::new_v4();
    let id = owner
        .send_call(
            "custom_command_run",
            Some(run(&f, &revision, "quick", launch)),
        )
        .await;
    let (reply, notice) = tokio::time::timeout(Duration::from_secs(8), async {
        let mut reply = None;
        let mut notice = None;
        while reply.is_none() || notice.is_none() {
            let value = owner.value().await;
            if value["id"] == id {
                reply = Some(value);
            } else if value["event"] == "custom_command_popup_closed"
                && value["launch_id"] == json!(launch)
            {
                notice = Some(value);
            }
        }
        (reply.unwrap(), notice.unwrap())
    })
    .await
    .unwrap();
    assert_eq!(reply["result"]["kind"], "popup", "{reply}");
    assert_eq!(notice["pane_id"], reply["result"]["pane_id"]);
    assert_eq!(notice["run_id"], reply["result"]["run_id"]);
    assert_eq!(notice["exit_code"], 7, "{notice}");
    owner.close().await;
    f.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn shell_and_pane_execute_and_old_catalog_revision_is_rejected() {
    let f = AgentHttpFixture::new().await;
    let mut socket = Socket::open(&f, &f.cookie).await;
    let shell_marker = f.root.join("shell-command-marker");
    let pane_marker = f.root.join("pane-command-marker");
    let commands = json!([
        {"id":"shell-test","type":"shell","command":format!("printf shell-ok > '{}'", shell_marker.display())},
        {"id":"pane-test","type":"pane","command":format!("printf pane-ok > '{}'; sleep 0.2", pane_marker.display())}
    ]);
    let old_revision = configure(&f, &mut socket, commands.clone()).await;
    let revision = configure(&f, &mut socket, commands).await;
    assert_ne!(old_revision, revision);
    let source = json!({"pane_id":f.pane,"run_id":f.run,"running":true});
    let request =
        |id: &str, rev: &Value| json!({"id":id,"revision":rev,"source":source,"popup":null});
    let stale = socket
        .call(
            "custom_command_run",
            Some(request("shell-test", &old_revision)),
        )
        .await;
    assert!(stale.get("error").is_some(), "{stale}");
    assert!(!shell_marker.exists());
    let shell = socket
        .call("custom_command_run", Some(request("shell-test", &revision)))
        .await;
    assert_eq!(shell["result"]["kind"], "shell", "{shell}");
    tokio::time::timeout(Duration::from_secs(5), async {
        while !shell_marker.exists() {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .unwrap();
    assert_eq!(fs::read_to_string(&shell_marker).unwrap(), "shell-ok");

    let original = f.server.shared.panes.current().unwrap();
    let original_panes: Vec<_> = original
        .snapshot()
        .workspaces
        .iter()
        .flat_map(|w| &w.tabs)
        .flat_map(|t| &t.panes)
        .map(|p| p.id)
        .collect();
    let pane = socket
        .call("custom_command_run", Some(request("pane-test", &revision)))
        .await;
    assert!(
        pane["result"]["kind"] == "pane" || pane["result"]["kind"] == "pane_finished",
        "{pane}"
    );
    tokio::time::timeout(Duration::from_secs(8), async {
        loop {
            let snapshot = f.server.shared.panes.current().unwrap();
            let panes: Vec<_> = snapshot
                .snapshot()
                .workspaces
                .iter()
                .flat_map(|w| &w.tabs)
                .flat_map(|t| &t.panes)
                .map(|p| p.id)
                .collect();
            if pane_marker.exists() && panes == original_panes {
                break;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    })
    .await
    .expect("command pane must finish and restore the previous layout");
    assert_eq!(fs::read_to_string(&pane_marker).unwrap(), "pane-ok");
    socket.close().await;
    f.finish().await;
}
