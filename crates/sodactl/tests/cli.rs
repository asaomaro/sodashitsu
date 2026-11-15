use serde_json::Value;
use std::{
    fs::{self, File},
    path::PathBuf,
    process::{Command, Output},
    sync::atomic::{AtomicUsize, Ordering},
};

static NEXT: AtomicUsize = AtomicUsize::new(0);
struct Temp(PathBuf);
impl Temp {
    fn new() -> Self {
        let p = std::env::temp_dir().join(format!(
            "soda-codec-test-{}-{}",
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
fn invoke(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_sodactl"))
        .args(args)
        .output()
        .unwrap()
}
fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}
fn native_cases() -> Vec<(Vec<u8>, Value)> {
    use sodashitsu_protocol::*;
    let id = uuid::Uuid::from_bytes([17; 16]);
    vec![
        (
            encode_output_frame(id, &[0, 255, 128, 10]).unwrap(),
            serde_json::json!({"version":FRAME_VERSION,"type":1,"paneId":id,"chunk":[0,255,128,10]}),
        ),
        (
            encode_input_frame(id, &[]).unwrap(),
            serde_json::json!({"version":FRAME_VERSION,"type":3,"paneId":id,"bytes":[]}),
        ),
        (
            encode_snapshot_frame(id, 80, 24, "\u{feff}日本語😀").unwrap(),
            serde_json::json!({"version":FRAME_VERSION,"type":2,"paneId":id,"cols":80,"rows":24,"text":"\u{feff}日本語😀"}),
        ),
    ]
}
#[test]
fn hex_and_file_inspect_current_frames() {
    let t = Temp::new();
    for (frame, expected) in native_cases() {
        let path = t.0.join("frame.bin");
        fs::write(&path, &frame).unwrap();
        for o in [
            invoke(&["debug", "frame-inspect", "--hex", &hex(&frame)]),
            invoke(&["debug", "frame-inspect", "--file", path.to_str().unwrap()]),
        ] {
            assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
            assert!(o.stderr.is_empty());
            assert_eq!(
                serde_json::from_slice::<Value>(&o.stdout).unwrap(),
                expected
            );
        }
    }
}
#[test]
fn bad_frame_is_explicit_and_old_command_is_not_an_alias() {
    for frame in [
        vec![],
        vec![0; 20],
        vec![83, 68, 2, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
    ] {
        assert_error(
            &["debug", "frame-inspect", "--hex", &hex(&frame)],
            2,
            "FrameError",
        );
    }
    assert_error(&["compat", "frame-inspect", "--hex", ""], 2, "InputError");
}
fn assert_error(args: &[&str], code: i32, name: &str) {
    let o = invoke(args);
    assert_eq!(o.status.code(), Some(code));
    assert!(o.stdout.is_empty());
    let v: Value = serde_json::from_slice(&o.stderr).unwrap();
    assert_eq!(v["error"]["name"], name);
}
#[test]
fn invalid_hex_usage_and_io_have_distinct_errors() {
    for hex in ["a", "gg", "01 00", "é0"] {
        assert_error(&["debug", "frame-inspect", "--hex", hex], 2, "InputError");
    }
    for args in [
        vec![],
        vec!["debug"],
        vec!["debug", "frame-inspect", "--other", "00"],
        vec!["debug", "frame-inspect", "--hex", "0100", "extra"],
    ] {
        assert_error(&args, 2, "InputError");
    }
    let t = Temp::new();
    let missing = t.0.join("missing");
    assert_error(
        &[
            "debug",
            "frame-inspect",
            "--file",
            missing.to_str().unwrap(),
        ],
        1,
        "IOError",
    );
    let o = invoke(&["--help"]);
    assert!(o.status.success());
    assert!(o.stderr.is_empty());
    assert!(String::from_utf8_lossy(&o.stdout).contains("Development diagnostic only"));
}
#[test]
fn bounded_file_input_accepts_limit_and_rejects_one_more() {
    let t = Temp::new();
    let p = t.0.join("large.bin");
    let mut f = File::create(&p).unwrap();
    use std::io::Write;
    // An unknown frame type avoids emitting a giant JSON body at the exact limit.
    f.write_all(&[255, 0]).unwrap();
    f.set_len(16 * 1024 * 1024).unwrap();
    drop(f);
    assert_error(
        &["debug", "frame-inspect", "--file", p.to_str().unwrap()],
        2,
        "FrameError",
    );
    File::options()
        .write(true)
        .open(&p)
        .unwrap()
        .set_len(16 * 1024 * 1024 + 1)
        .unwrap();
    assert_error(
        &["debug", "frame-inspect", "--file", p.to_str().unwrap()],
        2,
        "InputError",
    );
}
