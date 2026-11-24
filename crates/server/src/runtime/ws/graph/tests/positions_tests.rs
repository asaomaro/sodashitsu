use super::*;
use base64::Engine as _;

pub(super) fn moved(pane: Uuid, x: f64, y: f64) -> Value {
    json!({"op":"move_node","pane_id":pane,"x":x,"y":y})
}

async fn layout(socket: &mut Socket, request_id: u32) -> Value {
    let result = request(socket, request_id, "graph_layout_get", None).await;
    assert!(result.get("error").is_none(), "{result}");
    result["result"].clone()
}

pub(super) async fn workspace(fixture: &AgentHttpFixture) -> (Uuid, Uuid) {
    let response = fixture
        .client
        .post(format!("{}/api/v1/workspaces", fixture.server.url()))
        .header("cookie", &fixture.cookie)
        .json(&json!({"cwd":fixture.root,"shell":"/bin/cat"}))
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), 201);
    let workspace = response.json::<Value>().await.unwrap();
    let pane = serde_json::from_value(workspace["pane_id"].clone()).unwrap();
    let id = serde_json::from_value(workspace["workspace_id"].clone()).unwrap();
    (id, pane)
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn graph_layout_updates_use_the_same_atomic_graph_settings_and_recover() {
    let fixture = AgentHttpFixture::new().await;
    assert!(socket(&fixture, false).await.is_err());
    let (mut writer, _) = connected(&fixture).await;
    let (mut reader, _) = connected(&fixture).await;
    let (_, peer) = workspace(&fixture).await;
    assert_eq!(
        layout(&mut reader, 1).await,
        json!({"revision":0,"positions":[]})
    );
    assert_eq!(
        request(&mut reader, 2, "graph_layout_get", Some(json!({}))).await["error"]["code"],
        "invalid_request"
    );
    send(
        &mut writer,
        edit(
            1,
            0,
            vec![
                moved(fixture.pane, 41.25, -9.875),
                supervise(fixture.pane, peer),
            ],
        ),
    )
    .await;
    let first = reply(&mut writer, 1).await;
    assert_eq!(first["result"].as_object().unwrap().len(), 3);
    assert_eq!(first["result"]["revision"], 1);
    let position =
        json!({"revision":1,"positions":[{"pane_id":fixture.pane,"x":41.25,"y":-9.875}]});
    assert_eq!(layout(&mut reader, 3).await, position);

    send(&mut writer, edit(2, 0, vec![moved(peer, 1.0, 2.0)])).await;
    assert_eq!(
        reply(&mut writer, 2).await["error"]["code"],
        "revision_conflict"
    );
    send(
        &mut writer,
        edit(
            3,
            1,
            vec![moved(fixture.pane, 3.0, 4.0), moved(peer, 1_000_000.1, 0.0)],
        ),
    )
    .await;
    assert_eq!(
        reply(&mut writer, 3).await["error"]["code"],
        "invalid_request"
    );
    assert_eq!(layout(&mut reader, 4).await, position);
    assert_eq!(get(&mut reader, 5).await["result"], first["result"]);

    fixture.server.shared.files.reject_next_graph_save(true);
    send(
        &mut writer,
        edit(4, 1, vec![moved(fixture.pane, -8.5, 2.25)]),
    )
    .await;
    assert_eq!(
        reply(&mut writer, 4).await["error"]["code"],
        "outcome_unknown"
    );
    assert_eq!(
        layout(&mut reader, 6).await,
        json!({"revision":2,"positions":[{"pane_id":fixture.pane,"x":-8.5,"y":2.25}]})
    );
    assert_eq!(
        get(&mut reader, 7).await["result"]["links"],
        first["result"]["links"]
    );
    drop((writer, reader));
    fixture.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn graph_layout_read_drops_a_captured_response_and_update_after_revocation() {
    let fixture = AgentHttpFixture::new().await;
    let (mut writer, _) = connected(&fixture).await;
    let (mut reader, lease) = connected(&fixture).await;
    let shared = &fixture.server.shared;
    let caller = shared
        .clients
        .connection(&shared.auth, fixture.secret(), lease)
        .unwrap();
    send(
        &mut writer,
        edit(1, 0, vec![moved(fixture.pane, 11.0, 12.0)]),
    )
    .await;
    assert_eq!(reply(&mut writer, 1).await["result"]["revision"], 1);
    let before = layout(&mut writer, 2).await;

    let (before_publication, release) = shared.ws_output_test.pause_for(lease);
    send(&mut reader, json!({"id":1,"method":"graph_layout_get"})).await;
    timeout(WAIT, before_publication).await.unwrap().unwrap();
    shared.clients.cancel_connection_for_test(lease);
    let patch =
        serde_json::from_value(edit(2, 1, vec![moved(fixture.pane, 75.0, 80.0)])["params"].clone())
            .unwrap();
    assert_eq!(
        shared
            .panes
            .graph_settings(caller.clone(), GraphSettingsRequest::Layout)
            .await,
        Err(Error::Unauthorized)
    );
    assert_eq!(
        shared
            .panes
            .graph_settings(
                caller,
                GraphSettingsRequest::Update {
                    patch,
                    deadline: Instant::now() + WAIT
                }
            )
            .await,
        Err(Error::Unauthorized)
    );
    release.send(()).unwrap();
    let _ = reader
        .send(Message::Text(
            edit(2, 1, vec![moved(fixture.pane, 75.0, 80.0)])
                .to_string()
                .into(),
        ))
        .await;
    timeout(WAIT, async {
        while let Some(Ok(frame)) = reader.next().await {
            if let Message::Text(frame) = frame {
                let packet: Value = serde_json::from_str(&frame).unwrap();
                assert!(packet["result"].is_null(), "{packet}");
            }
        }
    })
    .await
    .unwrap();
    assert_eq!(layout(&mut writer, 3).await, before);
    drop((reader, writer));
    fixture.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn graph_layout_save_preserves_live_input_and_orders_pane_removal() {
    let fixture = AgentHttpFixture::new().await;
    let (mut writer, _) = connected(&fixture).await;
    let (mut typing, _) = connected(&fixture).await;
    let (removed_workspace, removed_pane) = workspace(&fixture).await;
    let target = json!({"pane_id":fixture.pane,"run_id":fixture.run});
    assert_eq!(
        request(&mut typing, 1, "pane_subscribe", Some(target.clone())).await["result"]["subscribed"],
        true
    );
    let displayed = terminal_commit(&mut typing).await;
    acknowledge(&mut typing, &displayed).await;
    let (pending, release) = fixture.server.shared.files.pause_next_graph_save(false);
    send(
        &mut writer,
        edit(
            1,
            0,
            vec![
                moved(fixture.pane, 12.625, -34.25),
                moved(removed_pane, 55.0, 1.0),
            ],
        ),
    )
    .await;
    timeout(WAIT, pending).await.unwrap().unwrap();

    let closing = fixture
        .client
        .delete(format!(
            "{}/api/v1/workspaces/{removed_workspace}",
            fixture.server.url()
        ))
        .header("cookie", &fixture.cookie);
    let mut closing = tokio::spawn(async move { closing.send().await });
    let mut input = target;
    input["data_base64"] = json!(
        base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(b"graph layout live input\n")
    );
    assert!(
        timeout(
            Duration::from_secs(2),
            request(&mut typing, 2, "pane_input", Some(input))
        )
        .await
        .unwrap()
        .get("result")
        .is_some()
    );
    let next = terminal_commit(&mut typing).await;
    assert_ne!(next["sequence"], displayed["sequence"]);
    acknowledge(&mut typing, &next).await;
    assert!(
        timeout(Duration::from_millis(200), &mut closing)
            .await
            .is_err()
    );

    release.send(()).unwrap();
    assert_eq!(reply(&mut writer, 1).await["result"]["revision"], 1);
    assert_eq!(
        timeout(WAIT, closing)
            .await
            .unwrap()
            .unwrap()
            .unwrap()
            .status(),
        200
    );
    let current =
        json!({"revision":1,"positions":[{"pane_id":fixture.pane,"x":12.625,"y":-34.25}]});
    assert_eq!(layout(&mut typing, 3).await, current);
    send(
        &mut writer,
        edit(
            2,
            1,
            vec![
                moved(fixture.pane, 10.0, 11.0),
                moved(removed_pane, 2.0, 3.0),
            ],
        ),
    )
    .await;
    assert_eq!(
        reply(&mut writer, 2).await["error"]["code"],
        "invalid_request"
    );
    assert_eq!(layout(&mut typing, 4).await, current);
    drop((writer, typing));
    fixture.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn graph_layout_change_after_body_keeps_an_already_authorized_delivery() {
    use crate::runtime::test_graph_pty::recording_agent;
    let fixture = AgentHttpFixture::new().await;
    let (mut socket, _) = connected(&fixture).await;
    let (launcher, recorded) = recording_agent(&fixture.root.join("layout-graph-delivery"));
    let (destination, _) = graph_web_start_pane(&fixture, &mut socket, launcher).await;
    send(
        &mut socket,
        edit(2, 0, vec![supervise(fixture.pane, destination)]),
    )
    .await;
    let saved = reply(&mut socket, 2).await;
    assert_eq!(saved["result"]["revision"], 1, "{saved}");
    let body = timeout(WAIT * 2, async {
        loop {
            let received = std::fs::read(&recorded).unwrap_or_default();
            if received.ends_with(b"\x1b[201~") {
                break received;
            }
            assert!(
                !received.ends_with(b"\r"),
                "body must be observed before Enter"
            );
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .unwrap();
    send(
        &mut socket,
        edit(3, 1, vec![moved(destination, -91.125, 67.25)]),
    )
    .await;
    assert_eq!(reply(&mut socket, 3).await["result"]["revision"], 2);
    let mut complete = body;
    complete.push(b'\r');
    wait_for_graph_bytes(&recorded, &complete).await;
    let runs = recorded_history(&mut socket, &saved["result"]["links"][0]["id"]).await;
    assert_eq!(runs.len(), 1, "{runs:?}");
    assert_eq!(runs[0]["result"], "sent");
    assert_eq!(layout(&mut socket, 4).await["revision"], 2);
    drop(socket);
    fixture.finish().await;
}
