#![cfg(feature = "runtime")]
use std::process::Command;

#[test]
fn invalid_flags_and_nonloopback_listeners_fail_before_creating_state() {
    let directory = std::env::temp_dir().join(format!(
        "soda-arg-reject-{}",
        sodashitsu_domain::new_id().unwrap()
    ));
    let path = directory.to_str().unwrap();
    for args in [
        vec![],
        vec!["serve"],
        vec!["bridge", "--state-dir", path],
        vec!["bridge", "extra"],
        vec!["token", "reset"],
        vec!["serve", "--state-dir", "relative"],
        vec!["serve", "--state-dir", path, "--state-dir", path],
        vec!["serve", "--state-dir", path, "--listen", "0.0.0.0:0"],
        vec!["serve", "--state-dir", path, "--listen", "[::]:0"],
        vec!["serve", "--state-dir", path, "--listen", "localhost:0"],
        vec!["serve", "--state-dir", path, "--listen", "127.0.0.1:65536"],
        vec![
            "serve",
            "--state-dir",
            path,
            "--listen",
            "127.0.0.1:0",
            "--listen",
            "127.0.0.1:0",
        ],
        vec![
            "token",
            "reset",
            "--state-dir",
            path,
            "--listen",
            "127.0.0.1:0",
        ],
        vec![
            "serve",
            "--state-dir",
            path,
            "--tls-cert",
            "/tmp/absent-cert",
        ],
        vec!["serve", "--state-dir", path, "--tls-key", "/tmp/absent-key"],
        vec!["serve", "--state-dir", path, "--tls-host", "localhost"],
        vec![
            "token",
            "reset",
            "--state-dir",
            path,
            "--tls-host",
            "localhost",
        ],
        vec![
            "serve",
            "--state-dir",
            path,
            "--tls-cert",
            "relative",
            "--tls-key",
            "/tmp/key",
            "--tls-host",
            "localhost",
        ],
        vec!["serve", "--state-dir", path, "--DO_NOT_ECHO_ME", "secret"],
    ] {
        let output = Command::new(env!("CARGO_BIN_EXE_soda"))
            .args(args)
            .output()
            .unwrap();
        assert_eq!(output.status.code(), Some(2));
        assert!(output.stdout.is_empty());
        let error: serde_json::Value = serde_json::from_slice(&output.stderr).unwrap();
        assert_eq!(error["error"]["code"], "invalid_arguments");
        assert!(!String::from_utf8_lossy(&output.stderr).contains("DO_NOT_ECHO_ME"));
        assert!(!directory.exists());
    }
}
