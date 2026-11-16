#![cfg(all(feature = "io", target_os = "linux", target_env = "gnu"))]
use sodashitsu_extension_host::{
    registration::{Document, Scope},
    store::edit::inspect_in,
};
use sodashitsu_extension_package::{
    Builder, Manifest,
    managed::{
        Action, ArtifactState, ConfigLocation, Error, ListStatus, ManagedId, Store, verify_in,
    },
};
use sodashitsu_persist::operation::{Operation, OperationPool, Outcome};
use std::{
    fs,
    os::unix::fs::{DirBuilderExt, PermissionsExt, symlink},
    path::PathBuf,
    time::Duration,
};
struct Temp(PathBuf);
impl Temp {
    fn new() -> Self {
        static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let path = std::env::temp_dir().join(format!(
            "soda-managed-test-{}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos(),
            NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
        ));
        fs::DirBuilder::new().mode(0o700).create(&path).unwrap();
        Self(path)
    }
}
impl Drop for Temp {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}
fn location(root: &Temp, project: bool) -> ConfigLocation {
    if project {
        ConfigLocation::Project {
            root: root.0.clone(),
        }
    } else {
        ConfigLocation::User {
            directory: root.0.clone(),
        }
    }
}
fn package(root: &Temp, native: bool, version: &str, data: &[u8]) -> PathBuf {
    let execution = if native {
        serde_json::json!({"kind":"native","entry":"bin/entry","target":{"os":std::env::consts::OS,"arch":std::env::consts::ARCH}})
    } else {
        serde_json::json!({"kind":"javascript","entry":"lib/entry.mjs"})
    };
    let entry = execution["entry"].as_str().unwrap();
    let manifest=Manifest::parse(serde_json::json!({"schema_version":1,"id":"test","version":version,"name":"current package","description":"test package","execution":execution,"files":[{"path":entry,"executable":native},{"path":"assets/empty","executable":false}]}).to_string().as_bytes()).unwrap();
    let mut builder = Builder::new(manifest);
    builder.push(entry, data).unwrap();
    builder.push("assets/empty", b"").unwrap();
    let path = root.0.join(format!("package-{version}.sodaplugin"));
    fs::write(&path, builder.finish().unwrap()).unwrap();
    fs::set_permissions(&path, fs::Permissions::from_mode(0o600)).unwrap();
    path
}
async fn finish<T>(
    operation: Operation<std::result::Result<T, Error>>,
) -> std::result::Result<T, Error> {
    match operation.wait().await {
        Outcome::Finished(result) => result.map_err(Error::Persistence)?,
        other => panic!("unexpected {other:?}"),
    }
}
fn document(location: &ConfigLocation) -> Document {
    Document::parse(&fs::read(location.path()).unwrap(), location.scope()).unwrap()
}
async fn verify(
    location: ConfigLocation,
) -> std::result::Result<sodashitsu_extension_package::Metadata, Error> {
    let entry = document(&location).entries()[0].clone();
    let op = OperationPool::new()
        .start(Duration::from_secs(5), move |ctx| {
            Ok(verify_in(ctx, &location, &entry))
        })
        .unwrap();
    finish(op).await
}
fn payload(location: &ConfigLocation, id: &str) -> PathBuf {
    let base = match location {
        ConfigLocation::User { directory } => directory.clone(),
        ConfigLocation::Project { root } => root.join(".soda"),
    };
    base.join("packages").join(id).join("payload")
}
fn copy_fixture_tree(from: &std::path::Path, to: &std::path::Path) {
    fs::DirBuilder::new().mode(0o700).create(to).unwrap();
    for entry in fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let target = to.join(entry.file_name());
        if entry.file_type().unwrap().is_dir() {
            copy_fixture_tree(&entry.path(), &target);
        } else {
            fs::copy(entry.path(), target).unwrap();
        }
    }
}
#[test]
fn management_identifiers_use_the_current_registration_rules_and_redact_debug() {
    for valid in ["a", "0", "a_b-9", &"a".repeat(64)] {
        assert_eq!(ManagedId::parse(valid).unwrap().as_str(), valid);
    }
    for invalid in [
        "",
        "_leading",
        "-leading",
        "UPPER",
        "../escape",
        "a.b",
        "a b",
        "a\nb",
        "日本語",
        &"a".repeat(65),
    ] {
        assert!(ManagedId::parse(invalid).is_err(), "{invalid}");
    }
    assert!(!format!("{:?}", ManagedId::parse("private_id").unwrap()).contains("private_id"));
}
#[tokio::test]
async fn management_enable_disable_remove_preserves_code_and_normal_noop_source_in_both_scopes() {
    for native in [false, true] {
        for project in [false, true] {
            let source = Temp::new();
            let root = Temp::new();
            let location = location(&root, project);
            let store = Store::new(OperationPool::new());
            let id = ManagedId::parse("test").unwrap();
            let installed = finish(
                store
                    .install(
                        location.clone(),
                        package(&source, native, "1.0.0", b"not executed"),
                    )
                    .unwrap()
                    .operation,
            )
            .await
            .unwrap();
            let enabled = finish(
                store
                    .change(location.clone(), id.clone(), Action::Enable)
                    .unwrap(),
            )
            .await
            .unwrap();
            assert!(enabled.changed);
            assert_eq!(enabled.enabled, Some(true));
            assert!(document(&location).entries()[0].enabled());
            let raw = fs::read(location.path()).unwrap();
            fs::set_permissions(location.path(), fs::Permissions::from_mode(0o640)).unwrap();
            let meta = fs::metadata(location.path()).unwrap();
            let noop = finish(
                store
                    .change(location.clone(), id.clone(), Action::Enable)
                    .unwrap(),
            )
            .await
            .unwrap();
            assert!(!noop.changed);
            assert_eq!(fs::read(location.path()).unwrap(), raw);
            assert_eq!(
                fs::metadata(location.path()).unwrap().permissions().mode(),
                meta.permissions().mode()
            );
            let disabled = finish(
                store
                    .change(location.clone(), id.clone(), Action::Disable)
                    .unwrap(),
            )
            .await
            .unwrap();
            assert!(disabled.changed);
            assert!(!document(&location).entries()[0].enabled());
            let removed = finish(store.change(location.clone(), id, Action::Remove).unwrap())
                .await
                .unwrap();
            assert!(removed.changed);
            assert_eq!(removed.enabled, None);
            assert!(document(&location).entries().is_empty());
            assert!(
                payload(&location, &installed.install_id)
                    .join(if native { "bin/entry" } else { "lib/entry.mjs" })
                    .exists()
            );
        }
    }
}
#[tokio::test]
async fn broken_payload_does_not_prevent_explicit_disable_or_registration_removal() {
    let source = Temp::new();
    let root = Temp::new();
    let location = location(&root, false);
    let store = Store::new(OperationPool::new());
    let id = ManagedId::parse("test").unwrap();
    let installed = finish(
        store
            .install(
                location.clone(),
                package(&source, false, "1.0.0", b"not executed"),
            )
            .unwrap()
            .operation,
    )
    .await
    .unwrap();
    finish(
        store
            .change(location.clone(), id.clone(), Action::Enable)
            .unwrap(),
    )
    .await
    .unwrap();
    let dir = payload(&location, &installed.install_id);
    fs::write(dir.join("lib/entry.mjs"), b"broken").unwrap();
    fs::remove_file(dir.parent().unwrap().join("package.header")).unwrap();
    fs::write(dir.join("user-data"), b"KEEP").unwrap();
    assert!(
        finish(
            store
                .change(location.clone(), id.clone(), Action::Enable)
                .unwrap()
        )
        .await
        .is_err()
    );
    let disabled = finish(
        store
            .change(location.clone(), id.clone(), Action::Disable)
            .unwrap(),
    )
    .await
    .unwrap();
    assert!(disabled.changed);
    assert!(!document(&location).entries()[0].enabled());
    finish(store.change(location.clone(), id, Action::Remove).unwrap())
        .await
        .unwrap();
    assert!(document(&location).entries().is_empty());
    assert_eq!(fs::read(dir.join("user-data")).unwrap(), b"KEEP");
    assert_eq!(fs::read(dir.join("lib/entry.mjs")).unwrap(), b"broken");
}
#[tokio::test]
async fn manually_changed_managed_registration_can_be_disabled_but_not_enabled_or_removed() {
    let source = Temp::new();
    let root = Temp::new();
    let location = location(&root, false);
    let store = Store::new(OperationPool::new());
    let id = ManagedId::parse("test").unwrap();
    finish(
        store
            .install(
                location.clone(),
                package(&source, false, "1.0.0", b"not executed"),
            )
            .unwrap()
            .operation,
    )
    .await
    .unwrap();
    let mut raw: serde_json::Value =
        serde_json::from_slice(&fs::read(location.path()).unwrap()).unwrap();
    raw["extensions"][0]["enabled"] = serde_json::json!(true);
    raw["extensions"][0]["description"] = serde_json::json!("manual description");
    fs::write(location.path(), raw.to_string()).unwrap();
    let before = fs::read(location.path()).unwrap();
    for action in [Action::Enable, Action::Remove] {
        assert!(matches!(
            finish(store.change(location.clone(), id.clone(), action).unwrap()).await,
            Err(Error::Conflict)
        ));
        assert_eq!(fs::read(location.path()).unwrap(), before);
    }
    finish(store.change(location.clone(), id, Action::Disable).unwrap())
        .await
        .unwrap();
    let entry = document(&location).entries()[0].clone();
    assert!(!entry.enabled());
    assert_eq!(entry.description(), Some("manual description"));
    assert!(!entry.package_binding_matches().unwrap());
}
#[tokio::test]
async fn management_never_adopts_manual_entries_or_initializes_a_missing_project_config() {
    let root = Temp::new();
    let store = Store::new(OperationPool::new());
    let id = ManagedId::parse("test").unwrap();
    for action in [Action::Enable, Action::Disable, Action::Remove] {
        assert!(matches!(
            finish(
                store
                    .change(location(&root, true), id.clone(), action)
                    .unwrap()
            )
            .await,
            Err(Error::Registration(
                sodashitsu_extension_host::store::StoreError::EntryMissing
            ))
        ));
        assert!(!root.0.join(".soda").exists());
    }
    let location = location(&root, false);
    let raw=br#"{"schema_version":1,"extensions":[{"id":"test","execution":{"kind":"native","program":"/manual"}}]}"#;
    fs::write(location.path(), raw).unwrap();
    for action in [Action::Enable, Action::Disable, Action::Remove] {
        assert!(matches!(
            finish(store.change(location.clone(), id.clone(), action).unwrap()).await,
            Err(Error::NotManaged)
        ));
        assert_eq!(fs::read(location.path()).unwrap(), raw);
    }
}
#[tokio::test]
async fn native_and_node_user_project_install_disabled_without_running_any_code() {
    for native in [true, false] {
        for project in [true, false] {
            let source = Temp::new();
            let root = Temp::new();
            let location = location(&root, project);
            let marker = root.0.join("MUST-NOT-RUN");
            let code = if native {
                format!("#!/bin/sh\ntouch {}\n", marker.display())
            } else {
                format!(
                    "import {{writeFileSync}} from 'node:fs'; writeFileSync({}, 'executed');",
                    serde_json::to_string(&marker).unwrap()
                )
            };
            let input = package(&source, native, "1.0.0", code.as_bytes());
            let store = Store::new(OperationPool::new());
            let accepted = store.install(location.clone(), input).unwrap();
            let monitor = accepted.artifact;
            assert_eq!(monitor.snapshot().install_id.len(), 36);
            let report = finish(accepted.operation).await.unwrap();
            assert!(!report.enabled && !report.updated);
            assert!(!marker.exists());
            assert_eq!(monitor.snapshot().state, ArtifactState::Complete);
            let doc = document(&location);
            let entry = &doc.entries()[0];
            assert!(!entry.enabled());
            assert!(entry.package_binding_matches().unwrap());
            let reference = entry.package().unwrap();
            assert_eq!(reference.install_id(), report.install_id);
            let tree = payload(&location, &report.install_id);
            assert_eq!(
                fs::read(tree.join(if native { "bin/entry" } else { "lib/entry.mjs" })).unwrap(),
                code.as_bytes()
            );
            assert_eq!(
                fs::metadata(tree.join(if native { "bin/entry" } else { "lib/entry.mjs" }))
                    .unwrap()
                    .permissions()
                    .mode()
                    & 0o7777,
                if native { 0o700 } else { 0o600 }
            );
            let metadata = verify(location.clone()).await.unwrap();
            assert_eq!(metadata.digest, report.digest);
            let list = finish(store.list(location).unwrap()).await.unwrap();
            assert_eq!(list.packages.len(), 1);
            assert_eq!(list.packages[0].status, ListStatus::Unverified);
        }
    }
}
#[tokio::test]
async fn readonly_empty_missing_and_invalid_sources_never_initialize_or_repair() {
    let root = Temp::new();
    let store = Store::new(OperationPool::new());
    for location in [
        location(&root, false),
        location(&root, true),
        ConfigLocation::User {
            directory: root.0.join("missing"),
        },
    ] {
        assert!(
            finish(store.list(location).unwrap())
                .await
                .unwrap()
                .packages
                .is_empty()
        );
        assert_eq!(fs::read_dir(&root.0).unwrap().count(), 0);
    }
    let location = location(&root, false);
    fs::write(location.path(), b"invalid").unwrap();
    assert!(matches!(
        finish(store.list(location.clone()).unwrap()).await,
        Err(Error::Registration(_))
    ));
    assert_eq!(fs::read(location.path()).unwrap(), b"invalid");
}
#[tokio::test]
async fn update_uses_new_uuid_resets_disabled_and_preserves_old_code_and_other_entries() {
    let source = Temp::new();
    let root = Temp::new();
    let location = location(&root, true);
    let store = Store::new(OperationPool::new());
    let first = finish(
        store
            .install(location.clone(), package(&source, false, "1.0.0", b"old"))
            .unwrap()
            .operation,
    )
    .await
    .unwrap();
    let mut raw: serde_json::Value =
        serde_json::from_slice(&fs::read(location.path()).unwrap()).unwrap();
    raw["extensions"][0]["enabled"] = serde_json::json!(true);
    raw["extensions"].as_array_mut().unwrap().push(serde_json::json!({"id":"manual","execution":{"kind":"native","program":"/private/manual"}}));
    fs::write(location.path(), raw.to_string()).unwrap();
    let second = finish(
        store
            .install(location.clone(), package(&source, false, "2.0.0", b"new"))
            .unwrap()
            .operation,
    )
    .await
    .unwrap();
    assert!(second.updated && !second.enabled);
    assert_ne!(first.install_id, second.install_id);
    assert_eq!(
        fs::read(payload(&location, &first.install_id).join("lib/entry.mjs")).unwrap(),
        b"old"
    );
    assert_eq!(
        fs::read(payload(&location, &second.install_id).join("lib/entry.mjs")).unwrap(),
        b"new"
    );
    let doc = document(&location);
    assert_eq!(doc.entries().len(), 2);
    assert_eq!(doc.entries()[1].id(), "manual");
    assert!(!doc.entries()[0].enabled());
    verify(location).await.unwrap();
}
#[tokio::test]
async fn manual_and_manually_changed_registrations_are_not_overwritten() {
    let source = Temp::new();
    let root = Temp::new();
    let location = location(&root, false);
    let store = Store::new(OperationPool::new());
    let input = package(&source, false, "1.0.0", b"new");
    let raw=br#"{"schema_version":1,"extensions":[{"id":"test","execution":{"kind":"native","program":"/manual"}}]}"#;
    fs::write(location.path(), raw).unwrap();
    let accepted = store.install(location.clone(), input.clone()).unwrap();
    let trace = accepted.artifact;
    assert!(matches!(
        finish(accepted.operation).await,
        Err(Error::Conflict)
    ));
    assert_eq!(trace.snapshot().state, ArtifactState::NotCreated);
    assert_eq!(fs::read(location.path()).unwrap(), raw);
    assert!(!root.0.join("packages").exists());
    fs::remove_file(location.path()).unwrap();
    finish(
        store
            .install(location.clone(), input.clone())
            .unwrap()
            .operation,
    )
    .await
    .unwrap();
    let mut raw: serde_json::Value =
        serde_json::from_slice(&fs::read(location.path()).unwrap()).unwrap();
    raw["extensions"][0]["description"] = serde_json::json!("manual edit");
    fs::write(location.path(), raw.to_string()).unwrap();
    let before = fs::read(location.path()).unwrap();
    assert!(matches!(
        finish(store.install(location.clone(), input).unwrap().operation).await,
        Err(Error::Conflict)
    ));
    assert_eq!(fs::read(location.path()).unwrap(), before);
}
#[tokio::test]
async fn payload_tamper_is_unverified_in_list_and_rejected_by_full_verification() {
    let source = Temp::new();
    let root = Temp::new();
    let location = location(&root, false);
    let store = Store::new(OperationPool::new());
    let report = finish(
        store
            .install(
                location.clone(),
                package(&source, false, "1.0.0", b"original"),
            )
            .unwrap()
            .operation,
    )
    .await
    .unwrap();
    let dir = payload(&location, &report.install_id);
    let entry = dir.join("lib/entry.mjs");
    fs::write(&entry, b"tampered").unwrap();
    assert_eq!(
        finish(store.list(location.clone()).unwrap())
            .await
            .unwrap()
            .packages[0]
            .status,
        ListStatus::Unverified
    );
    assert!(verify(location.clone()).await.is_err());
    fs::write(&entry, b"original").unwrap();
    verify(location.clone()).await.unwrap();
    fs::write(dir.join("extra"), b"extra").unwrap();
    assert!(verify(location.clone()).await.is_err());
    fs::remove_file(dir.join("extra")).unwrap();
    fs::rename(&entry, dir.join("original")).unwrap();
    symlink("../original", &entry).unwrap();
    assert!(verify(location.clone()).await.is_err());
    fs::remove_file(&entry).unwrap();
    fs::rename(dir.join("original"), &entry).unwrap();
    fs::set_permissions(&entry, fs::Permissions::from_mode(0o700)).unwrap();
    assert!(verify(location.clone()).await.is_err());
    fs::set_permissions(&entry, fs::Permissions::from_mode(0o600)).unwrap();
    verify(location.clone()).await.unwrap();
    fs::remove_file(&entry).unwrap();
    assert!(verify(location).await.is_err());
}
#[tokio::test]
async fn metadata_missing_invalid_target_scope_and_root_aliases_fail_without_execution() {
    let source = Temp::new();
    let root = Temp::new();
    let location = location(&root, false);
    let store = Store::new(OperationPool::new());
    let report = finish(
        store
            .install(location.clone(), package(&source, false, "1.0.0", b"safe"))
            .unwrap()
            .operation,
    )
    .await
    .unwrap();
    let header = payload(&location, &report.install_id)
        .parent()
        .unwrap()
        .join("package.header");
    let bytes = fs::read(&header).unwrap();
    fs::remove_file(&header).unwrap();
    assert_eq!(
        finish(store.list(location.clone()).unwrap())
            .await
            .unwrap()
            .packages[0]
            .status,
        ListStatus::Missing
    );
    fs::write(&header, b"invalid").unwrap();
    assert_eq!(
        finish(store.list(location.clone()).unwrap())
            .await
            .unwrap()
            .packages[0]
            .status,
        ListStatus::Invalid
    );
    fs::write(&header, &bytes).unwrap();
    fs::set_permissions(&header, fs::Permissions::from_mode(0o600)).unwrap();
    let other = Temp::new();
    let entry = document(&location).entries()[0].clone();
    let otherlocation = ConfigLocation::User {
        directory: other.0.clone(),
    };
    copy_fixture_tree(&root.0.join("packages"), &other.0.join("packages"));
    let result = OperationPool::new()
        .start(Duration::from_secs(5), move |ctx| {
            Ok(verify_in(ctx, &otherlocation, &entry))
        })
        .unwrap();
    assert!(matches!(finish(result).await, Err(Error::Conflict)));
    let alias = source.0.join("alias");
    symlink(&root.0, &alias).unwrap();
    assert!(
        finish(
            store
                .list(ConfigLocation::User {
                    directory: alias.clone()
                })
                .unwrap()
        )
        .await
        .is_err()
    );
    assert!(
        finish(
            store
                .list(ConfigLocation::User {
                    directory: alias.join(".")
                })
                .unwrap()
        )
        .await
        .is_err()
    );
    let project = ConfigLocation::Project {
        root: root.0.clone(),
    };
    let op = OperationPool::new()
        .start(Duration::from_secs(5), move |ctx| {
            assert!(!inspect_in(ctx, &project).unwrap().exists());
            Ok(Ok(()))
        })
        .unwrap();
    finish(op).await.unwrap();
    assert_eq!(document(&location).entries()[0].scope(), Scope::User);
}
#[tokio::test]
async fn target_mismatch_invalid_archive_and_source_links_do_not_create_artifacts() {
    let source = Temp::new();
    let root = Temp::new();
    let location = location(&root, false);
    let store = Store::new(OperationPool::new());
    let input = package(&source, true, "1.0.0", b"native");
    let bytes = fs::read(&input).unwrap();
    let parsed = sodashitsu_extension_package::Package::parse(&bytes).unwrap();
    let mut manifest = parsed.manifest().as_value();
    manifest["execution"]["target"]["os"] = serde_json::json!("windows");
    let manifest = Manifest::parse(manifest.to_string().as_bytes()).unwrap();
    let mut builder = Builder::new(manifest);
    for (index, file) in parsed.files().enumerate() {
        builder
            .push(&file.path, parsed.file_data(index).unwrap())
            .unwrap();
    }
    fs::write(&input, builder.finish().unwrap()).unwrap();
    let accepted = store.install(location.clone(), input.clone()).unwrap();
    let trace = accepted.artifact;
    assert!(matches!(
        finish(accepted.operation).await,
        Err(Error::Format(
            sodashitsu_extension_package::Error::UnsupportedTarget
        ))
    ));
    assert_eq!(trace.snapshot().state, ArtifactState::NotCreated);
    assert_eq!(fs::read_dir(&root.0).unwrap().count(), 0);
    fs::write(&input, b"old JSON or broken archive").unwrap();
    assert!(
        finish(
            store
                .install(location.clone(), input.clone())
                .unwrap()
                .operation
        )
        .await
        .is_err()
    );
    assert_eq!(fs::read_dir(&root.0).unwrap().count(), 0);
    let link = source.0.join("link");
    symlink(&input, &link).unwrap();
    assert!(
        finish(store.install(location, link).unwrap().operation)
            .await
            .is_err()
    );
    assert_eq!(fs::read_dir(&root.0).unwrap().count(), 0);
}
#[tokio::test]
async fn original_header_digest_is_verified_even_when_valid_payload_hashes_match() {
    let source = Temp::new();
    let root = Temp::new();
    let location = location(&root, false);
    let store = Store::new(OperationPool::new());
    let report = finish(
        store
            .install(
                location.clone(),
                package(&source, false, "1.0.0", b"payload"),
            )
            .unwrap()
            .operation,
    )
    .await
    .unwrap();
    let header = payload(&location, &report.install_id)
        .parent()
        .unwrap()
        .join("package.header");
    let original = fs::read(&header).unwrap();
    let mut changed = original.clone();
    let size = u32::from_le_bytes(changed[8..12].try_into().unwrap());
    changed[8..12].copy_from_slice(&(size + 1).to_le_bytes());
    changed.push(b' ');
    fs::write(&header, changed).unwrap();
    assert_eq!(
        finish(store.list(location.clone()).unwrap())
            .await
            .unwrap()
            .packages[0]
            .status,
        ListStatus::Unverified
    );
    assert!(matches!(
        verify(location.clone()).await,
        Err(Error::Integrity)
    ));
    fs::write(header, original).unwrap();
    verify(location).await.unwrap();
}
