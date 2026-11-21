use super::{Fixture, Role, id};
use crate::runtime::{
    agents,
    bridge::dispatch,
    http,
    pane_invocation::test_reporter::prompt_reporter,
    transport,
    work_transfer::{Failure, Owner, START_TIME},
};
use futures_util::StreamExt;
use serde_json::{Value, json};
use sodashitsu_agent_usage::Sources;
use sodashitsu_persist::Kind;
use sodashitsu_protocol::{
    agent_report::{Engine, Event, SessionId, Source},
    agent_transfer::Start,
};
use std::{fs, sync::Arc, time::Duration};
use tokio::{
    net::UnixStream,
    sync::Notify,
    time::{Instant, timeout},
};
use tokio_tungstenite::tungstenite::client::IntoClientRequest;
use uuid::Uuid;

const WAIT: Duration = Duration::from_secs(4);
const SESSION: &str = "11111111-1111-4111-8111-111111111111";

#[tokio::test]
async fn agent_transfer_reclaims_idle_and_cancels_physical_io_when_only_b_attachment_ends() {
    let fixture = Fixture::new().await;
    let f = &fixture.f;
    let shared = fixture.shared();
    let peer = fixture.peer().await;
    let link = id();
    let realm = fixture
        .realms
        .open(&peer.proof, link, Role::TerminalClient)
        .unwrap();
    let actor = fixture.realms.actor(link, realm.realm_id).unwrap();
    let secret = actor.secret().unwrap();

    let (server, client) = UnixStream::pair().unwrap();
    let view = dispatch::view(&shared, actor.clone());
    let router = http::router(view.clone());
    let server = tokio::spawn(transport::serve(server, view, router, true));
    let mut upgrade = format!("ws://{}/api/v1/ws", f.server.address())
        .into_client_request()
        .unwrap();
    upgrade
        .headers_mut()
        .insert("sec-websocket-protocol", "soda.v1".parse().unwrap());
    let (mut socket, response) = tokio_tungstenite::client_async(upgrade, client)
        .await
        .unwrap();
    assert_eq!(response.status(), 101);
    let first = timeout(WAIT, socket.next())
        .await
        .unwrap()
        .unwrap()
        .unwrap();
    let welcome: Value = serde_json::from_str(first.to_text().unwrap()).unwrap();
    let connection = welcome["connection_id"].as_str().unwrap().to_owned();
    let grant = shared
        .clients
        .connection(
            &shared.auth,
            secret.clone(),
            Uuid::parse_str(&connection).unwrap(),
        )
        .unwrap();
    let owner = Owner::new(grant, Some(actor.downgrade()));

    let directory = f.root.join(".claude/projects/transfer");
    fs::create_dir_all(&directory).unwrap();
    let content = json!({"sessionId":SESSION,"message":{"role":"user","content":"Only B"}});
    fs::write(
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
    let caller = shared.agents.caller(secret.clone()).unwrap();
    let target = sodashitsu_agent_observation::Request::new(f.workspace, f.pane, f.run).unwrap();
    let target = shared.agents.bind(caller, target).unwrap();
    let scope = shared
        .panes
        .conversation_scope(target, Some(&actor))
        .await
        .unwrap();
    let params = json!({
        "workspace_id":f.workspace,"pane_id":f.pane,"run_id":f.run,"kind":"claude","session_id":SESSION,
    });
    let sources = Arc::new(Sources::new(Some(f.root.clone()), None, None));
    let broker = &shared.work_transfer;
    let deadline = Instant::now() + START_TIME;
    let idle = broker
        .prepare(
            &owner,
            &scope,
            Start::parse(params.clone()).unwrap(),
            sources.clone(),
            deadline,
        )
        .await
        .unwrap();
    let expiry = scope
        .publish_report(owner.connection(), owner.attachment(), || {
            Ok(broker.register(owner.id(), &idle, deadline, || Ok(())))
        })
        .unwrap()
        .unwrap();
    broker.watch(&owner, expiry);
    drop(idle);
    assert_eq!(broker.available_for_test(), 3);

    let opened = Arc::new(Notify::new());
    let cancelled = Arc::new(Notify::new());
    let (release, held) = std::sync::mpsc::channel();
    sources.after_conversation_open_for_test({
        let opened = opened.clone();
        let cancelled = cancelled.clone();
        move |context| {
            opened.notify_one();
            assert_eq!(
                context.wait(Duration::from_secs(20)).unwrap_err().kind,
                Kind::Cancelled
            );
            cancelled.notify_one();
            let _ = held.recv_timeout(WAIT);
        }
    });
    let pending = tokio::spawn({
        let broker = broker.clone();
        let owner = owner.clone();
        async move {
            broker
                .prepare(
                    &owner,
                    &scope,
                    Start::parse(params).unwrap(),
                    sources,
                    Instant::now() + START_TIME,
                )
                .await
        }
    });
    timeout(WAIT, opened.notified()).await.unwrap();
    assert_eq!(broker.available_for_test(), 2);
    peer.lifetime.close();
    assert!(!peer.proof.current());
    assert!(shared.clients.is_live_connection(&connection));
    assert!(shared.auth.verify_session(Some(&secret)));
    timeout(WAIT, cancelled.notified()).await.unwrap();
    timeout(WAIT, async {
        while broker.available_for_test() != 3 {
            tokio::task::yield_now().await;
        }
    })
    .await
    .unwrap();
    assert!(
        !pending.is_finished(),
        "active I/O keeps the fourth slot unreturned"
    );
    release.send(()).unwrap();
    assert_eq!(
        pending.await.unwrap().err(),
        Some(Failure::Agent(agents::Failure::Unauthorized))
    );
    assert_eq!(broker.available_for_test(), 4);
    assert!(shared.clients.is_live_connection(&connection));
    drop(socket);
    timeout(WAIT, server).await.unwrap().unwrap();
    fixture.realms.close(link, realm.realm_id).unwrap();
    fixture.finish().await;
}
