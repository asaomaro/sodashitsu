#![cfg(target_os = "linux")]

use sodashitsu_protocol::{
    agent_report::{Engine, Event, Source},
    pane_invocation::{
        CAPABILITY_ENV, Operation, PANE_ENV, RUN_ENV, Reply, Request, SOCKET_ENV, socket_name,
    },
    subagent_report::Event as ChildEvent,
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
const CHILD_START: &str = r#"{"hook_event_name":"SubagentStart","session_id":"parent-1","agent_id":"child_1","agent_type":"plugin:調査","cwd":"/never-send"}"#;
const CHILD_STOP: &str = r#"{"hook_event_name":"SubagentStop","session_id":"parent-1","agent_id":"child_1","agent_type":"plugin:調査","agent_transcript_path":"/never-send","last_assistant_message":""}"#;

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
        self.try_input(bytes).unwrap();
    }

    fn try_input(&mut self, bytes: &[u8]) -> io::Result<()> {
        self.0.stdin.take().unwrap().write_all(bytes)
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

#[test]
fn actual_claude_child_hooks_extract_identifiers_and_allow_the_exact_stop_limit() {
    let f = Fixture::new();
    let tail = "\"}";
    let stop_limit = 128 * 1024;
    let stop = format!(
        "{}{message}{tail}",
        CHILD_STOP.strip_suffix(tail).unwrap(),
        message = "x".repeat(stop_limit - CHILD_STOP.len()),
    );
    assert_eq!(stop.len(), stop_limit);
    for (payload, is_start) in [(CHILD_START, true), (stop.as_str(), false)] {
        let mut child = OwnedChild::start(&mut f.command("claude"));
        child.input(payload.as_bytes());
        let (mut socket, request) = f.request();
        let Operation::AgentReport(Event::Subagent { session, event }) = request.operation else {
            panic!("expected typed child report");
        };
        assert_eq!(session.as_str(), "parent-1");
        match event {
            ChildEvent::Start { id, kind } => {
                assert!(is_start);
                assert_eq!(id.as_str(), "child_1");
                assert_eq!(kind.as_str(), "plugin:調査");
            }
            ChildEvent::Stop { id } => {
                assert!(!is_start);
                assert_eq!(id.as_str(), "child_1");
            }
        }
        socket
            .write_all(&Reply::ReportAccepted(request.target).encode())
            .unwrap();
        drop(socket);
        child.assert_silent(Duration::from_secs(1));
    }
}

#[test]
fn child_hooks_reject_invalid_identifiers_engines_and_event_specific_input_sizes() {
    let f = Fixture::new();
    let padded = |input: &[u8], size| {
        let mut bytes = input.to_vec();
        bytes.resize(size, b' ');
        assert_eq!(bytes.len(), size);
        bytes
    };
    let oversized_start = padded(CHILD_START.as_bytes(), 32 * 1024 + 1);
    let oversized_parent = padded(START, 32 * 1024 + 1);
    let oversized_stop = padded(CHILD_STOP.as_bytes(), 128 * 1024 + 1);
    let invalid = CHILD_START.replace("child_1", "../child");
    for (engine, payload) in [
        ("claude", oversized_start.as_slice()),
        ("claude", oversized_parent.as_slice()),
        ("claude", oversized_stop.as_slice()),
        ("claude", invalid.as_bytes()),
        ("codex", CHILD_START.as_bytes()),
        ("codex", CHILD_STOP.as_bytes()),
        ("codex", oversized_start.as_slice()),
    ] {
        let mut child = OwnedChild::start(&mut f.command(engine));
        match child.try_input(payload) {
            Ok(()) => {}
            Err(error) if error.kind() == io::ErrorKind::BrokenPipe => {}
            Err(error) => panic!("hook stdin write failed: {error}"),
        }
        child.assert_silent(Duration::from_secs(1));
        f.assert_no_connect();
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
