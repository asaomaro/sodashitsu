use super::*;
use crate::runtime::{Config, Error, Server, caller::CallerGrant, http::AgentHttpFixture};
use sodashitsu_machines::{
    Catalog, Change, ChangeRequest, OperationRef, Profile, RemoteDirectory, Status, Target,
};
use std::{
    os::unix::fs::{DirBuilderExt, PermissionsExt},
    time::Duration,
};
fn id() -> Uuid {
    sodashitsu_domain::new_id().unwrap()
}
fn disabled() -> Profile {
    Profile::new(
        id(),
        "disabled",
        Target::parse("fixture").unwrap(),
        RemoteDirectory::parse("/private").unwrap(),
        false,
    )
    .unwrap()
}
fn caller(f: &AgentHttpFixture) -> CallerGrant {
    CallerGrant::new(
        f.server.shared.auth.clone(),
        f.server.shared.clients.clone(),
        f.secret(),
    )
    .unwrap()
}
async fn settled(
    handle: &operations::Handle,
    caller: &CallerGrant,
    reference: OperationRef,
) -> sodashitsu_machines::Record {
    tokio::time::timeout(Duration::from_secs(5), async {
        loop {
            let record = handle.observe(caller, reference).unwrap();
            if matches!(
                record.status(),
                Status::Succeeded | Status::Failed | Status::Cancelled | Status::Unknown
            ) {
                return record;
            }
            tokio::task::yield_now().await;
        }
    })
    .await
    .unwrap()
}
#[tokio::test]
async fn actual_boot_uses_published_bridge_instance_and_normal_restart_restores_ids_not_receipts() {
    let f = AgentHttpFixture::new().await;
    let handle = f.server.shared.machines.get().unwrap().clone();
    let endpoint: serde_json::Value =
        serde_json::from_slice(&std::fs::read(f.config.state_dir.join("bridge.json")).unwrap())
            .unwrap();
    assert_eq!(endpoint["server_instance_id"], handle.runtime.to_string());
    assert!(handle.store.current().unwrap().machines().is_empty());
    assert!(!f.config.state_dir.join("machines.json").exists());
    let before = handle.store.current().unwrap();
    let p = disabled();
    let next = Catalog::new(id(), vec![p.clone()]).unwrap();
    let grant = caller(&f);
    assert!(matches!(
        handle.scopes.pin(&grant, id()),
        Err(Error::NotFound)
    ));
    let publication = handle.manager.reserve_publication().unwrap();
    let report = handle
        .store
        .save(grant.clone(), before.revision(), next, Arc::new(|| Ok(())))
        .unwrap()
        .wait()
        .await
        .unwrap();
    publication
        .publish(before.revision(), report.catalog, None)
        .wait()
        .await
        .unwrap();
    let epoch = handle.manager.snapshot(p.id()).unwrap().epoch.generation();
    let request = ChangeRequest::new(
        OperationRef::new(handle.runtime, id()).unwrap(),
        handle.store.current().unwrap().revision(),
        Change::Rename {
            machine_id: p.id(),
            label: "renamed".into(),
        },
    )
    .unwrap();
    let record = handle.operations.submit(grant, request).unwrap();
    assert_eq!(
        settled(&handle.operations, &caller(&f), record.reference())
            .await
            .status(),
        Status::Succeeded
    );
    let saved = handle.store.current().unwrap();
    let config = f.config.clone();
    let root = f.root.clone();
    let secret = f.secret();
    assert!(f.server.shutdown().await.unwrap().complete);
    drop(handle);
    let restarted = Server::start(config.clone()).await.unwrap();
    let current = restarted.shared.machines.get().unwrap().clone();
    let endpoint: serde_json::Value =
        serde_json::from_slice(&std::fs::read(config.state_dir.join("bridge.json")).unwrap())
            .unwrap();
    assert_eq!(endpoint["server_instance_id"], current.runtime.to_string());
    assert_ne!(current.runtime, record.reference().runtime_id());
    assert_eq!(current.store.current().unwrap(), saved);
    assert_eq!(current.store.current().unwrap().machines()[0].id(), p.id());
    assert_ne!(
        current.manager.snapshot(p.id()).unwrap().epoch.generation(),
        epoch
    );
    assert!(matches!(
        current.manager.snapshot(p.id()).unwrap().phase,
        manager::Phase::Disabled
    ));
    let grant = CallerGrant::new(
        restarted.shared.auth.clone(),
        restarted.shared.clients.clone(),
        secret,
    )
    .unwrap();
    assert!(matches!(
        current.operations.observe(&grant, record.reference()),
        Err(Error::Conflict)
    ));
    assert!(restarted.shutdown().await.unwrap().complete);
    drop(current);
    assert!(!config.state_dir.join("bridge.json").exists());
    std::fs::remove_dir_all(root).unwrap();
}
#[tokio::test]
async fn malformed_machine_catalog_fails_before_auth_domain_or_bridge_start_and_releases_lock() {
    let root = std::env::temp_dir().join(format!("soda-machines-start-{}", id()));
    std::fs::DirBuilder::new()
        .mode(0o700)
        .create(&root)
        .unwrap();
    let path = root.join("machines.json");
    let invalid = br#"{"version":99,"revision":"invalid","machines":[]}"#;
    std::fs::write(&path, invalid).unwrap();
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600)).unwrap();
    let config = Config {
        state_dir: root.clone(),
        listen: "127.0.0.1:0".parse().unwrap(),
        tls: None,
    };
    assert!(matches!(
        Server::start(config.clone()).await,
        Err(Error::InvalidState)
    ));
    assert_eq!(std::fs::read(&path).unwrap(), invalid);
    assert!(!root.join("bridge.json").exists());
    assert!(!root.join("auth.json").exists());
    assert!(!root.join("session.json").exists());
    let catalog = Catalog::new(id(), vec![disabled()]).unwrap();
    std::fs::write(&path, catalog.encode().unwrap()).unwrap();
    let server = Server::start(config).await.unwrap();
    assert_eq!(
        server
            .shared
            .machines
            .get()
            .unwrap()
            .store
            .current()
            .unwrap(),
        catalog
    );
    assert!(server.shutdown().await.unwrap().complete);
    std::fs::remove_dir_all(root).unwrap();
}
#[tokio::test]
async fn actual_shutdown_retains_accepted_save_and_endpoint_until_known_effect_is_published() {
    use std::future::Future;
    let f = AgentHttpFixture::new().await;
    let handle = f.server.shared.machines.get().unwrap().clone();
    let grant = caller(&f);
    let before = handle.store.current().unwrap();
    let publication = handle.manager.reserve_publication().unwrap();
    let initial = Catalog::new(id(), vec![disabled()]).unwrap();
    let report = handle
        .store
        .save(
            grant.clone(),
            before.revision(),
            initial,
            Arc::new(|| Ok(())),
        )
        .unwrap()
        .wait()
        .await
        .unwrap();
    publication
        .publish(before.revision(), report.catalog, None)
        .wait()
        .await
        .unwrap();
    let p = handle.store.current().unwrap().machines()[0].clone();
    let (committed, release) = handle.store.hold(catalog::Phase::Committed);
    let request = ChangeRequest::new(
        OperationRef::new(handle.runtime, id()).unwrap(),
        handle.store.current().unwrap().revision(),
        Change::Rename {
            machine_id: p.id(),
            label: "saved during stop".into(),
        },
    )
    .unwrap();
    let record = handle.operations.submit(grant, request).unwrap();
    committed.await.unwrap();
    let config = f.config.clone();
    let root = f.root.clone();
    let mut stopping = Box::pin(f.server.shutdown());
    let pending =
        std::future::poll_fn(|cx| std::task::Poll::Ready(stopping.as_mut().poll(cx).is_pending()))
            .await;
    for _ in 0..16 {
        tokio::task::yield_now().await;
    }
    let retained = config.state_dir.join("bridge.json").is_file();
    let locked = matches!(Server::start(config.clone()).await, Err(Error::StateInUse));
    release.send(()).unwrap();
    assert!(stopping.await.unwrap().complete);
    let published = handle.manager.catalog().unwrap();
    assert_eq!(published.machines()[0].label(), "saved during stop");
    assert_eq!(handle.store.current().unwrap(), published);
    assert_eq!(record.reference().runtime_id(), handle.runtime);
    drop(handle);
    assert!(
        pending && retained && locked,
        "startup/drain must own real accepted IO and the endpoint until settlement"
    );
    assert!(!config.state_dir.join("bridge.json").exists());
    let restarted = Server::start(config).await.unwrap();
    assert!(restarted.shutdown().await.unwrap().complete);
    std::fs::remove_dir_all(root).unwrap();
}
#[tokio::test]
async fn failure_after_actual_bridge_start_joins_services_and_endpoint_before_retry() {
    let root = std::env::temp_dir().join(format!("soda-machines-partial-start-{}", id()));
    std::fs::DirBuilder::new()
        .mode(0o700)
        .create(&root)
        .unwrap();
    let config = Config {
        state_dir: root.clone(),
        listen: "127.0.0.1:0".parse().unwrap(),
        tls: None,
    };
    let (result, pane_socket) = Server::start_failing_after_bridge(config.clone()).await;
    assert!(matches!(result, Err(Error::Internal)));
    use std::os::{linux::net::SocketAddrExt, unix::net::SocketAddr};
    let address = SocketAddr::from_abstract_name(pane_socket).unwrap();
    assert!(
        tokio::net::UnixStream::connect_addr(&address.into())
            .await
            .is_err()
    );
    assert!(root.join("auth.json").is_file());
    assert!(root.join("session.json").is_file());
    assert!(!root.join("bridge.json").exists());
    let restarted = Server::start(config).await.unwrap();
    assert!(restarted.shutdown().await.unwrap().complete);
    std::fs::remove_dir_all(root).unwrap();
}
#[tokio::test]
async fn rejected_existing_bridge_record_also_joins_already_started_services_without_repairing_it()
{
    let root = std::env::temp_dir().join(format!("soda-machines-bridge-failure-{}", id()));
    std::fs::DirBuilder::new()
        .mode(0o700)
        .create(&root)
        .unwrap();
    let path = root.join("bridge.json");
    let invalid = br#"{"version":99}"#;
    std::fs::write(&path, invalid).unwrap();
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600)).unwrap();
    let config = Config {
        state_dir: root.clone(),
        listen: "127.0.0.1:0".parse().unwrap(),
        tls: None,
    };
    assert!(matches!(
        Server::start(config.clone()).await,
        Err(Error::InvalidState)
    ));
    assert_eq!(std::fs::read(&path).unwrap(), invalid);
    assert!(root.join("auth.json").exists());
    std::fs::remove_file(path).unwrap();
    let restarted = Server::start(config).await.unwrap();
    assert!(restarted.shutdown().await.unwrap().complete);
    std::fs::remove_dir_all(root).unwrap();
}
#[tokio::test]
async fn facade_drain_keeps_actual_ssh_owner_until_real_child_and_io_join() {
    use super::{catalog::tests::Fixture as AuthFixture, ssh::tests::Fixture as SshFixture};
    use std::future::Future;
    // Component ownership fixture with actual auth/files/SSH. Server boot/ID
    // linkage is independently exercised by the actual-server cases above.
    let f = AuthFixture::new().await;
    let store = f.store().await;
    let runtime = id();
    let (scopes, scope_owner) = scope::Registry::new(runtime, f.clients.clone()).unwrap();
    let (manager, manager_owner) =
        manager::Handle::start_fixture(store.current().unwrap(), scopes, f.clients.clone())
            .unwrap();
    let (operations, operations_owner) =
        operations::Handle::start(runtime, f.clients.clone(), store.clone(), manager.clone())
            .unwrap();
    let owner = Owner {
        store: store.clone(),
        manager: manager_owner,
        scopes: scope_owner,
        operations: operations_owner,
        relay: proxy::Relay::new(f.clients.clone(), store.clone(), manager.clone()),
        metadata: metadata::Metadata::start(runtime, store.clone(), manager.clone()),
        terminal_file_download: Arc::new(terminal_file_download::Manager::default()),
    };
    let ssh = SshFixture::new("hold").await;
    let request = ChangeRequest::new(
        OperationRef::new(runtime, id()).unwrap(),
        store.current().unwrap().revision(),
        Change::Add {
            label: "private".into(),
            target: Target::parse("fixture").unwrap(),
            remote_state_dir: RemoteDirectory::parse("/private").unwrap(),
        },
    )
    .unwrap();
    let record = operations.submit(f.grant.clone(), request).unwrap();
    let p = Profile::new(
        record.machine_id().unwrap(),
        "private",
        Target::parse("fixture").unwrap(),
        RemoteDirectory::parse("/private").unwrap(),
        true,
    )
    .unwrap();
    manager.queue_fixture(p.id(), ssh.command(&p));
    assert_eq!(
        settled(&operations, &f.grant, record.reference())
            .await
            .status(),
        Status::Succeeded
    );
    tokio::time::timeout(Duration::from_secs(3), async {
        while !matches!(
            manager.snapshot(p.id()).unwrap().phase,
            manager::Phase::Online { .. }
        ) {
            tokio::task::yield_now().await;
        }
    })
    .await
    .unwrap();
    let epoch = manager.snapshot(p.id()).unwrap().epoch.generation();
    let (_, link) = manager.online(p.id(), epoch).unwrap();
    assert!(owner.operations.wait().await);
    assert!(!link.is_closed());
    let mut draining = Box::pin(owner.drained());
    let retained =
        std::future::poll_fn(|cx| std::task::Poll::Ready(draining.as_mut().poll(cx).is_pending()))
            .await;
    drop(draining);
    assert!(owner.drained().await);
    // Ensure actual cleanup even when the individual facade-wait guard is removed.
    assert!(owner.manager.wait().await);
    assert!(link.is_closed() && link.drained().await);
    drop(owner);
    drop(manager);
    drop(operations);
    f.finish(store).await;
    ssh.finish_if_used().await;
    assert!(
        retained,
        "facade must not report complete before the actual SSH owner joins"
    );
}
