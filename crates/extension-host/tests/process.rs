#![cfg(all(target_os = "linux", feature = "test-support"))]
use serde_json::Value;
use sodashitsu_extension_host::{
    lines::LineItem,
    process::{
        self, Cause, INPUT_BYTES, INPUT_LINES, LaunchSpec, OUTPUT_BYTES, Process, STDERR_BYTES,
        SendError,
    },
};
use std::{
    collections::BTreeMap,
    ffi::OsString,
    fs,
    path::PathBuf,
    sync::atomic::{AtomicUsize, Ordering},
    time::Duration,
};
use tokio::time::{Instant, sleep, timeout};
static NEXT: AtomicUsize = AtomicUsize::new(0);
struct Temp(PathBuf);
impl Temp {
    fn new() -> Self {
        let p = std::env::temp_dir().join(format!(
            "soda-process-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&p).unwrap();
        Self(p)
    }
}
impl Drop for Temp {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}
fn spec(t: &Temp, mode: &str) -> LaunchSpec {
    LaunchSpec {
        program: env!("CARGO_BIN_EXE_soda-extension-fixture").into(),
        args: vec![mode.into()],
        cwd: t.0.clone(),
        env: BTreeMap::new(),
    }
}
async fn item(
    rx: &mut tokio::sync::mpsc::Receiver<process::OutputPacket>,
) -> process::OutputPacket {
    timeout(Duration::from_secs(3), rx.recv())
        .await
        .unwrap()
        .unwrap()
}
async fn ready(p: &mut Process) -> tokio::sync::mpsc::Receiver<process::OutputPacket> {
    let mut rx = p.take_stdout().unwrap();
    assert!(matches!(item(&mut rx).await.item(), LineItem::Line { .. }));
    rx
}
fn running(pid: u32) -> bool {
    let Ok(text) = fs::read_to_string(format!("/proc/{pid}/stat")) else {
        return false;
    };
    let state = text.rsplit_once(") ").unwrap().1.as_bytes()[0];
    !matches!(state, b'Z' | b'X')
}
async fn stopped(pid: u32) {
    let deadline = Instant::now() + Duration::from_secs(1);
    while running(pid) {
        assert!(Instant::now() < deadline, "child still running: {pid}");
        sleep(Duration::from_millis(10)).await;
    }
}
async fn wait(p: &Process) -> process::ExitReport {
    timeout(Duration::from_secs(4), p.wait()).await.unwrap()
}
fn node() -> PathBuf {
    if let Some(p) = std::env::var_os("SODA_TEST_NODE") {
        return fs::canonicalize(p).expect("SODA_TEST_NODE must exist");
    }
    for dir in std::env::split_paths(&std::env::var_os("PATH").unwrap_or_default()) {
        let p = dir.join("node");
        if p.is_file() {
            return fs::canonicalize(p).unwrap();
        }
    }
    panic!("Node is required for process conformance tests; set SODA_TEST_NODE");
}
#[tokio::test]
async fn native_and_node_echo_share_the_transport() {
    let t = Temp::new();
    let cases = [
        spec(&t, "echo"),
        LaunchSpec {
            program: node(),
            args: vec![
                PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                    .join("../../fixtures/process/echo.mjs")
                    .into_os_string(),
            ],
            cwd: t.0.clone(),
            env: BTreeMap::new(),
        },
    ];
    for s in cases {
        let mut p = process::spawn(s).await.unwrap();
        let mut out = ready(&mut p).await;
        let mut err = p.take_stderr().unwrap();
        let mut diagnostic = Vec::new();
        while !diagnostic.ends_with(b"\n") {
            let packet = timeout(Duration::from_secs(2), err.recv())
                .await
                .unwrap()
                .unwrap();
            diagnostic.extend_from_slice(packet.bytes());
            assert!(diagnostic.len() <= 4096);
        }
        assert!(diagnostic.ends_with(b"diagnostic\n"));
        let data = "{\"hello\":\"操舵室😀\"}";
        p.try_send_line(data).unwrap();
        let line = item(&mut out).await;
        assert!(matches!(line.item(),LineItem::Line{text,..}if text==data));
        drop(line);
        p.close_stdin();
        assert_eq!(p.try_send_line("x"), Err(SendError::Closed));
        let report = wait(&p).await;
        assert_eq!(report.cause, Cause::Exited);
        assert_eq!(report.code, Some(0));
        assert!(report.leader_reaped && report.io_drained && !report.timed_out);
        assert_eq!(p.stop().await, report);
    }
}
#[tokio::test]
async fn partial_utf8_invalid_line_and_partial_eof_are_preserved() {
    let t = Temp::new();
    let mut p = process::spawn(spec(&t, "partial")).await.unwrap();
    let mut out = ready(&mut p).await;
    assert!(matches!(item(&mut out).await.item(),LineItem::Line{text,..}if text=="操"));
    assert!(matches!(
        item(&mut out).await.item(),
        LineItem::BadUtf8 { bytes: 1 }
    ));
    let report = wait(&p).await;
    assert_eq!(report.code, Some(0));
    assert!(out.recv().await.is_none());
}
#[tokio::test]
async fn unread_stdin_is_bounded_including_inflight_and_stop_works() {
    let t = Temp::new();
    let mut p = process::spawn(spec(&t, "idle")).await.unwrap();
    let _out = ready(&mut p).await;
    p.try_send_line(&"x".repeat(INPUT_BYTES - 1)).unwrap();
    sleep(Duration::from_millis(30)).await;
    assert_eq!(p.buffers().input_bytes, INPUT_BYTES);
    assert_eq!(p.try_send_line("x"), Err(SendError::Full));
    let report = timeout(Duration::from_millis(3500), p.stop())
        .await
        .unwrap();
    assert!(report.leader_reaped && !report.timed_out);
    assert_eq!(p.buffers().input_bytes, 0);
    let mut p = process::spawn(spec(&t, "idle")).await.unwrap();
    let _out = ready(&mut p).await;
    for _ in 0..INPUT_LINES {
        p.try_send_line("").unwrap();
    }
    assert_eq!(p.try_send_line(""), Err(SendError::Full));
    assert!(p.stop().await.leader_reaped);
}
#[tokio::test]
async fn unread_stdout_and_stderr_are_bounded_and_cancellable() {
    let t = Temp::new();
    for mode in ["flood-stdout", "flood-stderr"] {
        let mut p = process::spawn(spec(&t, mode)).await.unwrap();
        let _out = ready(&mut p).await;
        sleep(Duration::from_millis(80)).await;
        let usage = p.buffers();
        assert!(usage.stdout_bytes <= OUTPUT_BYTES && usage.stderr_bytes <= STDERR_BYTES);
        assert!(if mode == "flood-stdout" {
            usage.stdout_bytes > 0
        } else {
            usage.stderr_bytes > 0
        });
        let result = timeout(Duration::from_millis(3500), p.stop())
            .await
            .unwrap();
        assert!(result.leader_reaped && !result.timed_out);
    }
}
#[tokio::test]
async fn ignored_term_and_descendants_are_killed() {
    let t = Temp::new();
    let mut p = process::spawn(spec(&t, "descendants")).await.unwrap();
    let mut out = ready(&mut p).await;
    let packet = item(&mut out).await;
    let LineItem::Line { text, .. } = packet.item() else {
        panic!("expected child id")
    };
    let v: Value = serde_json::from_str(text).unwrap();
    let grandchild = v["grandchildPid"].as_u64().unwrap() as u32;
    drop(packet);
    assert!(running(grandchild));
    let leader = p.id();
    let report = p.stop().await;
    assert_eq!(report.signal, Some(9));
    assert!(report.leader_reaped && !report.group_signal_error);
    stopped(leader).await;
    stopped(grandchild).await;
    assert_eq!(p.stop().await, report);
}
#[tokio::test]
async fn natural_exit_sweeps_descendants() {
    let t = Temp::new();
    let mut p = process::spawn(spec(&t, "orphan")).await.unwrap();
    let mut out = ready(&mut p).await;
    let packet = item(&mut out).await;
    let LineItem::Line { text, .. } = packet.item() else {
        panic!()
    };
    let id = serde_json::from_str::<Value>(text).unwrap()["grandchildPid"]
        .as_u64()
        .unwrap() as u32;
    drop(packet);
    let report = wait(&p).await;
    assert_eq!(report.cause, Cause::Exited);
    assert_eq!(report.code, Some(7));
    assert!(report.leader_reaped);
    stopped(id).await;
}
#[tokio::test]
async fn handle_drop_cleans_up_and_completion_survives() {
    let t = Temp::new();
    let mut p = process::spawn(spec(&t, "ignore")).await.unwrap();
    let _out = ready(&mut p).await;
    let pid = p.id();
    let done = p.completion();
    drop(p);
    let report = timeout(Duration::from_secs(4), done.wait()).await.unwrap();
    assert!(report.leader_reaped);
    stopped(pid).await;
}
#[tokio::test]
async fn closed_child_stdin_reports_io_failure() {
    let t = Temp::new();
    let mut p = process::spawn(spec(&t, "close-stdin")).await.unwrap();
    let _out = ready(&mut p).await;
    sleep(Duration::from_millis(30)).await;
    p.try_send_line("{}").unwrap();
    let report = wait(&p).await;
    assert_eq!(report.cause, Cause::InputIo);
    assert!(report.leader_reaped);
}
#[tokio::test]
async fn spawn_failures_do_not_become_successful_processes() {
    let t = Temp::new();
    let mut s = spec(&t, "echo");
    s.program = "relative-executable".into();
    assert!(matches!(
        process::spawn(s).await,
        Err(process::StartError::InvalidSpec)
    ));
    let mut s = spec(&t, "echo");
    s.program = t.0.join("missing");
    assert!(matches!(
        process::spawn(s).await,
        Err(process::StartError::Io(_))
    ));
    let mut s = spec(&t, "echo");
    s.args = vec![OsString::from("bad\0argument")];
    assert!(matches!(
        process::spawn(s).await,
        Err(process::StartError::Io(_))
    ));
}

#[tokio::test]
async fn eof_drains_already_accepted_lines_and_packets_hold_their_budget() {
    let t = Temp::new();
    let mut p = process::spawn(spec(&t, "echo")).await.unwrap();
    let mut out = ready(&mut p).await;
    let text = "{\"packet\":true}";
    p.try_send_line(text).unwrap();
    let packet = item(&mut out).await;
    assert_eq!(p.buffers().stdout_bytes, text.len());
    drop(packet);
    assert_eq!(p.buffers().stdout_bytes, 0);
    for _ in 0..20 {
        p.try_send_line("{}").unwrap();
    }
    p.close_stdin();
    for _ in 0..20 {
        assert!(matches!(item(&mut out).await.item(),LineItem::Line{text,..} if text=="{}"));
    }
    let report = wait(&p).await;
    assert_eq!(report.code, Some(0));
    assert!(report.leader_reaped && report.io_drained);
}

#[tokio::test]
async fn dropping_a_receiver_cancels_even_an_idle_child() {
    let t = Temp::new();
    let mut p = process::spawn(spec(&t, "idle")).await.unwrap();
    let out = ready(&mut p).await;
    drop(out);
    let report = wait(&p).await;
    assert_eq!(report.cause, Cause::ConsumerClosed);
    assert!(report.leader_reaped);
}

#[test]
fn runtime_shutdown_guard_stops_the_owned_group() {
    let t = Temp::new();
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    let (p, _out, grandchild) = runtime.block_on(async {
        let mut p = process::spawn(spec(&t, "descendants")).await.unwrap();
        let mut out = ready(&mut p).await;
        let packet = item(&mut out).await;
        let LineItem::Line { text, .. } = packet.item() else {
            panic!()
        };
        let pid = serde_json::from_str::<Value>(text).unwrap()["grandchildPid"]
            .as_u64()
            .unwrap() as u32;
        drop(packet);
        (p, out, pid)
    });
    let leader = p.id();
    drop(runtime);
    let end = std::time::Instant::now() + Duration::from_secs(1);
    while running(leader) || running(grandchild) {
        assert!(
            std::time::Instant::now() < end,
            "runtime drop left running children"
        );
        std::thread::sleep(Duration::from_millis(10));
    }
    drop(p);
}

#[tokio::test]
async fn held_packets_do_not_hide_receiver_closure_from_permit_waiters() {
    let t = Temp::new();
    for mode in ["flood-stdout", "flood-stderr"] {
        let mut p = process::spawn(spec(&t, mode)).await.unwrap();
        let mut out = Some(ready(&mut p).await);
        let mut held_out = Vec::new();
        let mut held_err = Vec::new();
        if mode == "flood-stdout" {
            for _ in 0..8 {
                held_out.push(item(out.as_mut().unwrap()).await);
            }
            assert_eq!(p.buffers().stdout_bytes, OUTPUT_BYTES);
            sleep(Duration::from_millis(50)).await;
            drop(out.take());
        } else {
            let mut err = p.take_stderr().unwrap();
            let mut held = 0;
            while let Ok(Some(packet)) = timeout(Duration::from_millis(100), err.recv()).await {
                held += packet.bytes().len();
                held_err.push(packet);
            }
            assert!(held > STDERR_BYTES - 4096);
            drop(err);
        }
        let report = wait(&p).await;
        assert_eq!(report.cause, Cause::ConsumerClosed);
        assert!(report.leader_reaped && !report.timed_out);
        drop(held_out);
        drop(held_err);
    }
}
