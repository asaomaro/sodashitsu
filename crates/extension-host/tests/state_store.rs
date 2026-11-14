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
use sodashitsu_protocol::raw_json::Utf16String;
use std::fs;
use store_common::{Temp, finish, mode, text, written};
fn fixture() -> serde_json::Value {
    serde_json::from_str(include_str!(
        "../../../fixtures/extensions/config-approval.json"
    ))
    .unwrap()
}
#[tokio::test]
async fn original_state_read_oracle_preserves_utf16_and_fail_closed() {
    let f = fixture();
    for c in f["stateReads"].as_array().unwrap() {
        let temp = Temp::new();
        fs::write(temp.0.join(FILE_NAME), c["text"].as_str().unwrap()).unwrap();
        mode(temp.0.join(FILE_NAME), 0o600);
        let store = StateStore::new(temp.0.clone(), OperationPool::new());
        match finish(store.load()).await.unwrap() {
            StateLoad::Ok(keys) => {
                assert_eq!(c["expected"]["ok"], true);
                assert_eq!(
                    keys.iter().cloned().collect::<Vec<_>>(),
                    c["expected"]["disabled"]
                        .as_array()
                        .unwrap()
                        .iter()
                        .map(text)
                        .collect::<Vec<_>>()
                );
            }
            StateLoad::Fail(problem) => {
                assert_eq!(c["expected"]["ok"], false);
                assert_eq!(problem, c["expected"]["problem"].as_str().unwrap());
            }
        }
    }
}
#[tokio::test]
async fn original_state_mutations_match_and_over_limit_is_unchanged() {
    let f = fixture();
    for c in f["stateMutations"].as_array().unwrap() {
        let temp = Temp::new();
        let before = c["before"]
            .as_str()
            .map(str::to_owned)
            .unwrap_or_else(|| c["before"].to_string());
        fs::write(temp.0.join(FILE_NAME), before).unwrap();
        mode(temp.0.join(FILE_NAME), 0o600);
        let store = StateStore::new(temp.0.clone(), OperationPool::new());
        let result = written(store.set_disabled(
            text(&c["key"]),
            c["disabled"].as_bool().unwrap(),
            c["known"].as_array().unwrap().iter().map(text).collect(),
        ))
        .await;
        if c["result"]["ok"] == true {
            result.unwrap();
        } else {
            assert_eq!(result.unwrap_err(), StoreError::StateLimit);
        }
        let after: serde_json::Value =
            serde_json::from_slice(&fs::read(temp.0.join(FILE_NAME)).unwrap()).unwrap();
        assert_eq!(after, c["after"], "{}", c["name"]);
    }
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
    let key = Utf16String::from("user:hello");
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
    let key = Utf16String::from("user:hello");
    written(store.set_disabled(key.clone(), true, vec![key]))
        .await
        .unwrap();
    let before = fs::read(temp.0.join(FILE_NAME)).unwrap();
    assert_eq!(
        written(store.set_disabled(Utf16String::from(""), true, vec![]))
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
        let key = Utf16String::from("user:hello");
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
