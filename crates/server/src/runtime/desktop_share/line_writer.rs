//! Fenced, nonblocking writes to the owned helper's NDJSON stdin.
use std::{
    io::{self, Write},
    thread,
    time::{Duration, Instant},
};
const MAX_LINE: usize = 16 * 1024;
const POLL: Duration = Duration::from_millis(5);
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::runtime) enum Outcome {
    Sent,
    Rejected,
    Unknown,
}
#[derive(Clone, Copy)]
pub(in crate::runtime) enum Cleanup {
    Release,
    Stop,
}
/// `write` must be nonblocking. A poisoned line can only be resolved by child
/// teardown; no subsequent command or cleanup is appended to that line.
pub(in crate::runtime) struct LineWriter<W> {
    write: W,
    poisoned: bool,
}
impl<W: Write> LineWriter<W> {
    pub fn new(write: W) -> Self {
        Self {
            write,
            poisoned: false,
        }
    }
    pub fn poisoned(&self) -> bool {
        self.poisoned
    }
    /// `poll` holds the existing caller/source/policy gate through the actual
    /// nonblocking write, returning None when the bound authority is retired.
    pub fn send(
        &mut self,
        line: &[u8],
        deadline: Instant,
        mut poll: impl FnMut(&mut W, &[u8]) -> Option<io::Result<usize>>,
    ) -> Outcome {
        self.send_with_limit(line, deadline, MAX_LINE, &mut poll)
    }
    /// Only a previously validated clipboard write may use the larger limit.
    pub fn send_with_limit(
        &mut self,
        line: &[u8],
        deadline: Instant,
        limit: usize,
        mut poll: impl FnMut(&mut W, &[u8]) -> Option<io::Result<usize>>,
    ) -> Outcome {
        if self.poisoned
            || line.is_empty()
            || line.len() > limit
            || line.last() != Some(&b'\n')
            || line[..line.len() - 1].contains(&b'\n')
        {
            return Outcome::Rejected;
        }
        let mut offset = 0;
        while offset < line.len() {
            if Instant::now() >= deadline {
                return self.failed(offset);
            }
            match poll(&mut self.write, &line[offset..]) {
                None => return self.failed(offset),
                Some(Ok(0)) => return self.failed(offset),
                Some(Ok(n)) if n <= line.len() - offset => offset += n,
                Some(Ok(_)) => return self.failed(offset),
                Some(Err(error))
                    if matches!(
                        error.kind(),
                        io::ErrorKind::WouldBlock | io::ErrorKind::Interrupted
                    ) =>
                {
                    thread::sleep(POLL)
                }
                Some(Err(_)) => return self.failed(offset),
            }
        }
        Outcome::Sent
    }
    fn failed(&mut self, offset: usize) -> Outcome {
        if offset > 0 {
            self.poisoned = true;
            Outcome::Unknown
        } else {
            Outcome::Rejected
        }
    }
    /// After retirement only fixed neutralization messages are eligible; never
    /// splice them into an incomplete prior command.
    pub fn cleanup(&mut self, kind: Cleanup, deadline: Instant) -> bool {
        if self.poisoned {
            return false;
        }
        let line: &[u8] = match kind {
            Cleanup::Release => b"{\"type\":\"release\"}\n",
            Cleanup::Stop => b"{\"type\":\"stop\"}\n",
        };
        self.send(line, deadline, |out, bytes| Some(out.write(bytes))) == Outcome::Sent
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn clipboard_line_uses_explicit_budget_and_partial_revocation_poison() {
        let line = [vec![b'x'; 20_000], vec![b'\n']].concat();
        let mut normal = LineWriter::new(Vec::<u8>::new());
        assert_eq!(
            normal.send(
                &line,
                Instant::now() + Duration::from_secs(1),
                |out, bytes| Some(out.write(bytes))
            ),
            Outcome::Rejected
        );
        let mut clip = LineWriter::new(Vec::<u8>::new());
        let mut polls = 0;
        assert_eq!(
            clip.send_with_limit(
                &line,
                Instant::now() + Duration::from_secs(1),
                sodashitsu_protocol::desktop_view::CLIPBOARD_BYTES,
                |out, bytes| {
                    polls += 1;
                    if polls == 1 {
                        Some(out.write(&bytes[..3]))
                    } else {
                        None
                    }
                }
            ),
            Outcome::Unknown
        );
        assert!(clip.poisoned());
        assert!(!clip.cleanup(Cleanup::Stop, Instant::now() + Duration::from_secs(1)));
    }
    #[test]
    fn revoked_partial_input_is_unknown_and_cannot_be_followed_by_cleanup() {
        let mut writer = LineWriter::new(Vec::<u8>::new());
        let mut polls = 0;
        let result = writer.send(
            b"{\"type\":\"input\"}\n",
            Instant::now() + Duration::from_secs(1),
            |out, bytes| {
                polls += 1;
                if polls == 1 {
                    Some(out.write(&bytes[..3]))
                } else {
                    None
                }
            },
        );
        assert_eq!(result, Outcome::Unknown);
        assert!(writer.poisoned());
        assert!(!writer.cleanup(Cleanup::Release, Instant::now() + Duration::from_secs(1)));
        assert_eq!(writer.write, b"{\"t");
    }
    #[test]
    fn revoked_before_first_write_is_rejected_and_allows_fixed_cleanup() {
        let mut writer = LineWriter::new(Vec::<u8>::new());
        assert_eq!(
            writer.send(b"{}\n", Instant::now() + Duration::from_secs(1), |_, _| {
                None
            }),
            Outcome::Rejected
        );
        assert!(writer.cleanup(Cleanup::Release, Instant::now() + Duration::from_secs(1)));
        assert_eq!(writer.write, b"{\"type\":\"release\"}\n");
    }
}
