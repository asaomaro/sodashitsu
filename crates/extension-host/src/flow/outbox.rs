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
struct Entry<M> {
    text: Box<str>,
    delivery: Delivery,
    dropped: Option<u64>,
    _metadata: Option<M>,
}
impl<M> Entry<M> {
    fn bytes(&self) -> usize {
        self.text.len() + 1
    }
}
/// Bounded queue of serialized lines, with LF charged but not stored.
/// Only acknowledge a front line after its destination has accepted ownership.
#[derive(Debug)]
pub struct TaggedOutbox<M> {
    queue: VecDeque<Entry<M>>,
    bytes: usize,
    drops: u64,
    stopped: bool,
}
pub type Outbox = TaggedOutbox<()>;
impl<M> Default for TaggedOutbox<M> {
    fn default() -> Self {
        Self {
            queue: VecDeque::new(),
            bytes: 0,
            drops: 0,
            stopped: false,
        }
    }
}
impl<M> TaggedOutbox<M> {
    /// Combine upstream droppable losses with this queue's own losses. Required
    /// frames must stop their run instead of calling this method.
    pub fn note_dropped(&mut self, count: u64) {
        self.drops = self.drops.saturating_add(count);
        self.report_drops();
    }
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
                _metadata: None,
            });
            self.drops = 0;
        }
    }
    /// `StopRequired` is sticky: callers must stop the extension, not ignore this result.
    /// `Panes` may be used only for a serialized ext.panes notification.
    pub fn enqueue(&mut self, text: String, delivery: Delivery) -> Result<Enqueued, InvalidLine> {
        self.enqueue_tagged(text, delivery, None)
    }
    /// Auxiliary metadata is owned by the entry and dropped on eviction or
    /// replacement. Its size must be bounded by the caller; byte stats count wire data.
    pub(crate) fn enqueue_tagged(
        &mut self,
        text: String,
        delivery: Delivery,
        metadata: Option<M>,
    ) -> Result<Enqueued, InvalidLine> {
        self.enqueue_tagged_observed(text, delivery, metadata, drop)
    }
    /// Immediately transfers unsent metadata on eviction, replacement or rejection.
    /// No deferred metadata queue is allocated. Successful ACK is a separate path.
    pub(crate) fn enqueue_tagged_observed(
        &mut self,
        text: String,
        delivery: Delivery,
        metadata: Option<M>,
        mut discarded: impl FnMut(Option<M>),
    ) -> Result<Enqueued, InvalidLine> {
        if text.as_bytes().contains(&b'\n') {
            discarded(metadata);
            return Err(InvalidLine);
        }
        if self.stopped {
            discarded(metadata);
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
                discarded(metadata);
                return Ok(Enqueued::Dropped);
            }
            self.bytes = self.bytes - old_bytes + bytes;
            let old = std::mem::replace(
                &mut self.queue[index],
                Entry {
                    text: text.into_boxed_str(),
                    delivery,
                    dropped: None,
                    _metadata: metadata,
                },
            );
            discarded(old._metadata);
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
            discarded(old._metadata);
        }
        if !self.fits(bytes) {
            if delivery != Delivery::Required {
                self.drops = self.drops.saturating_add(1);
                discarded(metadata);
                return Ok(Enqueued::Dropped);
            }
            self.stopped = true;
            discarded(metadata);
            return Ok(Enqueued::StopRequired);
        }
        self.queue.push_back(Entry {
            text: text.into_boxed_str(),
            delivery,
            dropped: None,
            _metadata: metadata,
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
    #[cfg(feature = "controller")]
    pub(crate) fn front_metadata(&mut self) -> Option<&M> {
        self.report_drops();
        self.queue.front().and_then(|e| e._metadata.as_ref())
    }
    /// Explicit security revocation: this is deliberately not a successful send.
    #[cfg(feature = "controller")]
    pub(crate) fn discard_front(&mut self) {
        let _ = self.ack_front();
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

#[cfg(all(test, feature = "controller"))]
mod metadata_tests {
    use super::*;
    use std::sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    };
    struct Tag(u64, Arc<AtomicUsize>);
    impl Drop for Tag {
        fn drop(&mut self) {
            self.1.fetch_add(1, Ordering::Relaxed);
        }
    }
    #[test]
    fn coalescing_and_eviction_drop_the_exact_owned_metadata() {
        let drops = Arc::new(AtomicUsize::new(0));
        let mut q = TaggedOutbox::default();
        q.enqueue_tagged("old".into(), Delivery::Panes, Some(Tag(1, drops.clone())))
            .unwrap();
        q.enqueue_tagged("new".into(), Delivery::Panes, Some(Tag(2, drops.clone())))
            .unwrap();
        assert_eq!(drops.load(Ordering::Relaxed), 1);
        assert_eq!(q.front_metadata().unwrap().0, 2);
        for _ in 0..OUT_QUEUE_LINES {
            q.enqueue("r".into(), Delivery::Required).unwrap();
        }
        assert_eq!(drops.load(Ordering::Relaxed), 2);
        assert!(q.front_metadata().is_none());
    }

    #[test]
    fn observed_replacement_eviction_and_rejection_transfer_exact_metadata_once() {
        let dropped = Arc::new(AtomicUsize::new(0));
        let mut q = TaggedOutbox::default();
        let mut observed = Vec::new();
        q.enqueue_tagged_observed(
            "old".into(),
            Delivery::Panes,
            Some(Tag(1, dropped.clone())),
            |tag| {
                if let Some(tag) = tag {
                    observed.push(tag.0);
                }
            },
        )
        .unwrap();
        q.enqueue_tagged_observed(
            "new".into(),
            Delivery::Panes,
            Some(Tag(2, dropped.clone())),
            |tag| {
                if let Some(tag) = tag {
                    observed.push(tag.0);
                }
            },
        )
        .unwrap();
        assert_eq!(observed, vec![1]);
        for _ in 0..OUT_QUEUE_LINES {
            q.enqueue_tagged_observed("r".into(), Delivery::Required, None, |tag| {
                if let Some(tag) = tag {
                    observed.push(tag.0);
                }
            })
            .unwrap();
        }
        assert_eq!(observed, vec![1, 2]);
        assert_eq!(
            q.enqueue_tagged_observed(
                "rejected".into(),
                Delivery::Droppable,
                Some(Tag(3, dropped.clone())),
                |tag| {
                    if let Some(tag) = tag {
                        observed.push(tag.0);
                    }
                }
            )
            .unwrap(),
            Enqueued::Dropped
        );
        assert_eq!(observed, vec![1, 2, 3]);
        assert_eq!(dropped.load(Ordering::Relaxed), 3);
        assert!(!q.stats().stop_required);
    }
}
