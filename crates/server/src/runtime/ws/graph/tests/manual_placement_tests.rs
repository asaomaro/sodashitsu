use super::arrangement_tests::{arrangement, no_arrangement_after_cutover, type_while_arranging};
use super::positions_tests::{moved, workspace};
use super::*;

const METHOD: &str = "graph_arrangement_move";

fn points(revision: u64, points: &[(Uuid, f64, f64)]) -> Value {
    let moves: Vec<_> = points
        .iter()
        .map(|&(pane, x, y)| json!({"pane_id":pane,"x":x,"y":y}))
        .collect();
    json!({"base_revision":revision,"moves":moves})
}

fn packet(id: u32, revision: u64, requested: &[(Uuid, f64, f64)]) -> Value {
    json!({"id":id,"method":METHOD,"params":points(revision, requested)})
}

fn position(placement: &Value, pane: Uuid) -> Value {
    placement["positions"]
        .as_array()
        .unwrap()
        .iter()
        .find(|position| position["pane_id"] == json!(pane))
        .unwrap()
        .clone()
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn graph_manual_placement_corrects_requests_and_rejects_an_overlapping_mixed_direct_patch() {
    let fixture = AgentHttpFixture::new().await;
    assert!(socket(&fixture, false).await.is_err());
    let (_, b) = workspace(&fixture).await;
    let (_, c) = workspace(&fixture).await;
    let a = fixture.pane;
    let (mut first, _) = connected(&fixture).await;
    let (mut second, _) = connected(&fixture).await;
    let baseline = arrangement(&mut first, 1).await;
    assert_eq!(baseline["revision"], 1);
    assert_eq!(position(&baseline, b)["y"], -100.0);
    let file = fixture.config.state_dir.join("graph-links.json");
    let original = std::fs::read(&file).unwrap();
    send(
        &mut first,
        edit(2, 1, vec![supervise(a, b), moved(a, 40.0, -100.0)]),
    )
    .await;
    assert_eq!(reply(&mut first, 2).await["error"]["code"], "frame_overlap");
    assert_eq!(std::fs::read(&file).unwrap(), original);
    assert_eq!(
        get(&mut second, 1).await["result"],
        json!({"revision":1,"links":[],"paused":false})
    );
    assert_eq!(
        request(
            &mut first,
            3,
            METHOD,
            Some(points(1, &[(a, 500.0, 500.0), (a, 520.0, 520.0)]))
        )
        .await["error"]["code"],
        "invalid_request"
    );

    let corrected = request(&mut first, 4, METHOD, Some(points(1, &[(a, 40.0, -100.0)]))).await;
    let stored = &corrected["result"];
    assert_eq!(stored["revision"], 2);
    assert_eq!(
        position(stored, a),
        json!({"pane_id":a,"x":40.0,"y":-260.0})
    );
    assert_eq!(position(stored, b), position(&baseline, b));
    assert_eq!(position(stored, c), position(&baseline, c));
    assert_eq!(&arrangement(&mut second, 2).await, stored);
    let manual = request(&mut second, 3, "graph_layout_get", None).await;
    assert_eq!(
        manual["result"],
        json!({"revision":2,"positions":[{"pane_id":a,"x":40.0,"y":-260.0}]})
    );
    assert_eq!(
        request(&mut first, 5, METHOD, Some(points(1, &[(a, 300.0, 400.0)]))).await["error"]["code"],
        "revision_conflict"
    );
    drop((first, second));
    fixture.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn graph_manual_placement_allows_live_pty_while_computing_and_serializes_competing_writers() {
    let fixture = AgentHttpFixture::new().await;
    let (_, b) = workspace(&fixture).await;
    let a = fixture.pane;
    let (mut first, _) = connected(&fixture).await;
    let (mut second, _) = connected(&fixture).await;
    let (mut typing, _) = connected(&fixture).await;
    assert_eq!(arrangement(&mut first, 1).await["revision"], 1);
    let target = json!({"pane_id":a,"run_id":fixture.run});
    assert_eq!(
        request(&mut typing, 1, "pane_subscribe", Some(target.clone())).await["result"]["subscribed"],
        true
    );
    let shown = terminal_commit(&mut typing).await;
    acknowledge(&mut typing, &shown).await;

    let files = &fixture.server.shared.files;
    let (calculating, allow_calculation) = files.pause_next_graph_arrangement();
    let (saving, allow_save) = files.pause_next_graph_save(false);
    send(&mut first, packet(2, 1, &[(a, 500.25, 500.125)])).await;
    timeout(WAIT, calculating).await.unwrap().unwrap();
    let during_compute =
        type_while_arranging(&mut typing, 2, &target, b"manual move computation\n").await;
    send(&mut second, packet(1, 1, &[(b, -600.25, -500.125)])).await;
    assert!(
        timeout(Duration::from_millis(150), reply(&mut second, 1))
            .await
            .is_err()
    );

    allow_calculation.send(()).unwrap();
    timeout(WAIT, saving).await.unwrap().unwrap();
    let during_save =
        type_while_arranging(&mut typing, 3, &target, b"manual move persistence\n").await;
    assert_ne!(during_compute["sequence"], during_save["sequence"]);
    assert!(
        timeout(Duration::from_millis(150), reply(&mut first, 2))
            .await
            .is_err()
    );
    allow_save.send(()).unwrap();
    let accepted = reply(&mut first, 2).await;
    assert_eq!(accepted["result"]["revision"], 2);
    assert_eq!(
        position(&accepted["result"], a),
        json!({"pane_id":a,"x":500.25,"y":500.125})
    );
    assert_eq!(
        reply(&mut second, 1).await["error"]["code"],
        "revision_conflict"
    );
    assert_eq!(arrangement(&mut second, 2).await, accepted["result"]);
    drop((first, second, typing));
    fixture.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn graph_manual_placement_drops_expired_computation_and_keeps_a_save_accepted_before_revocation()
 {
    let fixture = AgentHttpFixture::new().await;
    let a = fixture.pane;
    let (mut writer, writer_lease) = connected(&fixture).await;
    let (mut viewer, _) = connected(&fixture).await;
    let before = arrangement(&mut viewer, 1).await;
    let shared = &fixture.server.shared;
    let grant = shared
        .clients
        .connection(&shared.auth, fixture.secret(), writer_lease)
        .unwrap();
    let (computing, release) = shared.files.pause_next_graph_arrangement();
    let deadline = Instant::now() + Duration::from_secs(1);
    let request = serde_json::from_value(points(1, &[(a, 320.75, 510.125)])).unwrap();
    let panes = shared.panes.clone();
    let expired = tokio::spawn(async move {
        panes
            .graph_settings(grant, GraphSettingsRequest::Move { request, deadline })
            .await
    });
    timeout(WAIT, computing).await.unwrap().unwrap();
    tokio::time::sleep_until(deadline.into()).await;
    release.send(()).unwrap();
    assert_eq!(
        timeout(WAIT, expired).await.unwrap().unwrap(),
        Err(Error::Unavailable)
    );
    assert_eq!(arrangement(&mut viewer, 2).await, before);

    let (saving, complete) = shared.files.pause_next_graph_save(false);
    send(&mut writer, packet(1, 1, &[(a, 320.75, 510.125)])).await;
    timeout(WAIT, saving).await.unwrap().unwrap();
    shared.clients.cancel_connection_for_test(writer_lease);
    complete.send(()).unwrap();
    no_arrangement_after_cutover(&mut writer).await;
    let after = arrangement(&mut viewer, 3).await;
    assert_eq!(after["revision"], 2);
    assert_eq!(
        position(&after, a),
        json!({"pane_id":a,"x":320.75,"y":510.125})
    );
    drop((viewer, writer));
    fixture.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn graph_manual_placement_fences_the_response_budget_and_recovers_unknown_replacement() {
    let fixture = AgentHttpFixture::new().await;
    let a = fixture.pane;
    let (mut first, _) = connected(&fixture).await;
    let (mut second, _) = connected(&fixture).await;
    let before = arrangement(&mut second, 1).await;
    let path = fixture.config.state_dir.join("graph-links.json");
    let original = std::fs::read(&path).unwrap();
    let files = &fixture.server.shared.files;
    let change = points(1, &[(a, 320.75, 510.125)]);
    files.limit_next_graph_arrangement_response(32);
    assert_eq!(
        request(&mut first, 1, METHOD, Some(change.clone())).await["error"]["code"],
        "unavailable"
    );
    assert_eq!(std::fs::read(&path).unwrap(), original);
    files.reject_next_graph_save(false);
    assert_eq!(
        request(&mut first, 2, METHOD, Some(change.clone())).await["error"]["code"],
        "unavailable"
    );
    assert_eq!(arrangement(&mut second, 2).await, before);
    assert_eq!(std::fs::read(&path).unwrap(), original);
    files.reject_next_graph_save(true);
    let unknown = request(&mut first, 3, METHOD, Some(change)).await;
    assert_eq!(unknown["error"]["code"], "outcome_unknown");
    assert!(unknown.get("result").is_none());
    assert_ne!(std::fs::read(&path).unwrap(), original);
    let after = arrangement(&mut second, 3).await;
    assert_eq!(after["revision"], 2);
    assert_eq!(
        position(&after, a),
        json!({"pane_id":a,"x":320.75,"y":510.125})
    );
    assert_eq!(arrangement(&mut first, 4).await, after);
    drop((first, second));
    fixture.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn graph_manual_placement_accepts_all_sixty_four_current_panes_on_one_socket() {
    let fixture = AgentHttpFixture::new().await;
    let mut panes = vec![fixture.pane];
    for _ in 1..sodashitsu_domain::MAX_PANES {
        panes.push(workspace(&fixture).await.1);
    }
    let (mut writer, _) = connected(&fixture).await;
    let (mut reader, _) = connected(&fixture).await;
    let baseline = arrangement(&mut writer, 1).await;
    let moves: Vec<_> = panes
        .into_iter()
        .map(|pane| {
            let original = position(&baseline, pane);
            (
                pane,
                original["x"].as_f64().unwrap() + 0.123_456_789_012,
                original["y"].as_f64().unwrap() + 0.987_654_321_098,
            )
        })
        .collect();
    let wire = packet(2, 1, &moves);
    assert!(wire.to_string().len() > 4_096);
    send(&mut writer, wire).await;
    let response = reply(&mut writer, 2).await;
    assert_eq!(response["result"]["revision"], 2, "{response}");
    assert_eq!(&response["result"], &arrangement(&mut reader, 1).await);
    for (pane, x, y) in moves {
        assert_eq!(
            position(&response["result"], pane),
            json!({"pane_id": pane, "x": x, "y": y})
        );
    }
    drop((writer, reader));
    fixture.finish().await;
}
