use serde_json::{Value, json};
use std::{
    io::{Read, Write},
    net::TcpListener,
    process::{Command, Stdio},
    thread,
    time::Duration,
};
const ID: &str = "83f0dd94-8ec0-4f2e-a84c-bfd1d49f8ee0";
const TARGET: &str = "63f0dd94-8ec0-4f2e-a84c-bfd1d49f8ee0";
const CONTEXT: &str = "73f0dd94-8ec0-4f2e-a84c-bfd1d49f8ee0";
const REV: &str = "93f0dd94-8ec0-4f2e-a84c-bfd1d49f8ee0";
fn fixture(
    drop_reply: bool,
    unauthorized: bool,
) -> (String, thread::JoinHandle<Vec<(String, Value)>>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}/", listener.local_addr().unwrap());
    let thread = thread::spawn(move || {
        let mut seen = Vec::new();
        for _ in 0..if drop_reply || unauthorized { 1 } else { 2 } {
            let (mut stream, _) = listener.accept().unwrap();
            stream
                .set_read_timeout(Some(Duration::from_secs(3)))
                .unwrap();
            let mut bytes = Vec::new();
            let mut chunk = [0; 4096];
            let end = loop {
                let n = stream.read(&mut chunk).unwrap();
                assert!(n > 0);
                bytes.extend_from_slice(&chunk[..n]);
                if let Some(i) = bytes.windows(4).position(|w| w == b"\r\n\r\n") {
                    break i + 4;
                }
            };
            let headers = String::from_utf8(bytes[..end].to_vec()).unwrap();
            let length = headers
                .lines()
                .find_map(|line| {
                    let (k, v) = line.split_once(':')?;
                    k.eq_ignore_ascii_case("content-length")
                        .then(|| v.trim().parse::<usize>().unwrap())
                })
                .unwrap();
            while bytes.len() < end + length {
                let n = stream.read(&mut chunk).unwrap();
                assert!(n > 0);
                bytes.extend_from_slice(&chunk[..n]);
            }
            let body: Value = serde_json::from_slice(&bytes[end..end + length]).unwrap();
            seen.push((headers, body.clone()));
            if drop_reply {
                break;
            }
            if unauthorized {
                let response = r#"{"error":{"code":"authentication_required"}}"#;
                write!(stream, "HTTP/1.1 401 Unauthorized\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}", response.len(), response).unwrap();
                break;
            }
            let mut response = json!({"version":1,"action":body["action"],"workspace_id":ID,"pane_id":ID,"run_id":ID,"connection_id":null,"status":"bound","revision":REV,"target_workspace_id":TARGET,"report_state":"reported","engine":"claude"});
            if body["action"] == "prepare" {
                response["status"] = json!("unbound");
                response["revision"] = Value::Null;
                response
                    .as_object_mut()
                    .unwrap()
                    .remove("target_workspace_id");
                response["intent"] = json!("set");
                response["expected_revision"] = Value::Null;
                response["context_id"] = json!(CONTEXT);
                response["expires_in_ms"] = json!(300000);
                response["project"] = json!({"workspace_id":TARGET,"path":"/fixture"});
            }
            let response = response.to_string();
            write!(stream, "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}", response.len(), response).unwrap();
        }
        listener.set_nonblocking(true).unwrap();
        let deadline = std::time::Instant::now() + Duration::from_millis(200);
        while std::time::Instant::now() < deadline {
            match listener.accept() {
                Ok(_) => panic!("unexpected additional request connection"),
                Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                    thread::sleep(Duration::from_millis(5))
                }
                Err(e) => panic!("accept failed: {e}"),
            }
        }
        seen
    });
    (url, thread)
}
fn command(url: &str, extra: &[&str]) -> Command {
    let mut c = Command::new(env!("CARGO_BIN_EXE_sodactl"));
    c.env_clear()
        .env("SODA_SESSION", "A".repeat(43))
        .args(["workspace"])
        .args(extra)
        .args(["--url", url, "--workspace", ID, "--pane", ID, "--run", ID]);
    c
}
#[test]
fn separate_processes_share_session_and_confirmation() {
    let (url, fixture) = fixture(false, false);
    let prepared = command(
        &url,
        &[
            "binding",
            "prepare",
            "set",
            "--target-workspace",
            TARGET,
            "--expect-revision",
            "none",
        ],
    )
    .output()
    .unwrap();
    assert!(
        prepared.status.success(),
        "{}",
        String::from_utf8_lossy(&prepared.stderr)
    );
    assert!(prepared.stderr.is_empty());
    let result: Value = serde_json::from_slice(&prepared.stdout).unwrap();
    assert_eq!(result["phase"], "prepared");
    assert_eq!(result["result"]["context_id"], CONTEXT);
    let committed = command(
        &url,
        &[
            "binding",
            "set",
            "--target-workspace",
            TARGET,
            "--expect-revision",
            "none",
            "--confirm",
            CONTEXT,
        ],
    )
    .output()
    .unwrap();
    assert!(
        committed.status.success(),
        "{}",
        String::from_utf8_lossy(&committed.stderr)
    );
    assert!(committed.stderr.is_empty());
    assert_eq!(
        serde_json::from_slice::<Value>(&committed.stdout).unwrap()["phase"],
        "committed"
    );
    let requests = fixture.join().unwrap();
    for (headers, body) in &requests {
        assert_eq!(
            headers.lines().next().unwrap(),
            "POST /api/v1/work/binding HTTP/1.1"
        );
        let header = |name: &str| {
            headers.lines().find_map(|line| {
                let (key, value) = line.split_once(':')?;
                key.eq_ignore_ascii_case(name).then(|| value.trim())
            })
        };
        assert_eq!(
            header("cookie"),
            Some(format!("soda_rust_session={}", "A".repeat(43)).as_str())
        );
        assert_eq!(header("origin"), Some(url.trim_end_matches('/')));
        assert_eq!(body["connection_id"], Value::Null);
    }
    assert_eq!(requests[1].1["context_id"], CONTEXT);
}
#[test]
fn dropped_write_response_is_unknown_with_known_target() {
    let (url, fixture) = fixture(true, false);
    let mut child = command(
        &url,
        &[
            "memory",
            "write",
            "note",
            "--context",
            CONTEXT,
            "--binding-revision",
            REV,
            "--expect-version",
            "new",
        ],
    )
    .stdin(Stdio::piped())
    .stdout(Stdio::piped())
    .stderr(Stdio::piped())
    .spawn()
    .unwrap();
    child.stdin.take().unwrap().write_all(b"abc").unwrap();
    let out = child.wait_with_output().unwrap();
    assert_eq!(out.status.code(), Some(1));
    assert!(out.stdout.is_empty());
    let error: Value = serde_json::from_slice(&out.stderr).unwrap();
    assert_eq!(error["phase"], "unknown");
    assert_eq!(error["known"]["name"], "note");
    assert_eq!(
        error["known"]["submitted_sha256"],
        "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
    );
    let requests = fixture.join().unwrap();
    assert_eq!(requests.len(), 1);
    assert_eq!(
        requests[0].0.lines().next().unwrap(),
        "POST /api/v1/work/memory HTTP/1.1"
    );
}

#[test]
fn write_authentication_rejection_after_send_is_unknown() {
    let (url, fixture) = fixture(false, true);
    let mut child = command(
        &url,
        &[
            "memory",
            "write",
            "note",
            "--context",
            CONTEXT,
            "--binding-revision",
            REV,
            "--expect-version",
            "new",
        ],
    )
    .stdin(Stdio::piped())
    .stdout(Stdio::piped())
    .stderr(Stdio::piped())
    .spawn()
    .unwrap();
    child.stdin.take().unwrap().write_all(b"abc").unwrap();
    let out = child.wait_with_output().unwrap();
    assert_eq!(out.status.code(), Some(3));
    assert!(out.stdout.is_empty());
    let error: Value = serde_json::from_slice(&out.stderr).unwrap();
    assert_eq!(error["phase"], "unknown");
    assert_eq!(error["code"], "authentication_required");
    assert_eq!(error["known"]["name"], "note");
    assert_eq!(error["known"]["binding_revision"], REV);
    let requests = fixture.join().unwrap();
    assert_eq!(requests.len(), 1);
    assert_eq!(
        requests[0].0.lines().next().unwrap(),
        "POST /api/v1/work/memory HTTP/1.1"
    );
}

#[test]
fn invalid_command_exits_before_sending_and_uses_only_stderr() {
    let out = command(
        "http://127.0.0.1:1/",
        &[
            "binding",
            "clear",
            "--confirm",
            ID,
            "--expect-revision",
            "none",
        ],
    )
    .output()
    .unwrap();
    assert_eq!(out.status.code(), Some(2));
    assert!(out.stdout.is_empty());
    let error: Value = serde_json::from_slice(&out.stderr).unwrap();
    assert_eq!(error["phase"], "before_send");
    assert_eq!(error["known"]["workspace_id"], ID);
}
