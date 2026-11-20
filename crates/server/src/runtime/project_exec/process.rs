use crate::runtime::child_group::ChildGroup;
use nix::{
    errno::Errno,
    fcntl::{FcntlArg, OFlag, fcntl},
    poll::{PollFd, PollFlags, PollTimeout, poll},
};
use sodashitsu_persist::{Error, Kind, operation::Context};
use sodashitsu_tasks::machine_operator::project_exec::{
    CommandText as Script, OUTPUT_BYTES as OUTPUT_LIMIT,
};
use std::{
    ffi::OsStr,
    io::{ErrorKind, Read},
    os::{
        fd::AsFd,
        unix::process::{CommandExt, ExitStatusExt},
    },
    path::Path,
    process::{Child, Command, Stdio},
    time::Duration,
};

const WAIT_MS: u16 = 20;

#[derive(Debug, PartialEq, Eq)]
pub(in crate::runtime) enum Failure {
    Start(Error),
    Capture,
    Cleanup,
    Context(Error),
}

#[derive(Debug, PartialEq, Eq)]
pub(in crate::runtime) enum Termination {
    Exited(i32),
    Signalled(i32),
    Cancelled,
    TimedOut,
}

#[derive(Debug, Default, PartialEq, Eq)]
pub(in crate::runtime) struct Output {
    pub text: String,
    pub truncated: bool,
}

#[derive(Debug, PartialEq, Eq)]
pub(in crate::runtime) struct Completion {
    pub termination: Termination,
    pub stdout: Output,
    pub stderr: Output,
}

impl Completion {
    pub(super) fn stopped(termination: Termination) -> Self {
        Self {
            termination,
            stdout: Output::default(),
            stderr: Output::default(),
        }
    }
}

pub(super) fn stop_reason(error: Error) -> Result<Termination, Error> {
    match error.kind {
        Kind::Cancelled => Ok(Termination::Cancelled),
        Kind::TimedOut => Ok(Termination::TimedOut),
        _ => Err(error),
    }
}

pub(super) fn run(
    context: &Context,
    script: &Script,
    path: &OsStr,
    home: &Path,
    spawn: impl FnOnce(&mut Command) -> sodashitsu_persist::Result<Child>,
) -> Result<Completion, Failure> {
    run_shell(
        context,
        restricted_shell(Path::new("/bin/sh"), path, home),
        "-c",
        script.as_str(),
        spawn,
    )
}

pub(in crate::runtime) fn run_workspace(
    context: &Context,
    script: &str,
    spawn: impl FnOnce(&mut Command) -> sodashitsu_persist::Result<Child>,
) -> Result<Completion, Failure> {
    run_shell(context, Command::new("/bin/sh"), "-lc", script, spawn)
}

fn restricted_shell(shell: &Path, path: &OsStr, home: &Path) -> Command {
    let mut command = Command::new(shell);
    command
        .env_clear()
        .env("PATH", path)
        .env("HOME", home)
        .env("LC_ALL", "C.UTF-8");
    command
}

fn run_shell(
    context: &Context,
    mut command: Command,
    mode: &str,
    script: &str,
    spawn: impl FnOnce(&mut Command) -> sodashitsu_persist::Result<Child>,
) -> Result<Completion, Failure> {
    command
        .args([mode, script])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .process_group(0);
    let child = match context.ensure_live().and_then(|()| spawn(&mut command)) {
        Ok(child) => child,
        Err(error) => {
            return stop_reason(error)
                .map(Completion::stopped)
                .map_err(Failure::Start);
        }
    };
    collect(context, child)
}

#[derive(Default)]
struct Capture {
    bytes: Vec<u8>,
    eof: bool,
    truncated: bool,
}

impl Capture {
    fn read(&mut self, pipe: &mut impl Read, buffer: &mut [u8]) -> Result<(), Failure> {
        match pipe.read(buffer) {
            Ok(0) => self.eof = true,
            Ok(size) => {
                let keep = size.min(OUTPUT_LIMIT - self.bytes.len());
                self.bytes.extend_from_slice(&buffer[..keep]);
                self.truncated |= keep != size;
            }
            Err(error)
                if matches!(error.kind(), ErrorKind::WouldBlock | ErrorKind::Interrupted) => {}
            Err(_) => return Err(Failure::Capture),
        }
        Ok(())
    }

    fn output(self) -> Output {
        let text = match String::from_utf8(self.bytes) {
            Ok(text) => text,
            Err(error) => String::from_utf8_lossy(error.as_bytes()).into_owned(),
        };
        Output {
            text,
            truncated: self.truncated,
        }
    }
}

fn collect(context: &Context, child: Child) -> Result<Completion, Failure> {
    let mut group = ChildGroup::new(child);
    let mut stdout = Capture::default();
    let mut stderr = Capture::default();
    let captured = (|| {
        let mut out_pipe = group.take_stdout().ok_or(Failure::Capture)?;
        let mut err_pipe = group.take_stderr().ok_or(Failure::Capture)?;
        receive(
            context,
            &mut group,
            (&mut out_pipe, &mut stdout),
            (&mut err_pipe, &mut stderr),
        )
    })();
    let status = group.finish().map_err(|_| Failure::Cleanup)?;
    captured?;
    let termination = match context.ensure_live() {
        Err(error) => stop_reason(error).map_err(Failure::Context)?,
        Ok(()) => match status.code() {
            Some(code) => Termination::Exited(code),
            None => Termination::Signalled(status.signal().ok_or(Failure::Cleanup)?),
        },
    };
    Ok(Completion {
        termination,
        stdout: stdout.output(),
        stderr: stderr.output(),
    })
}

fn running(check: sodashitsu_persist::Result<()>, group: &mut ChildGroup) -> Result<bool, Failure> {
    if let Err(error) = check {
        stop_reason(error).map_err(Failure::Context)?;
        group.terminate().map_err(|_| Failure::Cleanup)?;
        return Ok(false);
    }
    Ok(true)
}

fn receive(
    context: &Context,
    group: &mut ChildGroup,
    (out_pipe, stdout): (&mut (impl Read + AsFd), &mut Capture),
    (err_pipe, stderr): (&mut (impl Read + AsFd), &mut Capture),
) -> Result<(), Failure> {
    for fd in [out_pipe.as_fd(), err_pipe.as_fd()] {
        fcntl(fd, FcntlArg::F_SETFL(OFlag::O_NONBLOCK)).map_err(|_| Failure::Capture)?;
    }
    let mut buffer = [0; 8192];
    let mut leader_exited = false;
    loop {
        if !running(context.ensure_live(), group)? {
            return Ok(());
        }
        if !leader_exited && group.exited().map_err(|_| Failure::Cleanup)? {
            leader_exited = true;
            group.terminate().map_err(|_| Failure::Cleanup)?;
        }
        if stdout.eof && stderr.eof {
            if leader_exited {
                return Ok(());
            }
            if !running(
                context.wait(Duration::from_millis(u64::from(WAIT_MS))),
                group,
            )? {
                return Ok(());
            }
            continue;
        }
        let mut fds = [
            PollFd::new(out_pipe.as_fd(), PollFlags::POLLIN),
            PollFd::new(err_pipe.as_fd(), PollFlags::POLLIN),
        ];
        let active = match (stdout.eof, stderr.eof) {
            (false, true) => &mut fds[..1],
            (true, false) => &mut fds[1..],
            _ => &mut fds[..],
        };
        match poll(active, PollTimeout::from(WAIT_MS)) {
            Ok(0) | Err(Errno::EINTR) => continue,
            Ok(_) => {}
            Err(_) => return Err(Failure::Capture),
        }
        let out_ready = !stdout.eof && fds[0].any().unwrap_or(false);
        let err_ready = !stderr.eof && fds[1].any().unwrap_or(false);
        if out_ready {
            if !running(context.ensure_live(), group)? {
                return Ok(());
            }
            stdout.read(out_pipe, &mut buffer)?;
        }
        if err_ready {
            if !running(context.ensure_live(), group)? {
                return Ok(());
            }
            stderr.read(err_pipe, &mut buffer)?;
        }
    }
}

#[cfg(test)]
mod tests;
