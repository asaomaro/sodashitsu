use super::*;
use futures_util::StreamExt;
use sodashitsu_domain::{Direction, Edit};
use sodashitsu_protocol::local_tui::ARRANGE_PANE_PATH;

#[tokio::test]
async fn private_arrangement_plan_binds_grant_and_preserves_runs() {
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
            "POST {ARRANGE_PANE_PATH} HTTP/1.1\r\nHost: {address}\r\nOrigin: http://{address}\r\nCookie: soda_rust_session={}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nsoda-connection-id: {id}\r\nConnection: close\r\n\r\n{body}",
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
    let raw = async |body: Vec<u8>| {
        let mut stream = http_stream(scope).await;
        let head = format!(
            "POST {ARRANGE_PANE_PATH} HTTP/1.1\r\nHost: {address}\r\nOrigin: http://{address}\r\nCookie: soda_rust_session={}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nsoda-connection-id: {connection}\r\nConnection: close\r\n\r\n",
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
    let mut exact = serde_json::json!({"op":"begin","screen":screen})
        .to_string()
        .into_bytes();
    exact.resize(
        sodashitsu_protocol::local_tui::ARRANGE_PANE_BODY_BYTES,
        b' ',
    );
    assert!(raw(exact.clone()).await.starts_with("HTTP/1.1 200"));
    exact.push(b' ');
    assert!(raw(exact).await.starts_with("HTTP/1.1 413"));
    let mut missing = serde_json::json!({"op":"begin","screen":screen});
    missing["screen"].as_object_mut().unwrap().remove("input");
    let (head, _) = submit(connection, missing).await;
    assert!(head.starts_with("HTTP/1.1 400"));
    let (_, begun) = submit(
        connection,
        serde_json::json!({"op":"begin","screen":screen}),
    )
    .await;
    let before = begun["result"]["before"].clone();
    assert_eq!(begun["result"]["op"], "begun");
    let intent = serde_json::json!({"kind":"move_edge","peer_id":other,"edge":"up"});
    let (_, denied) = submit(
        candidate_id,
        serde_json::json!({"op":"prepare","before":before,"intent":intent}),
    )
    .await;
    assert_eq!(denied["code"], "unauthorized");
    let (_, prepared) = submit(
        connection,
        serde_json::json!({"op":"prepare","before":before,"intent":intent}),
    )
    .await;
    let plan = prepared["result"]["plan"].clone();
    assert!(plan["split_id"].is_string());
    let mut bad = plan.clone();
    let byte = bad["after"]["observed_digest"][0].as_u64().unwrap();
    bad["after"]["observed_digest"][0] = (byte ^ 1).into();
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
    // A full label change invalidates the begin observation even when layout and runs remain.
    let (_, again) = submit(
        connection,
        serde_json::json!({"op":"begin","screen":applied["result"]["after"]["screen"]}),
    )
    .await;
    let stale = again["result"]["before"].clone();
    panes
        .call(
            session.credential.clone(),
            panes::Operation::Edit(Edit::RenamePane {
                pane_id: other,
                label: Some("changed".into()),
            }),
        )
        .await
        .unwrap();
    let (_, conflict) = submit(
        connection,
        serde_json::json!({"op":"prepare","before":stale,"intent":{"kind":"swap","peer_id":other}}),
    )
    .await;
    assert_eq!(conflict["code"], "target_changed");
    let (_, again) = submit(
        connection,
        serde_json::json!({"op":"begin","screen":applied["result"]["after"]["screen"]}),
    )
    .await;
    let (_, swap) = submit(connection, serde_json::json!({"op":"prepare","before":again["result"]["before"],"intent":{"kind":"swap","peer_id":other}})).await;
    let (_, swapped) = submit(
        connection,
        serde_json::json!({"op":"apply","plan":swap["result"]["plan"]}),
    )
    .await;
    assert_eq!(swapped["result"]["op"], "applied");
    let (_, next) = submit(
        connection,
        serde_json::json!({"op":"begin","screen":swapped["result"]["after"]["screen"]}),
    )
    .await;
    let boundary = &next["result"]["boundary"];
    let (_, no_change) = submit(connection, serde_json::json!({"op":"prepare","before":next["result"]["before"],"intent":{"kind":"resize","split_id":boundary["split_id"],"ratio":boundary["ratio"]}})).await;
    assert_eq!(no_change["result"]["op"], "no_change");
    let (_, resized) = submit(connection, serde_json::json!({"op":"prepare","before":next["result"]["before"],"intent":{"kind":"resize","split_id":boundary["split_id"],"ratio":0.65}})).await;
    let (_, resized) = submit(
        connection,
        serde_json::json!({"op":"apply","plan":resized["result"]["plan"]}),
    )
    .await;
    assert_eq!(resized["result"]["op"], "applied");
    let old = panes
        .call(
            session.credential.clone(),
            panes::Operation::Status(fixture.pane),
        )
        .await
        .unwrap();
    let new = panes
        .call(session.credential.clone(), panes::Operation::Status(other))
        .await
        .unwrap();
    assert_eq!(old["run_id"], fixture.run.to_string());
    assert_eq!(new["run_id"], status["run_id"]);
    let (_, initial) = submit(
        connection,
        serde_json::json!({"op":"begin","screen":resized["result"]["after"]["screen"]}),
    )
    .await;
    panes
        .call(
            session.credential.clone(),
            panes::Operation::Edit(Edit::FocusPane { pane_id: other }),
        )
        .await
        .unwrap();
    let (_, denied) = submit(connection, serde_json::json!({"op":"prepare","before":initial["result"]["before"],"intent":{"kind":"swap","peer_id":other}})).await;
    assert_eq!(denied["code"], "target_changed");
    panes
        .call(
            session.credential.clone(),
            panes::Operation::Edit(Edit::FocusPane {
                pane_id: fixture.pane,
            }),
        )
        .await
        .unwrap();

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
    // Zoom makes `other` invisible. Replacing its run while selection is open
    // must invalidate the original observation, not silently refresh it.
    panes
        .call(
            session.credential.clone(),
            panes::Operation::Edit(Edit::ZoomPane {
                pane_id: fixture.pane,
                enabled: true,
            }),
        )
        .await
        .unwrap();
    let doc = panes.source().current().unwrap();
    let tab = &doc.snapshot().workspaces[0].tabs[0];
    let mut zoom_screen = resized["result"]["after"]["screen"].clone();
    zoom_screen["layout_digest"] = serde_json::to_value(
        sodashitsu_domain::terminal_layout_digest(
            &tab.layout,
            tab.zoomed_pane_id,
            [fixture.pane, other],
        )
        .unwrap(),
    )
    .unwrap();
    zoom_screen["visible_runs"] =
        serde_json::json!([{ "pane_id": fixture.pane, "run_id": fixture.run }]);
    zoom_screen["saved_focus"] = serde_json::to_value(&doc.snapshot().focus).unwrap();
    let (_, started) = submit(
        connection,
        serde_json::json!({"op":"begin","screen":zoom_screen}),
    )
    .await;
    assert_eq!(started["result"]["op"], "begun");
    let hidden_before = started["result"]["before"].clone();
    let old_other_run: Uuid = status["run_id"].as_str().unwrap().parse().unwrap();
    panes
        .call(
            session.credential.clone(),
            panes::Operation::Stop(other, old_other_run, grant.clone()),
        )
        .await
        .unwrap();
    panes
        .call(session.credential.clone(), panes::Operation::Start(other))
        .await
        .unwrap();
    let restarted = panes
        .call(session.credential.clone(), panes::Operation::Status(other))
        .await
        .unwrap();
    assert_ne!(restarted["run_id"], status["run_id"]);
    let (_, rejected) = submit(connection, serde_json::json!({"op":"prepare","before":hidden_before,"intent":{"kind":"swap","peer_id":other}})).await;
    assert_eq!(rejected["code"], "target_changed");
    let (_, current) = submit(
        connection,
        serde_json::json!({"op":"begin","screen":zoom_screen}),
    )
    .await;
    let (_, prepared) = submit(connection, serde_json::json!({"op":"prepare","before":current["result"]["before"],"intent":{"kind":"swap","peer_id":other}})).await;
    let planned = prepared["result"]["plan"].clone();
    let restarted_run: Uuid = restarted["run_id"].as_str().unwrap().parse().unwrap();
    panes
        .call(
            session.credential.clone(),
            panes::Operation::Stop(other, restarted_run, grant.clone()),
        )
        .await
        .unwrap();
    panes
        .call(session.credential.clone(), panes::Operation::Start(other))
        .await
        .unwrap();
    let final_other = panes
        .call(session.credential.clone(), panes::Operation::Status(other))
        .await
        .unwrap();
    assert_ne!(final_other["run_id"], restarted["run_id"]);
    let (_, rejected) = submit(connection, serde_json::json!({"op":"apply","plan":planned})).await;
    assert_eq!(rejected["code"], "target_changed");

    // An accepted HTTP apply remains actor-owned after the caller drops.
    let (_, current) = submit(
        connection,
        serde_json::json!({"op":"begin","screen":zoom_screen}),
    )
    .await;
    let (_, prepared) = submit(connection, serde_json::json!({"op":"prepare","before":current["result"]["before"],"intent":{"kind":"swap","peer_id":other}})).await;
    let plan = prepared["result"]["plan"].clone();
    let body = serde_json::json!({"op":"apply","plan":plan}).to_string();
    let (entered, release) = fixture.server.shared.files.pause_next_domain_save();
    let mut stream = http_stream(scope).await;
    let request = format!(
        "POST {ARRANGE_PANE_PATH} HTTP/1.1\r\nHost: {address}\r\nOrigin: http://{address}\r\nCookie: soda_rust_session={}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nsoda-connection-id: {connection}\r\nConnection: close\r\n\r\n{body}",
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
                serde_json::json!({"op":"verify","expected":plan["after"]}),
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
    assert_eq!(
        sodashitsu_domain::terminal_layout_digest(
            &saved.snapshot().workspaces[0].tabs[0].layout,
            saved.snapshot().workspaces[0].tabs[0].zoomed_pane_id,
            [fixture.pane, other],
        )
        .unwrap()
        .as_slice(),
        serde_json::from_value::<Vec<u8>>(plan["after"]["screen"]["layout_digest"].clone())
            .unwrap()
    );
    let survivor = panes
        .call(
            session.credential.clone(),
            panes::Operation::Status(fixture.pane),
        )
        .await
        .unwrap();
    let victim = panes
        .call(session.credential.clone(), panes::Operation::Status(other))
        .await
        .unwrap();
    assert_eq!(survivor["run_id"], fixture.run.to_string());
    assert_eq!(victim["run_id"], final_other["run_id"]);
    let victim_pid = victim["pid"].as_u64().unwrap();
    let survivor_pid = survivor["pid"].as_u64().unwrap();
    assert!(std::path::Path::new(&format!("/proc/{victim_pid}")).exists());
    let (_, current) = submit(
        connection,
        serde_json::json!({"op":"begin","screen":plan["after"]["screen"]}),
    )
    .await;
    let (_, replacement) = submit(connection, serde_json::json!({"op":"prepare","before":current["result"]["before"],"intent":{"kind":"replace","peer_id":other}})).await;
    let (_, done) = submit(
        connection,
        serde_json::json!({"op":"apply","plan":replacement["result"]["plan"]}),
    )
    .await;
    assert_eq!(done["result"]["op"], "applied");
    assert!(!std::path::Path::new(&format!("/proc/{victim_pid}")).exists());
    assert!(std::path::Path::new(&format!("/proc/{survivor_pid}")).exists());
    let survivor_after = panes
        .call(
            session.credential.clone(),
            panes::Operation::Status(fixture.pane),
        )
        .await
        .unwrap();
    assert_eq!(survivor_after["run_id"], survivor["run_id"]);
    assert_eq!(survivor_after["pid"], survivor["pid"]);

    // A stopped selected pane can coexist with another visible live pane.
    let added = panes
        .call(
            session.credential.clone(),
            panes::Operation::Edit(Edit::SplitPane {
                pane_id: fixture.pane,
                direction: Direction::Down,
                ratio: 0.5,
                cwd: fixture.root.to_str().unwrap().into(),
                shell: "/bin/cat".into(),
            }),
        )
        .await
        .unwrap();
    let live: Uuid = added["pane_id"].as_str().unwrap().parse().unwrap();
    let live_status = panes
        .call(session.credential.clone(), panes::Operation::Status(live))
        .await
        .unwrap();
    panes
        .call(
            session.credential.clone(),
            panes::Operation::Stop(fixture.pane, fixture.run, grant),
        )
        .await
        .unwrap();
    let doc = panes.source().current().unwrap();
    let w = &doc.snapshot().workspaces[0];
    let tab = &w.tabs[0];
    let stopped_screen = serde_json::json!({"workspace_id":w.id,"tab_id":tab.id,"selected_pane_id":fixture.pane,"layout_digest":sodashitsu_domain::terminal_layout_digest(&tab.layout,tab.zoomed_pane_id,[fixture.pane,live]).unwrap(),"visible_runs":[{"pane_id":live,"run_id":live_status["run_id"]}],"input":null,"saved_focus":doc.snapshot().focus});
    let (_, stopped) = submit(
        connection,
        serde_json::json!({"op":"begin","screen":stopped_screen}),
    )
    .await;
    assert_eq!(stopped["result"]["op"], "begun");
    assert_eq!(stopped["result"]["source"]["running"], false);
    assert!(stopped["result"]["before"]["screen"]["input"].is_null());
    let (_, stopped_plan) = submit(connection, serde_json::json!({"op":"prepare","before":stopped["result"]["before"],"intent":{"kind":"swap","peer_id":live}})).await;
    let (_, stopped_applied) = submit(
        connection,
        serde_json::json!({"op":"apply","plan":stopped_plan["result"]["plan"]}),
    )
    .await;
    assert_eq!(stopped_applied["result"]["op"], "applied");
    let after = &stopped_applied["result"]["after"];
    assert_eq!(
        after["screen"]["selected_pane_id"],
        fixture.pane.to_string()
    );
    assert!(after["screen"]["input"].is_null());
    assert_eq!(
        after["screen"]["visible_runs"],
        stopped_screen["visible_runs"]
    );
    let (_, checked) = submit(
        candidate_id,
        serde_json::json!({"op":"verify","expected":after}),
    )
    .await;
    assert_eq!(checked["result"]["op"], "verified");
    let public_lease = fixture
        .server
        .shared
        .clients
        .register(&fixture.server.shared.auth, fixture.secret())
        .unwrap();
    let before_public = fixture.server.shared.panes.source().current().unwrap();
    let public = fixture
        .client
        .post(format!("{}{ARRANGE_PANE_PATH}", fixture.server.url()))
        .header(header::ORIGIN, fixture.server.url())
        .header(header::COOKIE, &fixture.cookie)
        .header("soda-connection-id", public_lease.id().to_string())
        .json(&serde_json::json!({"op":"begin","screen":after["screen"]}))
        .send()
        .await
        .unwrap();
    assert_eq!(public.status(), reqwest::StatusCode::OK);
    let public: serde_json::Value = public.json().await.unwrap();
    assert_eq!(public["result"]["op"], "begun");
    assert_eq!(public["result"]["before"]["screen"], after["screen"]);
    let after_public = fixture.server.shared.panes.source().current().unwrap();
    assert_eq!(before_public.snapshot(), after_public.snapshot());
    drop(public_lease);
    drop(candidate);
    drop(socket);
    fixture.finish().await;
}
