#![cfg(all(feature = "store", target_os = "linux"))]
mod store_common;
use sodashitsu_extension_host::{
    approval::{Digest, records_json},
    config::{self, PathFlavor, Scope},
    store::{
        Signature, StoreError, WriteOutcome,
        approval::{ApprovalStore, FILE_NAME},
    },
};
use sodashitsu_persist::{
    TargetEffect,
    file::ParentDir,
    lock::{LockLease, LockOptions},
    operation::{OperationPool, Outcome},
};
use sodashitsu_protocol::raw_json::Utf16String;
use std::{fs, path::Path, time::Duration};
use store_common::{Temp, finish, mode, text, written};
fn fixture() -> serde_json::Value {
    serde_json::from_str(include_str!(
        "../../../fixtures/extensions/config-approval.json"
    ))
    .unwrap()
}
fn at() -> Utf16String {
    Utf16String::from("2026-11-14T00:00:00.000Z")
}
fn digest() -> Digest {
    Digest::from_hex(&"a".repeat(64)).unwrap()
}
fn entry(value: &serde_json::Value) -> config::ValidatedEntry {
    let mut value = value.clone();
    for name in ["description", "cwd"] {
        if value[name].is_null() {
            value.as_object_mut().unwrap().remove(name);
        }
    }
    let mut parsed = config::parse_extensions_json(
        &serde_json::json!({"extensions":[value]}).to_string(),
        PathFlavor::Posix,
        Scope::Project,
    );
    assert!(parsed.problem.is_none());
    parsed.entries.remove(0)
}
#[tokio::test]
async fn original_read_and_mutation_oracles_match_real_files() {
    let f = fixture();
    for c in f["approvalReads"].as_array().unwrap() {
        let temp = Temp::new();
        fs::write(temp.0.join(FILE_NAME), c["text"].as_str().unwrap()).unwrap();
        mode(temp.0.join(FILE_NAME), 0o600);
        let store = ApprovalStore::new(temp.0.clone(), OperationPool::new());
        let set = finish(store.load()).await.unwrap();
        assert_eq!(
            serde_json::json!({"records":serde_json::from_str::<serde_json::Value>(&records_json(&set.records)).unwrap()["records"],"problem":set.problem}),
            c["expected"]
        );
    }
    let temp = Temp::new();
    let store = ApprovalStore::new(temp.0.clone(), OperationPool::new());
    for c in f["approvalMutations"].as_array().unwrap() {
        let root = c["root"].as_str().unwrap().to_owned();
        let id = c["entry"]["id"].as_str().unwrap().to_owned();
        let kind = c["op"]["kind"].as_str().unwrap();
        let op = match kind {
            "approve" => store.decide_approved(
                root,
                entry(&c["entry"]),
                Digest::from_hex(c["op"]["digest"].as_str().unwrap()).unwrap(),
                text(&c["at"]),
            ),
            "deny" => store.decide_denied(
                root,
                id,
                Digest::from_hex(c["op"]["digest"].as_str().unwrap()).unwrap(),
                text(&c["at"]),
            ),
            "revokeApproved" => store.revoke_approved_only(root, id),
            "revoke" => store.revoke(root, id),
            _ => panic!("unknown mutation"),
        };
        written(op).await.unwrap();
        let set = finish(store.load()).await.unwrap();
        assert_eq!(
            serde_json::from_str::<serde_json::Value>(&records_json(&set.records)).unwrap()["records"],
            c["expectedRecords"]
        );
        assert!(set.problem.is_none());
        assert!(!store.is_writing());
    }
}
#[tokio::test]
async fn future_and_unreadable_are_preserved_and_corrupt_repaired() {
    let temp = Temp::new();
    let store = ApprovalStore::new(temp.0.clone(), OperationPool::new());
    let file = temp.0.join(FILE_NAME);
    let future = b"{\"version\":1e400,\"unknown\":true}";
    fs::write(&file, future).unwrap();
    mode(&file, 0o600);
    assert!(finish(store.load()).await.unwrap().problem.is_some());
    assert_eq!(
        written(store.decide_denied("/repo".into(), "hello".into(), digest(), at()))
            .await
            .unwrap_err(),
        StoreError::ApprovalFuture
    );
    assert_eq!(fs::read(&file).unwrap(), future);
    let unreadable = b"preserve unreadable";
    fs::write(&file, unreadable).unwrap();
    mode(&file, 0o000);
    assert_eq!(
        written(store.revoke("/repo".into(), "hello".into()))
            .await
            .unwrap_err(),
        StoreError::ApprovalUnreadable
    );
    mode(&file, 0o600);
    assert_eq!(fs::read(&file).unwrap(), unreadable);
    assert!(
        written(store.revoke("/repo".into(), "hello".into()))
            .await
            .unwrap()
            .changed
    );
    assert!(finish(store.load()).await.unwrap().problem.is_none());
    let before = fs::metadata(&file).unwrap();
    assert!(
        !written(store.revoke("/repo".into(), "hello".into()))
            .await
            .unwrap()
            .changed
    );
    use std::os::unix::fs::MetadataExt;
    assert_eq!(before.ino(), fs::metadata(&file).unwrap().ino());
}
#[tokio::test]
async fn independent_instances_read_latest_under_one_lease() {
    let temp = Temp::new();
    let pool = OperationPool::new();
    let a = ApprovalStore::new(temp.0.clone(), pool.clone());
    let b = ApprovalStore::new(temp.0.clone(), pool);
    let one = a.decide_denied("/repo".into(), "one".into(), digest(), at());
    let two = b.decide_denied("/repo".into(), "two".into(), digest(), at());
    let (one, two) = tokio::join!(written(one), written(two));
    one.unwrap();
    two.unwrap();
    let mut ids = finish(a.load())
        .await
        .unwrap()
        .records
        .into_iter()
        .map(|r| r.id)
        .collect::<Vec<_>>();
    ids.sort();
    assert_eq!(ids, ["one", "two"]);
}
#[tokio::test]
async fn busy_clone_cancelled_lock_wait_cannot_later_write() {
    let temp = Temp::new();
    let pool = OperationPool::new();
    let root = temp.0.clone();
    let (entered, ready) = tokio::sync::oneshot::channel();
    let (resume, gate) = std::sync::mpsc::channel();
    let holder = pool
        .start(Duration::from_secs(10), move |ctx| {
            let parent = ParentDir::open(ctx, &root)?;
            let lease =
                LockLease::acquire(ctx, &parent, Path::new(FILE_NAME), LockOptions::default())?;
            let _ = entered.send(());
            let _ = gate.recv();
            lease.release()
        })
        .unwrap();
    ready.await.unwrap();
    let store = ApprovalStore::new(temp.0.clone(), pool);
    let clone = store.clone();
    let op = store
        .decide_denied("/repo".into(), "hello".into(), digest(), at())
        .unwrap();
    assert_eq!(
        clone.revoke("/repo".into(), "hello".into()).unwrap_err(),
        StoreError::Busy
    );
    let monitor = op.cancellation();
    monitor.cancel();
    assert!(matches!(op.wait().await, WriteOutcome::Cancelled(_)));
    monitor.settled().await;
    assert!(!store.is_writing());
    assert!(!temp.0.join(FILE_NAME).exists());
    let _ = resume.send(());
    assert!(matches!(holder.wait().await, Outcome::Finished(Ok(()))));
    assert_eq!(fs::read_dir(&temp.0).unwrap().count(), 0);
}
#[tokio::test]
async fn retention_matches_iso_policy_and_legacy_refusal_preserves_bytes() {
    let f = fixture();
    for c in f["retentionCases"].as_array().unwrap() {
        let temp = Temp::new();
        let records = c["records"].as_array().unwrap();
        let bytes = serde_json::json!({"version":1,"records":&records[..256]}).to_string();
        fs::write(temp.0.join(FILE_NAME), &bytes).unwrap();
        mode(temp.0.join(FILE_NAME), 0o600);
        let store = ApprovalStore::new(temp.0.clone(), OperationPool::new());
        let last = &records[256];
        let result = written(store.decide_denied(
            last["root"].as_str().unwrap().into(),
            last["id"].as_str().unwrap().into(),
            digest(),
            text(&last["approved"]["at"]),
        ))
        .await;
        if c["name"] == "legacy" {
            assert_eq!(result.unwrap_err(), StoreError::LegacyOrderingRequired);
            assert_eq!(fs::read(temp.0.join(FILE_NAME)).unwrap(), bytes.as_bytes());
        } else {
            result.unwrap();
            let ids = finish(store.load())
                .await
                .unwrap()
                .records
                .into_iter()
                .map(|r| r.id)
                .collect::<Vec<_>>();
            assert_eq!(serde_json::json!(ids), c["expectedIds"]);
        }
    }
}
#[tokio::test]
async fn signature_tracks_access_and_replace_and_errors_keep_effect() {
    let temp = Temp::new();
    let store = ApprovalStore::new(temp.0.clone(), OperationPool::new());
    assert_eq!(finish(store.signature()).await.unwrap(), Signature::Missing);
    written(store.decide_denied("/repo".into(), "hello".into(), digest(), at()))
        .await
        .unwrap();
    let first = finish(store.signature()).await.unwrap();
    mode(temp.0.join(FILE_NAME), 0o644);
    let second = finish(store.signature()).await.unwrap();
    assert_ne!(first, second);
    fs::remove_file(temp.0.join(FILE_NAME)).unwrap();
    fs::create_dir(temp.0.join(FILE_NAME)).unwrap();
    let StoreError::Persistence(error) =
        written(store.decide_denied("/repo".into(), "hello".into(), digest(), at()))
            .await
            .unwrap_err()
    else {
        panic!("expected IO error")
    };
    assert_eq!(error.effect, TargetEffect::Unknown);
    assert!(temp.0.join(FILE_NAME).is_dir());
}
#[tokio::test]
async fn invalid_decision_fields_never_create_records() {
    let temp = Temp::new();
    let store = ApprovalStore::new(temp.0.clone(), OperationPool::new());
    for (root, id, stamp) in [
        ("relative", "hello", at()),
        ("/repo", "BAD", at()),
        ("/repo", "hello", Utf16String::from("")),
        ("/repo", "hello", Utf16String::from(&"x".repeat(41)[..])),
    ] {
        assert_eq!(
            store
                .decide_denied(root.into(), id.into(), digest(), stamp)
                .unwrap_err(),
            StoreError::InvalidInput
        );
    }
    assert_eq!(fs::read_dir(&temp.0).unwrap().count(), 0);
}
