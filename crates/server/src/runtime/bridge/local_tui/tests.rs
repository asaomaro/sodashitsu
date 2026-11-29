use super::*;
use crate::{
    auth::Command,
    runtime::{
        Config, Server, auth_command, bridge::endpoint::Located, http::AgentHttpFixture, panes,
    },
};
use sodashitsu_protocol::local_tui::{
    BOOTSTRAP_HEADER_BYTES, DisplayedRun, FOCUS_TAB_PATH, SPLIT_TAB_PATH, TabFocus, TabSplit,
    ZOOM_TAB_PATH,
};
use tokio_tungstenite::{
    WebSocketStream,
    tungstenite::{client::IntoClientRequest, http::header},
};

#[tokio::test]
async fn private_local_tui_initial_tab_is_atomic_and_restores_current_selection() {
    use serde_json::json;
    use sodashitsu_protocol::local_tui::INITIAL_TAB_PATH;

    let root = tempfile::tempdir().unwrap();
    let state = root.path().join("state");
    let config = Config {
        state_dir: state.clone(),
        listen: "127.0.0.1:0".parse().unwrap(),
        tls: None,
    };
    let server = Server::start(config.clone()).await.unwrap();
    let a = attach(state.clone()).await.unwrap();
    let b = attach(state.clone()).await.unwrap();
    let first = root.path().to_str().unwrap();
    let second = state.to_str().unwrap();
    let _ = rustls::crypto::ring::default_provider().install_default();
    let public = reqwest::Client::builder()
        .no_proxy()
        .build()
        .unwrap()
        .post(format!("{}{INITIAL_TAB_PATH}", server.url()))
        .header(header::ORIGIN, server.url())
        .header(
            header::COOKIE,
            format!("soda_rust_session={}", a.credential.expose()),
        )
        .json(&json!({"cwd":first,"shell":"/bin/cat"}))
        .send()
        .await
        .unwrap();
    assert_eq!(public.status(), reqwest::StatusCode::NOT_FOUND);
    assert!(
        server
            .shared
            .panes
            .source()
            .current()
            .unwrap()
            .snapshot()
            .workspaces
            .is_empty()
    );

    let (left, right) = tokio::join!(
        a.endpoint
            .initial_tab(a.credential.expose(), first, "/bin/cat"),
        b.endpoint
            .initial_tab(b.credential.expose(), second, "/bin/cat"),
    );
    let first_tab = left.unwrap();
    assert_eq!(right.unwrap(), first_tab);
    let initial = server.shared.panes.source().current().unwrap();
    let [workspace] = initial.snapshot().workspaces.as_slice() else {
        panic!("expected one workspace after simultaneous TUI requests");
    };
    assert_eq!(workspace.active_tab_id, first_tab);
    assert!(workspace.cwd == first || workspace.cwd == second);

    let selected = server
        .shared
        .panes
        .call(
            a.credential.clone(),
            panes::Operation::Create {
                cwd: first.to_owned(),
                shell: "/bin/cat".to_owned(),
            },
        )
        .await
        .unwrap();
    let selected_tab = selected["tab_id"]
        .as_str()
        .unwrap()
        .parse::<Uuid>()
        .unwrap();
    let selected_pane = selected["pane_id"]
        .as_str()
        .unwrap()
        .parse::<Uuid>()
        .unwrap();
    assert_ne!(selected_tab, first_tab);
    assert_eq!(
        a.endpoint
            .initial_tab(a.credential.expose(), first, "/bin/cat")
            .await
            .unwrap(),
        selected_tab
    );
    let before = server
        .shared
        .panes
        .call(
            a.credential.clone(),
            panes::Operation::Status(selected_pane),
        )
        .await
        .unwrap();
    assert_eq!(before["status"], "running");

    drop((a, b));
    server.shutdown().await.unwrap();
    let restarted = Server::start(config).await.unwrap();
    let session = attach(state).await.unwrap();
    let restored = session
        .endpoint
        .initial_tab(session.credential.expose(), first, "/bin/cat")
        .await
        .unwrap();
    assert_eq!(restored, selected_tab);
    let after = restarted
        .shared
        .panes
        .call(
            session.credential.clone(),
            panes::Operation::Status(selected_pane),
        )
        .await
        .unwrap();
    assert_eq!(after["status"], "running");
    assert_ne!(before["run_id"], after["run_id"]);
    assert_eq!(
        restarted
            .shared
            .panes
            .source()
            .current()
            .unwrap()
            .snapshot()
            .workspaces
            .len(),
        2
    );
    drop(session);
    restarted.shutdown().await.unwrap();
}

async fn scope(fixture: &AgentHttpFixture) -> Scope {
    let located = Located::read(fixture.config.state_dir.clone())
        .await
        .unwrap();
    Scope {
        instance: located.record.instance(),
        device: located.root.identity.device,
        inode: located.root.identity.inode,
    }
}

async fn dial(scope: Scope) -> UnixStream {
    let address =
        std::os::unix::net::SocketAddr::from_abstract_name(socket_name(scope.instance)).unwrap();
    timeout(DEADLINE, UnixStream::connect_addr(&address.into()))
        .await
        .unwrap()
        .unwrap()
}

async fn request(endpoint: Scope, scope: Scope, operation: Operation) -> UnixStream {
    let mut stream = dial(endpoint).await;
    stream
        .write_all(&Request { scope, operation }.encode())
        .await
        .unwrap();
    stream
}

async fn bootstrap(stream: &mut UnixStream) -> (SocketAddr, Secret) {
    let mut head = [0; BOOTSTRAP_HEADER_BYTES];
    timeout(DEADLINE, stream.read_exact(&mut head))
        .await
        .unwrap()
        .unwrap();
    let mut reply = head.to_vec();
    reply.resize(head.len() + Bootstrap::body_len(head).unwrap(), 0);
    timeout(DEADLINE, stream.read_exact(&mut reply[head.len()..]))
        .await
        .unwrap()
        .unwrap();
    let reply = Bootstrap::decode(&reply).unwrap();
    (reply.address, Secret::parse(reply.session).unwrap())
}

async fn http_stream(scope: Scope) -> UnixStream {
    let mut stream = request(scope, scope, Operation::Http).await;
    assert_eq!(
        timeout(DEADLINE, stream.read_u8()).await.unwrap().unwrap(),
        ACCEPTED
    );
    stream
}

async fn websocket(
    scope: Scope,
    address: SocketAddr,
    session: &Secret,
) -> WebSocketStream<UnixStream> {
    let mut upgrade = format!("ws://{address}/api/v1/ws")
        .into_client_request()
        .unwrap();
    let headers = upgrade.headers_mut();
    headers.insert(header::ORIGIN, format!("http://{address}").parse().unwrap());
    headers.insert(
        header::SEC_WEBSOCKET_PROTOCOL,
        sodashitsu_management_client::PROTOCOL.parse().unwrap(),
    );
    headers.insert(
        header::COOKIE,
        format!("soda_rust_session={}", session.expose())
            .parse()
            .unwrap(),
    );
    let stream = http_stream(scope).await;
    let (socket, _) = timeout(DEADLINE, tokio_tungstenite::client_async(upgrade, stream))
        .await
        .unwrap()
        .unwrap();
    socket
}

#[tokio::test]
async fn private_local_tui_tab_edits_require_the_displayed_tab_and_all_running_panes() {
    use futures_util::StreamExt;
    use sodashitsu_domain::{Direction, Edit, Layout, terminal_layout_digest};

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
    let connection = welcome["connection_id"]
        .as_str()
        .unwrap()
        .parse::<Uuid>()
        .unwrap();
    let panes = &fixture.server.shared.panes;
    let apply = async |edit| {
        panes
            .call(session.credential.clone(), panes::Operation::Edit(edit))
            .await
            .unwrap()
    };
    let split = apply(Edit::SplitPane {
        pane_id: fixture.pane,
        direction: Direction::Right,
        ratio: 0.5,
        cwd: fixture.root.to_str().unwrap().to_owned(),
        shell: "/bin/cat".to_owned(),
    })
    .await;
    let sibling = split["pane_id"].as_str().unwrap().parse::<Uuid>().unwrap();
    let status = panes
        .call(
            session.credential.clone(),
            panes::Operation::Status(sibling),
        )
        .await
        .unwrap();
    let sibling_run = status["run_id"].as_str().unwrap().parse::<Uuid>().unwrap();
    let snapshot = || panes.source().current().unwrap();
    let original = snapshot();
    let workspace = &original.snapshot().workspaces[0];
    let tab = &workspace.tabs[0];
    let mut focus = TabFocus {
        workspace_id: workspace.id,
        tab_id: tab.id,
        pane_id: fixture.pane,
        layout_digest: terminal_layout_digest(
            &tab.layout,
            tab.zoomed_pane_id,
            [fixture.pane, sibling],
        )
        .unwrap(),
        runs: vec![
            DisplayedRun {
                pane_id: fixture.pane,
                run_id: fixture.run,
            },
            DisplayedRun {
                pane_id: sibling,
                run_id: sibling_run,
            },
        ],
        waiting_notice_id: None,
    };
    let submit = async |path: &str, focus: &TabFocus, expected: &[u8]| {
        let body = serde_json::to_string(focus).unwrap();
        let mut stream = http_stream(scope).await;
        let request = format!(
            "POST {path} HTTP/1.1\r\nHost: {address}\r\nOrigin: http://{address}\r\nCookie: soda_rust_session={}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nsoda-connection-id: {connection}\r\nConnection: close\r\n\r\n{body}",
            session.credential.expose(),
            body.len(),
        );
        stream.write_all(request.as_bytes()).await.unwrap();
        let mut response = Vec::new();
        timeout(DEADLINE, stream.read_to_end(&mut response))
            .await
            .unwrap()
            .unwrap();
        assert!(
            response.starts_with(expected),
            "unexpected terminal tab edit response for {path}"
        );
        response
    };
    let split_down = format!("{SPLIT_TAB_PATH}/down");
    let Layout::Split { id: split_id, .. } = tab.layout else {
        panic!("fixture is missing its split");
    };
    apply(Edit::ResizeSplit {
        split_id,
        ratio: 0.6,
    })
    .await;
    let resized = snapshot();
    assert_ne!(resized.snapshot().workspaces[0].tabs[0].layout, tab.layout);
    submit(ZOOM_TAB_PATH, &focus, b"HTTP/1.1 409").await;
    submit(&split_down, &focus, b"HTTP/1.1 409").await;
    assert_eq!(
        snapshot().snapshot().workspaces[0].tabs[0],
        resized.snapshot().workspaces[0].tabs[0]
    );
    apply(Edit::ResizeSplit {
        split_id,
        ratio: 0.5,
    })
    .await;
    // A different pane is still a valid focus target in the ordinary editor, which
    // would clear this newer zoom. An older tab projection must not do so.
    apply(Edit::ZoomPane {
        pane_id: sibling,
        enabled: true,
    })
    .await;
    for path in [FOCUS_TAB_PATH, ZOOM_TAB_PATH, &split_down] {
        submit(path, &focus, b"HTTP/1.1 409").await;
    }
    assert_eq!(
        snapshot().snapshot().workspaces[0].tabs[0].zoomed_pane_id,
        Some(sibling)
    );
    apply(Edit::FocusPane {
        pane_id: fixture.pane,
    })
    .await;
    assert!(
        snapshot().snapshot().workspaces[0].tabs[0]
            .zoomed_pane_id
            .is_none()
    );

    let grant = fixture
        .server
        .shared
        .clients
        .connection(
            &fixture.server.shared.auth,
            session.credential.clone(),
            connection,
        )
        .unwrap();
    panes
        .call(
            session.credential.clone(),
            panes::Operation::Stop(sibling, sibling_run, grant),
        )
        .await
        .unwrap();
    panes
        .call(session.credential.clone(), panes::Operation::Start(sibling))
        .await
        .unwrap();
    apply(Edit::FocusPane { pane_id: sibling }).await;
    for path in [FOCUS_TAB_PATH, ZOOM_TAB_PATH, &split_down] {
        submit(path, &focus, b"HTTP/1.1 409").await;
    }
    assert_eq!(
        snapshot().snapshot().focus.as_ref().unwrap().pane_id,
        sibling
    );
    let status = panes
        .call(
            session.credential.clone(),
            panes::Operation::Status(sibling),
        )
        .await
        .unwrap();
    focus.runs[1].run_id = status["run_id"].as_str().unwrap().parse().unwrap();
    assert_ne!(focus.runs[1].run_id, sibling_run);
    focus.waiting_notice_id = Some(Uuid::from_u128(542));
    submit(FOCUS_TAB_PATH, &focus, b"HTTP/1.1 409").await;
    submit(ZOOM_TAB_PATH, &focus, b"HTTP/1.1 400").await;
    focus.waiting_notice_id = Some(Uuid::nil());
    submit(FOCUS_TAB_PATH, &focus, b"HTTP/1.1 400").await;
    submit(ZOOM_TAB_PATH, &focus, b"HTTP/1.1 400").await;
    assert_eq!(
        snapshot().snapshot().focus.as_ref().unwrap().pane_id,
        sibling
    );
    focus.waiting_notice_id = None;
    let original_runs = focus.runs.clone();
    let original_digest = focus.layout_digest;
    submit(FOCUS_TAB_PATH, &focus, b"HTTP/1.1 200").await;
    assert_eq!(
        snapshot().snapshot().focus.as_ref().unwrap().pane_id,
        fixture.pane
    );
    submit(ZOOM_TAB_PATH, &focus, b"HTTP/1.1 200").await;
    submit(ZOOM_TAB_PATH, &focus, b"HTTP/1.1 409").await;
    assert_eq!(
        snapshot().snapshot().workspaces[0].tabs[0].zoomed_pane_id,
        Some(fixture.pane)
    );
    focus.layout_digest =
        terminal_layout_digest(&tab.layout, Some(fixture.pane), [fixture.pane, sibling]).unwrap();
    focus.runs.truncate(1);
    submit(ZOOM_TAB_PATH, &focus, b"HTTP/1.1 200").await;
    let released = snapshot();
    assert_eq!(released.snapshot().workspaces[0].tabs[0].layout, tab.layout);
    assert_eq!(
        released.snapshot().workspaces[0].tabs[0].zoomed_pane_id,
        None
    );
    focus.runs.clear();
    submit(ZOOM_TAB_PATH, &focus, b"HTTP/1.1 400").await;
    submit(&split_down, &focus, b"HTTP/1.1 400").await;

    focus.runs = original_runs;
    focus.layout_digest = original_digest;
    focus.pane_id = sibling;
    let project = fixture.root.join("project");
    let moved = fixture.root.join("project-moved");
    std::fs::rename(&project, &moved).unwrap();
    submit(&split_down, &focus, b"HTTP/1.1 503").await;
    std::fs::rename(&moved, &project).unwrap();
    assert_eq!(snapshot().snapshot(), released.snapshot());

    let response = submit(&split_down, &focus, b"HTTP/1.1 200").await;
    let headers = response
        .windows(4)
        .position(|part| part == b"\r\n\r\n")
        .unwrap();
    let split: TabSplit = serde_json::from_slice(&response[headers + 4..]).unwrap();
    let current = snapshot();
    let tab = &current.snapshot().workspaces[0].tabs[0];
    assert_eq!(tab.panes.len(), 3);
    assert_eq!(tab.focused_pane_id, split.selected.pane_id);
    let pane = tab
        .panes
        .iter()
        .find(|pane| pane.id == split.selected.pane_id)
        .unwrap();
    assert_eq!(
        pane.content.terminal(),
        Some((project.to_str().unwrap(), "/bin/cat"))
    );
    assert_eq!(
        split.layout_digest,
        terminal_layout_digest(
            &tab.layout,
            tab.zoomed_pane_id,
            [fixture.pane, sibling, split.selected.pane_id]
        )
        .unwrap()
    );
    for target in focus.runs.iter().chain(std::iter::once(&split.selected)) {
        let status = panes
            .call(
                session.credential.clone(),
                panes::Operation::Status(target.pane_id),
            )
            .await
            .unwrap();
        assert_eq!(status["run_id"], target.run_id.to_string());
    }
    drop(socket);
    drop(session);
    fixture.finish().await;
}

#[tokio::test]
async fn private_local_tui_matches_the_actual_root_and_reuses_session_revocation() {
    let fixture = AgentHttpFixture::new().await;
    let scope = scope(&fixture).await;
    for operation in [Operation::IssueSession, Operation::Http] {
        for wrong in [
            Scope {
                inode: scope.inode ^ 1,
                ..scope
            },
            Scope {
                instance: Uuid::from_u128(scope.instance.as_u128() ^ 1),
                ..scope
            },
        ] {
            let mut denied = request(scope, wrong, operation).await;
            assert!(timeout(DEADLINE, denied.read_u8()).await.unwrap().is_err());
        }
    }
    let mut control = request(scope, scope, Operation::IssueSession).await;
    let (address, session) = bootstrap(&mut control).await;
    assert_eq!(address, fixture.server.address());
    control.write_u8(ACCEPTED).await.unwrap();

    let get_session = async |expected: &[u8]| {
        let mut connection = http_stream(scope).await;
        // Only the fixture writes its credential, over the verified Unix stream.
        let query = format!(
            "GET /api/v1/session HTTP/1.1\r\nHost: {address}\r\nOrigin: http://{address}\r\nCookie: soda_rust_session={}\r\nConnection: close\r\n\r\n",
            session.expose(),
        );
        connection.write_all(query.as_bytes()).await.unwrap();
        let mut reply = Vec::new();
        timeout(DEADLINE, connection.read_to_end(&mut reply))
            .await
            .unwrap()
            .unwrap();
        let status = reply
            .split(|byte| *byte == b'\r')
            .next()
            .unwrap_or_default();
        assert!(
            status.starts_with(expected),
            "unexpected status {:?}",
            String::from_utf8_lossy(status)
        );
    };
    get_session(b"HTTP/1.1 200").await;
    auth_command(&fixture.server.shared.auth, Command::ResetToken)
        .await
        .unwrap();
    assert!(timeout(DEADLINE, control.read_u8()).await.unwrap().is_err());
    get_session(b"HTTP/1.1 401").await;
    fixture.finish().await;
}

#[tokio::test]
async fn private_local_tui_revokes_an_acknowledged_grant_on_socket_close() {
    let fixture = AgentHttpFixture::new().await;
    let scope = scope(&fixture).await;
    let before = std::fs::read(fixture.config.state_dir.join("auth.json")).unwrap();
    let mut stream = request(scope, scope, Operation::IssueSession).await;
    let (_, session) = bootstrap(&mut stream).await;
    stream.write_u8(ACCEPTED).await.unwrap();
    assert!(fixture.server.shared.auth.verify_session(Some(&session)));
    stream.shutdown().await.unwrap();
    assert!(timeout(DEADLINE, stream.read_u8()).await.unwrap().is_err());
    assert!(!fixture.server.shared.auth.verify_session(Some(&session)));
    assert_eq!(
        std::fs::read(fixture.config.state_dir.join("auth.json")).unwrap(),
        before
    );
    fixture.finish().await;
}

#[tokio::test]
async fn private_local_tui_revokes_a_reply_without_receipt() {
    let fixture = AgentHttpFixture::new().await;
    let scope = scope(&fixture).await;
    let mut stream = request(scope, scope, Operation::IssueSession).await;
    let (_, session) = bootstrap(&mut stream).await;
    assert!(fixture.server.shared.auth.verify_session(Some(&session)));
    stream.shutdown().await.unwrap();
    assert!(timeout(DEADLINE, stream.read_u8()).await.unwrap().is_err());
    assert!(!fixture.server.shared.auth.verify_session(Some(&session)));
    fixture.finish().await;
}

#[tokio::test]
async fn private_local_tui_bounds_held_grants_independently_of_http() {
    let fixture = AgentHttpFixture::new().await;
    let scope = scope(&fixture).await;
    let mut leases = Vec::new();
    for _ in 0..CONNECTIONS {
        let mut lease = request(scope, scope, Operation::IssueSession).await;
        let (_, secret) = bootstrap(&mut lease).await;
        lease.write_u8(ACCEPTED).await.unwrap();
        leases.push((lease, secret));
    }
    let mut excess = request(scope, scope, Operation::IssueSession).await;
    assert!(timeout(DEADLINE, excess.read_u8()).await.unwrap().is_err());
    let http_connection = http_stream(scope).await;
    let (mut lease, old) = leases.pop().unwrap();
    lease.shutdown().await.unwrap();
    assert!(timeout(DEADLINE, lease.read_u8()).await.unwrap().is_err());
    assert!(!fixture.server.shared.auth.verify_session(Some(&old)));
    let mut next = request(scope, scope, Operation::IssueSession).await;
    let (_, new) = bootstrap(&mut next).await;
    assert!(fixture.server.shared.auth.verify_session(Some(&new)));
    drop(http_connection);
    drop(next);
    drop(leases);
    fixture.finish().await;
}

#[tokio::test]
async fn private_local_tui_retains_its_slot_after_websocket_upgrade() {
    let fixture = AgentHttpFixture::new().await;
    let scope = scope(&fixture).await;
    let mut bootstrap_stream = request(scope, scope, Operation::IssueSession).await;
    let (address, session) = bootstrap(&mut bootstrap_stream).await;
    bootstrap_stream.write_u8(ACCEPTED).await.unwrap();

    let socket = websocket(scope, address, &session).await;

    let mut open = Vec::new();
    for _ in 1..CONNECTIONS {
        open.push(http_stream(scope).await);
    }
    let mut rejected = dial(scope).await;
    let _ = rejected
        .write_all(
            &Request {
                scope,
                operation: Operation::Http,
            }
            .encode(),
        )
        .await;
    assert!(
        timeout(DEADLINE, rejected.read_u8())
            .await
            .unwrap()
            .is_err()
    );
    drop(socket);
    drop(open);
    fixture.finish().await;
    assert!(
        timeout(DEADLINE, bootstrap_stream.read_u8())
            .await
            .unwrap()
            .is_err()
    );
}

#[tokio::test]
async fn manage_tab_checks_proof_and_returns_typed_results() {
    use futures_util::StreamExt;
    use sodashitsu_protocol::local_tui::MANAGE_TAB_PATH;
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
    let document = fixture.server.shared.panes.source().current().unwrap();
    let workspace = &document.snapshot().workspaces[0];
    let tab = &workspace.tabs[0];
    let focus = serde_json::json!({"workspace_id":workspace.id,"tab_id":tab.id,"pane_id":fixture.pane,"layout_digest":sodashitsu_domain::terminal_layout_digest(&tab.layout,tab.zoomed_pane_id,[fixture.pane]).unwrap(),"runs":[{"pane_id":fixture.pane,"run_id":fixture.run}]});
    let submit = async |body: serde_json::Value| {
        let body = body.to_string();
        let mut stream = http_stream(scope).await;
        let request = format!(
            "POST {MANAGE_TAB_PATH} HTTP/1.1\r\nHost: {address}\r\nOrigin: http://{address}\r\nCookie: soda_rust_session={}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nsoda-connection-id: {connection}\r\nConnection: close\r\n\r\n{body}",
            session.credential.expose(),
            body.len()
        );
        stream.write_all(request.as_bytes()).await.unwrap();
        let mut response = Vec::new();
        timeout(DEADLINE, stream.read_to_end(&mut response))
            .await
            .unwrap()
            .unwrap();
        let response = String::from_utf8(response).unwrap();
        let (head, body) = response.split_once("\r\n\r\n").unwrap();
        (
            head.to_owned(),
            serde_json::from_str::<serde_json::Value>(body).unwrap(),
        )
    };
    let public = reqwest::Client::builder()
        .no_proxy()
        .build()
        .unwrap()
        .post(format!("{}{MANAGE_TAB_PATH}", fixture.server.url()))
        .header(header::ORIGIN, fixture.server.url())
        .header(
            header::COOKIE,
            format!("soda_rust_session={}", session.credential.expose()),
        )
        .header("soda-connection-id", connection)
        .json(&serde_json::json!({"focus":focus,"action":{"op":"add"}}))
        .send()
        .await
        .unwrap();
    assert_eq!(public.status(), reqwest::StatusCode::NOT_FOUND);
    let mut stale_focus = focus.clone();
    stale_focus["layout_digest"][0] =
        serde_json::json!(255 - focus["layout_digest"][0].as_u64().unwrap());
    let (head, stale) =
        submit(serde_json::json!({"focus":stale_focus,"action":{"op":"add"}})).await;
    assert!(head.starts_with("HTTP/1.1 409"));
    assert_eq!(stale["code"], "target_changed");
    let mut stale_focus = focus.clone();
    stale_focus["runs"][0]["run_id"] = serde_json::json!(Uuid::new_v4());
    let (head, stale) =
        submit(serde_json::json!({"focus":stale_focus,"action":{"op":"add"}})).await;
    assert!(head.starts_with("HTTP/1.1 409"));
    assert_eq!(stale["code"], "target_changed");
    let (head, bad) = submit(serde_json::json!({"focus":focus,"action":{"op":"close","expected_pane_ids":[fixture.pane,fixture.pane]}})).await;
    assert!(head.starts_with("HTTP/1.1 400"));
    assert_eq!(
        bad,
        serde_json::json!({"status":"rejected","code":"invalid_input"})
    );
    let (head, stale) = submit(serde_json::json!({"focus":focus,"action":{"op":"close","expected_pane_ids":[Uuid::new_v4()]}})).await;
    assert!(head.starts_with("HTTP/1.1 409"));
    assert_eq!(stale["code"], "target_changed");
    let base = serde_json::json!({"focus":focus,"action":{"op":"rename","label":""}}).to_string();
    let submit_raw = async |body: String| {
        let mut stream = http_stream(scope).await;
        let request = format!(
            "POST {MANAGE_TAB_PATH} HTTP/1.1\r\nHost: {address}\r\nOrigin: http://{address}\r\nCookie: soda_rust_session={}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nsoda-connection-id: {connection}\r\nConnection: close\r\n\r\n{body}",
            session.credential.expose(),
            body.len()
        );
        stream.write_all(request.as_bytes()).await.unwrap();
        let mut response = Vec::new();
        timeout(DEADLINE, stream.read_to_end(&mut response))
            .await
            .unwrap()
            .unwrap();
        String::from_utf8(response).unwrap()
    };
    let maximum = sodashitsu_protocol::local_tui::MANAGE_TAB_BODY_BYTES;
    let exact = format!("{}{}", base, " ".repeat(maximum - base.len()));
    assert!(submit_raw(exact.clone()).await.starts_with("HTTP/1.1 200"));
    assert!(
        submit_raw(format!("{exact} "))
            .await
            .starts_with("HTTP/1.1 413")
    );
    let label = "\u{0001}".repeat(sodashitsu_domain::MAX_TEXT_BYTES);
    let (head, renamed) =
        submit(serde_json::json!({"focus":focus,"action":{"op":"rename","label":label}})).await;
    assert!(head.starts_with("HTTP/1.1 200"));
    assert_eq!(
        renamed,
        serde_json::json!({"status":"ok","result":{"op":"renamed"}})
    );
    let (head, added) = submit(serde_json::json!({"focus":focus,"action":{"op":"add"}})).await;
    assert!(head.starts_with("HTTP/1.1 200"));
    assert_eq!(added["result"]["op"], "added");
    let result = &added["result"];
    let child_focus = serde_json::json!({"workspace_id":workspace.id,"tab_id":result["tab_id"],"pane_id":result["selected"]["pane_id"],"layout_digest":result["layout_digest"],"runs":[result["selected"]]});
    let (head, closed) = submit(serde_json::json!({"focus":child_focus,"action":{"op":"close","expected_pane_ids":[result["selected"]["pane_id"]]}})).await;
    assert!(head.starts_with("HTTP/1.1 200"));
    assert_eq!(closed["result"]["op"], "closed");
    assert_eq!(closed["result"]["was_focused"], true);
    assert_eq!(
        closed["result"]["focus"]["pane_id"],
        fixture.pane.to_string()
    );

    let connection_id: Uuid = connection.parse().unwrap();
    let grant = fixture
        .server
        .shared
        .clients
        .connection(
            &fixture.server.shared.auth,
            session.credential.clone(),
            connection_id,
        )
        .unwrap();
    fixture
        .server
        .shared
        .panes
        .call(
            session.credential.clone(),
            panes::Operation::Stop(fixture.pane, fixture.run, grant.clone()),
        )
        .await
        .unwrap();
    let (head, old_run) =
        submit(serde_json::json!({"focus":focus,"action":{"op":"rename","label":"stale"}})).await;
    assert!(head.starts_with("HTTP/1.1 409"));
    assert_eq!(old_run["code"], "target_changed");
    let mut stopped_focus = focus.clone();
    stopped_focus["runs"] = serde_json::json!([]);
    let mut wrong_pane = stopped_focus.clone();
    wrong_pane["pane_id"] = serde_json::json!(Uuid::new_v4());
    let (head, _) =
        submit(serde_json::json!({"focus":wrong_pane,"action":{"op":"rename","label":"wrong"}}))
            .await;
    assert!(head.starts_with("HTTP/1.1 409"));
    let (head, stopped) = submit(
        serde_json::json!({"focus":stopped_focus,"action":{"op":"rename","label":"stopped"}}),
    )
    .await;
    assert!(head.starts_with("HTTP/1.1 200"));
    assert_eq!(stopped["result"]["op"], "renamed");

    // Pause after the actor entered apply, revoke its grant, then let the save
    // finish. The published edit cannot be reported as an unauthorized refusal.
    let (entered, release) = fixture.server.shared.files.pause_next_domain_save();
    let request: sodashitsu_protocol::local_tui::TabManagementRequest = serde_json::from_value(serde_json::json!({"focus":stopped_focus,"action":{"op":"rename","label":"published after revoke"}})).unwrap();
    let hub = fixture.server.shared.panes.clone();
    let secret = session.credential.clone();
    let stale_grant = grant.clone();
    let pending = tokio::spawn(async move {
        hub.call(secret, panes::Operation::ManageTerminalTab(request, grant))
            .await
    });
    timeout(DEADLINE, entered).await.unwrap().unwrap();
    fixture
        .server
        .shared
        .clients
        .cancel_connection_for_test(connection_id);
    release.send(()).unwrap();
    let reply = timeout(DEADLINE, pending).await.unwrap().unwrap().unwrap();
    assert_eq!(reply, serde_json::json!({"status":"outcome_unknown"}));
    let current = fixture.server.shared.panes.source().current().unwrap();
    assert_eq!(
        current.snapshot().workspaces[0].tabs[0].label,
        "published after revoke"
    );
    let rejected_request: sodashitsu_protocol::local_tui::TabManagementRequest = serde_json::from_value(serde_json::json!({"focus":stopped_focus,"action":{"op":"rename","label":"must not apply"}})).unwrap();
    let rejected = fixture
        .server
        .shared
        .panes
        .call(
            session.credential.clone(),
            panes::Operation::ManageTerminalTab(rejected_request, stale_grant),
        )
        .await
        .unwrap();
    assert_eq!(
        rejected,
        serde_json::json!({"status":"rejected","code":"unauthorized"})
    );
    assert_eq!(
        fixture
            .server
            .shared
            .panes
            .source()
            .current()
            .unwrap()
            .snapshot()
            .workspaces[0]
            .tabs[0]
            .label,
        "published after revoke"
    );
}

#[path = "tests/workspace_management.rs"]
mod workspace_management;

#[path = "tests/pane_management.rs"]
mod pane_management;

#[path = "tests/pane_arrangement.rs"]
mod pane_arrangement;
mod pane_transfer;
