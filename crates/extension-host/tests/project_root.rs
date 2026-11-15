#![cfg(all(feature = "store", target_os = "linux"))]
mod store_common;
use sodashitsu_extension_host::store::root::{git_config_bare, resolve_project_root};
use std::{fs, os::unix::fs::symlink};
use store_common::{Temp, directory, run};
#[test]
fn standard_git_boolean_and_bounded_no_include_parser() {
    for value in ["true", "TRUE # comment", "yes", "on", "1", "\"true\""] {
        assert_eq!(
            git_config_bare(format!("[core]\n bare = {value}\n").as_bytes()),
            Some(true),
            "{value}"
        );
    }
    for value in ["false", "no", "off", "0", "\"\""] {
        assert_eq!(
            git_config_bare(format!("[core]\n bare = {value}\n").as_bytes()),
            Some(false),
            "{value}"
        );
    }
    assert_eq!(git_config_bare(b"[Core]\n bare\n"), Some(true));
    assert_eq!(
        git_config_bare(b"[core]\n bare=false\n bare=yes\n"),
        Some(true)
    );
    assert_eq!(git_config_bare(b"[core \"nested\"]\n bare=true\n"), None);
    assert_eq!(
        git_config_bare(b"[include]\n path=/must/not/read\n[core]\n bare=false\n"),
        Some(false)
    );
    for bytes in [
        b"[broken".as_slice(),
        b"[core]\n bare=invalid\n",
        b"",
        b"[core]\n bare=\"unterminated",
    ] {
        assert_eq!(git_config_bare(bytes), None);
    }
    assert_eq!(git_config_bare(&vec![b' '; 65537]), None);
    let wide = format!("{}[core]\n bare=true\n", "[other]\n".repeat(7000));
    assert!(wide.len() < 65536);
    assert_eq!(git_config_bare(wide.as_bytes()), Some(true));
}
#[tokio::test]
async fn native_roots_git_pointers_bare_and_finite_metadata() {
    for name in [
        "explicit",
        "not-repo",
        "git-dir",
        "nested",
        "cwd-file",
        "cwd-symlink",
        "git-missing-head",
        "gitdir-relative",
        "gitdir-absolute",
        "gitdir-spaces",
        "gitdir-bom",
        "gitdir-invalid-utf8",
        "gitdir-oversized",
        "malformed-git",
        "bare-true",
        "bare-false",
    ] {
        let temp = Temp::new();
        let root = temp.0.join("root");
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
            let target = if name == "gitdir-spaces" {
                " shared "
            } else {
                "shared"
            };
            let shared = root.join(target);
            directory(&shared);
            fs::write(shared.join("HEAD"), b"ref: refs/heads/main\n").unwrap();
            let pointer = if name == "gitdir-absolute" {
                shared.to_str().unwrap()
            } else {
                target
            };
            let mut bytes = format!("gitdir: {pointer}\r\n").into_bytes();
            match name {
                "gitdir-bom" => bytes.splice(0..0, [0xef, 0xbb, 0xbf]).for_each(drop),
                "gitdir-invalid-utf8" => bytes.push(0xff),
                "gitdir-oversized" => bytes = vec![b' '; 65537],
                _ => {}
            }
            fs::write(root.join(".git"), bytes).unwrap();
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
                format!("[core]\n bare={}\n", name == "bare-true"),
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
                cwd = temp.0.join("link");
                symlink(&root, &cwd).unwrap();
            }
            _ => {}
        }
        let result = run(move |ctx| resolve_project_root(ctx, &cwd, name == "explicit"))
            .await
            .unwrap();
        let accepted = matches!(
            name,
            "explicit"
                | "git-dir"
                | "nested"
                | "cwd-file"
                | "cwd-symlink"
                | "gitdir-relative"
                | "gitdir-absolute"
                | "gitdir-spaces"
                | "bare-true"
        );
        assert_eq!(result, accepted.then_some(root), "{name}");
    }
}
#[tokio::test]
async fn native_utf8_paths_accept_unicode_and_reject_controls_or_missing() {
    use std::os::unix::ffi::OsStringExt;
    let temp = Temp::new();
    let root = temp.0.clone();
    run(move |ctx| {
        for name in ["normal ", "bad\u{200b}", &"😀".repeat(40)] {
            let path = root.join(name);
            directory(&path);
            assert_eq!(resolve_project_root(ctx, &path, true)?, Some(path));
        }
        let control = root.join("bad\n");
        directory(&control);
        assert!(resolve_project_root(ctx, &control, true)?.is_none());
        let non_utf8 = root.join(std::ffi::OsString::from_vec(b"x\xff".to_vec()));
        directory(&non_utf8);
        assert!(resolve_project_root(ctx, &non_utf8, true)?.is_none());
        assert!(resolve_project_root(ctx, &root.join("missing"), true)?.is_none());
        Ok(())
    })
    .await
    .unwrap();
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
