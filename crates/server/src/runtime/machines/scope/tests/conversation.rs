use super::{
    pane_questions::{browser, close_without_reply, event, protocol, reply, request, send},
    *,
};
use crate::runtime::pane_invocation::test_reporter::prompt_reporter;
use serde_json::{Value, json};
use sodashitsu_agent_usage::Sources;
use sodashitsu_persist::Kind;
use sodashitsu_protocol::agent_report::{Engine, Event, SessionId, Source};
use tokio::sync::Notify;

const METHOD: &str = "agent_conversation";
const SESSION: &str = "isolated-machine-conversation";
const WAIT: Duration = Duration::from_secs(4);

async fn record(f: &AgentHttpFixture, text: &str) -> (Sources, Value) {
    let home = f.root.join("conversation-fixture");
    let directory = home.join(".claude/projects/private");
    std::fs::create_dir_all(&directory).unwrap();
    let content = json!({"sessionId":SESSION,"message":{"role":"user","content":text}});
    std::fs::write(
        directory.join(format!("{SESSION}.jsonl")),
        format!("{content}\n"),
    )
    .unwrap();
    prompt_reporter(f, f.pane, f.run)
        .await
        .send(Event::Start {
            engine: Engine::Claude,
            session: SessionId::parse(SESSION).unwrap(),
            source: Source::Startup,
        })
        .await;
    (
        Sources::new(Some(home), None, None),
        json!({
            "workspace_id":f.workspace,"pane_id":f.pane,"run_id":f.run,"kind":"claude","session_id":SESSION,
        }),
    )
}

#[tokio::test]
async fn scoped_agent_conversation_retires_old_ssh_and_holds_the_current_b_record() {
    let a = AgentHttpFixture::new().await;
    let b = AgentHttpFixture::new().await;
    let (a_records, a_target) = record(&a, "Only this record at A").await;
    let (b_records, b_target) = record(&b, "Only this record at B").await;
    a.server.shared.agent_usage.fixture_sources(a_records);
    let opened = Arc::new(Notify::new());
    let cancelled = Arc::new(Notify::new());
    let grant = caller(&a);
    let (link, mut wire) = attach(&b).await;
    let service = a.server.shared.machines.get().unwrap();
    let epoch = Epoch::new(id()).unwrap();
    let scope = service
        .scopes
        .open(&grant, &epoch, link.clone())
        .await
        .unwrap();
    let mut scoped = browser(&a, &scope).await;
    let mut upgrade = protocol(
        format!("ws://{}/api/v1/ws", a.server.address())
            .into_client_request()
            .unwrap(),
    );
    for (name, value) in [("cookie", a.cookie.as_str()), ("origin", &a.server.url())] {
        upgrade.headers_mut().insert(name, value.parse().unwrap());
    }
    let (mut local, _) = tokio_tungstenite::connect_async(upgrade).await.unwrap();
    assert_eq!(event(&mut local).await["event"], "welcome");
    send(&mut local, request(1, METHOD, b_target.clone())).await;
    let denied = reply(&mut local, 1).await;
    assert_eq!(denied["error"]["code"], "agent_not_found");
    assert!(denied.get("result").is_none());
    send(&mut local, request(2, METHOD, a_target)).await;
    assert_eq!(
        reply(&mut local, 2).await["result"]["messages"][0]["text"],
        "Only this record at A"
    );

    b_records.after_conversation_open_for_test({
        let opened = opened.clone();
        let cancelled = cancelled.clone();
        move |context| {
            opened.notify_one();
            assert_eq!(
                context.wait(Duration::from_secs(8)).unwrap_err().kind,
                Kind::Cancelled
            );
            cancelled.notify_one();
        }
    });
    b.server.shared.agent_usage.fixture_sources(b_records);
    send(&mut scoped, request(3, METHOD, b_target.clone())).await;
    tokio::time::timeout(WAIT, opened.notified()).await.unwrap();
    epoch.invalidate();
    tokio::time::timeout(Duration::from_secs(2), async {
        close_without_reply(&mut scoped).await;
        cancelled.notified().await;
    })
    .await
    .unwrap();
    assert!(scope.check(&grant).is_err());
    tokio::time::timeout(WAIT, b.server.shared.agent_usage.wait_for_read_capacity())
        .await
        .unwrap();

    let fresh_epoch = Epoch::new(id()).unwrap();
    let fresh_scope = service
        .scopes
        .open(&grant, &fresh_epoch, link.clone())
        .await
        .unwrap();
    let mut current = browser(&a, &fresh_scope).await;
    send(&mut current, request(4, METHOD, b_target.clone())).await;
    let current_page = reply(&mut current, 4).await;
    assert_eq!(current_page["result"]["session_id"], SESSION);
    assert_eq!(
        current_page["result"]["messages"][0]["text"],
        "Only this record at B"
    );

    service
        .relay
        .after_next_browser_check(move || fresh_epoch.invalidate());
    send(&mut current, request(5, METHOD, b_target)).await;
    close_without_reply(&mut current).await;
    assert!(fresh_scope.check(&grant).is_err());
    drop(local);
    a.finish().await;
    link.stop();
    assert!(wire.wait().await.complete);
    b.finish().await;
}
