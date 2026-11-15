use std::{
    io::{Read, Write},
    net::{TcpListener, TcpStream},
    process::{Command, Output},
    time::Duration,
};

#[test]
fn noncanonical_environment_and_set_cookie_secrets_are_rejected() {
    use std::sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    };
    let invalid = "A".repeat(42) + "B";
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();
    listener.set_nonblocking(true).unwrap();
    let done = Arc::new(AtomicBool::new(false));
    let stop = done.clone();
    let worker = std::thread::spawn(move || {
        while !stop.load(Ordering::SeqCst) {
            match listener.accept() {
                Ok((mut stream, _)) => {
                    headers(&mut stream);
                    stream.write_all(b"HTTP/1.1 401 Unauthorized\r\nContent-Length: 0\r\nConnection: close\r\n\r\n").unwrap();
                    return true;
                }
                Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                    std::thread::sleep(Duration::from_millis(1))
                }
                Err(error) => panic!("{error}"),
            }
        }
        false
    });
    let output = command()
        .args(["state", "--url", &format!("http://{address}")])
        .env("SODA_SESSION", &invalid)
        .output()
        .unwrap();
    done.store(true, Ordering::SeqCst);
    let contacted = worker.join().unwrap();
    assert_failure(output, 2);
    assert!(!contacted);

    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();
    let worker = std::thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        headers(&mut stream);
        let body = r#"{"authenticated":true}"#;
        write!(stream, "HTTP/1.1 200 OK\r\nSet-Cookie: soda_rust_session={invalid}; HttpOnly\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",body.len()).unwrap();
    });
    assert_failure(
        command()
            .args(["login", "--url", &format!("http://{address}")])
            .env("SODA_TOKEN", "A".repeat(43))
            .output()
            .unwrap(),
        1,
    );
    worker.join().unwrap();
}

fn command() -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_sodactl"));
    command.env_remove("SODA_TOKEN").env_remove("SODA_SESSION");
    command
}
fn assert_failure(output: Output, code: i32) {
    assert_eq!(output.status.code(), Some(code));
    assert!(output.stdout.is_empty());
    let error: serde_json::Value = serde_json::from_slice(&output.stderr).unwrap();
    assert!(error["error"]["name"].is_string());
    assert!(!String::from_utf8_lossy(&output.stderr).contains("DO_NOT_ECHO_ME"));
}
fn headers(stream: &mut TcpStream) {
    stream
        .set_read_timeout(Some(Duration::from_secs(2)))
        .unwrap();
    stream
        .set_write_timeout(Some(Duration::from_secs(2)))
        .unwrap();
    let mut request = Vec::new();
    let mut byte = [0];
    while !request.ends_with(b"\r\n\r\n") {
        assert!(request.len() < 16384);
        assert_eq!(stream.read(&mut byte).unwrap(), 1);
        request.push(byte[0]);
    }
    let length = std::str::from_utf8(&request)
        .unwrap()
        .lines()
        .filter_map(|line| line.split_once(':'))
        .find(|(name, _)| name.eq_ignore_ascii_case("content-length"))
        .map_or(0, |(_, value)| value.trim().parse::<usize>().unwrap());
    assert!(length <= 8192);
    stream.read_exact(&mut vec![0; length]).unwrap();
}
#[test]
fn endpoint_and_environment_validation_never_echo_credentials() {
    for url in [
        "https://127.0.0.1:9",
        "http://attacker.test:9",
        "http://127.0.0.1:0",
        "http://DO_NOT_ECHO_ME@127.0.0.1:9",
        "http://127.0.0.1:9/path",
        "http://127.0.0.1:9/?token=DO_NOT_ECHO_ME",
        "http://127.0.0.1:9/#DO_NOT_ECHO_ME",
        "http://[2001:db8::1]:9",
    ] {
        assert_failure(command().args(["state", "--url", url]).output().unwrap(), 2);
    }
    for action in ["login", "state", "session", "logout"] {
        assert_failure(
            command()
                .args([action, "--url", "http://127.0.0.1:9"])
                .output()
                .unwrap(),
            2,
        );
    }
    assert_failure(
        command()
            .args(["state", "--url", "http://127.0.0.1:9"])
            .env("SODA_SESSION", "DO_NOT_ECHO_ME")
            .output()
            .unwrap(),
        2,
    );
}
#[test]
fn login_does_not_follow_redirects_to_another_listener() {
    let first = TcpListener::bind("127.0.0.1:0").unwrap();
    let first_address = first.local_addr().unwrap();
    let second = TcpListener::bind("127.0.0.1:0").unwrap();
    let second_address = second.local_addr().unwrap();
    second.set_nonblocking(true).unwrap();
    let worker = std::thread::spawn(move || {
        let (mut stream, _) = first.accept().unwrap();
        headers(&mut stream);
        let response = format!(
            "HTTP/1.1 302 Found\r\nLocation: http://{second_address}/\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
        );
        stream.write_all(response.as_bytes()).unwrap();
    });
    assert_failure(
        command()
            .args(["login", "--url", &format!("http://{first_address}")])
            .env("SODA_TOKEN", "A".repeat(43))
            .output()
            .unwrap(),
        1,
    );
    worker.join().unwrap();
    assert_eq!(
        second.accept().unwrap_err().kind(),
        std::io::ErrorKind::WouldBlock
    );
}
#[test]
fn oversized_declared_or_streamed_responses_are_closed_before_waiting_for_the_body_end() {
    for chunked in [false, true] {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        let worker = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            headers(&mut stream);
            if chunked {
                stream.write_all(b"HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nTransfer-Encoding: chunked\r\n\r\n").unwrap();
                let payload = vec![b'x'; 65536];
                for _ in 0..65 {
                    if stream
                        .write_all(b"10000\r\n")
                        .and_then(|_| stream.write_all(&payload))
                        .and_then(|_| stream.write_all(b"\r\n"))
                        .is_err()
                    {
                        break;
                    }
                }
                // No terminal chunk: a client without a cumulative cap waits for more.
            } else {
                stream.write_all(b"HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: 10000000\r\n\r\n").unwrap();
            }
            let mut byte = [0];
            match stream.read(&mut byte) {
                Ok(0) => true,
                Err(error) => matches!(
                    error.kind(),
                    std::io::ErrorKind::ConnectionReset
                        | std::io::ErrorKind::ConnectionAborted
                        | std::io::ErrorKind::BrokenPipe
                ),
                _ => false,
            }
        });
        assert_failure(
            command()
                .args(["state", "--url", &format!("http://{address}")])
                .env("SODA_SESSION", "A".repeat(43))
                .output()
                .unwrap(),
            1,
        );
        assert!(
            worker.join().unwrap(),
            "client waited for body completion instead of enforcing its byte cap"
        );
    }
}

#[test]
fn tls_ca_options_are_explicit_bounded_and_cannot_disable_verification() {
    for extra in [
        vec!["--ca-file", "relative"],
        vec!["--insecure", "true"],
        vec!["--ca-file"],
        vec!["--ca-file", "/tmp/absent", "--ca-file", "/tmp/absent"],
    ] {
        let mut args = vec!["state", "--url", "https://localhost:9"];
        args.extend(extra);
        assert_failure(
            command()
                .args(args)
                .env("SODA_SESSION", "A".repeat(43))
                .output()
                .unwrap(),
            2,
        );
    }
}
