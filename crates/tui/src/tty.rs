//! Own only the outer Linux terminal and restore the modes that the viewer changes.
use crate::screen::{CursorMode, Size};
use rustix::{
    fs::{Mode, OFlags, fstat, open},
    process::getpgrp,
    termios::{OptionalActions, Termios, tcgetattr, tcgetpgrp, tcgetwinsize, tcsetattr, ttyname},
};
use sodashitsu_pty::ReadyFd;
use std::{
    io::{self, IsTerminal},
    time::Duration,
};
use tokio::time::timeout;

const CURSOR_QUERY_BYTES: &[u8] = b"\x1b[?25$p";
const CURSOR_QUERY_TIME: Duration = Duration::from_millis(200);
const WRITE_TIME: Duration = Duration::from_millis(2200);
const RESTORE_TIME: Duration = Duration::from_millis(250);
const ALTERNATE: &[u8] = b"\x1b[?1049h";

pub(crate) struct Terminal {
    fd: ReadyFd,
    original: Termios,
    raw: bool,
    alternate: bool,
    cursor_visible: Option<bool>,
}

impl Terminal {
    pub(crate) fn open() -> io::Result<Self> {
        let stdin = io::stdin();
        let stdout = io::stdout();
        if !stdin.is_terminal() || !stdout.is_terminal() {
            return Err(io::Error::other("a terminal is required"));
        }
        let identity = |file: rustix::fs::Stat| (file.st_dev, file.st_ino, file.st_rdev);
        let input_device = identity(fstat(&stdin)?);
        let path = ttyname(&stdin, Vec::new())?;
        let fd = open(
            path.as_c_str(),
            OFlags::RDWR | OFlags::NONBLOCK | OFlags::CLOEXEC | OFlags::NOCTTY,
            Mode::empty(),
        )?;
        if identity(fstat(&stdout)?) != input_device
            || identity(fstat(&fd)?) != input_device
            || tcgetpgrp(&fd)? != getpgrp()
        {
            return Err(io::Error::other("a foreground terminal is required"));
        }
        let original = tcgetattr(&fd)?;
        Ok(Self {
            fd: ReadyFd::new(fd)?,
            original,
            raw: false,
            alternate: false,
            cursor_visible: None,
        })
    }

    pub(crate) async fn enter(&mut self, prefixed: &mut bool) -> io::Result<Option<CursorMode>> {
        let mut raw = self.original.clone();
        raw.make_raw();
        tcsetattr(self.fd.get_ref(), OptionalActions::Now, &raw)?;
        self.raw = true;
        self.cursor_visible = match timeout(CURSOR_QUERY_TIME, self.query_cursor(prefixed)).await {
            Ok(Ok(Probe::Quit)) => return Ok(None),
            Ok(Ok(Probe::Reply(visible))) => Some(visible),
            Ok(Err(error)) => return Err(error),
            Err(_) => None,
        };
        // A completed portion of a write already belongs to this viewer.
        self.alternate = true;
        self.write(ALTERNATE).await?;
        Ok(Some(if self.cursor_visible.is_some() {
            CursorMode::Terminal
        } else {
            CursorMode::Cell
        }))
    }

    pub(crate) fn size(&self) -> io::Result<Size> {
        let size = tcgetwinsize(self.fd.get_ref())?;
        Ok(if size.ws_col != 0 && size.ws_row != 0 {
            Size {
                columns: usize::from(size.ws_col),
                rows: usize::from(size.ws_row),
            }
        } else {
            Size {
                columns: 80,
                rows: 24,
            }
        })
    }

    async fn query_cursor(&self, prefixed: &mut bool) -> io::Result<Probe> {
        self.write_all(CURSOR_QUERY_BYTES).await?;
        let mut scan = CursorReply::default();
        let mut bytes = [0; 128];
        loop {
            let length = read(&self.fd, &mut bytes).await?;
            if length == 0 {
                return Err(io::Error::from(io::ErrorKind::UnexpectedEof));
            }
            let mut answer = None;
            for &byte in &bytes[..length] {
                let (part_of_reply, visible) = scan.push(byte);
                answer = visible.or(answer);
                if !part_of_reply && quit_key(prefixed, byte) {
                    return Ok(Probe::Quit);
                }
            }
            if let Some(visible) = answer {
                return Ok(Probe::Reply(visible));
            }
            tokio::task::yield_now().await;
        }
    }

    pub(crate) async fn quit(&self, prefixed: &mut bool) -> io::Result<()> {
        let mut input = [0; 256];
        loop {
            let read = read(&self.fd, &mut input).await?;
            if read == 0 {
                return Err(io::Error::from(io::ErrorKind::UnexpectedEof));
            }
            for &byte in &input[..read] {
                if quit_key(prefixed, byte) {
                    return Ok(());
                }
            }
            tokio::task::yield_now().await;
        }
    }

    pub(crate) async fn write(&self, data: &[u8]) -> io::Result<()> {
        timeout(WRITE_TIME, self.write_all(data))
            .await
            .map_err(|_| io::Error::from(io::ErrorKind::TimedOut))?
    }

    async fn write_all(&self, mut data: &[u8]) -> io::Result<()> {
        while !data.is_empty() {
            let mut ready = self.fd.writable().await?;
            match ready.try_io(|fd| rustix::io::write(fd.get_ref(), data).map_err(Into::into)) {
                Err(_) => {}
                Ok(Err(error)) if error.kind() == io::ErrorKind::Interrupted => {}
                Ok(Err(error)) => return Err(error),
                Ok(Ok(0)) => return Err(io::Error::from(io::ErrorKind::WriteZero)),
                Ok(Ok(written)) => data = &data[written..],
            }
        }
        Ok(())
    }

    pub(crate) async fn restore(&mut self) -> io::Result<()> {
        let screen = if self.alternate {
            let result = timeout(RESTORE_TIME, self.write_all(self.restore_sequence()))
                .await
                .map_err(|_| io::Error::from(io::ErrorKind::TimedOut))
                .and_then(|result| result);
            if result.is_ok() {
                self.alternate = false;
            }
            result
        } else {
            Ok(())
        };
        let attributes = self.restore_attributes();
        screen.and(attributes)
    }

    fn restore_sequence(&self) -> &'static [u8] {
        match self.cursor_visible {
            Some(true) => b"\x1b[0m\x1b[?1049l\x1b[?25h",
            Some(false) => b"\x1b[0m\x1b[?1049l\x1b[?25l",
            None => b"\x1b[0m\x1b[?1049l",
        }
    }

    fn restore_attributes(&mut self) -> io::Result<()> {
        if self.raw {
            tcsetattr(self.fd.get_ref(), OptionalActions::Now, &self.original)?;
            self.raw = false;
        }
        Ok(())
    }
}

async fn read(fd: &ReadyFd, bytes: &mut [u8]) -> io::Result<usize> {
    loop {
        let mut ready = fd.readable().await?;
        match ready.try_io(|fd| rustix::io::read(fd.get_ref(), &mut *bytes).map_err(Into::into)) {
            Err(_) => {}
            Ok(Err(error)) if error.kind() == io::ErrorKind::Interrupted => {}
            Ok(result) => return result,
        }
    }
}

impl Drop for Terminal {
    fn drop(&mut self) {
        if self.alternate {
            let _ = rustix::io::write(self.fd.get_ref(), self.restore_sequence());
        }
        let _ = self.restore_attributes();
    }
}

enum Probe {
    Reply(bool),
    Quit,
}

fn quit_key(prefixed: &mut bool, byte: u8) -> bool {
    let quit = *prefixed && byte == b'q';
    *prefixed = byte == 2;
    quit
}

#[derive(Default)]
struct CursorReply {
    matched: [usize; 2],
}

impl CursorReply {
    fn push(&mut self, byte: u8) -> (bool, Option<bool>) {
        let mut part_of_reply = false;
        for (offset, reply) in self
            .matched
            .iter_mut()
            .zip([b"\x1b[?25;1$y", b"\x1b[?25;2$y"])
        {
            let advanced = byte == reply[*offset];
            part_of_reply |= advanced || byte == reply[0];
            *offset = if advanced {
                *offset + 1
            } else {
                usize::from(byte == reply[0])
            };
            if *offset == reply.len() {
                let visible = reply[6] == b'1';
                self.matched = [0; 2];
                return (true, Some(visible));
            }
        }
        (part_of_reply, None)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn restores_the_actual_tty_after_a_blocked_draw() {
        use rustix::{
            fs::fcntl_setfl,
            termios::{Action, tcflow},
        };
        let pair = rustix_openpty::openpty(None, None).unwrap();
        fcntl_setfl(&pair.controller, OFlags::NONBLOCK).unwrap();
        fcntl_setfl(&pair.user, OFlags::NONBLOCK).unwrap();
        let original = tcgetattr(&pair.user).unwrap();
        let mut terminal = Terminal {
            fd: ReadyFd::new(pair.user).unwrap(),
            original,
            raw: false,
            alternate: false,
            cursor_visible: None,
        };
        assert!(matches!(
            terminal.enter(&mut false).await.unwrap(),
            Some(CursorMode::Cell)
        ));
        tcflow(terminal.fd.get_ref(), Action::OOff).unwrap();
        let problem = terminal
            .write(b"draw while output is stopped")
            .await
            .unwrap_err();
        assert_eq!(problem.kind(), io::ErrorKind::TimedOut);
        tcflow(terminal.fd.get_ref(), Action::OOn).unwrap();

        terminal.restore().await.unwrap();
        let after = tcgetattr(terminal.fd.get_ref()).unwrap();
        assert_eq!(after.input_modes, terminal.original.input_modes);
        assert_eq!(after.output_modes, terminal.original.output_modes);
        assert_eq!(after.control_modes, terminal.original.control_modes);
        assert_eq!(after.local_modes, terminal.original.local_modes);
        let controller = ReadyFd::new(pair.controller).unwrap();
        let output = timeout(Duration::from_secs(1), async {
            let mut output = Vec::new();
            let restore = b"\x1b[?1049l";
            while !output.windows(restore.len()).any(|chunk| chunk == restore) {
                let mut bytes = [0; 1024];
                let length = read(&controller, &mut bytes).await.unwrap();
                assert!(length > 0);
                output.extend_from_slice(&bytes[..length]);
            }
            output
        })
        .await
        .expect("restoration was written to the PTY");
        assert!(
            output
                .windows(ALTERNATE.len())
                .any(|chunk| chunk == ALTERNATE)
        );
    }

    #[test]
    fn an_incomplete_cursor_reply_does_not_consume_the_quit_prefix() {
        let mut scan = CursorReply::default();
        let mut prefix = false;
        let mut stopped = false;
        for &byte in b"\x1b[?25;\x02q" {
            let (in_reply, _) = scan.push(byte);
            stopped |= !in_reply && quit_key(&mut prefix, byte);
        }
        assert!(stopped);
    }

    #[test]
    fn cursor_query_ignores_partial_and_unrelated_input() {
        let mut scan = CursorReply::default();
        let replies: Vec<_> = b"q\x1b[?1049;2$y\x1b[?25;8$y\x1b[?25;2$y\x1b[?25;1$y"
            .iter()
            .filter_map(|byte| scan.push(*byte).1)
            .collect();
        assert_eq!(replies, [false, true]);
    }
}
