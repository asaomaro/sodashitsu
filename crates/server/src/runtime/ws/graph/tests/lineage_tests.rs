use super::{arrangement_tests::type_while_arranging, *};
use sodashitsu_protocol::pane_invocation::{Operation as Invoke, Reply, SplitDirection, Target};

async fn split(fixture: &AgentHttpFixture) -> Target {
    let parent = prompt_reporter(fixture, fixture.pane, fixture.run).await;
    let Reply::Split(child) = parent
        .invoke(Invoke::Split {
            direction: SplitDirection::Right,
            session: fixture.secret().expose().to_owned(),
        })
        .await
    else {
        panic!("current pane split did not create a child");
    };
    child
}

fn agent(session: &str) -> Event {
    Event::Start {
        engine: Engine::Claude,
        session: SessionId::parse(session).unwrap(),
        source: Source::Startup,
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn auto_lineage_first_report_publishes_one_revision_without_stopping_live_input() {
    let fixture = AgentHttpFixture::new().await;
    let (mut graph, _) = connected(&fixture).await;
    let child = split(&fixture).await;
    let child_reporter = prompt_reporter(&fixture, child.pane_id, child.run_id).await;
    assert_eq!(get(&mut graph, 1).await["result"]["links"], json!([]));
    let subscription = request(&mut graph, 2, "graph_settings_watch", None).await;
    assert_eq!(
        subscription["result"]["state"],
        json!({"kind":"current","revision":0})
    );

    let (mut terminal, _) = connected(&fixture).await;
    let target = json!({"pane_id":fixture.pane,"run_id":fixture.run});
    assert_eq!(
        request(&mut terminal, 1, "pane_subscribe", Some(target.clone())).await["result"]["subscribed"],
        true
    );
    let display = terminal_commit(&mut terminal).await;
    acknowledge(&mut terminal, &display).await;
    let (saving, release) = fixture.server.shared.files.pause_next_graph_save(false);
    child_reporter.send(agent("lineage_first")).await;
    timeout(WAIT, saving).await.unwrap().unwrap();
    assert!(
        timeout(Duration::from_millis(150), async {
            loop {
                let packet = receive(&mut graph).await;
                assert_ne!(packet["event"], "graph_settings_changed");
            }
        })
        .await
        .is_err()
    );
    type_while_arranging(&mut terminal, 2, &target, b"lineage ordinary input\n").await;
    release.send(()).unwrap();
    loop {
        let packet = receive(&mut graph).await;
        if packet["event"] == "graph_settings_changed" {
            assert_eq!(
                packet["subscription_id"],
                subscription["result"]["subscription_id"]
            );
            assert_eq!(packet["state"], json!({"kind":"current","revision":1}));
            break;
        }
    }
    let settings = get(&mut graph, 3).await;
    let rows = settings["result"]["links"].as_array().unwrap();
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[0]["rule"], json!({"kind":"supervise"}));
    assert_eq!(
        rows[1]["rule"],
        json!({"kind":"approval","mode":"notify","output_lines":40})
    );
    for row in rows {
        assert_eq!(row["limit"], 10);
        assert_eq!(row["from"], json!(child.pane_id));
        assert_eq!(row["to"], json!(fixture.pane));
    }

    let removals = rows
        .iter()
        .map(|row| json!({"op":"remove","id":row["id"]}))
        .collect();
    send(&mut graph, edit(4, 1, removals)).await;
    assert_eq!(reply(&mut graph, 4).await["result"]["revision"], 2);
    child_reporter.send(agent("lineage_replacement")).await;
    let settings = get(&mut graph, 5).await;
    assert_eq!(settings["result"]["revision"], 2);
    assert_eq!(settings["result"]["links"], json!([]));
    drop((graph, terminal));
    fixture.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn auto_lineage_does_not_bind_a_child_to_a_replacement_parent_run() {
    use crate::runtime::panes::Operation as PaneOperation;

    let fixture = AgentHttpFixture::new().await;
    let (mut graph, connection) = connected(&fixture).await;
    let child = split(&fixture).await;
    let child_reporter = prompt_reporter(&fixture, child.pane_id, child.run_id).await;
    let secret = fixture.secret();
    let shared = &fixture.server.shared;
    let grant = shared
        .clients
        .connection(&shared.auth, secret.clone(), connection)
        .unwrap();
    shared
        .panes
        .call(
            secret.clone(),
            PaneOperation::Stop(fixture.pane, fixture.run, grant),
        )
        .await
        .unwrap();
    shared
        .panes
        .call(secret, PaneOperation::Start(fixture.pane))
        .await
        .unwrap();
    child_reporter.send(agent("lineage_stale")).await;
    let settings = get(&mut graph, 1).await;
    assert_eq!(settings["result"]["revision"], 0);
    assert_eq!(settings["result"]["links"], json!([]));
    drop(graph);
    fixture.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn auto_lineage_requires_both_runs_at_actual_replacement() {
    use crate::runtime::panes::Operation as PaneOperation;

    for stop_parent in [true, false] {
        let fixture = AgentHttpFixture::new().await;
        let (mut graph, connection) = connected(&fixture).await;
        let child = split(&fixture).await;
        let reporter = prompt_reporter(&fixture, child.pane_id, child.run_id).await;
        assert_eq!(get(&mut graph, 1).await["result"]["revision"], 0);
        let shared = &fixture.server.shared;
        let secret = fixture.secret();
        let grant = shared
            .clients
            .connection(&shared.auth, secret.clone(), connection)
            .unwrap();
        let (saving, release) = shared.files.pause_next_graph_save(false);
        reporter.send(agent("lineage_commit_gate")).await;
        timeout(WAIT, saving).await.unwrap().unwrap();
        let (pane, run) = if stop_parent {
            (fixture.pane, fixture.run)
        } else {
            (child.pane_id, child.run_id)
        };
        shared
            .panes
            .call(secret, PaneOperation::Stop(pane, run, grant))
            .await
            .unwrap();
        release.send(()).unwrap();
        let settings = get(&mut graph, 2).await;
        assert_eq!(
            settings["result"]["revision"], 0,
            "stop parent: {stop_parent}"
        );
        assert_eq!(settings["result"]["links"], json!([]));
        assert!(!fixture.config.state_dir.join("graph-links.json").exists());
        drop(graph);
        fixture.finish().await;
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn auto_lineage_reloads_an_unknown_save_without_replaying_it() {
    let fixture = AgentHttpFixture::new().await;
    let (mut graph, _) = connected(&fixture).await;
    let child = split(&fixture).await;
    let reporter = prompt_reporter(&fixture, child.pane_id, child.run_id).await;
    assert_eq!(get(&mut graph, 1).await["result"]["revision"], 0);
    let subscribed = request(&mut graph, 2, "graph_settings_watch", None).await;
    assert_eq!(subscribed["result"]["state"]["revision"], 0);
    fixture.server.shared.files.reject_next_graph_save(true);
    reporter.send(agent("lineage_uncertain")).await;
    loop {
        let packet = receive(&mut graph).await;
        if packet["event"] == "graph_settings_changed" {
            assert_eq!(
                packet["subscription_id"],
                subscribed["result"]["subscription_id"]
            );
            assert_eq!(packet["state"], json!({"kind":"readback_required"}));
            break;
        }
    }
    let known = get(&mut graph, 3).await;
    assert_eq!(known["result"]["revision"], 1);
    assert_eq!(known["result"]["links"].as_array().unwrap().len(), 2);
    reporter.send(agent("lineage_after_uncertain")).await;
    assert_eq!(get(&mut graph, 4).await["result"], known["result"]);
    drop(graph);
    fixture.finish().await;
}
