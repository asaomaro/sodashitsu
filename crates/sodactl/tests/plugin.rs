#![cfg(all(target_os = "linux", target_env = "gnu"))]
use serde_json::{Value, json};
use std::{
    fs,
    os::unix::fs::{DirBuilderExt, PermissionsExt, symlink},
    path::PathBuf,
    process::{Child, Command, Output},
    sync::atomic::{AtomicUsize, Ordering},
    thread,
    time::{Duration, Instant},
};
static NEXT: AtomicUsize = AtomicUsize::new(0);
struct Temp(PathBuf);
impl Temp {
    fn new() -> Self {
        let root = std::env::temp_dir().join(format!(
            "soda-package-cli-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::DirBuilder::new().mode(0o700).create(&root).unwrap();
        fs::DirBuilder::new()
            .mode(0o700)
            .create(root.join("home"))
            .unwrap();
        Self(root)
    }
    fn command(&self, args: &[&str]) -> Command {
        let mut command = Command::new(env!("CARGO_BIN_EXE_sodactl"));
        command
            .args(args)
            .current_dir(&self.0)
            .env_clear()
            .env("HOME", self.0.join("home"))
            .env("PATH", "/usr/bin:/bin")
            .env("LANG", "C.UTF-8")
            .env("SODA_TOKEN", "SHOULD_NOT_BE_USED")
            .env("SODA_SESSION", "SHOULD_NOT_BE_USED");
        command
    }
    fn run(&self, args: &[&str]) -> Output {
        self.command(args).output().unwrap()
    }
    fn source(&self, large: bool) -> PathBuf {
        let root = self.0.join("source");
        fs::create_dir(&root).unwrap();
        let mut files = vec![json!({"path":"extension.mjs","executable":false})];
        if large {
            let data = vec![b'x'; 248 * 1024];
            fs::write(root.join("extension.mjs"), &data).unwrap();
            for index in 1..128 {
                let name = format!("asset-{index}");
                fs::write(root.join(&name), &data).unwrap();
                files.push(json!({"path":name,"executable":false}));
            }
        } else {
            fs::write(root.join("extension.mjs"),"import {writeFileSync} from 'node:fs';writeFileSync('EXECUTED','PRIVATE_PAYLOAD_DO_NOT_LOG');").unwrap();
            fs::write(root.join("asset"), [0, 255, 128, 10]).unwrap();
            files.push(json!({"path":"asset","executable":false}));
        }
        fs::write(root.join("soda-plugin.json"),json!({"schema_version":1,"id":"fixture","version":"1.0.0","name":"日本語😀","description":"inert","execution":{"kind":"javascript","entry":"extension.mjs"},"files":files}).to_string()).unwrap();
        root
    }
}
impl Drop for Temp {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}
fn success(output: Output) -> Value {
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(output.stderr.is_empty());
    let value: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert!(!String::from_utf8_lossy(&output.stdout).contains("SHOULD_NOT_BE_USED"));
    value
}
fn failure(output: Output, code: i32) -> Value {
    assert_eq!(
        output.status.code(),
        Some(code),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(output.stdout.is_empty());
    let value: Value = serde_json::from_slice(&output.stderr).unwrap();
    assert!(!String::from_utf8_lossy(&output.stderr).contains("PRIVATE_PAYLOAD_DO_NOT_LOG"));
    value
}
#[test]
fn real_local_pack_inspect_json_is_inert_and_needs_no_server_credentials() {
    let temp = Temp::new();
    let source = temp.source(false);
    fs::write(source.join("unlisted-secret"), "UNLISTED_SECRET").unwrap();
    let packed = success(temp.run(&[
        "plugin",
        "pack",
        "source",
        "--timeout-ms",
        "10000",
        "--out",
        "./result.sodaplugin",
    ]));
    assert_eq!(packed["status"], "packed");
    assert_eq!(packed["effect"], "replaced");
    assert_eq!(packed["cleanup_incomplete"], false);
    assert_eq!(packed["id"], "fixture");
    assert_eq!(packed["files"], 2);
    let verified = success(temp.run(&[
        "plugin",
        "inspect",
        "result.sodaplugin",
        "--timeout-ms",
        "10000",
    ]));
    assert_eq!(verified["status"], "verified");
    assert_eq!(verified["effect"], "none");
    assert_eq!(verified["digest"], packed["digest"]);
    assert_eq!(verified["bytes"], packed["bytes"]);
    assert_eq!(verified["manifest"]["name"], "日本語😀");
    assert_eq!(verified["files"][1]["bytes"], 4);
    assert!(!verified.to_string().contains("PRIVATE_PAYLOAD_DO_NOT_LOG"));
    let bytes = fs::read(temp.0.join("result.sodaplugin")).unwrap();
    assert!(
        !bytes
            .windows(b"UNLISTED_SECRET".len())
            .any(|window| window == b"UNLISTED_SECRET")
    );
    assert!(!temp.0.join("EXECUTED").exists());
    assert!(!source.join("EXECUTED").exists());
    assert!(!temp.0.join("extensions.json").exists());
    assert_eq!(
        fs::metadata(temp.0.join("result.sodaplugin"))
            .unwrap()
            .permissions()
            .mode()
            & 0o777,
        0o600
    );
}
#[test]
fn existing_output_and_nonliteral_leaf_are_explicit_errors_without_overwrite() {
    let temp = Temp::new();
    temp.source(false);
    success(temp.run(&["plugin", "pack", "source", "--out", "result.sodaplugin"]));
    let before = fs::read(temp.0.join("result.sodaplugin")).unwrap();
    let error = failure(
        temp.run(&["plugin", "pack", "source", "--out", "result.sodaplugin"]),
        2,
    );
    assert_eq!(error["effect"], "none");
    assert_eq!(error["error"]["kind"], "ConditionChanged");
    assert_eq!(fs::read(temp.0.join("result.sodaplugin")).unwrap(), before);
    let error = failure(
        temp.run(&["plugin", "pack", "source", "--out", "missing/."]),
        2,
    );
    assert_eq!(error["error"]["kind"], "InvalidPath");
    assert!(!temp.0.join("missing").exists());
}
#[test]
fn invalid_flags_and_unavailable_commands_never_start_file_work() {
    let temp = Temp::new();
    temp.source(false);
    for args in [
        vec!["plugin"],
        vec!["plugin", "inspect"],
        vec!["plugin", "unknown", "source"],
        vec!["plugin", "pack", "source"],
        vec!["plugin", "inspect", "source", "--out", "artifact"],
        vec![
            "plugin", "pack", "source", "--out", "artifact", "--out", "other",
        ],
        vec![
            "plugin",
            "inspect",
            "source",
            "--timeout-ms",
            "1",
            "--timeout-ms",
            "2",
        ],
    ] {
        let error = failure(temp.run(&args), 2);
        assert_eq!(error["error"]["name"], "InputError");
        assert_eq!(error["effect"], "none");
    }
    for value in ["0", "120001", "-1", "NaN", ""] {
        failure(
            temp.run(&[
                "plugin",
                "pack",
                "source",
                "--out",
                "artifact",
                "--timeout-ms",
                value,
            ]),
            2,
        );
    }
    assert!(!temp.0.join("artifact").exists());
    assert!(!temp.0.join("other").exists());
}
#[test]
fn tamper_symlink_and_unknown_json_are_fixed_diagnostics() {
    let temp = Temp::new();
    temp.source(false);
    success(temp.run(&["plugin", "pack", "source", "--out", "result.sodaplugin"]));
    let path = temp.0.join("result.sodaplugin");
    let mut bytes = fs::read(&path).unwrap();
    *bytes.last_mut().unwrap() ^= 1;
    fs::write(&path, bytes).unwrap();
    let error = failure(temp.run(&["plugin", "inspect", "result.sodaplugin"]), 2);
    assert_eq!(error["error"]["kind"], "Integrity");
    assert_eq!(error["effect"], "none");
    symlink(&path, temp.0.join("link")).unwrap();
    let error = failure(temp.run(&["plugin", "inspect", "link"]), 1);
    assert_eq!(error["error"]["kind"], "Symlink");
    fs::write(
        temp.0.join("old"),
        br#"{"format":"sodashitsu-plugin","version":1,"manifest":{},"files":[]}"#,
    )
    .unwrap();
    let error = failure(temp.run(&["plugin", "inspect", "old"]), 2);
    assert_eq!(error["error"]["name"], "PackageError");
}
struct OwnedChild(Option<Child>);
#[test]
fn actual_deadline_returns_124_after_cleanup_without_publishing() {
    let temp = Temp::new();
    temp.source(true);
    let error = failure(
        temp.run(&[
            "plugin",
            "pack",
            "source",
            "--out",
            "deadline.sodaplugin",
            "--timeout-ms",
            "1",
        ]),
        124,
    );
    assert_eq!(error["effect"], "none");
    assert_eq!(error["cleanup_incomplete"], false);
    assert!(!temp.0.join("deadline.sodaplugin").exists());
    assert!(!fs::read_dir(&temp.0).unwrap().any(|entry| {
        entry
            .unwrap()
            .file_name()
            .as_encoded_bytes()
            .starts_with(b".soda-tmp-")
    }));
}
impl Drop for OwnedChild {
    fn drop(&mut self) {
        if let Some(child) = self.0.as_mut()
            && child.try_wait().ok().flatten().is_none()
        {
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}
fn handlers_ready(child: &mut Child) -> bool {
    let deadline = Instant::now() + Duration::from_secs(3);
    loop {
        if child.try_wait().unwrap().is_some() {
            return false;
        }
        if let Ok(status) = fs::read_to_string(format!("/proc/{}/status", child.id())) {
            let caught = status
                .lines()
                .find_map(|line| line.strip_prefix("SigCgt:"))
                .and_then(|value| u64::from_str_radix(value.trim(), 16).ok())
                .unwrap_or(0);
            if caught & 0x4002 == 0x4002 {
                return true;
            }
        }
        if Instant::now() > deadline {
            return false;
        }
        thread::yield_now();
    }
}
fn wait(child: &mut Child) {
    let deadline = Instant::now() + Duration::from_secs(5);
    while child.try_wait().unwrap().is_none() {
        assert!(Instant::now() < deadline, "package command did not settle");
        thread::sleep(Duration::from_millis(1));
    }
}
#[test]
fn actual_sigint_and_sigterm_return_machine_readable_effect_and_reap() {
    let temp = Temp::new();
    temp.source(true);
    for (signal, code) in [("-INT", 130), ("-TERM", 143)] {
        let output = if code == 130 {
            "int.sodaplugin"
        } else {
            "term.sodaplugin"
        };
        let mut command = temp.command(&[
            "plugin",
            "pack",
            "source",
            "--out",
            output,
            "--timeout-ms",
            "10000",
        ]);
        command
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped());
        let mut owned = OwnedChild(Some(command.spawn().unwrap()));
        let child = owned.0.as_mut().unwrap();
        assert!(
            handlers_ready(child),
            "package command finished before signal handlers were observed"
        );
        let killed = Command::new("/bin/kill")
            .arg(signal)
            .arg(child.id().to_string())
            .env_clear()
            .output()
            .unwrap();
        assert!(killed.status.success());
        wait(child);
        let actual = owned.0.take().unwrap().wait_with_output().unwrap();
        let error = failure(actual, code);
        assert_eq!(error["error"]["name"], "Interrupted");
        assert_eq!(error["cleanup_incomplete"], false);
        match error["effect"].as_str().unwrap() {
            "none" => assert!(!temp.0.join(output).exists()),
            "replaced" => {
                success(temp.run(&["plugin", "inspect", output]));
            }
            other => panic!("unexpected effect {other}"),
        }
    }
    assert!(!fs::read_dir(&temp.0).unwrap().any(|entry| {
        entry
            .unwrap()
            .file_name()
            .as_encoded_bytes()
            .starts_with(b".soda-tmp-")
    }));
}
