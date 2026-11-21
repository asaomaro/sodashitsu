//! Bounded, transactional reads of numeric events from the current Copilot record.
use super::{Record, Search, Sources, conversation::revision, copilot::matching_header};
use crate::{MAX_LINE_BYTES, READ_BYTES, copilot::Copilot};
use jiff::Timestamp;
use sodashitsu_persist::{Error, Kind, Result, Stage, file::Metadata, operation::Context};
use sodashitsu_protocol::{
    agent_report::{CopilotSessionId, ReportedEngine, SessionId},
    agent_usage::Reading,
};
use std::sync::Mutex;

const CACHED_SESSIONS: usize = 64;
const SCAN_BYTES: u64 = 512 * 1024 * 1024;
// Only file windows are allocated. The sequential scan has its own lower ceiling.
const MAX_RECORD_BYTES: u64 = i64::MAX as u64;

#[derive(Default)]
pub(super) struct Cache(Mutex<Vec<Entry>>);

struct Entry {
    session: CopilotSessionId,
    scan: Option<Scan>,
    busy: bool,
}

struct Claim<'a> {
    cache: &'a Cache,
    session: CopilotSessionId,
    previous: Option<Scan>,
}

#[derive(Clone, Default)]
struct Scan {
    totals: Copilot,
    metadata: Option<Metadata>,
    offset: u64,
    revision: String,
    skipping: bool,
    scanning: bool,
    stopped: bool,
}

impl Cache {
    fn claim(&self, session: CopilotSessionId) -> Result<Claim<'_>> {
        let mut entries = self
            .0
            .lock()
            .map_err(|_| Error::new(Kind::WorkerLost, Stage::Read))?;
        let mut entry =
            if let Some(index) = entries.iter().position(|entry| entry.session == session) {
                if entries[index].busy {
                    return Err(Error::new(Kind::PoolFull, Stage::Read));
                }
                entries.remove(index)
            } else {
                if entries.len() == CACHED_SESSIONS {
                    let oldest = entries
                        .iter()
                        .position(|entry| !entry.busy)
                        .ok_or_else(|| Error::new(Kind::PoolFull, Stage::Read))?;
                    entries.remove(oldest);
                }
                Entry {
                    session: session.clone(),
                    scan: None,
                    busy: false,
                }
            };
        entry.busy = true;
        let previous = entry.scan.clone();
        entries.push(entry);
        Ok(Claim {
            cache: self,
            session,
            previous,
        })
    }
}

impl Claim<'_> {
    fn commit(&self, context: &Context, scan: Scan) -> Result<()> {
        // The index cannot be evicted while this claim is present.
        let mut entries = self
            .cache
            .0
            .lock()
            .map_err(|_| Error::new(Kind::WorkerLost, Stage::Read))?;
        let entry = entries
            .iter_mut()
            .find(|entry| entry.session == self.session)
            .ok_or_else(|| Error::new(Kind::WorkerLost, Stage::Read))?;
        context.publish_read(|| entry.scan = Some(scan))
    }
}

impl Drop for Claim<'_> {
    fn drop(&mut self) {
        if let Ok(mut entries) = self.cache.0.lock()
            && let Some(entry) = entries
                .iter_mut()
                .find(|entry| entry.session == self.session)
        {
            entry.busy = false;
        }
    }
}

impl Sources {
    /// Read one window for the UUID from the pane's verified current Copilot report.
    pub fn read_copilot(&self, context: &Context, session: &SessionId) -> Result<Reading> {
        context.ensure_live()?;
        let id = CopilotSessionId::parse(session.as_str())
            .ok_or_else(|| Error::new(Kind::InvalidLimit, Stage::Read))?;
        let claim = self.copilot_usage.claim(id)?;
        let (scan, partial) = self.with_conversation_record(
            context,
            ReportedEngine::Copilot,
            session,
            MAX_RECORD_BYTES,
            |search, record| {
                let matching = matching_header(context, &record.file, session)?;
                let scan = matching
                    .then(|| Scan::read(context, &record, claim.previous.clone()))
                    .transpose()?;
                ensure_current(context, search, &record)?;
                Ok(scan)
            },
        )?;
        let Some(scan) = scan.flatten() else {
            let mut reading = super::unavailable();
            reading.partial = partial;
            return Ok(reading);
        };
        let mut result = scan.totals.reading(
            Timestamp::now().as_millisecond(),
            scan.scanning,
            scan.stopped,
        );
        result.partial |= partial;
        claim.commit(context, scan)?;
        Ok(result)
    }
}

fn ensure_current(context: &Context, search: &mut Search, record: &Record<'_, '_>) -> Result<()> {
    if record.still_named(context, search)? {
        Ok(())
    } else {
        Err(Error::new(Kind::IdentityChanged, Stage::Read))
    }
}

impl Scan {
    fn read(context: &Context, record: &Record<'_, '_>, previous: Option<Self>) -> Result<Self> {
        let file = &record.file;
        let current = file.metadata();
        let mut scan = Self::default();
        // A growing Copilot record normally appends immutable events. Check
        // the fixed head and checkpoint as well as its opened file identity.
        if let Some(previous) = previous
            && let Some(metadata) = previous.metadata
            && metadata.identity == current.identity
            && (metadata == current || metadata.len < current.len)
            && previous.revision == revision(context, file, previous.offset)?
        {
            scan = previous;
        }
        let start = scan.offset;
        if !scan.stopped {
            let end = current
                .len
                .min(SCAN_BYTES)
                .min(scan.offset + READ_BYTES as u64);
            if end != scan.offset {
                let window =
                    file.read_window_stable(context, scan.offset, (end - scan.offset) as usize)?;
                scan.consume(context, &window)?;
            }
            scan.stopped = scan.offset == SCAN_BYTES || (end == SCAN_BYTES && end < current.len);
            scan.scanning = !scan.stopped && end < current.len;
        }
        if scan.metadata != Some(current) || scan.offset != start {
            scan.revision = revision(context, file, scan.offset)?;
        }
        scan.metadata = Some(current);
        Ok(scan)
    }

    fn consume(&mut self, context: &Context, window: &[u8]) -> Result<()> {
        for line in window.split_inclusive(|byte| *byte == b'\n') {
            context.ensure_live()?;
            if let Some(row) = line.strip_suffix(b"\n") {
                if !self.skipping {
                    self.totals.line(row);
                }
                self.skipping = false;
            } else if self.skipping || line.len() > MAX_LINE_BYTES {
                self.skipping = true;
            } else {
                // Re-read the start of this short row with the next window or append.
                break;
            }
            self.offset += line.len() as u64;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests;
