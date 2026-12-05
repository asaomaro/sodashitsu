use super::*;
use futures_util::StreamExt;
use sodashitsu_domain::{Direction, Edit};
use sodashitsu_protocol::local_tui::MOVE_PANE_PATH;

#[tokio::test]
async fn private_transfer_new_tab_preserves_runs_and_rejects_stale_plan() {
    let fixture = AgentHttpFixture::with_nested_project().await;
    let scope = scope(&fixture).await;
    let session = attach(fixture.config.state_dir.clone()).await.unwrap();
    let address = fixture.server.address();
    let mut socket = websocket(scope, address, &session.credential).await;
    let welcome = timeout(DEADLINE, socket.next())
        .await
        .unwrap()
        .unwrap()
        .unwrap();
    let welcome: serde_json::Value = serde_json::from_str(welcome.to_text().unwrap()).unwrap();
    let connection = welcome["connection_id"].as_str().unwrap();
    let mut candidate = websocket(scope, address, &session.credential).await;
    let welcome = timeout(DEADLINE, candidate.next())
        .await
        .unwrap()
        .unwrap()
        .unwrap();
    let welcome: serde_json::Value = serde_json::from_str(welcome.to_text().unwrap()).unwrap();
    let candidate_id = welcome["connection_id"].as_str().unwrap();
    let panes = &fixture.server.shared.panes;
    let added = panes
        .call(
            session.credential.clone(),
            panes::Operation::Edit(Edit::SplitPane {
                pane_id: fixture.pane,
                direction: Direction::Right,
                ratio: 0.5,
                cwd: fixture.root.to_str().unwrap().into(),
                shell: "/bin/cat".into(),
            }),
        )
        .await
        .unwrap();
    let other: Uuid = added["pane_id"].as_str().unwrap().parse().unwrap();
    let status = panes
        .call(session.credential.clone(), panes::Operation::Status(other))
        .await
        .unwrap();
    let document = panes.source().current().unwrap();
    let w = &document.snapshot().workspaces[0];
    let tab = &w.tabs[0];
    let mut runs = vec![
        serde_json::json!({"pane_id":fixture.pane,"run_id":fixture.run}),
        serde_json::json!({"pane_id":other,"run_id":status["run_id"]}),
    ];
    runs.sort_by_key(|r| r["pane_id"].as_str().unwrap().to_owned());
    let screen = serde_json::json!({"workspace_id":w.id,"tab_id":tab.id,"selected_pane_id":fixture.pane,"layout_digest":sodashitsu_domain::terminal_layout_digest(&tab.layout,tab.zoomed_pane_id,[fixture.pane,other]).unwrap(),"visible_runs":runs,"input":{"pane_id":fixture.pane,"run_id":fixture.run},"saved_focus":document.snapshot().focus});
    let submit = async |id: &str, value: serde_json::Value| {
        let body = value.to_string();
        let mut stream = http_stream(scope).await;
        let request = format!(
            "POST {MOVE_PANE_PATH} HTTP/1.1\r\nHost: {address}\r\nOrigin: http://{address}\r\nCookie: soda_rust_session={}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nsoda-connection-id: {id}\r\nConnection: close\r\n\r\n{body}",
            session.credential.expose(),
            body.len()
        );
        stream.write_all(request.as_bytes()).await.unwrap();
        let mut response = Vec::new();
        timeout(DEADLINE, stream.read_to_end(&mut response))
            .await
            .unwrap()
            .unwrap();
        let text = String::from_utf8(response).unwrap();
        let (head, body) = text.split_once("\r\n\r\n").unwrap();
        (
            head.to_owned(),
            serde_json::from_str::<serde_json::Value>(body).unwrap(),
        )
    };
    for (extra, expected) in [(0, "HTTP/1.1 200"), (1, "HTTP/1.1 413")] {
        let mut body = serde_json::json!({"op":"begin","screen":screen})
            .to_string()
            .into_bytes();
        body.resize(
            sodashitsu_protocol::local_tui::MOVE_PANE_BODY_BYTES + extra,
            b' ',
        );
        let mut stream = http_stream(scope).await;
        let head = format!(
            "POST {MOVE_PANE_PATH} HTTP/1.1\r\nHost: {address}\r\nOrigin: http://{address}\r\nCookie: soda_rust_session={}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nsoda-connection-id: {connection}\r\nConnection: close\r\n\r\n",
            session.credential.expose(),
            body.len()
        );
        stream.write_all(head.as_bytes()).await.unwrap();
        stream.write_all(&body).await.unwrap();
        let mut response = Vec::new();
        timeout(DEADLINE, stream.read_to_end(&mut response))
            .await
            .unwrap()
            .unwrap();
        assert!(String::from_utf8(response).unwrap().starts_with(expected));
    }
    // A normal Web request must include its live connection ID.
    let remote = fixture
        .client
        .post(format!("{}{MOVE_PANE_PATH}", fixture.server.url()))
        .header("cookie", &fixture.cookie)
        .json(&serde_json::json!({"op":"begin","screen":screen}))
        .send()
        .await
        .unwrap();
    assert_eq!(remote.status(), 400);
    assert_eq!(
        remote.json::<serde_json::Value>().await.unwrap(),
        serde_json::json!({"status":"rejected", "code":"invalid_input"})
    );
    let mut invalid = serde_json::json!({"op":"begin","screen":screen});
    invalid["screen"].as_object_mut().unwrap().remove("input");
    let (invalid_head, _) = submit(connection, invalid).await;
    assert!(invalid_head.starts_with("HTTP/1.1 400"));
    let (_, begun) = submit(
        connection,
        serde_json::json!({"op":"begin","screen":screen}),
    )
    .await;
    assert_eq!(begun["result"]["op"], "begun");
    let source = begun["result"]["source"].clone();
    let choice = begun["result"]["targets"][0]["choices"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["destination"]["kind"] == "new_tab")
        .unwrap()
        .clone();
    let prepare = serde_json::json!({"op":"prepare","source":source,"destination":choice["destination"],"choice_digest":choice["digest"]});
    let (_, denied) = submit(candidate_id, prepare.clone()).await;
    assert_eq!(denied["code"], "unauthorized");
    let (_, prepared) = submit(connection, prepare).await;
    let plan = prepared["result"]["plan"].clone();
    assert!(plan["reserved_id"].is_string());
    let mut bad = plan.clone();
    bad["digest"][0] = (bad["digest"][0].as_u64().unwrap() ^ 1).into();
    let (_, rejected) = submit(connection, serde_json::json!({"op":"apply","plan":bad})).await;
    assert_eq!(rejected["code"], "target_changed");
    let (_, applied) = submit(connection, serde_json::json!({"op":"apply","plan":plan})).await;
    assert_eq!(applied["result"]["op"], "applied");
    let (_, verified) = submit(
        candidate_id,
        serde_json::json!({"op":"verify","expected":applied["result"]["after"]}),
    )
    .await;
    assert_eq!(verified["result"]["op"], "verified");
    let (_, repeated) = submit(connection, serde_json::json!({"op":"apply","plan":plan})).await;
    assert_eq!(repeated["code"], "target_changed");
    let doc = panes.source().current().unwrap();
    let w = &doc.snapshot().workspaces[0];
    let moved = w
        .tabs
        .iter()
        .find(|t| t.id.to_string() == plan["reserved_id"].as_str().unwrap())
        .unwrap();
    assert_eq!(moved.panes.len(), 1);
    assert_eq!(moved.panes[0].id, fixture.pane);
    assert_eq!(
        w.tabs
            .iter()
            .flat_map(|t| &t.panes)
            .filter(|p| p.id == fixture.pane)
            .count(),
        1
    );
    let status_after = panes
        .call(session.credential.clone(), panes::Operation::Status(other))
        .await
        .unwrap();
    assert_eq!(status_after["run_id"], status["run_id"]);
    let source_after = panes
        .call(
            session.credential.clone(),
            panes::Operation::Status(fixture.pane),
        )
        .await
        .unwrap();
    assert_eq!(source_after["run_id"], fixture.run.to_string());
    let (_, next) = submit(
        connection,
        serde_json::json!({"op":"begin","screen":applied["result"]["after"]["screen"]}),
    )
    .await;
    let existing = next["result"]["targets"][0]["choices"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["destination"]["kind"] == "existing")
        .unwrap()
        .clone();
    let (_, prepared) = submit(
        connection,
        serde_json::json!({"op":"prepare", "source":next["result"]["source"],
        "destination":existing["destination"], "choice_digest":existing["digest"]}),
    )
    .await;
    let second_plan = prepared["result"]["plan"].clone();
    let body = serde_json::json!({"op":"apply","plan":second_plan}).to_string();
    let (entered, release) = fixture.server.shared.files.pause_next_domain_save();
    let mut stream = http_stream(scope).await;
    let request = format!(
        "POST {MOVE_PANE_PATH} HTTP/1.1\r\nHost: {address}\r\nOrigin: http://{address}\r\nCookie: soda_rust_session={}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nsoda-connection-id: {connection}\r\nConnection: close\r\n\r\n{body}",
        session.credential.expose(),
        body.len()
    );
    stream.write_all(request.as_bytes()).await.unwrap();
    timeout(DEADLINE, entered).await.unwrap().unwrap();
    drop(stream);
    release.send(()).unwrap();
    timeout(DEADLINE, async {
        loop {
            let (_, verified) = submit(
                candidate_id,
                serde_json::json!({"op":"verify","expected":second_plan["after"]}),
            )
            .await;
            if verified["result"]["op"] == "verified" {
                break;
            }
            tokio::task::yield_now().await;
        }
    })
    .await
    .unwrap();
    let saved = sodashitsu_domain::SessionDocument::parse(
        &std::fs::read(fixture.config.state_dir.join("session.json")).unwrap(),
    )
    .unwrap();
    assert_eq!(saved.snapshot().workspaces[0].tabs.len(), 1);
    assert_eq!(saved.snapshot().workspaces[0].tabs[0].panes.len(), 2);
    let final_status = panes
        .call(
            session.credential.clone(),
            panes::Operation::Status(fixture.pane),
        )
        .await
        .unwrap();
    assert_eq!(final_status["run_id"], source_after["run_id"]);
    assert_eq!(final_status["pid"], source_after["pid"]);
    let other_workspace = panes
        .call(
            session.credential.clone(),
            panes::Operation::Edit(Edit::AddWorkspace {
                cwd: fixture.root.to_str().unwrap().into(),
                shell: "/bin/cat".into(),
            }),
        )
        .await
        .unwrap();
    let doc = panes.source().current().unwrap();
    let mut screen = second_plan["after"]["screen"].clone();
    screen["saved_focus"] = serde_json::to_value(&doc.snapshot().focus).unwrap();
    let (_, begun) = submit(
        connection,
        serde_json::json!({"op":"begin", "screen":screen}),
    )
    .await;
    let target = begun["result"]["targets"]
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["workspace_id"] == other_workspace["workspace_id"])
        .unwrap();
    let choice = target["choices"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["destination"]["kind"] == "new_tab")
        .unwrap();
    let (_, rejected) = submit(
        connection,
        serde_json::json!({"op":"prepare", "source":begun["result"]["source"],
        "destination":choice["destination"], "choice_digest":choice["digest"]}),
    )
    .await;
    assert_eq!(rejected["code"], "different_worktree");
    let current = panes.source().current().unwrap();
    assert_eq!(
        current
            .snapshot()
            .workspaces
            .iter()
            .flat_map(|w| &w.tabs)
            .flat_map(|t| &t.panes)
            .filter(|p| p.id == fixture.pane)
            .count(),
        1
    );
}

#[tokio::test]
async fn transfer_cutover_publishes_after_replacement_even_if_cleanup_fails() {
    let fixture = AgentHttpFixture::with_nested_project().await;
    let scope = scope(&fixture).await;
    let session = attach(fixture.config.state_dir.clone()).await.unwrap();
    let address = fixture.server.address();
    let mut socket = websocket(scope, address, &session.credential).await;
    let welcome = timeout(DEADLINE, socket.next())
        .await
        .unwrap()
        .unwrap()
        .unwrap();
    let welcome: serde_json::Value = serde_json::from_str(welcome.to_text().unwrap()).unwrap();
    let connection = welcome["connection_id"].as_str().unwrap();
    let mut candidate = websocket(scope, address, &session.credential).await;
    let welcome = timeout(DEADLINE, candidate.next())
        .await
        .unwrap()
        .unwrap()
        .unwrap();
    let welcome: serde_json::Value = serde_json::from_str(welcome.to_text().unwrap()).unwrap();
    let _candidate_id = welcome["connection_id"].as_str().unwrap();
    let panes = &fixture.server.shared.panes;
    let added = panes
        .call(
            session.credential.clone(),
            panes::Operation::Edit(Edit::SplitPane {
                pane_id: fixture.pane,
                direction: Direction::Right,
                ratio: 0.5,
                cwd: fixture.root.to_str().unwrap().into(),
                shell: "/bin/cat".into(),
            }),
        )
        .await
        .unwrap();
    let other: Uuid = added["pane_id"].as_str().unwrap().parse().unwrap();
    let status = panes
        .call(session.credential.clone(), panes::Operation::Status(other))
        .await
        .unwrap();
    let document = panes.source().current().unwrap();
    let w = &document.snapshot().workspaces[0];
    let tab = &w.tabs[0];
    let mut runs = vec![
        serde_json::json!({"pane_id":fixture.pane,"run_id":fixture.run}),
        serde_json::json!({"pane_id":other,"run_id":status["run_id"]}),
    ];
    runs.sort_by_key(|r| r["pane_id"].as_str().unwrap().to_owned());
    let screen = serde_json::json!({"workspace_id":w.id,"tab_id":tab.id,"selected_pane_id":fixture.pane,"layout_digest":sodashitsu_domain::terminal_layout_digest(&tab.layout,tab.zoomed_pane_id,[fixture.pane,other]).unwrap(),"visible_runs":runs,"input":{"pane_id":fixture.pane,"run_id":fixture.run},"saved_focus":document.snapshot().focus});
    let submit = async |id: &str, value: serde_json::Value| {
        let body = value.to_string();
        let mut stream = http_stream(scope).await;
        let request = format!(
            "POST {MOVE_PANE_PATH} HTTP/1.1\r\nHost: {address}\r\nOrigin: http://{address}\r\nCookie: soda_rust_session={}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nsoda-connection-id: {id}\r\nConnection: close\r\n\r\n{body}",
            session.credential.expose(),
            body.len()
        );
        stream.write_all(request.as_bytes()).await.unwrap();
        let mut response = Vec::new();
        timeout(DEADLINE, stream.read_to_end(&mut response))
            .await
            .unwrap()
            .unwrap();
        let text = String::from_utf8(response).unwrap();
        let (head, body) = text.split_once("\r\n\r\n").unwrap();
        (
            head.to_owned(),
            serde_json::from_str::<serde_json::Value>(body).unwrap(),
        )
    };
    let (_, begun) = submit(
        connection,
        serde_json::json!({"op":"begin","screen":screen}),
    )
    .await;
    let choice = begun["result"]["targets"][0]["choices"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["destination"]["kind"] == "new_tab")
        .unwrap()
        .clone();
    let (_, prepared) = submit(
        connection,
        serde_json::json!({"op":"prepare", "source":begun["result"]["source"],
        "destination":choice["destination"], "choice_digest":choice["digest"]}),
    )
    .await;
    let plan = prepared["result"]["plan"].clone();
    let (ready, release) = fixture.server.shared.files.pause_next_domain_prepared();
    let (published, resume) = fixture.server.shared.files.pause_next_domain_publication();
    let body = serde_json::json!({"op":"apply", "plan":plan}).to_string();
    let mut stream = http_stream(scope).await;
    let request = format!(
        "POST {MOVE_PANE_PATH} HTTP/1.1\r\nHost: {address}\r\nOrigin: http://{address}\r\nCookie: soda_rust_session={}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nsoda-connection-id: {connection}\r\nConnection: close\r\n\r\n{body}",
        session.credential.expose(),
        body.len()
    );
    stream.write_all(request.as_bytes()).await.unwrap();
    timeout(DEADLINE, ready).await.unwrap().unwrap();
    let temporary = std::fs::read_dir(&fixture.config.state_dir)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .find(|path| {
            path.file_name()
                .unwrap()
                .to_str()
                .unwrap()
                .starts_with(".soda-tmp-")
        })
        .unwrap();
    std::fs::write(temporary.join("foreign"), b"fixture").unwrap();
    release.send(()).unwrap();
    timeout(DEADLINE, published).await.unwrap().unwrap();
    assert_eq!(
        panes.source().current().unwrap().snapshot().workspaces[0]
            .tabs
            .len(),
        1
    );
    resume.send(()).unwrap();
    let mut response = Vec::new();
    timeout(DEADLINE, stream.read_to_end(&mut response))
        .await
        .unwrap()
        .unwrap();
    let current = panes.source().current().unwrap();
    let saved = sodashitsu_domain::SessionDocument::parse(
        &std::fs::read(fixture.config.state_dir.join("session.json")).unwrap(),
    )
    .unwrap();
    assert_eq!(saved.snapshot().workspaces[0].tabs.len(), 2);
    assert_eq!(current.snapshot().workspaces[0].tabs.len(), 2);
    assert_eq!(
        current.snapshot().focus.as_ref().unwrap().pane_id,
        fixture.pane
    );
    assert!(temporary.join("foreign").exists());
}

#[tokio::test]
async fn transfer_before_replacement_failure_keeps_old_source() {
    let fixture = AgentHttpFixture::with_nested_project().await;
    let scope = scope(&fixture).await;
    let session = attach(fixture.config.state_dir.clone()).await.unwrap();
    let address = fixture.server.address();
    let mut socket = websocket(scope, address, &session.credential).await;
    let welcome = timeout(DEADLINE, socket.next())
        .await
        .unwrap()
        .unwrap()
        .unwrap();
    let welcome: serde_json::Value = serde_json::from_str(welcome.to_text().unwrap()).unwrap();
    let connection = welcome["connection_id"].as_str().unwrap();
    let mut candidate = websocket(scope, address, &session.credential).await;
    let welcome = timeout(DEADLINE, candidate.next())
        .await
        .unwrap()
        .unwrap()
        .unwrap();
    let welcome: serde_json::Value = serde_json::from_str(welcome.to_text().unwrap()).unwrap();
    let _candidate_id = welcome["connection_id"].as_str().unwrap();
    let panes = &fixture.server.shared.panes;
    let added = panes
        .call(
            session.credential.clone(),
            panes::Operation::Edit(Edit::SplitPane {
                pane_id: fixture.pane,
                direction: Direction::Right,
                ratio: 0.5,
                cwd: fixture.root.to_str().unwrap().into(),
                shell: "/bin/cat".into(),
            }),
        )
        .await
        .unwrap();
    let other: Uuid = added["pane_id"].as_str().unwrap().parse().unwrap();
    let status = panes
        .call(session.credential.clone(), panes::Operation::Status(other))
        .await
        .unwrap();
    let document = panes.source().current().unwrap();
    let w = &document.snapshot().workspaces[0];
    let tab = &w.tabs[0];
    let mut runs = vec![
        serde_json::json!({"pane_id":fixture.pane,"run_id":fixture.run}),
        serde_json::json!({"pane_id":other,"run_id":status["run_id"]}),
    ];
    runs.sort_by_key(|r| r["pane_id"].as_str().unwrap().to_owned());
    let screen = serde_json::json!({"workspace_id":w.id,"tab_id":tab.id,"selected_pane_id":fixture.pane,"layout_digest":sodashitsu_domain::terminal_layout_digest(&tab.layout,tab.zoomed_pane_id,[fixture.pane,other]).unwrap(),"visible_runs":runs,"input":{"pane_id":fixture.pane,"run_id":fixture.run},"saved_focus":document.snapshot().focus});
    let submit = async |id: &str, value: serde_json::Value| {
        let body = value.to_string();
        let mut stream = http_stream(scope).await;
        let request = format!(
            "POST {MOVE_PANE_PATH} HTTP/1.1\r\nHost: {address}\r\nOrigin: http://{address}\r\nCookie: soda_rust_session={}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nsoda-connection-id: {id}\r\nConnection: close\r\n\r\n{body}",
            session.credential.expose(),
            body.len()
        );
        stream.write_all(request.as_bytes()).await.unwrap();
        let mut response = Vec::new();
        timeout(DEADLINE, stream.read_to_end(&mut response))
            .await
            .unwrap()
            .unwrap();
        let text = String::from_utf8(response).unwrap();
        let (head, body) = text.split_once("\r\n\r\n").unwrap();
        (
            head.to_owned(),
            serde_json::from_str::<serde_json::Value>(body).unwrap(),
        )
    };
    let (_, begun) = submit(
        connection,
        serde_json::json!({"op":"begin","screen":screen}),
    )
    .await;
    let choice = begun["result"]["targets"][0]["choices"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["destination"]["kind"] == "new_tab")
        .unwrap()
        .clone();
    let (_, prepared) = submit(
        connection,
        serde_json::json!({"op":"prepare", "source":begun["result"]["source"],
        "destination":choice["destination"], "choice_digest":choice["digest"]}),
    )
    .await;
    let plan = prepared["result"]["plan"].clone();
    let original = panes.source().current().unwrap();
    let mut changed = original.snapshot().clone();
    changed.saved_ms += 1;
    let conflicting = sodashitsu_domain::SessionDocument::new(changed).unwrap();
    let (entered, release) = fixture.server.shared.files.pause_next_domain_save();
    let body = serde_json::json!({"op":"apply", "plan":plan}).to_string();
    let mut stream = http_stream(scope).await;
    let request = format!(
        "POST {MOVE_PANE_PATH} HTTP/1.1\r\nHost: {address}\r\nOrigin: http://{address}\r\nCookie: soda_rust_session={}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nsoda-connection-id: {connection}\r\nConnection: close\r\n\r\n{body}",
        session.credential.expose(),
        body.len()
    );
    stream.write_all(request.as_bytes()).await.unwrap();
    timeout(DEADLINE, entered).await.unwrap().unwrap();
    std::fs::write(
        fixture.config.state_dir.join("session.json"),
        conflicting.to_json().unwrap(),
    )
    .unwrap();
    release.send(()).unwrap();
    let mut response = Vec::new();
    timeout(DEADLINE, stream.read_to_end(&mut response))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(*panes.source().current().unwrap(), *original);
    let saved = sodashitsu_domain::SessionDocument::parse(
        &std::fs::read(fixture.config.state_dir.join("session.json")).unwrap(),
    )
    .unwrap();
    assert_eq!(saved, conflicting);
    assert_eq!(saved.snapshot().workspaces[0].tabs.len(), 1);
}

#[tokio::test]
async fn transfer_begin_fits_full_workspace_budget_without_starting_processes() {
    use std::os::unix::fs::{DirBuilderExt, PermissionsExt};
    let root = tempfile::tempdir().unwrap();
    let state = root.path().join("state");
    std::fs::DirBuilder::new()
        .mode(0o700)
        .create(&state)
        .unwrap();
    let mut snapshot = sodashitsu_domain::Snapshot::empty(0);
    for _ in 0..64 {
        let mut ws = sodashitsu_domain::Workspace::single(
            root.path().to_str().unwrap().into(),
            "/bin/cat".into(),
        )
        .unwrap();
        ws.label = format!("\n{}", "\\\"".repeat(100));
        ws.tabs[0].label = ws.label.clone();
        snapshot.workspaces.push(ws);
    }
    let first = &snapshot.workspaces[0];
    let (ws_id, tab_id, pane_id) = (first.id, first.tabs[0].id, first.tabs[0].panes[0].id);
    let digest =
        sodashitsu_domain::terminal_layout_digest(&first.tabs[0].layout, None, [pane_id]).unwrap();
    let document = sodashitsu_domain::SessionDocument::new(snapshot).unwrap();
    let file = state.join("session.json");
    std::fs::write(&file, document.to_json().unwrap()).unwrap();
    std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o600)).unwrap();
    let config = Config {
        state_dir: state.clone(),
        listen: "127.0.0.1:0".parse().unwrap(),
        tls: None,
    };
    let server = Server::start(config.clone()).await.unwrap();
    let located = Located::read(state.clone()).await.unwrap();
    let scope = Scope {
        instance: located.record.instance(),
        device: located.root.identity.device,
        inode: located.root.identity.inode,
    };
    let session = attach(state).await.unwrap();
    let address = server.address();
    let mut socket = websocket(scope, address, &session.credential).await;
    let welcome = timeout(DEADLINE, socket.next())
        .await
        .unwrap()
        .unwrap()
        .unwrap();
    let welcome: serde_json::Value = serde_json::from_str(welcome.to_text().unwrap()).unwrap();
    let connection = welcome["connection_id"].as_str().unwrap();
    let body = serde_json::json!({"op":"begin","screen":{"workspace_id":ws_id,"tab_id":tab_id,
        "selected_pane_id":pane_id,"layout_digest":digest,"visible_runs":[],"input":null,"saved_focus":null}}).to_string();
    let mut stream = http_stream(scope).await;
    let request = format!(
        "POST {MOVE_PANE_PATH} HTTP/1.1\r\nHost: {address}\r\nOrigin: http://{address}\r\nCookie: soda_rust_session={}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nsoda-connection-id: {connection}\r\nConnection: close\r\n\r\n{body}",
        session.credential.expose(),
        body.len()
    );
    stream.write_all(request.as_bytes()).await.unwrap();
    let mut response = Vec::new();
    timeout(DEADLINE, stream.read_to_end(&mut response))
        .await
        .unwrap()
        .unwrap();
    let text = String::from_utf8(response).unwrap();
    let (head, body) = text.split_once("\r\n\r\n").unwrap();
    assert!(head.starts_with("HTTP/1.1 200"));
    assert!(body.len() < sodashitsu_protocol::local_tui::MOVE_PANE_BODY_BYTES);
    let reply: serde_json::Value = serde_json::from_str(body).unwrap();
    let targets = reply["result"]["targets"].as_array().unwrap();
    assert_eq!(targets.len(), 64);
    assert_eq!(
        targets
            .iter()
            .map(|t| t["choices"].as_array().unwrap().len())
            .sum::<usize>(),
        127
    );
    for target in targets {
        let label = target["label"].as_str().unwrap();
        assert!(label.len() <= 128 && !label.chars().any(char::is_control));
    }
}
