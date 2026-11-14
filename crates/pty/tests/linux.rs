#![cfg(all(target_os = "linux", feature = "process"))]
mod common;
use common::*;
use serde_json::{Value, json};
use sodashitsu_pty::{Cause, ControlError, Geometry, InputError, Limits, Pty};
use std::{
    ffi::OsString,
    os::unix::ffi::OsStringExt,
    path::PathBuf,
    sync::atomic::{AtomicU64, Ordering},
    time::Duration,
};
use tokio::time::{sleep, timeout};
static SERIAL: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());
static NEXT: AtomicU64 = AtomicU64::new(0);
fn directory() -> PathBuf {
    let p = std::env::temp_dir().join(format!(
        "soda-pty-{}-{} space",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    std::fs::create_dir(&p).unwrap();
    p
}
fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

#[tokio::test]
async fn tty_controlling_session_argv_cwd_env_and_raw_bytes_are_exact() {
    let _serial = SERIAL.lock().await;
    let cwd = directory();
    let args = [
        OsString::from("a b;$(literal)\\\""),
        OsString::from_vec(vec![0xff, b'A']),
    ];
    let mut s = spec(&source(), "metadata", &cwd, &args);
    s.env
        .insert("ODD".into(), OsString::from_vec(vec![0xfe, b'B']));
    let expected_env = s
        .env
        .iter()
        .map(|(k, v)| {
            (
                k.to_str().unwrap().to_string(),
                Value::String(hex(v.as_encoded_bytes())),
            )
        })
        .collect::<serde_json::Map<_, _>>();
    let mut pty = Pty::spawn(s, limits()).unwrap();
    let observed: Value = serde_json::from_slice(&line(&mut pty).await).unwrap();
    assert_eq!(observed["tty"], json!([true, true, true]));
    for key in ["pid", "sid", "pgid", "foreground"] {
        assert_eq!(observed[key], json!(pty.pid()), "{key}");
    }
    assert_eq!(observed["size"], json!([3, 12, 108, 51]));
    assert_eq!(observed["cwd"], json!(cwd.to_str().unwrap()));
    assert_eq!(
        observed["argvHex"],
        json!(
            args.iter()
                .map(|a| hex(a.as_encoded_bytes()))
                .collect::<Vec<_>>()
        )
    );
    assert_eq!(observed["envHex"], Value::Object(expected_env));
    assert!(
        observed["ignored"]
            .as_object()
            .unwrap()
            .values()
            .all(|v| v == false)
    );
    assert_eq!(observed["blocked"], json!([]));
    for (fd, target) in observed["fds"].as_object().unwrap() {
        if fd.parse::<u32>().unwrap() > 2 {
            assert!(
                !target.as_str().unwrap().starts_with("/dev/pts"),
                "PTY FD inherited: {fd}/{target}"
            );
        }
    }
    pty.try_write(b"\xff\0AB").unwrap();
    let (raw, report) = finish(&mut pty, 8192).await;
    assert_eq!(raw, b"ECHO\xff\0AB");
    assert_eq!(report.code, Some(23));
    assert!(
        report.leader_reaped
            && report.io_drained
            && !report.timed_out
            && !report.group_signal_error
    );
}

#[tokio::test]
async fn resize_changes_kernel_pixels_and_delivers_winch_but_invalid_resize_is_inert() {
    let _serial = SERIAL.lock().await;
    let mut pty = Pty::spawn(spec(&source(), "resize", &directory(), &[]), limits()).unwrap();
    assert_eq!(line(&mut pty).await, b"READY\n");
    let before = pty.geometry().unwrap();
    assert!(matches!(
        pty.resize(Geometry { rows: 0, ..before }),
        Err(ControlError::InvalidGeometry)
    ));
    assert_eq!(pty.geometry().unwrap(), before);
    assert!(
        timeout(Duration::from_millis(30), pty.read())
            .await
            .is_err()
    );
    let next = Geometry {
        cols: 17,
        rows: 5,
        pixel_width: 153,
        pixel_height: 85,
    };
    pty.resize(next).unwrap();
    assert_eq!(pty.geometry().unwrap(), next);
    assert_eq!(
        serde_json::from_slice::<Value>(&line(&mut pty).await).unwrap(),
        json!([5, 17, 153, 85])
    );
    pty.try_write(b"Q").unwrap();
    let (_, report) = finish(&mut pty, 1024).await;
    assert_eq!(report.code, Some(0));
}

#[tokio::test]
async fn paused_saturated_output_backpressures_the_child_and_resumes_without_loss() {
    let _serial = SERIAL.lock().await;
    let dir = directory();
    let marker = dir.join("complete");
    let mut pty = Pty::spawn(
        spec(&source(), "bulk", &dir, &[marker.clone().into_os_string()]),
        limits(),
    )
    .unwrap();
    assert_eq!(line(&mut pty).await, b"READY\n");
    pty.pause();
    pty.try_write(b"G").unwrap();
    sleep(Duration::from_millis(40)).await;
    assert_eq!(pty.pending_write_bytes(), 0);
    assert!(
        !marker.exists(),
        "child must be backpressured before completing bulk output"
    );
    assert!(
        timeout(Duration::from_millis(20), pty.read())
            .await
            .is_err()
    );
    pty.resume();
    let (raw, report) = finish(&mut pty, 300_000).await;
    let expected = (0..2048)
        .flat_map(|i| format!("{i:06}:{}\n", "x".repeat(120)).into_bytes())
        .collect::<Vec<_>>();
    assert_eq!(raw, expected);
    assert!(marker.exists());
    assert_eq!(report.code, Some(0));
    assert!(report.io_drained && !report.timed_out);
}

#[tokio::test]
async fn nonreading_child_input_is_bounded_and_stop_releases_pending_packets() {
    let _serial = SERIAL.lock().await;
    let l = Limits {
        chunk_bytes: 16384,
        input_chunks: 2,
        ..limits()
    };
    let mut pty = Pty::spawn(spec(&source(), "nonreading", &directory(), &[]), l).unwrap();
    assert_eq!(line(&mut pty).await, b"READY\n");
    let payload = vec![0x61; l.chunk_bytes];
    let mut full = false;
    for _ in 0..100 {
        match pty.try_write(&payload) {
            Ok(()) => (),
            Err(InputError::Full) => full = true,
            e => panic!("{e:?}"),
        }
        assert!(pty.pending_write_bytes() <= (l.input_chunks + 1) * l.chunk_bytes);
        assert!(pty.pending_write_chunks() <= l.input_chunks + 1);
        tokio::task::yield_now().await;
    }
    sleep(Duration::from_millis(30)).await;
    assert!(full && pty.pending_write_bytes() > 0);
    pty.stop();
    let (_, report) = finish(&mut pty, 8192).await;
    assert!(report.leader_reaped && !report.timed_out && !report.group_signal_error);
    assert_eq!(pty.pending_write_bytes(), 0);
    assert_eq!(pty.pending_write_chunks(), 0);
}

#[tokio::test]
async fn term_ignored_leader_and_normal_group_descendant_are_stopped() {
    let _serial = SERIAL.lock().await;
    let mut pty = Pty::spawn(spec(&source(), "descendant", &directory(), &[]), limits()).unwrap();
    let observed: Value = serde_json::from_slice(&line(&mut pty).await).unwrap();
    let child = observed["child"].as_u64().unwrap();
    assert_eq!(observed["leader"], json!(pty.pid()));
    assert_eq!(observed["group"], json!(pty.pid()));
    pty.stop();
    let (_, report) = finish(&mut pty, 8192).await;
    assert_eq!(report.signal, Some(9));
    assert!(
        report.leader_reaped
            && report.io_drained
            && !report.group_signal_error
            && !report.timed_out
    );
    timeout(Duration::from_secs(2), async {
        loop {
            match std::fs::read_to_string(format!("/proc/{child}/stat")) {
                Err(_) => return,
                Ok(stat)
                    if stat[stat.rfind(')').unwrap() + 1..]
                        .split_whitespace()
                        .next()
                        == Some("Z") =>
                {
                    return;
                }
                Ok(_) => sleep(Duration::from_millis(5)).await,
            }
        }
    })
    .await
    .expect("descendant still running; zombies are reaped by its new parent, not this adapter");
}

#[tokio::test]
async fn signal_exit_is_reported_without_fabricating_a_numeric_exit_code() {
    let _serial = SERIAL.lock().await;
    let mut pty = Pty::spawn(spec(&source(), "signal", &directory(), &[]), limits()).unwrap();
    assert_eq!(line(&mut pty).await, b"READY\n");
    pty.stop();
    let (_, report) = finish(&mut pty, 8192).await;
    assert_eq!(report.cause, Cause::StopRequested);
    assert_eq!(report.signal, Some(15));
    assert_eq!(report.code, None);
    assert!(report.leader_reaped && report.io_drained);
}
