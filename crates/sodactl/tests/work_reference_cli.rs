use serde_json::{Value, json};
use std::{
    io::{Read, Write},
    net::TcpListener,
    process::{Command, Stdio},
    sync::mpsc,
    thread,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};
const W: &str = "11111111-1111-4111-8111-111111111111";
const C: &str = "22222222-2222-4222-8222-222222222222";
const I: &str = "33333333-3333-4333-8333-333333333333";
const OTHER: &str = "44444444-4444-4444-8444-444444444444";
fn list(expiry: u64) -> Value {
    json!({"catalogue_id":C,"workspace_id":W,"kind":"codex","expires_at":expiry,"partial":false,"diagnostics":[],"duplicates":0,"skills":[],"rules":[]})
}
fn future() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_millis() as u64
        + 60000
}
fn read_reply(text: &str) -> Value {
    json!({"catalogue_id":C,"item_id":I,"path":null,"version":sodashitsu_workspace_files::Version::of(text.as_bytes()).as_str(),"text":text})
}
fn command(url: &str, read: bool) -> Command {
    let mut c = Command::new(env!("CARGO_BIN_EXE_sodactl"));
    c.env_clear()
        .env("SODA_SESSION", "A".repeat(43))
        .args(["workspace", "reference"]);
    if read {
        c.args(["read", "--catalogue-id", C, "--item-id", I]);
    } else {
        c.args(["list", "--workspace", W, "--kind", "codex"]);
    }
    c.args(["--url", url]);
    c
}
fn fixture(
    status: u16,
    content_type: &str,
    body: String,
    hold: bool,
) -> (
    String,
    mpsc::Receiver<()>,
    thread::JoinHandle<(String, Value, usize)>,
) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    listener.set_nonblocking(true).unwrap();
    let url = format!("http://{}/", listener.local_addr().unwrap());
    let ct = content_type.to_owned();
    let (tx, rx) = mpsc::channel();
    let worker = thread::spawn(move || {
        let deadline = Instant::now() + Duration::from_secs(5);
        let mut stream = loop {
            match listener.accept() {
                Ok((s, _)) => break s,
                Err(e)
                    if e.kind() == std::io::ErrorKind::WouldBlock && Instant::now() < deadline =>
                {
                    thread::sleep(Duration::from_millis(5))
                }
                Err(e) => panic!("fixture accept: {e}"),
            }
        };
        stream
            .set_read_timeout(Some(Duration::from_secs(3)))
            .unwrap();
        let mut bytes = Vec::new();
        let mut buf = [0; 4096];
        let end = loop {
            let n = stream.read(&mut buf).unwrap();
            assert!(n > 0);
            bytes.extend_from_slice(&buf[..n]);
            if let Some(n) = bytes.windows(4).position(|w| w == b"\r\n\r\n") {
                break n + 4;
            }
        };
        let headers = String::from_utf8(bytes[..end].to_vec()).unwrap();
        let length: usize = headers
            .lines()
            .find_map(|l| {
                let (k, v) = l.split_once(':')?;
                k.eq_ignore_ascii_case("content-length")
                    .then(|| v.trim().parse().unwrap())
            })
            .unwrap();
        while bytes.len() < end + length {
            let n = stream.read(&mut buf).unwrap();
            assert!(n > 0);
            bytes.extend_from_slice(&buf[..n]);
        }
        let request = serde_json::from_slice(&bytes[end..end + length]).unwrap();
        tx.send(()).unwrap();
        if hold {
            thread::sleep(Duration::from_millis(600));
        } else {
            write!(stream, "HTTP/1.1 {status} Test\r\nContent-Type: {ct}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len()).unwrap();
        }
        let end = Instant::now() + Duration::from_millis(300);
        let mut extra = 0;
        while Instant::now() < end {
            match listener.accept() {
                Ok(_) => extra += 1,
                Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                    thread::sleep(Duration::from_millis(5))
                }
                Err(e) => panic!("fixture accept: {e}"),
            }
        }
        (headers, request, extra)
    });
    (url, rx, worker)
}
fn case(
    read: bool,
    status: u16,
    ct: &str,
    body: String,
    expected: Option<(&str, &str, i32)>,
) -> (Vec<u8>, Value) {
    let (url, _ready, fixture) = fixture(status, ct, body, false);
    let output = command(&url, read).output().unwrap();
    let (headers, request, extra) = fixture.join().unwrap();
    assert_eq!(extra, 0);
    assert!(
        headers
            .to_ascii_lowercase()
            .contains("cookie: soda_rust_session=")
    );
    assert!(
        headers
            .to_ascii_lowercase()
            .contains(&format!("origin: {}", url.trim_end_matches('/')))
    );
    if read {
        assert!(headers.starts_with("POST /api/v1/work/read "));
        assert_eq!(request, json!({"catalogue_id":C,"item_id":I,"path":null}));
    } else {
        assert!(headers.starts_with("POST /api/v1/work/inspect "));
        assert_eq!(request, json!({"workspace_id":W,"kind":"codex"}));
    }
    if let Some((phase, code, exit)) = expected {
        assert_eq!(output.status.code(), Some(exit));
        assert!(output.stdout.is_empty());
        let e: Value = serde_json::from_slice(&output.stderr).unwrap();
        assert_eq!(e["phase"], phase);
        assert_eq!(e["code"], code);
        (output.stdout, e)
    } else {
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        assert!(output.stderr.is_empty());
        let v = serde_json::from_slice(&output.stdout).unwrap();
        (output.stdout, v)
    }
}
#[test]
fn normal_list_and_read_preserve_text_and_escape_controls() {
    let (_, v) = case(
        false,
        200,
        "application/json",
        list(future()).to_string(),
        None,
    );
    assert_eq!(v["result"]["catalogue_id"], C);
    let text = "日本語\r\n\talpha\u{85}\u{202e}end";
    let (out, v) = case(
        true,
        200,
        "application/json",
        read_reply(text).to_string(),
        None,
    );
    assert_eq!(v["result"]["text"], text);
    assert_eq!(
        v["result"]["version"],
        sodashitsu_workspace_files::Version::of(text.as_bytes()).as_str()
    );
    let output = String::from_utf8(out).unwrap();
    assert!(output.contains("\\u0085"));
    assert!(output.contains("\\u202e"));
}
#[test]
fn rejects_valid_but_uncorrelated_replies_and_bad_responses() {
    for key in ["catalogue_id", "item_id", "path"] {
        let mut reply = read_reply("ok");
        reply[key] = if key == "path" {
            json!("extra.txt")
        } else {
            json!(OTHER)
        };
        case(
            true,
            200,
            "application/json",
            reply.to_string(),
            Some(("unobserved", "invalid_response", 1)),
        );
    }
    for key in ["workspace_id", "kind"] {
        let mut reply = list(future());
        reply[key] = if key == "kind" {
            json!("claude")
        } else {
            json!(OTHER)
        };
        case(
            false,
            200,
            "application/json",
            reply.to_string(),
            Some(("unobserved", "invalid_response", 1)),
        );
    }
    let mut bad = read_reply("ok");
    bad["version"] = json!("0".repeat(64));
    case(
        true,
        200,
        "application/json",
        bad.to_string(),
        Some(("unobserved", "invalid_response", 1)),
    );
    case(
        false,
        200,
        "application/json",
        list(1).to_string(),
        Some(("unobserved", "catalogue_expired", 1)),
    );
    case(
        false,
        200,
        "text/plain",
        list(future()).to_string(),
        Some(("unobserved", "invalid_response", 1)),
    );
    case(
        false,
        200,
        "application/json",
        "{\"kind\":\"codex\",\"kind\":\"codex\"}".into(),
        Some(("unobserved", "invalid_response", 1)),
    );
    for (status, code, exit) in [
        (401, "authentication_required", 3),
        (403, "origin_or_host_rejected", 3),
        (404, "work_not_found", 1),
        (409, "work_stale", 1),
        (504, "work_timeout", 1),
    ] {
        case(
            false,
            status,
            "application/json",
            json!({"error":{"code":code}}).to_string(),
            Some(("rejected", code, exit)),
        );
    }
    case(
        false,
        401,
        "application/json",
        json!({"error":{"code":"work_stale"}}).to_string(),
        Some(("unobserved", "invalid_response", 1)),
    );
}
#[cfg(target_os = "linux")]
#[test]
fn sigint_during_pending_response_never_retries_or_outputs_success() {
    let (url, ready, fixture) = fixture(200, "application/json", list(future()).to_string(), true);
    let mut cmd = command(&url, false);
    cmd.stdout(Stdio::piped()).stderr(Stdio::piped());
    let child = cmd.spawn().unwrap();
    ready.recv_timeout(Duration::from_secs(5)).unwrap();
    assert!(
        Command::new("kill")
            .args(["-INT", &child.id().to_string()])
            .status()
            .unwrap()
            .success()
    );
    let output = child.wait_with_output().unwrap();
    assert!(!output.status.success());
    assert!(output.stdout.is_empty());
    assert_eq!(fixture.join().unwrap().2, 0);
}
