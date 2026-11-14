use serde_json::{Value, json};
use std::{
    fs,
    path::PathBuf,
    process::Command,
    sync::atomic::{AtomicUsize, Ordering},
};
static NEXT: AtomicUsize = AtomicUsize::new(0);
struct Temp(PathBuf);
impl Temp {
    fn new() -> Self {
        let p = std::env::temp_dir().join(format!(
            "soda-lines-{}-{}",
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
fn unhex(h: &str) -> Vec<u8> {
    h.as_bytes()
        .as_chunks::<2>()
        .0
        .iter()
        .map(|c| u8::from_str_radix(std::str::from_utf8(c).unwrap(), 16).unwrap())
        .collect()
}
fn invoke(args: &[&str]) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_sodactl"))
        .args(["compat", "line-inspect"])
        .args(args)
        .output()
        .unwrap()
}
fn output(bytes: &[u8]) -> Vec<Value> {
    std::str::from_utf8(bytes)
        .unwrap()
        .lines()
        .map(|s| serde_json::from_str(s).unwrap())
        .collect()
}
#[test]
fn file_matches_default_limit_oracle() {
    let f: Value =
        serde_json::from_str(include_str!("../../../fixtures/extension-lines.json")).unwrap();
    let t = Temp::new();
    for case in f["cases"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|c| c["maxBytes"].is_null())
    {
        let step = &case["steps"][0];
        let mut bytes =
            unhex(step["hex"].as_str().unwrap()).repeat(step["repeat"].as_u64().unwrap() as usize);
        if let Some(s) = step["suffix"].as_str() {
            bytes.extend(unhex(s));
        }
        let file = t.0.join("input.bin");
        fs::write(&file, bytes).unwrap();
        let r = invoke(&["--file", file.to_str().unwrap()]);
        assert!(r.status.success());
        assert!(r.stderr.is_empty());
        assert_eq!(
            json!(output(&r.stdout)),
            case["steps"][1]["items"],
            "{}",
            case["name"]
        );
    }
}
#[test]
fn hex_reports_lines_utf8_bom_and_ignores_unfinished_tail() {
    let r = invoke(&["--hex", "efbbbf7b7d0d0aff0a200a7b"]);
    assert!(r.status.success());
    assert!(r.stderr.is_empty());
    assert_eq!(
        output(&r.stdout),
        vec![
            json!({"kind":"line","text":"{}","bytes":5}),
            json!({"kind":"bad_utf8","bytes":1})
        ]
    );
    let r = invoke(&["--hex", "7b7d"]);
    assert!(r.status.success());
    assert!(r.stdout.is_empty());
    assert!(r.stderr.is_empty());
}
#[test]
fn parser_and_input_limits_are_shared() {
    for (args, name, code) in [
        (vec!["--hex", "0"], "InputError", 2),
        (
            vec!["--file", "/definitely/missing/soda-lines-input"],
            "IOError",
            1,
        ),
    ] {
        let r = invoke(&args);
        assert_eq!(r.status.code(), Some(code));
        assert!(r.stdout.is_empty());
        assert_eq!(
            serde_json::from_slice::<Value>(&r.stderr).unwrap()["error"]["name"],
            name
        );
    }
    let t = Temp::new();
    let p = t.0.join("over.bin");
    fs::File::create(&p)
        .unwrap()
        .set_len(16 * 1024 * 1024 + 1)
        .unwrap();
    let r = invoke(&["--file", p.to_str().unwrap()]);
    assert_eq!(r.status.code(), Some(2));
    assert!(r.stdout.is_empty());
    assert_eq!(
        serde_json::from_slice::<Value>(&r.stderr).unwrap()["error"]["name"],
        "InputError"
    );
}
