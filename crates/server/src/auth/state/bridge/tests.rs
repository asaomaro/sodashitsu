use super::*;
use crate::{
    auth::{AuthData, AuthStorage, StorageFuture, model::Environment},
    runtime::bridge::peer::fixture::PeerFixture,
};
use sha2::{Digest, Sha256};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
#[derive(Default)]
struct Memory {
    data: Mutex<Option<AuthData>>,
    saves: AtomicUsize,
}
impl AuthStorage for Memory {
    fn load(&self) -> StorageFuture<'_, Option<AuthData>> {
        Box::pin(async { Ok(self.data.lock().unwrap().clone()) })
    }
    fn save(&self, data: AuthData) -> StorageFuture<'_, ()> {
        Box::pin(async move {
            data.to_json()?;
            *self.data.lock().unwrap() = Some(data);
            self.saves.fetch_add(1, Ordering::SeqCst);
            Ok(())
        })
    }
}
struct Env {
    now: AtomicU64,
    counter: AtomicU64,
    entropy_failed: AtomicBool,
    clock_failed: AtomicBool,
    forced: Mutex<Option<[u8; 32]>>,
}
impl Env {
    fn new() -> Self {
        Self {
            now: AtomicU64::new(1000),
            counter: AtomicU64::new(0),
            entropy_failed: AtomicBool::new(false),
            clock_failed: AtomicBool::new(false),
            forced: Mutex::new(None),
        }
    }
}
impl Environment for Env {
    fn now_ms(&self) -> Result<u64> {
        if self.clock_failed.load(Ordering::SeqCst) {
            Err(Error::Clock)
        } else {
            Ok(self.now.load(Ordering::SeqCst))
        }
    }
    fn bytes(&self, len: usize) -> Result<Vec<u8>> {
        if self.entropy_failed.load(Ordering::SeqCst) {
            return Err(Error::Entropy);
        }
        if let Some(bytes) = *self.forced.lock().unwrap() {
            return Ok(bytes[..len].to_vec());
        }
        let mut out = Vec::new();
        while out.len() < len {
            let n = self.counter.fetch_add(1, Ordering::SeqCst);
            let bytes = Sha256::digest(n.to_be_bytes());
            let needed = (len - out.len()).min(32);
            out.extend_from_slice(&bytes[..needed]);
        }
        Ok(out)
    }
}
fn id(n: u128) -> Uuid {
    Uuid::from_u128(0xb0000000000040008000000000000000 | n)
}
async fn command(auth: &AuthService, c: Command) -> Reply {
    let mut op = auth.submit(c).unwrap();
    op.wait().await.unwrap()
}
async fn setup(n: u128) -> (PeerFixture, AuthService, Arc<Memory>, Arc<Env>) {
    let peer = PeerFixture::new(id(n)).await;
    let store = Arc::new(Memory::default());
    let env = Arc::new(Env::new());
    let auth =
        AuthService::start_inner(store.clone(), Options::default(), peer.sink(), env.clone())
            .unwrap();
    command(&auth, Command::EnsureToken).await;
    auth.bind_bridge_runtime(id(n)).unwrap();
    (peer, auth, store, env)
}
async fn stop(auth: &AuthService) {
    command(auth, Command::Shutdown).await;
    auth.wait_stopped().await.unwrap();
}
fn issue(auth: &AuthService, peer: &PeerFixture, n: u128) -> Secret {
    auth.issue_bridge(&peer.proof, peer.proof.instance_id(), id(n), 2000)
        .unwrap()
}
#[tokio::test]
async fn bridge_domain_preserves_normal_text_hash_cookie_and_auth_storage() {
    let (peer, auth, store, _) = setup(101).await;
    let normal = Secret::from_bytes([7; 32]);
    let expected: [u8; 32] = Sha256::digest(normal.expose().as_bytes()).into();
    assert_eq!(verifier(&normal), expected);
    assert_eq!(Secret::parse(normal.expose()).unwrap(), normal);
    let before = store
        .data
        .lock()
        .unwrap()
        .as_ref()
        .unwrap()
        .to_json()
        .unwrap();
    let saves = store.saves.load(Ordering::SeqCst);
    let bridge = issue(&auth, &peer, 1001);
    assert!(auth.verify_session(Some(&bridge)));
    let parsed = Secret::parse(bridge.expose()).unwrap();
    assert_ne!(verifier(&parsed), verifier(&bridge));
    assert!(!auth.verify_session(Some(&parsed)));
    assert!(auth.cookies().build_set(&bridge, false).is_err());
    assert!(auth.cookies().build_set(&normal, false).is_ok());
    let cookie = format!("{}={}", auth.cookies().as_str(), bridge.expose());
    assert!(!auth.verify_session(auth.cookies().parse(Some(&cookie)).as_ref()));
    assert!(
        auth.submit(Command::Login {
            token: bridge.clone()
        })
        .is_err()
    );
    assert!(
        auth.submit(Command::Logout {
            session_id: bridge.clone()
        })
        .is_err()
    );
    assert_eq!(store.saves.load(Ordering::SeqCst), saves);
    assert_eq!(
        store
            .data
            .lock()
            .unwrap()
            .as_ref()
            .unwrap()
            .to_json()
            .unwrap(),
        before
    );
    assert!(!String::from_utf8_lossy(&before).contains(bridge.expose()));
    auth.revoke_bridge(&bridge).unwrap();
    stop(&auth).await;
}
#[tokio::test]
async fn factory_requires_actual_current_peer_and_pinned_runtime() {
    let (peer, auth, _, _) = setup(102).await;
    assert!(auth.bind_bridge_runtime(id(999)).is_err());
    assert!(
        auth.issue_bridge(&peer.proof, id(999), id(1002), 2000)
            .is_err()
    );
    assert!(
        auth.issue_bridge(&peer.proof, id(102), Uuid::nil(), 2000)
            .is_err()
    );
    assert!(
        auth.issue_bridge(&peer.proof, id(102), id(102), 2000)
            .is_err()
    );
    let bridge = issue(&auth, &peer, 1002);
    peer.close_peer();
    assert!(
        auth.issue_bridge(&peer.proof, id(102), id(1003), 2000)
            .is_err()
    );
    assert!(auth.verify_session(Some(&bridge)));
    auth.revoke_bridge(&bridge).unwrap();
    assert!(!auth.verify_session(Some(&bridge)));
    stop(&auth).await;
}
#[tokio::test]
async fn factory_without_loaded_credential_or_bound_runtime_cannot_issue() {
    let peer = PeerFixture::new(id(103)).await;
    let auth = AuthService::start_inner(
        Arc::new(Memory::default()),
        Options::default(),
        peer.sink(),
        Arc::new(Env::new()),
    )
    .unwrap();
    assert!(auth.bind_bridge_runtime(id(103)).is_err());
    assert!(
        auth.issue_bridge(&peer.proof, id(103), id(1003), 2000)
            .is_err()
    );
    command(&auth, Command::Initialize).await;
    auth.bind_bridge_runtime(id(103)).unwrap();
    assert!(
        auth.issue_bridge(&peer.proof, id(103), id(1003), 2000)
            .is_err()
    );
    command(&auth, Command::EnsureToken).await;
    let bridge = issue(&auth, &peer, 1003);
    auth.revoke_bridge(&bridge).unwrap();
    stop(&auth).await;
}
#[tokio::test]
async fn absolute_expiry_and_owner_observation_never_extend_on_verification() {
    let (peer, auth, _, env) = setup(104).await;
    let bridge = issue(&auth, &peer, 1004);
    let mut lease = peer.register(&auth, bridge.clone());
    env.now.store(1999, Ordering::SeqCst);
    assert!(lease.authorized(&auth));
    assert!(auth.session_owner_current(&verifier(&bridge)));
    env.now.store(2000, Ordering::SeqCst);
    assert!(!lease.authorized(&auth));
    assert!(!auth.verify_session(Some(&bridge)));
    assert!(!auth.session_owner_current(&verifier(&bridge)));
    assert_eq!(auth.0.shared.state.lock().unwrap().bridges.len(), 1);
    auth.expire_bridges().unwrap();
    tokio::time::timeout(std::time::Duration::from_secs(1), lease.cancelled())
        .await
        .unwrap();
    assert!(auth.0.shared.state.lock().unwrap().bridges.is_empty());
    drop(lease);
    stop(&auth).await;
}
#[tokio::test]
async fn clock_regression_and_clock_failure_are_not_current_authority() {
    let (peer, auth, _, env) = setup(105).await;
    let bridge = issue(&auth, &peer, 1005);
    env.now.store(999, Ordering::SeqCst);
    assert!(!auth.verify_session(Some(&bridge)));
    assert!(!auth.session_owner_current(&verifier(&bridge)));
    auth.expire_bridges().unwrap();
    env.now.store(1000, Ordering::SeqCst);
    assert!(!auth.verify_session(Some(&bridge)));
    let bridge = issue(&auth, &peer, 1006);
    env.clock_failed.store(true, Ordering::SeqCst);
    assert!(!auth.verify_session(Some(&bridge)));
    assert!(auth.expire_bridges().is_err());
    env.clock_failed.store(false, Ordering::SeqCst);
    auth.revoke_bridge(&bridge).unwrap();
    stop(&auth).await;
}
#[tokio::test]
async fn bridge_absolute_ttl_and_entropy_are_checked_without_persistence() {
    let (peer, auth, store, env) = setup(106).await;
    let saves = store.saves.load(Ordering::SeqCst);
    for expires in [0, 1000, 1000 + ABSOLUTE_MS + 1, u64::MAX] {
        assert!(
            auth.issue_bridge(&peer.proof, id(106), id(1006), expires)
                .is_err()
        );
    }
    env.entropy_failed.store(true, Ordering::SeqCst);
    assert_eq!(
        auth.issue_bridge(&peer.proof, id(106), id(1006), 2000)
            .unwrap_err(),
        Error::Entropy
    );
    env.entropy_failed.store(false, Ordering::SeqCst);
    let bridge = auth
        .issue_bridge(&peer.proof, id(106), id(1006), 1000 + ABSOLUTE_MS)
        .unwrap();
    assert!(auth.verify_session(Some(&bridge)));
    assert_eq!(store.saves.load(Ordering::SeqCst), saves);
    auth.revoke_bridge(&bridge).unwrap();
    stop(&auth).await;
}
#[tokio::test]
async fn bridge_and_persistent_session_budgets_do_not_evict_each_other() {
    use crate::auth::data::{Credential, Session, Token};
    let peer = PeerFixture::new(id(107)).await;
    let mut data = AuthData {
        credential: Credential::Active {
            record: Token {
                generation: id(9000),
                verifier: verifier(&Secret::from_bytes([9; 32])),
                issued_ms: 1000,
                totp_devices: vec![],
            },
        },
        sessions: Vec::new(),
    };
    let mut normal = None;
    for n in 0..MAX_SESSIONS {
        let mut digest = Sha256::new();
        digest.update(b"preloaded normal fixture");
        digest.update(n.to_be_bytes());
        let secret = Secret::from_bytes(digest.finalize().into());
        data.sessions.push(Session {
            verifier: verifier(&secret),
            issued_ms: 1000,
            last_used_ms: 1000,
        });
        normal = Some(secret);
    }
    // Load the complete, validated current format once instead of O(n^2) serialized saves.
    let data = AuthData::parse(&data.to_json().unwrap()).unwrap();
    let store = Arc::new(Memory {
        data: Mutex::new(Some(data)),
        saves: AtomicUsize::new(0),
    });
    let auth = AuthService::start_inner(
        store.clone(),
        Options::default(),
        peer.sink(),
        Arc::new(Env::new()),
    )
    .unwrap();
    command(&auth, Command::Initialize).await;
    auth.bind_bridge_runtime(id(107)).unwrap();
    let count = store.data.lock().unwrap().as_ref().unwrap().session_count();
    let saves = store.saves.load(Ordering::SeqCst);
    let mut bridges = Vec::new();
    for n in 0..MAX_BRIDGES {
        bridges.push(issue(&auth, &peer, 2000 + n as u128));
    }
    assert_eq!(
        auth.issue_bridge(&peer.proof, id(107), id(3000), 2000)
            .unwrap_err(),
        Error::LimitExceeded
    );
    assert!(auth.verify_session(normal.as_ref()));
    assert!(bridges.iter().all(|b| auth.verify_session(Some(b))));
    assert_eq!(
        store.data.lock().unwrap().as_ref().unwrap().session_count(),
        count
    );
    assert_eq!(store.saves.load(Ordering::SeqCst), saves);
    for bridge in bridges {
        auth.revoke_bridge(&bridge).unwrap();
    }
    stop(&auth).await;
}
#[tokio::test]
async fn normal_sessions_still_issue_when_only_bridge_capacity_is_full() {
    let (peer, auth, store, _) = setup(108).await;
    let mut bridges = Vec::new();
    for n in 0..MAX_BRIDGES {
        bridges.push(issue(&auth, &peer, 3000 + n as u128));
    }
    let normal = match command(
        &auth,
        Command::IssueSession {
            expected_version: None,
        },
    )
    .await
    {
        Reply::Session { session_id } => session_id,
        _ => panic!("session"),
    };
    assert!(auth.verify_session(Some(&normal)));
    assert_eq!(
        store.data.lock().unwrap().as_ref().unwrap().session_count(),
        1
    );
    for bridge in bridges {
        auth.revoke_bridge(&bridge).unwrap();
    }
    stop(&auth).await;
}
#[tokio::test]
async fn explicit_revoke_notifies_actual_client_and_preserves_normal_owner() {
    let (peer, auth, _, _) = setup(109).await;
    let normal = match command(
        &auth,
        Command::IssueSession {
            expected_version: None,
        },
    )
    .await
    {
        Reply::Session { session_id } => session_id,
        _ => panic!("session"),
    };
    let bridge = issue(&auth, &peer, 1009);
    let mut lease = peer.register(&auth, bridge.clone());
    let normal_lease = peer.register(&auth, normal.clone());
    assert!(auth.revoke_bridge(&normal).is_err());
    assert!(auth.revoke_bridge(&bridge).unwrap());
    assert!(!auth.revoke_bridge(&bridge).unwrap());
    tokio::time::timeout(std::time::Duration::from_secs(1), lease.cancelled())
        .await
        .unwrap();
    assert!(!lease.authorized(&auth));
    assert!(normal_lease.authorized(&auth));
    drop(lease);
    drop(normal_lease);
    stop(&auth).await;
}
#[tokio::test]
async fn reset_with_dropped_waiter_owns_bridge_and_normal_revocations() {
    let (peer, auth, store, _) = setup(110).await;
    let bridge = issue(&auth, &peer, 1010);
    let mut lease = peer.register(&auth, bridge.clone());
    let normal = match command(
        &auth,
        Command::IssueSession {
            expected_version: None,
        },
    )
    .await
    {
        Reply::Session { session_id } => session_id,
        _ => panic!("session"),
    };
    let mut normal_lease = peer.register(&auth, normal.clone());
    drop(auth.submit(Command::ResetToken).unwrap());
    assert!(!auth.verify_session(Some(&bridge)));
    assert!(!auth.verify_session(Some(&normal)));
    tokio::time::timeout(std::time::Duration::from_secs(1), async {
        lease.cancelled().await;
        normal_lease.cancelled().await;
    })
    .await
    .unwrap();
    assert!(auth.0.shared.state.lock().unwrap().bridges.is_empty());
    drop(lease);
    drop(normal_lease);
    command(&auth, Command::Initialize).await;
    assert_eq!(
        store.data.lock().unwrap().as_ref().unwrap().session_count(),
        0
    );
    stop(&auth).await;
}
#[tokio::test]
async fn shutdown_and_worker_abort_revoke_bridge_without_persisting_it() {
    for (n, abort) in [(111, false), (112, true)] {
        let (peer, auth, store, _) = setup(n).await;
        let bridge = issue(&auth, &peer, 1000 + n);
        let mut lease = peer.register(&auth, bridge.clone());
        let before = store.saves.load(Ordering::SeqCst);
        if abort {
            auth.0.worker.lock().await.task.as_ref().unwrap().abort();
            assert!(auth.wait_stopped().await.is_err());
        } else {
            stop(&auth).await;
        }
        tokio::time::timeout(std::time::Duration::from_secs(1), lease.cancelled())
            .await
            .unwrap();
        assert!(!auth.verify_session(Some(&bridge)));
        assert!(auth.0.shared.state.lock().unwrap().bridges.is_empty());
        assert_eq!(store.saves.load(Ordering::SeqCst), before);
        drop(lease);
    }
}
#[tokio::test]
async fn duplicate_realm_and_entropy_collision_cannot_replace_live_owner() {
    let (peer, auth, _, env) = setup(113).await;
    let bridge = issue(&auth, &peer, 1013);
    assert!(
        auth.issue_bridge(&peer.proof, id(113), id(1013), 2000)
            .is_err()
    );
    let bytes = base64::Engine::decode(
        &base64::engine::general_purpose::URL_SAFE_NO_PAD,
        bridge.expose(),
    )
    .unwrap();
    *env.forced.lock().unwrap() = Some(bytes.try_into().unwrap());
    assert_eq!(
        auth.issue_bridge(&peer.proof, id(113), id(1014), 2000)
            .unwrap_err(),
        Error::Entropy
    );
    assert!(auth.verify_session(Some(&bridge)));
    auth.revoke_bridge(&bridge).unwrap();
    stop(&auth).await;
}
#[tokio::test]
async fn bridge_raw_text_cannot_collide_with_existing_normal_credentials() {
    let (peer, auth, store, env) = setup(114).await;
    let token_bytes: [u8; 32] = Sha256::digest(0u64.to_be_bytes()).into();
    let token = Secret::from_bytes(token_bytes);
    assert!(matches_verifier(
        &token,
        &store
            .data
            .lock()
            .unwrap()
            .as_ref()
            .unwrap()
            .token()
            .unwrap()
            .verifier
    ));
    *env.forced.lock().unwrap() = Some(token_bytes);
    assert_eq!(
        auth.issue_bridge(&peer.proof, id(114), id(1014), 2000)
            .unwrap_err(),
        Error::Entropy
    );
    *env.forced.lock().unwrap() = Some([7; 32]);
    let normal = match command(
        &auth,
        Command::IssueSession {
            expected_version: None,
        },
    )
    .await
    {
        Reply::Session { session_id } => session_id,
        _ => panic!("session"),
    };
    assert_eq!(
        auth.issue_bridge(&peer.proof, id(114), id(1014), 2000)
            .unwrap_err(),
        Error::Entropy
    );
    assert!(auth.verify_session(Some(&normal)));
    *env.forced.lock().unwrap() = None;
    stop(&auth).await;
}
#[tokio::test]
async fn trusted_callback_failure_seals_and_notifies_remaining_live_owners_outside_guard() {
    struct Sink {
        auth: Mutex<Option<AuthService>>,
        delegate: Arc<dyn RevocationSink>,
        seen: AtomicUsize,
        panic_once: AtomicBool,
    }
    impl RevocationSink for Sink {
        fn revoked(&self, secret: &Secret) {
            self.seen.fetch_add(1, Ordering::SeqCst);
            if let Some(auth) = self.auth.lock().unwrap().as_ref() {
                assert!(
                    auth.0.shared.state.try_lock().is_ok(),
                    "auth guard held during sink"
                );
            }
            self.delegate.revoked(secret);
            if self.panic_once.swap(false, Ordering::SeqCst) {
                panic!("fixture trusted callback failed");
            }
        }
    }
    let peer = PeerFixture::new(id(115)).await;
    let sink = Arc::new(Sink {
        auth: Mutex::new(None),
        delegate: peer.sink(),
        seen: AtomicUsize::new(0),
        panic_once: AtomicBool::new(false),
    });
    let auth = AuthService::start_inner(
        Arc::new(Memory::default()),
        Options::default(),
        sink.clone(),
        Arc::new(Env::new()),
    )
    .unwrap();
    *sink.auth.lock().unwrap() = Some(auth.clone());
    command(&auth, Command::EnsureToken).await;
    auth.bind_bridge_runtime(id(115)).unwrap();
    let one = issue(&auth, &peer, 1015);
    let two = issue(&auth, &peer, 1016);
    let mut first = peer.register(&auth, one.clone());
    let mut second = peer.register(&auth, two.clone());
    sink.panic_once.store(true, Ordering::SeqCst);
    assert!(auth.revoke_bridge(&one).is_err());
    assert!(!auth.verify_session(Some(&two)));
    assert!(auth.0.shared.state.lock().unwrap().failed);
    tokio::time::timeout(std::time::Duration::from_secs(1), async {
        first.cancelled().await;
        second.cancelled().await;
    })
    .await
    .unwrap();
    assert_eq!(sink.seen.load(Ordering::SeqCst), 2);
    *sink.auth.lock().unwrap() = None;
    drop(first);
    drop(second);
    stop(&auth).await;
}

#[tokio::test]
async fn loaded_ready_auth_requires_binding_before_os_peer_grants() {
    let peer = PeerFixture::new(id(116)).await;
    let auth = AuthService::start_inner(
        Arc::new(Memory::default()),
        Options::default(),
        peer.sink(),
        Arc::new(Env::new()),
    )
    .unwrap();
    command(&auth, Command::EnsureToken).await;
    assert_eq!(auth.health(), Health::Ready);
    assert!(
        auth.issue_bridge(&peer.proof, id(116), id(1016), 2000)
            .is_err()
    );
    auth.bind_bridge_runtime(id(116)).unwrap();
    let bridge = issue(&auth, &peer, 1016);
    auth.revoke_bridge(&bridge).unwrap();
    stop(&auth).await;
}

#[tokio::test]
async fn later_normal_issue_cannot_promote_a_live_bridge_raw_secret() {
    let (peer, auth, store, env) = setup(117).await;
    let bridge = issue(&auth, &peer, 1017);
    let raw = base64::Engine::decode(
        &base64::engine::general_purpose::URL_SAFE_NO_PAD,
        bridge.expose(),
    )
    .unwrap();
    *env.forced.lock().unwrap() = Some(raw.try_into().unwrap());
    let before = store.saves.load(Ordering::SeqCst);
    let mut op = auth
        .submit(Command::IssueSession {
            expected_version: None,
        })
        .unwrap();
    assert_eq!(op.wait().await.unwrap_err(), Error::Entropy);
    assert_eq!(store.saves.load(Ordering::SeqCst), before);
    assert_eq!(
        store.data.lock().unwrap().as_ref().unwrap().session_count(),
        0
    );
    let normal = Secret::parse(bridge.expose()).unwrap();
    assert!(!auth.verify_session(Some(&normal)));
    auth.revoke_bridge(&bridge).unwrap();
    assert!(!auth.verify_session(Some(&normal)));
    *env.forced.lock().unwrap() = None;
    stop(&auth).await;
}

#[tokio::test]
async fn other_actual_peer_instance_cannot_issue_into_this_auth_runtime() {
    let (peer, auth, _, _) = setup(118).await;
    let other = PeerFixture::new(id(119)).await;
    assert!(
        auth.issue_bridge(&other.proof, id(118), id(1018), 2000)
            .is_err()
    );
    let bridge = issue(&auth, &peer, 1018);
    auth.revoke_bridge(&bridge).unwrap();
    stop(&auth).await;
}
