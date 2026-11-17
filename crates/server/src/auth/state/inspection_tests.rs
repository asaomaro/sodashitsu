use super::*;
use std::sync::atomic::{AtomicU64, Ordering};
struct Store(Mutex<Option<AuthData>>);
impl AuthStorage for Store {
    fn load(&self) -> StorageFuture<'_, Option<AuthData>> {
        Box::pin(async { Ok(self.0.lock().unwrap().clone()) })
    }
    fn save(&self, data: AuthData) -> StorageFuture<'_, ()> {
        Box::pin(async move {
            *self.0.lock().unwrap() = Some(data);
            Ok(())
        })
    }
}
struct Time(AtomicU64);
impl Environment for Time {
    fn now_ms(&self) -> Result<u64> {
        Ok(self.0.load(Ordering::Acquire))
    }
    fn bytes(&self, len: usize) -> Result<Vec<u8>> {
        SystemEnvironment.bytes(len)
    }
}
async fn call(auth: &AuthService, c: Command) -> Reply {
    auth.submit(c).unwrap().wait().await.unwrap()
}
async fn fixture() -> (AuthService, Arc<Time>, Secret, Secret) {
    let clock = Arc::new(Time(AtomicU64::new(1_700_000_000_000)));
    let auth = AuthService::start_inner(
        Arc::new(Store(Mutex::new(None))),
        Options::default(),
        Arc::new(NoopRevocations),
        clock.clone(),
    )
    .unwrap();
    call(&auth, Command::Initialize).await;
    let Reply::TokenIssue {
        token: Some(token), ..
    } = call(&auth, Command::EnsureToken).await
    else {
        panic!("token");
    };
    let Reply::Login {
        session_id: Some(session),
    } = call(
        &auth,
        Command::Login {
            token: token.clone(),
        },
    )
    .await
    else {
        panic!("login");
    };
    (auth, clock, token, session)
}
async fn stop(auth: AuthService) {
    call(&auth, Command::Shutdown).await;
    auth.wait_stopped().await.unwrap();
}
#[tokio::test]
async fn owner_cleanup_observation_never_touches_or_extends_a_session() {
    let (auth, clock, _, session) = fixture().await;
    let owner = verifier(&session);
    let initial = clock.0.load(Ordering::Acquire);
    assert!(auth.session_owner_current(&owner));
    clock.0.store(initial + SESSION_TTL_MS, Ordering::Release);
    assert!(auth.session_owner_current(&owner));
    assert_eq!(
        auth.0.shared.state.lock().unwrap().memo[&owner].last_seen,
        initial
    );
    clock
        .0
        .store(initial + SESSION_TTL_MS + 1, Ordering::Release);
    assert!(!auth.session_owner_current(&owner));
    assert!(!auth.verify_session(Some(&session)));
    stop(auth).await;
}
#[tokio::test]
async fn owner_cleanup_observation_tracks_real_logout_reset_and_shutdown() {
    let (auth, _, token, session) = fixture().await;
    let owner = verifier(&session);
    let Reply::Login {
        session_id: Some(other),
    } = call(
        &auth,
        Command::Login {
            token: token.clone(),
        },
    )
    .await
    else {
        panic!("other login");
    };
    let other_owner = verifier(&other);
    call(
        &auth,
        Command::Logout {
            session_id: session,
        },
    )
    .await;
    assert!(!auth.session_owner_current(&owner));
    assert!(auth.session_owner_current(&other_owner));
    let Reply::Login {
        session_id: Some(session),
    } = call(&auth, Command::Login { token }).await
    else {
        panic!("login");
    };
    let owner = verifier(&session);
    assert!(auth.session_owner_current(&owner));
    call(&auth, Command::ResetToken).await;
    assert!(!auth.session_owner_current(&owner));
    assert!(!auth.session_owner_current(&other_owner));
    stop(auth.clone()).await;
    assert!(!auth.session_owner_current(&owner));
}

#[tokio::test]
async fn owner_cleanup_observation_is_closed_once_shutdown_is_admitted() {
    let (auth, _, _, session) = fixture().await;
    let owner = verifier(&session);
    assert!(auth.session_owner_current(&owner));
    let mut shutdown = auth.submit(Command::Shutdown).unwrap();
    // No await: the actual actor has accepted shutdown, but memo still exists.
    assert!(
        auth.0
            .shared
            .state
            .lock()
            .unwrap()
            .memo
            .contains_key(&owner)
    );
    assert!(!auth.session_owner_current(&owner));
    shutdown.wait().await.unwrap();
    auth.wait_stopped().await.unwrap();
}
