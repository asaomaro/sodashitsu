//! Closed Muse MSP operations. The caller owns physical capacity until return.
use crate::runtime::child_group::{ChildGroup, wait_for_group};
#[cfg(unix)]
use nix::{
    fcntl::{FcntlArg, OFlag, fcntl},
    poll::{PollFd, PollFlags, PollTimeout, poll},
};
use serde_json::{Value, json};
use sodashitsu_persist::operation::Context;
#[cfg(windows)]
use std::os::windows::process::CommandExt;
#[cfg(unix)]
use std::os::{fd::AsFd, unix::process::CommandExt};
use std::{
    io::{self, Read, Write},
    path::Path,
    process::{Command, Stdio},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};
use uuid::Uuid;

const MAX_STDOUT: usize = 8 * 1024 * 1024;
const MAX_STDERR: usize = 16 * 1024;
const TICK: Duration = Duration::from_millis(20);
const GRACE: Duration = Duration::from_millis(200);

#[derive(Debug)]
pub(in crate::runtime) enum ForkResult {
    Complete(Uuid),
    NotStarted,
    Rejected,
    Unknown,
}
#[derive(Clone, Copy)]
enum Operation {
    View,
    Read,
    Fork { command_id: Uuid },
}
#[derive(Debug)]
enum Failure {
    Io,
    Cancelled,
    Protocol,
    Limit,
    Provider,
}

/// The data home is supplied by the configured Sources, never by an RPC.
/// `executable` is the fixed, caller-verified Muse executable.
pub(in crate::runtime) fn view_child_effort(
    ctx: &Context,
    search: &std::ffi::OsStr,
    data_home: &Path,
    child: &str,
) -> Option<&'static str> {
    let child = canonical_id(child)?;
    let private = tempfile::Builder::new()
        .prefix("soda-muse-view-")
        .tempdir()
        .ok()?;
    let config = private.path().join("config");
    std::fs::create_dir(&config).ok()?;
    std::fs::create_dir(config.join("muse")).ok()?;
    let deadline = Instant::now() + Duration::from_secs(1);
    let cancel =
        sodashitsu_tasks::Cancellation::new(deadline.checked_duration_since(Instant::now())?)
            .ok()?;
    let launcher = sodashitsu_tasks::InitialLaunch::interactive(
        private.path(),
        sodashitsu_protocol::agent_kind::AgentKind::Muse,
        search,
        &cancel,
    )
    .ok()?;
    launcher.revalidate(search, &cancel).ok()?;
    ctx.ensure_live().ok()?;
    let result = exchange(
        ctx,
        launcher.program(),
        data_home,
        launcher.cwd(),
        Some(&config),
        &child,
        Operation::View,
        deadline,
        None,
    )
    .ok()?;
    child_effort(&result, &child)
}
pub(in crate::runtime) fn read_insight_tools(
    ctx: &Context,
    search: &std::ffi::OsStr,
    home: &Path,
    session: &sodashitsu_protocol::agent_report::MuseSessionId,
    remaining: Duration,
) -> Option<sodashitsu_agent_usage::insights::MuseProjection> {
    let private = tempfile::Builder::new()
        .prefix("soda-muse-insights-")
        .tempdir()
        .ok()?;
    let config = private.path().join("config");
    std::fs::create_dir(&config).ok()?;
    std::fs::create_dir(config.join("muse")).ok()?;
    let limit = remaining.min(Duration::from_millis(1200));
    let deadline = Instant::now().checked_add(limit)?;
    let cancel = sodashitsu_tasks::Cancellation::new(limit).ok()?;
    let launcher = sodashitsu_tasks::InitialLaunch::interactive(
        private.path(),
        sodashitsu_protocol::agent_kind::AgentKind::Muse,
        search,
        &cancel,
    )
    .ok()?;
    launcher.revalidate(search, &cancel).ok()?;
    ctx.ensure_live().ok()?;
    let projection = match exchange(
        ctx,
        launcher.program(),
        home,
        launcher.cwd(),
        Some(&config),
        session.as_str(),
        Operation::Read,
        deadline,
        None,
    ) {
        Ok(value) => sodashitsu_agent_usage::insights::muse_projection(session, &value),
        Err(_) => sodashitsu_agent_usage::insights::MuseProjection {
            tools: Vec::new(),
            limited: true,
        },
    };
    Some(projection)
}
fn child_effort(result: &Value, child: &str) -> Option<&'static str> {
    let events = result.get("events")?.as_array()?;
    let mut last = None;
    for event in events {
        if event.get("method").and_then(Value::as_str) != Some("session/reasoningEffortChanged")
            || event.pointer("/params/sessionId").and_then(Value::as_str) != Some(child)
        {
            continue;
        }
        last = Some(
            match event
                .pointer("/params/reasoningEffort")
                .and_then(Value::as_str)
            {
                Some("none") => Some("none"),
                Some("minimal") => Some("minimal"),
                Some("low") => Some("low"),
                Some("medium") => Some("medium"),
                Some("high") => Some("high"),
                Some("xhigh") => Some("xhigh"),
                Some("max") => Some("max"),
                Some("ultra") => Some("ultra"),
                _ => None,
            },
        );
    }
    last.flatten()
}

/// `gate` performs its closure under the existing report/run/connection guard.
/// It must not call the closure more than once and must not wait for readiness.
pub(in crate::runtime) fn fork_once(
    ctx: &Context,
    executable: &Path,
    data_home: &Path,
    cwd: &Path,
    parent: &str,
    gate: impl FnOnce(&mut dyn FnMut() -> io::Result<usize>) -> io::Result<usize>,
) -> ForkResult {
    if sodashitsu_protocol::agent_report::MuseSessionId::parse(parent).is_none() {
        return ForkResult::NotStarted;
    }
    let Some(parent) = canonical_id(parent) else {
        return ForkResult::NotStarted;
    };
    let Some(command_id) = command_id() else {
        return ForkResult::NotStarted;
    };
    let mut sent = false;
    let deadline = Instant::now() + Duration::from_secs(10);
    let result = exchange(
        ctx,
        executable,
        data_home,
        cwd,
        None,
        &parent,
        Operation::Fork { command_id },
        deadline,
        Some((&mut sent, Box::new(gate))),
    );
    match result {
        Ok(result) => {
            let Some(session) = result.get("session") else {
                return ForkResult::Unknown;
            };
            let Some(id) = session
                .get("sessionId")
                .and_then(Value::as_str)
                .and_then(sodashitsu_protocol::agent_report::MuseSessionId::parse)
            else {
                return ForkResult::Unknown;
            };
            let Some(uuid) = Uuid::parse_str(id.as_str()).ok() else {
                return ForkResult::Unknown;
            };
            let original = Uuid::parse_str(&parent).expect("canonical parent");
            let origin = &session["forkedFrom"];
            if uuid == original
                || origin["sessionId"]
                    .as_str()
                    .and_then(|s| Uuid::parse_str(s).ok())
                    != Some(original)
                || origin["commandId"]
                    .as_str()
                    .and_then(|s| Uuid::parse_str(s).ok())
                    != Some(command_id)
            {
                return ForkResult::Unknown;
            }
            ForkResult::Complete(uuid)
        }
        Err(Failure::Provider) if sent => ForkResult::Rejected,
        Err(_) if sent => ForkResult::Unknown,
        Err(_) => ForkResult::NotStarted,
    }
}
fn canonical_id(value: &str) -> Option<String> {
    let id = Uuid::parse_str(value).ok()?;
    (!id.is_nil() && id.to_string().eq_ignore_ascii_case(value)).then(|| value.to_owned())
}
fn command_id() -> Option<Uuid> {
    let ms = u64::try_from(
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .ok()?
            .as_millis(),
    )
    .ok()?;
    if ms >= (1u64 << 48) {
        return None;
    }
    let mut bytes = *Uuid::new_v4().as_bytes();
    bytes[..6].copy_from_slice(&ms.to_be_bytes()[2..]);
    bytes[6] = (bytes[6] & 0x0f) | 0x70;
    bytes[8] = (bytes[8] & 0x3f) | 0x80;
    Some(Uuid::from_bytes(bytes))
}
type Gate<'a> = Box<dyn FnOnce(&mut dyn FnMut() -> io::Result<usize>) -> io::Result<usize> + 'a>;
fn exchange(
    ctx: &Context,
    executable: &Path,
    data_home: &Path,
    cwd: &Path,
    config: Option<&Path>,
    session: &str,
    operation: Operation,
    deadline: Instant,
    mut authorization: Option<(&mut bool, Gate<'_>)>,
) -> Result<Value, Failure> {
    if !executable.is_absolute() || !data_home.is_absolute() || !cwd.is_absolute() {
        return Err(Failure::Io);
    }
    let mut command = Command::new(executable);
    command.arg("serve");
    if config.is_some() {
        command.args(["--provider", "echo", "--preset", "empty"]);
    }
    command
        .args(["--disable-shell", "--disable-write"])
        .current_dir(cwd)
        .env("XDG_DATA_HOME", data_home)
        .env("MUSE_NO_AUTO_UPDATE", "1")
        .env("MUSE_LOGIN", "0");
    if let Some(config) = config {
        command.env("XDG_CONFIG_HOME", config);
    }
    for (key, _) in std::env::vars_os() {
        if key.to_string_lossy().starts_with("SODA_")
            || key.to_string_lossy().starts_with("SODACTL_")
        {
            command.env_remove(key);
        }
    }
    command
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    #[cfg(unix)]
    command.process_group(0);
    #[cfg(windows)]
    command.creation_flags(0x0800_0000);
    live(ctx, deadline)?;
    let child = command.spawn().map_err(|_| Failure::Io)?;
    let mut group = ChildGroup::new(child);
    let result = (|| {
        let mut input = group.take_stdin().ok_or(Failure::Io)?;
        let output = group.take_stdout().ok_or(Failure::Io)?;
        let errors = group.take_stderr().ok_or(Failure::Io)?;
        #[cfg(unix)]
        for fd in [input.as_fd(), output.as_fd(), errors.as_fd()] {
            fcntl(fd, FcntlArg::F_SETFL(OFlag::O_NONBLOCK)).map_err(|_| Failure::Io)?;
        }
        let mut pipes = PipePoller::new(output, errors);
        let first = line(
            json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{"clientInfo":{"name":"sodashitsu","version":"1.0.0"},"capabilities":{"userInputDialogs":false}}}),
        );
        write_all(ctx, deadline, &mut input, &first)?;
        let mut pending = Vec::new();
        let mut stdout = 0usize;
        let mut stderr = 0usize;
        let mut stage = 0u8;
        let mut answer = None;
        let mut pre_request_lines = 0usize;
        loop {
            live(ctx, deadline)?;
            let eof = pipes.poll_into(&mut pending, &mut stdout, &mut stderr)?;
            while let Some(end) = pending.iter().position(|b| *b == b'\n') {
                let raw: Vec<u8> = pending.drain(..=end).collect();
                let row: Value =
                    serde_json::from_slice(&raw[..end]).map_err(|_| Failure::Protocol)?;
                if row.get("jsonrpc").and_then(Value::as_str) != Some("2.0") {
                    return Err(Failure::Protocol);
                }
                if pre_request_lines > 0 {
                    pre_request_lines -= 1;
                    if row.get("id").is_some()
                        || row.get("method").and_then(Value::as_str).is_none()
                    {
                        return Err(Failure::Protocol);
                    }
                    continue;
                }
                let Some(id) = row.get("id") else { continue };
                if stage == 0 && id.as_u64() == Some(1) {
                    // Bytes already received cannot be an answer to ID 2,
                    // whose request has not yet been sent.
                    pre_request_lines = pending.iter().filter(|b| **b == b'\n').count()
                        + usize::from(!pending.is_empty() && pending.last() != Some(&b'\n'));
                    if row.get("error").is_some()
                        || !row.get("result").is_some_and(Value::is_object)
                    {
                        return Err(Failure::Provider);
                    }
                    write_all(
                        ctx,
                        deadline,
                        &mut input,
                        &line(json!({"jsonrpc":"2.0","method":"initialized","params":{}})),
                    )?;
                    let request = match operation {
                        Operation::View => line(
                            json!({"jsonrpc":"2.0","id":2,"method":"view/page","params":{"sessionId":session,"direction":"backward","limit":256,"maxBytes":262144}}),
                        ),
                        Operation::Read => line(
                            json!({"jsonrpc":"2.0","id":2,"method":"session/read","params":{"sessionId":session,"excludeItems":false}}),
                        ),
                        Operation::Fork { command_id } => line(
                            json!({"jsonrpc":"2.0","id":2,"method":"session/fork","params":{"sessionId":session,"commandId":command_id,"excludeItems":true}}),
                        ),
                    };
                    if let Some((sent, gate)) = authorization.take() {
                        wait_writable(ctx, deadline, &input)?;
                        let mut called = false;
                        let mut once = || {
                            if called {
                                return Err(io::Error::other("duplicate fork write"));
                            }
                            called = true;
                            if live(ctx, deadline).is_err() {
                                return Err(io::Error::new(
                                    io::ErrorKind::TimedOut,
                                    "operation expired",
                                ));
                            }
                            *sent = true;
                            input.write(&request)
                        };
                        let n = gate(&mut once).map_err(|_| Failure::Io)?;
                        drop(once);
                        if !called || n != request.len() {
                            return Err(Failure::Io);
                        }
                    } else {
                        write_all(ctx, deadline, &mut input, &request)?;
                    }
                    stage = 1;
                } else if stage == 1 && id.as_u64() == Some(2) {
                    if row.get("error").is_some() {
                        return Err(Failure::Provider);
                    }
                    answer = Some(
                        row.get("result")
                            .filter(|v| v.is_object())
                            .cloned()
                            .ok_or(Failure::Protocol)?,
                    );
                    stage = 2;
                } else {
                    return Err(Failure::Protocol);
                }
            }
            if let Some(value) = answer.take() {
                return Ok(value);
            }
            if eof {
                return Err(Failure::Io);
            }
        }
    })();
    let _ = group.terminate_gracefully();
    let until = Instant::now() + GRACE;
    while Instant::now() < until {
        if group.exited().unwrap_or(true) {
            break;
        }
        std::thread::sleep(TICK);
    }
    let settled = group
        .finish_after_group(wait_for_group)
        .map_err(|_| Failure::Io);
    match (result, settled) {
        (Ok(value), Ok(_)) => Ok(value),
        (Err(error), _) => Err(error),
        (_, Err(error)) => Err(error),
    }
}
fn line(v: Value) -> Vec<u8> {
    let mut out = serde_json::to_vec(&v).expect("fixed JSON");
    out.push(b'\n');
    out
}
fn live(ctx: &Context, deadline: Instant) -> Result<(), Failure> {
    ctx.ensure_live().map_err(|_| Failure::Cancelled)?;
    if Instant::now() >= deadline {
        Err(Failure::Cancelled)
    } else {
        Ok(())
    }
}
#[cfg(unix)]
struct PipePoller {
    output: std::process::ChildStdout,
    errors: std::process::ChildStderr,
}

#[cfg(unix)]
impl PipePoller {
    fn new(output: std::process::ChildStdout, errors: std::process::ChildStderr) -> Self {
        Self { output, errors }
    }

    fn poll_into(
        &mut self,
        pending: &mut Vec<u8>,
        stdout: &mut usize,
        stderr: &mut usize,
    ) -> Result<bool, Failure> {
        let mut bytes = [0u8; 8192];
        let mut fds = [
            PollFd::new(self.output.as_fd(), PollFlags::POLLIN),
            PollFd::new(self.errors.as_fd(), PollFlags::POLLIN),
        ];
        match poll(&mut fds, PollTimeout::from(20u16)) {
            Ok(_) | Err(nix::errno::Errno::EINTR) => {}
            Err(_) => return Err(Failure::Io),
        }
        loop {
            match self.errors.read(&mut bytes) {
                Ok(0) => break,
                Ok(n) => {
                    *stderr = stderr.saturating_add(n);
                    if *stderr > MAX_STDERR {
                        return Err(Failure::Limit);
                    }
                }
                Err(e)
                    if matches!(
                        e.kind(),
                        io::ErrorKind::WouldBlock | io::ErrorKind::Interrupted
                    ) =>
                {
                    break;
                }
                Err(_) => return Err(Failure::Io),
            }
        }
        let mut eof = false;
        loop {
            match self.output.read(&mut bytes) {
                Ok(0) => {
                    eof = true;
                    break;
                }
                Ok(n) => {
                    *stdout = stdout.saturating_add(n);
                    if *stdout > MAX_STDOUT {
                        return Err(Failure::Limit);
                    }
                    pending.extend_from_slice(&bytes[..n]);
                }
                Err(e) if e.kind() == io::ErrorKind::WouldBlock => break,
                Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
                Err(_) => return Err(Failure::Io),
            }
        }
        Ok(eof)
    }
}

#[cfg(not(unix))]
enum PipeEvent {
    Stdout(Vec<u8>),
    StdoutEof,
    Stderr(usize),
    IoError,
}

#[cfg(not(unix))]
struct PipePoller {
    rx: std::sync::mpsc::Receiver<PipeEvent>,
}

#[cfg(not(unix))]
impl PipePoller {
    fn new(mut output: std::process::ChildStdout, mut errors: std::process::ChildStderr) -> Self {
        let (tx, rx) = std::sync::mpsc::channel();
        let tx_err = tx.clone();
        std::thread::spawn(move || {
            let mut buf = [0u8; 8192];
            let mut total = 0usize;
            loop {
                match errors.read(&mut buf) {
                    Ok(0) => break,
                    Ok(n) => {
                        total = total.saturating_add(n);
                        if tx_err.send(PipeEvent::Stderr(n)).is_err() || total > MAX_STDERR {
                            break;
                        }
                    }
                    Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
                    Err(_) => {
                        let _ = tx_err.send(PipeEvent::IoError);
                        break;
                    }
                }
            }
        });
        std::thread::spawn(move || {
            let mut buf = [0u8; 8192];
            let mut total = 0usize;
            loop {
                match output.read(&mut buf) {
                    Ok(0) => {
                        let _ = tx.send(PipeEvent::StdoutEof);
                        break;
                    }
                    Ok(n) => {
                        total = total.saturating_add(n);
                        if tx.send(PipeEvent::Stdout(buf[..n].to_vec())).is_err()
                            || total > MAX_STDOUT
                        {
                            break;
                        }
                    }
                    Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
                    Err(_) => {
                        let _ = tx.send(PipeEvent::IoError);
                        break;
                    }
                }
            }
        });
        Self { rx }
    }

    fn poll_into(
        &mut self,
        pending: &mut Vec<u8>,
        stdout: &mut usize,
        stderr: &mut usize,
    ) -> Result<bool, Failure> {
        let mut eof = false;
        match self.rx.recv_timeout(TICK) {
            Ok(ev) => {
                let mut cur = Some(ev);
                while let Some(event) = cur {
                    match event {
                        PipeEvent::Stdout(chunk) => {
                            *stdout = stdout.saturating_add(chunk.len());
                            if *stdout > MAX_STDOUT {
                                return Err(Failure::Limit);
                            }
                            pending.extend_from_slice(&chunk);
                        }
                        PipeEvent::StdoutEof => eof = true,
                        PipeEvent::Stderr(n) => {
                            *stderr = stderr.saturating_add(n);
                            if *stderr > MAX_STDERR {
                                return Err(Failure::Limit);
                            }
                        }
                        PipeEvent::IoError => return Err(Failure::Io),
                    }
                    cur = self.rx.try_recv().ok();
                }
            }
            Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {}
            Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => eof = true,
        }
        Ok(eof)
    }
}

#[cfg(unix)]
fn wait_writable(ctx: &Context, deadline: Instant, pipe: &impl AsFd) -> Result<(), Failure> {
    loop {
        live(ctx, deadline)?;
        let mut fds = [PollFd::new(pipe.as_fd(), PollFlags::POLLOUT)];
        match poll(&mut fds, PollTimeout::from(20u16)) {
            Ok(0) | Err(nix::errno::Errno::EINTR) => {}
            Ok(_) => return Ok(()),
            Err(_) => return Err(Failure::Io),
        }
    }
}
#[cfg(not(unix))]
fn wait_writable(ctx: &Context, deadline: Instant, _pipe: &impl Write) -> Result<(), Failure> {
    live(ctx, deadline)
}
#[cfg(unix)]
fn write_all(
    ctx: &Context,
    deadline: Instant,
    pipe: &mut (impl Write + AsFd),
    mut bytes: &[u8],
) -> Result<(), Failure> {
    while !bytes.is_empty() {
        wait_writable(ctx, deadline, pipe)?;
        match pipe.write(bytes) {
            Ok(0) => return Err(Failure::Io),
            Ok(n) => bytes = &bytes[n..],
            Err(e)
                if matches!(
                    e.kind(),
                    io::ErrorKind::WouldBlock | io::ErrorKind::Interrupted
                ) => {}
            Err(_) => return Err(Failure::Io),
        }
    }
    Ok(())
}
#[cfg(not(unix))]
fn write_all(
    ctx: &Context,
    deadline: Instant,
    pipe: &mut impl Write,
    mut bytes: &[u8],
) -> Result<(), Failure> {
    while !bytes.is_empty() {
        live(ctx, deadline)?;
        match pipe.write(bytes) {
            Ok(0) => return Err(Failure::Io),
            Ok(n) => bytes = &bytes[n..],
            Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
            Err(_) => return Err(Failure::Io),
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_last_matching_effort_is_used() {
        let id = "01991c52-9c00-7000-8000-000000000001";
        let event = |id: &str, effort: Value| json!({"method":"session/reasoningEffortChanged","params":{"sessionId":id,"reasoningEffort":effort}});
        assert_eq!(
            child_effort(
                &json!({"events":[event(id,json!("high")),event("other",json!("low"))]}),
                id
            ),
            Some("high")
        );
        assert_eq!(
            child_effort(
                &json!({"events":[event(id,json!("high")),event(id,json!("unsupported"))]}),
                id
            ),
            None
        );
        assert_eq!(child_effort(&json!({"events":[]}), id), None);
    }
    #[tokio::test]
    async fn rpc_order_and_utf8_chunking_are_checked() {
        use sodashitsu_persist::operation::{OperationPool, Outcome};
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let script = dir.path().join("muse");
        std::fs::write(&script,r##"#!/usr/bin/python3
import json,sys,time
first=json.loads(sys.stdin.readline())
assert first['id']==1
notification=json.dumps({'jsonrpc':'2.0','method':'session/notice','params':{'note':'日本'}},ensure_ascii=False).encode()+b'\n'
cut=notification.index('日'.encode())+1
sys.stdout.buffer.write((json.dumps({'jsonrpc':'2.0','id':1,'result':{}})+'\n').encode()+notification[:cut]);sys.stdout.buffer.flush();time.sleep(.03)
sys.stdout.buffer.write(notification[cut:]);sys.stdout.buffer.flush()
assert json.loads(sys.stdin.readline())['method']=='initialized'
assert json.loads(sys.stdin.readline())['method']=='view/page'
row=json.dumps({'jsonrpc':'2.0','id':2,'result':{'note':'日本','events':[{'method':'session/reasoningEffortChanged','params':{'sessionId':'22222222-2222-4222-8222-222222222222','reasoningEffort':'high'}}]}},ensure_ascii=False).encode()+b'\n'
cut=row.index('日'.encode())+1
for chunk in (row[:cut],row[cut:]): sys.stdout.buffer.write(chunk);sys.stdout.buffer.flush();time.sleep(.01)
"##).unwrap();
        std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o700)).unwrap();
        let root = dir.path().to_owned();
        let executable = script.clone();
        let outcome = OperationPool::new()
            .start(Duration::from_secs(4), move |ctx| {
                Ok(exchange(
                    ctx,
                    &executable,
                    &root,
                    &root,
                    Some(&root),
                    "22222222-2222-4222-8222-222222222222",
                    Operation::View,
                    Instant::now() + Duration::from_secs(2),
                    None,
                )
                .ok())
            })
            .unwrap()
            .wait()
            .await;
        let Outcome::Finished(Ok(Some(result))) = outcome else {
            panic!("fixture failed")
        };
        assert_eq!(
            child_effort(&result, "22222222-2222-4222-8222-222222222222"),
            Some("high")
        );
    }
    #[tokio::test]
    async fn insight_read_uses_fixed_request_and_checked_projection() {
        use sodashitsu_persist::operation::{OperationPool, Outcome};
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let script = dir.path().join("muse");
        std::fs::write(&script, r##"#!/usr/bin/python3
import json,sys
assert json.loads(sys.stdin.readline())['method']=='initialize'
print(json.dumps({'jsonrpc':'2.0','id':1,'result':{}}),flush=True)
assert json.loads(sys.stdin.readline())['method']=='initialized'
r=json.loads(sys.stdin.readline()); assert r['method']=='session/read' and r['params']['excludeItems'] is False
print(json.dumps({'jsonrpc':'2.0','id':2,'result':{'session':{'sessionId':r['params']['sessionId']},'history':{'mode':'inline','items':[]}}}),flush=True)
"##).unwrap();
        std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o700)).unwrap();
        let root = dir.path().to_owned();
        let outcome = OperationPool::new()
            .start(Duration::from_secs(4), move |ctx| {
                let value = exchange(
                    ctx,
                    &script,
                    &root,
                    &root,
                    Some(&root),
                    "01991b28-c400-7000-8000-000000000001",
                    Operation::Read,
                    Instant::now() + Duration::from_secs(2),
                    None,
                )
                .ok();
                Ok(value)
            })
            .unwrap()
            .wait()
            .await;
        let Outcome::Finished(Ok(Some(value))) = outcome else {
            panic!("fixture failed")
        };
        let id = sodashitsu_protocol::agent_report::MuseSessionId::parse(
            "01991b28-c400-7000-8000-000000000001",
        )
        .unwrap();
        let projected = sodashitsu_agent_usage::insights::muse_projection(&id, &value);
        assert!(!projected.limited);
        assert!(projected.tools.is_empty());
    }
    #[tokio::test]
    async fn fork_distinguishes_denied_gate_from_sent_without_response() {
        use sodashitsu_persist::operation::{OperationPool, Outcome};
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let script = dir.path().join("muse");
        std::fs::write(
            &script,
            r##"#!/usr/bin/python3
import json,sys
assert json.loads(sys.stdin.readline())['id']==1
print(json.dumps({'jsonrpc':'2.0','id':1,'result':{}}),flush=True)
assert json.loads(sys.stdin.readline())['method']=='initialized'
sys.stdin.readline()
"##,
        )
        .unwrap();
        std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o700)).unwrap();
        for allowed in [false, true] {
            let root = dir.path().to_owned();
            let program = script.clone();
            let outcome = OperationPool::new()
                .start(Duration::from_secs(4), move |ctx| {
                    Ok(fork_once(
                        ctx,
                        &program,
                        &root,
                        &root,
                        "01991c52-9c00-7000-8000-000000000001",
                        |write| {
                            if allowed {
                                write()
                            } else {
                                Err(io::Error::new(io::ErrorKind::PermissionDenied, "revoked"))
                            }
                        },
                    ))
                })
                .unwrap()
                .wait()
                .await;
            let Outcome::Finished(Ok(result)) = outcome else {
                panic!("fixture failed")
            };
            assert!(if allowed {
                matches!(result, ForkResult::Unknown)
            } else {
                matches!(result, ForkResult::NotStarted)
            });
        }
    }
    #[tokio::test]
    async fn fork_returns_new_id_only_after_one_checked_write() {
        use sodashitsu_persist::operation::{OperationPool, Outcome};
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let script = dir.path().join("muse");
        std::fs::write(&script,r##"#!/usr/bin/python3
import json,sys
assert json.loads(sys.stdin.readline())['id']==1
print(json.dumps({'jsonrpc':'2.0','id':1,'result':{}}),flush=True)
assert json.loads(sys.stdin.readline())['method']=='initialized'
request=json.loads(sys.stdin.readline())
assert request['id']==2 and request['method']=='session/fork' and request['params']['excludeItems'] is True
params=request['params']
print(json.dumps({'jsonrpc':'2.0','id':2,'result':{'session':{'sessionId':'01991c52-9c00-7000-8000-000000000002','forkedFrom':{'sessionId':params['sessionId'],'commandId':params['commandId']}}}}),flush=True)
"##).unwrap();
        std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o700)).unwrap();
        let root = dir.path().to_owned();
        let program = script.clone();
        let outcome = OperationPool::new()
            .start(Duration::from_secs(4), move |ctx| {
                Ok(fork_once(
                    ctx,
                    &program,
                    &root,
                    &root,
                    "01991c52-9c00-7000-8000-000000000001",
                    |write| write(),
                ))
            })
            .unwrap()
            .wait()
            .await;
        let Outcome::Finished(Ok(ForkResult::Complete(id))) = outcome else {
            panic!("fixture failed")
        };
        assert_eq!(id.to_string(), "01991c52-9c00-7000-8000-000000000002");
    }
    #[test]
    fn canonical_child_uuid_is_not_forced_to_v7() {
        assert!(canonical_id("22222222-2222-4222-8222-222222222222").is_some());
        assert!(canonical_id("00000000-0000-0000-0000-000000000000").is_none());
    }
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn cancelled_fork_keeps_pool_until_term_grace_and_group_reap() {
        use sodashitsu_persist::{
            Kind,
            operation::{OperationPool, Outcome},
        };
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let script = dir.path().join("muse");
        let marker = dir.path().join("id2");
        let pidfile = dir.path().join("pid");
        std::fs::write(
            &script,
            r##"#!/usr/bin/python3
import json,os,pathlib,signal,sys,time
signal.signal(signal.SIGTERM,signal.SIG_IGN)
pathlib.Path(os.environ['MSP_TEST_PID']).write_text(str(os.getpid()))
assert json.loads(sys.stdin.readline())['id']==1
print(json.dumps({'jsonrpc':'2.0','id':1,'result':{}}),flush=True)
assert json.loads(sys.stdin.readline())['method']=='initialized'
assert json.loads(sys.stdin.readline())['method']=='session/fork'
pathlib.Path(os.environ['MSP_TEST_ID2']).write_text('sent')
while True: time.sleep(.01)
"##,
        )
        .unwrap();
        std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o700)).unwrap();
        let pool = OperationPool::with_limit(1).unwrap();
        let root = dir.path().to_owned();
        let program = script.clone();
        // The spawned process inherits only these fixture-local values.
        // Pass the marker through a wrapper so the test never mutates global env.
        let wrapper = dir.path().join("wrapper");
        let wrapper_text = format!(
            "#!/bin/sh\nMSP_TEST_PID='{}' MSP_TEST_ID2='{}' exec '{}' \"$@\"\n",
            pidfile.display(),
            marker.display(),
            program.display()
        );
        std::fs::write(&wrapper, wrapper_text).unwrap();
        std::fs::set_permissions(&wrapper, std::fs::Permissions::from_mode(0o700)).unwrap();
        let op = pool
            .start(Duration::from_secs(5), move |ctx| {
                Ok(fork_once(
                    ctx,
                    &wrapper,
                    &root,
                    &root,
                    "01991c52-9c00-7000-8000-000000000001",
                    |write| write(),
                ))
            })
            .unwrap();
        let cancellation = op.cancellation();
        tokio::time::timeout(Duration::from_secs(2), async {
            while !marker.exists() {
                tokio::time::sleep(Duration::from_millis(5)).await;
            }
        })
        .await
        .unwrap();
        let pid: u32 = std::fs::read_to_string(&pidfile).unwrap().parse().unwrap();
        assert!(std::path::Path::new(&format!("/proc/{pid}")).exists());
        cancellation.cancel();
        assert!(matches!(op.wait().await, Outcome::Cancelled(_)));
        assert!(
            matches!(pool.start(Duration::from_secs(1),|_|Ok(())),Err(error) if error.kind==Kind::PoolFull)
        );
        assert!(std::path::Path::new(&format!("/proc/{pid}")).exists());
        tokio::time::timeout(Duration::from_secs(3), cancellation.settled())
            .await
            .unwrap();
        assert!(!std::path::Path::new(&format!("/proc/{pid}")).exists());
        let next = pool.start(Duration::from_secs(1), |_| Ok(())).unwrap();
        assert!(matches!(next.wait().await, Outcome::Finished(Ok(()))));
    }
}
