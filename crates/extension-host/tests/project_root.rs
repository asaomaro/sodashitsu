#![cfg(all(feature = "store", target_os = "linux"))]
mod store_common;
use sodashitsu_extension_host::store::root::{git_config_value, resolve_project_root};
use std::{fs, os::unix::fs::symlink};
use store_common::{Temp, directory, run};
#[test]
fn original_git_config_corner_cases_match() {
    let fixture: serde_json::Value = serde_json::from_str(include_str!(
        "../../../fixtures/extensions/config-approval.json"
    ))
    .unwrap();
    for c in fixture["gitConfigCases"].as_array().unwrap() {
        assert_eq!(
            git_config_value(c["text"].as_str().unwrap(), "core", "bare"),
            c["expected"].as_str(),
            "{c}"
        );
    }
}
#[tokio::test]
async fn original_project_roots_and_explicit_bounded_metadata_difference() {
    let fixture: serde_json::Value = serde_json::from_str(include_str!(
        "../../../fixtures/extensions/config-approval.json"
    ))
    .unwrap();
    for c in fixture["projectRoots"].as_array().unwrap() {
        let name = c["name"].as_str().unwrap();
        let temp = Temp::new();
        let base = temp.0.clone();
        let root = base.join("root");
        let shared = base.join("shared");
        directory(&root);
        let mut cwd = root.clone();
        if matches!(
            name,
            "git-dir" | "nested" | "cwd-file" | "cwd-symlink" | "git-missing-head"
        ) {
            directory(root.join(".git"));
            if name != "git-missing-head" {
                fs::write(root.join(".git/HEAD"), b"ref: refs/heads/main\n").unwrap();
            }
        }
        if name.starts_with("gitdir-") {
            directory(&shared);
            fs::write(shared.join("HEAD"), b"ref: refs/heads/main\n").unwrap();
            fs::write(
                root.join(".git"),
                format!(
                    "{}gitdir: {}{}\n",
                    if name == "gitdir-bom" { "\u{feff}" } else { "" },
                    if name == "gitdir-absolute" {
                        shared.to_str().unwrap()
                    } else {
                        "../shared"
                    },
                    if name == "gitdir-oversized" {
                        " ".repeat(65537)
                    } else {
                        String::new()
                    }
                ),
            )
            .unwrap();
        }
        if name == "malformed-git" {
            fs::write(root.join(".git"), b"wrong").unwrap();
        }
        if name.starts_with("bare-") {
            directory(root.join("objects"));
            directory(root.join("refs"));
            fs::write(root.join("HEAD"), b"ref: refs/heads/main\n").unwrap();
            fs::write(
                root.join("config"),
                format!(
                    "[core]\n bare = {}\n",
                    if name == "bare-true" {
                        "TRUE # yes"
                    } else {
                        "false"
                    }
                ),
            )
            .unwrap();
        }
        match name {
            "nested" => {
                cwd = root.join("deep/sub");
                directory(&cwd);
            }
            "cwd-file" => {
                cwd = root.join("file");
                fs::write(&cwd, b"file").unwrap();
            }
            "cwd-symlink" => {
                cwd = base.join("link");
                symlink(&root, &cwd).unwrap();
            }
            _ => {}
        }
        let explicit = c["explicit"].as_bool().unwrap();
        let result = run(move |ctx| resolve_project_root(ctx, &cwd, explicit))
            .await
            .unwrap();
        let normalized = result.as_ref().map(|path| {
            path.to_str()
                .unwrap()
                .replace(base.to_str().unwrap(), "<CASE>")
        });
        if name == "gitdir-oversized" {
            assert_eq!(c["expected"], "<CASE>/root");
            assert!(result.is_none(), "bounded root metadata must be rejected");
        } else {
            assert_eq!(normalized.as_deref(), c["expected"].as_str(), "{name}");
        }
    }
}
#[tokio::test]
async fn forbidden_non_utf8_and_missing_explicit_paths_are_rejected() {
    use std::os::unix::ffi::OsStringExt;
    let temp = Temp::new();
    let root = temp.0.clone();
    run(move |ctx| {
        let forbidden = root.join("bad\u{200b}");
        directory(&forbidden);
        assert!(resolve_project_root(ctx, &forbidden, true)?.is_none());
        let non_utf8 = root.join(std::ffi::OsString::from_vec(vec![b'x', 0xff]));
        directory(&non_utf8);
        assert!(resolve_project_root(ctx, &non_utf8, true)?.is_none());
        assert!(resolve_project_root(ctx, &root.join("missing"), true)?.is_none());
        Ok(())
    })
    .await
    .unwrap();
}
#[tokio::test]
async fn path_length_is_utf16_units_for_root_discovery() {
    let temp = Temp::new();
    let mut root = temp.0.clone();
    while root.to_str().unwrap().encode_utf16().count() <= 1024 {
        root.push("😀".repeat(40));
    }
    assert!(root.to_str().unwrap().chars().count() < 1024);
    directory(&root);
    assert!(
        run(move |ctx| resolve_project_root(ctx, &root, true))
            .await
            .unwrap()
            .is_none()
    );
}
#[tokio::test]
async fn cancelled_discovery_propagates_instead_of_non_repository() {
    use sodashitsu_persist::{Kind, operation::OperationPool};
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
                    resolve_project_root(ctx, &root, false)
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
