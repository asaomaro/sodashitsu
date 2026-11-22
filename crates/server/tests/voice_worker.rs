#![cfg(all(target_os = "linux", feature = "runtime"))]

use sodashitsu_server::runtime::voice::{Profile, Worker};
use std::{
    env,
    path::{Path, PathBuf},
};

#[tokio::test]
#[ignore = "requires a configured local VOICEVOX CORE installation"]
async fn synthesizes_twice_on_the_same_real_python_worker() {
    let install = PathBuf::from(env::var_os("SODA_TEST_VOICE_HOME").unwrap());
    let python = env::var_os("SODA_TEST_VOICE_PYTHON")
        .map_or_else(|| "/usr/bin/python3".into(), PathBuf::from);
    let data = tempfile::tempdir().unwrap();
    let mut worker = Worker::start(&Profile {
        python,
        python_path: Some(install.join("python")),
        assets_dir: Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/voice-core"),
        runtime_dir: install.join("runtime"),
        data_dir: data.path().into(),
        version: "0.17.1".into(),
    })
    .await
    .unwrap();
    let pid = worker.pid();
    let greeting = worker.synthesize(8, "こんにちは。").await.unwrap();
    let next = worker.synthesize(8, "別の文章です。").await.unwrap();
    assert_eq!(worker.pid(), pid);
    assert_ne!(greeting, next);
    for wav in [greeting, next] {
        assert_eq!(&wav[..4], b"RIFF");
        assert_eq!(&wav[8..12], b"WAVE");
        assert!(wav.len() > 8192);
        assert!(wav[512..].iter().any(|&byte| byte != 0));
    }
    worker.shutdown().await.unwrap();
    assert!(!Path::new(&format!("/proc/{pid}")).exists());
}

#[test]
fn voice_cli_keeps_its_reaper_until_a_stopped_inference_process_can_exit() {
    use nix::{
        sys::{
            ptrace,
            signal::{Signal, kill},
            wait::{WaitPidFlag, WaitStatus, waitpid},
        },
        unistd::Pid,
    };
    use std::{
        fs,
        process::{Command, Stdio},
        thread::sleep,
        time::{Duration, Instant},
    };

    let temporary = tempfile::tempdir().unwrap();
    let root = temporary.path();
    fs::write(
        root.join("resident.py"),
        include_bytes!("fixtures/voice_worker.py"),
    )
    .unwrap();
    fs::write(root.join("mode"), "in-flight").unwrap();
    let binary =
        env::var_os("SODA_TEST_VOICE_BINARY").unwrap_or_else(|| env!("CARGO_BIN_EXE_soda").into());
    let mut cli = Command::new(binary)
        .args(["voice", "synthesize", "--python", "/usr/bin/python3"])
        .arg("--assets-dir")
        .arg(root)
        .arg("--runtime-dir")
        .arg(root)
        .arg("--data-dir")
        .arg(root)
        .args([
            "--core-version",
            "0.17.1",
            "--speaker",
            "8",
            "--text",
            "wait",
            "--output",
            "-",
        ])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let deadline = Instant::now() + Duration::from_secs(6);
    while !root.join("requested").exists() {
        assert!(
            Instant::now() < deadline,
            "CLI did not start a synthesis request"
        );
        sleep(Duration::from_millis(10));
    }
    let pids = fs::read_to_string(root.join("pids")).unwrap();
    let mut pids = pids.split_whitespace();
    let parent: i32 = pids.next().unwrap().parse().unwrap();
    let inference = Pid::from_raw(pids.next().unwrap().parse().unwrap());
    ptrace::seize(inference, ptrace::Options::PTRACE_O_TRACEEXIT).unwrap();
    kill(Pid::from_raw(cli.id() as i32), Signal::SIGTERM).unwrap();
    let deadline = Instant::now() + Duration::from_secs(5);
    let event = loop {
        let event = waitpid(inference, Some(WaitPidFlag::__WALL | WaitPidFlag::WNOHANG)).unwrap();
        if event != WaitStatus::StillAlive {
            break event;
        }
        assert!(
            Instant::now() < deadline,
            "inference did not reach exit tracing stop"
        );
        sleep(Duration::from_millis(10));
    };
    let owned_exit =
        event == WaitStatus::PtraceEvent(inference, Signal::SIGTRAP, nix::libc::PTRACE_EVENT_EXIT);
    // Outlast both the shared worker's three-second reap deadline and the
    // original CLI's one-second runtime shutdown delay.
    sleep(Duration::from_millis(4500));
    let owner_retained = cli.try_wait().unwrap().is_none();
    let parent_retained = Path::new(&format!("/proc/{parent}")).exists();
    ptrace::cont(inference, None).unwrap();
    let status = waitpid(inference, Some(WaitPidFlag::__WALL)).unwrap();
    let output = cli.wait_with_output().unwrap();
    assert!(owned_exit);
    assert_eq!(
        status,
        WaitStatus::Signaled(inference, Signal::SIGKILL, false)
    );
    assert!(
        owner_retained && parent_retained,
        "CLI dropped the reaper before the inference child exited"
    );
    assert!(!Path::new(&format!("/proc/{parent}")).exists());
    assert_eq!(output.status.code(), Some(1));
    assert!(output.stdout.is_empty());
    assert!(
        String::from_utf8(output.stderr)
            .unwrap()
            .contains("cleanup did not finish")
    );
}
