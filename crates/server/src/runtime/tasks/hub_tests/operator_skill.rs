use super::*;
use sodashitsu_tasks::{
    machine_operator::{Claim, project_skill as wire},
    operator::Activation,
};
use sodashitsu_work_inspection::{self as core, FilePath};

async fn owner(f: &Fixture, actor: &Actor, task: &str) -> (wire::Query, Claim) {
    fs::write(f.path.join("project").join(task), "skill lookup fixture").unwrap();
    let pending = f
        .extension_request(
            extension_operator::REQUEST_METHOD,
            json!({
                "pane_id": f.input.target().pane_id(),
                "instance_id": f.input.target().instance_id(),
                "task_file": task,
                "kind": "codex",
            }),
        )
        .await;
    let activation = prompt_launch_fixture();
    let Activation::Launched(location) = activation else {
        unreachable!()
    };
    let claim = finish_prompt_fixture(f, actor, &pending, activation).await;
    let query = wire::Query {
        workspace_id: pending.workspace_id,
        request_id: pending.request_id,
        run_id: location.run,
        read_id: location.pane,
    };
    (query, claim)
}

fn request(query: wire::Query, claim: &Claim, operation: wire::Operation) -> wire::Request {
    wire::Request {
        query,
        claim: Claim::new(*claim.bytes()).unwrap(),
        operation,
    }
}

async fn catalogue(f: &Fixture, actor: &Actor, request: &wire::Request) -> core::InspectReply {
    let result = f
        .broker
        .machine_operator_skill(actor, request)
        .await
        .unwrap();
    let wire::Inspection::Listed(listing) = result.inspection else {
        panic!("expected a catalogue")
    };
    listing
}

fn read_first(listing: &core::InspectReply, path: Option<&str>) -> wire::Operation {
    wire::Operation::Read(
        core::ReadRequest::new(
            *listing.catalogue_id(),
            *listing.skills()[0].id(),
            path.map(|path| FilePath::parse(path).unwrap()),
        )
        .unwrap(),
    )
}

fn fixture_skill(path: &std::path::Path, text: &str) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn operator_project_skill_keeps_one_current_catalogue_through_publication() {
    let f = Fixture::new().await;
    let peer = PeerFixture::new(sodashitsu_domain::new_id().unwrap()).await;
    let stranger_peer = peer.another_peer().await;
    let actor = Actor::authenticated_fixture(&f.auth, &peer.proof, Role::TerminalClient);
    let stranger =
        Actor::authenticated_fixture(&f.auth, &stranger_peer.proof, Role::TerminalClient);
    let (query, claim) = owner(&f, &actor, "task.md").await;
    fixture_skill(
        &f.path.join("project/.agents/skills/proof/SKILL.md"),
        "---\nname: proof\ndescription: secure\n---\nsource\n",
    );
    fixture_skill(
        &f.path
            .join("project/.agents/skills/proof/references/steps.md"),
        "B reference",
    );
    let list = request(query, &claim, wire::Operation::List(core::Kind::Codex));
    let old = catalogue(&f, &actor, &list).await;
    assert_eq!(old.skills()[0].name(), "proof");
    let first = *old.catalogue_id();
    let deadline = || std::time::Instant::now() + Duration::from_millis(800);
    f.broker
        .confirm_operator_skill_reply(&actor, &list, first, deadline())
        .await
        .unwrap();
    let read = request(query, &claim, read_first(&old, Some("references/steps.md")));
    assert_eq!(
        f.broker
            .machine_operator_skill(&stranger, &read)
            .await
            .err(),
        Some(Error::NotFound),
    );

    // A reply held by the caller is provisional until B confirms its ID.
    let latest = catalogue(&f, &actor, &list).await;
    let latest_id = *latest.catalogue_id();
    assert_ne!(first, latest_id);
    assert_eq!(
        f.broker
            .confirm_operator_skill_reply(&actor, &list, first, deadline())
            .await,
        Err(Error::NotFound),
    );
    assert_eq!(
        f.broker.machine_operator_skill(&actor, &read).await.err(),
        Some(Error::NotFound)
    );
    let read = request(
        query,
        &claim,
        read_first(&latest, Some("references/steps.md")),
    );
    let (observed, release) = f.broker.pause_next_operator_observation();
    let replace = async {
        tokio::time::timeout(Duration::from_secs(2), observed)
            .await
            .unwrap()
            .unwrap();
        let newer = catalogue(&f, &actor, &list).await;
        assert_ne!(*newer.catalogue_id(), latest_id);
        release.send(()).unwrap();
        newer
    };
    let (old_reply, newer) = tokio::join!(f.broker.machine_operator_skill(&actor, &read), replace);
    let wire::Inspection::Read(data) = old_reply.unwrap().inspection else {
        panic!("expected captured B text")
    };
    assert_eq!(data.text().as_str(), "B reference");
    assert_eq!(
        f.broker
            .confirm_operator_skill_reply(&actor, &read, latest_id, deadline())
            .await,
        Err(Error::NotFound),
    );
    let current = *newer.catalogue_id();
    let captured = f.broker.skill_catalogues_for_test();
    assert_eq!(captured.len(), 1);
    let (request_id, fresh, expires, bytes) = captured[0];
    assert_eq!((request_id, fresh), (query.request_id, current));
    assert!(bytes > 0 && bytes <= core::limits::CATALOGUE_BYTES);
    assert_eq!(
        newer.expires_at().milliseconds(),
        f.clock.utc_ms() + expires
    );
    let read = request(
        query,
        &claim,
        read_first(&newer, Some("references/steps.md")),
    );
    f.clock.0.store(expires - 1, Ordering::Release);
    assert!(f.broker.machine_operator_skill(&actor, &read).await.is_ok());
    f.clock.0.store(expires, Ordering::Release);
    assert!(actor.current());
    assert_eq!(
        f.broker.machine_operator_skill(&actor, &read).await.err(),
        Some(Error::NotFound)
    );
    f.close().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn operator_project_skill_failed_capacity_admission_preserves_the_previous_catalogue() {
    let f = Fixture::new().await;
    let peer = PeerFixture::new(sodashitsu_domain::new_id().unwrap()).await;
    let actor = Actor::authenticated_fixture(&f.auth, &peer.proof, Role::TerminalClient);
    let (current, claim) = owner(&f, &actor, "task.md").await;
    fixture_skill(
        &f.path.join("project/.claude/skills/keep/SKILL.md"),
        "---\nname: keep\ndescription: existing\n---\nOld catalogue\n",
    );
    let small = request(current, &claim, wire::Operation::List(core::Kind::Claude));
    let kept = catalogue(&f, &actor, &small).await;

    let limit = core::limits::DESCRIPTION_CHARS;
    let body = format!(
        "---\nname: full\ndescription: {}\n---\nCandidate",
        "a".repeat(limit)
    );
    for index in 0..140 {
        fixture_skill(
            &f.path
                .join(format!("project/.agents/skills/skill-{index}/SKILL.md")),
            &body,
        );
    }
    for index in 0..4 {
        let (other, proof) = owner(&f, &actor, &format!("task-{index}.md")).await;
        let list = request(other, &proof, wire::Operation::List(core::Kind::Codex));
        let result = catalogue(&f, &actor, &list).await;
        assert!(result.partial());
    }
    let before = f.broker.skill_catalogues_for_test();
    assert_eq!(before.len(), 5);
    assert!(before.iter().map(|entry| entry.3).sum::<usize>() <= core::limits::RETAINED_BYTES);
    let refresh = request(current, &claim, wire::Operation::List(core::Kind::Codex));
    assert_eq!(
        f.broker
            .machine_operator_skill(&actor, &refresh)
            .await
            .err(),
        Some(Error::Busy)
    );
    assert_eq!(f.broker.skill_catalogues_for_test(), before);
    let read = request(current, &claim, read_first(&kept, None));
    let observed = f
        .broker
        .machine_operator_skill(&actor, &read)
        .await
        .unwrap();
    assert!(matches!(
        observed.inspection,
        wire::Inspection::Read(item) if item.text().as_str().ends_with("Old catalogue\n")
    ));
    f.close().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn operator_project_skill_shares_physical_io_through_cancellation_and_timeout() {
    use machine_operator::{Request as ProjectRequest, project_read as file};

    let f = Fixture::new().await;
    let peer = PeerFixture::new(sodashitsu_domain::new_id().unwrap()).await;
    let actor = Actor::authenticated_fixture(&f.auth, &peer.proof, Role::TerminalClient);
    let (query, claim) = owner(&f, &actor, "task.md").await;
    let list = || request(query, &claim, wire::Operation::List(core::Kind::Codex));

    let (first_entered, first_release) = f.broker.pause_next_operator_observation();
    let first = {
        let broker = f.broker.clone();
        let actor = actor.clone();
        let list = list();
        tokio::spawn(async move { broker.machine_operator_skill(&actor, &list).await })
    };
    tokio::time::timeout(Duration::from_secs(2), first_entered)
        .await
        .unwrap()
        .unwrap();
    let (second_entered, second_release) = f.broker.pause_next_operator_observation();
    let second = {
        let broker = f.broker.clone();
        let actor = actor.clone();
        let read = ProjectRequest::ProjectRead(file::Request {
            query: file::Query {
                workspace_id: query.workspace_id,
                request_id: query.request_id,
                run_id: query.run_id,
                read_id: query.read_id,
                path: file::Path::parse("task.md").unwrap(),
            },
            claim: Claim::new(*claim.bytes()).unwrap(),
        });
        tokio::spawn(async move { broker.machine_operator(&actor, &read).await })
    };
    tokio::time::timeout(Duration::from_secs(2), second_entered)
        .await
        .unwrap()
        .unwrap();
    first.abort();
    assert!(matches!(first.await, Err(error) if error.is_cancelled()));
    let timed_out = tokio::time::timeout(Duration::from_secs(3), second)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(timed_out.unwrap_err(), Error::Unavailable);
    assert_eq!(
        f.broker.machine_operator_skill(&actor, &list()).await.err(),
        Some(Error::Unavailable)
    );
    assert!(f.broker.skill_catalogues_for_test().is_empty());
    first_release.send(()).unwrap();
    second_release.send(()).unwrap();
    tokio::time::timeout(Duration::from_secs(3), async {
        loop {
            match f.broker.machine_operator_skill(&actor, &list()).await {
                Ok(_) => break,
                Err(Error::Unavailable) => tokio::time::sleep(Duration::from_millis(5)).await,
                Err(error) => panic!("unexpected error after physical I/O joined: {error:?}"),
            }
        }
    })
    .await
    .unwrap();
    f.close().await;
}
