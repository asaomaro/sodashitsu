#![cfg(all(feature = "store", target_os = "linux"))]
mod store_common;
use sodashitsu_extension_host::{
    state::StateLoad,
    store::{
        StoreError,
        state::{FILE_NAME, StateStore},
    },
};
use sodashitsu_persist::operation::OperationPool;
use std::fs;
use store_common::{Temp, finish, mode, written};
#[tokio::test]
async fn current_state_read_write_reload_and_noop() {
    let temp = Temp::new();
    let store = StateStore::new(temp.0.clone(), OperationPool::new());
    for disabled in [true, true, false] {
        written(store.set_disabled("user:a".into(), disabled, vec!["user:a".into()]))
            .await
            .unwrap();
        let StateLoad::Ok(keys) = finish(store.load()).await.unwrap() else {
            panic!("load failed")
        };
        assert_eq!(keys.contains("user:a"), disabled);
        let saved: serde_json::Value =
            serde_json::from_slice(&fs::read(temp.0.join(FILE_NAME)).unwrap()).unwrap();
        assert_eq!(saved["schema_version"], 1);
        assert!(saved.get("version").is_none());
    }
}
#[tokio::test]
async fn old_unknown_corrupt_bom_and_invalid_utf8_are_fail_closed_and_never_overwritten() {
    for data in [
        b"{".as_slice(),
        br#"{"version":1,"disabled":["user:a"]}"#,
        br#"{"schema_version":2,"disabled":[]}"#,
        br#"{"schema_version":1,"disabled":["user:a","user:a"]}"#,
        b"\xef\xbb\xbf{\"schema_version\":1,\"disabled\":[]}",
        b"\xff",
    ] {
        let temp = Temp::new();
        let file = temp.0.join(FILE_NAME);
        fs::write(&file, data).unwrap();
        mode(&file, 0o600);
        let store = StateStore::new(temp.0.clone(), OperationPool::new());
        assert!(matches!(
            finish(store.load()).await.unwrap(),
            StateLoad::Fail(_)
        ));
        assert_eq!(
            written(store.set_disabled("user:a".into(), true, vec!["user:a".into()]))
                .await
                .unwrap_err(),
            StoreError::StateInvalid
        );
        assert_eq!(fs::read(&file).unwrap(), data);
    }
}
#[tokio::test]
async fn over_limit_mutation_preserves_exact_existing_bytes() {
    let temp = Temp::new();
    let file = temp.0.join(FILE_NAME);
    let known: Vec<String> = (0..=sodashitsu_extension_host::state::KEYS_MAX)
        .map(|i| format!("user:a{i}"))
        .collect();
    let before =
        serde_json::json!({"schema_version":1,"disabled":&known[..known.len()-1]}).to_string();
    fs::write(&file, &before).unwrap();
    mode(&file, 0o600);
    let store = StateStore::new(temp.0.clone(), OperationPool::new());
    assert_eq!(
        written(store.set_disabled(known.last().unwrap().clone(), true, known))
            .await
            .unwrap_err(),
        StoreError::StateLimit
    );
    assert_eq!(fs::read(&file).unwrap(), before.as_bytes());
}
#[tokio::test]
async fn unreadable_is_preserved_and_missing_can_be_created_privately() {
    let temp = Temp::new();
    let root = temp.0.join("new");
    let store = StateStore::new(root.clone(), OperationPool::new());
    assert!(matches!(
        finish(store.load()).await.unwrap(),
        StateLoad::Ok(_)
    ));
    let key = String::from("user:hello");
    written(store.set_disabled(key.clone(), true, vec![key.clone()]))
        .await
        .unwrap();
    use std::os::unix::fs::PermissionsExt;
    assert_eq!(
        fs::metadata(root.join(FILE_NAME))
            .unwrap()
            .permissions()
            .mode()
            & 0o777,
        0o600
    );
    let before = fs::read(root.join(FILE_NAME)).unwrap();
    mode(root.join(FILE_NAME), 0o000);
    assert!(matches!(
        finish(store.load()).await.unwrap(),
        StateLoad::Fail(_)
    ));
    assert_eq!(
        written(store.set_disabled(key.clone(), false, vec![key]))
            .await
            .unwrap_err(),
        StoreError::StateUnreadable
    );
    mode(root.join(FILE_NAME), 0o600);
    assert_eq!(fs::read(root.join(FILE_NAME)).unwrap(), before);
}
#[tokio::test]
async fn invalid_keys_do_not_corrupt_valid_state() {
    let temp = Temp::new();
    let store = StateStore::new(temp.0.clone(), OperationPool::new());
    let key = String::from("user:hello");
    written(store.set_disabled(key.clone(), true, vec![key]))
        .await
        .unwrap();
    let before = fs::read(temp.0.join(FILE_NAME)).unwrap();
    assert_eq!(
        written(store.set_disabled(String::new(), true, vec![]))
            .await
            .unwrap_err(),
        StoreError::InvalidInput
    );
    assert_eq!(fs::read(temp.0.join(FILE_NAME)).unwrap(), before);
}
#[test]
fn queued_state_write_keeps_clone_busy_until_cancelled_worker_returns() {
    use sodashitsu_extension_host::store::WriteOutcome;
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .max_blocking_threads(1)
        .build()
        .unwrap();
    let (resume, gate) = std::sync::mpsc::channel();
    let (entered, ready) = std::sync::mpsc::channel();
    runtime.spawn_blocking(move || {
        let _ = entered.send(());
        let _ = gate.recv();
    });
    ready.recv().unwrap();
    let temp = Temp::new();
    let store = StateStore::new(temp.0.clone(), OperationPool::new());
    let clone = store.clone();
    runtime.block_on(async move {
        let key = String::from("user:hello");
        let op = store
            .set_disabled(key.clone(), true, vec![key.clone()])
            .unwrap();
        assert_eq!(
            clone
                .set_disabled(key.clone(), false, vec![key])
                .unwrap_err(),
            StoreError::Busy
        );
        let monitor = op.cancellation();
        monitor.cancel();
        assert!(matches!(op.wait().await, WriteOutcome::Cancelled(_)));
        assert!(store.is_writing());
        let _ = resume.send(());
        monitor.settled().await;
        assert!(!store.is_writing());
        assert!(!temp.0.join(FILE_NAME).exists());
    });
}
