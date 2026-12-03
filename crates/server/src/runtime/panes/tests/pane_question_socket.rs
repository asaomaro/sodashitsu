use super::*;
use crate::runtime::questions::ScreenKind;
use sodashitsu_protocol::{
    pane_invocation::{Capability, Failure},
    pane_question::{Cancellation, Form, Open, Outcome, RESULT_LINE_BYTES, Unavailable},
};
use std::{fs, time::Duration};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::UnixStream,
};
use uuid::Uuid;

const WAIT: Duration = Duration::from_secs(2);

pub(super) fn open_line() -> Vec<u8> {
    let form = Form::parse(br#"{"title":"From PTY","questions":[{"id":"confirm","label":"Answer","type":"text","required":true}]}"#).unwrap();
    Open::new(30_000, form).unwrap().encode().unwrap()
}

pub(super) async fn ask(
    f: &AgentHttpFixture,
    pane: Uuid,
    body: &[u8],
    correct_proof: bool,
) -> UnixStream {
    let (address, mut request) = child_scope(&f.server, &f.secret(), pane).await;
    request.operation = Invocation::Ask;
    if !correct_proof {
        request.capability = Capability::new([31; 32]);
    }
    let mut bytes = request.encode();
    bytes.extend_from_slice(body);
    let mut peer = UnixStream::connect_addr(&address).await.unwrap();
    peer.write_all(&bytes).await.unwrap();
    peer
}

pub(super) async fn read(mut peer: UnixStream) -> Vec<u8> {
    let mut reply = Vec::new();
    tokio::time::timeout(
        WAIT,
        (&mut peer)
            .take(RESULT_LINE_BYTES as u64 + 1)
            .read_to_end(&mut reply),
    )
    .await
    .unwrap()
    .unwrap();
    assert!(reply.len() <= RESULT_LINE_BYTES);
    reply
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn actual_pane_socket_ask_validates_both_lines_and_retracts_on_disconnect() {
    let f = AgentHttpFixture::new().await;
    let body = open_line();
    let unavailable = read(ask(&f, f.pane, &body, true).await).await;
    assert!(matches!(
        Outcome::parse(&unavailable),
        Ok(Outcome::Unavailable {
            reason: Unavailable::NoScreen
        })
    ));
    let malformed = read(ask(&f, f.pane, b"{\"timeout_ms\":1,\"form\":{}}\n", true).await).await;
    assert_eq!(
        Reply::parse(&malformed),
        Some(Reply::Rejected(Failure::InvalidRequest))
    );
    let forged = read(ask(&f, f.pane, &body, false).await).await;
    assert_eq!(
        Reply::parse(&forged),
        Some(Reply::Rejected(Failure::Unauthorized))
    );

    let shared = &f.server.shared;
    let screen = shared.clients.register(&shared.auth, f.secret()).unwrap();
    let view = shared
        .questions
        .register(screen.grant(&shared.auth).unwrap(), ScreenKind::Full)
        .unwrap();
    let mut changed = view.changes();
    let peer = ask(&f, f.pane, &body, true).await;
    tokio::time::timeout(WAIT, changed.changed())
        .await
        .unwrap()
        .unwrap();
    assert_eq!(view.list().unwrap().len(), 1);
    drop(peer);
    tokio::time::timeout(WAIT, changed.changed())
        .await
        .unwrap()
        .unwrap();
    assert!(view.list().unwrap().is_empty());

    let peer = ask(&f, f.pane, &body, true).await;
    tokio::time::timeout(WAIT, changed.changed())
        .await
        .unwrap()
        .unwrap();
    let question = &view.list().unwrap()[0];
    assert_eq!(question.origin.pane_id, f.pane);
    view.respond(
        question.id,
        f.run,
        Some(serde_json::from_value(json!({"answers":{"confirm":"見ました"}})).unwrap()),
    )
    .unwrap();
    let reply = read(peer).await;
    assert_eq!(
        serde_json::from_slice::<Value>(&reply).unwrap(),
        json!({"status":"answered","answers":{"confirm":"見ました"}})
    );
    drop((screen, view));
    f.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn actual_pane_socket_keeps_short_requests_available_with_all_question_slots_busy() {
    let f = AgentHttpFixture::new().await;
    let shared = &f.server.shared;
    let lease = shared.clients.register(&shared.auth, f.secret()).unwrap();
    let screen = shared
        .questions
        .register(lease.grant(&shared.auth).unwrap(), ScreenKind::Full)
        .unwrap();
    let mut changed = screen.changes();
    let body = open_line();
    let mut sources = vec![f.pane];
    for _ in 1..crate::runtime::questions::CAPACITY {
        let created = f
            .client
            .post(format!("{}/api/v1/workspaces", f.server.url()))
            .header("cookie", &f.cookie)
            .json(&json!({"cwd":f.root,"shell":"/bin/cat"}))
            .send()
            .await
            .unwrap();
        assert_eq!(created.status(), StatusCode::CREATED);
        let created: Value = created.json().await.unwrap();
        sources.push(Uuid::parse_str(created["pane_id"].as_str().unwrap()).unwrap());
    }
    let mut waiting = Vec::new();
    for pane in sources {
        waiting.push(ask(&f, pane, &body, true).await);
        tokio::time::timeout(WAIT, changed.changed())
            .await
            .unwrap()
            .unwrap();
        assert_eq!(screen.list().unwrap().len(), waiting.len());
    }

    let busy = read(ask(&f, f.pane, &body, true).await).await;
    assert_eq!(Reply::parse(&busy), Some(Reply::Rejected(Failure::Busy)));
    let (address, request) = child_scope(&f.server, &f.secret(), f.pane).await;
    assert_eq!(
        invoke(&address, &request).await,
        Reply::Running(request.target)
    );

    drop((screen, lease));
    let shutdown = tokio::spawn(f.server.shutdown());
    for peer in waiting {
        let message = read(peer).await;
        assert!(matches!(
            Outcome::parse(&message),
            Ok(Outcome::Cancelled {
                reason: Cancellation::ServerStopping
            })
        ));
    }
    assert!(shutdown.await.unwrap().unwrap().complete);
    fs::remove_dir_all(f.root).unwrap();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn incomplete_question_body_cannot_hold_multiple_slots_for_the_same_pane() {
    let f = AgentHttpFixture::new().await;
    let shared = &f.server.shared;
    let lease = shared.clients.register(&shared.auth, f.secret()).unwrap();
    let screen = shared
        .questions
        .register(lease.grant(&shared.auth).unwrap(), ScreenKind::Full)
        .unwrap();
    let created = f
        .client
        .post(format!("{}/api/v1/workspaces", f.server.url()))
        .header("cookie", &f.cookie)
        .json(&json!({"cwd":f.root,"shell":"/bin/cat"}))
        .send()
        .await
        .unwrap();
    assert_eq!(created.status(), StatusCode::CREATED);
    let created: Value = created.json().await.unwrap();
    let another = Uuid::parse_str(created["pane_id"].as_str().unwrap()).unwrap();
    let mut changed = screen.changes();

    let incomplete = ask(&f, f.pane, b"{", true).await;
    tokio::time::timeout(WAIT, async {
        while shared.questions.socket_count() != 1 {
            tokio::task::yield_now().await;
        }
    })
    .await
    .unwrap();
    let same = ask(&f, f.pane, b"{", true).await;
    assert_eq!(
        Reply::parse(&read(same).await),
        Some(Reply::Rejected(Failure::Busy))
    );
    assert!(screen.list().unwrap().is_empty());

    let another_socket = ask(&f, another, &open_line(), true).await;
    tokio::time::timeout(WAIT, changed.changed())
        .await
        .unwrap()
        .unwrap();
    let item = &screen.list().unwrap()[0];
    assert_eq!(item.origin.pane_id, another);
    screen.respond(item.id, item.origin.run_id, None).unwrap();
    assert!(matches!(
        Outcome::parse(&read(another_socket).await),
        Ok(Outcome::Cancelled {
            reason: Cancellation::ScreenCancelled
        })
    ));

    drop(incomplete);
    tokio::time::timeout(WAIT, async {
        while shared.questions.socket_count() != 0 {
            tokio::task::yield_now().await;
        }
    })
    .await
    .unwrap();
    let mut changed = screen.changes();
    let next = ask(&f, f.pane, &open_line(), true).await;
    tokio::time::timeout(WAIT, changed.changed())
        .await
        .unwrap()
        .unwrap();
    assert_eq!(screen.list().unwrap()[0].origin.pane_id, f.pane);
    drop((next, screen, lease));
    f.finish().await;
}
