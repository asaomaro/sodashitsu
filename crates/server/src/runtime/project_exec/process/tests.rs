use super::*;
use crate::runtime::project_exec::tests::{TestDir, wait_for_file};
use sodashitsu_persist::{
    file::{DirectoryPolicy, ParentDir},
    operation::OperationPool,
};
use sodashitsu_tasks::{Error as WireError, machine_operator::project_exec::COMMAND_BYTES};
use std::{fs, path::PathBuf};
use tokio::sync::oneshot;

async fn run_in(
    dir: &Path,
    script: &str,
    shell: Option<PathBuf>,
    timeout: Duration,
) -> Result<Completion, Failure> {
    let script = Script::new(script.into()).unwrap();
    let root = dir.to_owned();
    let (send, receive) = oneshot::channel();
    let operation = OperationPool::new()
        .start(timeout, move |context| {
            let cwd = ParentDir::open_with_policy(context, &root, DirectoryPolicy::project())?;
            let spawn = |command: &mut Command| cwd.spawn_in(context, command);
            let result = match shell {
                Some(shell) => run_shell(
                    context,
                    &script,
                    OsStr::new("/usr/bin:/bin"),
                    &root,
                    &shell,
                    spawn,
                ),
                None => run(context, &script, OsStr::new("/usr/bin:/bin"), &root, spawn),
            };
            let _ = send.send(result);
            Ok(())
        })
        .unwrap();
    let settled = operation.cancellation();
    operation.wait().await;
    settled.settled().await;
    receive.await.unwrap()
}

#[test]
fn rejects_empty_nul_and_oversized_scripts() {
    for script in [" \n", "echo\0secret"] {
        assert_eq!(Script::new(script.into()).err(), Some(WireError::Invalid));
    }
    let oversized = "犬".repeat(COMMAND_BYTES / 3 + 1).into_boxed_str();
    assert_eq!(Script::new(oversized).err(), Some(WireError::Limit));
    assert!(Script::new("x".repeat(COMMAND_BYTES).into_boxed_str()).is_ok());
}

#[tokio::test]
async fn shell_receives_only_configured_environment_and_eof() {
    const FIXTURE_MARKER: &str = "SODA_TEST_PROJECT_EXEC_ENV";
    if std::env::var_os(FIXTURE_MARKER).is_none() {
        let output = Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "runtime::project_exec::process::tests::shell_receives_only_configured_environment_and_eof", "--nocapture"])
            .env(FIXTURE_MARKER, "1")
            .env("SODA_SESSION", "synthetic-operator-credential")
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "{} {}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
        assert!(String::from_utf8_lossy(&output.stdout).contains("1 passed"));
        return;
    }
    assert_eq!(
        std::env::var("SODA_SESSION").as_deref(),
        Ok("synthetic-operator-credential")
    );
    let dir = TestDir::new();
    let result = run_in(
        &dir.0,
        r#"
        if IFS= read -r line; then exit 93; fi
        if [ "${SODA_SESSION+x}${SODA_TEST_PROJECT_EXEC_ENV+x}" ]; then exit 94; fi
        printf '%s\n%s\n%s\n%s\n' "$PATH" "$HOME" "$LC_ALL" "$PWD"
        printf 'stderr' >&2
        exit 17
    "#,
        None,
        Duration::from_secs(3),
    )
    .await
    .unwrap();
    let root = fs::canonicalize(&dir.0).unwrap();
    assert_eq!(result.termination, Termination::Exited(17));
    assert_eq!(
        result.stdout.text,
        format!(
            "/usr/bin:/bin\n{}\nC.UTF-8\n{}\n",
            dir.0.display(),
            root.display()
        )
    );
    assert_eq!(result.stderr.text, "stderr");
    assert!(!result.stdout.truncated && !result.stderr.truncated);
}

#[tokio::test]
async fn shell_drains_both_streams_beyond_limits_and_normalizes_bytes() {
    let dir = TestDir::new();
    let result = run_in(
        &dir.0,
        r#"
        printf '\377out'; printf '\376err' >&2
        /usr/bin/head -c 131072 /dev/zero &
        /usr/bin/head -c 130000 /dev/zero >&2 &
        wait
    "#,
        None,
        Duration::from_secs(3),
    )
    .await
    .unwrap();
    assert_eq!(result.termination, Termination::Exited(0));
    assert!(result.stdout.truncated && result.stderr.truncated);
    assert_eq!(
        result.stdout.text,
        format!("\u{fffd}out{}", "\0".repeat(OUTPUT_LIMIT - 4))
    );
    assert_eq!(
        result.stderr.text,
        format!("\u{fffd}err{}", "\0".repeat(OUTPUT_LIMIT - 4))
    );
}

#[tokio::test]
async fn shell_distinguishes_signal_from_launch_error_and_reaps_child() {
    let dir = TestDir::new();
    let result = run_in(
        &dir.0,
        "printf '%s' \"$$\"; kill -TERM \"$$\"",
        None,
        Duration::from_secs(3),
    )
    .await
    .unwrap();
    assert_eq!(
        result.termination,
        Termination::Signalled(nix::libc::SIGTERM)
    );
    let pid = result.stdout.text.parse().unwrap();
    let gone = nix::sys::signal::kill(nix::unistd::Pid::from_raw(pid), None);
    assert_eq!(gone, Err(Errno::ESRCH));
    let error = run_in(
        &dir.0,
        "exit 17",
        Some(dir.0.join("absent-shell")),
        Duration::from_secs(3),
    )
    .await
    .unwrap_err();
    assert!(matches!(
        error,
        Failure::Start(Error {
            kind: Kind::Io(ErrorKind::NotFound),
            ..
        })
    ));
}

#[tokio::test]
async fn shell_exit_with_detached_pipe_holder_can_time_out_with_partial_output() {
    let dir = TestDir::new();
    let result = run_in(
        &dir.0,
        r#"
        /usr/bin/setsid /bin/sh -c '/usr/bin/touch ready; /bin/sleep 1; /usr/bin/touch done' &
        while [ ! -f ready ]; do /bin/sleep .01; done
        printf '%s' "$$"
        printf 'partial-error' >&2
        exit 17
    "#,
        None,
        Duration::from_millis(400),
    )
    .await
    .unwrap();
    assert_eq!(result.termination, Termination::TimedOut);
    assert_eq!(result.stderr.text, "partial-error");
    let pid = result.stdout.text.parse().unwrap();
    let gone = nix::sys::signal::kill(nix::unistd::Pid::from_raw(pid), None);
    assert_eq!(gone, Err(Errno::ESRCH));
    wait_for_file(&dir.0.join("done")).await;
}
