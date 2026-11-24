use super::*;
use crate::runtime::{http::AgentHttpFixture, panes::GraphRevision};

async fn pause_graph(
    state: &mut State,
    grant: &ConnectionGrant,
    live: &mut mpsc::Receiver<AuthenticatedJob>,
    paused: bool,
) -> Result<()> {
    let document = state.graph_links.as_ref().unwrap();
    let patch = serde_json::from_value(json!({
        "base_revision": document.revision(),
        "operations": [{"op":"pause_all", "paused":paused}],
    }))
    .unwrap();
    let (candidate, bytes) = document.apply(patch, &HashSet::new()).unwrap();
    state
        .save_graph_settings(
            candidate,
            bytes,
            grant,
            std::time::Instant::now() + std::time::Duration::from_secs(4),
            live,
        )
        .await
}

#[tokio::test]
async fn confirmed_graph_revision_follows_save_and_unknown_result_readback() {
    let fixture = AgentHttpFixture::new().await;
    let shared = &fixture.server.shared;
    let lease = shared
        .clients
        .register(&shared.auth, fixture.secret())
        .unwrap();
    let grant = lease.grant(&shared.auth).unwrap();
    let mut state = State::new(
        Source::new(shared.panes.current().unwrap()),
        shared.files.clone(),
        shared.auth.clone(),
        shared.clients.clone(),
    )
    .unwrap();
    let (_live_sender, mut live) = mpsc::channel(1);
    assert_eq!(*state.graph_revision.borrow(), GraphRevision::Unread);
    state.ensure_graph_links(&mut live).await.unwrap();
    let mut revision = state.graph_revision.subscribe();
    assert_eq!(
        *revision.borrow_and_update(),
        GraphRevision::Current { revision: 0 }
    );
    state.ensure_graph_links(&mut live).await.unwrap();
    assert!(!revision.has_changed().unwrap());

    shared.files.reject_next_graph_save(false);
    assert!(
        pause_graph(&mut state, &grant, &mut live, true)
            .await
            .is_err()
    );
    assert!(!revision.has_changed().unwrap());
    assert_eq!(*revision.borrow(), GraphRevision::Current { revision: 0 });

    pause_graph(&mut state, &grant, &mut live, true)
        .await
        .unwrap();
    assert!(revision.has_changed().unwrap());
    assert_eq!(
        *revision.borrow_and_update(),
        GraphRevision::Current { revision: 1 }
    );
    let same_document = state.graph_links.clone();
    state.publish_graph_links(same_document);
    assert!(!revision.has_changed().unwrap());

    shared.files.reject_next_graph_save(true);
    assert_eq!(
        pause_graph(&mut state, &grant, &mut live, false).await,
        Err(Error::OutcomeUnknown),
    );
    assert!(revision.has_changed().unwrap());
    assert_eq!(
        *revision.borrow_and_update(),
        GraphRevision::ReadbackRequired
    );
    state.ensure_graph_links(&mut live).await.unwrap();
    assert!(revision.has_changed().unwrap());
    assert_eq!(
        *revision.borrow_and_update(),
        GraphRevision::Current { revision: 2 }
    );
    let (send, jobs) = mpsc::channel(1);
    drop(send);
    run(state, jobs, live).await.unwrap();
    drop((grant, lease));
    fixture.finish().await;
}
