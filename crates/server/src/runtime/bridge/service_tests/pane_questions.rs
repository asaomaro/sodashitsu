use super::{Fixture, id};
use crate::runtime::{
    Error, bridge::stream::MuxStream, http::AgentHttpFixture,
    pane_invocation::test_reporter::prompt_reporter, questions::ScreenKind,
};
use futures_util::{SinkExt, StreamExt};
use serde_json::{Value, json};
use sodashitsu_machines::control::{ChannelKind, Control, Role};
use sodashitsu_protocol::{
    pane_invocation::{Capability, Operation, Request},
    pane_question::{Form, Open, RESULT_LINE_BYTES},
};
use std::time::Duration;
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::UnixStream,
    time::timeout,
};
use tokio_tungstenite::{
    WebSocketStream,
    tungstenite::{Message, client::IntoClientRequest},
};

const WAIT: Duration = Duration::from_secs(3);

async fn ask(fixture: &AgentHttpFixture) -> UnixStream {
    let scope = prompt_reporter(fixture, fixture.pane, fixture.run).await;
    let header = Request {
        target: scope.target,
        capability: Capability::new(*scope.capability.bytes()),
        operation: Operation::Ask,
    };
    let form = Form::parse(
        br#"{"title":"From the bridge pane","questions":[{"id":"confirm","label":"Answer","type":"text","required":true}]}"#,
    ).unwrap();
    let open = Open::new(10_000, form).unwrap().encode().unwrap();
    let mut socket = UnixStream::connect_addr(&scope.socket).await.unwrap();
    socket.write_all(&header.encode()).await.unwrap();
    socket.write_all(&open).await.unwrap();
    socket
}

async fn result(socket: UnixStream) -> Value {
    let mut line = Vec::new();
    timeout(
        WAIT,
        socket
            .take(RESULT_LINE_BYTES as u64 + 1)
            .read_to_end(&mut line),
    )
    .await
    .unwrap()
    .unwrap();
    serde_json::from_slice(&line).unwrap()
}

async fn receive(socket: &mut WebSocketStream<MuxStream>) -> Value {
    let frame = timeout(WAIT, socket.next())
        .await
        .unwrap()
        .unwrap()
        .unwrap();
    serde_json::from_str(frame.to_text().unwrap()).unwrap()
}

async fn rpc(
    socket: &mut WebSocketStream<MuxStream>,
    id: u32,
    method: &str,
    params: Option<Value>,
) -> Value {
    let mut request = json!({"id": id, "method": method});
    if let Some(params) = params {
        request["params"] = params;
    }
    socket
        .send(Message::Text(request.to_string().into()))
        .await
        .unwrap();
    timeout(WAIT, async {
        loop {
            let reply = receive(socket).await;
            if reply["id"] == id {
                return reply;
            }
        }
    })
    .await
    .unwrap()
}

#[tokio::test]
async fn actual_terminal_client_bridge_answers_the_live_pty_through_the_normal_question_ws() {
    let fixture = Fixture::new().await;
    let mut connection = fixture.connection().await;
    let summary = connection.realm(Role::Summary).await;
    assert!(
        connection
            .try_open(summary.realm_id, ChannelKind::Ws)
            .await
            .is_err()
    );
    assert_eq!(
        result(ask(&fixture.f).await).await,
        json!({"status":"unavailable","reason":"no_screen"})
    );
    let realm = connection.realm(Role::TerminalClient).await;
    let stream = connection.open(realm.realm_id, ChannelKind::Ws).await;
    let mut request = "ws://machine.invalid/api/v1/ws"
        .into_client_request()
        .unwrap();
    request
        .headers_mut()
        .insert("sec-websocket-protocol", "soda.v1".parse().unwrap());
    let (mut socket, response) = tokio_tungstenite::client_async(request, stream)
        .await
        .unwrap();
    assert_eq!(response.status(), 101);
    assert_eq!(receive(&mut socket).await["event"], "welcome");
    assert!(
        rpc(&mut socket, 100, "question_subscribe_text", None)
            .await
            .get("error")
            .is_some()
    );
    assert_eq!(
        result(ask(&fixture.f).await).await,
        json!({"status":"unavailable","reason":"no_screen"})
    );
    assert_eq!(
        rpc(&mut socket, 1, "question_subscribe", None).await["result"]["questions"],
        json!([])
    );
    let pending = ask(&fixture.f).await;
    assert_eq!(receive(&mut socket).await["event"], "questions_changed");
    let listed = rpc(&mut socket, 2, "question_list", None).await;
    let question = &listed["result"]["questions"][0];
    assert_eq!(question["origin"]["pane_id"], fixture.f.pane.to_string());
    assert_eq!(question["origin"]["run_id"], fixture.f.run.to_string());
    let question_id = question["id"].clone();
    let opened = rpc(
        &mut socket,
        3,
        "question_read",
        Some(json!({"id": question_id})),
    )
    .await;
    assert_eq!(opened["result"]["form"]["title"], "From the bridge pane");
    let mut answer = json!({"id": question_id, "run_id": id(), "action": "answer", "answers": {"confirm": "from remote screen"}});
    assert!(
        rpc(&mut socket, 4, "question_respond", Some(answer.clone()))
            .await
            .get("error")
            .is_some()
    );
    answer["run_id"] = json!(fixture.f.run);
    assert_eq!(
        rpc(&mut socket, 5, "question_respond", Some(answer.clone())).await["result"],
        json!({"accepted":true})
    );
    assert_eq!(
        result(pending).await,
        json!({"status":"answered","answers":{"confirm":"from remote screen"}})
    );
    assert!(
        rpc(&mut socket, 6, "question_respond", Some(answer))
            .await
            .get("error")
            .is_some()
    );
    let close_id = id();
    connection
        .handle
        .send_link(&Control::RealmClose {
            request_id: close_id,
            realm_id: realm.realm_id,
        })
        .unwrap();
    let event = connection.event().await;
    assert!(
        matches!(event.control, Control::RealmClosed { request_id, .. } if request_id == close_id)
    );
    event.completion.finish(Ok(()));
    assert_eq!(
        result(ask(&fixture.f).await).await,
        json!({"status":"unavailable","reason":"no_screen"})
    );
    drop(socket);
    connection.finish().await;
    fixture.finish().await;
}

#[tokio::test]
async fn physically_closed_actor_does_not_count_as_a_question_screen_before_registration_is_removed()
 {
    let fixture = Fixture::new().await;
    let peer = fixture.peer().await;
    let link = id();
    let realm = fixture
        .realms
        .open(&peer.proof, link, Role::TerminalClient)
        .unwrap();
    let actor = fixture.realms.actor(link, realm.realm_id).unwrap();
    let shared = fixture.shared();
    let remote_client = shared
        .clients
        .register(&shared.auth, actor.secret().unwrap())
        .unwrap();
    let grant = remote_client.grant(&shared.auth).unwrap();
    let ordinary_client = shared
        .clients
        .register(&shared.auth, fixture.f.secret())
        .unwrap();
    assert!(matches!(
        shared.questions.register_bridged(
            ordinary_client.grant(&shared.auth).unwrap(),
            &actor,
            ScreenKind::Full
        ),
        Err(Error::Unauthorized)
    ));
    let screen = shared
        .questions
        .register_bridged(grant.clone(), &actor, ScreenKind::Full)
        .unwrap();
    assert!(screen.list().unwrap().is_empty());
    peer.lifetime.close();
    // Normal realm cleanup may follow asynchronously. Both the synthetic
    // bridge login and its real WS entry are still present during this check.
    assert!(grant.owner_current());
    assert!(matches!(screen.list(), Err(Error::Unauthorized)));
    assert_eq!(
        result(ask(&fixture.f).await).await,
        json!({"status":"unavailable","reason":"no_screen"})
    );
    drop((screen, remote_client, ordinary_client));
    fixture.realms.close(link, realm.realm_id).unwrap();
    fixture.finish().await;
}

#[tokio::test]
async fn pane_question_socket_reports_pane_ended_to_a_reader_that_outlives_the_pty() {
    let fixture = Fixture::new().await;
    let peer = fixture.peer().await;
    let link = id();
    let realm = fixture
        .realms
        .open(&peer.proof, link, Role::TerminalClient)
        .unwrap();
    let actor = fixture.realms.actor(link, realm.realm_id).unwrap();
    let shared = fixture.shared();
    let remote = shared
        .clients
        .register(&shared.auth, actor.secret().unwrap())
        .unwrap();
    let screen = shared
        .questions
        .register_bridged(
            remote.grant(&shared.auth).unwrap(),
            &actor,
            ScreenKind::Full,
        )
        .unwrap();
    let mut changed = screen.changes();
    // The header comes from the actual PTY. This test keeps the receiving
    // Unix socket in the fixture, so the owner's signal cannot kill it.
    let pending = ask(&fixture.f).await;
    timeout(WAIT, changed.changed()).await.unwrap().unwrap();
    assert_eq!(screen.list().unwrap().len(), 1);

    let secret = fixture.f.secret();
    let local = shared
        .clients
        .register(&shared.auth, secret.clone())
        .unwrap();
    shared
        .panes
        .call(
            secret,
            crate::runtime::panes::Operation::Stop(
                fixture.f.pane,
                fixture.f.run,
                local.grant(&shared.auth).unwrap(),
            ),
        )
        .await
        .unwrap();
    assert_eq!(
        result(pending).await,
        json!({"status":"cancelled","reason":"pane_ended"})
    );
    assert!(screen.list().unwrap().is_empty());
    drop((screen, remote, local));
    fixture.realms.close(link, realm.realm_id).unwrap();
    fixture.finish().await;
}

#[tokio::test]
async fn pane_question_peer_gate_does_not_block_bridge_authentication() {
    use std::sync::mpsc;

    let fixture = Fixture::new().await;
    let peer = fixture.peer().await;
    let link = id();
    let ready = std::thread::scope(|threads| {
        let (held, observed) = mpsc::channel();
        let (released, finish) = mpsc::channel();
        let proof = &peer.proof;
        let hold = threads.spawn(move || {
            proof.with_current(|| {
                held.send(()).unwrap();
                let _ = finish.recv_timeout(WAIT);
            })
        });
        observed.recv_timeout(WAIT).unwrap();
        let (opened, ready) = mpsc::channel();
        let realms = &fixture.realms;
        threads.spawn(move || {
            let _ = opened.send(realms.open(proof, link, Role::Summary));
        });
        let result = ready.recv_timeout(Duration::from_secs(1));
        released.send(()).unwrap();
        assert!(hold.join().unwrap().is_some());
        result.expect("bridge authentication waited for the question peer gate")
    });
    fixture.realms.close(link, ready.unwrap().realm_id).unwrap();
    fixture.finish().await;
}

#[tokio::test]
async fn question_publication_retains_run_and_physical_peer_until_acceptance() {
    use crate::runtime::pane_invocation::Authenticated;
    use std::sync::mpsc;
    use tokio::time::Instant;

    let fixture = Fixture::new().await;
    let peer = fixture.peer().await;
    let link = id();
    let realm = fixture
        .realms
        .open(&peer.proof, link, Role::TerminalClient)
        .unwrap();
    let actor = fixture.realms.actor(link, realm.realm_id).unwrap();
    let shared = fixture.shared();
    let client = shared
        .clients
        .register(&shared.auth, actor.secret().unwrap())
        .unwrap();
    let screen = shared
        .questions
        .register_bridged(
            client.grant(&shared.auth).unwrap(),
            &actor,
            ScreenKind::Full,
        )
        .unwrap();
    let mut changed = screen.changes();
    let pending = ask(&fixture.f).await;
    timeout(WAIT, changed.changed()).await.unwrap().unwrap();
    let scope = prompt_reporter(&fixture.f, fixture.f.pane, fixture.f.run).await;
    let request = Request {
        target: scope.target,
        capability: Capability::new(*scope.capability.bytes()),
        operation: Operation::Ask,
    };
    let proof = shared
        .panes
        .question_author(Authenticated::for_test(request, Instant::now() + WAIT))
        .await
        .unwrap();
    let question = screen
        .with_list(|rows| {
            assert!(
                !proof.run_unlocked_for_test(),
                "question list reached transport without its pane gate"
            );
            Ok(rows[0].id)
        })
        .unwrap();
    let prepared = screen.read(question).unwrap();
    std::thread::scope(|threads| {
        let (entered, observed) = mpsc::channel();
        let (resume, ready) = mpsc::channel();
        let screen = &screen;
        let prepared = &prepared;
        let send = threads.spawn(move || {
            screen.with_current(question, prepared, || {
                entered.send(()).unwrap();
                ready.recv_timeout(WAIT).unwrap();
                Ok(())
            })
        });
        observed.recv_timeout(WAIT).unwrap();
        let closed_during_acceptance = peer.lifetime.try_close_for_test();
        resume.send(()).unwrap();
        let sent = send.join().unwrap();
        assert!(
            !closed_during_acceptance,
            "the physical peer could close before question transport acceptance"
        );
        assert_eq!(sent, Ok(()));
    });
    peer.lifetime.close();
    assert!(matches!(
        screen.with_current(question, &prepared, || Ok(())),
        Err(Error::Unauthorized)
    ));
    drop((pending, screen, client));
    fixture.realms.close(link, realm.realm_id).unwrap();
    fixture.finish().await;
}
