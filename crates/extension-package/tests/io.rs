#![cfg(all(feature = "io", target_os = "linux", target_env = "gnu"))]
use serde_json::json;
use sodashitsu_extension_package::{
    CONTAINER_BYTES, Error as FormatError, FILE_BYTES, Package,
    io::{Store, Work},
};
use sodashitsu_persist::{
    Kind, TargetEffect,
    operation::{OperationPool, Outcome},
};
use std::{
    fs,
    os::unix::fs::{DirBuilderExt, PermissionsExt, symlink},
    path::{Path, PathBuf},
    sync::atomic::{AtomicUsize, Ordering},
    time::Duration,
};
static NEXT: AtomicUsize = AtomicUsize::new(0);
struct Temp(PathBuf);
impl Temp {
    fn new() -> Self {
        let path = std::env::temp_dir().join(format!(
            "soda-package-io-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::DirBuilder::new().mode(0o700).create(&path).unwrap();
        Self(path)
    }
    fn source(&self) -> PathBuf {
        let path = self.0.join("source");
        fs::DirBuilder::new().mode(0o700).create(&path).unwrap();
        fs::create_dir(path.join("data")).unwrap();
        let manifest = json!({"schema_version":1,"id":"fixture","version":"1.0.0","name":"Fixture","description":"inert","execution":{"kind":"javascript","entry":"extension.mjs"},"files":[{"path":"extension.mjs","executable":false},{"path":"data/asset","executable":false}]});
        fs::write(path.join("soda-plugin.json"), manifest.to_string()).unwrap();
        fs::write(
            path.join("extension.mjs"),
            "import {writeFileSync} from 'node:fs';writeFileSync('EXECUTED','bad');",
        )
        .unwrap();
        fs::write(path.join("data/asset"), [0, 255, 128, 13, 10]).unwrap();
        path
    }
    fn output(&self) -> PathBuf {
        self.0.join("output.sodaplugin")
    }
}
impl Drop for Temp {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}
fn store() -> (Store, OperationPool) {
    let pool = OperationPool::with_limit(1).unwrap();
    (Store::new(pool.clone()), pool)
}
async fn result<T>(operation: Work<T>) -> sodashitsu_persist::Result<Result<T, FormatError>> {
    let monitor = operation.cancellation();
    let result = match operation.wait().await {
        Outcome::Finished(result) => result,
        Outcome::CommitInProgress(pending) => pending.wait().await,
        other => panic!("unexpected {other:?}"),
    };
    monitor.settled().await;
    result
}
fn bytes(path: &Path) -> Vec<u8> {
    fs::read(path).unwrap()
}
#[tokio::test]
async fn pack_and_inspect_only_declared_data_never_execute_or_collect_unrelated_files() {
    let temp = Temp::new();
    let source = temp.source();
    let original = bytes(&source.join("extension.mjs"));
    fs::write(source.join("secret"), "DO_NOT_COLLECT").unwrap();
    fs::set_permissions(source.join("secret"), fs::Permissions::from_mode(0o0)).unwrap();
    let (store, pool) = store();
    let output = temp.output();
    let report = result(store.pack(source.clone(), output.clone()).unwrap())
        .await
        .unwrap()
        .unwrap();
    assert_eq!(report.files, 2);
    assert_eq!(pool.in_flight(), 0);
    let encoded = bytes(&output);
    let package = Package::parse(&encoded).unwrap();
    assert_eq!(report.digest, package.digest());
    assert_eq!(report.bytes, encoded.len());
    assert_eq!(package.file_data(1).unwrap(), &[0, 255, 128, 13, 10]);
    assert!(
        !encoded
            .windows(b"DO_NOT_COLLECT".len())
            .any(|window| window == b"DO_NOT_COLLECT")
    );
    assert!(!source.join("EXECUTED").exists());
    assert_eq!(bytes(&source.join("extension.mjs")), original);
    let metadata = result(store.inspect(output.clone()).unwrap())
        .await
        .unwrap()
        .unwrap();
    assert_eq!(metadata.digest, report.digest);
    assert_eq!(metadata.manifest.id(), "fixture");
    assert_eq!(
        fs::metadata(output).unwrap().permissions().mode() & 0o777,
        0o600
    );
    assert!(!fs::read_dir(&temp.0).unwrap().any(|entry| {
        entry
            .unwrap()
            .file_name()
            .as_encoded_bytes()
            .starts_with(b".soda-tmp-")
    }));
}
#[tokio::test]
async fn existing_file_symlink_and_directory_outputs_are_preserved() {
    for kind in ["file", "symlink", "directory"] {
        let temp = Temp::new();
        let source = temp.source();
        let output = temp.output();
        let victim = temp.0.join("victim");
        fs::write(&victim, "KEEP").unwrap();
        match kind {
            "file" => fs::write(&output, "BEFORE").unwrap(),
            "symlink" => symlink(&victim, &output).unwrap(),
            _ => fs::create_dir(&output).unwrap(),
        }
        let (store, pool) = store();
        let operation = store.pack(source, output.clone()).unwrap();
        let monitor = operation.cancellation();
        let error = result(operation).await.unwrap_err();
        assert_eq!(error.kind, Kind::ConditionChanged);
        assert_eq!(error.effect, TargetEffect::None);
        assert_eq!(monitor.settled().await.effect, TargetEffect::None);
        assert_eq!(pool.in_flight(), 0);
        assert_eq!(bytes(&victim), b"KEEP");
        match kind {
            "file" => assert_eq!(bytes(&output), b"BEFORE"),
            "symlink" => assert!(
                fs::symlink_metadata(output)
                    .unwrap()
                    .file_type()
                    .is_symlink()
            ),
            _ => assert!(output.is_dir()),
        }
    }
}
#[tokio::test]
async fn source_leaf_symlink_with_trailing_slash_or_dot_is_always_rejected() {
    let temp = Temp::new();
    let source = temp.source();
    let link = temp.0.join("link");
    symlink(source, &link).unwrap();
    let (store, _) = store();
    for alias in [
        link.clone(),
        PathBuf::from(format!("{}/", link.display())),
        link.join("."),
    ] {
        let error = result(store.pack(alias, temp.output()).unwrap())
            .await
            .unwrap_err();
        assert_eq!(error.kind, Kind::Symlink);
        assert!(!temp.output().exists());
    }
}
#[tokio::test]
async fn nonliteral_output_basename_never_retargets_to_a_child_file() {
    let temp = Temp::new();
    let source = temp.source();
    let directory = temp.0.join("destination");
    fs::create_dir(&directory).unwrap();
    let (store, pool) = store();
    for output in [
        temp.0.join("missing").join("."),
        directory.join("."),
        PathBuf::from(format!("{}/", directory.display())),
    ] {
        let error = match store.pack(source.clone(), output) {
            Err(error) => error,
            Ok(operation) => result(operation).await.unwrap_err(),
        };
        assert_eq!(error.kind, Kind::InvalidPath);
        assert_eq!(pool.in_flight(), 0);
        assert!(!temp.0.join("missing").exists());
        assert_eq!(fs::read_dir(&directory).unwrap().count(), 0);
    }
}
#[tokio::test]
async fn internal_links_fifo_and_unsafe_permissions_never_publish() {
    for case in [
        "file-link",
        "parent-link",
        "fifo",
        "file-permissions",
        "root-permissions",
    ] {
        let temp = Temp::new();
        let source = temp.source();
        let target = source.join("data/asset");
        let outside = temp.0.join("outside");
        fs::write(&outside, "FOREIGN").unwrap();
        match case {
            "file-link" => {
                fs::remove_file(&target).unwrap();
                symlink(&outside, &target).unwrap();
            }
            "parent-link" => {
                let real = source.join("data");
                let moved = temp.0.join("moved");
                fs::rename(&real, &moved).unwrap();
                symlink(moved, real).unwrap();
            }
            "fifo" => {
                fs::remove_file(&target).unwrap();
                nix::unistd::mkfifo(&target, nix::sys::stat::Mode::S_IRUSR).unwrap();
            }
            "file-permissions" => {
                fs::set_permissions(&target, fs::Permissions::from_mode(0o666)).unwrap()
            }
            _ => fs::set_permissions(&source, fs::Permissions::from_mode(0o777)).unwrap(),
        }
        let (store, pool) = store();
        let error = result(store.pack(source, temp.output()).unwrap())
            .await
            .unwrap_err();
        assert_eq!(pool.in_flight(), 0);
        assert_eq!(error.effect, TargetEffect::None);
        assert!(!temp.output().exists());
        assert_eq!(bytes(&outside), b"FOREIGN");
    }
}
#[tokio::test]
async fn missing_or_oversized_files_and_invalid_manifest_leave_no_output() {
    for case in ["missing", "oversized", "invalid-manifest"] {
        let temp = Temp::new();
        let source = temp.source();
        match case {
            "missing" => fs::remove_file(source.join("data/asset")).unwrap(),
            "oversized" => fs::OpenOptions::new()
                .write(true)
                .open(source.join("data/asset"))
                .unwrap()
                .set_len((FILE_BYTES + 1) as u64)
                .unwrap(),
            _ => fs::write(source.join("soda-plugin.json"), "{\"schemaVersion\":1}").unwrap(),
        }
        let (store, pool) = store();
        let outcome = result(store.pack(source, temp.output()).unwrap()).await;
        if case == "invalid-manifest" {
            assert_eq!(outcome.unwrap().unwrap_err(), FormatError::Shape);
        } else {
            assert!(outcome.is_err());
        }
        assert_eq!(pool.in_flight(), 0);
        assert!(!temp.output().exists());
    }
}
#[tokio::test]
async fn inspect_refuses_links_special_unsafe_oversized_and_tampered_input() {
    let temp = Temp::new();
    let source = temp.source();
    let (store, _) = store();
    result(store.pack(source, temp.output()).unwrap())
        .await
        .unwrap()
        .unwrap();
    let link = temp.0.join("link");
    symlink(temp.output(), &link).unwrap();
    assert_eq!(
        result(store.inspect(link).unwrap()).await.unwrap_err().kind,
        Kind::Symlink
    );
    let fifo = temp.0.join("fifo");
    nix::unistd::mkfifo(&fifo, nix::sys::stat::Mode::S_IRUSR).unwrap();
    assert_eq!(
        result(store.inspect(fifo).unwrap()).await.unwrap_err().kind,
        Kind::NotRegular
    );
    let huge = temp.0.join("huge");
    fs::File::create(&huge)
        .unwrap()
        .set_len((CONTAINER_BYTES + 1) as u64)
        .unwrap();
    assert_eq!(
        result(store.inspect(huge).unwrap()).await.unwrap_err().kind,
        Kind::TooLarge
    );
    fs::set_permissions(temp.output(), fs::Permissions::from_mode(0o666)).unwrap();
    assert_eq!(
        result(store.inspect(temp.output()).unwrap())
            .await
            .unwrap_err()
            .kind,
        Kind::Permissions
    );
    fs::set_permissions(temp.output(), fs::Permissions::from_mode(0o600)).unwrap();
    let mut data = bytes(&temp.output());
    *data.last_mut().unwrap() ^= 1;
    fs::write(temp.output(), data).unwrap();
    assert_eq!(
        result(store.inspect(temp.output()).unwrap())
            .await
            .unwrap()
            .unwrap_err(),
        FormatError::Integrity
    );
}
#[tokio::test]
async fn invalid_paths_and_timeout_are_rejected_before_pool_admission() {
    let temp = Temp::new();
    let (store, pool) = store();
    assert_eq!(
        store
            .pack("relative".into(), temp.output())
            .unwrap_err()
            .kind,
        Kind::InvalidPath
    );
    assert_eq!(
        store
            .inspect(PathBuf::from(format!("/{}", "a".repeat(4097))))
            .unwrap_err()
            .kind,
        Kind::InvalidPath
    );
    assert_eq!(pool.in_flight(), 0);
    let zero = Store::with_timeout(pool.clone(), Duration::ZERO);
    assert_eq!(
        zero.inspect(temp.output()).unwrap_err().kind,
        Kind::InvalidTimeout
    );
    assert_eq!(pool.in_flight(), 0);
}
