#![cfg(all(feature = "store", target_os = "linux"))]
mod store_common;
use sodashitsu_extension_host::{
    registration::{Entry, Scope},
    store::{
        Signature, StoreError, WriteOutcome,
        approval::{ApprovalStore, FILE_NAME},
    },
    trust::{Digest, Lookup, fingerprint},
};
use sodashitsu_persist::{
    file::ParentDir,
    lock::{LockLease, LockOptions},
    operation::{OperationPool, Outcome},
};
use std::{fs, path::Path, time::Duration};
use store_common::{Temp, finish, mode, written};
fn digest() -> Digest {
    Digest::from_hex(&"a".repeat(64)).unwrap()
}
fn entry() -> Entry {
    Entry::from_value(
        serde_json::json!({"id":"hello","execution":{"kind":"native","program":"/fixture"}}),
        Scope::Project,
    )
    .unwrap()
}
#[tokio::test]
async fn native_decisions_reload_and_noop_preserves_inode() {
    let temp = Temp::new();
    let store = ApprovalStore::new(temp.0.clone(), OperationPool::new());
    let e = entry();
    let hash = fingerprint(Some("/repo"), &e).unwrap();
    let initial = finish(store.load()).await.unwrap();
    assert!(initial.problem.is_none());
    assert!(initial.document.records().is_empty());
    written(store.decide_approved("/repo".into(), e.clone(), hash, u64::MAX))
        .await
        .unwrap();
    let loaded = finish(store.load()).await.unwrap();
    assert!(matches!(
        loaded.document.lookup("/repo", "hello", hash),
        Lookup::Approved
    ));
    assert_eq!(
        serde_json::from_str::<serde_json::Value>(&loaded.document.to_json().unwrap()).unwrap()["records"]
            [0]["decision"]["at_ms"],
        serde_json::json!(u64::MAX)
    );
    written(store.decide_denied("/repo".into(), "hello".into(), hash, 0))
        .await
        .unwrap();
    written(store.revoke_approved_only("/repo".into(), "hello".into()))
        .await
        .unwrap();
    let loaded = finish(store.load()).await.unwrap();
    assert!(matches!(
        loaded.document.lookup("/repo", "hello", hash),
        Lookup::Denied
    ));
    written(store.revoke("/repo".into(), "hello".into()))
        .await
        .unwrap();
    let path = temp.0.join(FILE_NAME);
    use std::os::unix::fs::MetadataExt;
    let before = fs::metadata(&path).unwrap().ino();
    assert!(
        !written(store.revoke("/repo".into(), "hello".into()))
            .await
            .unwrap()
            .changed
    );
    assert_eq!(before, fs::metadata(path).unwrap().ino());
}
#[tokio::test]
async fn invalid_approval_is_never_overwritten() {
    let temp = Temp::new();
    let store = ApprovalStore::new(temp.0.clone(), OperationPool::new());
    let path = temp.0.join(FILE_NAME);
    for bytes in [
        b"{".as_slice(),
        br#"{"version":1,"records":[]}"#,
        br#"{"schema_version":2,"records":[]}"#,
        br#"{"schema_version":1,"records":[],"extra":0}"#,
        b"\xef\xbb\xbf{\"schema_version\":1,\"records\":[]}",
        b"\xff",
    ] {
        fs::write(&path, bytes).unwrap();
        mode(&path, 0o600);
        let read = finish(store.load()).await.unwrap();
        assert!(read.problem.is_some());
        assert!(read.document.records().is_empty());
        assert_eq!(
            written(store.decide_denied("/repo".into(), "hello".into(), digest(), 42))
                .await
                .unwrap_err(),
            StoreError::ApprovalInvalid
        );
        assert_eq!(fs::read(&path).unwrap(), bytes);
        assert_eq!(
            written(store.revoke("/repo".into(), "hello".into()))
                .await
                .unwrap_err(),
            StoreError::ApprovalInvalid
        );
        assert_eq!(fs::read(&path).unwrap(), bytes);
    }
    fs::write(&path, b"preserve unreadable").unwrap();
    mode(&path, 0o000);
    assert_eq!(
        written(store.revoke("/repo".into(), "hello".into()))
            .await
            .unwrap_err(),
        StoreError::ApprovalUnreadable
    );
    mode(&path, 0o600);
    assert_eq!(fs::read(path).unwrap(), b"preserve unreadable");
}
#[tokio::test]
async fn independent_instances_read_latest_under_one_lease() {
    let temp = Temp::new();
    let pool = OperationPool::new();
    let a = ApprovalStore::new(temp.0.clone(), pool.clone());
    let b = ApprovalStore::new(temp.0.clone(), pool);
    let one = a.decide_denied("/repo".into(), "one".into(), digest(), 42);
    let two = b.decide_denied("/repo".into(), "two".into(), digest(), 42);
    let (one, two) = tokio::join!(written(one), written(two));
    one.unwrap();
    two.unwrap();
    let mut ids = finish(a.load())
        .await
        .unwrap()
        .document
        .records()
        .iter()
        .map(|r| r.id().to_owned())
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
        .decide_denied("/repo".into(), "hello".into(), digest(), 42)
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
async fn native_capacity_refuses_new_records_without_eviction() {
    use sodashitsu_extension_host::trust::{Change, Document};
    let temp = Temp::new();
    let mut doc = Document::default();
    for i in 0..256 {
        let id = format!("entry{i}");
        doc = doc
            .plan(Change::Deny {
                root: "/repo",
                id: &id,
                digest: digest(),
                at_ms: i,
            })
            .unwrap();
    }
    let bytes = doc.to_json().unwrap();
    let path = temp.0.join(FILE_NAME);
    fs::write(&path, &bytes).unwrap();
    mode(&path, 0o600);
    let store = ApprovalStore::new(temp.0.clone(), OperationPool::new());
    assert_eq!(
        written(store.decide_denied("/repo".into(), "extra".into(), digest(), 0))
            .await
            .unwrap_err(),
        StoreError::TooLarge
    );
    assert_eq!(fs::read(path).unwrap(), bytes.as_bytes());
}
#[tokio::test]
async fn signature_tracks_access_and_replace_and_errors_keep_effect() {
    let temp = Temp::new();
    let store = ApprovalStore::new(temp.0.clone(), OperationPool::new());
    assert_eq!(finish(store.signature()).await.unwrap(), Signature::Missing);
    written(store.decide_denied("/repo".into(), "hello".into(), digest(), 42))
        .await
        .unwrap();
    let first = finish(store.signature()).await.unwrap();
    mode(temp.0.join(FILE_NAME), 0o644);
    let second = finish(store.signature()).await.unwrap();
    assert_ne!(first, second);
    fs::remove_file(temp.0.join(FILE_NAME)).unwrap();
    fs::create_dir(temp.0.join(FILE_NAME)).unwrap();
    assert_eq!(
        written(store.decide_denied("/repo".into(), "hello".into(), digest(), 42))
            .await
            .unwrap_err(),
        StoreError::ApprovalInvalid
    );
    assert!(temp.0.join(FILE_NAME).is_dir());
}
#[tokio::test]
async fn invalid_decision_fields_never_create_records() {
    let temp = Temp::new();
    let store = ApprovalStore::new(temp.0.clone(), OperationPool::new());
    for (root, id) in [("relative", "hello"), ("/repo", "BAD")] {
        assert_eq!(
            store
                .decide_denied(root.into(), id.into(), digest(), 42)
                .unwrap_err(),
            StoreError::InvalidInput
        );
    }
    assert_eq!(
        store
            .decide_approved("/repo".into(), entry(), digest(), 42)
            .unwrap_err(),
        StoreError::InvalidInput
    );
    let user = Entry::from_value(
        serde_json::json!({"id":"hello","execution":{"kind":"native","program":"/fixture"}}),
        Scope::User,
    )
    .unwrap();
    assert_eq!(
        store
            .decide_approved("/repo".into(), user, digest(), 42)
            .unwrap_err(),
        StoreError::InvalidInput
    );
    assert_eq!(fs::read_dir(&temp.0).unwrap().count(), 0);
}

#[tokio::test]
async fn conditional_record_revoke_reads_latest_under_lease_and_keeps_replacement() {
    use sodashitsu_extension_host::trust::{Change, project_key, record_fingerprint};
    let temp = Temp::new();
    let pool = OperationPool::new();
    let store = ApprovalStore::new(temp.0.clone(), pool.clone());
    written(store.decide_denied("/repo".into(), "hello".into(), digest(), 1))
        .await
        .unwrap();
    let before = finish(store.load()).await.unwrap().document;
    let expected = record_fingerprint(before.find("/repo", "hello").unwrap());
    let key = project_key("/repo", "hello").unwrap();
    let replacement = before
        .plan(Change::Deny {
            root: "/repo",
            id: "hello",
            digest: digest(),
            at_ms: 2,
        })
        .unwrap();
    assert_ne!(
        expected,
        record_fingerprint(replacement.find("/repo", "hello").unwrap())
    );
    let root = temp.0.clone();
    let bytes = replacement.to_json().unwrap();
    let (entered, ready) = tokio::sync::oneshot::channel();
    let (release, gate) = std::sync::mpsc::channel();
    let holder = pool
        .start(Duration::from_secs(10), move |ctx| {
            let parent = ParentDir::open(ctx, &root)?;
            let lease =
                LockLease::acquire(ctx, &parent, Path::new(FILE_NAME), LockOptions::default())?;
            let _ = entered.send(());
            let _ = gate.recv();
            fs::write(root.join(FILE_NAME), bytes).unwrap();
            lease.release()
        })
        .unwrap();
    ready.await.unwrap();
    let pending = store.revoke_record(key.clone(), expected).unwrap();
    release.send(()).unwrap();
    assert!(matches!(holder.wait().await, Outcome::Finished(Ok(()))));
    assert_eq!(
        written(Ok(pending)).await.unwrap_err(),
        StoreError::ApprovalChanged
    );
    let current = finish(store.load()).await.unwrap().document;
    assert_eq!(current, replacement);
    let current_fingerprint = record_fingerprint(current.find("/repo", "hello").unwrap());
    assert!(
        written(store.revoke_record(key.clone(), current_fingerprint))
            .await
            .unwrap()
            .changed
    );
    assert_eq!(
        written(store.revoke_record(key, current_fingerprint))
            .await
            .unwrap_err(),
        StoreError::ApprovalChanged
    );
}

#[test]
fn whole_record_fingerprint_distinguishes_denial_previous_even_at_same_time_and_digest() {
    use sodashitsu_extension_host::trust::{Change, Document, record_fingerprint};
    let entry = entry();
    let digest = fingerprint(Some("/repo"), &entry).unwrap();
    let none = Document::default()
        .plan(Change::Deny {
            root: "/repo",
            id: "hello",
            digest,
            at_ms: 42,
        })
        .unwrap();
    let approved = Document::default()
        .plan(Change::Approve {
            root: "/repo",
            entry: &entry,
            expected: digest,
            at_ms: 1,
        })
        .unwrap();
    let previous = approved
        .plan(Change::Deny {
            root: "/repo",
            id: "hello",
            digest,
            at_ms: 42,
        })
        .unwrap();
    assert_ne!(
        record_fingerprint(none.find("/repo", "hello").unwrap()),
        record_fingerprint(previous.find("/repo", "hello").unwrap())
    );
}
