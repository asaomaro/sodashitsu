//! Strict UTF-8 NDJSON framing. Input queue backpressure belongs to the caller.
use std::{collections::VecDeque, fmt};
pub const DEFAULT_LINE_MAX_BYTES: usize = 4 * 1024 * 1024;
#[derive(Debug, PartialEq, Eq)]
pub enum LineItem {
    Line {
        text: String,
        bytes: usize,
    },
    /// The line contains at least this many bytes, not its eventual full length.
    TooLong {
        bytes: usize,
    },
    BadUtf8 {
        bytes: usize,
    },
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LineError {
    InvalidLimit,
}
impl fmt::Display for LineError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("invalid line byte limit")
    }
}
impl std::error::Error for LineError {}
#[derive(Debug)]
struct Segment {
    data: Vec<u8>,
    position: usize,
}
#[derive(Debug)]
pub struct LineReader {
    max_bytes: usize,
    max_blank_bytes: usize,
    segments: VecDeque<Segment>,
    tail: Vec<u8>,
    discarding: bool,
}
impl Default for LineReader {
    fn default() -> Self {
        Self::new(DEFAULT_LINE_MAX_BYTES).expect("constant line limit")
    }
}
impl LineReader {
    pub fn new(max_bytes: usize) -> Result<Self, LineError> {
        Self::with_blank_limit(max_bytes, max_bytes)
    }

    /// Set a smaller limit for whitespace-only lines before ignoring them.
    pub fn with_blank_limit(max_bytes: usize, max_blank_bytes: usize) -> Result<Self, LineError> {
        if !(1..=DEFAULT_LINE_MAX_BYTES).contains(&max_bytes)
            || !(1..=max_bytes).contains(&max_blank_bytes)
        {
            return Err(LineError::InvalidLimit);
        }
        Ok(Self {
            max_bytes,
            max_blank_bytes,
            segments: VecDeque::new(),
            tail: Vec::new(),
            discarding: false,
        })
    }
    /// Unconsumed input bytes, not allocated capacity. Caller bounds queued pushes.
    pub fn held_bytes(&self) -> usize {
        self.segments.iter().fold(self.tail.len(), |n, s| {
            n.saturating_add(s.data.len() - s.position)
        })
    }
    /// Length of the unfinished line after complete items have been drained.
    /// A trailing CR belongs to the frame terminator if a newline follows.
    pub fn pending_line_bytes(&self) -> usize {
        self.tail.len() - usize::from(self.tail.last() == Some(&b'\r'))
    }

    pub fn push(&mut self, chunk: &[u8]) {
        if !chunk.is_empty() {
            self.segments.push_back(Segment {
                data: chunk.to_vec(),
                position: 0,
            });
        }
    }
    pub fn next_item(&mut self) -> Option<LineItem> {
        loop {
            let segment = self.segments.front_mut()?;
            let remaining = &segment.data[segment.position..];
            let newline = remaining.iter().position(|b| *b == b'\n');
            let part = &remaining[..newline.unwrap_or(remaining.len())];
            let total = self.tail.len().saturating_add(part.len());
            let last = part.last().or_else(|| self.tail.last());
            let overflow =
                !self.discarding && total > self.max_bytes + usize::from(last == Some(&b'\r'));
            if !self.discarding && !overflow {
                if total > self.tail.capacity() {
                    let capacity = self
                        .tail
                        .capacity()
                        .saturating_mul(2)
                        .max(total)
                        .min(self.max_bytes + 1);
                    self.tail.reserve_exact(capacity - self.tail.len());
                }
                self.tail.extend_from_slice(part);
            }
            segment.position += part.len() + usize::from(newline.is_some());
            if segment.position == segment.data.len() {
                self.segments.pop_front();
            }
            if self.discarding {
                if newline.is_some() {
                    self.discarding = false;
                }
                continue;
            }
            if overflow {
                self.tail.clear();
                self.discarding = newline.is_none();
                return Some(LineItem::TooLong {
                    bytes: self.max_bytes + 1,
                });
            }
            if newline.is_none() {
                continue;
            }
            let mut line = std::mem::take(&mut self.tail);
            if line.last() == Some(&b'\r') {
                line.pop();
            }
            let bytes = line.len();
            if line.iter().all(|b| matches!(b, b' ' | b'\t' | b'\r')) {
                if bytes > self.max_blank_bytes {
                    return Some(LineItem::TooLong {
                        bytes: self.max_blank_bytes + 1,
                    });
                }
                continue;
            }
            line.shrink_to_fit();
            return Some(match String::from_utf8(line) {
                Ok(text) => LineItem::Line { text, bytes },
                Err(_) => LineItem::BadUtf8 { bytes },
            });
        }
    }
}
