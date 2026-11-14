//! Bounded stderr history preserving JavaScript UTF-16 slicing semantics.
//! The caller keeps the transport packet permit until push returns.
use std::{collections::VecDeque, fmt};
pub const LOG_LINES: usize = 200;
pub const LOG_UNITS: usize = 4096;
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
    pub lines: Vec<Vec<u16>>,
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
    carry: Vec<u16>,
    ring: VecDeque<Vec<u16>>,
    dropped: u64,
    finished: bool,
}
impl Default for LogBuffer {
    fn default() -> Self {
        Self {
            pending: [0; 3],
            pending_len: 0,
            carry: Vec::with_capacity(LOG_UNITS * 2 + 2),
            ring: VecDeque::with_capacity(LOG_LINES),
            dropped: 0,
            finished: false,
        }
    }
}
impl fmt::Debug for LogBuffer {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("LogBuffer")
            .field("lines", &self.ring.len())
            .field("carry_units", &self.carry.len())
            .field("pending_bytes", &self.pending_len)
            .field("dropped", &self.dropped)
            .field("finished", &self.finished)
            .finish()
    }
}
fn sanitize(unit: u16) -> u16 {
    match unit {
        0..=31 | 127 | 0x202a..=0x202e | 0x2066..=0x2069 => b'?' as u16,
        _ => unit,
    }
}
impl LogBuffer {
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
        let length = self.pending_len + data.len();
        self.pending_len = trailing_incomplete(&buffer[..length]);
        let complete = length - self.pending_len;
        self.pending[..self.pending_len].copy_from_slice(&buffer[complete..length]);
        self.carry
            .extend(String::from_utf8_lossy(&buffer[..complete]).encode_utf16());
        self.cut();
        Ok(())
    }
    fn record(&mut self, raw: Vec<u16>) {
        let mut line: Vec<u16> = raw.into_iter().take(LOG_UNITS).map(sanitize).collect();
        line.shrink_to_fit();
        if self.ring.len() == LOG_LINES {
            self.ring.pop_front();
            self.dropped = self.dropped.saturating_add(1);
        }
        self.ring.push_back(line);
    }
    fn cut(&mut self) {
        while let Some(nl) = self.carry.iter().position(|&unit| unit == 10) {
            let raw = self.carry.drain(..nl).take(LOG_UNITS).collect();
            self.carry.remove(0);
            self.record(raw);
        }
        while self.carry.len() >= LOG_UNITS {
            let raw = self.carry.drain(..LOG_UNITS).collect();
            self.record(raw);
        }
    }
    pub fn finish(&mut self) {
        if self.finished {
            return;
        }
        self.finished = true;
        if self.pending_len > 0 {
            self.carry
                .extend(String::from_utf8_lossy(&self.pending[..self.pending_len]).encode_utf16());
            self.pending_len = 0;
        }
        self.cut();
        if !self.carry.is_empty() {
            let raw = std::mem::take(&mut self.carry);
            self.record(raw);
        }
    }
    pub fn snapshot(&self) -> LogSnapshot {
        let mut lines: Vec<_> = self.ring.iter().cloned().collect();
        if !self.carry.is_empty() {
            lines.push(self.carry.iter().copied().map(sanitize).collect());
        }
        LogSnapshot {
            lines,
            dropped: self.dropped,
        }
    }
}

// StringDecoder buffers structurally incomplete sequences even when a prefix
// already proves overlong/surrogate/out-of-range. Decode replacements only when
// the advertised width is present, an unexpected lead arrives, or EOF occurs.
fn trailing_incomplete(bytes: &[u8]) -> usize {
    if bytes.last().is_none_or(|b| b & 0x80 == 0) {
        return 0;
    }
    for (offset, &byte) in bytes.iter().rev().take(4).enumerate() {
        let count = offset + 1;
        if byte & 0xc0 == 0x80 {
            if count == 4 || count == bytes.len() {
                return 0;
            }
        } else {
            let width = if byte & 0xe0 == 0xc0 {
                2
            } else if byte & 0xf0 == 0xe0 {
                3
            } else if byte & 0xf8 == 0xf0 {
                4
            } else {
                0
            };
            return if count < width { count } else { 0 };
        }
    }
    0
}
