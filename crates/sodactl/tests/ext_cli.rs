use serde_json::{Value, json};
use std::{
    io::{Read, Write},
    net::TcpListener,
    process::{Command, Stdio},
    thread,
};

const SESSION: &str = "AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA";
const LIST: &str = r#"{"ready":true,"problem":null,"extensions":[{"key":"same","id":"other"},{"key":"second","id":"same"},{"key":"third","id":"same"}],"problems":[]}"#;

fn fixture(
    replies: Vec<Option<(u16, String)>>,
    args: &[&str],
) -> (std::process::Output, Vec<String>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();
    listener.set_nonblocking(true).unwrap();
    let server = thread::spawn(move || {
        let mut requests = Vec::new();
        for reply in replies {
            let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
            let (mut stream, _) = loop {
                match listener.accept() {
                    Ok(value) => break value,
                    Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                        assert!(
                            std::time::Instant::now() < deadline,
                            "expected CLI request did not arrive"
                        );
                        thread::sleep(std::time::Duration::from_millis(5));
                    }
                    Err(error) => panic!("fixture accept: {error}"),
                }
            };
            stream
                .set_read_timeout(Some(std::time::Duration::from_secs(5)))
                .unwrap();
            let mut data = Vec::new();
            let mut buf = [0; 4096];
            loop {
                let n = stream.read(&mut buf).unwrap();
                assert_ne!(n, 0);
                data.extend_from_slice(&buf[..n]);
                if let Some(end) = data.windows(4).position(|w| w == b"\r\n\r\n") {
                    let headers = String::from_utf8_lossy(&data[..end]);
                    let len = headers
                        .lines()
                        .find_map(|line| {
                            line.to_ascii_lowercase()
                                .strip_prefix("content-length:")
                                .map(|v| v.trim().parse::<usize>().unwrap())
                        })
                        .unwrap_or(0);
                    if data.len() >= end + 4 + len {
                        break;
                    }
                }
            }
            requests.push(String::from_utf8(data).unwrap());
            if let Some((status, body)) = reply {
                let _ = write!(
                    stream,
                    "HTTP/1.1 {status} Test\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                    body.len(),
                    body
                );
            }
        }
        let deadline = std::time::Instant::now() + std::time::Duration::from_millis(120);
        while std::time::Instant::now() < deadline {
            match listener.accept() {
                Ok(_) => panic!("unexpected extra request or retry"),
                Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                    thread::sleep(std::time::Duration::from_millis(5))
                }
                Err(error) => panic!("fixture accept: {error}"),
            }
        }
        requests
    });
    let output = Command::new(env!("CARGO_BIN_EXE_sodactl"))
        .env_clear()
        .args(args)
        .args(["--url", &format!("http://{address}")])
        .env("SODA_SESSION", SESSION)
        .output()
        .unwrap();
    (output, server.join().unwrap())
}
fn reply(body: &str) -> Option<(u16, String)> {
    Some((200, body.to_owned()))
}
fn code(output: &std::process::Output, expected: i32, phase: &str, error: &str) {
    assert_eq!(output.status.code(), Some(expected));
    assert!(output.stdout.is_empty());
    let value: Value = serde_json::from_slice(&output.stderr).unwrap();
    assert_eq!(value, json!({"phase":phase,"code":error}));
}
#[test]
fn observes_and_resolves_key_before_id() {
    let (out, requests) = fixture(
        vec![
            reply(LIST),
            reply(r#"{"key":"same","lines":["ok"],"dropped":0}"#),
        ],
        &["ext", "log", "same"],
    );
    assert!(out.status.success(), "{:?}", out);
    assert_eq!(
        serde_json::from_slice::<Value>(&out.stdout).unwrap()["result"]["key"],
        "same"
    );
    assert_eq!(requests.len(), 2);
    assert!(requests[0].starts_with("GET /api/v1/extensions "));
    assert!(requests[1].starts_with("POST /api/v1/extensions/log "));
    for request in &requests {
        let lower = request.to_ascii_lowercase();
        assert!(lower.contains("origin: http://127.0.0.1:"));
        assert!(request.contains(&format!("soda_rust_session={SESSION}")));
    }
    assert!(requests[1].ends_with(r#"{"key":"same"}"#));
    let named = LIST.replace("\"key\":\"same\"", "\"key\":\"--named\"");
    let (out, requests) = fixture(
        vec![reply(&named), reply(r#"{"completed":true}"#)],
        &["ext", "restart", "--named"],
    );
    assert!(out.status.success());
    assert!(requests[1].ends_with(r#"{"key":"--named"}"#));
    let (out, requests) = fixture(
        vec![reply(LIST), reply(r#"{"completed":true}"#)],
        &["ext", "restart", "other"],
    );
    assert!(out.status.success());
    assert!(requests[1].ends_with(r#"{"key":"same"}"#));
    let (out, _) = fixture(vec![reply(LIST)], &["ext", "restart", "missing"]);
    code(&out, 2, "not_sent", "target_not_found");
    let ambiguous = LIST.replace(
        "\"key\":\"same\",\"id\":\"other\"",
        "\"key\":\"first\",\"id\":\"other\"",
    );
    let (out, _) = fixture(vec![reply(&ambiguous)], &["ext", "restart", "same"]);
    code(&out, 2, "not_sent", "target_ambiguous");
}
#[test]
fn rejects_invalid_observations_and_classifies_changes() {
    for body in [
        "{}",
        &LIST.replace("\"ready\":true", "\"ready\":true,\"ready\":false"),
        r#"{"ready":true,"problem":null,"extensions":[{"key":"x","id":"a"},{"key":"x","id":"b"}],"problems":[]}"#,
    ] {
        let (out, _) = fixture(vec![reply(body)], &["ext", "list"]);
        code(&out, 1, "unobserved", "observation_failed");
    }
    let (out, _) = fixture(
        vec![
            reply(LIST),
            reply(r#"{"key":"wrong","lines":[],"dropped":0}"#),
        ],
        &["ext", "log", "same"],
    );
    code(&out, 1, "unobserved", "observation_failed");
    for response in [
        Some((503, "{}".into())),
        None,
        reply(r#"{"completed":false}"#),
    ] {
        let (out, requests) = fixture(vec![response], &["ext", "reload"]);
        code(&out, 1, "unobserved", "outcome_unknown");
        assert_eq!(requests.len(), 1);
    }
    let (out, _) = fixture(vec![Some((401, "{}".into()))], &["ext", "reload"]);
    code(&out, 3, "rejected", "auth_rejected");
    let (out, _) = fixture(vec![Some((409, "{}".into()))], &["ext", "reload"]);
    code(&out, 3, "rejected", "http_rejected");
    let (out, _) = fixture(
        vec![reply(&format!("\"{}\"", "x".repeat(4 * 1024 * 1024)))],
        &["ext", "list"],
    );
    code(&out, 1, "unobserved", "observation_failed");
}
#[test]
fn invalid_arguments_and_output_failure() {
    let out = Command::new(env!("CARGO_BIN_EXE_sodactl"))
        .env_clear()
        .args(["ext", "reload", "unexpected"])
        .output()
        .unwrap();
    code(&out, 2, "not_sent", "invalid_arguments");
    #[cfg(target_os = "linux")]
    {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        let server = thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut buf = [0; 4096];
            stream.read(&mut buf).unwrap();
            let body = r#"{"completed":true}"#;
            write!(stream, "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}", body.len(), body).unwrap();
        });
        let out = Command::new(env!("CARGO_BIN_EXE_sodactl"))
            .args(["ext", "reload", "--url", &format!("http://{address}")])
            .env("SODA_SESSION", SESSION)
            .stdout(Stdio::from(std::fs::File::create("/dev/full").unwrap()))
            .output()
            .unwrap();
        server.join().unwrap();
        code(&out, 1, "unobserved", "output_failed");
    }
}
