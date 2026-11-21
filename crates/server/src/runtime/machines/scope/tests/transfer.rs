use super::{
    pane_questions::{browser, close_without_reply, reply, request, send},
    *,
};
use crate::runtime::pane_invocation::test_reporter::prompt_reporter;
use base64::{Engine as _, engine::general_purpose::STANDARD};
use serde_json::json;
use sodashitsu_agent_usage::Sources;
use sodashitsu_protocol::agent_report::{Engine, Event, SessionId, Source};

const SESSION: &str = "11111111-1111-4111-8111-111111111111";

#[tokio::test]
async fn agent_transfer_a_checks_the_selected_epoch_with_an_already_prepared_b_chunk() {
    let a = AgentHttpFixture::new().await;
    let b = AgentHttpFixture::new().await;
    let dir = b.root.join(".claude/projects/fixture");
    std::fs::create_dir_all(&dir).unwrap();
    let content =
        json!({"sessionId":SESSION,"message":{"role":"user","content":"Only B sends this"}});
    let expected = format!("{content}\n");
    std::fs::write(dir.join(format!("{SESSION}.jsonl")), &expected).unwrap();
    b.server
        .shared
        .agent_usage
        .fixture_sources(Sources::new(Some(b.root.clone()), None, None));
    prompt_reporter(&b, b.pane, b.run)
        .await
        .send(Event::Start {
            engine: Engine::Claude,
            session: SessionId::parse(SESSION).unwrap(),
            source: Source::Startup,
        })
        .await;
    let target = json!({
        "workspace_id":b.workspace,"pane_id":b.pane,"run_id":b.run,"kind":"claude","session_id":SESSION,
    });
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

    send(
        &mut terminal,
        request(1, "work_export_start", target.clone()),
    )
    .await;
    let opened = reply(&mut terminal, 1).await;
    let old = opened["result"]["id"].as_str().unwrap();
    send(
        &mut terminal,
        request(2, "work_export_read", json!({"id":old,"offset":0})),
    )
    .await;
    let block = reply(&mut terminal, 2).await;
    assert_eq!(
        STANDARD
            .decode(block["result"]["data"].as_str().unwrap())
            .unwrap(),
        expected.as_bytes()
    );

    service
        .relay
        .after_next_browser_check(move || epoch.invalidate());
    send(
        &mut terminal,
        request(3, "work_export_read", json!({"id":old,"offset":0})),
    )
    .await;
    close_without_reply(&mut terminal).await;
    assert!(scope.check(&caller).is_err());

    let fresh = service
        .scopes
        .open(&caller, &Epoch::new(id()).unwrap(), link.clone())
        .await
        .unwrap();
    let mut current = browser(&a, &fresh).await;
    send(
        &mut current,
        request(4, "work_export_read", json!({"id":old,"offset":0})),
    )
    .await;
    let denied = reply(&mut current, 4).await;
    assert_eq!(denied["error"], json!({"code":"agent_not_found"}));
    assert!(denied.get("result").is_none());
    send(&mut current, request(5, "work_export_start", target)).await;
    let opened = reply(&mut current, 5).await;
    let latest = opened["result"]["id"].as_str().unwrap();
    assert_ne!(latest, old);
    send(
        &mut current,
        request(6, "work_export_read", json!({"id":latest,"offset":0})),
    )
    .await;
    let block = reply(&mut current, 6).await;
    assert_eq!(
        STANDARD
            .decode(block["result"]["data"].as_str().unwrap())
            .unwrap(),
        expected.as_bytes()
    );

    drop(current);
    a.finish().await;
    link.stop();
    assert!(wire.wait().await.complete);
    b.finish().await;
}
