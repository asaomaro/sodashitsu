use super::{pane_question_ws::Socket, *};
use std::{fs, os::unix::fs::PermissionsExt, time::Duration};

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn shell_start_ws_writes_quoted_argv_in_two_stages() {
    let f = AgentHttpFixture::new().await;
    let response = f
        .client
        .post(format!("{}/api/v1/workspaces", f.server.url()))
        .header("cookie", &f.cookie)
        .json(&json!({"cwd":f.root,"shell":"/bin/sh"}))
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::CREATED);
    let created: Value = response.json().await.unwrap();
    let workspace: Uuid = serde_json::from_value(created["workspace_id"].clone()).unwrap();
    let snapshot = f.server.shared.panes.current().unwrap();
    let pane = snapshot
        .snapshot()
        .workspaces
        .iter()
        .find(|w| w.id == workspace)
        .unwrap()
        .tabs[0]
        .panes[0]
        .id;
    let (_, claim) = child_scope(&f.server, &f.secret(), pane).await;
    let run = claim.target.run_id;
    let bin = f.root.join("start bin");
    fs::create_dir(&bin).unwrap();
    let marker = f.root.join("start-argv");
    let executable = bin.join("claude");
    fs::write(
        &executable,
        format!(
            "#!/bin/sh\nprintf '%s\\n' \"$@\" > '{}'\n",
            marker.display()
        ),
    )
    .unwrap();
    fs::set_permissions(&executable, fs::Permissions::from_mode(0o700)).unwrap();
    f.server
        .shared
        .operator_requests
        .set_launch_path_for_test(bin.into_os_string());
    let mut socket = Socket::open(&f, &f.cookie).await;
    let params = json!({"workspace_id":workspace,"pane_id":pane,"run_id":run,"engine":"claude","argv":["a b","c'd","$HOME",""]});
    let reply = socket.call("agent_start", Some(params)).await;
    assert_eq!(
        reply["result"]["interrupt"]["write"],
        json!({"outcome":"written","bytes":1}),
        "{reply}"
    );
    assert_eq!(
        reply["result"]["command"]["write"]["outcome"], "written",
        "{reply}"
    );
    tokio::time::timeout(Duration::from_secs(2), async {
        while !marker.exists() {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .unwrap();
    assert_eq!(fs::read_to_string(marker).unwrap(), "a b\nc'd\n$HOME\n\n");
    socket.close().await;
    f.finish().await;
}
