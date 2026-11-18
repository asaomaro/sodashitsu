use super::*;
use crate::{
    auth::{AuthService, Command, Options, Reply},
    runtime::{auth_command, finish_auth},
};
use sodashitsu_machines::{Profile, RemoteDirectory, Target};
use std::{
    os::unix::fs::PermissionsExt,
    path::PathBuf,
    sync::atomic::{AtomicBool, Ordering},
};
fn id() -> Uuid {
    sodashitsu_domain::new_id().unwrap()
}
pub(in crate::runtime::machines) struct Fixture {
    pub(in crate::runtime::machines) path: PathBuf,
    pub(in crate::runtime::machines) files: Arc<StateFiles>,
    pub(in crate::runtime::machines) clients: Arc<Clients>,
    pub(in crate::runtime::machines) auth: AuthService,
    pub(in crate::runtime::machines) grant: CallerGrant,
    pub(in crate::runtime::machines) token: crate::auth::Secret,
}
impl Fixture {
    pub(in crate::runtime::machines) async fn new() -> Self {
        let path = std::env::temp_dir().join(format!("soda-machine-catalog-{}", id()));
        let clients = Clients::new();
        let (files, _) = StateFiles::open(path.clone(), clients.clone())
            .await
            .unwrap();
        let auth = AuthService::start(files.clone(), Options::default(), clients.clone()).unwrap();
        auth_command(&auth, Command::Initialize).await.unwrap();
        let Reply::TokenIssue {
            token: Some(token), ..
        } = auth_command(&auth, Command::EnsureToken).await.unwrap()
        else {
            panic!("token")
        };
        let Reply::Login {
            session_id: Some(secret),
        } = auth_command(
            &auth,
            Command::Login {
                token: token.clone(),
            },
        )
        .await
        .unwrap()
        else {
            panic!("login")
        };
        let grant = CallerGrant::new(auth.clone(), clients.clone(), secret).unwrap();
        Self {
            path,
            files,
            clients,
            auth,
            grant,
            token,
        }
    }
    pub(in crate::runtime::machines) async fn store(&self) -> Arc<Store> {
        Store::load(self.files.clone(), self.clients.clone())
            .await
            .unwrap()
    }
    pub(in crate::runtime::machines) async fn finish(self, store: Arc<Store>) {
        store.drain().await;
        assert_eq!(store.in_flight(), 0);
        drop(store);
        self.clients.stop();
        finish_auth(&self.auth, &self.files).await.unwrap();
        drop(self.grant);
        drop(self.auth);
        drop(self.files);
        std::fs::remove_dir_all(self.path).unwrap();
    }
}
fn next() -> Catalog {
    Catalog::new(
        id(),
        vec![
            Profile::new(
                id(),
                "private",
                Target::parse("fixture").unwrap(),
                RemoteDirectory::parse("/状態 $ (inert)").unwrap(),
                true,
            )
            .unwrap(),
        ],
    )
    .unwrap()
}
fn live() -> Check {
    Arc::new(|| Ok(()))
}
fn hook(
    store: &Store,
    phase: Phase,
) -> (
    tokio::sync::oneshot::Receiver<()>,
    std::sync::mpsc::Sender<()>,
) {
    let (entered, ready) = tokio::sync::oneshot::channel();
    let (release, wait) = std::sync::mpsc::channel();
    assert!(
        store
            .hooks
            .lock()
            .unwrap()
            .replace(Hook {
                phase,
                entered,
                release: wait
            })
            .is_none()
    );
    (ready, release)
}
#[tokio::test]
async fn missing_catalog_is_native_empty_and_actual_save_restores_exact_ids_and_private_mode() {
    let f = Fixture::new().await;
    let store = f.store().await;
    let before = store.current().unwrap();
    assert!(before.machines().is_empty());
    assert!(!f.path.join(FILE).exists());
    let value = next();
    let mut changed = store.changed();
    let report = store
        .save(f.grant.clone(), before.revision(), value.clone(), live())
        .unwrap()
        .wait()
        .await
        .unwrap();
    assert_eq!(report.effect, TargetEffect::Replaced);
    assert!(report.known && report.error.is_none() && !report.cleanup_incomplete);
    assert_eq!(report.catalog, value);
    changed.changed().await.unwrap();
    assert_eq!(*changed.borrow(), value.revision());
    assert_eq!(
        std::fs::metadata(f.path.join(FILE))
            .unwrap()
            .permissions()
            .mode()
            & 0o777,
        0o600
    );
    let loaded = f.store().await;
    assert_eq!(loaded.current().unwrap(), value);
    drop(loaded);
    f.finish(store).await;
}
#[tokio::test]
async fn malformed_unknown_duplicate_oversized_symlink_and_hardlink_catalogs_are_not_repaired() {
    let f = Fixture::new().await;
    let path = f.path.join(FILE);
    let bytes = next().encode().unwrap();
    for bytes in [
        b"{}".to_vec(),
        b"{\"version\":2,\"revision\":\"bad\",\"machines\":[]}".to_vec(),
        b"{\"version\":1,\"version\":1}".to_vec(),
        vec![b' '; limits::CATALOG_BYTES + 1],
    ] {
        std::fs::write(&path, &bytes).unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600)).unwrap();
        assert!(matches!(
            Store::load(f.files.clone(), f.clients.clone()).await,
            Err(Error::InvalidState)
        ));
        assert_eq!(std::fs::read(&path).unwrap(), bytes);
    }
    std::fs::remove_file(&path).unwrap();
    let target = f.path.join("other");
    std::fs::write(&target, &bytes).unwrap();
    std::fs::set_permissions(&target, std::fs::Permissions::from_mode(0o600)).unwrap();
    std::os::unix::fs::symlink(&target, &path).unwrap();
    assert!(
        Store::load(f.files.clone(), f.clients.clone())
            .await
            .is_err()
    );
    assert!(
        std::fs::symlink_metadata(&path)
            .unwrap()
            .file_type()
            .is_symlink()
    );
    std::fs::remove_file(&path).unwrap();
    std::fs::hard_link(&target, &path).unwrap();
    assert!(
        Store::load(f.files.clone(), f.clients.clone())
            .await
            .is_err()
    );
    std::fs::remove_file(&path).unwrap();
    std::fs::remove_file(&target).unwrap();
    std::fs::write(&path, &bytes).unwrap();
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o644)).unwrap();
    assert!(
        Store::load(f.files.clone(), f.clients.clone())
            .await
            .is_err()
    );
    assert_eq!(std::fs::read(&path).unwrap(), bytes);
    std::fs::remove_file(&path).unwrap();
    let store = f.store().await;
    f.finish(store).await;
}
#[tokio::test]
async fn stale_revision_foreign_runtime_and_revoked_actual_caller_never_enter_save() {
    let f = Fixture::new().await;
    let other = Fixture::new().await;
    let store = f.store().await;
    let revision = store.current().unwrap().revision();
    assert!(matches!(
        store.save(f.grant.clone(), id(), next(), live()),
        Err(Error::Conflict)
    ));
    assert!(matches!(
        store.save(other.grant.clone(), revision, next(), live()),
        Err(Error::Unauthorized)
    ));
    auth_command(
        &f.auth,
        Command::Logout {
            session_id: f.grant.session(),
        },
    )
    .await
    .unwrap();
    assert!(matches!(
        store.save(f.grant.clone(), revision, next(), live()),
        Err(Error::Unauthorized)
    ));
    assert!(!f.path.join(FILE).exists());
    let other_store = other.store().await;
    other.finish(other_store).await;
    f.finish(store).await;
}
#[tokio::test]
async fn cancellation_after_prepare_checks_actual_intent_again_and_preserves_old_catalog() {
    let f = Fixture::new().await;
    let store = f.store().await;
    let before = store.current().unwrap();
    let cancelled = Arc::new(AtomicBool::new(false));
    let flag = cancelled.clone();
    let check: Check = Arc::new(move || {
        if flag.load(Ordering::Acquire) {
            Err(Error::Closed)
        } else {
            Ok(())
        }
    });
    let (ready, release) = hook(&store, Phase::Prepared);
    let mut ticket = store
        .save(f.grant.clone(), before.revision(), next(), check)
        .unwrap();
    ready.await.unwrap();
    cancelled.store(true, Ordering::Release);
    release.send(()).unwrap();
    let report = ticket.wait().await.unwrap();
    assert_eq!(report.effect, TargetEffect::None);
    assert_eq!(report.error, Some(Error::Conflict));
    assert_eq!(store.current().unwrap(), before);
    assert!(!f.path.join(FILE).exists());
    f.finish(store).await;
}
#[tokio::test]
async fn logout_after_prepare_rechecks_actual_auth_before_rename() {
    let f = Fixture::new().await;
    let store = f.store().await;
    let before = store.current().unwrap();
    let (ready, release) = hook(&store, Phase::Prepared);
    let mut ticket = store
        .save(f.grant.clone(), before.revision(), next(), live())
        .unwrap();
    ready.await.unwrap();
    auth_command(
        &f.auth,
        Command::Logout {
            session_id: f.grant.session(),
        },
    )
    .await
    .unwrap();
    release.send(()).unwrap();
    let report = ticket.wait().await.unwrap();
    assert_eq!(report.effect, TargetEffect::None);
    assert!(report.error.is_some());
    assert_eq!(store.current().unwrap(), before);
    f.finish(store).await;
}
#[tokio::test]
async fn cancelled_observer_after_known_rename_keeps_owner_and_publishes_despite_logout() {
    let f = Fixture::new().await;
    let store = f.store().await;
    let before = store.current().unwrap();
    let value = next();
    let (ready, release) = hook(&store, Phase::Committed);
    let ticket = store
        .save(f.grant.clone(), before.revision(), value.clone(), live())
        .unwrap();
    ready.await.unwrap();
    drop(ticket);
    auth_command(
        &f.auth,
        Command::Logout {
            session_id: f.grant.session(),
        },
    )
    .await
    .unwrap();
    assert_eq!(
        Catalog::parse(&std::fs::read(f.path.join(FILE)).unwrap()).unwrap(),
        value
    );
    assert_eq!(store.current().unwrap(), before);
    let owned = store.clone();
    let mut drain = tokio::spawn(async move { owned.drain().await });
    assert!(
        tokio::time::timeout(Duration::from_millis(20), &mut drain)
            .await
            .is_err()
    );
    assert!(store.in_flight() > 0);
    release.send(()).unwrap();
    drain.await.unwrap();
    assert_eq!(store.current().unwrap(), value);
    f.finish(store).await;
}
#[tokio::test]
async fn external_disk_identity_change_after_prepare_is_not_overwritten_and_seals_admission() {
    let f = Fixture::new().await;
    let store = f.store().await;
    let before = next();
    store
        .save(
            f.grant.clone(),
            store.current().unwrap().revision(),
            before.clone(),
            live(),
        )
        .unwrap()
        .wait()
        .await
        .unwrap();
    let (ready, release) = hook(&store, Phase::Prepared);
    let mut ticket = store
        .save(f.grant.clone(), before.revision(), next(), live())
        .unwrap();
    ready.await.unwrap();
    let external = next();
    std::fs::write(f.path.join(FILE), external.encode().unwrap()).unwrap();
    std::fs::set_permissions(f.path.join(FILE), std::fs::Permissions::from_mode(0o600)).unwrap();
    release.send(()).unwrap();
    let report = ticket.wait().await.unwrap();
    assert_eq!(report.effect, TargetEffect::None);
    assert!(!report.known);
    assert_eq!(
        Catalog::parse(&std::fs::read(f.path.join(FILE)).unwrap()).unwrap(),
        external
    );
    assert!(matches!(store.current(), Err(Error::OutcomeUnknown)));
    assert!(matches!(
        store.save(f.grant.clone(), before.revision(), next(), live()),
        Err(Error::OutcomeUnknown)
    ));
    f.finish(store).await;
}
#[tokio::test]
async fn same_expected_revision_is_serialized_and_eight_actual_owners_bound_queue() {
    let f = Fixture::new().await;
    let store = f.store().await;
    let before = store.current().unwrap();
    let value = next();
    let (ready, release) = hook(&store, Phase::BeforeRead);
    let mut first = store
        .save(f.grant.clone(), before.revision(), value.clone(), live())
        .unwrap();
    ready.await.unwrap();
    let mut queued = vec![];
    for _ in 1..8 {
        queued.push(
            store
                .save(f.grant.clone(), before.revision(), next(), live())
                .unwrap(),
        );
    }
    assert!(matches!(
        store.save(f.grant.clone(), before.revision(), next(), live()),
        Err(Error::Busy)
    ));
    assert_eq!(store.in_flight(), 8);
    release.send(()).unwrap();
    assert_eq!(first.wait().await.unwrap().effect, TargetEffect::Replaced);
    for mut ticket in queued {
        let report = ticket.wait().await.unwrap();
        assert_eq!(report.effect, TargetEffect::None);
        assert_eq!(report.error, Some(Error::Conflict));
    }
    assert_eq!(store.current().unwrap(), value);
    f.finish(store).await;
}

#[tokio::test]
async fn a_second_accepted_save_cannot_run_while_first_actual_worker_is_paused() {
    let f = Fixture::new().await;
    let store = f.store().await;
    let revision = store.current().unwrap().revision();
    let (ready, release) = hook(&store, Phase::BeforeRead);
    let mut first = store
        .save(f.grant.clone(), revision, next(), live())
        .unwrap();
    ready.await.unwrap();
    let mut second = store
        .save(f.grant.clone(), revision, next(), live())
        .unwrap();
    let premature = tokio::time::timeout(Duration::from_millis(30), second.wait())
        .await
        .is_ok();
    release.send(()).unwrap();
    let _ = first.wait().await.unwrap();
    let _ = second.wait().await.unwrap();
    f.finish(store).await;
    assert!(
        !premature,
        "single writer must own exclusion through real publication"
    );
}

#[tokio::test]
async fn known_rename_with_failed_post_read_reports_saved_catalog_but_seals_uncertain_disk() {
    let f = Fixture::new().await;
    let store = f.store().await;
    let before = store.current().unwrap();
    let saved = next();
    let (ready, release) = hook(&store, Phase::Committed);
    let mut ticket = store
        .save(f.grant.clone(), before.revision(), saved.clone(), live())
        .unwrap();
    ready.await.unwrap();
    let foreign = next();
    std::fs::write(f.path.join(FILE), foreign.encode().unwrap()).unwrap();
    release.send(()).unwrap();
    let report = ticket.wait().await.unwrap();
    assert_eq!(report.effect, TargetEffect::Replaced);
    assert_eq!(report.catalog, saved);
    assert!(!report.known && report.error.is_some());
    assert!(matches!(store.current(), Err(Error::OutcomeUnknown)));
    assert_eq!(
        Catalog::parse(&std::fs::read(f.path.join(FILE)).unwrap()).unwrap(),
        foreign
    );
    f.finish(store).await;
}

#[tokio::test]
async fn actual_namespace_damage_before_commit_faults_clients_and_never_publishes_candidate() {
    let f = Fixture::new().await;
    let store = f.store().await;
    let before = store.current().unwrap();
    let (ready, release) = hook(&store, Phase::Prepared);
    let mut ticket = store
        .save(f.grant.clone(), before.revision(), next(), live())
        .unwrap();
    ready.await.unwrap();
    let lock = f.path.join("server.lock");
    std::fs::set_permissions(&lock, std::fs::Permissions::from_mode(0o644)).unwrap();
    release.send(()).unwrap();
    let report = ticket.wait().await.unwrap();
    std::fs::set_permissions(&lock, std::fs::Permissions::from_mode(0o600)).unwrap();
    assert_eq!(report.effect, TargetEffect::None);
    assert_eq!(report.catalog, before);
    assert!(!report.known);
    assert_eq!(f.clients.status(), Status::Fault);
    assert!(f.grant.check().is_err());
    assert!(!f.path.join(FILE).exists());
    f.finish(store).await;
}

#[tokio::test]
async fn actual_create_only_collision_after_last_check_seals_instead_of_claiming_old_empty_catalog()
{
    let f = Fixture::new().await;
    let store = f.store().await;
    let before = store.current().unwrap();
    let (ready, release) = hook(&store, Phase::Checked);
    let mut ticket = store
        .save(f.grant.clone(), before.revision(), next(), live())
        .unwrap();
    ready.await.unwrap();
    let external = next();
    std::fs::write(f.path.join(FILE), external.encode().unwrap()).unwrap();
    std::fs::set_permissions(f.path.join(FILE), std::fs::Permissions::from_mode(0o600)).unwrap();
    release.send(()).unwrap();
    let report = ticket.wait().await.unwrap();
    let actual = Catalog::parse(&std::fs::read(f.path.join(FILE)).unwrap()).unwrap();
    let current = store.current();
    f.finish(store).await;
    assert_eq!(report.effect, TargetEffect::None);
    assert_eq!(actual, external);
    assert!(
        !report.known,
        "actual CreateOnly collision must seal catalog admission"
    );
    assert!(matches!(current, Err(Error::OutcomeUnknown)));
}
