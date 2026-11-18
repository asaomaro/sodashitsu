//! Byte accounting only. The host reports actual read/write/job settlement.
use crate::{Error, Result, limits, nonnil};
use std::collections::VecDeque;
use uuid::Uuid;

struct Direction {
    queue: VecDeque<u8>,
    queued: usize,
    total: u64,
    consumed: u64,
    pending_window: u64,
    eof: bool,
}
impl Direction {
    fn new() -> Self {
        Self {
            queue: VecDeque::new(),
            queued: 0,
            total: 0,
            consumed: 0,
            pending_window: 0,
            eof: false,
        }
    }
    fn purge(&mut self) {
        self.queue.clear();
        self.queued = 0;
    }
}
struct Channel {
    id: Uuid,
    opened: bool,
    closing: bool,
    rejected: bool,
    outgoing: Direction,
    incoming: Direction,
    in_flight: Option<usize>,
    finish_send: bool,
    half_close_started: bool,
    close_started: bool,
    close_written: bool,
    peer_close: bool,
    closed_written: bool,
    peer_closed: bool,
    settled: bool,
}
impl Channel {
    fn new(id: Uuid) -> Self {
        Self {
            id,
            opened: false,
            closing: false,
            rejected: false,
            outgoing: Direction::new(),
            incoming: Direction::new(),
            in_flight: None,
            finish_send: false,
            half_close_started: false,
            close_started: false,
            close_written: false,
            peer_close: false,
            closed_written: false,
            peer_closed: false,
            settled: false,
        }
    }
    fn close(&mut self) {
        self.closing = true;
        self.outgoing.purge();
        self.incoming.purge();
    }
    fn writing(&self) -> bool {
        self.in_flight.is_some() || (self.half_close_started && !self.outgoing.eof)
    }
    fn ready_to_release(&self) -> bool {
        self.closing
            && self.settled
            && !self.writing()
            && (self.rejected || self.close_written || self.peer_close)
            && (!self.close_started || (self.close_written && self.peer_closed))
            && (!self.peer_close || self.closed_written)
    }
}
/// Read-only transport phase; it is never authentication or an accepted completion.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ChannelStatus {
    pub opened: bool,
    pub closing: bool,
    pub rejected: bool,
    pub finish_send: bool,
    pub half_close_started: bool,
    pub outgoing_eof: bool,
    pub incoming_eof: bool,
    pub incoming_empty: bool,
    pub incoming_consumed_all: bool,
    pub outgoing_consumed_all: bool,
    pub outgoing_empty: bool,
    pub in_flight: bool,
    pub close_started: bool,
    pub close_written: bool,
    pub peer_close: bool,
    pub closed_written: bool,
    pub peer_closed: bool,
    pub settled: bool,
}
/// Returned bytes remain owned by the physical writer until it really finishes.
pub struct DataWrite {
    channel_id: Uuid,
    bytes: Vec<u8>,
}
impl DataWrite {
    pub fn channel_id(&self) -> Uuid {
        self.channel_id
    }
    pub fn bytes(&self) -> &[u8] {
        &self.bytes
    }
}
/// At most sixteen channels, sixty-four KiB per direction, one physical data write.
pub struct Flow {
    channels: Vec<Channel>,
    used: Vec<Uuid>,
    // One bit per UUID: an unaccepted Open may still receive a cancelling
    // Close. This adds exactly 512 bounded bytes, without another UUID table.
    rejected_close: [u64; limits::LIFETIME_CHANNELS / 64],
    cursor: usize,
    writing: Option<Uuid>,
}
impl Default for Flow {
    fn default() -> Self {
        Self::new()
    }
}
impl Flow {
    pub fn new() -> Self {
        Self {
            channels: Vec::new(),
            used: Vec::new(),
            rejected_close: [0; limits::LIFETIME_CHANNELS / 64],
            cursor: 0,
            writing: None,
        }
    }
    fn channel(&mut self, id: Uuid) -> Result<&mut Channel> {
        self.channels
            .iter_mut()
            .find(|c| c.id == id)
            .ok_or(Error::Changed)
    }
    pub fn len(&self) -> usize {
        self.channels.len()
    }
    pub fn is_empty(&self) -> bool {
        self.channels.is_empty()
    }
    pub fn open(&mut self, id: Uuid) -> Result<()> {
        nonnil(id)?;
        if self.used.contains(&id) {
            return Err(Error::Conflict);
        }
        if self.channels.len() >= limits::CHANNELS || self.used.len() >= limits::LIFETIME_CHANNELS {
            return Err(Error::Limit);
        }
        self.used.push(id);
        self.channels.push(Channel::new(id));
        Ok(())
    }
    /// A definitive Error for an Open that was never accepted. Keep its UUID
    /// tombstone without allocating a byte stream or fabricating a Close ACK.
    pub fn remember_rejected(&mut self, id: Uuid) -> Result<()> {
        nonnil(id)?;
        if self.used.contains(&id) {
            return Err(Error::Conflict);
        }
        if self.used.len() >= limits::LIFETIME_CHANNELS {
            return Err(Error::Limit);
        }
        let index = self.used.len();
        self.rejected_close[index / 64] |= 1 << (index % 64);
        self.used.push(id);
        Ok(())
    }
    /// Actual Close received for an Open rejected before resource allocation.
    /// The host queues one real Closed response; duplicates remain invalid.
    pub fn close_rejected(&mut self, id: Uuid) -> Result<()> {
        let index = self
            .used
            .iter()
            .position(|used| *used == id)
            .ok_or(Error::Changed)?;
        let bit = 1 << (index % 64);
        let word = &mut self.rejected_close[index / 64];
        if *word & bit == 0 {
            return Err(Error::Changed);
        }
        *word &= !bit;
        Ok(())
    }
    /// Host has correlated an actual Error response to this pending Open.
    pub fn open_rejected(&mut self, id: Uuid) -> Result<()> {
        let c = self.channel(id)?;
        if c.opened || c.rejected || c.writing() {
            return Err(Error::Changed);
        }
        c.close();
        c.rejected = true;
        Ok(())
    }
    pub fn opened(&mut self, id: Uuid) -> Result<()> {
        let c = self.channel(id)?;
        if c.opened || c.rejected {
            return Err(Error::Changed);
        }
        // An accepted Opened can be queued/in flight when Close wins. Record
        // that actual acknowledgement without clearing closing or restoring IO.
        c.opened = true;
        Ok(())
    }
    pub fn status(&mut self, id: Uuid) -> Result<ChannelStatus> {
        let c = self.channel(id)?;
        Ok(ChannelStatus {
            opened: c.opened,
            closing: c.closing,
            rejected: c.rejected,
            finish_send: c.finish_send,
            half_close_started: c.half_close_started,
            outgoing_eof: c.outgoing.eof,
            incoming_eof: c.incoming.eof,
            incoming_empty: c.incoming.queued == 0,
            incoming_consumed_all: c.incoming.total == c.incoming.consumed,
            outgoing_consumed_all: c.outgoing.total == c.outgoing.consumed,
            outgoing_empty: c.outgoing.queued == 0 && c.in_flight.is_none(),
            in_flight: c.writing(),
            close_started: c.close_started,
            close_written: c.close_written,
            peer_close: c.peer_close,
            closed_written: c.closed_written,
            peer_closed: c.peer_closed,
            settled: c.settled,
        })
    }
    /// Stream poll_write may accept a partial buffer when only part of the credit is free.
    pub fn writable(&mut self, id: Uuid) -> Result<usize> {
        let c = self.channel(id)?;
        if !c.opened || c.closing || c.finish_send {
            return Err(Error::Changed);
        }
        let outstanding = c
            .outgoing
            .total
            .checked_sub(c.outgoing.consumed)
            .ok_or(Error::Invalid)?;
        let reserved = c.outgoing.queued + c.in_flight.unwrap_or(0);
        (limits::CREDIT as u64)
            .checked_sub(outstanding + reserved as u64)
            .map(|n| n as usize)
            .ok_or(Error::Invalid)
    }
    pub fn enqueue(&mut self, id: Uuid, bytes: &[u8]) -> Result<()> {
        if bytes.is_empty() || bytes.len() > limits::DATA_BYTES {
            return Err(Error::Invalid);
        }
        let c = self.channel(id)?;
        if !c.opened || c.closing || c.finish_send {
            return Err(Error::Changed);
        }
        let outstanding = c
            .outgoing
            .total
            .checked_sub(c.outgoing.consumed)
            .ok_or(Error::Invalid)?;
        let reserved = c.outgoing.queued + c.in_flight.unwrap_or(0);
        if outstanding + reserved as u64 + bytes.len() as u64 > limits::CREDIT as u64 {
            return Err(Error::Limit);
        }
        // Ensure all currently reserved bytes can eventually be committed without overflow.
        c.outgoing
            .total
            .checked_add((reserved + bytes.len()) as u64)
            .ok_or(Error::Limit)?;
        c.outgoing.queue.extend(bytes.iter().copied());
        c.outgoing.queued += bytes.len();
        Ok(())
    }
    /// Round-robin one chunk per channel. Host checks its control outbox first.
    pub fn take_data(&mut self) -> Option<DataWrite> {
        if self.writing.is_some() || self.channels.is_empty() {
            return None;
        }
        let count = self.channels.len();
        for offset in 0..count {
            let i = (self.cursor + offset) % self.channels.len();
            let c = &mut self.channels[i];
            if c.closing || !c.opened {
                continue;
            }
            if !c.outgoing.queue.is_empty() {
                let n = c.outgoing.queue.len().min(limits::DATA_BYTES);
                let bytes: Vec<u8> = c.outgoing.queue.drain(..n).collect();
                c.outgoing.queued -= bytes.len();
                c.in_flight = Some(bytes.len());
                self.writing = Some(c.id);
                self.cursor = (i + 1) % count;
                return Some(DataWrite {
                    channel_id: c.id,
                    bytes,
                });
            }
        }
        None
    }
    pub fn data_written(&mut self, write: DataWrite) -> Result<()> {
        if self.writing != Some(write.channel_id) {
            return Err(Error::Changed);
        }
        let c = self.channel(write.channel_id)?;
        if c.in_flight != Some(write.bytes.len()) {
            return Err(Error::Invalid);
        }
        let total = c
            .outgoing
            .total
            .checked_add(write.bytes.len() as u64)
            .ok_or(Error::Limit)?;
        c.outgoing.total = total;
        c.outgoing.consumed = c.outgoing.consumed.max(c.outgoing.pending_window);
        c.outgoing.pending_window = 0;
        c.in_flight = None;
        self.writing = None;
        Ok(())
    }
    /// Failure ends the entire physical stream. It does not pretend its bytes were sent.
    pub fn data_failed(&mut self, write: DataWrite) -> Result<()> {
        if self.writing != Some(write.channel_id) {
            return Err(Error::Changed);
        }
        let c = self.channel(write.channel_id)?;
        if c.in_flight != Some(write.bytes.len()) {
            return Err(Error::Invalid);
        }
        c.in_flight = None;
        c.close();
        self.writing = None;
        Ok(())
    }
    /// Retire a selected DATA whose write never started. A peer that has
    /// acknowledged any of those unsent bytes cannot remain on this link.
    pub fn discard_unwritten(&mut self, write: DataWrite) -> Result<()> {
        let c = self.channel(write.channel_id)?;
        if c.outgoing.pending_window > c.outgoing.total {
            return Err(Error::Invalid);
        }
        self.data_failed(write)
    }
    pub fn window(&mut self, id: Uuid, consumed: u64) -> Result<()> {
        let c = self.channel(id)?;
        let written_or_in_flight = c
            .outgoing
            .total
            .checked_add(c.in_flight.unwrap_or(0) as u64)
            .ok_or(Error::Limit)?;
        if !c.opened
            || consumed <= c.outgoing.consumed.max(c.outgoing.pending_window)
            || consumed > written_or_in_flight
        {
            return Err(Error::Invalid);
        }
        // A reader can observe an ACK before the writer's completion notification.
        // Such credit stays pending until the actual write has settled.
        if consumed > c.outgoing.total {
            c.outgoing.pending_window = consumed;
        } else {
            c.outgoing.consumed = consumed;
        }
        Ok(())
    }
    pub fn receive(&mut self, id: Uuid, bytes: &[u8]) -> Result<()> {
        if bytes.is_empty() || bytes.len() > limits::DATA_BYTES {
            return Err(Error::Invalid);
        }
        let c = self.channel(id)?;
        if !c.opened || c.incoming.eof || (c.closing && (c.peer_close || c.peer_closed)) {
            return Err(Error::Changed);
        }
        let total = c
            .incoming
            .total
            .checked_add(bytes.len() as u64)
            .ok_or(Error::Limit)?;
        if total - c.incoming.consumed > limits::CREDIT as u64 {
            return Err(Error::Limit);
        }
        // Frames already in flight when our Close was sent can still arrive.
        // Discard without granting new credit, bounded by the original receive window.
        if !c.closing {
            c.incoming.queue.extend(bytes.iter().copied());
            c.incoming.queued += bytes.len();
        }
        c.incoming.total = total;
        Ok(())
    }
    /// Call only when copying bytes into the real downstream read buffer.
    /// Returns the new cumulative consumed value for WINDOW, never credit on receive.
    pub fn read(&mut self, id: Uuid, max: usize) -> Result<Option<(Vec<u8>, u64)>> {
        if max == 0 {
            return Err(Error::Invalid);
        }
        let c = self.channel(id)?;
        if !c.opened || c.closing {
            return Err(Error::Changed);
        }
        if c.incoming.queue.is_empty() {
            return Ok(None);
        }
        let n = max.min(c.incoming.queue.len()).min(limits::DATA_BYTES);
        let bytes: Vec<u8> = c.incoming.queue.drain(..n).collect();
        c.incoming.queued -= n;
        c.incoming.consumed += n as u64;
        Ok(Some((bytes, c.incoming.consumed)))
    }
    pub fn finish_send(&mut self, id: Uuid) -> Result<()> {
        let c = self.channel(id)?;
        if !c.opened || c.closing || c.finish_send {
            return Err(Error::Changed);
        }
        c.finish_send = true;
        Ok(())
    }
    pub fn half_close_ready(&mut self, id: Uuid) -> Result<bool> {
        let c = self.channel(id)?;
        Ok(c.opened
            && !c.closing
            && c.finish_send
            && !c.outgoing.eof
            && !c.half_close_started
            && c.outgoing.queued == 0
            && c.in_flight.is_none())
    }
    pub fn start_half_close(&mut self, id: Uuid) -> Result<()> {
        if !self.half_close_ready(id)? {
            return Err(Error::Changed);
        }
        self.channel(id)?.half_close_started = true;
        Ok(())
    }
    pub fn half_close_written(&mut self, id: Uuid) -> Result<()> {
        let c = self.channel(id)?;
        if !c.half_close_started
            || c.outgoing.eof
            || c.outgoing.queued != 0
            || c.in_flight.is_some()
        {
            return Err(Error::Changed);
        }
        // Closing can race an actual completed write; it does not erase it.
        c.outgoing.eof = true;
        Ok(())
    }
    pub fn peer_half_close(&mut self, id: Uuid) -> Result<()> {
        let c = self.channel(id)?;
        if !c.opened || c.incoming.eof || (c.closing && (c.peer_close || c.peer_closed)) {
            return Err(Error::Changed);
        }
        c.incoming.eof = true;
        Ok(())
    }
    pub fn read_eof(&mut self, id: Uuid) -> Result<bool> {
        let c = self.channel(id)?;
        Ok(c.incoming.eof && c.incoming.queued == 0)
    }
    pub fn begin_close(&mut self, id: Uuid) -> Result<()> {
        self.channel(id)?.close();
        Ok(())
    }
    /// Called by the physical writer immediately before starting its Close write.
    pub fn start_close(&mut self, id: Uuid) -> Result<()> {
        let c = self.channel(id)?;
        if !c.closing || c.close_started || c.writing() {
            return Err(Error::Changed);
        }
        c.close_started = true;
        Ok(())
    }
    pub fn close_written(&mut self, id: Uuid) -> Result<()> {
        let c = self.channel(id)?;
        if !c.closing || !c.close_started || c.close_written || c.writing() {
            return Err(Error::Changed);
        }
        c.close_written = true;
        Ok(())
    }
    pub fn peer_close(&mut self, id: Uuid) -> Result<()> {
        let c = self.channel(id)?;
        if c.peer_close || c.rejected {
            return Err(Error::Changed);
        }
        c.close();
        c.peer_close = true;
        Ok(())
    }
    pub fn closed_written(&mut self, id: Uuid) -> Result<()> {
        let c = self.channel(id)?;
        if !c.peer_close || c.closed_written || c.writing() {
            return Err(Error::Changed);
        }
        c.closed_written = true;
        Ok(())
    }
    pub fn peer_closed(&mut self, id: Uuid) -> Result<()> {
        let c = self.channel(id)?;
        if !c.close_started || c.peer_closed {
            return Err(Error::Changed);
        }
        c.peer_closed = true;
        Ok(())
    }
    pub fn settled(&mut self, id: Uuid) -> Result<()> {
        let c = self.channel(id)?;
        if !c.closing || c.writing() {
            return Err(Error::Changed);
        }
        c.settled = true;
        Ok(())
    }
    pub fn release(&mut self, id: Uuid) -> Result<()> {
        let i = self
            .channels
            .iter()
            .position(|c| c.id == id)
            .ok_or(Error::Changed)?;
        if !self.channels[i].ready_to_release() {
            return Err(Error::Changed);
        }
        self.channels.remove(i);
        if self.channels.is_empty() {
            self.cursor = 0;
        } else {
            self.cursor %= self.channels.len();
        }
        Ok(())
    }
}
/// Pending controls are encoded without sequence; the physical writer assigns
/// the next global sequence only when it selects a frame for actual transmission.
pub struct ControlWrite {
    channel_id: Uuid,
    kind: crate::wire::Kind,
    payload: Vec<u8>,
}
impl ControlWrite {
    pub fn channel_id(&self) -> Uuid {
        self.channel_id
    }
    pub fn kind(&self) -> crate::wire::Kind {
        self.kind
    }
    pub fn payload(&self) -> &[u8] {
        &self.payload
    }
}
/// Both budgets include the physical in-flight item until actual settlement.
pub struct ControlQueue {
    queue: VecDeque<ControlWrite>,
    bytes: usize,
    in_flight: Option<usize>,
}
impl Default for ControlQueue {
    fn default() -> Self {
        Self::new()
    }
}
impl ControlQueue {
    pub fn new() -> Self {
        Self {
            queue: VecDeque::new(),
            bytes: 0,
            in_flight: None,
        }
    }
    pub fn push(&mut self, channel_id: Uuid, control: &crate::control::Control) -> Result<()> {
        nonnil(channel_id)?;
        if self.queue.len() + usize::from(self.in_flight.is_some()) >= limits::CONTROL_QUEUE {
            return Err(Error::Limit);
        }
        let payload = control.encode()?;
        let bytes = payload.len() + limits::HEADER_BYTES;
        if self.bytes + bytes > limits::CONTROL_QUEUE_BYTES {
            return Err(Error::Limit);
        }
        self.bytes += bytes;
        self.queue.push_back(ControlWrite {
            channel_id,
            kind: control.kind(),
            payload,
        });
        Ok(())
    }
    pub fn take(&mut self) -> Option<ControlWrite> {
        if self.in_flight.is_some() {
            return None;
        }
        let item = self.queue.pop_front()?;
        self.in_flight = Some(item.payload.len() + limits::HEADER_BYTES);
        Some(item)
    }
    /// Real write completion or physical failure, never merely caller cancellation.
    pub fn settled(&mut self, item: ControlWrite) -> Result<()> {
        let n = item.payload.len() + limits::HEADER_BYTES;
        if self.in_flight != Some(n) {
            return Err(Error::Changed);
        }
        self.in_flight = None;
        self.bytes -= n;
        Ok(())
    }
    pub fn pending(&self) -> bool {
        !self.queue.is_empty() || self.in_flight.is_some()
    }
}
