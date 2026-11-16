//! Literal isolated HTTP contracts. Actual SDK/server/Vue integration is parent.
use serde_json::{Value, json};
use std::{
    io::{Read, Write},
    net::{TcpListener, TcpStream},
    process::{Command, Output},
    thread,
    time::{Duration, Instant},
};
const ID: &str = "11111111-1111-4111-8111-111111111111";
const OTHER: &str = "22222222-2222-4222-8222-222222222222";
fn command() -> Command {
    let mut c = Command::new(env!("CARGO_BIN_EXE_sodactl"));
    c.env_clear().env("SODA_SESSION", "A".repeat(43));
    c
}
fn request(stream: &mut TcpStream) -> (String, Value) {
    stream
        .set_read_timeout(Some(Duration::from_secs(3)))
        .unwrap();
    stream
        .set_write_timeout(Some(Duration::from_secs(3)))
        .unwrap();
    let mut bytes = Vec::new();
    let mut byte = [0];
    while !bytes.ends_with(b"\r\n\r\n") {
        assert!(bytes.len() < 16384);
        assert_eq!(stream.read(&mut byte).unwrap(), 1);
        bytes.push(byte[0]);
    }
    let header = std::str::from_utf8(&bytes).unwrap();
    assert!(!header.to_ascii_lowercase().contains("soda-connection-id:"));
    assert!(!header.to_ascii_lowercase().contains("upgrade:"));
    assert!(
        header
            .lines()
            .any(|s| s
                .eq_ignore_ascii_case(&format!("cookie: soda_rust_session={}", "A".repeat(43))))
    );
    let first = header.lines().next().unwrap().to_owned();
    let length = header
        .lines()
        .filter_map(|s| s.split_once(':'))
        .find(|(key, _)| key.eq_ignore_ascii_case("content-length"))
        .map_or(0, |(_, v)| v.trim().parse::<usize>().unwrap());
    assert!(length <= 70 * 1024);
    let mut body = vec![0; length];
    stream.read_exact(&mut body).unwrap();
    (
        first,
        if body.is_empty() {
            Value::Null
        } else {
            serde_json::from_slice(&body).unwrap()
        },
    )
}
fn record(id: &str, status: &str) -> Value {
    let (effect, delivery, result) = if status == "succeeded" {
        (
            "enqueued",
            "enqueued",
            json!("{\"max\":18446744073709551615}"),
        )
    } else {
        ("none", "queued", Value::Null)
    };
    json!({"operation_id":id,"domain":"call","status":status,"effect":effect,"delivery":delivery,"cleanup_incomplete":false,"error":null,"result_json":result,"author_error":null})
}
fn target() -> Value {
    json!({"workspace_id":ID,"tab_id":ID,"pane_id":ID,"instance_id":OTHER,"run_id":ID,"registration_version":OTHER,"extension_key":"user:app"})
}
fn listing() -> Value {
    json!({"target":target(),"operations":[{"name":"echo","description":"返答","input_schema_json":"{\"type\":\"object\",\"const\":18446744073709551615}"}]})
}
fn closed(stream: &mut TcpStream) {
    let mut byte = [0];
    match stream.read(&mut byte) {
        Ok(n) => assert_eq!(n, 0),
        Err(e) => assert!(matches!(
            e.kind(),
            std::io::ErrorKind::ConnectionReset
                | std::io::ErrorKind::ConnectionAborted
                | std::io::ErrorKind::BrokenPipe
        )),
    }
}
fn respond(stream: &mut TcpStream, status: u16, content: &str, body: &[u8]) {
    write!(stream,"HTTP/1.1 {status} Test\r\nContent-Type: {content}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",body.len()).unwrap();
    stream.write_all(body).unwrap();
}
fn args(action: &str, url: &str) -> Vec<String> {
    let mut args = vec!["plugin".into(), action.into()];
    match action {
        "call" => args.extend(
            [
                "user:app",
                "echo",
                "--instance",
                OTHER,
                "--params",
                "{\"max\":18446744073709551615}",
            ]
            .map(str::to_owned),
        ),
        "operations" => args.extend(["user:app", "--pane", "1111"].map(str::to_owned)),
        "operation" => args.push(ID.into()),
        _ => panic!(),
    }
    args.extend(["--url".into(), url.into()]);
    args
}
fn once(
    action: &str,
    handler: impl FnOnce(&mut TcpStream, &str, &Value) + Send + 'static,
) -> Output {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    let worker = thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        let (path, value) = request(&mut stream);
        handler(&mut stream, &path, &value);
    });
    let output = command().args(args(action, &url)).output().unwrap();
    worker.join().unwrap();
    output
}
fn failure(output: &Output, id: bool, unknown: bool) -> Value {
    assert!(!output.status.success());
    assert!(output.stdout.is_empty());
    let value: Value = serde_json::from_slice(&output.stderr).unwrap();
    assert!(value["error"]["name"].is_string());
    assert_eq!(value["operation_id"].is_string(), id);
    assert_eq!(value["effect"], if unknown { "unknown" } else { "none" });
    assert!(!String::from_utf8_lossy(&output.stderr).contains("DO_NOT_ECHO_ME"));
    value
}
#[test]
fn actual_cli_call_sends_one_native_intent_with_generated_id_and_no_screen() {
    let out = once("call", |s, path, v| {
        assert_eq!(path, "POST /api/v1/plugin-operations/call HTTP/1.1");
        assert_eq!(v["params"]["max"].as_u64(), Some(u64::MAX));
        assert_eq!(
            v["target"],
            json!({"kind":"instance","id":OTHER,"instance_id":null})
        );
        let id = v["call_id"].as_str().unwrap();
        assert_ne!(id, ID);
        uuid::Uuid::parse_str(id).unwrap();
        respond(
            s,
            202,
            "application/json",
            record(id, "queued").to_string().as_bytes(),
        );
    });
    assert!(out.status.success());
    assert!(out.stderr.is_empty());
    let v: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(v["status"], "queued");
    assert_eq!(v["effect"], "none");
}
#[test]
fn actual_cli_list_and_known_read_preserve_opaque_u64_json_strings() {
    let out = once("operations", |s, path, _| {
        assert_eq!(path, "POST /api/v1/plugin-operations/list HTTP/1.1");
        respond(
            s,
            200,
            "application/json; charset=utf-8",
            listing().to_string().as_bytes(),
        );
    });
    assert!(out.status.success());
    let v: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(
        v["operations"][0]["input_schema_json"],
        listing()["operations"][0]["input_schema_json"]
    );
    let out = once("operation", |s, path, v| {
        assert_eq!(path, "POST /api/v1/plugin-operations/operation HTTP/1.1");
        assert_eq!(*v, json!({"operation_id":ID}));
        respond(
            s,
            200,
            "application/json",
            record(ID, "succeeded").to_string().as_bytes(),
        );
    });
    assert!(out.status.success());
    let v: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(v["result_json"], "{\"max\":18446744073709551615}");
}
#[test]
fn strict_record_rejects_wrong_id_domain_extra_fields_effects_and_malformed_raw_results() {
    for kind in 0..10 {
        let out = once("call", move |s, _, v| {
            let mut result = record(v["call_id"].as_str().unwrap(), "queued");
            match kind {
                0 => result["operation_id"] = json!(OTHER),
                1 => result["domain"] = json!("config"),
                2 => result["extra"] = json!(true),
                3 => result["effect"] = json!("applied"),
                4 => result["status"] = json!("succeeded"),
                5 => result["delivery"] = json!("enqueued"),
                6 => result["cleanup_incomplete"] = json!("false"),
                7 => {
                    result = record(v["call_id"].as_str().unwrap(), "succeeded");
                    result["result_json"] = json!("{\"x\":1,\"x\":2}");
                }
                8 => result["author_error"] = json!("DO_NOT_ECHO_ME"),
                _ => result["error"] = json!("DO_NOT_ECHO_ME"),
            }
            respond(s, 202, "application/json", result.to_string().as_bytes());
        });
        failure(&out, true, true);
    }
}
#[test]
fn strict_list_rejects_mismatched_target_key_unknown_schema_shape_and_duplicate_operation() {
    for kind in 0..7 {
        let out = once("operations", move |s, _, _| {
            let mut v = listing();
            match kind {
                0 => v["target"]["pane_id"] = json!(OTHER),
                1 => v["target"]["extension_key"] = json!("DO_NOT_ECHO_ME"),
                2 => v["target"]["owner"] = json!("forged"),
                3 => v["operations"][0]["input_schema_json"] = json!("[]"),
                4 => v["operations"][0]["input_schema_json"] = json!("{\"x\":1,\"x\":2}"),
                5 => v["operations"][0]["description"] = json!("bad\n"),
                _ => {
                    let op = v["operations"][0].clone();
                    v["operations"].as_array_mut().unwrap().push(op);
                }
            }
            respond(s, 200, "application/json", v.to_string().as_bytes());
        });
        failure(&out, false, false);
    }
}
#[test]
fn lost_reply_retains_generated_uuid_and_explicit_known_read_never_resends_mutation() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    let worker = thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        let (path, v) = request(&mut stream);
        assert_eq!(path, "POST /api/v1/plugin-operations/call HTTP/1.1");
        let id = v["call_id"].as_str().unwrap().to_owned();
        drop(stream);
        let (mut stream, _) = listener.accept().unwrap();
        let (path, v) = request(&mut stream);
        assert_eq!(path, "POST /api/v1/plugin-operations/operation HTTP/1.1");
        assert_eq!(v["operation_id"], id);
        respond(
            &mut stream,
            200,
            "application/json",
            record(&id, "succeeded").to_string().as_bytes(),
        );
        id
    });
    let out = command().args(args("call", &url)).output().unwrap();
    let failed = failure(&out, true, true);
    let id = failed["operation_id"].as_str().unwrap();
    let out = command()
        .args(["plugin", "operation", id, "--url", &url])
        .output()
        .unwrap();
    let actual = worker.join().unwrap();
    assert_eq!(id, actual);
    assert!(out.status.success());
}
#[test]
fn response_header_status_duplicates_and_declared_or_streamed_caps_close_without_waiting() {
    for kind in 0..6 {
        let started = Instant::now();
        let out = once("call", move |s, _, v| {
            let body = record(v["call_id"].as_str().unwrap(), "queued").to_string();
            match kind {
                0 => respond(s, 200, "application/json", body.as_bytes()),
                1 => respond(s, 202, "text/plain", body.as_bytes()),
                2 => respond(
                    s,
                    202,
                    "application/json\r\nContent-Type: application/json",
                    body.as_bytes(),
                ),
                3 => respond(
                    s,
                    202,
                    "application/json",
                    body.replace(
                        "\"domain\":\"call\"",
                        "\"domain\":\"call\",\"domain\":\"call\"",
                    )
                    .as_bytes(),
                ),
                4 => {
                    s.write_all(b"HTTP/1.1 202 Test\r\nContent-Type: application/json\r\nContent-Length: 10000000\r\n\r\n").unwrap();
                    closed(s);
                }
                _ => {
                    s.write_all(b"HTTP/1.1 202 Test\r\nContent-Type: application/json\r\nTransfer-Encoding: chunked\r\n\r\n").unwrap();
                    let chunk = vec![b'x'; 65536];
                    for _ in 0..9 {
                        if s.write_all(b"10000\r\n")
                            .and_then(|_| s.write_all(&chunk))
                            .and_then(|_| s.write_all(b"\r\n"))
                            .is_err()
                        {
                            break;
                        }
                    }
                    closed(s);
                }
            }
        });
        failure(&out, true, true);
        assert!(started.elapsed() < Duration::from_secs(5));
    }
}
#[test]
fn non_success_http_keeps_id_distinguishes_rejection_and_never_echoes_author_or_headers() {
    for status in [400, 401, 403, 404, 409, 413, 429, 500, 503] {
        let out = once("call", move |s, _, _| {
            respond(s, status, "application/json", b"DO_NOT_ECHO_ME")
        });
        let value = failure(&out, true, status >= 500);
        assert_eq!(out.status.code(), Some(if status == 401 { 3 } else { 1 }));
        assert!(value["operation_id"].is_string());
    }
}
#[test]
fn semantic_cli_ignores_proxy_and_does_not_follow_redirects() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    let worker = thread::spawn(move || {
        let (mut s, _) = listener.accept().unwrap();
        let (_, v) = request(&mut s);
        respond(
            &mut s,
            202,
            "application/json",
            record(v["call_id"].as_str().unwrap(), "queued")
                .to_string()
                .as_bytes(),
        );
    });
    let mut c = command();
    for name in [
        "HTTP_PROXY",
        "http_proxy",
        "HTTPS_PROXY",
        "https_proxy",
        "ALL_PROXY",
        "all_proxy",
    ] {
        c.env(name, "http://127.0.0.1:1");
    }
    c.env("NO_PROXY", "").env("no_proxy", "");
    let out = c.args(args("call", &url)).output().unwrap();
    worker.join().unwrap();
    assert!(out.status.success());
    let target = TcpListener::bind("127.0.0.1:0").unwrap();
    target.set_nonblocking(true).unwrap();
    let location = format!("http://{}", target.local_addr().unwrap());
    let out = once("call", move |s, _, _| {
        write!(s,"HTTP/1.1 307 Test\r\nLocation: {location}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n").unwrap();
    });
    failure(&out, true, true);
    assert!(target.accept().is_err());
}
#[test]
fn ambiguity_hints_use_read_only_current_state_and_never_retarget_or_resubmit() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    let worker = thread::spawn(move || {
        let (mut s, _) = listener.accept().unwrap();
        let (path, _) = request(&mut s);
        assert_eq!(path, "POST /api/v1/plugin-operations/list HTTP/1.1");
        respond(&mut s, 409, "application/json", b"{}");
        drop(s);
        let (mut s, _) = listener.accept().unwrap();
        let (path, body) = request(&mut s);
        assert_eq!(path, "GET /api/v1/state HTTP/1.1");
        assert!(body.is_null());
        let mut workspace =
            sodashitsu_domain::Workspace::single("/tmp".into(), "/bin/sh".into()).unwrap();
        let pane = &mut workspace.tabs[0].panes[0];
        pane.id = uuid::Uuid::parse_str(ID).unwrap();
        pane.content = sodashitsu_domain::PaneContent::App {
            binding: sodashitsu_domain::AppBinding {
                id: uuid::Uuid::parse_str(OTHER).unwrap(),
                extension_key: "user:app".into(),
            },
        };
        let instance = sodashitsu_domain::new_id().unwrap();
        let anchor = pane.id;
        workspace.tabs[0]
            .views
            .push(sodashitsu_domain::ViewBinding {
                id: instance,
                extension_key: "user:app".into(),
                view_id: "details".into(),
                target: sodashitsu_domain::ViewTarget::Pane,
                pane_id: anchor,
                placement: sodashitsu_domain::ViewPlacement::Right,
            });
        // Keep layout IDs coherent after choosing a deterministic pane prefix.
        let tab = &mut workspace.tabs[0];
        tab.layout = sodashitsu_domain::Layout::Pane { pane_id: anchor };
        tab.focused_pane_id = anchor;
        let doc = sodashitsu_domain::SessionDocument::new(sodashitsu_domain::Snapshot {
            saved_ms: 1,
            workspaces: vec![workspace],
            groups: vec![],
            focus: None,
        })
        .unwrap();
        respond(&mut s, 200, "application/json", &doc.to_json().unwrap());
        instance
    });
    let out = command().args(args("operations", &url)).output().unwrap();
    let other = worker.join().unwrap();
    let value = failure(&out, false, false);
    let ids = value["candidate_instance_ids"].as_array().unwrap();
    assert_eq!(ids.len(), 2);
    assert!(ids.contains(&json!(OTHER)) && ids.contains(&json!(other)));
}

#[test]
fn timeout_keeps_call_id_without_retry_or_claiming_the_operation_was_cancelled() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    let worker = thread::spawn(move || {
        let (mut s, _) = listener.accept().unwrap();
        let (path, v) = request(&mut s);
        assert_eq!(path, "POST /api/v1/plugin-operations/call HTTP/1.1");
        s.set_read_timeout(Some(Duration::from_secs(12))).unwrap();
        let mut byte = [0];
        let n = s.read(&mut byte);
        assert!(matches!(n, Ok(0) | Err(_)));
        v["call_id"].clone()
    });
    let started = Instant::now();
    let out = command().args(args("call", &url)).output().unwrap();
    let v = failure(&out, true, true);
    let actual = worker.join().unwrap();
    assert_eq!(v["operation_id"], actual);
    assert!(
        started.elapsed() >= Duration::from_secs(9) && started.elapsed() < Duration::from_secs(12)
    );
}
#[test]
fn malformed_input_and_noncanonical_session_do_not_contact_the_network() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    listener.set_nonblocking(true).unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    let mut prefix = args("call", &url);
    prefix[5] = "ABCDEF".into();
    let mut params = args("call", &url);
    params[7] = "{\"x\":1,\"x\":2}".into();
    for values in [prefix, params] {
        let out = command().args(values).output().unwrap();
        failure(&out, false, false);
        assert_eq!(out.status.code(), Some(2));
    }
    let out = command()
        .args(args("call", &url))
        .env("SODA_SESSION", "DO_NOT_ECHO_ME")
        .output()
        .unwrap();
    let v = failure(&out, true, false);
    assert!(v["operation_id"].is_string());
    assert_eq!(out.status.code(), Some(2));
    assert!(listener.accept().is_err());
}

#[test]
fn known_read_failure_never_claims_the_referenced_operation_was_not_executed() {
    for kind in 0..7 {
        let out = once("operation", move |s, _, _| match kind {
            0 => respond(s, 404, "application/json", b"{}"),
            1 => respond(s, 401, "application/json", b"{}"),
            2 => respond(s, 503, "application/json", b"{}"),
            3 => respond(s, 200, "application/json", b"{}"),
            4 => respond(
                s,
                200,
                "text/plain",
                record(ID, "succeeded").to_string().as_bytes(),
            ),
            5 => respond(
                s,
                200,
                "application/json",
                record(OTHER, "succeeded").to_string().as_bytes(),
            ),
            _ => {} // Actual connection close before a response.
        });
        let v = failure(&out, true, true);
        assert_eq!(v["operation_id"], ID);
    }
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    listener.set_nonblocking(true).unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    let out = command()
        .args(args("operation", &url))
        .env("SODA_SESSION", "DO_NOT_ECHO_ME")
        .output()
        .unwrap();
    let v = failure(&out, true, true);
    assert_eq!(v["operation_id"], ID);
    assert!(listener.accept().is_err());
}
