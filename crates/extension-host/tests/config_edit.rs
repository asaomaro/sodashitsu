#![cfg(all(feature = "store", target_os = "linux", target_env = "gnu"))]
mod store_common;
use serde_json::json;
use sodashitsu_extension_host::{
    registration::{Document, Entry, RegistrationEdit, Scope},
    store::{
        StoreError, WriteOutcome,
        edit::{ConfigEditStore, ConfigLocation, ConfigSnapshot, SourceVersion},
    },
};
use sodashitsu_persist::{Kind, operation::OperationPool};
use std::{
    fs,
    os::unix::{
        ffi::OsStringExt,
        fs::{MetadataExt, symlink},
    },
    time::Duration,
};
use store_common::{Temp, directory, finish, mode, written};
fn location(temp: &Temp, project: bool) -> ConfigLocation {
    if project {
        ConfigLocation::Project {
            root: temp.0.clone(),
        }
    } else {
        ConfigLocation::User {
            directory: temp.0.clone(),
        }
    }
}
fn entry(id: &str, scope: Scope) -> Entry {
    Entry::from_value(json!({"id":id,"execution":{"kind":"native","program":"/fixture","args":["操舵室😀","$(literal)"]}}),scope).unwrap()
}
async fn inspect(store: &ConfigEditStore, location: &ConfigLocation) -> ConfigSnapshot {
    finish(store.inspect(location.clone()))
        .await
        .unwrap()
        .unwrap()
}
#[tokio::test]
async fn reads_do_not_initialize_and_real_edits_preserve_other_entries_and_order() {
    for project in [false, true] {
        let temp = Temp::new();
        let loc = location(&temp, project);
        let store = ConfigEditStore::new(OperationPool::new());
        let initial = inspect(&store, &loc).await;
        assert!(!initial.exists());
        assert!(initial.document().entries().is_empty());
        assert_eq!(fs::read_dir(&temp.0).unwrap().count(), 0);
        assert_eq!(initial.version(), inspect(&store, &loc).await.version());
        let a = entry("a", loc.scope());
        assert!(
            written(store.edit(
                loc.clone(),
                initial.version().clone(),
                RegistrationEdit::add(a.clone())
            ))
            .await
            .unwrap()
            .changed
        );
        assert_eq!(fs::metadata(loc.path()).unwrap().mode() & 0o777, 0o600);
        if project {
            assert_eq!(
                fs::metadata(temp.0.join(".soda")).unwrap().mode() & 0o777,
                0o700
            );
        }
        let first = inspect(&store, &loc).await;
        let mut b = a.to_value();
        b["id"] = json!("b");
        b["execution"] = json!({"kind":"javascript","script":"/fixture.js"});
        let b = Entry::from_value(b, loc.scope()).unwrap();
        written(store.edit(
            loc.clone(),
            first.version().clone(),
            RegistrationEdit::add(b.clone()),
        ))
        .await
        .unwrap();
        let second = inspect(&store, &loc).await;
        let mut changed = a.to_value();
        changed["description"] = json!("更新");
        let changed = Entry::from_value(changed, loc.scope()).unwrap();
        written(store.edit(
            loc.clone(),
            second.version().clone(),
            RegistrationEdit::replace("a", changed.clone()),
        ))
        .await
        .unwrap();
        let replaced = inspect(&store, &loc).await;
        assert_eq!(replaced.document().entries(), &[changed, b.clone()]);
        written(store.edit(
            loc.clone(),
            replaced.version().clone(),
            RegistrationEdit::remove("a"),
        ))
        .await
        .unwrap();
        let removed = inspect(&store, &loc).await;
        assert_eq!(removed.document().entries(), &[b]);
        written(store.edit(
            loc.clone(),
            removed.version().clone(),
            RegistrationEdit::remove("b"),
        ))
        .await
        .unwrap();
        let empty = inspect(&store, &loc).await;
        assert!(empty.exists());
        assert!(empty.document().entries().is_empty());
        assert_eq!(
            fs::read_to_string(loc.path()).unwrap(),
            Document::empty().to_json().unwrap()
        );
        assert_eq!(
            fs::read_dir(loc.path().parent().unwrap()).unwrap().count(),
            1
        );
    }
}
#[tokio::test]
async fn identical_replace_preserves_raw_bytes_inode_mode_and_version() {
    let temp = Temp::new();
    let loc = location(&temp, false);
    let store = ConfigEditStore::new(OperationPool::new());
    let raw = br#"{ "schema_version":1, "extensions":[{"id":"a","execution":{"kind":"native","program":"/fixture"}}] }"#;
    fs::write(loc.path(), raw).unwrap();
    mode(loc.path(), 0o644);
    let before = inspect(&store, &loc).await;
    let metadata = fs::metadata(loc.path()).unwrap();
    let report = written(store.edit(
        loc.clone(),
        before.version().clone(),
        RegistrationEdit::replace("a", before.document().entries()[0].clone()),
    ))
    .await
    .unwrap();
    assert!(!report.changed);
    assert_eq!(fs::read(loc.path()).unwrap(), raw);
    let after = fs::metadata(loc.path()).unwrap();
    assert_eq!(
        (
            metadata.ino(),
            metadata.mode(),
            metadata.mtime(),
            metadata.mtime_nsec(),
            metadata.ctime(),
            metadata.ctime_nsec()
        ),
        (
            after.ino(),
            after.mode(),
            after.mtime(),
            after.mtime_nsec(),
            after.ctime(),
            after.ctime_nsec()
        )
    );
    assert_eq!(before.version(), inspect(&store, &loc).await.version());
    assert_eq!(fs::read_dir(&temp.0).unwrap().count(), 1);
    written(store.edit(
        loc.clone(),
        before.version().clone(),
        RegistrationEdit::remove("a"),
    ))
    .await
    .unwrap();
    assert_eq!(fs::metadata(loc.path()).unwrap().mode() & 0o777, 0o600);
}
#[tokio::test]
async fn manual_byte_inode_mode_and_parent_changes_reject_the_old_version() {
    for change in ["bytes", "inode", "mode", "parent", "child", "missing-child"] {
        let temp = Temp::new();
        let loc = location(&temp, change == "child" || change == "missing-child");
        if change == "child" {
            directory(temp.0.join(".soda"));
        }
        if change != "missing-child" {
            fs::write(loc.path(), Document::empty().to_json().unwrap()).unwrap();
            mode(loc.path(), 0o600);
        }
        let store = ConfigEditStore::new(OperationPool::new());
        let before = inspect(&store, &loc).await;
        match change {
            "bytes" => {
                fs::write(loc.path(), b"{\n\"schema_version\":1,\"extensions\":[]}").unwrap()
            }
            "inode" => {
                let next = temp.0.join("next");
                fs::write(&next, Document::empty().to_json().unwrap()).unwrap();
                mode(&next, 0o600);
                fs::rename(next, loc.path()).unwrap();
            }
            "mode" => mode(loc.path(), 0o644),
            "parent" => mode(&temp.0, 0o750),
            "child" => mode(temp.0.join(".soda"), 0o750),
            "missing-child" => directory(temp.0.join(".soda")),
            _ => unreachable!(),
        }
        let raw = fs::read(loc.path()).ok();
        assert_eq!(
            written(store.edit(
                loc.clone(),
                before.version().clone(),
                RegistrationEdit::add(entry("a", loc.scope()))
            ))
            .await
            .unwrap_err(),
            StoreError::ConfigurationChanged,
            "{change}"
        );
        assert_eq!(fs::read(loc.path()).ok(), raw);
        assert_ne!(inspect(&store, &loc).await.version(), before.version());
    }
}
#[tokio::test]
async fn invalid_unsafe_and_nonregular_current_sources_are_never_replaced() {
    for kind in [
        "unknown",
        "duplicate",
        "utf8",
        "huge",
        "symlink",
        "directory",
        "fifo",
        "mode",
        "soda-link",
        "root-mode",
        "ancestor-mode",
    ] {
        let temp = Temp::new();
        let project = matches!(kind, "soda-link" | "root-mode" | "ancestor-mode");
        let parent = temp.0.join("parent");
        let root = parent.join("root");
        directory(&root);
        mode(&parent, 0o700);
        let loc = if project {
            ConfigLocation::Project { root: root.clone() }
        } else {
            ConfigLocation::User {
                directory: root.clone(),
            }
        };
        if project {
            directory(root.join(".soda"));
        }
        let path = loc.path();
        fs::write(&path, Document::empty().to_json().unwrap()).unwrap();
        mode(&path, 0o600);
        match kind {
            "unknown" => fs::write(&path, br#"{"schema_version":99,"extensions":[]}"#).unwrap(),
            "duplicate" => fs::write(
                &path,
                br#"{"schema_version":1,"schema_version":1,"extensions":[]}"#,
            )
            .unwrap(),
            "utf8" => fs::write(&path, [0xff]).unwrap(),
            "huge" => fs::write(&path, vec![b' '; 65537]).unwrap(),
            "symlink" => {
                fs::remove_file(&path).unwrap();
                symlink("absent", &path).unwrap();
            }
            "directory" => {
                fs::remove_file(&path).unwrap();
                directory(&path);
            }
            "fifo" => {
                fs::remove_file(&path).unwrap();
                nix::unistd::mkfifo(
                    &path,
                    nix::sys::stat::Mode::S_IRUSR | nix::sys::stat::Mode::S_IWUSR,
                )
                .unwrap();
            }
            "mode" => mode(&path, 0o620),
            "soda-link" => {
                fs::rename(root.join(".soda"), root.join("actual")).unwrap();
                symlink("actual", root.join(".soda")).unwrap();
            }
            "root-mode" => mode(&root, 0o720),
            "ancestor-mode" => mode(&parent, 0o702),
            _ => unreachable!(),
        }
        let expected = if matches!(kind, "unknown" | "duplicate" | "utf8" | "huge") {
            StoreError::ConfigurationInvalid
        } else {
            StoreError::ConfigurationUnsafe
        };
        let store = ConfigEditStore::new(OperationPool::new());
        assert_eq!(
            finish(store.inspect(loc.clone()))
                .await
                .unwrap()
                .unwrap_err(),
            expected,
            "{kind}"
        );
        let before = fs::symlink_metadata(&path).unwrap();
        assert_eq!(
            written(store.edit(
                loc.clone(),
                SourceVersion::from_hex(&"0".repeat(64)).unwrap(),
                RegistrationEdit::add(entry("a", loc.scope()))
            ))
            .await
            .unwrap_err(),
            expected,
            "{kind}"
        );
        let after = fs::symlink_metadata(&path).unwrap();
        assert_eq!(
            (before.ino(), before.mode(), before.len()),
            (after.ino(), after.mode(), after.len())
        );
        assert!(!path.with_file_name("extensions.json.lock").exists());
    }
}
#[tokio::test]
async fn scopes_ids_duplicates_and_missing_entries_have_fixed_errors() {
    let temp = Temp::new();
    let loc = location(&temp, false);
    let store = ConfigEditStore::new(OperationPool::new());
    let before = inspect(&store, &loc).await;
    assert_eq!(
        store
            .edit(
                loc.clone(),
                before.version().clone(),
                RegistrationEdit::add(entry("p", Scope::Project))
            )
            .unwrap_err(),
        StoreError::InvalidInput
    );
    for edit in [
        RegistrationEdit::remove("missing"),
        RegistrationEdit::replace("missing", entry("missing", Scope::User)),
    ] {
        assert_eq!(
            written(store.edit(loc.clone(), before.version().clone(), edit))
                .await
                .unwrap_err(),
            StoreError::EntryMissing
        );
    }
    assert!(!loc.path().exists());
    written(store.edit(
        loc.clone(),
        before.version().clone(),
        RegistrationEdit::add(entry("a", Scope::User)),
    ))
    .await
    .unwrap();
    let next = inspect(&store, &loc).await;
    assert_eq!(
        written(store.edit(
            loc.clone(),
            next.version().clone(),
            RegistrationEdit::add(entry("a", Scope::User))
        ))
        .await
        .unwrap_err(),
        StoreError::EntryExists
    );
    assert!(SourceVersion::from_hex(&"A".repeat(64)).is_none());
    assert!(SourceVersion::from_hex(&"0".repeat(63)).is_none());
}
#[tokio::test]
async fn independent_stores_with_one_version_serialize_and_only_one_edit_wins() {
    let temp = Temp::new();
    let loc = location(&temp, false);
    let pool = OperationPool::new();
    let a = ConfigEditStore::new(pool.clone());
    let b = ConfigEditStore::new(pool);
    let before = inspect(&a, &loc).await;
    let op_a = a.edit(
        loc.clone(),
        before.version().clone(),
        RegistrationEdit::add(entry("a", Scope::User)),
    );
    let op_b = b.edit(
        loc.clone(),
        before.version().clone(),
        RegistrationEdit::add(entry("b", Scope::User)),
    );
    let (a_result, b_result) = tokio::join!(written(op_a), written(op_b));
    assert_eq!(
        usize::from(a_result.is_ok()) + usize::from(b_result.is_ok()),
        1
    );
    assert_eq!(
        a_result.err().or(b_result.err()),
        Some(StoreError::ConfigurationChanged)
    );
    assert_eq!(inspect(&a, &loc).await.document().entries().len(), 1);
    assert_eq!(fs::read_dir(&temp.0).unwrap().count(), 1);
}
#[tokio::test]
async fn private_non_utf8_locations_are_not_reconstructed_from_display_text() {
    let temp = Temp::new();
    let path = temp
        .0
        .join(std::ffi::OsString::from_vec(b"private-\xff".to_vec()));
    directory(&path);
    let loc = ConfigLocation::User {
        directory: path.clone(),
    };
    let store = ConfigEditStore::new(OperationPool::new());
    let before = inspect(&store, &loc).await;
    written(store.edit(
        loc.clone(),
        before.version().clone(),
        RegistrationEdit::add(entry("a", Scope::User)),
    ))
    .await
    .unwrap();
    assert!(path.join("extensions.json").is_file());
    assert!(!temp.0.join("private-�").exists());
    for debug in [
        format!("{loc:?}"),
        format!("{store:?}"),
        format!("{:?}", inspect(&store, &loc).await.version()),
    ] {
        assert!(!debug.contains("private-"));
    }
}
#[tokio::test]
async fn held_cooperative_lock_keeps_worker_owned_until_cancelled_and_settled() {
    use sodashitsu_persist::file::ParentDir;
    use sodashitsu_persist::lock::{LockLease, LockOptions};
    let temp = Temp::new();
    let loc = location(&temp, false);
    let path = temp.0.clone();
    let (ready, entered) = tokio::sync::oneshot::channel();
    let (resume, gate) = std::sync::mpsc::channel();
    let lock = OperationPool::new()
        .start(Duration::from_secs(10), move |ctx| {
            let parent = ParentDir::open(ctx, &path)?;
            let lease = LockLease::acquire(
                ctx,
                &parent,
                std::path::Path::new("extensions.json"),
                LockOptions::default(),
            )?;
            ready.send(()).unwrap();
            gate.recv().unwrap();
            lease.release()
        })
        .unwrap();
    entered.await.unwrap();
    let store = ConfigEditStore::new(OperationPool::new());
    let before = inspect(&store, &loc).await;
    let op = store
        .edit(
            loc.clone(),
            before.version().clone(),
            RegistrationEdit::add(entry("a", Scope::User)),
        )
        .unwrap();
    let monitor = op.cancellation();
    assert!(store.is_writing());
    assert_eq!(
        store
            .clone()
            .edit(
                loc.clone(),
                before.version().clone(),
                RegistrationEdit::remove("a")
            )
            .unwrap_err(),
        StoreError::Busy
    );
    monitor.cancel();
    match op.wait().await {
        WriteOutcome::Cancelled(_)
        | WriteOutcome::Finished(Err(StoreError::Persistence(sodashitsu_persist::Error {
            kind: Kind::Cancelled,
            ..
        }))) => {}
        other => panic!("unexpected {other:?}"),
    };
    monitor.settled().await;
    assert!(!store.is_writing());
    assert!(!loc.path().exists());
    resume.send(()).unwrap();
    finish(Ok(lock)).await.unwrap();
    assert_eq!(fs::read_dir(&temp.0).unwrap().count(), 0);
}
