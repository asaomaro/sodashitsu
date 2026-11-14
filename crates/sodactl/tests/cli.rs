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
fn fixture() -> Value {
    serde_json::from_str(include_str!("../../../fixtures/binary-frames.json")).unwrap()
}
fn bytes(hex: &str) -> Vec<u8> {
    hex.as_bytes()
        .as_chunks::<2>()
        .0
        .iter()
        .map(|c| u8::from_str_radix(std::str::from_utf8(c).unwrap(), 16).unwrap())
        .collect()
}
fn check_case(c: &Value, output: Output) {
    if c.get("error").is_some() {
        assert_eq!(output.status.code(), Some(2), "{}", c["name"]);
        assert!(output.stdout.is_empty());
        let value: Value = serde_json::from_slice(&output.stderr).unwrap();
        assert_eq!(value["error"], c["error"], "{}", c["name"]);
    } else {
        assert!(
            output.status.success(),
            "{}: {}",
            c["name"],
            String::from_utf8_lossy(&output.stderr)
        );
        assert!(output.stderr.is_empty());
        assert_eq!(
            serde_json::from_slice::<Value>(&output.stdout).unwrap(),
            c["expected"],
            "{}",
            c["name"]
        );
    }
}
#[test]
fn hex_matches_entire_external_oracle() {
    for c in fixture()["cases"].as_array().unwrap() {
        check_case(
            c,
            invoke(&[
                "compat",
                "frame-inspect",
                "--hex",
                c["hex"].as_str().unwrap(),
            ]),
        );
    }
}
#[test]
fn file_reads_raw_bytes_and_snapshot() {
    let t = Temp::new();
    for c in fixture()["cases"].as_array().unwrap().iter().take(10) {
        let p = t.0.join("frame.bin");
        fs::write(&p, bytes(c["hex"].as_str().unwrap())).unwrap();
        check_case(
            c,
            invoke(&["compat", "frame-inspect", "--file", p.to_str().unwrap()]),
        );
    }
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
        assert_error(&["compat", "frame-inspect", "--hex", hex], 2, "InputError");
    }
    for args in [
        vec![],
        vec!["compat"],
        vec!["compat", "frame-inspect", "--other", "00"],
        vec!["compat", "frame-inspect", "--hex", "0100", "extra"],
    ] {
        assert_error(&args, 2, "InputError");
    }
    let t = Temp::new();
    let missing = t.0.join("missing");
    assert_error(
        &[
            "compat",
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
        &["compat", "frame-inspect", "--file", p.to_str().unwrap()],
        2,
        "RangeError",
    );
    File::options()
        .write(true)
        .open(&p)
        .unwrap()
        .set_len(16 * 1024 * 1024 + 1)
        .unwrap();
    assert_error(
        &["compat", "frame-inspect", "--file", p.to_str().unwrap()],
        2,
        "InputError",
    );
}
