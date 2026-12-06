use super::*;
use crate::runtime::{Server, http::AgentHttpFixture};
use serde_json::json;
use std::time::Duration;

const WAIT: Duration = Duration::from_secs(4);

fn key(engine: Engine, id: &str) -> Key {
    Key {
        engine,
        session: SessionId::parse(id).unwrap(),
    }
}

#[test]
fn summary_session_registry_is_versioned_bounded_and_retains_active_ids() {
    let mut registry = Registry::default();
    let keys: Vec<_> = (0..MAX_SESSIONS)
        .map(|index| key(Engine::Codex, &format!("entry-{index:0122}")))
        .collect();
    let generation = Uuid::from_u128(1);
    for key in &keys {
        assert_eq!(registry.issue(key.clone(), generation, &[]), Ok(()));
    }
    let new = key(Engine::Claude, "591ae789-463a-4fae-9b98-eb826a7bdc84");
    let replacement = Uuid::from_u128(2);
    assert_eq!(
        registry.issue(new.clone(), replacement, &keys),
        Err(Error::Busy)
    );
    assert_eq!(registry.issue(new.clone(), replacement, &keys[..1]), Ok(()));
    assert_eq!(registry.generation(&keys[0]), Some(generation));
    assert_eq!(registry.generation(&keys[1]), None);
    assert_eq!(registry.generation(&new), Some(replacement));
    assert_eq!(
        registry.issue(new, generation, &[]),
        Err(Error::InvalidInput)
    );
    let encoded = registry.encode().unwrap();
    assert!(encoded.len() <= FILE_LIMIT);
    assert!(Registry::parse(encoded.as_bytes()).unwrap() == registry);
    let row = |engine, id| json!({"engine":engine,"session_id":id,"generation":generation});
    for value in [
        json!({"schema_version":1,"sessions":[]}),
        json!({"schema_version":VERSION,"sessions":[],"extra":true}),
        json!({"schema_version":VERSION,"sessions":[row("other","issued")]}),
        json!({"schema_version":VERSION,"sessions":[row("codex","-option")]}),
        json!({"schema_version":VERSION,"sessions":[row("claude","not-a-uuid")]}),
        json!({"schema_version":VERSION,"sessions":[row("claude","00000000-0000-0000-0000-000000000000")]}),
        json!({"schema_version":VERSION,"sessions":[row("claude","591AE789-463A-4FAE-9B98-EB826A7BDC84")]}),
        json!({"schema_version":VERSION,"sessions":[{"engine":"codex","session_id":"same","generation":Uuid::nil()}]}),
        json!({"schema_version":VERSION,"sessions":[row("codex","same"),row("codex","same")]}),
        json!({"schema_version":VERSION,"sessions":(0..301).map(|index| json!({"engine":"codex","session_id":format!("key-{index}"),"generation":generation})).collect::<Vec<_>>()}),
    ] {
        assert!(matches!(
            Registry::parse(value.to_string().as_bytes()),
            Err(Error::InvalidState)
        ));
    }
    assert!(matches!(
        Registry::parse(&vec![b' '; FILE_LIMIT + 1]),
        Err(Error::InvalidState)
    ));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn summary_session_registry_restarts_and_reserves_only_an_issued_idle_id() {
    let mut f = AgentHttpFixture::new().await;
    let store = &f.server.shared.files;
    let sessions = Arc::new(Sessions::default());
    let original = key(Engine::Claude, "original-work-session");
    let issued = key(Engine::Codex, "dc1970d1-611e-4e63-8ef3-a9bd536788fc");
    sessions
        .record(store, issued.clone(), || Ok(()))
        .await
        .unwrap();
    let claude = key(Engine::Claude, "5c02dd63-470a-40d5-87bb-9ced0486aa43");
    sessions
        .record(store, claude.clone(), || Ok(()))
        .await
        .unwrap();
    let invalid = key(Engine::Claude, "not-a-uuid");
    assert_eq!(
        sessions.record(store, invalid.clone(), || Ok(())).await,
        Err(Error::InvalidInput)
    );
    let denied = key(Engine::Codex, "save-denied");
    assert_eq!(
        sessions
            .record(store, denied.clone(), || Err(Error::Unauthorized))
            .await,
        Err(Error::Unauthorized)
    );
    assert!(
        !store
            .load_summary_sessions()
            .await
            .unwrap()
            .generation(&denied)
            .is_some()
    );
    assert!(f.server.shutdown().await.unwrap().complete);
    f.server = Server::start(f.config.clone()).await.unwrap();
    assert!(f.server.take_initial_token().is_none());

    let store = &f.server.shared.files;
    let sessions = Arc::new(Sessions::default());
    for requested in [
        original.clone(),
        invalid,
        key(Engine::Claude, issued.session.as_str()),
        denied,
    ] {
        assert!(matches!(
            sessions
                .claim(store, requested, &SourceKey::from(&original), false)
                .await,
            Err(Error::InvalidInput)
        ));
    }
    assert!(matches!(
        sessions
            .claim(store, issued.clone(), &SourceKey::from(&issued), false)
            .await,
        Err(Error::InvalidInput)
    ));
    assert!(matches!(
        sessions
            .claim(store, issued.clone(), &SourceKey::from(&original), true)
            .await,
        Err(Error::InvalidInput)
    ));
    let lease = sessions
        .claim(store, issued.clone(), &SourceKey::from(&original), false)
        .await
        .unwrap();
    assert_eq!(
        sessions.record(store, issued.clone(), || Ok(())).await,
        Err(Error::InvalidInput)
    );
    assert_eq!(
        sessions
            .record_current(store, claude.clone(), Some(&lease), None, || Ok(()))
            .await,
        Err(Error::InvalidInput)
    );
    sessions
        .record_current(store, issued.clone(), Some(&lease), None, || Ok(()))
        .await
        .unwrap();
    assert!(matches!(
        sessions
            .claim(store, issued.clone(), &SourceKey::from(&original), false)
            .await,
        Err(Error::Busy)
    ));
    drop(lease);
    let lease = sessions
        .claim(store, issued, &SourceKey::from(&original), false)
        .await
        .unwrap();
    drop(lease);
    let claude_lease = sessions
        .claim(store, claude, &SourceKey::from(&original), false)
        .await
        .unwrap();
    drop(claude_lease);
    f.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn summary_session_registry_keeps_mutation_serial_until_the_physical_commit_ends() {
    use tokio::sync::oneshot;

    let f = AgentHttpFixture::new().await;
    let store = f.server.shared.files.clone();
    let sessions = Arc::new(Sessions::default());
    let first = key(Engine::Claude, "1c5fb9d6-ce22-484c-817a-b2a3d6e4f571");
    let second = key(Engine::Codex, "later-candidate");
    let (entered, ready) = oneshot::channel();
    let (release, resume) = std::sync::mpsc::channel();
    let first_work = tokio::spawn({
        let (sessions, store, first) = (sessions.clone(), store.clone(), first.clone());
        async move {
            sessions
                .record(&store, first, move || {
                    let _ = entered.send(());
                    resume.recv_timeout(WAIT).unwrap();
                    Err(Error::Unauthorized)
                })
                .await
        }
    });
    tokio::time::timeout(WAIT, ready).await.unwrap().unwrap();
    first_work.abort();
    assert!(first_work.await.unwrap_err().is_cancelled());

    let mut second_work = tokio::spawn({
        let (sessions, store, second) = (sessions.clone(), store.clone(), second.clone());
        async move { sessions.record(&store, second, || Ok(())).await }
    });
    assert!(
        tokio::time::timeout(Duration::from_millis(75), &mut second_work)
            .await
            .is_err()
    );
    release.send(()).unwrap();
    tokio::time::timeout(WAIT, second_work)
        .await
        .unwrap()
        .unwrap()
        .unwrap();
    let written = store.load_summary_sessions().await.unwrap();
    assert!(written.generation(&first).is_none());
    assert!(written.generation(&second).is_some());
    f.finish().await;
}
