use super::*;
use crate::{
    auth::Command,
    runtime::{auth_command, storage::StateFiles},
};
use std::{os::unix::fs::DirBuilderExt, time::Duration};
#[tokio::test]
async fn dropped_broker_wakes_and_joins_weak_source_owner_even_with_source_and_auth_still_alive() {
    let path = std::env::temp_dir().join(format!("soda-app-owner-drop-{}", Id::new().unwrap()));
    std::fs::DirBuilder::new()
        .mode(0o700)
        .create(&path)
        .unwrap();
    let clients = Clients::new();
    let (files, existing) = StateFiles::open(path.clone(), clients.clone())
        .await
        .unwrap();
    let document = files.initialize_domain(existing).await.unwrap();
    let auth = AuthService::start(
        files.clone(),
        crate::auth::Options::default(),
        clients.clone(),
    )
    .unwrap();
    auth_command(&auth, Command::Initialize).await.unwrap();
    let source = Source::new(document);
    let broker = Broker::new(source.clone(), clients.clone(), auth.clone()).unwrap();
    let signals = broker.worker.get().unwrap().signals.clone();
    tokio::time::timeout(Duration::from_secs(1), async {
        while signals.sweeps.load(Ordering::Acquire) == 0 {
            tokio::task::yield_now().await;
        }
    })
    .await
    .unwrap();
    let before = signals.sweeps.load(Ordering::Acquire);
    tokio::time::sleep(Duration::from_millis(20)).await;
    let idle = signals.sweeps.load(Ordering::Acquire) == before;
    let mut join = broker
        .worker
        .get()
        .unwrap()
        .join
        .lock()
        .await
        .take()
        .unwrap();
    let weak = Arc::downgrade(&broker);
    drop(broker);
    let released = tokio::time::timeout(Duration::from_millis(100), async {
        while weak.upgrade().is_some() {
            tokio::task::yield_now().await;
        }
    })
    .await
    .is_ok();
    let exited = match tokio::time::timeout(Duration::from_millis(100), &mut join).await {
        Ok(result) => result.is_ok(),
        Err(_) => false,
    };
    // Always reclaim a deliberately broken negative-control worker before the
    // assertion, without granting it any application or session capability.
    if !released {
        if let Some(broker) = weak.upgrade() {
            let _ = broker.shutdown().await;
        }
    }
    drop(source);
    clients.stop();
    if !exited {
        let _ = tokio::time::timeout(Duration::from_secs(1), join).await;
    }
    auth_command(&auth, Command::Shutdown).await.unwrap();
    auth.wait_stopped().await.unwrap();
    while files.in_flight() != 0 {
        tokio::task::yield_now().await;
    }
    drop(auth);
    drop(files);
    std::fs::remove_dir_all(path).unwrap();
    assert!(idle);
    assert!(released);
    assert!(exited);
}
