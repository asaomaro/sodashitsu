use super::*;
use crate::runtime::http::AgentHttpFixture;
use sodashitsu_domain::SessionDocument;
use sodashitsu_protocol::agent_report::Engine;
use sodashitsu_tasks::operator::{Finish, State, Summary, Target};
use std::{
    fs,
    path::Path,
    sync::atomic::{AtomicU64, Ordering},
};

#[derive(Default)]
pub(super) struct TestClock(AtomicU64);
impl Clock for TestClock {
    fn monotonic_ms(&self) -> u64 {
        self.0.load(Ordering::Acquire)
    }

    fn utc_ms(&self) -> u64 {
        panic!("operator requests have no wall-clock expiry");
    }
}

pub(super) fn id(value: Uuid) -> Id {
    Id::parse(&value.to_string()).unwrap()
}

pub(super) fn random_id() -> Id {
    id(sodashitsu_domain::new_id().unwrap())
}

fn configure(f: &AgentHttpFixture, directory: &Path) {
    let shared = &f.server.shared;
    let source = shared.panes.source();
    let expected = source.current().unwrap();
    let mut snapshot = expected.snapshot().clone();
    snapshot.workspaces[0].project_dir = Some(directory.to_str().unwrap().into());
    source
        .publish_fixture(
            &expected,
            Arc::new(SessionDocument::new(snapshot).unwrap()),
            &shared.clients,
        )
        .unwrap();
}

pub(super) async fn setup() -> (AgentHttpFixture, Broker, Arc<TestClock>, PathBuf) {
    let f = AgentHttpFixture::new().await;
    let path = f.root.join("project");
    fs::create_dir(&path).unwrap();
    configure(&f, &path);
    let shared = &f.server.shared;
    let clock = Arc::new(TestClock::default());
    let broker = Broker::new(
        shared.panes.clone(),
        shared.workspace_files.clone(),
        shared.clients.clone(),
        clock.clone(),
        None,
    );
    (f, broker, clock, path)
}

pub(super) fn caller(f: &AgentHttpFixture) -> CallerGrant {
    f.server.shared.agents.caller(f.secret()).unwrap()
}

pub(super) fn input(f: &AgentHttpFixture) -> Create {
    Create {
        operation: random_id(),
        target: Target {
            workspace: id(f.workspace),
            pane: id(f.pane),
            run: id(f.run),
        },
        engine: Engine::Claude,
    }
}

async fn submit(broker: &Broker, f: &AgentHttpFixture, request: Request) -> Result<Reply> {
    broker.handle(caller(f), None, request, deadline()).await
}

pub(super) fn single(reply: Result<Reply>) -> Summary {
    let Ok(Reply::Single(summary)) = reply else {
        panic!(
            "expected successful single reply, received {:?}",
            reply.err()
        );
    };
    summary
}

fn assert_failure(result: Result<Reply>, failure: Failure) {
    assert_eq!(result.err(), Some(failure));
}

#[tokio::test]
async fn actual_origin_deduplicates_and_releases_expired_pending_requests() {
    let (f, broker, clock, _) = setup().await;
    let original = input(&f);
    let first = single(submit(&broker, &f, Request::Create(original)).await);
    assert_eq!(first.state, State::Pending);
    assert_eq!(
        single(submit(&broker, &f, Request::Create(original)).await),
        first
    );
    let mut altered = original;
    altered.engine = Engine::Codex;
    assert_failure(
        submit(&broker, &f, Request::Create(altered)).await,
        Failure::Changed,
    );
    altered.operation = random_id();
    assert_failure(
        submit(&broker, &f, Request::Create(altered)).await,
        Failure::Busy,
    );

    clock.0.store(10 * 60 * 1000, Ordering::Release);
    let listed = submit(
        &broker,
        &f,
        Request::List {
            workspace: id(f.workspace),
        },
    )
    .await;
    assert!(matches!(listed, Ok(Reply::Listed(rows)) if rows.is_empty()));
    let next = single(submit(&broker, &f, Request::Create(altered)).await);
    assert_ne!(first.request, next.request);
    broker.drain().await.unwrap();
    f.finish().await;
}

#[tokio::test]
async fn actual_claim_is_bound_to_one_connection_and_cannot_be_reissued() {
    let (f, broker, _, _) = setup().await;
    let request = single(submit(&broker, &f, Request::Create(input(&f))).await).request;
    let shared = &f.server.shared;
    let connection = shared.clients.register(&shared.auth, f.secret()).unwrap();
    let other = shared.clients.register(&shared.auth, f.secret()).unwrap();
    let first = broker.handle(
        caller(&f),
        Some(connection.id()),
        Request::Claim { request },
        deadline(),
    );
    let second = broker.handle(
        caller(&f),
        Some(other.id()),
        Request::Claim { request },
        deadline(),
    );
    let (first, second) = tokio::join!(first, second);
    let (claim, winning, losing) = match (first, second) {
        (Ok(Reply::Claimed { claim, .. }), Err(Failure::Changed)) => (claim, connection, other),
        (Err(Failure::Changed), Ok(Reply::Claimed { claim, .. })) => (claim, other, connection),
        _ => panic!("expected exactly one successful claim"),
    };
    let bytes = *claim.bytes();
    let report = |claim| Request::Finish {
        request,
        claim,
        result: Finish::Launched,
    };
    assert_failure(
        broker
            .handle(
                caller(&f),
                Some(losing.id()),
                report(Claim::new(bytes)),
                deadline(),
            )
            .await,
        Failure::NotFound,
    );
    assert_failure(
        broker
            .handle(
                caller(&f),
                Some(winning.id()),
                Request::Claim { request },
                deadline(),
            )
            .await,
        Failure::Changed,
    );
    assert_eq!(
        single(
            broker
                .handle(caller(&f), Some(winning.id()), report(claim), deadline())
                .await
        )
        .state,
        State::Launched
    );
    assert_failure(
        broker
            .handle(
                caller(&f),
                Some(winning.id()),
                report(Claim::new(bytes)),
                deadline(),
            )
            .await,
        Failure::NotFound,
    );
    drop((winning, losing));
    broker.drain().await.unwrap();
    f.finish().await;
}

#[tokio::test]
async fn current_runtime_and_physical_origin_are_checked_at_every_change() {
    let (f, broker, _, path) = setup().await;
    let another = AgentHttpFixture::new().await;
    let id_of_request = single(submit(&broker, &f, Request::Create(input(&f))).await).request;
    assert_failure(
        broker
            .handle(
                caller(&another),
                None,
                Request::List {
                    workspace: id(f.workspace),
                },
                deadline(),
            )
            .await,
        Failure::Unauthorized,
    );
    let shared = &f.server.shared;
    let connection = shared.clients.register(&shared.auth, f.secret()).unwrap();

    fs::rename(&path, f.root.join("former-project")).unwrap();
    fs::create_dir(&path).unwrap();
    assert_failure(
        broker
            .handle(
                caller(&f),
                Some(connection.id()),
                Request::Reject {
                    request: id_of_request,
                },
                deadline(),
            )
            .await,
        Failure::Changed,
    );
    configure(&f, &f.root);
    let listed = submit(
        &broker,
        &f,
        Request::List {
            workspace: id(f.workspace),
        },
    )
    .await;
    assert!(matches!(listed, Ok(Reply::Listed(rows)) if rows.is_empty()));
    let created = single(submit(&broker, &f, Request::Create(input(&f))).await);
    assert_eq!(
        single(
            broker
                .handle(
                    caller(&f),
                    Some(connection.id()),
                    Request::Reject {
                        request: created.request
                    },
                    deadline()
                )
                .await
        )
        .state,
        State::Rejected
    );
    drop(connection);
    broker.drain().await.unwrap();
    another.finish().await;
    f.finish().await;
}

#[tokio::test]
async fn actual_ledger_bounds_records_and_does_not_reclaim_a_valid_request_for_overflow() {
    use std::collections::HashSet;

    let (f, broker, _, _) = setup().await;
    let shared = &f.server.shared;
    let connection = shared.clients.register(&shared.auth, f.secret()).unwrap();
    let mut ids = HashSet::new();
    for _ in 0..sodashitsu_tasks::operator::MAX_REQUESTS {
        let pending = single(submit(&broker, &f, Request::Create(input(&f))).await);
        assert!(ids.insert(pending.request));
        let rejected = broker
            .handle(
                caller(&f),
                Some(connection.id()),
                Request::Reject {
                    request: pending.request,
                },
                deadline(),
            )
            .await;
        assert_eq!(single(rejected).state, State::Rejected);
    }
    assert_failure(
        submit(&broker, &f, Request::Create(input(&f))).await,
        Failure::Busy,
    );
    let listed = submit(
        &broker,
        &f,
        Request::List {
            workspace: id(f.workspace),
        },
    )
    .await;
    assert!(matches!(listed, Ok(Reply::Listed(rows)) if
        rows.len() == ids.len() && rows.iter().all(|value| ids.contains(&value.request))));
    drop(connection);
    broker.drain().await.unwrap();
    f.finish().await;
}

#[tokio::test]
async fn actual_claim_cannot_report_a_result_at_its_deadline() {
    let (f, broker, clock, _) = setup().await;
    let shared = &f.server.shared;
    let connection = shared.clients.register(&shared.auth, f.secret()).unwrap();
    let request = single(submit(&broker, &f, Request::Create(input(&f))).await).request;
    let result = broker
        .handle(
            caller(&f),
            Some(connection.id()),
            Request::Claim { request },
            deadline(),
        )
        .await;
    let Ok(Reply::Claimed { claim, .. }) = result else {
        panic!("the fixture must first claim the request");
    };
    clock.0.store(10 * 60 * 1000, Ordering::Release);
    let expired = broker
        .handle(
            caller(&f),
            Some(connection.id()),
            Request::Finish {
                request,
                claim,
                result: Finish::Launched,
            },
            deadline(),
        )
        .await;
    assert_failure(expired, Failure::Changed);
    let listed = submit(
        &broker,
        &f,
        Request::List {
            workspace: id(f.workspace),
        },
    )
    .await;
    assert!(matches!(listed, Ok(Reply::Listed(rows)) if rows.is_empty()));
    drop(connection);
    broker.drain().await.unwrap();
    f.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn actual_project_checks_admit_two_workers_and_shutdown_waits_for_cancellation() {
    let (f, broker, _, _) = setup().await;
    let broker = Arc::new(broker);
    let spawn = |broker: Arc<Broker>, create, caller| {
        tokio::spawn(async move {
            broker
                .handle(caller, None, Request::Create(create), deadline())
                .await
        })
    };
    let limit = Duration::from_secs(2);
    let gate_first = broker.gate_project();
    let first = spawn(broker.clone(), input(&f), caller(&f));
    tokio::time::timeout(limit, gate_first.entered.notified())
        .await
        .unwrap();
    let gate_second = broker.gate_project();
    let second = spawn(broker.clone(), input(&f), caller(&f));
    tokio::time::timeout(limit, gate_second.entered.notified())
        .await
        .unwrap();
    assert_failure(
        submit(&broker, &f, Request::Create(input(&f))).await,
        Failure::Busy,
    );

    f.server.shared.clients.stop();
    for (gate, request) in [(gate_first, first), (gate_second, second)] {
        assert_failure(
            tokio::time::timeout(limit, request).await.unwrap().unwrap(),
            Failure::Cancelled,
        );
        tokio::time::timeout(limit, gate.exited.notified())
            .await
            .unwrap();
    }
    tokio::time::timeout(limit, broker.drain())
        .await
        .unwrap()
        .unwrap();
    f.finish().await;
}
