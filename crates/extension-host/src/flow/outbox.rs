use super::{OUT_QUEUE_BYTES, OUT_QUEUE_LINES};
use std::collections::VecDeque;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Delivery {
    Required,
    Droppable,
    Panes,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Enqueued {
    Queued,
    Replaced,
    Dropped,
    StopRequired,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InvalidLine;
impl std::fmt::Display for InvalidLine {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("outbox lines must not contain LF")
    }
}
impl std::error::Error for InvalidLine {}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Stats {
    pub lines: usize,
    pub bytes: usize,
    pub pending_drops: u64,
    pub stop_required: bool,
}
#[derive(Debug)]
struct Entry {
    text: Box<str>,
    delivery: Delivery,
    dropped: Option<u64>,
}
impl Entry {
    fn bytes(&self) -> usize {
        self.text.len() + 1
    }
}
/// Bounded queue of serialized lines, with LF charged but not stored.
/// Only acknowledge a front line after its destination has accepted ownership.
#[derive(Debug, Default)]
pub struct Outbox {
    queue: VecDeque<Entry>,
    bytes: usize,
    drops: u64,
    stopped: bool,
}
impl Outbox {
    fn fits(&self, bytes: usize) -> bool {
        self.queue.len() < OUT_QUEUE_LINES && bytes <= OUT_QUEUE_BYTES - self.bytes
    }
    fn report_drops(&mut self) {
        if self.drops == 0 {
            return;
        }
        let text = format!("{{\"type\":\"ext.dropped\",\"count\":{}}}", self.drops);
        if self.fits(text.len() + 1) {
            self.bytes += text.len() + 1;
            self.queue.push_back(Entry {
                text: text.into_boxed_str(),
                delivery: Delivery::Droppable,
                dropped: Some(self.drops),
            });
            self.drops = 0;
        }
    }
    /// `StopRequired` is sticky: callers must stop the extension, not ignore this result.
    /// `Panes` may be used only for a serialized ext.panes notification.
    pub fn enqueue(&mut self, text: String, delivery: Delivery) -> Result<Enqueued, InvalidLine> {
        if text.as_bytes().contains(&b'\n') {
            return Err(InvalidLine);
        }
        if self.stopped {
            return Ok(Enqueued::StopRequired);
        }
        let bytes = text.len() + 1;
        if delivery == Delivery::Panes
            && let Some(index) = self
                .queue
                .iter()
                .position(|e| e.delivery == Delivery::Panes)
        {
            let old_bytes = self.queue[index].bytes();
            if bytes > OUT_QUEUE_BYTES - (self.bytes - old_bytes) {
                self.drops = self.drops.saturating_add(1);
                return Ok(Enqueued::Dropped);
            }
            self.bytes = self.bytes - old_bytes + bytes;
            self.queue[index] = Entry {
                text: text.into_boxed_str(),
                delivery,
                dropped: None,
            };
            self.report_drops();
            return Ok(Enqueued::Replaced);
        }
        while !self.fits(bytes) {
            let Some(index) = self
                .queue
                .iter()
                .position(|e| e.delivery != Delivery::Required)
            else {
                break;
            };
            let old = self.queue.remove(index).unwrap();
            self.bytes -= old.bytes();
            self.drops = self.drops.saturating_add(old.dropped.unwrap_or(1));
        }
        if !self.fits(bytes) {
            if delivery != Delivery::Required {
                self.drops = self.drops.saturating_add(1);
                return Ok(Enqueued::Dropped);
            }
            self.stopped = true;
            return Ok(Enqueued::StopRequired);
        }
        self.queue.push_back(Entry {
            text: text.into_boxed_str(),
            delivery,
            dropped: None,
        });
        self.bytes += bytes;
        self.report_drops();
        Ok(Enqueued::Queued)
    }
    /// No removal: on destination backpressure the line stays here.
    pub fn front(&mut self) -> Option<&str> {
        self.report_drops();
        self.queue.front().map(|e| e.text.as_ref())
    }
    /// Remove only after successful destination acceptance. An empty queue is harmless.
    pub fn ack_front(&mut self) -> Option<String> {
        let entry = self.queue.pop_front()?;
        self.bytes -= entry.bytes();
        Some(entry.text.into_string())
    }
    pub fn stats(&self) -> Stats {
        Stats {
            lines: self.queue.len(),
            bytes: self.bytes,
            pending_drops: self.drops,
            stop_required: self.stopped,
        }
    }
}
