#![cfg(all(target_os = "linux", target_env = "gnu"))]
use serde_json::{Value, json};
use std::{
    fs,
    os::unix::fs::DirBuilderExt,
    path::PathBuf,
    process::{Child, Command, Output, Stdio},
    time::{Duration, Instant},
};
struct Temp(PathBuf);
impl Temp {
    fn new() -> Self {
        static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let path = std::env::temp_dir().join(format!(
            "soda-managed-cli-{}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos(),
            NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
        ));
        fs::DirBuilder::new().mode(0o700).create(&path).unwrap();
        for name in ["home", "state", "project"] {
            fs::DirBuilder::new()
                .mode(0o700)
                .create(path.join(name))
                .unwrap();
        }
        Self(path)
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
            .env("SODA_TOKEN", "PRIVATE_AMBIENT_TOKEN")
            .env("SODA_SESSION", "PRIVATE_AMBIENT_SESSION");
        command
    }
    fn run(&self, args: &[&str]) -> Output {
        self.command(args).output().unwrap()
    }
    fn pack(&self, native: bool, large: bool) {
        let root = self.0.join("source");
        fs::DirBuilder::new().mode(0o700).create(&root).unwrap();
        let name = if native { "entry" } else { "entry.mjs" };
        let execution = if native {
            json!({"kind":"native","entry":name,"target":{"os":"linux","arch":std::env::consts::ARCH}})
        } else {
            json!({"kind":"javascript","entry":name})
        };
        let code = if native {
            b"#!/bin/sh\ntouch EXECUTED\n".as_slice()
        } else {
            b"import {writeFileSync} from 'node:fs';writeFileSync('EXECUTED','PRIVATE_PAYLOAD');"
                .as_slice()
        };
        let mut files = vec![json!({"path":name,"executable":native})];
        if large {
            let bytes = vec![b'x'; 248 * 1024];
            fs::write(root.join(name), &bytes).unwrap();
            for index in 1..128 {
                let path = format!("asset-{index}");
                fs::write(root.join(&path), &bytes).unwrap();
                files.push(json!({"path":path,"executable":false}));
            }
        } else {
            fs::write(root.join(name), code).unwrap();
        }
        fs::write(root.join("soda-plugin.json"),json!({"schema_version":1,"id":"fixture","version":"1.0.0","name":"current","description":"inert package","execution":execution,"files":files}).to_string()).unwrap();
        success(self.run(&["plugin", "pack", "source", "--out", "input.sodaplugin"]));
    }
    fn config(&self, project: bool) -> PathBuf {
        if project {
            self.0.join("project/.soda/extensions.json")
        } else {
            self.0.join("state/extensions.json")
        }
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
    let value = serde_json::from_slice(&output.stdout).unwrap();
    for secret in ["PRIVATE_AMBIENT", "PRIVATE_PAYLOAD"] {
        assert!(!String::from_utf8_lossy(&output.stdout).contains(secret));
    }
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
    let value = serde_json::from_slice(&output.stderr).unwrap();
    for secret in ["PRIVATE_AMBIENT", "PRIVATE_PAYLOAD"] {
        assert!(!String::from_utf8_lossy(&output.stderr).contains(secret));
    }
    value
}
#[test]
fn actual_native_and_node_install_in_both_scopes_is_disabled_inert_and_listed_unverified() {
    for native in [false, true] {
        let temp = Temp::new();
        temp.pack(native, false);
        for project in [false, true] {
            let scope = if project {
                "--project-dir"
            } else {
                "--state-dir"
            };
            let dir = if project { "project" } else { "state" };
            let installed =
                success(temp.run(&["plugin", "install", "input.sodaplugin", scope, dir]));
            assert_eq!(installed["status"], "installed");
            assert_eq!(installed["effect"], "replaced");
            assert_eq!(installed["enabled"], false);
            assert_eq!(installed["artifact"]["state"], "complete");
            assert_eq!(installed["artifact"]["install_id"], installed["install_id"]);
            let raw: Value =
                serde_json::from_slice(&fs::read(temp.config(project)).unwrap()).unwrap();
            assert_eq!(raw["extensions"][0]["enabled"], false);
            assert_eq!(
                raw["extensions"][0]["package"]["digest"],
                installed["digest"]
            );
            let listed = success(temp.run(&["plugin", "list", scope, dir]));
            assert_eq!(listed["effect"], "none");
            assert_eq!(listed["packages"][0]["status"], "unverified");
            assert_eq!(listed["packages"][0]["enabled"], false);
            assert!(!temp.0.join("EXECUTED").exists());
            assert_eq!(fs::read_dir(temp.0.join("home")).unwrap().count(), 0);
        }
    }
}
#[test]
fn scopes_are_explicit_and_invalid_flags_or_readonly_listing_do_not_initialize() {
    let temp = Temp::new();
    let listed = success(temp.run(&["plugin", "list", "--state-dir", "missing"]));
    assert_eq!(listed["packages"], json!([]));
    assert!(!temp.0.join("missing").exists());
    success(temp.run(&["plugin", "list", "--project-dir", "project"]));
    assert!(!temp.0.join("project/.soda").exists());
    for args in [
        vec!["plugin", "list"],
        vec!["plugin", "install", "input"],
        vec![
            "plugin",
            "list",
            "--state-dir",
            "state",
            "--project-dir",
            "project",
        ],
        vec![
            "plugin",
            "list",
            "--state-dir",
            "state",
            "--state-dir",
            "state",
        ],
        vec![
            "plugin",
            "list",
            "--state-dir",
            "state",
            "--timeout-ms",
            "0",
        ],
        vec![
            "plugin",
            "list",
            "--state-dir",
            "state",
            "--timeout-ms",
            "+1",
        ],
        vec!["plugin", "list", "--state-dir", "state", "--unknown", "x"],
        vec!["plugin", "list", "unexpected", "--state-dir", "state"],
    ] {
        let value = failure(temp.run(&args), 2);
        assert_eq!(value["effect"], "none");
    }
    assert_eq!(fs::read_dir(temp.0.join("state")).unwrap().count(), 0);
}
#[test]
fn input_conflicts_and_invalid_current_config_preserve_data_and_report_no_artifact() {
    let temp = Temp::new();
    temp.pack(false, false);
    let original=br#"{"schema_version":1,"extensions":[{"id":"fixture","execution":{"kind":"native","program":"/manual"}}]}"#;
    fs::write(temp.config(false), original).unwrap();
    let value = failure(
        temp.run(&[
            "plugin",
            "install",
            "input.sodaplugin",
            "--state-dir",
            "state",
        ]),
        2,
    );
    assert_eq!(value["error"]["kind"], "Conflict");
    assert_eq!(value["artifact"]["state"], "not_created");
    assert_eq!(value["effect"], "none");
    assert_eq!(fs::read(temp.config(false)).unwrap(), original);
    assert!(!temp.0.join("state/packages").exists());
    fs::write(temp.config(false), b"invalid current config").unwrap();
    failure(
        temp.run(&[
            "plugin",
            "install",
            "input.sodaplugin",
            "--state-dir",
            "state",
        ]),
        2,
    );
    assert_eq!(
        fs::read(temp.config(false)).unwrap(),
        b"invalid current config"
    );
}
#[test]
fn update_keeps_old_files_and_list_distinguishes_header_missing_from_unverified_payload() {
    let temp = Temp::new();
    temp.pack(false, false);
    let first = success(temp.run(&[
        "plugin",
        "install",
        "input.sodaplugin",
        "--state-dir",
        "state",
    ]));
    let old = first["install_id"].as_str().unwrap();
    let second = success(temp.run(&[
        "plugin",
        "install",
        "input.sodaplugin",
        "--state-dir",
        "state",
    ]));
    let new = second["install_id"].as_str().unwrap();
    assert_ne!(old, new);
    assert_eq!(second["updated"], true);
    assert!(
        temp.0
            .join("state/packages")
            .join(old)
            .join("payload/entry.mjs")
            .exists()
    );
    let dir = temp.0.join("state/packages").join(new);
    fs::write(dir.join("payload/entry.mjs"), b"tampered").unwrap();
    let list = success(temp.run(&["plugin", "list", "--state-dir", "state"]));
    assert_eq!(list["packages"][0]["status"], "unverified");
    fs::remove_file(dir.join("package.header")).unwrap();
    let list = success(temp.run(&["plugin", "list", "--state-dir", "state"]));
    assert_eq!(list["packages"][0]["status"], "missing");
}
#[test]
fn lost_stdout_still_reports_published_registration_and_retained_artifact_on_stderr() {
    let temp = Temp::new();
    temp.pack(false, false);
    let mut child = temp
        .command(&[
            "plugin",
            "install",
            "input.sodaplugin",
            "--state-dir",
            "state",
        ])
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    drop(child.stdout.take());
    let value = failure(child.wait_with_output().unwrap(), 1);
    assert_eq!(value["error"]["name"], "OutputError");
    assert_eq!(value["effect"], "replaced");
    assert_eq!(value["artifact"]["state"], "complete");
    assert!(temp.config(false).exists());
}
struct OwnedChild(Option<Child>);
impl Drop for OwnedChild {
    fn drop(&mut self) {
        if let Some(child) = self.0.as_mut() {
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}
#[test]
fn actual_cli_management_changes_both_scopes_and_removes_only_the_current_registration() {
    for native in [false, true] {
        let temp = Temp::new();
        temp.pack(native, false);
        for project in [false, true] {
            let flag = if project {
                "--project-dir"
            } else {
                "--state-dir"
            };
            let dir = if project { "project" } else { "state" };
            let installed =
                success(temp.run(&["plugin", "install", "input.sodaplugin", flag, dir]));
            let enabled = success(temp.run(&["plugin", "enable", "fixture", flag, dir]));
            assert_eq!(enabled["status"], "enabled");
            assert_eq!(enabled["enabled"], true);
            assert_eq!(enabled["effect"], "replaced");
            assert_eq!(enabled["install_id"], installed["install_id"]);
            let unchanged = success(temp.run(&["plugin", "enable", "fixture", flag, dir]));
            assert_eq!(unchanged["changed"], false);
            assert_eq!(unchanged["effect"], "none");
            let disabled = success(temp.run(&["plugin", "disable", "fixture", flag, dir]));
            assert_eq!(disabled["status"], "disabled");
            assert_eq!(disabled["enabled"], false);
            let removed = success(temp.run(&["plugin", "remove", "fixture", flag, dir]));
            assert_eq!(removed["status"], "removed");
            assert!(removed["enabled"].is_null());
            let base = if project {
                temp.0.join("project/.soda")
            } else {
                temp.0.join("state")
            };
            let code = base
                .join("packages")
                .join(installed["install_id"].as_str().unwrap())
                .join("payload")
                .join(if native { "entry" } else { "entry.mjs" });
            assert!(code.exists());
            let listed = success(temp.run(&["plugin", "list", flag, dir]));
            assert_eq!(listed["packages"], json!([]));
            assert!(!temp.0.join("EXECUTED").exists());
        }
    }
}
#[test]
fn cli_disable_and_remove_broken_packages_keep_user_data_and_current_error_effects() {
    let temp = Temp::new();
    temp.pack(false, false);
    let installed = success(temp.run(&[
        "plugin",
        "install",
        "input.sodaplugin",
        "--state-dir",
        "state",
    ]));
    success(temp.run(&["plugin", "enable", "fixture", "--state-dir", "state"]));
    let folder = temp
        .0
        .join("state/packages")
        .join(installed["install_id"].as_str().unwrap());
    fs::remove_file(folder.join("package.header")).unwrap();
    fs::write(folder.join("payload/user-data"), b"KEEP").unwrap();
    let failed = temp.run(&["plugin", "enable", "fixture", "--state-dir", "state"]);
    assert!(!failed.status.success());
    let value: Value = serde_json::from_slice(&failed.stderr).unwrap();
    assert_eq!(value["effect"], "none");
    success(temp.run(&["plugin", "disable", "fixture", "--state-dir", "state"]));
    success(temp.run(&["plugin", "remove", "fixture", "--state-dir", "state"]));
    assert_eq!(fs::read(folder.join("payload/user-data")).unwrap(), b"KEEP");
    assert!(folder.join("payload/entry.mjs").exists());
    let value = failure(
        temp.run(&["plugin", "remove", "fixture", "--state-dir", "state"]),
        2,
    );
    assert_eq!(value["effect"], "none");
    assert_eq!(value["error"]["kind"], "EntryMissing");
}
#[test]
fn cli_management_rejects_invalid_ids_scopes_and_manual_entries_without_initialization() {
    let temp = Temp::new();
    for command in ["enable", "disable", "remove"] {
        for id in ["../escape", "UPPER", "", "a.b", "-id"] {
            let value = failure(
                temp.run(&["plugin", command, id, "--project-dir", "project"]),
                2,
            );
            assert_eq!(value["error"]["name"], "InputError");
        }
        failure(temp.run(&["plugin", command, "fixture"]), 2);
        failure(
            temp.run(&[
                "plugin",
                command,
                "fixture",
                "--state-dir",
                "state",
                "--project-dir",
                "project",
            ]),
            2,
        );
        failure(
            temp.run(&["plugin", command, "fixture", "--project-dir", "project"]),
            2,
        );
        assert!(!temp.0.join("project/.soda").exists());
    }
    let original=br#"{"schema_version":1,"extensions":[{"id":"fixture","execution":{"kind":"native","program":"/manual"}}]}"#;
    fs::write(temp.config(false), original).unwrap();
    for command in ["enable", "disable", "remove"] {
        let value = failure(
            temp.run(&["plugin", command, "fixture", "--state-dir", "state"]),
            2,
        );
        assert_eq!(value["error"]["kind"], "NotManaged");
        assert_eq!(fs::read(temp.config(false)).unwrap(), original);
    }
}
#[test]
fn management_output_failure_preserves_the_actual_disabled_registration_effect() {
    let temp = Temp::new();
    temp.pack(false, false);
    success(temp.run(&[
        "plugin",
        "install",
        "input.sodaplugin",
        "--state-dir",
        "state",
    ]));
    success(temp.run(&["plugin", "enable", "fixture", "--state-dir", "state"]));
    let mut child = temp
        .command(&["plugin", "disable", "fixture", "--state-dir", "state"])
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    drop(child.stdout.take());
    let failed = failure(child.wait_with_output().unwrap(), 1);
    assert_eq!(failed["error"]["name"], "OutputError");
    assert_eq!(failed["effect"], "replaced");
    let value: Value = serde_json::from_slice(&fs::read(temp.config(false)).unwrap()).unwrap();
    assert_eq!(value["extensions"][0]["enabled"], false);
}
#[test]
fn real_management_signals_and_deadline_settle_before_releasing_a_held_registration_lease() {
    use sodashitsu_persist::{
        file::ParentDir,
        lock::{LockLease, LockOptions},
        operation::{OperationPool, Outcome},
    };
    use std::path::Path;
    let temp = Temp::new();
    temp.pack(false, false);
    success(temp.run(&[
        "plugin",
        "install",
        "input.sodaplugin",
        "--state-dir",
        "state",
    ]));
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    let (ready, entered) = std::sync::mpsc::channel();
    let (leave, wait) = std::sync::mpsc::channel();
    let state = temp.0.join("state");
    struct Release(Option<std::sync::mpsc::Sender<()>>);
    impl Drop for Release {
        fn drop(&mut self) {
            if let Some(send) = self.0.take() {
                let _ = send.send(());
            }
        }
    }
    let release = Release(Some(leave));
    let operation = runtime.block_on(async {
        OperationPool::new()
            .start(Duration::from_secs(10), move |ctx| {
                let parent = ParentDir::open(ctx, &state)?;
                let lease = LockLease::acquire(
                    ctx,
                    &parent,
                    Path::new("extensions.json"),
                    LockOptions::default(),
                )?;
                ready.send(()).unwrap();
                wait.recv_timeout(Duration::from_secs(10)).unwrap();
                lease.release()
            })
            .unwrap()
    });
    entered.recv_timeout(Duration::from_secs(3)).unwrap();
    let timeout = failure(
        temp.run(&[
            "plugin",
            "enable",
            "fixture",
            "--state-dir",
            "state",
            "--timeout-ms",
            "1",
        ]),
        124,
    );
    assert_eq!(timeout["effect"], "none");
    for (signal, code) in [("-INT", 130), ("-TERM", 143)] {
        let mut child = OwnedChild(Some(
            temp.command(&["plugin", "enable", "fixture", "--state-dir", "state"])
                .stdout(Stdio::piped())
                .stderr(Stdio::piped())
                .spawn()
                .unwrap(),
        ));
        let pid = child.0.as_ref().unwrap().id();
        let deadline = Instant::now() + Duration::from_secs(3);
        loop {
            let caught = fs::read_to_string(format!("/proc/{pid}/status"))
                .ok()
                .and_then(|s| {
                    s.lines()
                        .find(|line| line.starts_with("SigCgt:"))
                        .and_then(|line| {
                            u64::from_str_radix(line.split_whitespace().nth(1)?, 16).ok()
                        })
                });
            if caught.is_some_and(|bits| bits & 0x4002 == 0x4002) {
                break;
            }
            assert!(Instant::now() < deadline, "signal handlers not installed");
            assert!(child.0.as_mut().unwrap().try_wait().unwrap().is_none());
            std::thread::sleep(Duration::from_millis(1));
        }
        assert!(
            Command::new("/bin/kill")
                .args([signal, &pid.to_string()])
                .status()
                .unwrap()
                .success()
        );
        let value = failure(child.0.take().unwrap().wait_with_output().unwrap(), code);
        assert_eq!(value["effect"], "none");
        assert!(temp.0.join("state/extensions.json.lock").exists());
    }
    let value: Value = serde_json::from_slice(&fs::read(temp.config(false)).unwrap()).unwrap();
    assert_eq!(value["extensions"][0]["enabled"], false);
    drop(release);
    match runtime.block_on(operation.wait()) {
        Outcome::Finished(Ok(())) => {}
        other => panic!("unexpected {other:?}"),
    };
    assert!(!temp.0.join("state/extensions.json.lock").exists());
}
#[test]
fn real_signals_during_accepted_install_and_deadline_preserve_placement_information() {
    let temp = Temp::new();
    temp.pack(false, true);
    let value = failure(
        temp.run(&[
            "plugin",
            "install",
            "input.sodaplugin",
            "--state-dir",
            "state",
            "--timeout-ms",
            "1",
        ]),
        124,
    );
    assert_eq!(value["effect"], "none");
    assert!(value["artifact"]["install_id"].as_str().is_some());
    for (signal, code) in [("-INT", 130), ("-TERM", 143)] {
        let root = temp.0.join(format!("signal-{code}"));
        fs::DirBuilder::new().mode(0o700).create(&root).unwrap();
        let root_arg = root.to_str().unwrap();
        let mut child = OwnedChild(Some(
            temp.command(&[
                "plugin",
                "install",
                "input.sodaplugin",
                "--state-dir",
                root_arg,
            ])
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap(),
        ));
        let deadline = Instant::now() + Duration::from_secs(10);
        loop {
            let started = fs::read_dir(root.join("packages"))
                .ok()
                .is_some_and(|entries| {
                    entries
                        .filter_map(|e| e.ok())
                        .any(|e| e.file_name().as_encoded_bytes().len() == 36)
                });
            if started {
                break;
            }
            assert!(
                Instant::now() < deadline,
                "install did not reach artifact creation"
            );
            assert!(
                child.0.as_mut().unwrap().try_wait().unwrap().is_none(),
                "install exited before signal"
            );
            std::thread::sleep(Duration::from_millis(1));
        }
        assert!(
            Command::new("/bin/kill")
                .args([signal, &child.0.as_ref().unwrap().id().to_string()])
                .status()
                .unwrap()
                .success()
        );
        let output = child.0.take().unwrap().wait_with_output().unwrap();
        let value = failure(output, code);
        assert_eq!(value["effect"], "none");
        assert!(matches!(
            value["artifact"]["state"].as_str(),
            Some("unknown" | "retained" | "complete")
        ));
        assert!(!root.join("extensions.json").exists());
    }
}
