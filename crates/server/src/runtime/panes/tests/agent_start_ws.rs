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

async fn name_shell(f: &AgentHttpFixture) -> (Uuid, Uuid, Uuid) {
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
    (workspace, pane, claim.target.run_id)
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn named_start_reserves_before_input_binds_and_survives_connection_close() {
    use sodashitsu_protocol::agent_start::{NameStatus, NameStatusReply, Target};
    let f = AgentHttpFixture::new().await;
    let (workspace, pane, run) = name_shell(&f).await;
    let (other_workspace, other_pane, other_run) = name_shell(&f).await;
    let folder = f.root.join("named-start-engine");
    let (_, captured) = crate::runtime::test_graph_pty::recording_claude(&folder);
    f.server
        .shared
        .operator_requests
        .set_launch_path_for_test(folder.clone().into_os_string());
    let args = vec![
        folder.join("read.py").to_string_lossy().into_owned(),
        captured.to_string_lossy().into_owned(),
    ];
    let mut socket = Socket::open(&f, &f.cookie).await;
    let start = json!({"workspace_id":workspace,"pane_id":pane,"run_id":run,"engine":"claude","argv":args,"name":"lead","name_wait_ms":20000});
    let reply = socket.call("agent_start", Some(start)).await;
    assert_eq!(
        reply["result"]["command"]["write"]["outcome"], "written",
        "{reply}"
    );
    let operation: Uuid = serde_json::from_value(reply["result"]["operation_id"].clone()).unwrap();
    let mut peer = Socket::open(&f, &f.cookie).await;
    let conflict = peer.call("agent_start", Some(json!({"workspace_id":other_workspace,"pane_id":other_pane,"run_id":other_run,"engine":"claude","argv":[],"name":"lead","name_wait_ms":10000}))).await;
    assert_eq!(
        conflict["error"]["code"], "agent_name_conflict",
        "{conflict}"
    );
    let target = Target::new(workspace, pane, run).unwrap();
    let before = socket
        .call(
            "agent_start_name_status",
            Some(json!({"operation_id":operation})),
        )
        .await;
    assert!(matches!(
        NameStatusReply::parse(&before["result"], target, operation)
            .unwrap()
            .status,
        NameStatus::Pending
    ));
    let agent = tokio::time::timeout(Duration::from_secs(4), async {
        loop {
            let response = f
                .client
                .post(format!("{}/api/v1/agents/observe", f.server.url()))
                .header("cookie", &f.cookie)
                .json(&json!({"workspace_id":workspace,"pane_id":pane,"run_id":run}))
                .send()
                .await
                .unwrap();
            if response.status().is_success()
                && let Ok(value) =
                    sodashitsu_agent_observation::Reply::parse(&response.bytes().await.unwrap())
                && let Some(agent) = value.agent().filter(|a| a.name().is_some())
            {
                break agent;
            }
            tokio::time::sleep(Duration::from_millis(150)).await;
        }
    })
    .await
    .unwrap();
    let status = socket
        .call(
            "agent_start_name_status",
            Some(json!({"operation_id":operation})),
        )
        .await;
    assert_eq!(
        NameStatusReply::parse(&status["result"], target, operation)
            .unwrap()
            .status,
        NameStatus::Bound {
            agent_id: agent.id()
        }
    );
    let unauthorized = peer
        .call(
            "agent_start_name_status",
            Some(json!({"operation_id":operation})),
        )
        .await;
    assert_eq!(unauthorized["error"]["code"], "not_found");
    socket.close().await;
    let resolved = peer
        .call("agent_name_resolve", Some(json!({"name":"lead"})))
        .await;
    assert_eq!(
        resolved["result"]["target"]["agent_id"],
        json!(agent.id()),
        "{resolved}"
    );
    peer.close().await;
    f.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn named_start_wrong_engine_fails_without_assigning_name() {
    use sodashitsu_protocol::agent_start::{NameFailure, NameStatus, NameStatusReply, Target};
    let f = AgentHttpFixture::new().await;
    let (workspace, pane, run) = name_shell(&f).await;
    let folder = f.root.join("named-wrong-engine");
    let (_, captured) = crate::runtime::test_graph_pty::recording_agent(&folder);
    let wrapper = folder.join("claude");
    fs::write(
        &wrapper,
        format!(
            "#!/bin/sh\nexec '{}' \"$@\"\n",
            folder.join("codex").display()
        ),
    )
    .unwrap();
    fs::set_permissions(&wrapper, fs::Permissions::from_mode(0o700)).unwrap();
    f.server
        .shared
        .operator_requests
        .set_launch_path_for_test(folder.clone().into_os_string());
    let mut socket = Socket::open(&f, &f.cookie).await;
    let start = json!({"workspace_id":workspace,"pane_id":pane,"run_id":run,"engine":"claude","argv":[folder.join("read.py"),captured],"name":"wrong","name_wait_ms":20000});
    let reply = socket.call("agent_start", Some(start)).await;
    assert_eq!(
        reply["result"]["command"]["write"]["outcome"], "written",
        "{reply}"
    );
    let operation: Uuid = serde_json::from_value(reply["result"]["operation_id"].clone()).unwrap();
    let target = Target::new(workspace, pane, run).unwrap();
    let agent = tokio::time::timeout(Duration::from_secs(4), async {
        loop {
            let response = f
                .client
                .post(format!("{}/api/v1/agents/observe", f.server.url()))
                .header("cookie", &f.cookie)
                .json(&json!({"workspace_id":workspace,"pane_id":pane,"run_id":run}))
                .send()
                .await
                .unwrap();
            if response.status().is_success()
                && let Ok(value) =
                    sodashitsu_agent_observation::Reply::parse(&response.bytes().await.unwrap())
                && let Some(agent) = value.agent()
            {
                break agent;
            }
            tokio::time::sleep(Duration::from_millis(150)).await;
        }
    })
    .await
    .unwrap();
    assert_eq!(agent.kind(), sodashitsu_agent_observation::Kind::Codex);
    assert_eq!(agent.name(), None);
    let status = socket
        .call(
            "agent_start_name_status",
            Some(json!({"operation_id":operation})),
        )
        .await;
    assert_eq!(
        NameStatusReply::parse(&status["result"], target, operation)
            .unwrap()
            .status,
        NameStatus::Failed {
            error: NameFailure::WrongEngine
        }
    );
    socket.close().await;
    f.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn named_start_deadline_stops_command_and_releases_reservation() {
    let f = AgentHttpFixture::new().await;
    let (workspace, pane, run) = name_shell(&f).await;
    let (other_workspace, other_pane, other_run) = name_shell(&f).await;
    let folder = f.root.join("named-deadline-bin");
    fs::create_dir(&folder).unwrap();
    let marker = f.root.join("deadline-executed");
    let binary = folder.join("claude");
    fs::write(
        &binary,
        format!("#!/bin/sh\nprintf ran > '{}'\n", marker.display()),
    )
    .unwrap();
    fs::set_permissions(&binary, fs::Permissions::from_mode(0o700)).unwrap();
    f.server
        .shared
        .operator_requests
        .set_launch_path_for_test(folder.into_os_string());
    let mut first = Socket::open(&f, &f.cookie).await;
    let result = first.call("agent_start", Some(json!({"workspace_id":workspace,"pane_id":pane,"run_id":run,"engine":"claude","argv":[],"name":"limited","name_wait_ms":50}))).await;
    assert_ne!(
        result["result"]["command"]["write"]["outcome"], "written",
        "{result}"
    );
    assert!(!marker.exists());
    let mut second = Socket::open(&f, &f.cookie).await;
    let next = second.call("agent_start", Some(json!({"workspace_id":other_workspace,"pane_id":other_pane,"run_id":other_run,"engine":"claude","argv":[],"name":"limited","name_wait_ms":5000}))).await;
    assert_eq!(
        next["result"]["command"]["write"]["outcome"], "written",
        "{next}"
    );
    first.close().await;
    second.close().await;
    f.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn named_start_disconnect_releases_unbound_name() {
    let f = AgentHttpFixture::new().await;
    let (workspace, pane, run) = name_shell(&f).await;
    let (other_workspace, other_pane, other_run) = name_shell(&f).await;
    let folder = f.root.join("named-disconnect-bin");
    let _ = crate::runtime::test_graph_pty::recording_claude(&folder);
    f.server
        .shared
        .operator_requests
        .set_launch_path_for_test(folder.clone().into_os_string());
    let args = json!([folder.join("read.py"), folder.join("bytes")]);
    let mut first = Socket::open(&f, &f.cookie).await;
    let result = first.call("agent_start", Some(json!({"workspace_id":workspace,"pane_id":pane,"run_id":run,"engine":"claude","argv":args,"name":"released","name_wait_ms":10000}))).await;
    assert_eq!(
        result["result"]["command"]["write"]["outcome"], "written",
        "{result}"
    );
    let operation: Uuid = serde_json::from_value(result["result"]["operation_id"].clone()).unwrap();
    first.close().await;
    tokio::time::timeout(Duration::from_secs(2), async {
        while f.server.shared.agents.names.start_exists(operation) {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .unwrap();
    let mut second = Socket::open(&f, &f.cookie).await;
    let next = second.call("agent_start", Some(json!({"workspace_id":other_workspace,"pane_id":other_pane,"run_id":other_run,"engine":"claude","argv":[],"name":"released","name_wait_ms":5000}))).await;
    assert_eq!(
        next["result"]["command"]["write"]["outcome"], "written",
        "{next}"
    );
    second.close().await;
    f.finish().await;
}
