use super::positions_tests::{moved, workspace};
use super::*;
use base64::Engine as _;

const METHOD: &str = "graph_arrangement_get";

fn arrange(id: u32) -> Value {
    json!({"id":id,"method":METHOD})
}

pub(super) async fn arrangement(socket: &mut Socket, id: u32) -> Value {
    let packet = request(socket, id, METHOD, None).await;
    assert!(packet.get("error").is_none(), "{packet}");
    packet["result"].clone()
}

fn is_placed(arrangement: &Value, pane: Uuid) -> bool {
    arrangement["positions"]
        .as_array()
        .unwrap()
        .iter()
        .any(|position| position["pane_id"] == json!(pane))
}

pub(super) async fn type_while_arranging(
    socket: &mut Socket,
    id: u32,
    target: &Value,
    input: &[u8],
) -> Value {
    let mut params = target.clone();
    params["data_base64"] = json!(base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(input));
    send(
        socket,
        json!({"id":id,"method":"pane_input","params":params}),
    )
    .await;
    timeout(Duration::from_secs(2), async {
        let mut accepted = false;
        let mut commit = None;
        loop {
            // The PTY can echo before the input RPC completes on this connection.
            let frame = receive(socket).await;
            if frame["id"] == id {
                assert!(frame["result"].is_object(), "{frame}");
                accepted = true;
            } else if frame["event"] == "terminal_commit" {
                acknowledge(socket, &frame).await;
                commit = Some(frame);
            }
            if accepted && let Some(commit) = commit.take() {
                return commit;
            }
        }
    })
    .await
    .expect("ordinary PTY input and its display must complete while arrangement is held")
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn graph_arrangement_rechecks_deadline_and_checks_response_size_before_writing() {
    let fixture = AgentHttpFixture::new().await;
    assert!(socket(&fixture, false).await.is_err());
    let (mut owner, lease) = connected(&fixture).await;
    let shared = &fixture.server.shared;
    let grant = shared
        .clients
        .connection(&shared.auth, fixture.secret(), lease)
        .unwrap();
    assert_eq!(
        shared
            .panes
            .graph_settings(
                grant.clone(),
                GraphSettingsRequest::Arrangement {
                    deadline: Instant::now()
                }
            )
            .await,
        Err(Error::Unavailable)
    );
    assert_eq!(
        request(&mut owner, 1, METHOD, Some(json!({}))).await["error"]["code"],
        "invalid_request"
    );
    let (computing, release) = shared.files.pause_next_graph_arrangement();
    let deadline = Instant::now() + Duration::from_secs(1);
    let panes = shared.panes.clone();
    let expired = tokio::spawn(async move {
        panes
            .graph_settings(grant, GraphSettingsRequest::Arrangement { deadline })
            .await
    });
    timeout(WAIT, computing).await.unwrap().unwrap();
    tokio::time::sleep_until(deadline.into()).await;
    release.send(()).unwrap();
    assert_eq!(
        timeout(WAIT, expired).await.unwrap().unwrap(),
        Err(Error::Unavailable)
    );
    shared.files.limit_next_graph_arrangement_response(32);
    assert_eq!(
        request(&mut owner, 2, METHOD, None).await["error"]["code"],
        "unavailable"
    );
    assert_eq!(get(&mut owner, 3).await["result"]["revision"], 0);
    assert!(!fixture.config.state_dir.join("graph-links.json").exists());
    let current = arrangement(&mut owner, 4).await;
    assert_eq!(current["revision"], 1);
    assert_eq!(
        current["workspaces"],
        rpc(&mut owner, 5, None).await["result"]["workspaces"]
    );
    assert_eq!(
        pane(&json!({"result":current}))["pane_id"],
        json!(fixture.pane)
    );
    assert_eq!(
        current["positions"],
        json!([{"pane_id":fixture.pane,"x":40.0,"y":60.0}])
    );
    assert_eq!(current["unplaced"], json!([]));
    assert_eq!(arrangement(&mut owner, 6).await, current);
    assert_eq!(get(&mut owner, 7).await["result"]["revision"], 1);
    drop(owner);
    fixture.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn graph_arrangement_keeps_live_pty_and_only_publishes_after_save_in_hub_order() {
    let fixture = AgentHttpFixture::new().await;
    let (gone_workspace, gone) = workspace(&fixture).await;
    let (mut first, _) = connected(&fixture).await;
    let (mut second, _) = connected(&fixture).await;
    let (mut typing, _) = connected(&fixture).await;
    let target = json!({"pane_id":fixture.pane,"run_id":fixture.run});
    assert_eq!(
        request(&mut typing, 1, "pane_subscribe", Some(target.clone())).await["result"]["subscribed"],
        true
    );
    let shown = terminal_commit(&mut typing).await;
    acknowledge(&mut typing, &shown).await;

    let files = &fixture.server.shared.files;
    let (calculating, allow_calculation) = files.pause_next_graph_arrangement();
    let (saving, allow_save) = files.pause_next_graph_save(false);
    send(&mut first, arrange(1)).await;
    timeout(WAIT, calculating).await.unwrap().unwrap();
    let during_compute = type_while_arranging(
        &mut typing,
        2,
        &target,
        b"ordinary PTY input in calculation\n",
    )
    .await;

    send(&mut second, arrange(1)).await;
    assert!(
        timeout(Duration::from_millis(150), reply(&mut second, 1))
            .await
            .is_err()
    );
    allow_calculation.send(()).unwrap();
    timeout(WAIT, saving).await.unwrap().unwrap();
    let during_save =
        type_while_arranging(&mut typing, 3, &target, b"ordinary PTY input in saving\n").await;
    assert_ne!(during_compute["sequence"], during_save["sequence"]);
    assert!(
        timeout(Duration::from_millis(150), reply(&mut first, 1))
            .await
            .is_err()
    );
    assert!(
        timeout(Duration::from_millis(150), reply(&mut second, 1))
            .await
            .is_err()
    );
    assert!(!fixture.config.state_dir.join("graph-links.json").exists());

    let closing = fixture
        .client
        .delete(format!(
            "{}/api/v1/workspaces/{gone_workspace}",
            fixture.server.url()
        ))
        .header("cookie", &fixture.cookie);
    let mut closing = tokio::spawn(async move { closing.send().await });
    assert!(
        timeout(Duration::from_millis(150), &mut closing)
            .await
            .is_err()
    );
    allow_save.send(()).unwrap();
    let a = reply(&mut first, 1).await;
    let b = reply(&mut second, 1).await;
    assert_eq!(a["result"], b["result"]);
    assert_eq!(a["result"]["revision"], 1);
    assert!(is_placed(&a["result"], gone));
    assert_eq!(
        timeout(WAIT, closing)
            .await
            .unwrap()
            .unwrap()
            .unwrap()
            .status(),
        200
    );
    let after = arrangement(&mut second, 2).await;
    assert_eq!(after["revision"], 2);
    assert!(!is_placed(&after, gone));
    assert_eq!(after["workspaces"].as_array().unwrap().len(), 1);
    assert_eq!(arrangement(&mut first, 2).await, after);
    drop((first, second, typing));
    fixture.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn graph_arrangement_recovers_known_failure_and_reads_a_replaced_unknown_result() {
    let fixture = AgentHttpFixture::new().await;
    let (_, new_pane) = workspace(&fixture).await;
    let (mut first, _) = connected(&fixture).await;
    let (mut second, _) = connected(&fixture).await;
    send(
        &mut first,
        edit(1, 0, vec![moved(fixture.pane, 1000.625, 60.125)]),
    )
    .await;
    assert_eq!(reply(&mut first, 1).await["result"]["revision"], 1);
    let file = fixture.config.state_dir.join("graph-links.json");
    let saved = std::fs::read(&file).unwrap();
    let files = &fixture.server.shared.files;
    files.reject_next_graph_save(false);
    assert_eq!(
        request(&mut second, 1, METHOD, None).await["error"]["code"],
        "unavailable"
    );
    assert_eq!(std::fs::read(&file).unwrap(), saved);
    assert_eq!(get(&mut first, 2).await["result"]["revision"], 1);

    files.reject_next_graph_save(true);
    assert_eq!(
        request(&mut second, 2, METHOD, None).await["error"]["code"],
        "outcome_unknown"
    );
    assert_ne!(std::fs::read(&file).unwrap(), saved);
    let restored = arrangement(&mut first, 3).await;
    assert_eq!(restored["revision"], 2);
    assert!(is_placed(&restored, new_pane));
    assert_eq!(arrangement(&mut second, 3).await, restored);
    let manual = request(&mut second, 4, "graph_layout_get", None).await;
    assert_eq!(
        manual["result"],
        json!({"revision":2,"positions":[{"pane_id":fixture.pane,"x":1000.625,"y":60.125}]}),
    );
    drop((first, second));
    fixture.finish().await;
}

pub(super) async fn no_arrangement_after_cutover(socket: &mut Socket) {
    timeout(WAIT, async {
        while let Some(Ok(message)) = socket.next().await {
            if let Message::Text(message) = message {
                let frame: Value = serde_json::from_str(&message).unwrap();
                assert!(frame.get("result").is_none(), "{frame}");
            }
        }
    })
    .await
    .unwrap();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn graph_arrangement_drops_revoked_calculation_and_revoked_physical_response() {
    let fixture = AgentHttpFixture::new().await;
    let (mut scanner, scanner_lease) = connected(&fixture).await;
    let (mut writer, _) = connected(&fixture).await;
    let shared = &fixture.server.shared;
    let (active, allow) = shared.files.pause_next_graph_arrangement();
    send(&mut scanner, arrange(1)).await;
    timeout(WAIT, active).await.unwrap().unwrap();
    shared.clients.cancel_connection_for_test(scanner_lease);
    allow.send(()).unwrap();
    no_arrangement_after_cutover(&mut scanner).await;
    assert_eq!(get(&mut writer, 1).await["result"]["revision"], 0);
    assert!(!fixture.config.state_dir.join("graph-links.json").exists());
    let saved = arrangement(&mut writer, 2).await;

    let (mut viewer, viewer_lease) = connected(&fixture).await;
    let (waiting, release) = shared.ws_output_test.pause_for(viewer_lease);
    send(&mut viewer, arrange(1)).await;
    timeout(WAIT, waiting).await.unwrap().unwrap();
    shared.clients.cancel_connection_for_test(viewer_lease);
    release.send(()).unwrap();
    no_arrangement_after_cutover(&mut viewer).await;
    assert_eq!(arrangement(&mut writer, 3).await, saved);
    drop((scanner, viewer, writer));
    fixture.finish().await;
}
