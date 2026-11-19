use super::*;
use crate::runtime::{
    http::AgentHttpFixture,
    lifecycle::ClientLease,
    operator_requests::tests::{caller, id, input, random_id, setup, single},
};
use sodashitsu_tasks::operator::{Location, State};
use std::{fs, os::unix::fs::PermissionsExt};

fn screen(f: &AgentHttpFixture) -> ClientLease {
    let shared = &f.server.shared;
    shared.clients.register(&shared.auth, f.secret()).unwrap()
}

fn launch_claim(bytes: [u8; 32]) -> Claim {
    Claim::new(bytes)
}

async fn claimed(broker: &Broker, f: &AgentHttpFixture, connection: Uuid) -> (Id, [u8; 32]) {
    let request = single(
        broker
            .handle(caller(f), None, Request::Create(input(f)), deadline())
            .await,
    )
    .request;
    let result = broker
        .handle(
            caller(f),
            Some(connection),
            Request::Claim { request },
            deadline(),
        )
        .await;
    let Ok(Reply::Claimed { claim, .. }) = result else {
        panic!("expected a claimed request");
    };
    (request, *claim.bytes())
}

fn begin(
    broker: &Arc<Broker>,
    f: &AgentHttpFixture,
    screen: &ClientLease,
    request: Id,
    bytes: [u8; 32],
) -> Result<(Summary, Option<LaunchJob>)> {
    broker.begin_launch(
        caller(f),
        screen.grant(&f.server.shared.auth).unwrap(),
        request,
        launch_claim(bytes),
        deadline(),
    )
}

fn executable(f: &AgentHttpFixture) -> OsString {
    let bin = f.root.join("fixture-bin");
    fs::create_dir_all(&bin).unwrap();
    let command = bin.join("claude");
    fs::write(&command, "#!/bin/sh\nexit 0\n").unwrap();
    fs::set_permissions(&command, fs::Permissions::from_mode(0o700)).unwrap();
    bin.into_os_string()
}

#[tokio::test]
async fn claimed_launch_is_owned_once_and_only_the_winner_may_retry() {
    let (f, broker, _, project) = setup().await;
    let broker = Arc::new(broker);
    let actor = screen(&f);
    let other = screen(&f);
    let (request, claim) = claimed(&broker, &f, actor.id()).await;

    let held = broker
        .launch_slots
        .clone()
        .try_acquire_many_owned(CAPACITY)
        .unwrap();
    assert_eq!(
        begin(&broker, &f, &actor, request, claim).err(),
        Some(Failure::Busy)
    );
    drop(held);
    assert_eq!(
        begin(&broker, &f, &other, request, claim).err(),
        Some(Failure::NotFound)
    );
    assert_eq!(
        begin(&broker, &f, &actor, request, [0; 32]).err(),
        Some(Failure::NotFound)
    );

    let (started, job) = begin(&broker, &f, &actor, request, claim).unwrap();
    assert_eq!(started.state, State::Starting);
    let (again, duplicate) = begin(&broker, &f, &actor, request, claim).unwrap();
    assert_eq!(again, started);
    assert!(duplicate.is_none());
    let job = job.unwrap();
    assert_eq!(job.workspace(), f.workspace);
    assert_eq!(job.path(), project);
    let path = executable(&f);
    let physical = job.prepare_path(None, path.clone()).await.unwrap();
    assert!(physical.args().is_empty());
    assert!(job.prepare_path(Some(physical), path).await.is_ok());

    job.commit().unwrap();
    assert_eq!(job.commit(), Err(LaunchFailure::ProjectChanged));
    let location = Location {
        workspace: id(f.workspace),
        tab: random_id(),
        pane: random_id(),
        run: random_id(),
    };
    job.finish(Activation::Launched(location));
    drop(job);
    let (settled, duplicate) = begin(&broker, &f, &actor, request, claim).unwrap();
    assert!(duplicate.is_none());
    assert_eq!(settled.activation, Some(Activation::Launched(location)));
    assert_eq!(broker.launch_slots.available_permits(), CAPACITY as usize);
    drop((actor, other));
    broker.drain().await.unwrap();
    f.finish().await;
}

#[tokio::test]
async fn claimed_launch_rechecks_physical_project_and_current_operation_before_commit() {
    let (f, broker, _, project) = setup().await;
    let broker = Arc::new(broker);
    let actor = screen(&f);
    let (request, claim) = claimed(&broker, &f, actor.id()).await;
    let job = begin(&broker, &f, &actor, request, claim)
        .unwrap()
        .1
        .unwrap();
    let path = executable(&f);
    let physical = job.prepare_path(None, path.clone()).await.unwrap();

    let retired = f.root.join("original-project");
    fs::rename(&project, &retired).unwrap();
    fs::create_dir(&project).unwrap();
    assert!(matches!(
        job.prepare_path(Some(physical), path).await,
        Err(LaunchFailure::ProjectChanged)
    ));
    let replacement = f.root.join("replacement-project");
    fs::rename(&project, &replacement).unwrap();
    fs::rename(retired, project).unwrap();
    drop(actor);
    assert_eq!(job.commit(), Err(LaunchFailure::Cancelled));
    job.finish(Activation::Failed(LaunchFailure::Cancelled));
    drop(job);

    let result = broker
        .handle(
            caller(&f),
            None,
            Request::List {
                workspace: id(f.workspace),
            },
            deadline(),
        )
        .await;
    assert!(
        matches!(result, Ok(Reply::Listed(rows)) if rows.len()==1 && rows[0].state==State::Failed
        && rows[0].activation==Some(Activation::Failed(LaunchFailure::Cancelled)))
    );
    broker.drain().await.unwrap();
    f.finish().await;
}

#[tokio::test]
async fn lost_launch_owner_is_visible_as_unknown_without_a_second_execution() {
    let (f, broker, _, _) = setup().await;
    let broker = Arc::new(broker);
    let actor = screen(&f);
    let (request, claim) = claimed(&broker, &f, actor.id()).await;
    let job = begin(&broker, &f, &actor, request, claim)
        .unwrap()
        .1
        .unwrap();
    assert_eq!(job.id, request);
    assert!(job.deadline() > Instant::now());
    let report = broker
        .handle(
            caller(&f),
            Some(actor.id()),
            Request::Finish {
                request,
                claim: launch_claim(claim),
                result: sodashitsu_tasks::operator::Finish::Launched,
            },
            deadline(),
        )
        .await;
    assert_eq!(report.err(), Some(Failure::Changed));
    drop(job);
    let (receipt, duplicate) = begin(&broker, &f, &actor, request, claim).unwrap();
    assert_eq!(receipt.state, State::Unknown);
    assert!(duplicate.is_none());
    drop(actor);
    broker.drain().await.unwrap();
    f.finish().await;
}
