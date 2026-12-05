#![cfg(feature = "test-support")]
mod common;
use common::*;
use serde_json::{Value, json};
use sodashitsu_server::auth::*;
use std::sync::{
    Arc, Mutex,
    atomic::{AtomicBool, AtomicUsize, Ordering},
};
use tokio::sync::{Notify, Semaphore};
struct Gate {
    armed: AtomicBool,
    entered: Notify,
    release: Semaphore,
}
impl Gate {
    fn new() -> Self {
        Self {
            armed: AtomicBool::new(false),
            entered: Notify::new(),
            release: Semaphore::new(0),
        }
    }
    fn arm(&self) {
        assert!(!self.armed.swap(true, Ordering::SeqCst));
    }
    async fn pause(&self) {
        if self.armed.swap(false, Ordering::SeqCst) {
            self.entered.notify_one();
            self.release.acquire().await.unwrap().forget();
        }
    }
    async fn entered(&self) {
        tokio::time::timeout(std::time::Duration::from_secs(10), self.entered.notified())
            .await
            .unwrap();
    }
    fn resume(&self) {
        self.release.add_permits(1);
    }
}
struct Active<'a>(&'a AtomicUsize);
impl Drop for Active<'_> {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::SeqCst);
    }
}
struct Store {
    inner: MemoryStore,
    load_gate: Gate,
    save_gate: Gate,
    fail_save: AtomicBool,
    active: AtomicUsize,
    max_active: AtomicUsize,
    attempts: Mutex<Vec<Value>>,
}
impl Store {
    fn new(data: Option<AuthData>) -> Self {
        Self {
            inner: MemoryStore::new(data),
            load_gate: Gate::new(),
            save_gate: Gate::new(),
            fail_save: AtomicBool::new(false),
            active: AtomicUsize::new(0),
            max_active: AtomicUsize::new(0),
            attempts: Mutex::new(vec![]),
        }
    }
}
impl AuthStorage for Store {
    fn load(&self) -> StorageFuture<'_, Option<AuthData>> {
        Box::pin(async {
            self.load_gate.pause().await;
            self.inner.load().await
        })
    }
    fn save(&self, data: AuthData) -> StorageFuture<'_, ()> {
        Box::pin(async move {
            let active = self.active.fetch_add(1, Ordering::SeqCst) + 1;
            self.max_active.fetch_max(active, Ordering::SeqCst);
            let _active = Active(&self.active);
            self.attempts
                .lock()
                .unwrap()
                .push(serde_json::from_slice(&data.to_json()?).unwrap());
            self.save_gate.pause().await;
            if self.fail_save.swap(false, Ordering::SeqCst) {
                return Err(Error::Storage);
            }
            self.inner.save(data).await
        })
    }
}
fn env() -> Arc<TestEnvironment> {
    Arc::new(TestEnvironment::new(1_800_000_000_000))
}
fn service(
    store: Arc<Store>,
    events: Arc<dyn RevocationSink>,
    env: Arc<TestEnvironment>,
) -> AuthService {
    AuthService::start_for_test(store, Options::default(), events, env).unwrap()
}
async fn credentials(s: &AuthService) -> (Secret, Secret) {
    let Reply::TokenIssue {
        token: Some(token), ..
    } = call(s, Command::EnsureToken).await.unwrap()
    else {
        panic!("token reply")
    };
    let Reply::Login {
        session_id: Some(id),
    } = call(
        s,
        Command::Login {
            token: token.clone(),
        },
    )
    .await
    .unwrap()
    else {
        panic!("login reply")
    };
    (token, id)
}
async fn ready(s: &AuthService) {
    tokio::time::timeout(std::time::Duration::from_secs(15), async {
        while s.health() != Health::Ready {
            tokio::time::sleep(std::time::Duration::from_millis(1)).await;
        }
    })
    .await
    .unwrap();
}
#[tokio::test]
async fn reset_admission_revokes_during_older_save_and_keeps_write_order() {
    let store = Arc::new(Store::new(None));
    let events = Arc::new(Events::new());
    let s = service(store.clone(), events.clone(), env());
    let (old_token, old_id) = credentials(&s).await;
    let version = s.credential_version();
    store.save_gate.arm();
    let mut issue = s
        .submit(Command::IssueSession {
            expected_version: version,
        })
        .unwrap();
    store.save_gate.entered().await;
    assert!(
        issue
            .wait_until(tokio::time::Instant::now() + std::time::Duration::from_millis(1))
            .await
            .unwrap()
            .is_none()
    );
    let mut reset = s.submit(Command::ResetToken).unwrap();
    assert_eq!(s.health(), Health::Rotating);
    assert!(s.credential_version().is_none());
    assert!(!s.verify_session(Some(&old_id)));
    let mut late = s
        .submit(Command::Login {
            token: old_token.clone(),
        })
        .unwrap();
    drop(issue);
    store.save_gate.resume();
    let Reply::ResetToken { token: new_token } = reset.wait().await.unwrap() else {
        panic!("reset reply")
    };
    assert!(matches!(
        late.wait().await.unwrap(),
        Reply::Login { session_id: None }
    ));
    assert_ne!(s.credential_version(), version);
    assert!(!s.verify_session(Some(&old_id)));
    assert!(
        events
            .ids
            .lock()
            .unwrap()
            .contains(&old_id.expose().to_string())
    );
    assert_eq!(store.max_active.load(Ordering::SeqCst), 1);
    {
        let attempts = store.attempts.lock().unwrap();
        assert_eq!(attempts[2]["sessions"].as_array().unwrap().len(), 2);
        assert_eq!(attempts[3]["sessions"], json!([]));
    }
    assert!(matches!(
        call(&s, Command::Login { token: new_token }).await.unwrap(),
        Reply::Login {
            session_id: Some(_)
        }
    ));
    stop(&s).await.unwrap();
}
#[tokio::test]
async fn dropped_reset_ticket_still_saves_and_revokes() {
    let store = Arc::new(Store::new(None));
    let events = Arc::new(Events::new());
    let s = service(store.clone(), events.clone(), env());
    let (_, id) = credentials(&s).await;
    let old = s.credential_version();
    store.save_gate.arm();
    drop(s.submit(Command::ResetToken).unwrap());
    assert!(!s.verify_session(Some(&id)));
    store.save_gate.entered().await;
    store.save_gate.resume();
    ready(&s).await;
    assert_ne!(s.credential_version(), old);
    assert_eq!(store.inner.value()["sessions"], json!([]));
    assert!(
        events
            .ids
            .lock()
            .unwrap()
            .contains(&id.expose().to_string())
    );
    stop(&s).await.unwrap();
}
#[tokio::test]
async fn failed_rotation_stays_closed_until_a_successful_rotation() {
    let store = Arc::new(Store::new(None));
    let events = Arc::new(Events::new());
    let environment = env();
    let s = service(store.clone(), events.clone(), environment.clone());
    let (old, id) = credentials(&s).await;
    let before = store.inner.value();
    store.fail_save.store(true, Ordering::SeqCst);
    assert!(matches!(
        call(&s, Command::ResetToken).await,
        Err(Error::Storage)
    ));
    assert_eq!(s.health(), Health::Failed);
    assert!(s.credential_version().is_none());
    assert!(!s.verify_session(Some(&id)));
    assert_eq!(store.inner.value(), before);
    assert!(
        events
            .ids
            .lock()
            .unwrap()
            .contains(&id.expose().to_string())
    );
    assert!(matches!(
        call(&s, Command::Login { token: old }).await.unwrap(),
        Reply::Login { session_id: None }
    ));
    let Reply::ResetToken { token } = call(&s, Command::ResetToken).await.unwrap() else {
        panic!("reset reply")
    };
    assert_eq!(s.health(), Health::Ready);
    assert!(matches!(
        call(&s, Command::Login { token }).await.unwrap(),
        Reply::Login {
            session_id: Some(_)
        }
    ));
    let before_entropy_failure = store.inner.value();
    environment.fail_entropy(true);
    assert!(matches!(
        call(&s, Command::ResetToken).await,
        Err(Error::Entropy)
    ));
    assert_eq!(s.health(), Health::Failed);
    assert!(s.credential_version().is_none());
    assert_eq!(store.inner.value(), before_entropy_failure);
    environment.fail_entropy(false);
    call(&s, Command::ResetToken).await.unwrap();
    assert_eq!(s.health(), Health::Ready);
    stop(&s).await.unwrap();
}
#[tokio::test]
async fn queue_bound_rejects_without_revoking_and_shutdown_drains() {
    let store = Arc::new(Store::new(None));
    let events = Arc::new(Events::new());
    let s = service(store.clone(), events, env());
    let (_, id) = credentials(&s).await;
    let version = s.credential_version();
    store.save_gate.arm();
    let mut jobs = vec![
        s.submit(Command::IssueSession {
            expected_version: None,
        })
        .unwrap(),
    ];
    store.save_gate.entered().await;
    for i in 1..MAX_AUTH_INTENTS {
        jobs.push(
            s.submit(Command::Logout {
                session_id: Secret::from_bytes([i as u8; 32]),
            })
            .unwrap(),
        );
    }
    assert_eq!(s.in_flight(), MAX_AUTH_INTENTS);
    assert!(matches!(s.submit(Command::ResetToken), Err(Error::Busy)));
    assert_eq!(s.credential_version(), version);
    assert!(s.verify_session(Some(&id)));
    store.save_gate.resume();
    for job in &mut jobs {
        job.wait().await.unwrap();
    }
    let mut shutdown = s.submit(Command::Shutdown).unwrap();
    assert!(!s.verify_session(Some(&id)));
    assert!(matches!(s.submit(Command::Initialize), Err(Error::Closed)));
    shutdown.wait().await.unwrap();
    tokio::time::timeout(std::time::Duration::from_secs(5), async {
        while s.health() != Health::Stopped {
            tokio::task::yield_now().await;
        }
    })
    .await
    .unwrap();
    assert_eq!(s.in_flight(), 0);
    assert_eq!(store.max_active.load(Ordering::SeqCst), 1);
}
#[tokio::test]
async fn queued_rotations_never_reactivate_between_saves() {
    let store = Arc::new(Store::new(None));
    let s = service(store.clone(), Arc::new(Events::new()), env());
    let (_, id) = credentials(&s).await;
    store.save_gate.arm();
    let mut first = s.submit(Command::ResetToken).unwrap();
    store.save_gate.entered().await;
    store.save_gate.arm();
    let mut second = s.submit(Command::ResetToken).unwrap();
    store.save_gate.resume();
    let Reply::ResetToken { token: first_token } = first.wait().await.unwrap() else {
        panic!("first reset")
    };
    store.save_gate.entered().await;
    assert_eq!(s.health(), Health::Rotating);
    assert!(s.credential_version().is_none());
    assert!(!s.verify_session(Some(&id)));
    store.save_gate.resume();
    let Reply::ResetToken {
        token: second_token,
    } = second.wait().await.unwrap()
    else {
        panic!("second reset")
    };
    assert_ne!(first_token, second_token);
    assert_eq!(s.health(), Health::Ready);
    assert!(matches!(
        call(&s, Command::Login { token: first_token })
            .await
            .unwrap(),
        Reply::Login { session_id: None }
    ));
    assert!(matches!(
        call(
            &s,
            Command::Login {
                token: second_token
            }
        )
        .await
        .unwrap(),
        Reply::Login {
            session_id: Some(_)
        }
    ));
    stop(&s).await.unwrap();
}
#[tokio::test]
async fn reset_accepted_before_load_cannot_restore_old_authority() {
    let id = Secret::from_bytes([81; 32]);
    let raw = json!({"schema_version":1,"credential":{"state":"uninitialized"},"sessions":[{"verifier":verifier(&id),"issued_ms":1_799_999_000_000u64,"last_used_ms":1_800_000_000_000u64}]});
    let store = Arc::new(Store::new(Some(
        AuthData::parse(&serde_json::to_vec(&raw).unwrap()).unwrap(),
    )));
    store.load_gate.arm();
    let s = service(store.clone(), Arc::new(Events::new()), env());
    let mut init = s.submit(Command::Initialize).unwrap();
    store.load_gate.entered().await;
    let mut reset = s.submit(Command::ResetToken).unwrap();
    assert_eq!(s.health(), Health::Rotating);
    assert!(!s.verify_session(Some(&id)));
    store.load_gate.resume();
    init.wait().await.unwrap();
    reset.wait().await.unwrap();
    assert!(!s.verify_session(Some(&id)));
    assert_eq!(store.inner.value()["sessions"], json!([]));
    stop(&s).await.unwrap();
}
struct InvalidStorage;
impl AuthStorage for InvalidStorage {
    fn load(&self) -> StorageFuture<'_, Option<AuthData>> {
        Box::pin(async { Err(Error::InvalidData) })
    }
    fn save(&self, _: AuthData) -> StorageFuture<'_, ()> {
        panic!("invalid storage must never be overwritten")
    }
}
#[tokio::test]
async fn invalid_storage_never_creates_fresh_auth() {
    let s = AuthService::start_for_test(
        Arc::new(InvalidStorage),
        Options::default(),
        Arc::new(Events::new()),
        env(),
    )
    .unwrap();
    assert!(matches!(
        call(&s, Command::Initialize).await,
        Err(Error::InvalidData)
    ));
    assert!(matches!(
        call(&s, Command::EnsureToken).await,
        Err(Error::InvalidData)
    ));
    assert!(matches!(
        call(&s, Command::ResetToken).await,
        Err(Error::InvalidData)
    ));
    assert_eq!(s.health(), Health::Failed);
    assert!(s.credential_version().is_none());
    stop(&s).await.unwrap();
}
#[tokio::test]
async fn accepted_work_drains_after_all_callers_drop() {
    let store = Arc::new(Store::new(None));
    let events = Arc::new(Events::new());
    let s = service(store.clone(), events, env());
    call(&s, Command::Initialize).await.unwrap();
    store.save_gate.arm();
    drop(
        s.submit(Command::IssueSession {
            expected_version: None,
        })
        .unwrap(),
    );
    store.save_gate.entered().await;
    drop(s.submit(Command::ResetToken).unwrap());
    drop(s);
    store.save_gate.resume();
    tokio::time::timeout(std::time::Duration::from_secs(15), async {
        while Arc::strong_count(&store) != 1 {
            tokio::time::sleep(std::time::Duration::from_millis(1)).await;
        }
    })
    .await
    .unwrap();
    assert_eq!(store.inner.value()["sessions"], json!([]));
    assert!(store.inner.value()["credential"]["record"].is_object());
    assert_eq!(store.max_active.load(Ordering::SeqCst), 1);
}
#[tokio::test]
async fn reply_consumption_and_input_rejection_are_explicit() {
    let store = Arc::new(Store::new(None));
    let s = service(store, Arc::new(Events::new()), env());
    let mut op = s.submit(Command::Initialize).unwrap();
    assert!(matches!(op.wait().await.unwrap(), Reply::Unit));
    assert!(matches!(op.wait().await, Err(Error::AlreadyCompleted)));
    assert_eq!(
        Secret::parse(&"x".repeat(65_537)),
        Err(Error::InvalidCredential)
    );
    assert_eq!(s.in_flight(), 0);
    stop(&s).await.unwrap();
}
struct PanickingSink {
    armed: AtomicBool,
    calls: AtomicUsize,
}
impl RevocationSink for PanickingSink {
    fn revoked(&self, _: &Secret) {
        self.calls.fetch_add(1, Ordering::SeqCst);
        assert!(
            !self.armed.swap(false, Ordering::SeqCst),
            "dummy sink failure"
        );
    }
}
#[tokio::test]
async fn sink_panic_fails_service_closed() {
    let store = Arc::new(Store::new(None));
    let sink = Arc::new(PanickingSink {
        armed: AtomicBool::new(false),
        calls: AtomicUsize::new(0),
    });
    let s = service(store, sink.clone(), env());
    let (_, id) = credentials(&s).await;
    sink.armed.store(true, Ordering::SeqCst);
    assert!(matches!(
        call(&s, Command::ResetToken).await,
        Err(Error::Internal)
    ));
    assert!(!s.verify_session(Some(&id)));
    tokio::time::timeout(std::time::Duration::from_secs(5), async {
        while s.health() != Health::Stopped {
            tokio::task::yield_now().await;
        }
    })
    .await
    .unwrap();
    assert!(s.credential_version().is_none());
    assert!(matches!(s.submit(Command::Initialize), Err(Error::Closed)));
    assert!(sink.calls.load(Ordering::SeqCst) > 0);
}

#[test]
fn runtime_shutdown_invalidates_loaded_authority() {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    let store = Arc::new(Store::new(None));
    let events = Arc::new(Events::new());
    let (service, id) = runtime.block_on(async {
        let service = service(store, events.clone(), env());
        let Reply::Session { session_id } = call(
            &service,
            Command::IssueSession {
                expected_version: None,
            },
        )
        .await
        .unwrap() else {
            panic!("session reply")
        };
        assert!(service.verify_session(Some(&session_id)));
        (service, session_id)
    });
    drop(runtime);
    assert_eq!(service.health(), Health::Stopped);
    assert!(!service.verify_session(Some(&id)));
    assert!(service.credential_version().is_none());
    assert_eq!(events.ids.lock().unwrap().len(), 1);
}

fn abort_with_pending_revocation(stage: &str) {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    let store = Arc::new(Store::new(None));
    let events = Arc::new(Events::new());
    let (service, id) = runtime.block_on(async {
        let service = service(store.clone(), events.clone(), env());
        let (_, id) = credentials(&service).await;
        store.save_gate.arm();
        let command = if stage == "queued-reset" {
            Command::IssueSession {
                expected_version: None,
            }
        } else if stage == "active-logout" {
            Command::Logout {
                session_id: id.clone(),
            }
        } else {
            Command::ResetToken
        };
        drop(service.submit(command).unwrap());
        store.save_gate.entered().await;
        if stage == "queued-reset" {
            drop(service.submit(Command::ResetToken).unwrap());
        }
        (service, id)
    });
    drop(runtime);
    assert_eq!(service.health(), Health::Stopped);
    assert!(!service.verify_session(Some(&id)));
    assert!(
        events
            .ids
            .lock()
            .unwrap()
            .contains(&id.expose().to_string()),
        "pending revocation lost during runtime abort: {stage}"
    );
    assert_eq!(store.active.load(Ordering::SeqCst), 0);
}
#[test]
fn runtime_abort_active_reset_notifies() {
    abort_with_pending_revocation("active-reset");
}
#[test]
fn runtime_abort_queued_reset_notifies() {
    abort_with_pending_revocation("queued-reset");
}
#[test]
fn runtime_abort_active_logout_notifies() {
    abort_with_pending_revocation("active-logout");
}
#[tokio::test]
async fn failed_logout_still_notifies_invalidated_session() {
    let store = Arc::new(Store::new(None));
    let events = Arc::new(Events::new());
    let service = service(store.clone(), events.clone(), env());
    let (_, id) = credentials(&service).await;
    store.fail_save.store(true, Ordering::SeqCst);
    assert!(matches!(
        call(
            &service,
            Command::Logout {
                session_id: id.clone()
            }
        )
        .await,
        Err(Error::Storage)
    ));
    assert!(!service.verify_session(Some(&id)));
    assert!(
        events
            .ids
            .lock()
            .unwrap()
            .contains(&id.expose().to_string()),
        "failed logout lost invalidation notification"
    );
    stop(&service).await.unwrap();
}

#[tokio::test]
async fn native_restart_touch_expiry_and_secret_non_disclosure() {
    let store = Arc::new(Store::new(None));
    let environment = env();
    let s = service(store.clone(), Arc::new(Events::new()), environment.clone());
    let (token, id) = credentials(&s).await;
    let generation = s.credential_version().unwrap();
    assert_eq!(generation.get_version_num(), 4);
    let saved = store.inner.value().to_string();
    assert!(!saved.contains(token.expose()));
    assert!(!saved.contains(id.expose()));
    stop(&s).await.unwrap();
    let s = service(store.clone(), Arc::new(Events::new()), environment.clone());
    call(&s, Command::Initialize).await.unwrap();
    assert_eq!(s.credential_version(), Some(generation));
    assert!(s.verify_session(Some(&id)));
    let now = 1_800_000_000_000;
    environment.set_now(now + TOUCH_PERSIST_INTERVAL_MS);
    assert!(s.verify_session(Some(&id)));
    call(&s, Command::PersistTouched).await.unwrap();
    assert_eq!(
        store.inner.value()["sessions"][0]["last_used_ms"],
        json!(now + TOUCH_PERSIST_INTERVAL_MS)
    );
    environment.set_now(0);
    assert!(s.verify_session(Some(&id)));
    environment.set_now(now + TOUCH_PERSIST_INTERVAL_MS + SESSION_TTL_MS);
    assert!(s.verify_session(Some(&id))); // inclusive expiry boundary refreshes activity
    environment.set_now(now + TOUCH_PERSIST_INTERVAL_MS + 2 * SESSION_TTL_MS + 1);
    assert!(!s.verify_session(Some(&id)));
    stop(&s).await.unwrap();
}

#[tokio::test]
async fn native_session_limit_and_generation_fence() {
    let sessions:Vec<_>=(0..MAX_SESSIONS).map(|i|{
        let mut bytes=[0;32]; bytes[..8].copy_from_slice(&(i as u64).to_be_bytes());
        json!({"verifier":verifier(&Secret::from_bytes(bytes)),"issued_ms":0,"last_used_ms":1_800_000_000_000u64})
    }).collect();
    let data = AuthData::parse(
        &serde_json::to_vec(
            &json!({"schema_version":1,"credential":{"state":"uninitialized"},"sessions":sessions}),
        )
        .unwrap(),
    )
    .unwrap();
    let store = Arc::new(Store::new(Some(data)));
    let s = service(store, Arc::new(Events::new()), env());
    assert!(matches!(
        call(
            &s,
            Command::IssueSession {
                expected_version: None
            }
        )
        .await,
        Err(Error::LimitExceeded)
    ));
    let old = s.credential_version();
    let Reply::ResetToken { token } = call(&s, Command::ResetToken).await.unwrap() else {
        panic!("reset")
    };
    let version = s.credential_version().unwrap();
    assert_ne!(Some(version), old);
    call(&s, Command::ResetToken).await.unwrap();
    assert!(matches!(
        call(
            &s,
            Command::IssueSession {
                expected_version: Some(version)
            }
        )
        .await,
        Err(Error::AuthenticationChanged)
    ));
    assert!(matches!(
        call(&s, Command::Login { token }).await.unwrap(),
        Reply::Login { session_id: None }
    ));
    stop(&s).await.unwrap();
}

async fn extra_settings(
    s: &AuthService,
    owner: &Secret,
    action: &str,
    value: &str,
) -> Result<serde_json::Value> {
    let version = s.credential_version().unwrap();
    let action = match action {
        "status" => LoginSettings::Status,
        "issue" => LoginSettings::Issue,
        "revoke" => LoginSettings::Revoke,
        "begin" => LoginSettings::Begin {
            label: value.into(),
        },
        "cancel" => LoginSettings::Cancel,
        "confirm" => LoginSettings::Confirm { code: value.into() },
        "remove" => LoginSettings::Remove { id: value.into() },
        _ => panic!("unknown action"),
    };
    match call(
        s,
        Command::LoginSettings {
            owner: owner.clone(),
            version,
            action,
        },
    )
    .await?
    {
        Reply::Settings(value) => Ok(value),
        _ => panic!("settings reply"),
    }
}
fn totp_for_test(secret: &str, now: u64) -> String {
    let secret = data_encoding::BASE32_NOPAD
        .decode(secret.as_bytes())
        .unwrap();
    let key = ring::hmac::Key::new(ring::hmac::HMAC_SHA1_FOR_LEGACY_USE_ONLY, &secret);
    let digest = ring::hmac::sign(&key, &(now / 30_000).to_be_bytes());
    let bytes = digest.as_ref();
    let offset = (bytes[19] & 15) as usize;
    let n = u32::from_be_bytes(bytes[offset..offset + 4].try_into().unwrap()) & 0x7fff_ffff;
    format!("{:06}", n % 1_000_000)
}
#[tokio::test]
async fn additional_login_single_use_owner_and_persistent_replay() {
    let store = Arc::new(Store::new(None));
    let environment = env();
    let s = service(store.clone(), Arc::new(Events::new()), environment.clone());
    let (_, owner) = credentials(&s).await;
    let code = extra_settings(&s, &owner, "issue", "").await.unwrap()["code"]
        .as_str()
        .unwrap()
        .to_owned();
    assert_eq!(code.len(), 12);
    let command = || Command::AdditionalLogin {
        method: "otp".into(),
        code: code.clone(),
    };
    let mut first = s.submit(command()).unwrap();
    let mut second = s.submit(command()).unwrap();
    assert!(matches!(
        first.wait().await.unwrap(),
        Reply::Login {
            session_id: Some(_)
        }
    ));
    assert!(matches!(
        second.wait().await.unwrap(),
        Reply::Login { session_id: None }
    ));
    let begin = extra_settings(&s, &owner, "begin", " phone ")
        .await
        .unwrap();
    let secret = begin["secret"].as_str().unwrap();
    let current = 1_800_000_000_000;
    let code = totp_for_test(secret, current);
    let other = Secret::from_bytes([99; 32]);
    assert_eq!(
        extra_settings(&s, &other, "confirm", &code)
            .await
            .unwrap_err(),
        Error::AuthenticationChanged
    );
    extra_settings(&s, &owner, "confirm", &code).await.unwrap();
    assert!(matches!(
        call(
            &s,
            Command::AdditionalLogin {
                method: "totp".into(),
                code: code.clone()
            }
        )
        .await
        .unwrap(),
        Reply::Login { session_id: None }
    ));
    environment.set_now(current + 30_000);
    let code = totp_for_test(secret, current + 30_000);
    assert!(matches!(
        call(
            &s,
            Command::AdditionalLogin {
                method: "totp".into(),
                code: code.clone()
            }
        )
        .await
        .unwrap(),
        Reply::Login {
            session_id: Some(_)
        }
    ));
    stop(&s).await.unwrap();
    let restarted = service(store, Arc::new(Events::new()), environment);
    call(&restarted, Command::Initialize).await.unwrap();
    assert!(matches!(
        call(
            &restarted,
            Command::AdditionalLogin {
                method: "totp".into(),
                code
            }
        )
        .await
        .unwrap(),
        Reply::Login { session_id: None }
    ));
    let devices = extra_settings(&restarted, &owner, "status", "")
        .await
        .unwrap();
    let id = devices["devices"][0]["id"].as_str().unwrap();
    extra_settings(&restarted, &owner, "remove", id)
        .await
        .unwrap();
    assert!(
        extra_settings(&restarted, &owner, "status", "")
            .await
            .unwrap()["devices"]
            .as_array()
            .unwrap()
            .is_empty()
    );
    stop(&restarted).await.unwrap();
}
#[tokio::test]
async fn issue_storage_failure_never_publishes_new_session() {
    let store = Arc::new(Store::new(None));
    let s = service(store.clone(), Arc::new(Events::new()), env());
    let (_, owner) = credentials(&s).await;
    let before = s.snapshot().unwrap().session_count();
    store.fail_save.store(true, Ordering::SeqCst);
    assert!(matches!(
        call(
            &s,
            Command::IssueSession {
                expected_version: s.credential_version()
            }
        )
        .await,
        Err(Error::Storage)
    ));
    assert_eq!(s.snapshot().unwrap().session_count(), before);
    assert!(!s.verify_session(Some(&owner)));
    assert_eq!(s.health(), Health::Failed);
    stop(&s).await.unwrap();
}
#[tokio::test]
async fn pending_cancel_expiry_and_reset_during_additional_login_save() {
    let store = Arc::new(Store::new(None));
    let environment = env();
    let s = service(store.clone(), Arc::new(Events::new()), environment.clone());
    let (_, owner) = credentials(&s).await;
    let pending = extra_settings(&s, &owner, "begin", "phone").await.unwrap();
    let code = totp_for_test(pending["secret"].as_str().unwrap(), 1_800_000_000_000);
    extra_settings(&s, &owner, "cancel", "").await.unwrap();
    assert_eq!(
        extra_settings(&s, &owner, "confirm", &code)
            .await
            .unwrap_err(),
        Error::InvalidCredential
    );
    extra_settings(&s, &owner, "begin", "phone").await.unwrap();
    environment.set_now(1_800_000_300_000);
    assert_eq!(
        extra_settings(&s, &owner, "confirm", &code)
            .await
            .unwrap_err(),
        Error::InvalidCredential
    );
    let code = extra_settings(&s, &owner, "issue", "").await.unwrap()["code"]
        .as_str()
        .unwrap()
        .to_owned();
    store.save_gate.arm();
    let mut login = s
        .submit(Command::AdditionalLogin {
            method: "otp".into(),
            code,
        })
        .unwrap();
    store.save_gate.entered().await;
    let mut reset = s.submit(Command::ResetToken).unwrap();
    store.save_gate.resume();
    assert!(matches!(
        login.wait().await.unwrap(),
        Reply::Login { session_id: None }
    ));
    assert!(matches!(
        reset.wait().await.unwrap(),
        Reply::ResetToken { .. }
    ));
    assert_eq!(s.snapshot().unwrap().session_count(), 0);
    stop(&s).await.unwrap();
}
#[tokio::test]
async fn cancelled_confirm_waiter_does_not_cancel_accepted_save() {
    let store = Arc::new(Store::new(None));
    let s = service(store.clone(), Arc::new(Events::new()), env());
    let (_, owner) = credentials(&s).await;
    let pending = extra_settings(&s, &owner, "begin", "phone").await.unwrap();
    let code = totp_for_test(pending["secret"].as_str().unwrap(), 1_800_000_000_000);
    store.save_gate.arm();
    let operation = s
        .submit(Command::LoginSettings {
            owner: owner.clone(),
            version: s.credential_version().unwrap(),
            action: LoginSettings::Confirm { code },
        })
        .unwrap();
    store.save_gate.entered().await;
    drop(operation);
    store.save_gate.resume();
    let status = extra_settings(&s, &owner, "status", "").await.unwrap();
    assert_eq!(status["devices"].as_array().unwrap().len(), 1);
    stop(&s).await.unwrap();
}
#[tokio::test]
async fn pending_limit_replacement_and_confirmation_attempt_limit() {
    let store = Arc::new(Store::new(None));
    let s = service(store, Arc::new(Events::new()), env());
    let (token, first) = credentials(&s).await;
    let mut owners = vec![first];
    for _ in 1..17 {
        let Reply::Login {
            session_id: Some(id),
        } = call(
            &s,
            Command::Login {
                token: token.clone(),
            },
        )
        .await
        .unwrap()
        else {
            panic!("login");
        };
        owners.push(id);
    }
    for owner in &owners[..16] {
        extra_settings(&s, owner, "begin", "phone").await.unwrap();
    }
    extra_settings(&s, &owners[0], "begin", "replacement")
        .await
        .unwrap();
    assert_eq!(
        extra_settings(&s, &owners[16], "begin", "overflow")
            .await
            .unwrap_err(),
        Error::InvalidCredential
    );
    for _ in 0..6 {
        assert_eq!(
            extra_settings(&s, &owners[0], "confirm", "invalid")
                .await
                .unwrap_err(),
            Error::InvalidCredential
        );
    }
    extra_settings(&s, &owners[16], "begin", "now available")
        .await
        .unwrap();
    assert_eq!(
        extra_settings(&s, &owners[16], "begin", &"😀".repeat(33))
            .await
            .unwrap_err(),
        Error::InvalidCredential
    );
    stop(&s).await.unwrap();
}
