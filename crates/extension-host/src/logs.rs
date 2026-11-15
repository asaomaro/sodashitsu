//! Bounded UTF-8 stderr history with character-safe byte limits.
use std::{collections::VecDeque, fmt};
pub const LOG_LINES: usize = 200;
pub const LOG_LINE_BYTES: usize = 4096;
pub const LOG_CHUNK_BYTES: usize = 4096;
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LogError {
    TooLarge,
    Finished,
}
impl fmt::Display for LogError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::TooLarge => "stderr chunk exceeds 4096 bytes",
            Self::Finished => "stderr log is finished",
        })
    }
}
impl std::error::Error for LogError {}
pub struct LogSnapshot {
    pub lines: Vec<String>,
    pub dropped: u64,
}
impl fmt::Debug for LogSnapshot {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("LogSnapshot")
            .field("lines", &self.lines.len())
            .field("dropped", &self.dropped)
            .finish()
    }
}
pub struct LogBuffer {
    pending: [u8; 3],
    pending_len: usize,
    carry: String,
    ring: VecDeque<String>,
    dropped: u64,
    finished: bool,
    soft_break: bool,
}
impl Default for LogBuffer {
    fn default() -> Self {
        Self {
            pending: [0; 3],
            pending_len: 0,
            carry: String::with_capacity(LOG_LINE_BYTES),
            ring: VecDeque::with_capacity(LOG_LINES),
            dropped: 0,
            finished: false,
            soft_break: false,
        }
    }
}
impl fmt::Debug for LogBuffer {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("LogBuffer")
            .field("lines", &self.ring.len())
            .field("carry_bytes", &self.carry.len())
            .field("pending_bytes", &self.pending_len)
            .field("dropped", &self.dropped)
            .field("finished", &self.finished)
            .finish()
    }
}
impl LogBuffer {
    fn record(&mut self) {
        let mut line = std::mem::replace(&mut self.carry, String::with_capacity(LOG_LINE_BYTES));
        line.shrink_to_fit();
        if self.ring.len() == LOG_LINES {
            self.ring.pop_front();
            self.dropped = self.dropped.saturating_add(1);
        }
        self.ring.push_back(line);
    }
    fn character(&mut self, c: char) {
        if c == '\n' {
            if self.carry.is_empty() && self.soft_break {
                self.soft_break = false;
                return;
            }
            self.record();
            self.soft_break = false;
            return;
        }
        let c = if c.is_control() || matches!(c,'\u{202a}'..='\u{202e}'|'\u{2066}'..='\u{2069}') {
            '?'
        } else {
            c
        };
        if self.carry.len() + c.len_utf8() > LOG_LINE_BYTES {
            self.record();
        }
        self.soft_break = false;
        self.carry.push(c);
        if self.carry.len() == LOG_LINE_BYTES {
            self.record();
            self.soft_break = true;
        }
    }
    pub fn push(&mut self, data: &[u8]) -> Result<(), LogError> {
        if self.finished {
            return Err(LogError::Finished);
        }
        if data.len() > LOG_CHUNK_BYTES {
            return Err(LogError::TooLarge);
        }
        let mut buffer = [0; LOG_CHUNK_BYTES + 3];
        buffer[..self.pending_len].copy_from_slice(&self.pending[..self.pending_len]);
        buffer[self.pending_len..self.pending_len + data.len()].copy_from_slice(data);
        let mut rest = &buffer[..self.pending_len + data.len()];
        self.pending_len = 0;
        while !rest.is_empty() {
            match std::str::from_utf8(rest) {
                Ok(text) => {
                    for c in text.chars() {
                        self.character(c);
                    }
                    break;
                }
                Err(error) => {
                    let valid = error.valid_up_to();
                    for c in std::str::from_utf8(&rest[..valid])
                        .expect("validated UTF-8 prefix")
                        .chars()
                    {
                        self.character(c);
                    }
                    rest = &rest[valid..];
                    if let Some(n) = error.error_len() {
                        self.character('\u{fffd}');
                        rest = &rest[n..];
                    } else {
                        self.pending_len = rest.len();
                        self.pending[..self.pending_len].copy_from_slice(rest);
                        break;
                    }
                }
            }
        }
        Ok(())
    }
    pub fn finish(&mut self) {
        if self.finished {
            return;
        }
        self.finished = true;
        if self.pending_len > 0 {
            self.pending_len = 0;
            self.character('\u{fffd}');
        }
        if !self.carry.is_empty() {
            self.record();
        }
    }
    pub fn snapshot(&self) -> LogSnapshot {
        let mut lines: Vec<_> = self.ring.iter().cloned().collect();
        if !self.carry.is_empty() {
            lines.push(self.carry.clone());
        }
        LogSnapshot {
            lines,
            dropped: self.dropped,
        }
    }
}
