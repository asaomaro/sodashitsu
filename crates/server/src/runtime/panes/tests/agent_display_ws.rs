use super::{pane_question_ws::Socket, *};
use uuid::Uuid;

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn display_watch_has_current_scope_and_rejects_unconfirmed_seen() {
    let f = AgentHttpFixture::new().await;
    let mut socket = Socket::open(&f, &f.cookie).await;
    let subscription = Uuid::new_v4();
    let pane = json!({"workspace_id":f.workspace,"pane_id":f.pane,"run_id":f.run});
    let reply = socket
        .call(
            "agent_display_watch",
            Some(json!({"subscription_id":subscription,"panes":[pane]})),
        )
        .await;
    assert_eq!(reply["result"]["subscription_id"], json!(subscription));
    assert_eq!(reply["result"]["rows"].as_array().unwrap().len(), 1);
    assert_eq!(reply["result"]["rows"][0]["pane_id"], json!(f.pane));
    let mut seen = pane.clone();
    seen["instance_id"] = json!(Uuid::new_v4());
    seen["completion_seq"] = json!(1);
    assert!(socket.call("agent_display_seen", Some(seen)).await["error"].is_object());
    let mut stale = pane;
    stale["run_id"] = json!(Uuid::new_v4());
    assert!(
        socket
            .call(
                "agent_display_watch",
                Some(json!({"subscription_id":Uuid::new_v4(),"panes":[stale]}))
            )
            .await["error"]
            .is_object()
    );
    let stopped = socket
        .call(
            "agent_display_watch",
            Some(json!({"subscription_id":subscription,"panes":[]})),
        )
        .await;
    assert_eq!(stopped["result"]["rows"], json!([]));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn fork_name_reservations_choose_available_names_and_release() {
    use sodashitsu_protocol::{agent_kind::AgentKind, agent_names::AgentName, agent_start::Target};
    use std::time::{Duration, Instant};
    let f = AgentHttpFixture::new().await;
    let caller = f.server.shared.agents.caller(f.secret()).unwrap();
    let names = &f.server.shared.agents.names;
    let source = AgentName::parse("navigator");
    let target = |n| {
        Target::new(
            Uuid::from_u128(1000 + n),
            Uuid::from_u128(2000 + n),
            Uuid::from_u128(3000 + n),
        )
        .unwrap()
    };
    let deadline = Instant::now() + Duration::from_secs(30);
    let first = Uuid::from_u128(11);
    let second = Uuid::from_u128(12);
    assert_eq!(
        names
            .reserve_fork_start(
                first,
                target(1),
                AgentKind::Claude,
                source,
                f.pane,
                caller.clone(),
                deadline
            )
            .unwrap()
            .as_str(),
        "navigator-fork"
    );
    assert_eq!(
        names
            .reserve_fork_start(
                second,
                target(2),
                AgentKind::Claude,
                source,
                f.pane,
                caller.clone(),
                deadline
            )
            .unwrap()
            .as_str(),
        "navigator-fork-2"
    );
    names.close_start(first);
    let third = Uuid::from_u128(13);
    assert_eq!(
        names
            .reserve_fork_start(
                third,
                target(3),
                AgentKind::Claude,
                source,
                f.pane,
                caller.clone(),
                deadline
            )
            .unwrap()
            .as_str(),
        "navigator-fork"
    );
    names.close_start(second);
    names.close_start(third);
    let mut held = Vec::new();
    for n in 0..sodashitsu_domain::MAX_PANES {
        let operation = Uuid::from_u128(10_000 + n as u128);
        names
            .reserve_fork_start(
                operation,
                target(100 + n as u128),
                AgentKind::Claude,
                source,
                f.pane,
                caller.clone(),
                deadline,
            )
            .unwrap();
        held.push(operation);
    }
    assert!(matches!(
        names.reserve_fork_start(
            Uuid::from_u128(50_000),
            target(500),
            AgentKind::Claude,
            source,
            f.pane,
            caller,
            deadline
        ),
        Err(sodashitsu_protocol::graph_pane::NameReason::Capacity)
    ));
    for operation in held {
        names.close_start(operation);
    }
    f.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn display_watch_accepts_multi_pane_scope_up_to_limit_and_rejects_oversized() {
    let f = AgentHttpFixture::new().await;
    let mut socket = Socket::open(&f, &f.cookie).await;
    // 9 panes (~1.5 KiB > 1024B default) and 64 panes (MAX_PANES, ~9.9 KiB <= WATCH_REQUEST_BYTES)
    // must reach the handler without a 1008 frame-size disconnect.
    for count in [9usize, sodashitsu_protocol::graph::MAX_PANES] {
        let mut panes = vec![json!({"workspace_id":f.workspace,"pane_id":f.pane,"run_id":f.run})];
        for _ in 1..count {
            panes.push(json!({
                "workspace_id": f.workspace,
                "pane_id": Uuid::new_v4(),
                "run_id": Uuid::new_v4()
            }));
        }
        let reply = socket
            .call(
                "agent_display_watch",
                Some(json!({"subscription_id": Uuid::new_v4(), "panes": panes})),
            )
            .await;
        assert!(
            reply["result"].is_object() || reply["error"].is_object(),
            "expected JSON RPC reply for {count} panes, got {reply}"
        );
    }
    // Connection remains alive after 9-pane and 64-pane requests.
    let alive = socket
        .call(
            "agent_display_watch",
            Some(json!({"subscription_id": Uuid::new_v4(), "panes": []})),
        )
        .await;
    assert_eq!(alive["result"]["rows"], json!([]));

    // Oversized payload (> 16 KiB) must still be closed with 1008 without a JSON reply.
    let oversized: Vec<_> = (0..120)
        .map(|_| json!({"workspace_id": f.workspace, "pane_id": Uuid::new_v4(), "run_id": Uuid::new_v4()}))
        .collect();
    let id = socket
        .send_call(
            "agent_display_watch",
            Some(json!({"subscription_id": Uuid::new_v4(), "panes": oversized})),
        )
        .await;
    socket.closed_without_reply(id).await;
    f.finish().await;
}
