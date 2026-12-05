use super::*;
use futures_util::StreamExt;
use sodashitsu_domain::Edit;
use sodashitsu_protocol::local_tui::MANAGE_WORKSPACE_PATH;

#[tokio::test]
async fn private_workspace_management_checks_context_and_survives_disconnect() {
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
            "POST {MANAGE_WORKSPACE_PATH} HTTP/1.1\r\nHost: {address}\r\nOrigin: http://{address}\r\nCookie: soda_rust_session={}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nsoda-connection-id: {connection}\r\nConnection: close\r\n\r\n{body}",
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
    let inspect = || serde_json::json!({"focus":focus,"action":{"op":"inspect"}});
    let before = document.snapshot().clone();
    let (head, context) = submit(inspect()).await;
    assert!(head.starts_with("HTTP/1.1 200"));
    assert_eq!(context["result"]["op"], "context");
    assert_eq!(context["result"]["tab_count"], 1);
    assert_eq!(context["result"]["pane_count"], 1);
    assert_eq!(panes.source().current().unwrap().snapshot(), &before);
    let public = reqwest::Client::builder()
        .no_proxy()
        .build()
        .unwrap()
        .post(format!("{}{MANAGE_WORKSPACE_PATH}", fixture.server.url()))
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
    let raw_submit = async |body: String| {
        let mut stream = http_stream(scope).await;
        let request = format!(
            "POST {MANAGE_WORKSPACE_PATH} HTTP/1.1\r\nHost: {address}\r\nOrigin: http://{address}\r\nCookie: soda_rust_session={}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nsoda-connection-id: {connection}\r\nConnection: close\r\n\r\n{body}",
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
    let base = inspect().to_string();
    let maximum = sodashitsu_protocol::local_tui::MANAGE_WORKSPACE_BODY_BYTES;
    let exact = format!("{}{}", base, " ".repeat(maximum - base.len()));
    assert!(raw_submit(exact.clone()).await.starts_with("HTTP/1.1 200"));
    assert!(
        raw_submit(format!("{exact} "))
            .await
            .starts_with("HTTP/1.1 413")
    );
    let digest = context["result"]["digest"].clone();
    let (head, renamed) = submit(
        serde_json::json!({"focus":focus,"action":{"op":"rename","digest":digest,"label":"作業"}}),
    )
    .await;
    assert!(head.starts_with("HTTP/1.1 200"));
    assert_eq!(renamed["result"]["op"], "renamed");
    let (head, stale) =
        submit(serde_json::json!({"focus":focus,"action":{"op":"add","digest":digest}})).await;
    assert!(head.starts_with("HTTP/1.1 409"));
    assert_eq!(stale["code"], "target_changed");
    let (_, context) = submit(inspect()).await;
    assert_eq!(context["result"]["label"], "作業");
    let (head, added) = submit(serde_json::json!({"focus":focus,"action":{"op":"add","digest":context["result"]["digest"]}})).await;
    assert!(head.starts_with("HTTP/1.1 200"));
    let child = &added["result"];
    assert_eq!(child["op"], "added");
    let child_focus = serde_json::json!({"workspace_id":child["workspace_id"],"tab_id":child["tab_id"],"pane_id":child["selected"]["pane_id"],"layout_digest":child["layout_digest"],"runs":[child["selected"]]});
    let (_, child_context) =
        submit(serde_json::json!({"focus":child_focus,"action":{"op":"inspect"}})).await;
    let (head, closed) = submit(serde_json::json!({"focus":child_focus,"action":{"op":"close","digest":child_context["result"]["digest"]}})).await;
    assert!(head.starts_with("HTTP/1.1 200"));
    assert_eq!(closed["result"]["was_focused"], true);
    assert!(closed["result"]["focus"].is_null());
    assert!(panes.source().current().unwrap().snapshot().focus.is_none());
    let (_, context_none) = submit(inspect()).await;
    panes
        .call(
            session.credential.clone(),
            panes::Operation::Edit(Edit::FocusPane {
                pane_id: fixture.pane,
            }),
        )
        .await
        .unwrap();
    let (head, _) = submit(serde_json::json!({"focus":focus,"action":{"op":"rename","digest":context_none["result"]["digest"],"label":"wrong"}})).await;
    assert!(
        head.starts_with("HTTP/1.1 409"),
        "None to focus invalidates context"
    );

    let background = panes
        .call(
            session.credential.clone(),
            panes::Operation::Edit(Edit::AddTab {
                workspace_id: wid,
                cwd: fixture.root.to_str().unwrap().to_owned(),
                shell: "/bin/cat".to_owned(),
            }),
        )
        .await
        .unwrap();
    let background_pane: Uuid = background["pane_id"].as_str().unwrap().parse().unwrap();
    let status = panes
        .call(
            session.credential.clone(),
            panes::Operation::Status(background_pane),
        )
        .await
        .unwrap();
    let old_run: Uuid = status["run_id"].as_str().unwrap().parse().unwrap();
    panes
        .call(
            session.credential.clone(),
            panes::Operation::Edit(Edit::FocusPane {
                pane_id: fixture.pane,
            }),
        )
        .await
        .unwrap();
    let (_, context) = submit(inspect()).await;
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
            panes::Operation::Stop(background_pane, old_run, grant),
        )
        .await
        .unwrap();
    panes
        .call(
            session.credential.clone(),
            panes::Operation::Start(background_pane),
        )
        .await
        .unwrap();
    let status = panes
        .call(
            session.credential.clone(),
            panes::Operation::Status(background_pane),
        )
        .await
        .unwrap();
    assert_ne!(status["run_id"], old_run.to_string());
    let (head, _) = submit(serde_json::json!({"focus":focus,"action":{"op":"close","digest":context["result"]["digest"]}})).await;
    assert!(
        head.starts_with("HTTP/1.1 409"),
        "background restart invalidates context"
    );
    assert_eq!(
        panes
            .source()
            .current()
            .unwrap()
            .snapshot()
            .workspaces
            .len(),
        1
    );

    let (_, context) = submit(inspect()).await;
    let background_tab: Uuid = background["tab_id"].as_str().unwrap().parse().unwrap();
    panes
        .call(
            session.credential.clone(),
            panes::Operation::Edit(Edit::CloseTab {
                tab_id: background_tab,
                expected_pane_ids: Some(vec![background_pane]),
            }),
        )
        .await
        .unwrap();
    panes
        .call(
            session.credential.clone(),
            panes::Operation::Edit(Edit::AddTab {
                workspace_id: wid,
                cwd: fixture.root.to_str().unwrap().to_owned(),
                shell: "/bin/cat".to_owned(),
            }),
        )
        .await
        .unwrap();
    panes
        .call(
            session.credential.clone(),
            panes::Operation::Edit(Edit::FocusPane {
                pane_id: fixture.pane,
            }),
        )
        .await
        .unwrap();
    let (head, _) = submit(serde_json::json!({"focus":focus,"action":{"op":"close","digest":context["result"]["digest"]}})).await;
    assert!(
        head.starts_with("HTTP/1.1 409"),
        "equal-count replacement invalidates context"
    );
    assert_eq!(
        panes.source().current().unwrap().snapshot().workspaces[0]
            .tabs
            .len(),
        2
    );

    let (_, context) = submit(inspect()).await;
    let body = serde_json::json!({"focus":focus,"action":{"op":"add","digest":context["result"]["digest"]}}).to_string();
    let (entered, release) = fixture.server.shared.files.pause_next_domain_save();
    let mut stream = http_stream(scope).await;
    let request = format!(
        "POST {MANAGE_WORKSPACE_PATH} HTTP/1.1\r\nHost: {address}\r\nOrigin: http://{address}\r\nCookie: soda_rust_session={}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nsoda-connection-id: {connection}\r\nConnection: close\r\n\r\n{body}",
        session.credential.expose(),
        body.len()
    );
    stream.write_all(request.as_bytes()).await.unwrap();
    timeout(DEADLINE, entered).await.unwrap().unwrap();
    drop(stream);
    drop(release);
    timeout(DEADLINE, async {
        loop {
            if panes
                .source()
                .current()
                .unwrap()
                .snapshot()
                .workspaces
                .len()
                == 2
            {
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
    assert_eq!(saved.snapshot().workspaces.len(), 2);
    let new_pane = saved.snapshot().workspaces[1].tabs[0].focused_pane_id;
    let status = panes
        .call(
            session.credential.clone(),
            panes::Operation::Status(new_pane),
        )
        .await
        .unwrap();
    assert!(status["run_id"].is_string());
    assert_eq!(status["status"], "running");
    let accepted_pid = status["pid"].as_u64().unwrap();
    assert!(std::path::Path::new(&format!("/proc/{accepted_pid}")).exists());

    // Revoke the connection after the actor has entered persistence: the update
    // was accepted and must be reported as unknown rather than refused.
    let (_, context) = submit(inspect()).await;
    let request: sodashitsu_protocol::local_tui::WorkspaceManagementRequest = serde_json::from_value(serde_json::json!({"focus":focus,"action":{"op":"rename","digest":context["result"]["digest"],"label":"after revoke"}})).unwrap();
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
    let stale_grant = grant.clone();
    let (entered, release) = fixture.server.shared.files.pause_next_domain_save();
    let hub = panes.clone();
    let secret = session.credential.clone();
    let pending = tokio::spawn(async move {
        hub.call(
            secret,
            panes::Operation::ManageTerminalWorkspace(request, grant),
        )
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
    assert_eq!(
        panes.source().current().unwrap().snapshot().workspaces[0].label,
        "after revoke"
    );
    let rejected: sodashitsu_protocol::local_tui::WorkspaceManagementRequest =
        serde_json::from_value(serde_json::json!({"focus":focus,"action":{"op":"inspect"}}))
            .unwrap();
    let reply = panes
        .call(
            session.credential.clone(),
            panes::Operation::ManageTerminalWorkspace(rejected, stale_grant),
        )
        .await
        .unwrap();
    assert_eq!(
        reply,
        serde_json::json!({"status":"rejected","code":"unauthorized"})
    );
    // A stopped displayed tab still authorizes metadata edits, while a running
    // background tab remains part of the workspace's confirmation digest.
    let mut stopped_socket = websocket(scope, address, &session.credential).await;
    let welcome = timeout(DEADLINE, stopped_socket.next())
        .await
        .unwrap()
        .unwrap()
        .unwrap();
    let welcome: serde_json::Value = serde_json::from_str(welcome.to_text().unwrap()).unwrap();
    let stopped_connection = welcome["connection_id"].as_str().unwrap().parse().unwrap();
    let stopped_grant = fixture
        .server
        .shared
        .clients
        .connection(
            &fixture.server.shared.auth,
            session.credential.clone(),
            stopped_connection,
        )
        .unwrap();
    panes
        .call(
            session.credential.clone(),
            panes::Operation::Stop(fixture.pane, fixture.run, stopped_grant.clone()),
        )
        .await
        .unwrap();
    let mut stopped_focus = focus.clone();
    stopped_focus["runs"] = serde_json::json!([]);
    let request = serde_json::from_value(serde_json::json!({
        "focus": stopped_focus, "action": {"op":"inspect"},
    }))
    .unwrap();
    let stopped_context = panes
        .call(
            session.credential.clone(),
            panes::Operation::ManageTerminalWorkspace(request, stopped_grant.clone()),
        )
        .await
        .unwrap();
    assert_eq!(stopped_context["result"]["op"], "context");
    let request = serde_json::from_value(serde_json::json!({
        "focus": stopped_focus,
        "action": {"op":"rename", "digest":stopped_context["result"]["digest"], "label":"停止中"},
    }))
    .unwrap();
    let renamed = panes
        .call(
            session.credential.clone(),
            panes::Operation::ManageTerminalWorkspace(request, stopped_grant),
        )
        .await
        .unwrap();
    assert_eq!(
        renamed,
        serde_json::json!({"status":"ok","result":{"op":"renamed"}})
    );
    let stopped_status = panes
        .call(
            session.credential.clone(),
            panes::Operation::Status(fixture.pane),
        )
        .await
        .unwrap();
    assert_eq!(stopped_status["status"], "exited");
    assert_eq!(stopped_status["run_id"], fixture.run.to_string());
    assert!(stopped_status["pid"].is_null());
    drop(stopped_socket);
    drop(socket);
    fixture.finish().await;
}

#[tokio::test]
async fn workspace_organization_http_auth_stale_and_caller_drop() {
    use sodashitsu_protocol::workspace_organization::PATH;
    let fixture = AgentHttpFixture::with_nested_project().await;
    let scope = scope(&fixture).await;
    let session = attach(fixture.config.state_dir.clone()).await.unwrap();
    let address = fixture.server.address();
    let base = fixture.server.url();
    let client = reqwest::Client::builder().no_proxy().build().unwrap();
    let cookie = format!("soda_rust_session={}", session.credential.expose());
    assert_eq!(
        client
            .get(format!("{base}{PATH}"))
            .send()
            .await
            .unwrap()
            .status(),
        reqwest::StatusCode::UNAUTHORIZED
    );
    assert_eq!(
        client
            .get(format!("{base}{PATH}"))
            .header(header::COOKIE, &cookie)
            .send()
            .await
            .unwrap()
            .status(),
        reqwest::StatusCode::NO_CONTENT
    );
    let id = fixture
        .server
        .shared
        .panes
        .source()
        .current()
        .unwrap()
        .snapshot()
        .workspaces[0]
        .id;
    let body = serde_json::json!({"op":"rename_workspace", "workspace_id":id,"expected_label":"","expected_group_id":null,"label":"workspace-organization"});
    let bad_origin = client
        .post(format!("{base}{PATH}"))
        .header(header::COOKIE, &cookie)
        .header(header::ORIGIN, "http://example.invalid")
        .json(&body)
        .send()
        .await
        .unwrap();
    assert_eq!(bad_origin.status(), reqwest::StatusCode::FORBIDDEN);
    let generic = client
        .post(format!("{base}/api/v1/workspace-operations"))
        .header(header::COOKIE, &cookie)
        .header(header::ORIGIN, base.as_str())
        .json(&serde_json::json!({"op":"workspace_organization"}))
        .send()
        .await
        .unwrap();
    assert_eq!(generic.status(), reqwest::StatusCode::BAD_REQUEST);
    let stale = serde_json::json!({"op":"rename_workspace", "workspace_id":id,"expected_label":"stale","expected_group_id":null,"label":"x"});
    let response = client
        .post(format!("{base}{PATH}"))
        .header(header::COOKIE, &cookie)
        .header(header::ORIGIN, base.as_str())
        .json(&stale)
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), reqwest::StatusCode::CONFLICT);
    assert_eq!(
        response.json::<serde_json::Value>().await.unwrap()["code"],
        "target_changed"
    );
    let valid_body = stale.to_string();
    let maximum = sodashitsu_protocol::workspace_organization::MAX_BODY_BYTES;
    let exact = format!("{}{}", valid_body, " ".repeat(maximum - valid_body.len()));
    let response = client
        .post(format!("{base}{PATH}"))
        .header(header::COOKIE, &cookie)
        .header(header::ORIGIN, base.as_str())
        .header(header::CONTENT_TYPE, "application/json")
        .body(exact.clone())
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), reqwest::StatusCode::CONFLICT);
    let response = client
        .post(format!("{base}{PATH}"))
        .header(header::COOKIE, &cookie)
        .header(header::ORIGIN, base.as_str())
        .header(header::CONTENT_TYPE, "application/json")
        .body(format!("{exact} "))
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), reqwest::StatusCode::PAYLOAD_TOO_LARGE);
    let unchanged = serde_json::json!({"op":"rename_workspace", "workspace_id":id,"expected_label":"","expected_group_id":null,"label":""});
    let before = fixture.server.shared.panes.source().current().unwrap();
    let response = client
        .post(format!("{base}{PATH}"))
        .header(header::COOKIE, &cookie)
        .header(header::ORIGIN, base.as_str())
        .json(&unchanged)
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), reqwest::StatusCode::OK);
    assert_eq!(
        response.json::<serde_json::Value>().await.unwrap()["result"],
        "unchanged"
    );
    assert!(std::sync::Arc::ptr_eq(
        &before,
        &fixture.server.shared.panes.source().current().unwrap()
    ));
    let (entered, release) = fixture.server.shared.files.pause_next_domain_save();
    let mut stream = http_stream(scope).await;
    let body = body.to_string();
    let request = format!(
        "POST {PATH} HTTP/1.1\r\nHost: {address}\r\nOrigin: http://{address}\r\nCookie: {cookie}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
    stream.write_all(request.as_bytes()).await.unwrap();
    timeout(DEADLINE, entered).await.unwrap().unwrap();
    drop(stream);
    drop(release);
    timeout(DEADLINE, async {
        loop {
            if fixture
                .server
                .shared
                .panes
                .source()
                .current()
                .unwrap()
                .snapshot()
                .workspaces[0]
                .label
                == "workspace-organization"
            {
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
    assert_eq!(
        saved.snapshot().workspaces[0].label,
        "workspace-organization"
    );
    fixture.finish().await;
}

#[tokio::test]
async fn workspace_organization_revoked_session_after_acceptance_is_unknown() {
    use sodashitsu_protocol::workspace_organization::PATH;
    let fixture = AgentHttpFixture::with_nested_project().await;
    let base = fixture.server.url();
    let client = fixture.client.clone();
    let cookie = fixture.cookie.clone();
    let id = fixture.workspace;
    let body = serde_json::json!({"op":"rename_workspace","workspace_id":id,"expected_label":"","expected_group_id":null,"label":"accepted"});
    let (entered, release) = fixture.server.shared.files.pause_next_domain_save();
    let request_client = client.clone();
    let request_base = base.clone();
    let request_cookie = cookie.clone();
    let pending = tokio::spawn(async move {
        request_client
            .post(format!("{request_base}{PATH}"))
            .header(header::COOKIE, request_cookie)
            .header(header::ORIGIN, request_base.as_str())
            .json(&body)
            .send()
            .await
            .unwrap()
    });
    timeout(DEADLINE, entered).await.unwrap().unwrap();
    let secret = fixture.secret();
    let logout_client = client.clone();
    let logout_base = base.clone();
    let logout_cookie = cookie.clone();
    let logout = tokio::spawn(async move {
        logout_client
            .post(format!("{logout_base}/api/v1/logout"))
            .header(header::COOKIE, logout_cookie)
            .header(header::ORIGIN, logout_base.as_str())
            .send()
            .await
            .unwrap()
    });
    timeout(DEADLINE, async {
        while fixture.server.shared.auth.verify_session(Some(&secret)) {
            tokio::task::yield_now().await;
        }
    })
    .await
    .unwrap();
    drop(release);
    let response = timeout(DEADLINE, logout).await.unwrap().unwrap();
    assert_eq!(response.status(), reqwest::StatusCode::OK);
    let response = timeout(DEADLINE, pending).await.unwrap().unwrap();
    assert_eq!(response.status(), reqwest::StatusCode::SERVICE_UNAVAILABLE);
    assert_eq!(
        response.json::<serde_json::Value>().await.unwrap()["status"],
        "outcome_unknown"
    );
    assert_eq!(
        client
            .get(format!("{base}{PATH}"))
            .header(header::COOKIE, cookie)
            .send()
            .await
            .unwrap()
            .status(),
        reqwest::StatusCode::UNAUTHORIZED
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
            .label,
        "accepted"
    );
    fixture.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn organization_items_require_live_browser_and_check_projection() {
    use tokio_tungstenite::tungstenite::client::IntoClientRequest;
    let fixture = AgentHttpFixture::with_nested_project().await;
    let base = fixture.server.url();
    let client = reqwest::Client::builder().no_proxy().build().unwrap();
    let mut handshake = format!("ws://{}/api/v1/ws", fixture.server.address())
        .into_client_request()
        .unwrap();
    for (name, value) in [
        ("cookie", fixture.cookie.as_str()),
        ("origin", base.as_str()),
        ("sec-websocket-protocol", "soda.v1"),
    ] {
        handshake.headers_mut().insert(name, value.parse().unwrap());
    }
    let (mut socket, _) = tokio_tungstenite::connect_async(handshake).await.unwrap();
    let welcome = timeout(DEADLINE, socket.next())
        .await
        .unwrap()
        .unwrap()
        .unwrap();
    let welcome: serde_json::Value = serde_json::from_str(welcome.to_text().unwrap()).unwrap();
    let connection = welcome["connection_id"].as_str().unwrap();
    let path = format!("{base}/api/v1/workspace-organization/items");
    assert_eq!(
        client
            .get(&path)
            .header(header::COOKIE, &fixture.cookie)
            .send()
            .await
            .unwrap()
            .status(),
        reqwest::StatusCode::UNAUTHORIZED
    );
    let response = client
        .get(&path)
        .header(header::COOKIE, &fixture.cookie)
        .header("soda-connection-id", connection)
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), reqwest::StatusCode::OK);
    let items: serde_json::Value = response.json().await.unwrap();
    let id = items["items"][0]["workspace_id"].as_str().unwrap();
    let body = serde_json::json!({"op":"create_group_for_item","group_id":Uuid::new_v4(),"label":"one","workspace_id":id,"expected_projection":items["expected_projection"]});
    let endpoint = format!("{base}/api/v1/workspace-organization");
    let send = || {
        client
            .post(&endpoint)
            .header(header::COOKIE, &fixture.cookie)
            .header(header::ORIGIN, base.as_str())
            .header("soda-connection-id", connection)
            .json(&body)
            .send()
    };
    assert_eq!(send().await.unwrap().status(), reqwest::StatusCode::OK);
    let stale = send().await.unwrap();
    assert_eq!(stale.status(), reqwest::StatusCode::CONFLICT);
    assert_eq!(
        stale.json::<serde_json::Value>().await.unwrap()["code"],
        "target_changed"
    );
}
