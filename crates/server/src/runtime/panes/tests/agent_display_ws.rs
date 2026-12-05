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
