use super::*;
use crate::runtime::questions::ScreenKind;
use crate::runtime::{
    Error,
    lifecycle::ClientLease,
    pane_invocation::Authenticated,
    panes::QuestionAuthor,
    questions::{Broker, Opened, Pending, Screen},
};
use sodashitsu_domain::new_id;
use sodashitsu_protocol::pane_question::{Cancellation, Form, Outcome, Unavailable};
use std::time::Duration;
use tokio::time::Instant;

const WAIT: Duration = Duration::from_secs(2);

fn broker(f: &AgentHttpFixture) -> Arc<Broker> {
    let shared = &f.server.shared;
    Broker::new(shared.clients.clone(), shared.panes.agent_context())
}

fn screen(f: &AgentHttpFixture, broker: &Arc<Broker>) -> (ClientLease, Screen) {
    let shared = &f.server.shared;
    let lease = shared.clients.register(&shared.auth, f.secret()).unwrap();
    let screen = broker
        .register(lease.grant(&shared.auth).unwrap(), ScreenKind::Full)
        .unwrap();
    (lease, screen)
}

async fn author(f: &AgentHttpFixture) -> QuestionAuthor {
    let (_, mut request) = child_scope(&f.server, &f.secret(), f.pane).await;
    request.operation = Invocation::Ask;
    let proof = Authenticated::for_test(request, tokio::time::Instant::now() + WAIT);
    f.server.shared.panes.question_author(proof).await.unwrap()
}

fn form() -> Form {
    Form::parse(br#"{"title":"Choice","questions":[{"id":"result","label":"Answer","type":"text","required":true}]}"#)
        .unwrap()
}

fn pending(result: crate::runtime::Result<Opened>) -> Pending {
    let Ok(Opened::Pending(pending)) = result else {
        panic!("expected a pending question, received {:?}", result.err());
    };
    pending
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn actual_current_pane_question_is_published_and_commits_one_valid_result() {
    let f = AgentHttpFixture::new().await;
    let broker = broker(&f);
    assert!(matches!(
        broker.open(author(&f).await, Instant::now() + WAIT, form(), None),
        Ok(Opened::Immediate(Outcome::Unavailable {
            reason: Unavailable::NoScreen
        }))
    ));
    let (lease_1, first) = screen(&f, &broker);
    let (lease_2, second) = screen(&f, &broker);
    let mut changes = first.changes();
    let question = pending(broker.open(author(&f).await, Instant::now() + WAIT, form(), None));
    assert_eq!(
        broker
            .open(author(&f).await, Instant::now() + WAIT, form(), None)
            .err(),
        Some(Error::Busy)
    );
    tokio::time::timeout(WAIT, changes.changed())
        .await
        .unwrap()
        .unwrap();
    let list = first.list().unwrap();
    assert_eq!(list.len(), 1);
    let entry = &list[0];
    assert_eq!(entry.origin.workspace_id, f.workspace);
    assert_eq!(entry.origin.pane_id, f.pane);
    assert_eq!(entry.origin.run_id, f.run);
    let id = entry.id;
    let run = f.run;
    let read = second.read(id).unwrap();
    assert_eq!(
        serde_json::to_value(&*read.form).unwrap()["title"],
        "Choice"
    );
    assert_eq!(
        first.respond(id, run, Some(json!({"result":" "}))),
        Err(Error::InvalidInput)
    );
    assert_eq!(
        second.respond(id, new_id().unwrap(), None),
        Err(Error::NotFound)
    );
    assert_eq!(second.with_current(id, &read, || Ok(123)), Ok(123));

    let first =
        tokio::spawn(async move { first.respond(id, run, Some(json!({"result":"first"}))) });
    let second =
        tokio::spawn(async move { second.respond(id, run, Some(json!({"result":"second"}))) });
    let (one, two) = tokio::join!(first, second);
    let winner = match (one.unwrap(), two.unwrap()) {
        (Ok(()), Err(Error::NotFound)) => "first",
        (Err(Error::NotFound), Ok(())) => "second",
        result => panic!("expected one valid response: {result:?}"),
    };
    let answer = question.wait().await.unwrap();
    let Outcome::Answered { answers, edited } = answer else {
        panic!("expected an answer")
    };
    assert!(edited.is_empty());
    assert_eq!(
        serde_json::to_value(answers).unwrap(),
        json!({"result":winner})
    );
    tokio::time::timeout(WAIT, changes.changed())
        .await
        .unwrap()
        .unwrap();
    drop((lease_1, lease_2));
    f.finish().await;
}

#[tokio::test]
async fn actual_question_remains_available_after_screen_reconnect_and_cancelled_reads_expire() {
    let f = AgentHttpFixture::new().await;
    let broker = broker(&f);
    let (lease, first) = screen(&f, &broker);
    let question = pending(broker.open(author(&f).await, Instant::now() + WAIT, form(), None));
    let id = first.list().unwrap()[0].id;
    let read = first.read(id).unwrap();
    drop(lease);
    assert_eq!(
        first.with_current(id, &read, || Ok(())),
        Err(Error::Unauthorized)
    );

    let (connected, replacement) = screen(&f, &broker);
    assert_eq!(replacement.list().unwrap()[0].id, id);
    replacement.respond(id, f.run, None).unwrap();
    assert!(matches!(
        question.wait().await,
        Ok(Outcome::Cancelled {
            reason: Cancellation::ScreenCancelled
        })
    ));
    assert_eq!(
        replacement.with_current(id, &read, || Ok(())),
        Err(Error::NotFound)
    );
    assert!(replacement.list().unwrap().is_empty());
    drop((connected, first, replacement));
    f.finish().await;
}

#[tokio::test]
async fn actual_question_releases_its_record_on_drop_timeout_and_pane_stop() {
    let f = AgentHttpFixture::new().await;
    let broker = broker(&f);
    let (lease, screen) = screen(&f, &broker);
    let opened = pending(broker.open(author(&f).await, Instant::now() + WAIT, form(), None));
    drop(opened);
    assert!(screen.list().unwrap().is_empty());

    let opened = pending(broker.open(
        author(&f).await,
        Instant::now() + Duration::from_millis(100),
        form(),
        None,
    ));
    assert!(matches!(
        tokio::time::timeout(WAIT, opened.wait()).await.unwrap(),
        Ok(Outcome::Timeout {})
    ));
    assert!(screen.list().unwrap().is_empty());

    let opened = pending(broker.open(author(&f).await, Instant::now() + WAIT, form(), None));
    let id = screen.list().unwrap()[0].id;
    let shared = &f.server.shared;
    shared
        .panes
        .call(
            f.secret(),
            crate::runtime::panes::Operation::Stop(
                f.pane,
                f.run,
                lease.grant(&shared.auth).unwrap(),
            ),
        )
        .await
        .unwrap();
    assert!(matches!(
        opened.wait().await,
        Ok(Outcome::Cancelled {
            reason: Cancellation::PaneEnded
        })
    ));
    assert!(matches!(screen.read(id), Err(Error::NotFound)));
    drop((screen, lease));
    f.finish().await;
}

#[tokio::test]
async fn actual_question_authority_from_another_runtime_is_not_reused() {
    let f = AgentHttpFixture::new().await;
    let other = AgentHttpFixture::new().await;
    let broker = broker(&f);
    let shared = &other.server.shared;
    let foreign = shared
        .clients
        .register(&shared.auth, other.secret())
        .unwrap();
    assert_eq!(
        broker
            .register(foreign.grant(&shared.auth).unwrap(), ScreenKind::Full)
            .err(),
        Some(Error::Unauthorized)
    );
    assert_eq!(
        broker
            .open(author(&other).await, Instant::now() + WAIT, form(), None)
            .err(),
        Some(Error::Unauthorized)
    );
    drop(foreign);
    other.finish().await;
    f.finish().await;
}
