use std::collections::VecDeque;

pub const DEFAULT_LINE_MAX_BYTES: usize = 4 * 1024 * 1024;

#[derive(Debug, PartialEq, Eq)]
pub enum LineItem {
    Line { text: String, bytes: usize },
    TooLong { bytes: usize },
    BadUtf8 { bytes: usize },
}

#[derive(Debug)]
enum Segment {
    Bytes { data: Vec<u8>, position: usize },
    Mark(LineItem),
}

/// Matches the existing extension LineReader. This does not bound the completed
/// input queue; its caller must apply transport backpressure and chunk limits.
#[derive(Debug)]
pub struct LineReader {
    max_bytes: usize,
    segments: VecDeque<Segment>,
    tail: Vec<u8>,
    discarding: bool,
}
impl Default for LineReader {
    fn default() -> Self {
        Self::new(DEFAULT_LINE_MAX_BYTES)
    }
}
impl LineReader {
    pub fn new(max_bytes: usize) -> Self {
        Self {
            max_bytes,
            segments: VecDeque::new(),
            tail: Vec::new(),
            discarding: false,
        }
    }
    /// Unconsumed bytes, not the total allocated capacity of the reader.
    pub fn held_bytes(&self) -> usize {
        self.tail.len()
            + self
                .segments
                .iter()
                .map(|s| match s {
                    Segment::Bytes { data, position } => data.len() - position,
                    Segment::Mark(_) => 0,
                })
                .sum::<usize>()
    }
    pub fn push(&mut self, mut chunk: &[u8]) {
        if self.discarding {
            let Some(index) = chunk.iter().position(|b| *b == b'\n') else {
                return;
            };
            self.discarding = false;
            chunk = &chunk[index + 1..];
        }
        if chunk.is_empty() {
            return;
        }
        if let Some(last) = chunk.iter().rposition(|b| *b == b'\n') {
            let mut complete = std::mem::take(&mut self.tail);
            complete.extend_from_slice(&chunk[..=last]);
            self.segments.push_back(Segment::Bytes {
                data: complete,
                position: 0,
            });
            if last + 1 < chunk.len() {
                self.add_tail(&chunk[last + 1..]);
            }
        } else {
            self.add_tail(chunk);
        }
    }
    fn add_tail(&mut self, chunk: &[u8]) {
        let bytes = self.tail.len() + chunk.len();
        if bytes > self.max_bytes {
            self.segments
                .push_back(Segment::Mark(LineItem::TooLong { bytes }));
            self.tail.clear();
            self.discarding = true;
        } else {
            self.tail.extend_from_slice(chunk);
        }
    }
    pub fn next_item(&mut self) -> Option<LineItem> {
        loop {
            if matches!(self.segments.front()?, Segment::Mark(_))
                && let Segment::Mark(item) = self.segments.pop_front()?
            {
                return Some(item);
            }
            let (item, finished) = match self.segments.front_mut()? {
                Segment::Bytes { data, position } => {
                    let start = *position;
                    let end = data[start..]
                        .iter()
                        .position(|b| *b == b'\n')
                        .map_or(data.len(), |n| start + n);
                    *position = (end + 1).min(data.len());
                    let mut line = &data[start..end];
                    if line.last() == Some(&b'\r') {
                        line = &line[..line.len() - 1];
                    }
                    let bytes = line.len();
                    let item = if bytes > self.max_bytes {
                        Some(LineItem::TooLong { bytes })
                    } else if line
                        .iter()
                        .all(|b| matches!(b, b' ' | b'\t' | b'\r' | b'\n'))
                    {
                        None
                    } else {
                        let text = line.strip_prefix(&[0xef, 0xbb, 0xbf]).unwrap_or(line);
                        Some(match std::str::from_utf8(text) {
                            Ok(text) => LineItem::Line {
                                text: text.to_owned(),
                                bytes,
                            },
                            Err(_) => LineItem::BadUtf8 { bytes },
                        })
                    };
                    (item, *position == data.len())
                }
                Segment::Mark(_) => unreachable!("marks were removed above"),
            };
            if finished {
                self.segments.pop_front();
            }
            if item.is_some() {
                return item;
            }
        }
    }
}
