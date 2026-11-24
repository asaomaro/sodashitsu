use super::arrangement_tests::type_while_arranging;
use super::*;

const WATCH: &str = "graph_settings_watch";
const UNWATCH: &str = "graph_settings_unwatch";
const CHANGED: &str = "graph_settings_changed";

fn current(revision: u64) -> Value {
    json!({"kind":"current","revision":revision})
}

async fn registered(socket: &mut Socket, inquiry: u32, state: Value) -> Value {
    loop {
        let packet = receive(socket).await;
        assert_ne!(packet["event"], CHANGED, "{packet}");
        if packet["id"] == inquiry {
            assert_eq!(packet["result"]["state"], state, "{packet}");
            let id = &packet["result"]["subscription_id"];
            assert!(
                id.as_str().is_some_and(|id| Uuid::parse_str(id).is_ok()),
                "{packet}"
            );
            return id.clone();
        }
    }
}

async fn changed(socket: &mut Socket, subscription: &Value, state: Value) {
    loop {
        let packet = receive(socket).await;
        if packet["event"] == CHANGED {
            assert_eq!(
                packet,
                json!({
                    "event": CHANGED,
                    "subscription_id": subscription,
                    "state": state,
                })
            );
            return;
        }
    }
}

async fn quiet(socket: &mut Socket) {
    assert!(
        timeout(Duration::from_millis(150), async {
            loop {
                let packet = receive(socket).await;
                assert_ne!(packet["event"], CHANGED, "unexpected revision {packet}");
            }
        })
        .await
        .is_err()
    );
}

async fn set_pause(socket: &mut Socket, id: u32, base: u64, paused: bool) -> Value {
    send(
        socket,
        edit(id, base, vec![json!({"op":"pause_all","paused":paused})]),
    )
    .await;
    reply(socket, id).await
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn graph_revision_watch_ack_precedes_and_coalesces_confirmed_commits() {
    let fixture = AgentHttpFixture::new().await;
    let (mut writer, _) = connected(&fixture).await;
    let (mut reader, lease) = connected(&fixture).await;
    assert_eq!(get(&mut writer, 1).await["result"]["revision"], 0);
    let output = &fixture.server.shared.ws_output_test;
    let (blocked, release) = output.pause_for(lease);
    send(&mut reader, json!({"id":1,"method":WATCH})).await;
    timeout(WAIT, blocked).await.unwrap().unwrap();
    assert_eq!(
        set_pause(&mut writer, 2, 0, true).await["result"]["revision"],
        1
    );
    assert_eq!(
        set_pause(&mut writer, 3, 1, false).await["result"]["revision"],
        2
    );
    release.send(()).unwrap();
    let id = registered(&mut reader, 1, current(0)).await;
    changed(&mut reader, &id, current(2)).await;

    let (blocked, release) = output.pause_for(lease);
    assert_eq!(
        set_pause(&mut writer, 4, 2, true).await["result"]["revision"],
        3
    );
    timeout(WAIT, blocked).await.unwrap().unwrap();
    assert_eq!(
        set_pause(&mut writer, 5, 3, false).await["result"]["revision"],
        4
    );
    release.send(()).unwrap();
    changed(&mut reader, &id, current(4)).await;
    quiet(&mut reader).await;
    assert_eq!(
        request(&mut reader, 2, WATCH, None).await["error"]["code"],
        "capacity"
    );
    assert_eq!(
        request(
            &mut reader,
            3,
            UNWATCH,
            Some(json!({"subscription_id":Uuid::new_v4()}))
        )
        .await["error"]["code"],
        "not_found",
    );
    assert_eq!(
        request(&mut reader, 4, UNWATCH, Some(json!({"subscription_id":id}))).await["result"]["completed"],
        true,
    );
    assert_eq!(
        set_pause(&mut writer, 6, 4, true).await["result"]["revision"],
        5
    );
    quiet(&mut reader).await;
    send(&mut reader, json!({"id":5,"method":WATCH})).await;
    assert_ne!(registered(&mut reader, 5, current(5)).await, id);
    drop((reader, writer));
    fixture.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn graph_revision_watch_waits_for_save_and_reports_only_confirmed_readback() {
    let fixture = AgentHttpFixture::new().await;
    let (mut writer, _) = connected(&fixture).await;
    let (mut reader, _) = connected(&fixture).await;
    let (mut live, _) = connected(&fixture).await;
    let files = &fixture.server.shared.files;
    let live_target = json!({"pane_id":fixture.pane,"run_id":fixture.run});
    send(&mut reader, json!({"id":1,"method":WATCH})).await;
    let id = registered(&mut reader, 1, json!({"kind":"unread"})).await;
    assert_eq!(get(&mut writer, 1).await["result"]["revision"], 0);
    changed(&mut reader, &id, current(0)).await;
    assert_eq!(
        request(&mut live, 1, "pane_subscribe", Some(live_target.clone())).await["result"]["subscribed"],
        true,
    );
    let display = terminal_commit(&mut live).await;
    acknowledge(&mut live, &display).await;

    let (saving, commit) = files.pause_next_graph_save(false);
    send(&mut writer, edit(2, 0, global_pause())).await;
    timeout(WAIT, saving).await.unwrap().unwrap();
    quiet(&mut reader).await;
    type_while_arranging(&mut live, 2, &live_target, b"revision watch live input\n").await;
    commit.send(()).unwrap();
    assert_eq!(reply(&mut writer, 2).await["result"]["revision"], 1);
    changed(&mut reader, &id, current(1)).await;

    files.reject_next_graph_save(false);
    assert_eq!(
        set_pause(&mut writer, 3, 1, false).await["error"]["code"],
        "unavailable"
    );
    assert_eq!(get(&mut writer, 4).await["result"]["revision"], 1);
    quiet(&mut reader).await;

    files.reject_next_graph_save(true);
    assert_eq!(
        set_pause(&mut writer, 5, 1, false).await["error"]["code"],
        "outcome_unknown"
    );
    changed(&mut reader, &id, json!({"kind":"readback_required"})).await;
    let (mut additional, _) = connected(&fixture).await;
    send(&mut additional, json!({"id":1,"method":WATCH})).await;
    let additional_id = registered(&mut additional, 1, json!({"kind":"readback_required"})).await;
    assert_eq!(get(&mut writer, 6).await["result"]["revision"], 2);
    changed(&mut reader, &id, current(2)).await;
    changed(&mut additional, &additional_id, current(2)).await;
    assert_eq!(get(&mut writer, 7).await["result"]["revision"], 2);
    quiet(&mut reader).await;
    drop((reader, writer, live, additional));
    fixture.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn graph_revision_watch_rejects_events_held_across_connection_revocation() {
    let fixture = AgentHttpFixture::new().await;
    let (mut writer, _) = connected(&fixture).await;
    let (mut old, lease) = connected(&fixture).await;
    assert_eq!(get(&mut writer, 1).await["result"]["revision"], 0);
    send(&mut old, json!({"id":1,"method":WATCH})).await;
    let old_id = registered(&mut old, 1, current(0)).await;
    let shared = &fixture.server.shared;
    let (blocked, release) = shared.ws_output_test.pause_for(lease);
    assert_eq!(
        set_pause(&mut writer, 2, 0, true).await["result"]["revision"],
        1
    );
    timeout(WAIT, blocked).await.unwrap().unwrap();
    shared.clients.cancel_connection_for_test(lease);
    release.send(()).unwrap();
    timeout(WAIT, async {
        while let Some(Ok(frame)) = old.next().await {
            if frame.is_close() {
                break;
            }
            if let Message::Text(frame) = frame {
                let packet: Value = serde_json::from_str(&frame).unwrap();
                assert_ne!(packet["event"], CHANGED, "{packet}");
            }
        }
    })
    .await
    .unwrap();
    let (mut replacement, _) = connected(&fixture).await;
    send(&mut replacement, json!({"id":1,"method":WATCH})).await;
    let new_id = registered(&mut replacement, 1, current(1)).await;
    assert_ne!(new_id, old_id);
    assert_eq!(
        set_pause(&mut writer, 3, 1, false).await["result"]["revision"],
        2
    );
    changed(&mut replacement, &new_id, current(2)).await;
    drop((writer, old, replacement));
    fixture.finish().await;
}
