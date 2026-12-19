use super::*;
use futures_util::StreamExt;
use sodashitsu_domain::Edit;
use sodashitsu_protocol::local_tui::MANAGE_PANE_PATH;

#[tokio::test]
async fn private_pane_flow_preserves_original_surviving_run() {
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
    let connection_id: Uuid = connection.parse().unwrap();
    let panes = &fixture.server.shared.panes;
    let document = panes.source().current().unwrap();
    let workspace = &document.snapshot().workspaces[0];
    let tab = &workspace.tabs[0];
    let wid = workspace.id;
    let focus = serde_json::json!({"workspace_id":wid,"tab_id":tab.id,"pane_id":fixture.pane,"layout_digest":sodashitsu_domain::terminal_layout_digest(&tab.layout,tab.zoomed_pane_id,[fixture.pane]).unwrap(),"runs":[{"pane_id":fixture.pane,"run_id":fixture.run}]});
    let submit = async |body: serde_json::Value| {
        let body = body.to_string();
        let mut stream = http_stream(scope).await;
        let request = format!(
            "POST {MANAGE_PANE_PATH} HTTP/1.1\r\nHost: {address}\r\nOrigin: http://{address}\r\nCookie: soda_rust_session={}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nsoda-connection-id: {connection}\r\nConnection: close\r\n\r\n{body}",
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
    let inspect = || serde_json::json!({"focus":focus,"action":{"op":"inspect","intent":"rename","origins":null}});
    let (_, context) = submit(inspect()).await;
    assert_eq!(context["result"]["op"], "context");
    let public = reqwest::Client::builder()
        .no_proxy()
        .build()
        .unwrap()
        .post(format!("{}{MANAGE_PANE_PATH}", fixture.server.url()))
        .header(header::ORIGIN, fixture.server.url())
        .header(
            header::COOKIE,
            format!("soda_rust_session={}", session.credential.expose()),
        )
        .header("soda-connection-id", connection)
        .json(&inspect())
        .send()
        .await
        .unwrap();
    assert_eq!(public.status(), reqwest::StatusCode::NOT_FOUND);
    let raw_submit = async |body: Vec<u8>| {
        let mut stream = http_stream(scope).await;
        let head = format!(
            "POST {MANAGE_PANE_PATH} HTTP/1.1\r\nHost: {address}\r\nOrigin: http://{address}\r\nCookie: soda_rust_session={}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nsoda-connection-id: {connection}\r\nConnection: close\r\n\r\n",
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
        String::from_utf8(response).unwrap()
    };
    let mut exact = inspect().to_string().into_bytes();
    exact.resize(sodashitsu_protocol::local_tui::MANAGE_PANE_BODY_BYTES, b' ');
    assert!(raw_submit(exact.clone()).await.starts_with("HTTP/1.1 200"));
    exact.push(b' ');
    assert!(raw_submit(exact).await.starts_with("HTTP/1.1 413"));
    assert!(raw_submit(vec![0xff]).await.starts_with("HTTP/1.1 400"));
    for bad in [
        "\0".to_owned(),
        "line\nbreak".to_owned(),
        "x".repeat(sodashitsu_domain::MAX_TEXT_BYTES + 1),
    ] {
        let (head, _) = submit(serde_json::json!({"focus":focus,"action":{"op":"rename","digest":context["result"]["digest"],"label":bad}})).await;
        assert!(head.starts_with("HTTP/1.1 400"));
    }
    let (_, renamed) = submit(serde_json::json!({"focus":focus,"action":{"op":"rename","digest":context["result"]["digest"],"label":" 作業 "}})).await;
    assert_eq!(renamed["result"]["label"], "作業");
    let (_, verified) = submit(serde_json::json!({"action":{"op":"verify","witness":context["result"]["before"],"label":{"op":"equals","value":"作業"}}})).await;
    assert_eq!(verified["result"]["op"], "verified");
    let (_, context) = submit(inspect()).await;
    let (_, cleared) = submit(serde_json::json!({"focus":focus,"action":{"op":"rename","digest":context["result"]["digest"],"label":null}})).await;
    assert!(cleared["result"]["label"].is_null());
    // The actor owns an accepted save even after the private HTTP caller disconnects.
    let (_, context) = submit(inspect()).await;
    let body = serde_json::json!({"focus":focus,"action":{"op":"rename","digest":context["result"]["digest"],"label":"accepted"}}).to_string();
    let (entered, release) = fixture.server.shared.files.pause_next_domain_save();
    let mut stream = http_stream(scope).await;
    let request = format!(
        "POST {MANAGE_PANE_PATH} HTTP/1.1\r\nHost: {address}\r\nOrigin: http://{address}\r\nCookie: soda_rust_session={}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nsoda-connection-id: {connection}\r\nConnection: close\r\n\r\n{body}",
        session.credential.expose(),
        body.len()
    );
    stream.write_all(request.as_bytes()).await.unwrap();
    timeout(DEADLINE, entered).await.unwrap().unwrap();
    drop(stream);
    drop(release);
    timeout(DEADLINE, async {
        loop {
            if panes.source().current().unwrap().snapshot().workspaces[0].tabs[0].panes[0]
                .label
                .as_deref()
                == Some("accepted")
            {
                break;
            }
            tokio::task::yield_now().await;
        }
    })
    .await
    .unwrap();
    let (_, context) = submit(inspect()).await;
    let (_, cleared) = submit(serde_json::json!({"focus":focus,"action":{"op":"rename","digest":context["result"]["digest"],"label":null}})).await;
    assert!(cleared["result"]["label"].is_null());
    let added_workspace = panes
        .call(
            session.credential.clone(),
            panes::Operation::Edit(Edit::AddWorkspace {
                cwd: fixture.root.to_str().unwrap().to_owned(),
                shell: "/bin/cat".into(),
            }),
        )
        .await
        .unwrap();
    let child_workspace: Uuid = added_workspace["workspace_id"]
        .as_str()
        .unwrap()
        .parse()
        .unwrap();
    panes
        .call(
            session.credential.clone(),
            panes::Operation::Edit(Edit::CloseWorkspace {
                workspace_id: child_workspace,
            }),
        )
        .await
        .unwrap();
    assert!(panes.source().current().unwrap().snapshot().focus.is_none());
    let (_, none_context) = submit(inspect()).await;
    assert!(none_context["result"]["before"]["global_focus"].is_null());
    panes
        .call(
            session.credential.clone(),
            panes::Operation::Edit(Edit::FocusPane {
                pane_id: fixture.pane,
            }),
        )
        .await
        .unwrap();
    let (head, _) = submit(serde_json::json!({"focus":focus,"action":{"op":"rename","digest":none_context["result"]["digest"],"label":"stale"}})).await;
    assert!(
        head.starts_with("HTTP/1.1 409"),
        "None to focus invalidates context"
    );
    let added = panes
        .call(
            session.credential.clone(),
            panes::Operation::Edit(Edit::AddTab {
                workspace_id: wid,
                cwd: fixture.root.to_str().unwrap().to_owned(),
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
    let run: Uuid = status["run_id"].as_str().unwrap().parse().unwrap();
    let origins = serde_json::json!({"tab":{"kind":"none"},"workspace":{"kind":"none"}});
    let (_, context) = submit(serde_json::json!({"focus":focus,"action":{"op":"inspect","intent":"close","origins":origins}})).await;
    assert_eq!(context["result"]["close"]["impact"], "tab");
    let planned_destination = context["result"]["close"]["after"]["destination"].clone();
    assert!(
        planned_destination.is_object(),
        "none allows the original active tab"
    );
    let blocked = serde_json::json!({"tab":{"kind":"blocked"},"workspace":{"kind":"none"}});
    let (_, blocked_context) = submit(serde_json::json!({"focus":focus,"action":{"op":"inspect","intent":"close","origins":blocked}})).await;
    assert!(blocked_context["result"]["close"]["after"]["destination"].is_null());
    let mut stale = planned_destination;
    stale["runs"][0]["run_id"] = Uuid::from_u128(123456).to_string().into();
    let stale_origins =
        serde_json::json!({"tab":{"kind":"proof","origin":stale},"workspace":{"kind":"none"}});
    let (_, stale_context) = submit(serde_json::json!({"focus":focus,"action":{"op":"inspect","intent":"close","origins":stale_origins}})).await;
    assert!(stale_context["result"]["close"]["after"]["destination"].is_null());
    panes
        .call(
            session.credential.clone(),
            panes::Operation::Edit(Edit::FocusPane {
                pane_id: fixture.pane,
            }),
        )
        .await
        .unwrap();
    let (head, _) = submit(serde_json::json!({"action":{"op":"verify","witness":context["result"]["before"],"label":{"op":"equals","value":null}}})).await;
    assert!(
        head.starts_with("HTTP/1.1 409"),
        "global focus change invalidates witness"
    );
    let (_, context) = submit(serde_json::json!({"focus":focus,"action":{"op":"inspect","intent":"close","origins":origins}})).await;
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
    panes
        .call(
            session.credential.clone(),
            panes::Operation::Stop(other, run, grant),
        )
        .await
        .unwrap();
    panes
        .call(session.credential.clone(), panes::Operation::Start(other))
        .await
        .unwrap();
    let (head, _) = submit(serde_json::json!({"action":{"op":"verify","witness":context["result"]["before"],"label":{"op":"equals","value":null}}})).await;
    assert!(
        head.starts_with("HTTP/1.1 409"),
        "surviving run change invalidates witness"
    );
    let (_, context) = submit(serde_json::json!({"focus":focus,"action":{"op":"inspect","intent":"close","origins":origins}})).await;
    let (_, closed) = submit(serde_json::json!({"focus":focus,"action":{"op":"close","digest":context["result"]["digest"],"origins":origins}})).await;
    assert_eq!(closed["result"]["op"], "closed");
    let (_, verified) = submit(serde_json::json!({"action":{"op":"verify","witness":context["result"]["close"]["after"],"label":{"op":"absent"}}})).await;
    assert_eq!(verified["result"]["op"], "verified");
    // A child workspace can disappear while the original parent run remains
    // the only allowed Return. A blocked/stale Return never picks another run.
    let parent = panes.source().current().unwrap();
    let parent_workspace = &parent.snapshot().workspaces[0];
    let parent_tab = &parent_workspace.tabs[0];
    let parent_status = panes
        .call(session.credential.clone(), panes::Operation::Status(other))
        .await
        .unwrap();
    let origin = serde_json::json!({"workspace_id":parent_workspace.id,"tab_id":parent_tab.id,"layout_digest":sodashitsu_domain::terminal_layout_digest(&parent_tab.layout,parent_tab.zoomed_pane_id,[other]).unwrap(),"selected_pane_id":other,"runs":[{"pane_id":other,"run_id":parent_status["run_id"]}]});
    let child = panes
        .call(
            session.credential.clone(),
            panes::Operation::Edit(Edit::AddWorkspace {
                cwd: fixture.root.to_str().unwrap().to_owned(),
                shell: "/bin/cat".into(),
            }),
        )
        .await
        .unwrap();
    let child_pane: Uuid = child["pane_id"].as_str().unwrap().parse().unwrap();
    let child_status = panes
        .call(
            session.credential.clone(),
            panes::Operation::Status(child_pane),
        )
        .await
        .unwrap();
    let current = panes.source().current().unwrap();
    let child_workspace = current
        .snapshot()
        .workspaces
        .iter()
        .find(|w| w.id.to_string() == child["workspace_id"].as_str().unwrap())
        .unwrap();
    let child_tab = &child_workspace.tabs[0];
    let child_focus = serde_json::json!({"workspace_id":child_workspace.id,"tab_id":child_tab.id,"pane_id":child_pane,"layout_digest":sodashitsu_domain::terminal_layout_digest(&child_tab.layout,child_tab.zoomed_pane_id,[child_pane]).unwrap(),"runs":[{"pane_id":child_pane,"run_id":child_status["run_id"]}]});
    let good =
        serde_json::json!({"tab":{"kind":"none"},"workspace":{"kind":"proof","origin":origin}});
    let blocked = serde_json::json!({"tab":{"kind":"none"},"workspace":{"kind":"blocked"}});
    let mut stale_origin = origin.clone();
    stale_origin["runs"][0]["run_id"] = Uuid::from_u128(123457).to_string().into();
    let stale = serde_json::json!({"tab":{"kind":"none"},"workspace":{"kind":"proof","origin":stale_origin}});
    for hints in [blocked, stale] {
        let (_, ctx) = submit(serde_json::json!({"focus":child_focus,"action":{"op":"inspect","intent":"close","origins":hints}})).await;
        assert_eq!(ctx["result"]["close"]["impact"], "workspace");
        assert!(
            ctx["result"]["close"]["after"]["destination"].is_null(),
            "unproven workspace Return must not fall back"
        );
    }
    let (_, ctx) = submit(serde_json::json!({"focus":child_focus,"action":{"op":"inspect","intent":"close","origins":good}})).await;
    assert_eq!(ctx["result"]["close"]["after"]["destination"], origin);
    let (_, closed) = submit(serde_json::json!({"focus":child_focus,"action":{"op":"close","digest":ctx["result"]["digest"],"origins":good}})).await;
    assert_eq!(closed["result"]["op"], "closed");
    let (_, verified) = submit(serde_json::json!({"action":{"op":"verify","witness":ctx["result"]["close"]["after"],"label":{"op":"absent"}}})).await;
    assert_eq!(verified["result"]["op"], "verified");
    let surviving = panes
        .call(session.credential.clone(), panes::Operation::Status(other))
        .await
        .unwrap();
    assert_eq!(surviving["run_id"], parent_status["run_id"]);
    assert!(
        surviving["pid"].as_u64().is_some(),
        "workspace Return retains the running original PID"
    );
    drop(socket);
    fixture.finish().await;
}

#[tokio::test]
async fn stopped_pane_and_revoked_grant_keep_accepted_save_owned() {
    let fixture = AgentHttpFixture::with_nested_project().await;
    let scope = scope(&fixture).await;
    let session = attach(fixture.config.state_dir.clone()).await.unwrap();
    let mut socket = websocket(scope, fixture.server.address(), &session.credential).await;
    let welcome = timeout(DEADLINE, socket.next())
        .await
        .unwrap()
        .unwrap()
        .unwrap();
    let welcome: serde_json::Value = serde_json::from_str(welcome.to_text().unwrap()).unwrap();
    let connection: Uuid = welcome["connection_id"].as_str().unwrap().parse().unwrap();
    let shared = &fixture.server.shared;
    let grant = shared
        .clients
        .connection(&shared.auth, session.credential.clone(), connection)
        .unwrap();
    let panes = &shared.panes;
    panes
        .call(
            session.credential.clone(),
            panes::Operation::Stop(fixture.pane, fixture.run, grant.clone()),
        )
        .await
        .unwrap();
    let doc = panes.source().current().unwrap();
    let workspace = &doc.snapshot().workspaces[0];
    let tab = &workspace.tabs[0];
    let focus = serde_json::json!({"workspace_id":workspace.id,"tab_id":tab.id,"pane_id":fixture.pane,"layout_digest":sodashitsu_domain::terminal_layout_digest(&tab.layout,tab.zoomed_pane_id,[fixture.pane]).unwrap(),"runs":[]});
    let request = |action| {
        serde_json::from_value(serde_json::json!({"focus":focus,"action":action})).unwrap()
    };
    let context = panes
        .call(
            session.credential.clone(),
            panes::Operation::ManageTerminalPane(
                request(serde_json::json!({"op":"inspect","intent":"rename","origins":null})),
                grant.clone(),
            ),
        )
        .await
        .unwrap();
    assert_eq!(context["result"]["op"], "context");
    let update = request(
        serde_json::json!({"op":"rename","digest":context["result"]["digest"],"label":"停止"}),
    );
    let (entered, release) = shared.files.pause_next_domain_save();
    let hub = panes.clone();
    let secret = session.credential.clone();
    let active_grant = grant.clone();
    let pending = tokio::spawn(async move {
        hub.call(
            secret,
            panes::Operation::ManageTerminalPane(update, active_grant),
        )
        .await
    });
    timeout(DEADLINE, entered).await.unwrap().unwrap();
    shared.clients.cancel_connection_for_test(connection);
    release.send(()).unwrap();
    let reply = timeout(DEADLINE, pending).await.unwrap().unwrap().unwrap();
    assert_eq!(reply, serde_json::json!({"status":"outcome_unknown"}));
    assert_eq!(
        panes.source().current().unwrap().snapshot().workspaces[0].tabs[0].panes[0]
            .label
            .as_deref(),
        Some("停止")
    );
    let rejected = panes
        .call(
            session.credential.clone(),
            panes::Operation::ManageTerminalPane(
                request(serde_json::json!({"op":"inspect","intent":"rename","origins":null})),
                grant,
            ),
        )
        .await
        .unwrap();
    assert_eq!(
        rejected,
        serde_json::json!({"status":"rejected","code":"unauthorized"})
    );
    let status = panes
        .call(
            session.credential.clone(),
            panes::Operation::Status(fixture.pane),
        )
        .await
        .unwrap();
    assert_eq!(status["status"], "exited");
    assert_eq!(status["run_id"], fixture.run.to_string());
    assert!(status["pid"].is_null());
    let mut socket2 = websocket(scope, fixture.server.address(), &session.credential).await;
    let welcome = timeout(DEADLINE, socket2.next())
        .await
        .unwrap()
        .unwrap()
        .unwrap();
    let welcome: serde_json::Value = serde_json::from_str(welcome.to_text().unwrap()).unwrap();
    let connection2 = welcome["connection_id"].as_str().unwrap().parse().unwrap();
    let grant2 = shared
        .clients
        .connection(&shared.auth, session.credential.clone(), connection2)
        .unwrap();
    let origins = serde_json::json!({"tab":{"kind":"none"},"workspace":{"kind":"none"}});
    let context = panes
        .call(
            session.credential.clone(),
            panes::Operation::ManageTerminalPane(
                request(serde_json::json!({"op":"inspect","intent":"close","origins":origins})),
                grant2.clone(),
            ),
        )
        .await
        .unwrap();
    assert_eq!(context["result"]["close"]["impact"], "last_workspace");
    let closed = panes.call(session.credential.clone(), panes::Operation::ManageTerminalPane(request(serde_json::json!({"op":"close","digest":context["result"]["digest"],"origins":origins})), grant2)).await.unwrap();
    assert_eq!(closed["result"]["op"], "closed");
    assert!(
        panes
            .source()
            .current()
            .unwrap()
            .snapshot()
            .workspaces
            .is_empty()
    );
    drop(socket2);
    drop(socket);
    fixture.finish().await;
}

#[tokio::test]
async fn natural_shell_exit_closes_terminal_pane() {
    let fixture = AgentHttpFixture::new().await;
    let scope = scope(&fixture).await;
    let session = attach(fixture.config.state_dir.clone()).await.unwrap();
    let mut socket = websocket(scope, fixture.server.address(), &session.credential).await;
    let welcome = timeout(DEADLINE, socket.next())
        .await
        .unwrap()
        .unwrap()
        .unwrap();
    let welcome: serde_json::Value = serde_json::from_str(welcome.to_text().unwrap()).unwrap();
    let connection: Uuid = welcome["connection_id"].as_str().unwrap().parse().unwrap();
    let shared = &fixture.server.shared;
    let grant = shared
        .clients
        .connection(&shared.auth, session.credential.clone(), connection)
        .unwrap();
    let panes = &shared.panes;
    let split = panes
        .call(
            session.credential.clone(),
            panes::Operation::Edit(sodashitsu_domain::Edit::SplitPane {
                pane_id: fixture.pane,
                direction: sodashitsu_domain::Direction::Right,
                ratio: 0.5,
                cwd: "/tmp".into(),
                shell: "/bin/sh".into(),
            }),
        )
        .await
        .unwrap();
    let second_pane: Uuid = split["pane_id"].as_str().unwrap().parse().unwrap();
    let status = panes
        .call(
            session.credential.clone(),
            panes::Operation::Status(second_pane),
        )
        .await
        .unwrap();
    let second_run: Uuid = status["run_id"].as_str().unwrap().parse().unwrap();
    panes
        .call(
            session.credential.clone(),
            panes::Operation::Input(second_pane, second_run, grant, b"exit\n".to_vec()),
        )
        .await
        .unwrap();
    timeout(DEADLINE, async {
        loop {
            let doc = panes.source().current().unwrap();
            let ids: Vec<Uuid> = doc.snapshot().workspaces[0].tabs[0]
                .panes
                .iter()
                .map(|p| p.id)
                .collect();
            if ids == vec![fixture.pane] {
                break;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    })
    .await
    .unwrap();
    drop(socket);
    fixture.finish().await;
}

#[tokio::test]
async fn stopped_visible_pane_can_be_closed_while_sibling_is_running() {
    let fixture = AgentHttpFixture::new().await;
    let scope = scope(&fixture).await;
    let session = attach(fixture.config.state_dir.clone()).await.unwrap();
    let mut socket = websocket(scope, fixture.server.address(), &session.credential).await;
    let welcome = timeout(DEADLINE, socket.next())
        .await
        .unwrap()
        .unwrap()
        .unwrap();
    let welcome: serde_json::Value = serde_json::from_str(welcome.to_text().unwrap()).unwrap();
    let connection: Uuid = welcome["connection_id"].as_str().unwrap().parse().unwrap();
    let shared = &fixture.server.shared;
    let grant = shared
        .clients
        .connection(&shared.auth, session.credential.clone(), connection)
        .unwrap();
    let panes = &shared.panes;
    let split = panes
        .call(
            session.credential.clone(),
            panes::Operation::Edit(sodashitsu_domain::Edit::SplitPane {
                pane_id: fixture.pane,
                direction: sodashitsu_domain::Direction::Right,
                ratio: 0.5,
                cwd: "/tmp".into(),
                shell: "/bin/sh".into(),
            }),
        )
        .await
        .unwrap();
    let second_pane: Uuid = split["pane_id"].as_str().unwrap().parse().unwrap();
    let status = panes
        .call(
            session.credential.clone(),
            panes::Operation::Status(second_pane),
        )
        .await
        .unwrap();
    let second_run: Uuid = status["run_id"].as_str().unwrap().parse().unwrap();
    panes
        .call(
            session.credential.clone(),
            panes::Operation::Stop(second_pane, second_run, grant.clone()),
        )
        .await
        .unwrap();
    let doc = panes.source().current().unwrap();
    let workspace = &doc.snapshot().workspaces[0];
    let tab = &workspace.tabs[0];
    let focus = serde_json::json!({
        "workspace_id": workspace.id,
        "tab_id": tab.id,
        "pane_id": second_pane,
        "layout_digest": sodashitsu_domain::terminal_layout_digest(
            &tab.layout,
            tab.zoomed_pane_id,
            [fixture.pane, second_pane],
        )
        .unwrap(),
        "runs": [{"pane_id": fixture.pane, "run_id": fixture.run}],
    });
    let origins = serde_json::json!({"tab":{"kind":"none"},"workspace":{"kind":"none"}});
    let inspect_req = serde_json::from_value(serde_json::json!({
        "focus": focus,
        "action": {"op":"inspect","intent":"close","origins":origins},
    }))
    .unwrap();
    let context = panes
        .call(
            session.credential.clone(),
            panes::Operation::ManageTerminalPane(inspect_req, grant.clone()),
        )
        .await
        .unwrap();
    assert_eq!(context["status"], "ok");
    assert_eq!(context["result"]["close"]["impact"], "pane");
    let close_req = serde_json::from_value(serde_json::json!({
        "focus": focus,
        "action": {"op":"close","digest":context["result"]["digest"],"origins":origins},
    }))
    .unwrap();
    let closed = panes
        .call(
            session.credential.clone(),
            panes::Operation::ManageTerminalPane(close_req, grant),
        )
        .await
        .unwrap();
    assert_eq!(closed["status"], "ok");
    assert_eq!(closed["result"]["op"], "closed");
    let ids: Vec<Uuid> = panes.source().current().unwrap().snapshot().workspaces[0].tabs[0]
        .panes
        .iter()
        .map(|p| p.id)
        .collect();
    assert_eq!(ids, vec![fixture.pane]);
    drop(socket);
    fixture.finish().await;
}
