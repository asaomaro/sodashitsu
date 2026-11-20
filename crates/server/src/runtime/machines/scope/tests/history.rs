use super::{
    pane_questions::{browser, close_without_reply, reply, request, send},
    *,
};
use serde_json::json;
use sodashitsu_agent_usage::Sources;

#[tokio::test]
async fn history_a_checks_the_selected_epoch_when_a_b_list_is_already_ready() {
    let a = AgentHttpFixture::new().await;
    let b = AgentHttpFixture::new().await;
    let records = b.root.join(".claude/projects/fixture");
    std::fs::create_dir_all(&records).unwrap();
    std::fs::write(
        records.join("history.jsonl"),
        b"{\"message\":{\"role\":\"user\",\"content\":\"Only the B catalogue\"}}\n",
    )
    .unwrap();
    b.server
        .shared
        .agent_usage
        .fixture_sources(Sources::new(Some(b.root.clone()), None, None));
    let caller = caller(&a);
    let (link, mut wire) = attach(&b).await;
    let service = a.server.shared.machines.get().unwrap();
    let epoch = Epoch::new(id()).unwrap();
    let scope = service
        .scopes
        .open(&caller, &epoch, link.clone())
        .await
        .unwrap();
    let mut terminal = browser(&a, &scope).await;
    send(&mut terminal, request(1, "agent_sessions", json!({}))).await;
    let b_list = reply(&mut terminal, 1).await;
    assert_eq!(
        b_list["result"]["sessions"][0]["title"],
        "Only the B catalogue"
    );

    service
        .relay
        .after_next_browser_check(move || epoch.invalidate());
    send(&mut terminal, request(2, "agent_sessions", json!({}))).await;
    close_without_reply(&mut terminal).await;
    assert!(scope.check(&caller).is_err());

    let fresh = service
        .scopes
        .open(&caller, &Epoch::new(id()).unwrap(), link.clone())
        .await
        .unwrap();
    let mut current = browser(&a, &fresh).await;
    send(&mut current, request(3, "agent_sessions", json!({}))).await;
    let fresh_list = reply(&mut current, 3).await;
    assert_eq!(
        fresh_list["result"]["sessions"],
        b_list["result"]["sessions"]
    );
    drop(current);
    a.finish().await;
    link.stop();
    assert!(wire.wait().await.complete);
    b.finish().await;
}
