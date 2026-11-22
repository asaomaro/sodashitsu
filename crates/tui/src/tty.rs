//! Own only the outer Linux terminal and restore the modes that the viewer changes.
use crate::{
    input::{Action, Decoder},
    screen::{CursorMode, Size},
};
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
use tokio::time::{Instant, timeout, timeout_at};

const MODE_QUERY_BYTES: &[u8] = b"\x1b[?25$p\x1b[?1049$p";
const INPUT_MODE_QUERY_BYTES: &[u8] = b"\x1b[?25$p\x1b[?1049$p\x1b[?2004$p";
const MODE_QUERY_TIME: Duration = Duration::from_millis(200);
const WRITE_TIME: Duration = Duration::from_millis(2200);
const RESTORE_TIME: Duration = Duration::from_millis(250);
const ALTERNATE: &[u8] = b"\x1b[?1049h";
const ALTERNATE_AND_PASTE: &[u8] = b"\x1b[?1049h\x1b[?2004h";

pub(crate) struct Terminal {
    fd: ReadyFd,
    original: Termios,
    raw: bool,
    alternate: bool,
    paste_owned: bool,
    cursor_visible: Option<bool>,
}

pub(crate) enum Entered {
    Quit,
    AlreadyAlternate,
    AlternateUnavailable,
    PasteUnavailable,
    Viewer(CursorMode),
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
            paste_owned: false,
            cursor_visible: None,
        })
    }

    pub(crate) async fn enter(
        &mut self,
        prefixed: &mut bool,
        decoder: Option<&mut Decoder>,
    ) -> io::Result<Entered> {
        let mut raw = self.original.clone();
        raw.make_raw();
        tcsetattr(self.fd.get_ref(), OptionalActions::Now, &raw)?;
        self.raw = true;
        let interactive = decoder.is_some();
        let Some(modes) = self.query_modes(prefixed, decoder).await? else {
            return Ok(Entered::Quit);
        };
        match modes.alternate {
            Some(ModeState::Set | ModeState::PermanentlySet) => {
                return Ok(Entered::AlreadyAlternate);
            }
            Some(ModeState::PermanentlyReset) => return Ok(Entered::AlternateUnavailable),
            _ => {}
        }
        if interactive && modes.paste == Some(ModeState::PermanentlyReset) {
            return Ok(Entered::PasteUnavailable);
        }
        self.cursor_visible = match modes.cursor {
            Some(ModeState::Set) => Some(true),
            Some(ModeState::Reset) => Some(false),
            _ => None,
        };
        // A completed portion of a write already belongs to this viewer.
        self.alternate = true;
        self.paste_owned = interactive
            && !matches!(
                modes.paste,
                Some(ModeState::Set | ModeState::PermanentlySet)
            );
        self.write(if self.paste_owned {
            ALTERNATE_AND_PASTE
        } else {
            ALTERNATE
        })
        .await?;
        Ok(Entered::Viewer(if self.cursor_visible.is_some() {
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

    async fn query_modes(
        &self,
        prefixed: &mut bool,
        mut decoder: Option<&mut Decoder>,
    ) -> io::Result<Option<Modes>> {
        let interactive = decoder.is_some();
        let query = if interactive {
            INPUT_MODE_QUERY_BYTES
        } else {
            MODE_QUERY_BYTES
        };
        timeout(MODE_QUERY_TIME, self.write_all(query))
            .await
            .map_err(|_| io::Error::from(io::ErrorKind::TimedOut))??;
        let deadline = Instant::now() + MODE_QUERY_TIME;
        let mut scan = ModeReply::default();
        let mut modes = Modes::default();
        let mut bytes = [0; 128];
        loop {
            let Ok(length) = timeout_at(deadline, self.read_input(&mut bytes)).await else {
                return Ok(Some(modes));
            };
            let length = length?;
            let now = Instant::now();
            for &byte in &bytes[..length] {
                if let Some(decoder) = decoder.as_deref_mut() {
                    let pasted = decoder.pasting();
                    if decoder.feed(&[byte], false, now).contains(&Action::Quit) {
                        return Ok(None);
                    }
                    if pasted || decoder.pasting() {
                        continue;
                    }
                }
                let (part_of_reply, reply) = scan.push(byte);
                if !interactive && !part_of_reply && quit_key(prefixed, byte) {
                    return Ok(None);
                }
                match reply {
                    Some(Reply::Cursor(value)) => {
                        modes.cursor.get_or_insert(value);
                    }
                    Some(Reply::Alternate(value)) => {
                        modes.alternate.get_or_insert(value);
                    }
                    Some(Reply::Paste(value)) => {
                        modes.paste.get_or_insert(value);
                    }
                    None => {}
                }
            }
            if modes.cursor.is_some()
                && modes.alternate.is_some()
                && (!interactive || modes.paste.is_some())
            {
                return Ok(Some(modes));
            }
            tokio::task::yield_now().await;
        }
    }

    pub(crate) async fn quit(&self, prefixed: &mut bool) -> io::Result<()> {
        let mut input = [0; 256];
        loop {
            let read = self.read_input(&mut input).await?;
            for &byte in &input[..read] {
                if quit_key(prefixed, byte) {
                    return Ok(());
                }
            }
            tokio::task::yield_now().await;
        }
    }

    pub(crate) async fn read_input(&self, bytes: &mut [u8]) -> io::Result<usize> {
        let length = read(&self.fd, bytes).await?;
        if length == 0 {
            return Err(io::Error::from(io::ErrorKind::UnexpectedEof));
        }
        Ok(length)
    }

    pub(crate) fn pending_input(&self) -> io::Result<usize> {
        usize::try_from(rustix::io::ioctl_fionread(self.fd.get_ref())?)
            .map_err(|_| io::Error::other("terminal input count is out of range"))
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
            let result = timeout(RESTORE_TIME, self.write_all(&self.restore_sequence()))
                .await
                .map_err(|_| io::Error::from(io::ErrorKind::TimedOut))
                .and_then(|result| result);
            if result.is_ok() {
                self.alternate = false;
                self.paste_owned = false;
            }
            result
        } else {
            Ok(())
        };
        let attributes = self.restore_attributes();
        screen.and(attributes)
    }

    fn restore_sequence(&self) -> Vec<u8> {
        let mut output = Vec::with_capacity(32);
        if self.paste_owned {
            output.extend_from_slice(b"\x1b[?2004l");
        }
        output.extend_from_slice(b"\x1b[0m\x1b[?1049l");
        if let Some(visible) = self.cursor_visible {
            output.extend_from_slice(if visible { b"\x1b[?25h" } else { b"\x1b[?25l" });
        }
        output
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
            let _ = rustix::io::write(self.fd.get_ref(), &self.restore_sequence());
        }
        let _ = self.restore_attributes();
    }
}

#[derive(Default)]
struct Modes {
    cursor: Option<ModeState>,
    alternate: Option<ModeState>,
    paste: Option<ModeState>,
}

fn quit_key(prefixed: &mut bool, byte: u8) -> bool {
    let quit = *prefixed && byte == b'q';
    *prefixed = byte == 2;
    quit
}

#[derive(Default)]
struct ModeReply {
    matched: [usize; 3],
    values: [u8; 3],
}

#[derive(Debug, PartialEq, Eq)]
enum Reply {
    Cursor(ModeState),
    Alternate(ModeState),
    Paste(ModeState),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ModeState {
    Unsupported,
    Set,
    Reset,
    PermanentlySet,
    PermanentlyReset,
}

impl ModeReply {
    fn push(&mut self, byte: u8) -> (bool, Option<Reply>) {
        let mut part_of_reply = false;
        let patterns = [
            b"\x1b[?25;#$y".as_slice(),
            b"\x1b[?1049;#$y".as_slice(),
            b"\x1b[?2004;#$y".as_slice(),
        ];
        for (index, (offset, reply)) in self.matched.iter_mut().zip(patterns).enumerate() {
            let advanced = if reply[*offset] == b'#' {
                self.values[index] = byte;
                matches!(byte, b'0'..=b'4')
            } else {
                byte == reply[*offset]
            };
            part_of_reply |= advanced || byte == reply[0];
            *offset = if advanced {
                *offset + 1
            } else {
                usize::from(byte == reply[0])
            };
            if *offset == reply.len() {
                let value = match self.values[index] {
                    b'1' => ModeState::Set,
                    b'2' => ModeState::Reset,
                    b'3' => ModeState::PermanentlySet,
                    b'4' => ModeState::PermanentlyReset,
                    _ => ModeState::Unsupported,
                };
                self.matched = [0; 3];
                return (
                    true,
                    Some(match index {
                        0 => Reply::Cursor(value),
                        1 => Reply::Alternate(value),
                        _ => Reply::Paste(value),
                    }),
                );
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
            paste_owned: false,
            cursor_visible: None,
        };
        assert!(matches!(
            terminal.enter(&mut false, None).await.unwrap(),
            Entered::Viewer(CursorMode::Cell)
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
        let mut scan = ModeReply::default();
        let mut prefix = false;
        let mut stopped = false;
        for &byte in b"\x1b[?25;\x02q" {
            let (in_reply, _) = scan.push(byte);
            stopped |= !in_reply && quit_key(&mut prefix, byte);
        }
        assert!(stopped);
    }

    #[test]
    fn mode_queries_ignore_partial_and_unrelated_input() {
        let mut scan = ModeReply::default();
        let replies: Vec<_> =
            b"q\x1b[?1049;2$y\x1b[?25;8$y\x1b[?25;4$y\x1b[?25;1$y\x1b[?1049;3$y\x1b[?1049;0$y"
                .iter()
                .filter_map(|byte| scan.push(*byte).1)
                .collect();
        assert_eq!(
            replies,
            [
                Reply::Alternate(ModeState::Reset),
                Reply::Cursor(ModeState::PermanentlyReset),
                Reply::Cursor(ModeState::Set),
                Reply::Alternate(ModeState::PermanentlySet),
                Reply::Alternate(ModeState::Unsupported),
            ]
        );
    }
}
