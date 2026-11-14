#![cfg(all(feature = "store", target_os = "linux"))]
mod store_common;
use sodashitsu_extension_host::store::config::{self, ConfigStore};
use sodashitsu_persist::{
    Kind,
    operation::{OperationPool, Outcome},
};
use std::{fs, os::unix::fs::symlink};
use store_common::{Temp, directory, mode, run};
#[tokio::test]
async fn original_file_load_cases_match_in_owned_directories() {
    let fixture: serde_json::Value = serde_json::from_str(include_str!(
        "../../../fixtures/extensions/config-approval.json"
    ))
    .unwrap();
    for case in fixture["fileLoads"].as_array().unwrap() {
        let name = case["input"]["name"].as_str().unwrap();
        let kind = case["input"]["kind"].as_str().unwrap();
        let project = case["input"]["scope"] == "project";
        let temp = Temp::new();
        let parent = temp.0.join("parent");
        let root = parent.join("root");
        directory(&root);
        mode(&parent, 0o700);
        let soda = root.join(".soda");
        let path = if project {
            soda.join("extensions.json")
        } else {
            root.join("extensions.json")
        };
        if project && kind != "soda-missing" {
            match kind {
                "soda-file" => fs::write(&soda, b"file").unwrap(),
                "soda-symlink" => {
                    directory(root.join("actual"));
                    symlink("actual", &soda).unwrap();
                }
                _ => directory(&soda),
            }
        }
        let body = br#"{"extensions":[{"id":"hello","command":"echo hello"}]}"#;
        if !matches!(kind, "missing" | "soda-file" | "soda-missing") {
            match kind {
                "symlink" => {
                    fs::write(root.join("actual-file"), body).unwrap();
                    mode(root.join("actual-file"), 0o600);
                    symlink(root.join("actual-file"), &path).unwrap();
                }
                "directory" => directory(&path),
                "fifo" => nix::unistd::mkfifo(
                    &path,
                    nix::sys::stat::Mode::S_IRUSR | nix::sys::stat::Mode::S_IWUSR,
                )
                .unwrap(),
                _ => {
                    let data = match kind {
                        "bad-utf8" => vec![0xff],
                        "bom" => [&[0xef, 0xbb, 0xbf][..], body].concat(),
                        "too-large" => vec![b' '; 65537],
                        _ => body.to_vec(),
                    };
                    fs::write(&path, data).unwrap();
                    mode(&path, 0o600);
                }
            }
        }
        match kind {
            "readable" => mode(&path, 0o644),
            "group-write" => mode(&path, 0o620),
            "other-write" => mode(&path, 0o602),
            "soda-group-write" => mode(&soda, 0o720),
            "soda-other-write" => mode(&soda, 0o702),
            "root-group-write" => mode(&root, 0o720),
            "root-other-write" => mode(&root, 0o702),
            "ancestor-group-write" => mode(&parent, 0o720),
            "ancestor-other-write" => mode(&parent, 0o702),
            "ancestor-sticky" => mode(&parent, 0o1777),
            _ => {}
        }
        let root_copy = root.clone();
        let path_copy = path.clone();
        let result = run(move |ctx| {
            if project {
                let loaded = config::load_project(ctx, &root_copy)?;
                assert_eq!(loaded.path, path_copy);
                Ok((loaded.config, Some(loaded.group_writable)))
            } else {
                Ok((config::load_user(ctx, &path_copy)?, None))
            }
        })
        .await
        .unwrap();
        let (loaded, group) = result;
        let mut actual = serde_json::json!({"ids":loaded.entries.iter().map(|entry|entry.entry().id.as_str()).collect::<Vec<_>>(),"problem":loaded.problem,"warning":loaded.warning});
        if let Some(group) = group {
            actual["groupWritable"] = group.into();
        }
        assert_eq!(actual, case["expected"], "{name}");
    }
}
#[tokio::test]
async fn async_store_uses_shared_pool_and_redacts_project_path() {
    let temp = Temp::new();
    let root = temp.0.clone();
    directory(root.join(".soda"));
    fs::write(root.join(".soda/extensions.json"), br#"{"extensions":[]}"#).unwrap();
    mode(root.join(".soda/extensions.json"), 0o600);
    let store = ConfigStore::new(OperationPool::new());
    let Outcome::Finished(Ok(value)) = store.load_project(root).unwrap().wait().await else {
        panic!("failed load")
    };
    assert!(value.config.problem.is_none());
    assert!(!format!("{value:?}").contains("soda-store-test"));
    let Outcome::Finished(Ok(empty)) = store
        .load_user(temp.0.join("missing"))
        .unwrap()
        .wait()
        .await
    else {
        panic!("failed missing load")
    };
    assert!(empty.entries.is_empty());
    assert!(empty.problem.is_none());
}
#[tokio::test]
async fn cancellation_after_started_read_is_not_cached_as_empty() {
    let temp = Temp::new();
    let root = temp.0.clone();
    let (entered, ready) = tokio::sync::oneshot::channel();
    let (resume, gate) = std::sync::mpsc::channel();
    let (report, observation) = tokio::sync::oneshot::channel();
    let op = OperationPool::new()
        .start(std::time::Duration::from_secs(10), move |ctx| {
            let _ = entered.send(());
            let _ = gate.recv();
            report
                .send(
                    config::load_user(ctx, &root.join("missing"))
                        .err()
                        .map(|e| e.kind),
                )
                .unwrap();
            Ok(())
        })
        .unwrap();
    ready.await.unwrap();
    let monitor = op.cancellation();
    monitor.cancel();
    let _ = resume.send(());
    assert_eq!(observation.await.unwrap(), Some(Kind::Cancelled));
    monitor.settled().await;
}
#[tokio::test]
async fn config_store_admission_obeys_the_host_shared_pool() {
    let temp = Temp::new();
    let pool = OperationPool::with_limit(1).unwrap();
    let (resume, gate) = std::sync::mpsc::channel();
    let held = pool
        .start(std::time::Duration::from_secs(10), move |_| {
            let _ = gate.recv();
            Ok(())
        })
        .unwrap();
    let store = ConfigStore::new(pool);
    assert_eq!(
        store.load_user(temp.0.join("missing")).unwrap_err().kind,
        Kind::PoolFull
    );
    let _ = resume.send(());
    assert!(matches!(held.wait().await, Outcome::Finished(Ok(()))));
}
