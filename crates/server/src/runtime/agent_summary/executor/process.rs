//! Own the child and its process group until bounded I/O and reaping finish.
#[cfg(test)]
pub(super) use crate::runtime::child_group::wait_until_gone;
use crate::runtime::child_group::{ChildGroup, wait_for_group};
#[cfg(target_os = "linux")]
use nix::{
    fcntl::{FcntlArg, OFlag, SealFlag, fcntl},
    poll::{PollFd, PollFlags, PollTimeout, poll},
    sys::memfd::{MFdFlags, memfd_create},
};
use sodashitsu_persist::operation::Context;
#[cfg(target_os = "linux")]
use std::{
    fs::File,
    os::{fd::AsFd, unix::process::CommandExt},
};
use std::{
    io::{self, Read, Seek, Write},
    process::{Command, ExitStatus, Stdio},
    time::{Duration, Instant},
};

const TICK: u16 = 20;
const STDIN_LIMIT: usize = 2 * 1024 * 1024;
pub(super) const STDOUT_LIMIT: usize = 512 * 1024;
const STDERR_LIMIT: usize = 16 * 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::runtime::agent_summary) enum Failure {
    Context(sodashitsu_persist::Error),
    Start(super::Failure),
    Io,
    InputLimit,
    OutputLimit,
}

pub(super) struct Captured {
    pub stdout: Vec<u8>,
    pub diagnostic: Vec<u8>,
    pub status: ExitStatus,
    pub deadline: Instant,
}

pub(super) fn sealed_input(text: &[u8]) -> Result<Stdio, Failure> {
    if text.len() > STDIN_LIMIT {
        return Err(Failure::InputLimit);
    }
    #[cfg(target_os = "linux")]
    {
        let descriptor = memfd_create(
            c"soda-summary-input",
            MFdFlags::MFD_CLOEXEC | MFdFlags::MFD_ALLOW_SEALING,
        )
        .map_err(|_| Failure::Io)?;
        let mut file = File::from(descriptor);
        file.write_all(text).map_err(|_| Failure::Io)?;
        file.rewind().map_err(|_| Failure::Io)?;
        fcntl(
            &file,
            FcntlArg::F_ADD_SEALS(
                SealFlag::F_SEAL_SEAL
                    | SealFlag::F_SEAL_GROW
                    | SealFlag::F_SEAL_SHRINK
                    | SealFlag::F_SEAL_WRITE,
            ),
        )
        .map_err(|_| Failure::Io)?;
        Ok(Stdio::from(file))
    }
    #[cfg(not(target_os = "linux"))]
    {
        let mut file = tempfile::tempfile().map_err(|_| Failure::Io)?;
        file.write_all(text).map_err(|_| Failure::Io)?;
        file.rewind().map_err(|_| Failure::Io)?;
        Ok(Stdio::from(file))
    }
}

fn configure_child_process(command: &mut Command) {
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        command.process_group(0);
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x0800_0000);
    }
}

pub(super) fn capture(
    context: &Context,
    mut command: Command,
    input: Stdio,
    spawn: impl FnOnce(Command) -> Result<(std::process::Child, Instant), Failure>,
) -> Result<Captured, Failure> {
    command
        .stdin(input)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    configure_child_process(&mut command);
    context.ensure_live().map_err(Failure::Context)?;
    let (child, started) = spawn(command)?;
    let deadline = started + super::TIMEOUT;
    let mut group = ChildGroup::new(child);
    let output = read_pipes(context, &mut group, deadline, None, |_| false);
    let status = group
        .finish_after_group(wait_for_group)
        .map_err(|_| Failure::Io);
    let (stdout, diagnostic) = output?;
    let status = status?;
    ensure_running(context, deadline)?;
    Ok(Captured {
        stdout,
        diagnostic,
        status,
        deadline,
    })
}

pub(in crate::runtime::agent_summary) fn capture_metadata(
    context: &Context,
    mut command: Command,
    request: &[u8],
    limit: usize,
    done: impl FnMut(&[u8]) -> bool,
) -> Result<Vec<u8>, Failure> {
    command
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    configure_child_process(&mut command);
    context.ensure_live().map_err(Failure::Context)?;
    let mut child = command.spawn().map_err(|_| Failure::Io)?;
    let input = child.stdin.take();
    let mut group = ChildGroup::new(child);
    let result = (|| {
        // The fixed initialize line fits in one pipe write. Keep stdin open
        // until the matching response so the CLI cannot exit on early EOF.
        let mut input = input.ok_or(Failure::Io)?;
        input.write_all(request).map_err(|_| Failure::Io)?;
        read_pipes(context, &mut group, context.deadline(), Some(limit), done)
    })();
    let settled = group
        .finish_after_group(wait_for_group)
        .map_err(|_| Failure::Io);
    let (stdout, _) = result?;
    settled?;
    context.ensure_live().map_err(Failure::Context)?;
    Ok(stdout)
}

pub(in crate::runtime::agent_summary) fn capture_exchange(
    context: &Context,
    mut command: Command,
    request: &[u8],
    limit: usize,
    require_success: bool,
    mut advance: impl FnMut(&[u8], &mut std::process::ChildStdin) -> bool,
) -> Result<Vec<u8>, Failure> {
    command
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    configure_child_process(&mut command);
    context.ensure_live().map_err(Failure::Context)?;
    let mut child = command.spawn().map_err(|_| Failure::Io)?;
    let input = child.stdin.take();
    let mut group = ChildGroup::new(child);
    let result = (|| {
        let mut input = input.ok_or(Failure::Io)?;
        input.write_all(request).map_err(|_| Failure::Io)?;
        read_pipes(
            context,
            &mut group,
            context.deadline(),
            Some(limit),
            |bytes| advance(bytes, &mut input),
        )
    })();
    let settled = group
        .finish_after_group(wait_for_group)
        .map_err(|_| Failure::Io);
    let (stdout, _) = result?;
    let status = settled?;
    if require_success && !status.success() {
        return Err(Failure::Io);
    }
    context.ensure_live().map_err(Failure::Context)?;
    Ok(stdout)
}

pub(super) fn ensure_running(context: &Context, deadline: Instant) -> Result<(), Failure> {
    context.ensure_live().map_err(Failure::Context)?;
    if Instant::now() >= deadline {
        return Err(Failure::Start(super::Failure::TimedOut));
    }
    Ok(())
}

#[cfg(target_os = "linux")]
fn read_pipes(
    context: &Context,
    group: &mut ChildGroup,
    deadline: Instant,
    combined_limit: Option<usize>,
    mut done: impl FnMut(&[u8]) -> bool,
) -> Result<(Vec<u8>, Vec<u8>), Failure> {
    let mut out = group.take_stdout().ok_or(Failure::Io)?;
    let mut err = group.take_stderr().ok_or(Failure::Io)?;
    for fd in [out.as_fd(), err.as_fd()] {
        fcntl(fd, FcntlArg::F_SETFL(OFlag::O_NONBLOCK)).map_err(|_| Failure::Io)?;
    }
    let mut stdout = Vec::new();
    let mut diagnostic = Vec::new();
    let mut out_open = true;
    let mut err_open = true;
    let mut exited = false;
    let mut consumed: usize = 0;
    let mut bytes = [0; 8192];
    while !exited || out_open || err_open {
        ensure_running(context, deadline)?;
        if !exited && group.exited().map_err(|_| Failure::Io)? {
            exited = true;
            group.terminate().map_err(|_| Failure::Io)?;
        }
        if !out_open && !err_open && !exited {
            context
                .wait(Duration::from_millis(TICK.into()))
                .map_err(Failure::Context)?;
            continue;
        }
        if !out_open && !err_open {
            break;
        }
        let mut ready = [
            PollFd::new(out.as_fd(), PollFlags::POLLIN),
            PollFd::new(err.as_fd(), PollFlags::POLLIN),
        ];
        let first = usize::from(!out_open);
        let end = 1 + usize::from(err_open);
        match poll(&mut ready[first..end], PollTimeout::from(TICK)) {
            Ok(_) | Err(nix::errno::Errno::EINTR) => {}
            Err(_) => return Err(Failure::Io),
        }
        if out_open {
            let written = read(&mut out, &mut bytes)?;
            out_open = written != Some(0);
            if let Some(written) = written {
                consumed = consumed.saturating_add(written);
                if combined_limit.map_or(
                    written > STDOUT_LIMIT.saturating_sub(stdout.len()),
                    |limit| consumed > limit,
                ) {
                    return Err(Failure::OutputLimit);
                }
                stdout.extend_from_slice(&bytes[..written]);
                if done(&stdout) {
                    break;
                }
            }
        }
        if err_open {
            let written = read(&mut err, &mut bytes)?;
            err_open = written != Some(0);
            if let Some(written) = written {
                consumed = consumed.saturating_add(written);
                if combined_limit.is_some_and(|limit| consumed > limit) {
                    return Err(Failure::OutputLimit);
                }
                let excess = (diagnostic.len() + written).saturating_sub(STDERR_LIMIT);
                diagnostic.drain(..excess);
                diagnostic.extend_from_slice(&bytes[..written]);
            }
        }
    }
    Ok((stdout, diagnostic))
}

#[cfg(target_os = "linux")]
fn read(pipe: &mut impl Read, buffer: &mut [u8]) -> Result<Option<usize>, Failure> {
    match pipe.read(buffer) {
        Ok(bytes) => Ok(Some(bytes)),
        Err(error)
            if matches!(
                error.kind(),
                io::ErrorKind::WouldBlock | io::ErrorKind::Interrupted
            ) =>
        {
            Ok(None)
        }
        Err(_) => Err(Failure::Io),
    }
}

#[cfg(not(target_os = "linux"))]
fn read_pipes(
    context: &Context,
    group: &mut ChildGroup,
    deadline: Instant,
    combined_limit: Option<usize>,
    mut done: impl FnMut(&[u8]) -> bool,
) -> Result<(Vec<u8>, Vec<u8>), Failure> {
    use std::sync::mpsc;

    let mut out = group.take_stdout().ok_or(Failure::Io)?;
    let mut err = group.take_stderr().ok_or(Failure::Io)?;
    enum Chunk {
        Stdout(Vec<u8>),
        StdoutEof,
        Stderr(Vec<u8>),
        StderrEof,
        Error,
    }
    let (tx, rx) = mpsc::channel::<Chunk>();
    let tx_out = tx.clone();
    std::thread::spawn(move || {
        let mut buf = [0u8; 8192];
        loop {
            match out.read(&mut buf) {
                Ok(0) => {
                    let _ = tx_out.send(Chunk::StdoutEof);
                    break;
                }
                Ok(n) => {
                    if tx_out.send(Chunk::Stdout(buf[..n].to_vec())).is_err() {
                        break;
                    }
                }
                Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
                Err(_) => {
                    let _ = tx_out.send(Chunk::Error);
                    break;
                }
            }
        }
    });
    std::thread::spawn(move || {
        let mut buf = [0u8; 8192];
        loop {
            match err.read(&mut buf) {
                Ok(0) => {
                    let _ = tx.send(Chunk::StderrEof);
                    break;
                }
                Ok(n) => {
                    if tx.send(Chunk::Stderr(buf[..n].to_vec())).is_err() {
                        break;
                    }
                }
                Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
                Err(_) => {
                    let _ = tx.send(Chunk::Error);
                    break;
                }
            }
        }
    });
    let mut stdout = Vec::new();
    let mut diagnostic = Vec::new();
    let mut out_open = true;
    let mut err_open = true;
    let mut consumed: usize = 0;
    while out_open || err_open {
        ensure_running(context, deadline)?;
        match rx.recv_timeout(Duration::from_millis(u64::from(TICK))) {
            Ok(Chunk::Stdout(data)) => {
                let written = data.len();
                consumed = consumed.saturating_add(written);
                if combined_limit.map_or(
                    written > STDOUT_LIMIT.saturating_sub(stdout.len()),
                    |limit| consumed > limit,
                ) {
                    return Err(Failure::OutputLimit);
                }
                stdout.extend_from_slice(&data);
                if done(&stdout) {
                    break;
                }
            }
            Ok(Chunk::StdoutEof) => out_open = false,
            Ok(Chunk::Stderr(data)) => {
                let written = data.len();
                consumed = consumed.saturating_add(written);
                if combined_limit.is_some_and(|limit| consumed > limit) {
                    return Err(Failure::OutputLimit);
                }
                let excess = (diagnostic.len() + written).saturating_sub(STDERR_LIMIT);
                diagnostic.drain(..excess);
                diagnostic.extend_from_slice(&data);
            }
            Ok(Chunk::StderrEof) => err_open = false,
            Ok(Chunk::Error) => return Err(Failure::Io),
            Err(mpsc::RecvTimeoutError::Timeout) => {}
            Err(mpsc::RecvTimeoutError::Disconnected) => break,
        }
    }
    Ok((stdout, diagnostic))
}
