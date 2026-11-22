//! Own the child and its process group until bounded I/O and reaping finish.
use crate::runtime::child_group::ChildGroup;
use nix::{
    fcntl::{FcntlArg, OFlag, SealFlag, fcntl},
    poll::{PollFd, PollFlags, PollTimeout, poll},
    sys::memfd::{MFdFlags, memfd_create},
    unistd::{Pid, getpgid},
};
use sodashitsu_persist::operation::Context;
use std::{
    fs::{self, File},
    io::{self, Read, Seek, Write},
    os::{fd::AsFd, unix::process::CommandExt},
    process::{Command, ExitStatus, Stdio},
    time::{Duration, Instant},
};

const TICK: u16 = 20;
const STDIN_LIMIT: usize = 2 * 1024 * 1024;
pub(super) const STDOUT_LIMIT: usize = 512 * 1024;
const STDERR_LIMIT: usize = 16 * 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Failure {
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

pub(super) fn capture(
    context: &Context,
    mut command: Command,
    input: Stdio,
    spawn: impl FnOnce(Command) -> Result<(std::process::Child, Instant), Failure>,
) -> Result<Captured, Failure> {
    command
        .stdin(input)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .process_group(0);
    context.ensure_live().map_err(Failure::Context)?;
    let (child, started) = spawn(command)?;
    let deadline = started + super::TIMEOUT;
    let mut group = ChildGroup::new(child);
    let output = read_pipes(context, &mut group, deadline);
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

pub(super) fn ensure_running(context: &Context, deadline: Instant) -> Result<(), Failure> {
    context.ensure_live().map_err(Failure::Context)?;
    if Instant::now() >= deadline {
        return Err(Failure::Start(super::Failure::TimedOut));
    }
    Ok(())
}

fn read_pipes(
    context: &Context,
    group: &mut ChildGroup,
    deadline: Instant,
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
                if written > STDOUT_LIMIT - stdout.len() {
                    return Err(Failure::OutputLimit);
                }
                stdout.extend_from_slice(&bytes[..written]);
            }
        }
        if err_open {
            let written = read(&mut err, &mut bytes)?;
            err_open = written != Some(0);
            if let Some(written) = written {
                let excess = (diagnostic.len() + written).saturating_sub(STDERR_LIMIT);
                diagnostic.drain(..excess);
                diagnostic.extend_from_slice(&bytes[..written]);
            }
        }
    }
    Ok((stdout, diagnostic))
}

fn wait_for_group(group: Pid) -> io::Result<()> {
    // This cleanup outlives the caller's deadline. The leader has not been
    // reaped, so a recycled PID cannot make us wait for an unrelated group.
    wait_until_gone(|| group_has_live_member(group));
    Ok(())
}

pub(super) fn wait_until_gone(mut scan: impl FnMut() -> io::Result<bool>) {
    while !matches!(scan(), Ok(false)) {
        std::thread::sleep(Duration::from_millis(TICK.into()));
    }
}

fn disappeared(error: &io::Error) -> bool {
    error.kind() == io::ErrorKind::NotFound || error.raw_os_error() == Some(nix::libc::ESRCH)
}

fn group_has_live_member(group: Pid) -> io::Result<bool> {
    for entry in fs::read_dir("/proc")? {
        let entry = entry?;
        let name = entry.file_name();
        let Some(pid) = name
            .to_str()
            .and_then(|name| name.parse::<i32>().ok())
            .filter(|pid| *pid > 0)
        else {
            continue;
        };
        if getpgid(Some(Pid::from_raw(pid))) != Ok(group) {
            continue;
        }
        let mut file = match File::open(entry.path().join("stat")) {
            Ok(file) => file,
            Err(error) if disappeared(&error) => continue,
            Err(error) => return Err(error),
        };
        let mut bytes = [0; 4096];
        let length = match file.read(&mut bytes) {
            Ok(0) => continue,
            Ok(length) => length,
            Err(error) if disappeared(&error) => continue,
            Err(error) => return Err(error),
        };
        let state = bytes[..length]
            .iter()
            .rposition(|byte| *byte == b')')
            .and_then(|end| bytes[..length].get(end + 2))
            .copied();
        if state.is_none_or(|state| !matches!(state, b'Z' | b'X' | b'x')) {
            return Ok(true);
        }
    }
    Ok(false)
}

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
