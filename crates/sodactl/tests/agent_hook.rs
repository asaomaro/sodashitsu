#![cfg(target_os = "linux")]

use sodashitsu_protocol::{
    agent_report::{Engine, Event, Source},
    pane_invocation::{
        CAPABILITY_ENV, Operation, PANE_ENV, RUN_ENV, Reply, Request, SOCKET_ENV, socket_name,
    },
};
use std::{
    io::{self, BufRead, BufReader, Read, Write},
    os::{
        linux::net::SocketAddrExt,
        unix::net::{SocketAddr, UnixListener, UnixStream},
    },
    process::{Child, Command, Stdio},
    thread,
    time::{Duration, Instant},
};
use uuid::Uuid;

const CLI: &str = env!("CARGO_BIN_EXE_sodactl");
const START: &[u8] =
    br#"{"hook_event_name":"SessionStart","session_id":"thr_A-1","source":"resume","cwd":"/never-send","transcript_path":"/other-material","model":{"extra":"field"}}"#;

struct Fixture {
    listener: UnixListener,
    name: String,
}
impl Fixture {
    fn new() -> Self {
        let name = socket_name(sodashitsu_domain::new_id().unwrap());
        let address = SocketAddr::from_abstract_name(&name).unwrap();
        let listener = UnixListener::bind_addr(&address).unwrap();
        listener.set_nonblocking(true).unwrap();
        Self { listener, name }
    }

    fn command(&self, engine: &str) -> Command {
        let mut command = command(engine);
        command.envs([
            (SOCKET_ENV, self.name.clone()),
            (PANE_ENV, Uuid::from_u128(2).to_string()),
            (RUN_ENV, Uuid::from_u128(3).to_string()),
            (CAPABILITY_ENV, "ab".repeat(32)),
        ]);
        command
    }

    fn request(&self) -> (UnixStream, Request) {
        let deadline = Instant::now() + Duration::from_secs(2);
        let mut stream = loop {
            match self.listener.accept() {
                Ok((stream, _)) => break stream,
                Err(error) if error.kind() == io::ErrorKind::WouldBlock => {
                    assert!(Instant::now() < deadline, "CLI did not connect");
                    thread::sleep(Duration::from_millis(2));
                }
                Err(error) => panic!("private Unix accept failed: {error}"),
            }
        };
        stream.set_nonblocking(false).unwrap();
        stream
            .set_read_timeout(Some(Duration::from_secs(1)))
            .unwrap();
        let mut request = Vec::new();
        BufReader::new((&mut stream).take(1025))
            .read_until(b'\n', &mut request)
            .unwrap();
        assert!(
            !request
                .windows(b"never-send".len())
                .any(|part| part == b"never-send")
        );
        (
            stream,
            Request::parse(&request).expect("bounded canonical report"),
        )
    }

    fn assert_no_connect(&self) {
        assert!(
            matches!(self.listener.accept(), Err(error) if error.kind() == io::ErrorKind::WouldBlock)
        );
    }
}

fn command(engine: &str) -> Command {
    let mut command = Command::new(CLI);
    command
        .env_clear()
        .args(["agent", "report-hook", "--engine", engine])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    command
}

struct OwnedChild(Child);
impl OwnedChild {
    fn start(command: &mut Command) -> Self {
        Self(command.spawn().unwrap())
    }

    fn input(&mut self, bytes: &[u8]) {
        self.0.stdin.take().unwrap().write_all(bytes).unwrap();
    }

    fn assert_silent(&mut self, timeout: Duration) {
        let deadline = Instant::now() + timeout;
        let status = loop {
            if let Some(status) = self.0.try_wait().unwrap() {
                break status;
            }
            assert!(
                Instant::now() < deadline,
                "hook did not exit within its remaining deadline"
            );
            thread::sleep(Duration::from_millis(2));
        };
        assert!(status.success());
        let mut output = Vec::new();
        self.0
            .stdout
            .take()
            .unwrap()
            .read_to_end(&mut output)
            .unwrap();
        self.0
            .stderr
            .take()
            .unwrap()
            .read_to_end(&mut output)
            .unwrap();
        assert!(
            output.is_empty(),
            "well-formed hook invocation must be silent"
        );
    }
}
impl Drop for OwnedChild {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

#[test]
fn actual_hook_extracts_only_supported_fields_and_accepts_the_exact_input_budget() {
    let f = Fixture::new();
    let mut child = OwnedChild::start(&mut f.command("codex"));
    let mut payload = START.to_vec();
    payload.resize(32 * 1024, b' ');
    child.input(&payload);
    let (mut socket, request) = f.request();
    assert!(matches!(
        request.operation,
        Operation::AgentReport(Event::Start { engine: Engine::Codex, source: Source::Resume, session })
            if session.as_str() == "thr_A-1"
    ));
    socket
        .write_all(&Reply::ReportAccepted(request.target).encode())
        .unwrap();
    drop(socket);
    child.assert_silent(Duration::from_secs(1));

    let mut child = OwnedChild::start(&mut f.command("claude"));
    child.input(
        br#"{"hook_event_name":"SessionEnd","session_id":"at_end","reason":"prompt_input_exit"}"#,
    );
    let (mut socket, request) = f.request();
    assert!(matches!(
        request.operation,
        Operation::AgentReport(Event::End { engine: Engine::Claude, session })
            if session.as_str() == "at_end"
    ));
    socket
        .write_all(&Reply::ReportAccepted(request.target).encode())
        .unwrap();
    drop(socket);
    child.assert_silent(Duration::from_secs(1));
}

#[test]
fn bad_hook_material_is_silent_without_connecting_or_switching_authentication() {
    let f = Fixture::new();
    let mut oversized = START.to_vec();
    oversized.resize(32 * 1024 + 1, b' ');
    for data in [
        oversized.as_slice(),
        b"{",
        br#"{"hook_event_name":"SessionStart","session_id":"valid","source":"resume","source":"startup"}"#,
        br#"{"hook_event_name":"SessionStart","session_id":"valid","source":"invalid"}"#,
        br#"{"hook_event_name":"SessionEnd","session_id":"../not-an-id"}"#,
        br#"{"hook_event_name":"SessionEnd","session_id":"valid"} {}"#,
        br#"{"hook_event_name":"Other","session_id":"valid"}"#,
    ] {
        let mut child = OwnedChild::start(&mut f.command("codex"));
        child.input(data);
        child.assert_silent(Duration::from_secs(1));
        f.assert_no_connect();
    }
    let mut child = OwnedChild::start(command("codex").env("SODA_SESSION", "generic-session"));
    let open_input = child.0.stdin.take().unwrap();
    child.assert_silent(Duration::from_millis(350));
    drop(open_input);

    let invalid = f.command("bogus").output().unwrap();
    assert_eq!(invalid.status.code(), Some(2));
    assert!(invalid.stdout.is_empty());
}

#[test]
fn one_deadline_spans_slow_stdin_and_a_peer_that_keeps_its_reply_open() {
    let f = Fixture::new();
    let mut child = OwnedChild::start(&mut f.command("codex"));
    thread::sleep(Duration::from_millis(300));
    child.input(START);
    let (mut socket, request) = f.request();
    assert!(matches!(request.operation, Operation::AgentReport(_)));
    // Even a complete, correlated JSON line only counts when the response
    // stream closes. Delay the close beyond the original remaining deadline.
    socket
        .write_all(&Reply::ReportAccepted(request.target).encode())
        .unwrap();
    child.assert_silent(Duration::from_millis(375));
    drop(socket);

    let mut child = OwnedChild::start(&mut f.command("codex"));
    let mut input = child.0.stdin.take().unwrap();
    input.write_all(b"{").unwrap();
    child.assert_silent(Duration::from_secs(1));
    drop(input);
    f.assert_no_connect();
}
