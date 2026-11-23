use super::*;

#[tokio::test]
async fn distinguishes_missing_root_from_wrong_file_types() {
    let outside = tempfile::tempdir().unwrap();
    let missing = outside.path().join("missing");
    assert_eq!(Located::read(missing).await.err(), Some(Error::Unavailable));

    let file = outside.path().join("file");
    std::fs::write(&file, b"").unwrap();
    assert_eq!(Located::read(file).await.err(), Some(Error::InvalidState));

    let link = outside.path().join("link");
    std::os::unix::fs::symlink(outside.path().join("absent"), &link).unwrap();
    assert_eq!(Located::read(link).await.err(), Some(Error::InvalidState));
}
use crate::runtime::{bridge::peer, lifecycle::Clients};
use std::os::unix::fs::{DirBuilderExt, PermissionsExt, symlink};
struct Fixture(PathBuf);
impl Fixture {
    fn new() -> Self {
        let mut bytes = [0; 16];
        getrandom::fill(&mut bytes).unwrap();
        let root = std::env::temp_dir().join(format!("soda-endpoint-{}", Uuid::from_bytes(bytes)));
        std::fs::DirBuilder::new()
            .mode(0o700)
            .create(&root)
            .unwrap();
        Self(root)
    }
    fn write(&self, name: &str, bytes: &[u8]) {
        std::fs::write(self.0.join(name), bytes).unwrap();
        std::fs::set_permissions(self.0.join(name), std::fs::Permissions::from_mode(0o600))
            .unwrap();
    }
    async fn files(&self) -> Arc<StateFiles> {
        StateFiles::open(self.0.clone(), Clients::new())
            .await
            .unwrap()
            .0
    }
}
impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}
fn instance(n: u128) -> Uuid {
    Uuid::from_u128(0xa0000000000040008000000000000000 | n)
}
#[tokio::test]
async fn private_endpoint_actual_abstract_socket_kernel_peer_and_lifetime() {
    let f = Fixture::new();
    let files = f.files().await;
    let (listener, published) = bind(files.clone(), instance(1)).await.unwrap();
    let located = Located::read(f.0.clone()).await.unwrap();
    assert_eq!(located.record.instance(), instance(1));
    let (accepted, connected) = tokio::join!(listener.accept(), located.connect());
    let (server, _) = accepted.unwrap();
    let client = connected.unwrap();
    let root = published.current_root().await.unwrap();
    let (proof, lifetime) = peer::authenticate(&server, &root, instance(1), instance(1)).unwrap();
    assert_eq!(proof.uid(), file::current_uid().unwrap());
    assert_eq!(proof.instance_id(), instance(1));
    assert!(proof.current());
    lifetime.close();
    assert!(!proof.current());
    let (proof, lifetime) = peer::authenticate(&server, &root, instance(1), instance(1)).unwrap();
    assert!(proof.current());
    drop(lifetime);
    assert!(!proof.current());
    drop(server);
    drop(client);
    drop(listener);
    published.cleanup().await.unwrap();
    assert!(!f.0.join(NAME).exists());
    assert_eq!(files.pool.in_flight(), 0);
}
#[tokio::test]
async fn kernel_uid_mismatch_and_wrong_attach_instance_do_not_create_proof() {
    let f = Fixture::new();
    let files = f.files().await;
    let (listener, published) = bind(files, instance(2)).await.unwrap();
    let located = Located::read(f.0.clone()).await.unwrap();
    let (accepted, connected) = tokio::join!(listener.accept(), located.connect());
    let (server, _) = accepted.unwrap();
    let client = connected.unwrap();
    let mut root = published.current_root().await.unwrap();
    assert!(peer::authenticate(&server, &root, instance(2), instance(3)).is_err());
    assert!(peer::authenticate(&server, &root, Uuid::nil(), Uuid::nil()).is_err());
    // Actual kernel UID is unchanged; this is expected-owner mismatch, not a second-UID process.
    root.uid = root.uid.wrapping_add(1);
    assert!(peer::authenticate(&server, &root, instance(2), instance(2)).is_err());
    drop(server);
    drop(client);
    drop(listener);
    published.cleanup().await.unwrap();
}
#[tokio::test]
async fn long_state_path_does_not_expand_abstract_socket_name() {
    let f = Fixture::new();
    let root = f.0.join("long-state-".repeat(20));
    std::fs::DirBuilder::new()
        .mode(0o700)
        .create(&root)
        .unwrap();
    assert!(root.as_os_str().len() > 108);
    let files = StateFiles::open(root.clone(), Clients::new())
        .await
        .unwrap()
        .0;
    let (listener, published) = bind(files, instance(3)).await.unwrap();
    let located = Located::read(root.clone()).await.unwrap();
    let (accepted, connected) = tokio::join!(listener.accept(), located.connect());
    drop(accepted.unwrap());
    drop(connected.unwrap());
    drop(listener);
    published.cleanup().await.unwrap();
    assert!(!root.join(NAME).exists());
}
#[test]
fn endpoint_schema_rejects_aliases_unknown_version_duplicates_and_forged_address() {
    let record = Record::new(instance(4)).unwrap();
    let text = String::from_utf8(record.encode().unwrap()).unwrap();
    assert_eq!(
        Record::parse(text.as_bytes()).unwrap().instance(),
        instance(4)
    );
    for invalid in [
        text.replace("\"version\":1", "\"version\":2"),
        text.replace("\"version\":1", "\"version\":1,\"version\":1"),
        text.replace("\"version\":1", "\"version\":1,\"uid\":0"),
        text.replace("soda-bridge-", "arbitrary-"),
        text.replace("server_instance_id", "session_id"),
        text.replace(&instance(4).to_string(), &instance(4).simple().to_string()),
        text.replace(
            &instance(4).to_string(),
            "00000000-0000-0000-0000-000000000000",
        ),
        " ".repeat(4097),
    ] {
        assert!(Record::parse(invalid.as_bytes()).is_err(), "{invalid}");
    }
}
#[tokio::test]
async fn unknown_endpoint_is_not_repaired_and_stale_native_requires_actual_lock() {
    let f = Fixture::new();
    f.write(NAME, b"{\"version\":2}");
    let files = f.files().await;
    assert!(bind(files.clone(), instance(5)).await.is_err());
    assert_eq!(std::fs::read(f.0.join(NAME)).unwrap(), b"{\"version\":2}");
    f.write(NAME, &Record::new(instance(6)).unwrap().encode().unwrap());
    let (listener, published) = bind(files.clone(), instance(7)).await.unwrap();
    assert_eq!(
        Located::read(f.0.clone()).await.unwrap().record.instance(),
        instance(7)
    );
    assert!(matches!(
        StateFiles::open(f.0.clone(), Clients::new()).await,
        Err(Error::StateInUse)
    ));
    drop(listener);
    published.cleanup().await.unwrap();
}
#[tokio::test]
async fn endpoint_and_root_links_permissions_and_hardlinks_are_rejected() {
    for variant in ["symlink", "hardlink", "mode", "root-mode", "root-link"] {
        let f = Fixture::new();
        let files = f.files().await;
        let (listener, published) = bind(files.clone(), instance(8)).await.unwrap();
        match variant {
            "symlink" => {
                std::fs::rename(f.0.join(NAME), f.0.join("original")).unwrap();
                symlink("original", f.0.join(NAME)).unwrap();
            }
            "hardlink" => std::fs::hard_link(f.0.join(NAME), f.0.join("other")).unwrap(),
            "mode" => {
                std::fs::set_permissions(f.0.join(NAME), std::fs::Permissions::from_mode(0o644))
                    .unwrap()
            }
            "root-mode" => {
                std::fs::set_permissions(&f.0, std::fs::Permissions::from_mode(0o755)).unwrap()
            }
            _ => {
                let link = f.0.join("root-link");
                symlink(&f.0, &link).unwrap();
                assert!(Located::read(link).await.is_err());
                drop(listener);
                published.cleanup().await.unwrap();
                continue;
            }
        }
        assert!(Located::read(f.0.clone()).await.is_err());
        assert!(published.cleanup().await.is_err());
        assert!(std::fs::symlink_metadata(f.0.join(NAME)).is_ok());
        drop(listener);
    }
}
#[tokio::test]
async fn cleanup_preserves_a_replaced_endpoint_and_an_inplace_other_instance() {
    for same_inode in [false, true] {
        let f = Fixture::new();
        let files = f.files().await;
        let (listener, published) = bind(files, instance(9)).await.unwrap();
        if !same_inode {
            std::fs::rename(f.0.join(NAME), f.0.join("original")).unwrap();
        }
        let bytes = Record::new(instance(10)).unwrap().encode().unwrap();
        f.write(NAME, &bytes);
        drop(listener);
        assert!(published.cleanup().await.is_err());
        assert_eq!(std::fs::read(f.0.join(NAME)).unwrap(), bytes);
    }
}
#[tokio::test]
async fn root_replacement_invalidates_endpoint_current_and_cleanup() {
    let f = Fixture::new();
    let files = f.files().await;
    let (listener, published) = bind(files, instance(11)).await.unwrap();
    let moved = f.0.join("moved");
    let holder = f.0.with_extension("held");
    std::fs::rename(&f.0, &holder).unwrap();
    std::fs::DirBuilder::new().mode(0o700).create(&f.0).unwrap();
    std::fs::rename(&holder, &moved).unwrap();
    assert!(published.current_root().await.is_err());
    drop(listener);
    assert!(published.cleanup().await.is_err());
    assert!(moved.join(NAME).exists());
}
#[tokio::test]
async fn cancelled_io_waiter_retains_actual_statefiles_until_worker_settles() {
    let f = Fixture::new();
    let files = f.files().await;
    let weak = Arc::downgrade(&files);
    let pool = files.pool.clone();
    let observe = pool.clone();
    let (entered, ready) = tokio::sync::oneshot::channel();
    let (release, wait) = std::sync::mpsc::channel();
    let task = tokio::spawn(async move {
        work(&pool, move |ctx| {
            let _owned = files;
            entered.send(()).unwrap();
            wait.recv().unwrap();
            ctx.ensure_live().map_err(|_| Error::Closed)?;
            Ok(())
        })
        .await
    });
    ready.await.unwrap();
    task.abort();
    assert!(task.await.unwrap_err().is_cancelled());
    assert!(weak.upgrade().is_some());
    assert!(matches!(
        StateFiles::open(f.0.clone(), Clients::new()).await,
        Err(Error::StateInUse)
    ));
    release.send(()).unwrap();
    tokio::time::timeout(Duration::from_secs(5), async {
        while observe.in_flight() != 0 {
            tokio::task::yield_now().await;
        }
    })
    .await
    .unwrap();
    assert!(weak.upgrade().is_none());
    let (files, _) = StateFiles::open(f.0.clone(), Clients::new()).await.unwrap();
    drop(files);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn cancelled_root_validation_waiter_keeps_failure_notification_and_actual_monitor_owned() {
    use crate::runtime::lifecycle::Status;
    let f = Fixture::new();
    let clients = Clients::new();
    let (files, _) = StateFiles::open(f.0.clone(), clients.clone())
        .await
        .unwrap();
    let (_listener, published) = bind(files.clone(), instance(990)).await.unwrap();
    let published = Arc::new(published);
    let (entered, ready) = tokio::sync::oneshot::channel();
    let (release, wait) = std::sync::mpsc::channel();
    *published.check_pause.lock().unwrap() = Some((entered, wait));
    let owned = published.clone();
    let caller = tokio::spawn(async move { owned.current_root().await });
    ready.await.unwrap();
    std::fs::set_permissions(&f.0, std::fs::Permissions::from_mode(0o755)).unwrap();
    caller.abort();
    assert!(matches!(caller.await, Err(error) if error.is_cancelled()));
    let retained = files.in_flight() > 0;
    let mut status = clients.subscribe();
    release.send(()).unwrap();
    let failed = tokio::time::timeout(Duration::from_secs(2), async {
        loop {
            if *status.borrow_and_update() == Status::Fault {
                break;
            }
            status.changed().await.unwrap();
        }
    })
    .await
    .is_ok();
    std::fs::set_permissions(&f.0, std::fs::Permissions::from_mode(0o700)).unwrap();
    tokio::time::timeout(Duration::from_secs(2), async {
        while files.in_flight() != 0 {
            tokio::task::yield_now().await;
        }
    })
    .await
    .unwrap();
    published.cleanup().await.unwrap();
    assert!(
        retained && failed,
        "caller cancellation lost accepted namespace invalidation"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn namespace_monitor_stays_owned_after_fs_settlement_until_actual_fault_notification_finishes()
 {
    let f = Fixture::new();
    let clients = Clients::new();
    let (files, _) = StateFiles::open(f.0.clone(), clients.clone())
        .await
        .unwrap();
    let (_listener, published) = bind(files.clone(), instance(991)).await.unwrap();
    let published = Arc::new(published);
    let (entered, ready) = tokio::sync::oneshot::channel();
    let (release, wait) = std::sync::mpsc::channel();
    *published.check_pause.lock().unwrap() = Some((entered, wait));
    let held = clients.hold_revocations_for_test();
    let owned = published.clone();
    let caller = tokio::spawn(async move { owned.current_root().await });
    ready.await.unwrap();
    std::fs::set_permissions(&f.0, std::fs::Permissions::from_mode(0o755)).unwrap();
    release.send(()).unwrap();
    let fs_done = tokio::time::timeout(Duration::from_secs(2), async {
        while files.pool.in_flight() != 0 {
            tokio::task::yield_now().await;
        }
    })
    .await
    .is_ok();
    let notification_owned = files.in_flight() != 0 && !caller.is_finished();
    drop(held);
    let result = caller.await.unwrap();
    std::fs::set_permissions(&f.0, std::fs::Permissions::from_mode(0o700)).unwrap();
    published.cleanup().await.unwrap();
    assert!(
        fs_done && notification_owned,
        "FS completion must not release pending namespace invalidation"
    );
    assert!(matches!(result, Err(Error::InvalidState)));
}
