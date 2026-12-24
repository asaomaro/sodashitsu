//! Closed Copilot fork/resume/working-directory transaction.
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
    time::{Duration, Instant},
};
use uuid::Uuid;
const MAX: usize = 1024 * 1024;
const HEADER: usize = 8192;
const STDERR: usize = 16 * 1024;
const TICK: Duration = Duration::from_millis(20);
const GRACE: Duration = Duration::from_millis(200);
#[derive(Debug)]
pub(in crate::runtime) enum Result {
    Complete(Uuid),
    NotStarted,
    Unknown { stage: u8, sent: bool },
}
#[derive(Debug)]
enum Failure {
    Io,
    Cancelled,
    Protocol,
    Limit,
    Provider,
}

/// The gate validates the fixed parent/child ownership around each short write.
/// It must call its closure at most once. The launcher and held cwd FD live in
/// the caller's physical worker until this function has reaped the group.
pub(in crate::runtime) fn fork_once(
    ctx: &Context,
    executable: &Path,
    home: &Path,
    held_cwd: &Path,
    target: &Path,
    parent: &str,
    deadline: Instant,
    mut gate: impl FnMut(&mut dyn FnMut() -> io::Result<usize>) -> io::Result<usize>,
) -> Result {
    let Some(parent_id) = canonical(parent) else {
        return Result::NotStarted;
    };
    let Some(target) = target
        .to_str()
        .filter(|s| Path::new(s).is_absolute() && !s.chars().any(char::is_control))
    else {
        return Result::NotStarted;
    };
    if !executable.is_absolute() || !home.is_absolute() || !held_cwd.is_absolute() {
        return Result::NotStarted;
    }
    let deadline = deadline.min(Instant::now() + Duration::from_secs(30));
    let mut attempted = 0u8;
    let mut phase = 1u8;
    let result = exchange(
        ctx,
        executable,
        home,
        held_cwd,
        target,
        parent,
        &mut attempted,
        &mut phase,
        deadline,
        &mut gate,
    );
    match result {
        Ok(id) if id != parent_id => Result::Complete(id),
        _ if attempted == 0 => Result::NotStarted,
        _ => Result::Unknown {
            stage: phase,
            sent: attempted >= phase,
        },
    }
}
fn canonical(value: &str) -> Option<Uuid> {
    let id = Uuid::parse_str(value).ok()?;
    (!id.is_nil() && id.to_string().eq_ignore_ascii_case(value)).then_some(id)
}
fn exchange(
    ctx: &Context,
    executable: &Path,
    home: &Path,
    cwd: &Path,
    target: &str,
    parent: &str,
    attempted: &mut u8,
    phase: &mut u8,
    deadline: Instant,
    gate: &mut impl FnMut(&mut dyn FnMut() -> io::Result<usize>) -> io::Result<usize>,
) -> std::result::Result<Uuid, Failure> {
    let mut command = Command::new(executable);
    command
        .args(["--headless", "--stdio", "--no-auto-update"])
        .current_dir(cwd)
        .env("COPILOT_HOME", home);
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
        let connect = frame(json!({"jsonrpc":"2.0","id":1,"method":"connect","params":{}}))?;
        write_all(ctx, deadline, &mut input, &connect)?;
        let mut pending = Vec::new();
        let mut stdout = 0usize;
        let mut stderr = 0usize;
        let mut stage = 1u8;
        let mut new_id = None;
        let mut answer = None;
        let mut pre_request_bytes = 0usize;
        loop {
            live(ctx, deadline)?;
            let eof = pipes.poll_into(&mut pending, &mut stdout, &mut stderr)?;
            while let Some((row, used)) = decode(&pending)? {
                let prior = pre_request_bytes > 0;
                pre_request_bytes = pre_request_bytes.saturating_sub(used);
                pending.drain(..used);
                if row.get("jsonrpc").and_then(Value::as_str) != Some("2.0") {
                    return Err(Failure::Protocol);
                }
                if prior
                    && (row.get("id").is_some()
                        || row.get("method").and_then(Value::as_str).is_none())
                {
                    return Err(Failure::Protocol);
                }
                let Some(id) = row.get("id") else {
                    if row.get("method").and_then(Value::as_str).is_none()
                        || row.get("result").is_some()
                        || row.get("error").is_some()
                    {
                        return Err(Failure::Protocol);
                    }
                    continue;
                };
                if row.get("method").is_some()
                    || row.get("result").is_some() == row.get("error").is_some()
                {
                    return Err(Failure::Protocol);
                }
                if id.as_u64() != Some(stage as u64) {
                    return Err(Failure::Protocol);
                }
                if row.get("error").is_some() {
                    return Err(Failure::Provider);
                }
                let result = row
                    .get("result")
                    .filter(|v| v.is_object())
                    .ok_or(Failure::Protocol)?;
                let request = match stage {
                    1 => {
                        if result["ok"] != true
                            || result["protocolVersion"].as_u64().is_none_or(|n| n == 0)
                            || result["version"].as_str().is_none_or(|s| {
                                s.is_empty() || s.len() > 256 || s.chars().any(char::is_control)
                            })
                        {
                            return Err(Failure::Protocol);
                        }
                        frame(
                            json!({"jsonrpc":"2.0","id":2,"method":"sessions.fork","params":{"sessionId":parent}}),
                        )?
                    }
                    2 => {
                        let id = result["sessionId"]
                            .as_str()
                            .and_then(canonical)
                            .filter(|id| Some(*id) != canonical(parent))
                            .ok_or(Failure::Protocol)?;
                        new_id = Some(id);
                        frame(
                            json!({"jsonrpc":"2.0","id":3,"method":"session.resume","params":{"sessionId":id.to_string(),"workingDirectory":target}}),
                        )?
                    }
                    3 => {
                        let id = new_id.ok_or(Failure::Protocol)?;
                        if result["sessionId"].as_str().and_then(canonical) != Some(id) {
                            return Err(Failure::Protocol);
                        }
                        frame(
                            json!({"jsonrpc":"2.0","id":4,"method":"session.metadata.setWorkingDirectory","params":{"sessionId":id.to_string(),"workingDirectory":target}}),
                        )?
                    }
                    4 => {
                        if result["workingDirectory"].as_str() != Some(target) {
                            return Err(Failure::Protocol);
                        }
                        answer = Some(new_id.ok_or(Failure::Protocol)?);
                        stage = 5;
                        continue;
                    }
                    _ => return Err(Failure::Protocol),
                };
                // Already-received bytes predate the next request. A response
                // there cannot authorize a stage that has not been sent.
                pre_request_bytes = pending.len();
                let next = stage + 1;
                *phase = next;
                wait_writable(ctx, deadline, &input)?;
                let mut called = false;
                let mut once = || {
                    if called {
                        return Err(io::Error::other("duplicate guarded write"));
                    }
                    called = true;
                    if live(ctx, deadline).is_err() {
                        return Err(io::Error::new(io::ErrorKind::TimedOut, "operation expired"));
                    }
                    *attempted = next;
                    input.write(&request)
                };
                let written = gate(&mut once).map_err(|_| Failure::Io)?;
                drop(once);
                if !called || written != request.len() {
                    return Err(Failure::Io);
                }
                stage = next;
            }
            if let Some(id) = answer.take() {
                return Ok(id);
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
        (Ok(v), Ok(_)) => Ok(v),
        (Err(e), _) => Err(e),
        (_, Err(e)) => Err(e),
    }
}
fn frame(value: Value) -> std::result::Result<Vec<u8>, Failure> {
    let body = serde_json::to_vec(&value).map_err(|_| Failure::Protocol)?;
    if body.len() > MAX {
        return Err(Failure::Limit);
    }
    let mut out = format!("Content-Length: {}\r\n\r\n", body.len()).into_bytes();
    out.extend(body);
    Ok(out)
}
fn decode(bytes: &[u8]) -> std::result::Result<Option<(Value, usize)>, Failure> {
    let Some(end) = bytes.windows(4).position(|w| w == b"\r\n\r\n") else {
        return if bytes.len() > HEADER {
            Err(Failure::Limit)
        } else {
            Ok(None)
        };
    };
    if end > HEADER {
        return Err(Failure::Limit);
    }
    let header = std::str::from_utf8(&bytes[..end]).map_err(|_| Failure::Protocol)?;
    let mut length = None;
    for line in header.split("\r\n") {
        let (name, value) = line.split_once(':').ok_or(Failure::Protocol)?;
        if name.eq_ignore_ascii_case("content-length") {
            if length.is_some() {
                return Err(Failure::Protocol);
            }
            let raw = value.trim();
            if raw.is_empty() || !raw.bytes().all(|b| b.is_ascii_digit()) {
                return Err(Failure::Protocol);
            }
            length = Some(raw.parse::<usize>().map_err(|_| Failure::Limit)?);
        }
    }
    let len = length.ok_or(Failure::Protocol)?;
    if len == 0 || len > MAX {
        return Err(Failure::Limit);
    }
    let total = end
        .checked_add(4)
        .and_then(|v| v.checked_add(len))
        .ok_or(Failure::Limit)?;
    if bytes.len() < total {
        return Ok(None);
    }
    let value = serde_json::from_slice(&bytes[end + 4..total]).map_err(|_| Failure::Protocol)?;
    Ok(Some((value, total)))
}
fn live(ctx: &Context, deadline: Instant) -> std::result::Result<(), Failure> {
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
    ) -> std::result::Result<bool, Failure> {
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
                    if *stderr > STDERR {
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
                    if *stdout > MAX {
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
                        if tx_err.send(PipeEvent::Stderr(n)).is_err() || total > STDERR {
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
                        if tx.send(PipeEvent::Stdout(buf[..n].to_vec())).is_err() || total > MAX {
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
    ) -> std::result::Result<bool, Failure> {
        let mut eof = false;
        match self.rx.recv_timeout(TICK) {
            Ok(ev) => {
                let mut cur = Some(ev);
                while let Some(event) = cur {
                    match event {
                        PipeEvent::Stdout(chunk) => {
                            *stdout = stdout.saturating_add(chunk.len());
                            if *stdout > MAX {
                                return Err(Failure::Limit);
                            }
                            pending.extend_from_slice(&chunk);
                        }
                        PipeEvent::StdoutEof => eof = true,
                        PipeEvent::Stderr(n) => {
                            *stderr = stderr.saturating_add(n);
                            if *stderr > STDERR {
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
fn wait_writable(
    ctx: &Context,
    deadline: Instant,
    pipe: &impl AsFd,
) -> std::result::Result<(), Failure> {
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
fn wait_writable(
    ctx: &Context,
    deadline: Instant,
    _pipe: &impl Write,
) -> std::result::Result<(), Failure> {
    live(ctx, deadline)
}
#[cfg(unix)]
fn write_all(
    ctx: &Context,
    deadline: Instant,
    pipe: &mut (impl Write + AsFd),
    mut bytes: &[u8],
) -> std::result::Result<(), Failure> {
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
) -> std::result::Result<(), Failure> {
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
    fn utf8_byte_lengths_split_frames_and_duplicate_lengths() {
        let first = frame(json!({"note":"日本"})).unwrap();
        let second = frame(json!({"id":2})).unwrap();
        for n in 0..first.len() {
            assert!(decode(&first[..n]).unwrap().is_none());
        }
        let combined = [first.as_slice(), second.as_slice()].concat();
        let (value, used) = decode(&combined).unwrap().unwrap();
        assert_eq!(value["note"], "日本");
        assert_eq!(decode(&combined[used..]).unwrap().unwrap().0["id"], 2);
        assert!(decode(b"Content-Length: 1\r\nContent-Length: 1\r\n\r\n{}").is_err());
    }
    #[tokio::test]
    async fn closed_sequence_checks_ids_new_session_target_and_gate() {
        use sodashitsu_persist::operation::{OperationPool, Outcome};
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let executable = dir.path().join("copilot");
        std::fs::write(&executable,r##"#!/usr/bin/python3
import json,os,pathlib,sys
root=pathlib.Path.cwd(); mode=(root/'mode').read_text()
(root/'argv').write_text(json.dumps(sys.argv[1:]))
def read():
 headers={}
 while True:
  line=sys.stdin.buffer.readline()
  if line==b'\r\n':break
  name,value=line.decode().split(':',1);headers[name.lower()]=value.strip()
 return json.loads(sys.stdin.buffer.read(int(headers['content-length'])))
def send(row):
 body=json.dumps(row,ensure_ascii=False).encode();wire=('Content-Length: %s\r\n\r\n'%len(body)).encode()+body
 for chunk in (wire[:7],wire[7:]):sys.stdout.buffer.write(chunk);sys.stdout.buffer.flush()
first=read();assert first['id']==1 and first['method']=='connect'
if mode=='bad-connect':send({'jsonrpc':'2.0','id':1,'error':{'code':-32601,'message':'no'}});sys.exit(0)
if mode=='invalid-connect':send({'jsonrpc':'2.0','id':1,'result':{'ok':False,'protocolVersion':1,'version':'1.0'}});sys.exit(0)
if mode=='bad-shape':send({'jsonrpc':'2.0','id':1,'method':'connect','result':{'ok':True,'protocolVersion':1,'version':'1.0'}});sys.exit(0)
if mode=='both-result-error':send({'jsonrpc':'2.0','id':1,'result':{'ok':True},'error':{'code':-1}});sys.exit(0)
send({'jsonrpc':'2.0','id':1,'result':{'ok':True,'protocolVersion':1,'version':'1.0'}})
fork=read();assert fork['id']==2 and fork['method']=='sessions.fork'
(root/'fork-sent').write_text('yes')
new=('not-a-uuid' if mode=='bad-id' else '11111111-1111-4111-8111-111111111111' if mode=='same-parent' else '22222222-2222-4222-8222-222222222222')
send({'jsonrpc':'2.0','id':2,'result':{'sessionId':new}})
if mode in ('bad-id','same-parent'):sys.exit(0)
resume=read();assert resume['id']==3 and resume['params']['sessionId']==new and resume['params']['workingDirectory']==str(root)
send({'jsonrpc':'2.0','id':3,'result':{'sessionId':'33333333-3333-4333-8333-333333333333' if mode=='wrong-resume' else new}})
if mode=='wrong-resume':sys.exit(0)
workdir=read();assert workdir['id']==4 and workdir['method']=='session.metadata.setWorkingDirectory' and workdir['params']['sessionId']==new
send({'jsonrpc':'2.0','id':4,'result':{'workingDirectory':'/wrong' if mode=='bad-cwd' else str(root)}})
"##).unwrap();
        std::fs::set_permissions(&executable, std::fs::Permissions::from_mode(0o700)).unwrap();
        for mode in [
            "bad-connect",
            "invalid-connect",
            "bad-shape",
            "both-result-error",
            "bad-id",
            "same-parent",
            "wrong-resume",
            "deny2",
            "deny3",
            "deny4",
            "bad-cwd",
            "ok",
        ] {
            std::fs::write(dir.path().join("mode"), mode).unwrap();
            let root = dir.path().to_owned();
            let program = executable.clone();
            let outcome = OperationPool::new()
                .start(Duration::from_secs(4), move |ctx| {
                    let mut calls = 0u8;
                    Ok(fork_once(
                        ctx,
                        &program,
                        &root,
                        &root,
                        &root,
                        "11111111-1111-4111-8111-111111111111",
                        Instant::now() + Duration::from_secs(3),
                        |write| {
                            calls += 1;
                            let deny = match mode {
                                "deny2" => 1,
                                "deny3" => 2,
                                "deny4" => 3,
                                _ => 0,
                            };
                            if calls == deny {
                                Err(io::Error::new(io::ErrorKind::PermissionDenied, "revoked"))
                            } else {
                                write()
                            }
                        },
                    ))
                })
                .unwrap()
                .wait()
                .await;
            let Outcome::Finished(Ok(result)) = outcome else {
                panic!("operation failed")
            };
            match mode {
                "bad-connect" | "invalid-connect" | "bad-shape" | "both-result-error" => {
                    assert!(matches!(result, Result::NotStarted));
                    assert!(!dir.path().join("fork-sent").exists());
                }
                "bad-id" | "same-parent" => assert!(matches!(
                    result,
                    Result::Unknown {
                        stage: 2,
                        sent: true
                    }
                )),
                "wrong-resume" => assert!(matches!(
                    result,
                    Result::Unknown {
                        stage: 3,
                        sent: true
                    }
                )),
                "deny2" => assert!(matches!(result, Result::NotStarted)),
                "deny3" => assert!(matches!(
                    result,
                    Result::Unknown {
                        stage: 3,
                        sent: false
                    }
                )),
                "deny4" => assert!(matches!(
                    result,
                    Result::Unknown {
                        stage: 4,
                        sent: false
                    }
                )),
                "bad-cwd" => assert!(matches!(
                    result,
                    Result::Unknown {
                        stage: 4,
                        sent: true
                    }
                )),
                _ => assert!(
                    matches!(result,Result::Complete(id) if id.to_string()=="22222222-2222-4222-8222-222222222222")
                ),
            }
        }
        let argv: Value =
            serde_json::from_slice(&std::fs::read(dir.path().join("argv")).unwrap()).unwrap();
        assert_eq!(argv, json!(["--headless", "--stdio", "--no-auto-update"]));
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn cancellation_and_timeout_keep_the_physical_fork_group_slot() {
        use sodashitsu_persist::{
            Kind,
            operation::{OperationPool, Outcome},
        };
        use std::os::unix::fs::PermissionsExt;
        for mode in ["before", "after", "deadline"] {
            let dir = tempfile::tempdir().unwrap();
            let root = dir.path().to_owned();
            let script = root.join("copilot");
            std::fs::write(&script, r##"#!/usr/bin/python3
import json,os,pathlib,signal,sys,time
root=pathlib.Path.cwd()
signal.signal(signal.SIGTERM,signal.SIG_IGN)
(root/'pid').write_text(str(os.getpid()))
def read():
 hdr={}
 while True:
  line=sys.stdin.buffer.readline()
  if line==b'\r\n': break
  k,v=line.decode().split(':',1);hdr[k.lower()]=v.strip()
 return json.loads(sys.stdin.buffer.read(int(hdr['content-length'])))
def send(value):
 b=json.dumps(value).encode();sys.stdout.buffer.write(('Content-Length: %d\r\n\r\n'%len(b)).encode()+b);sys.stdout.buffer.flush()
assert read()['method']=='connect'
(root/'connected').write_text('yes')
if (root/'mode').read_text()!='before':
 send({'jsonrpc':'2.0','id':1,'result':{'ok':True,'protocolVersion':1,'version':'1.0'}})
 row=read();assert row['id']==2 and row['method']=='sessions.fork'
 with (root/'fork-log').open('a') as out:out.write('fork\n')
while True:time.sleep(.01)
"##).unwrap();
            std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o700)).unwrap();
            std::fs::write(root.join("mode"), mode).unwrap();
            let pool = OperationPool::with_limit(1).unwrap();
            let child_root = root.clone();
            let child_program = script.clone();
            let limit = if mode == "deadline" {
                Duration::from_secs(3)
            } else {
                Duration::from_secs(5)
            };
            let op = pool
                .start(limit, move |ctx| {
                    Ok(fork_once(
                        ctx,
                        &child_program,
                        &child_root,
                        &child_root,
                        &child_root,
                        "11111111-1111-4111-8111-111111111111",
                        Instant::now() + Duration::from_secs(10),
                        |write| write(),
                    ))
                })
                .unwrap();
            let cancel = op.cancellation();
            let marker = root.join(if mode == "before" {
                "connected"
            } else {
                "fork-log"
            });
            tokio::time::timeout(Duration::from_secs(2), async {
                while !marker.exists() {
                    tokio::time::sleep(Duration::from_millis(5)).await;
                }
            })
            .await
            .unwrap();
            let pid: u32 = std::fs::read_to_string(root.join("pid"))
                .unwrap()
                .parse()
                .unwrap();
            assert!(Path::new(&format!("/proc/{pid}")).exists());
            if mode != "deadline" {
                cancel.cancel();
            }
            let outcome = op.wait().await;
            if mode == "deadline" {
                assert!(matches!(outcome, Outcome::TimedOut(_)));
            } else {
                assert!(matches!(outcome, Outcome::Cancelled(_)));
            }
            assert!(
                matches!(pool.start(Duration::from_secs(1), |_| Ok(())), Err(e) if e.kind == Kind::PoolFull)
            );
            assert!(Path::new(&format!("/proc/{pid}")).exists());
            tokio::time::timeout(Duration::from_secs(3), cancel.settled())
                .await
                .unwrap();
            assert!(!Path::new(&format!("/proc/{pid}")).exists());
            if mode == "before" {
                assert!(!root.join("fork-log").exists());
            } else {
                assert_eq!(
                    std::fs::read_to_string(root.join("fork-log")).unwrap(),
                    "fork\n"
                );
            }
            assert!(matches!(
                pool.start(Duration::from_secs(1), |_| Ok(()))
                    .unwrap()
                    .wait()
                    .await,
                Outcome::Finished(Ok(()))
            ));
        }
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn bounded_output_and_incomplete_fork_reply_do_not_retry() {
        use sodashitsu_persist::operation::{OperationPool, Outcome};
        use std::{
            os::unix::fs::PermissionsExt,
            sync::{
                Arc,
                atomic::{AtomicUsize, Ordering},
            },
        };
        for mode in ["stdout", "stderr", "partial"] {
            let dir = tempfile::tempdir().unwrap();
            let root = dir.path().to_owned();
            let script = root.join("copilot");
            std::fs::write(&script, r##"#!/usr/bin/python3
import json,pathlib,sys
root=pathlib.Path.cwd();mode=(root/'mode').read_text()
def read():
 hdr={}
 while True:
  line=sys.stdin.buffer.readline()
  if line==b'\r\n':break
  k,v=line.decode().split(':',1);hdr[k.lower()]=v.strip()
 return json.loads(sys.stdin.buffer.read(int(hdr['content-length'])))
def send(value):
 b=json.dumps(value).encode();sys.stdout.buffer.write(('Content-Length: %d\r\n\r\n'%len(b)).encode()+b);sys.stdout.buffer.flush()
assert read()['method']=='connect'
if mode=='stderr':
 sys.stderr.buffer.write(b'x'*16385);sys.stderr.buffer.flush();sys.exit(0)
if mode=='stdout':
 for i in range(150):send({'jsonrpc':'2.0','method':'progress','params':{'text':'x'*7800}})
 sys.exit(0)
send({'jsonrpc':'2.0','id':1,'result':{'ok':True,'protocolVersion':1,'version':'1.0'}})
row=read();assert row['id']==2 and row['method']=='sessions.fork'
(root/'fork-log').write_text('fork\n')
sys.stdout.buffer.write(b'Content-Length: 100\r\n\r\n{');sys.stdout.buffer.flush()
"##).unwrap();
            std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o700)).unwrap();
            std::fs::write(root.join("mode"), mode).unwrap();
            let calls = Arc::new(AtomicUsize::new(0));
            let worker_calls = calls.clone();
            let child_root = root.clone();
            let outcome = OperationPool::new()
                .start(Duration::from_secs(5), move |ctx| {
                    Ok(fork_once(
                        ctx,
                        &script,
                        &child_root,
                        &child_root,
                        &child_root,
                        "11111111-1111-4111-8111-111111111111",
                        Instant::now() + Duration::from_secs(4),
                        |write| {
                            worker_calls.fetch_add(1, Ordering::SeqCst);
                            write()
                        },
                    ))
                })
                .unwrap()
                .wait()
                .await;
            let Outcome::Finished(Ok(result)) = outcome else {
                panic!("worker did not finish")
            };
            if mode == "partial" {
                assert!(matches!(
                    result,
                    Result::Unknown {
                        stage: 2,
                        sent: true
                    }
                ));
                assert_eq!(calls.load(Ordering::SeqCst), 1);
                assert_eq!(
                    std::fs::read_to_string(root.join("fork-log")).unwrap(),
                    "fork\n"
                );
            } else {
                assert!(matches!(result, Result::NotStarted));
                assert_eq!(calls.load(Ordering::SeqCst), 0);
                assert!(!root.join("fork-log").exists());
            }
        }
    }
}
