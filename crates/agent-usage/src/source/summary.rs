//! Prepare bounded summary input from the existing conversation record and cursor.
use super::{FILE_BYTES, Sources, conversation::revision, copilot};
use crate::conversation;
use sodashitsu_persist::{Error, Kind, Result, Stage, operation::Context};
use sodashitsu_protocol::{
    agent_conversation::{Cursor, Message},
    agent_report::{ReportedEngine, SessionId},
};
use std::{collections::VecDeque, fmt};

const SOURCE_BYTES: u64 = 50 * 1024 * 1024;
const PAGES: usize = 50;
const TEXT_UNITS: usize = 100_000;

pub struct SummaryInput {
    pub engine: ReportedEngine,
    pub session_id: SessionId,
    pub start: Cursor,
    pub end: Cursor,
    pub observed_size: u64,
    pub messages: Vec<Message>,
    pub history_incomplete: bool,
    pub blocked_by_record: bool,
}

impl fmt::Debug for SummaryInput {
    fn fmt(&self, output: &mut fmt::Formatter<'_>) -> fmt::Result {
        output
            .debug_struct("SummaryInput")
            .field("observed_size", &self.observed_size)
            .field("message_count", &self.messages.len())
            .field("history_incomplete", &self.history_incomplete)
            .field("blocked_by_record", &self.blocked_by_record)
            .finish_non_exhaustive()
    }
}

impl SummaryInput {
    pub fn remaining(&self) -> bool {
        self.end.offset() < self.observed_size
    }
}

impl Sources {
    pub fn summary_input(
        &self,
        context: &Context,
        engine: ReportedEngine,
        session: &SessionId,
        previous: Option<&Cursor>,
    ) -> Result<Option<SummaryInput>> {
        self.summary_input_since(
            context,
            engine,
            session,
            previous.map(|cursor| (cursor, cursor.offset())),
        )
    }

    pub fn summary_input_since(
        &self,
        context: &Context,
        engine: ReportedEngine,
        session: &SessionId,
        previous: Option<(&Cursor, u64)>,
    ) -> Result<Option<SummaryInput>> {
        let (snapshot, search_incomplete) = self.with_conversation_record(
            context,
            engine,
            session,
            FILE_BYTES,
            |search, record| {
                if engine == ReportedEngine::Copilot
                    && !copilot::matching_header(context, &record.file, session)?
                {
                    if !record.still_named(context, search)? {
                        return Err(Error::new(Kind::IdentityChanged, Stage::Read));
                    }
                    return Ok(None);
                }
                let observed_size = record.file.metadata().len;
                let start = match previous {
                    Some((cursor, last_size))
                        if cursor.offset() <= last_size
                            && last_size <= observed_size
                            && revision(context, &record.file, cursor.offset())?
                                == cursor.revision()
                            && (cursor.offset() == 0
                                || record.file.read_window_stable(
                                    context,
                                    cursor.offset() - 1,
                                    1,
                                )? == b"\n") =>
                    {
                        cursor.clone()
                    }
                    _ => Cursor::new(0, revision(context, &record.file, 0)?)
                        .ok_or(Error::new(Kind::InvalidLimit, Stage::Read))?,
                };
                let captured = capture(
                    engine,
                    session,
                    observed_size,
                    start.offset(),
                    |offset, length| record.file.read_window_stable(context, offset, length),
                )?;
                let end = if captured.end == start.offset() {
                    start.clone()
                } else {
                    Cursor::new(captured.end, revision(context, &record.file, captured.end)?)
                        .ok_or(Error::new(Kind::InvalidLimit, Stage::Read))?
                };
                if !record.still_named(context, search)? {
                    return Err(Error::new(Kind::IdentityChanged, Stage::Read));
                }
                Ok(Some(SummaryInput {
                    engine,
                    session_id: session.clone(),
                    start,
                    end,
                    observed_size,
                    messages: captured.messages.into(),
                    history_incomplete: captured.history_incomplete,
                    blocked_by_record: captured.blocked_by_record,
                }))
            },
        )?;
        let mut snapshot = snapshot.flatten();
        if let Some(snapshot) = &mut snapshot {
            snapshot.history_incomplete |= search_incomplete;
        }
        Ok(snapshot)
    }

    /// Verify an already captured prefix. A larger length with the same prefix is an append.
    pub fn verify_summary_cursor(
        &self,
        context: &Context,
        engine: ReportedEngine,
        session: &SessionId,
        expected: &Cursor,
    ) -> Result<Option<u64>> {
        let (length, _) = self.with_conversation_record(
            context,
            engine,
            session,
            FILE_BYTES,
            |search, record| {
                if engine == ReportedEngine::Copilot
                    && !copilot::matching_header(context, &record.file, session)?
                {
                    if !record.still_named(context, search)? {
                        return Err(Error::new(Kind::IdentityChanged, Stage::Read));
                    }
                    return Ok(None);
                }
                let size = record.file.metadata().len;
                let matches = expected.offset() <= size
                    && revision(context, &record.file, expected.offset())? == expected.revision();
                if !record.still_named(context, search)? {
                    return Err(Error::new(Kind::IdentityChanged, Stage::Read));
                }
                Ok(matches.then_some(size))
            },
        )?;
        Ok(length.flatten())
    }
}

struct Captured {
    end: u64,
    messages: VecDeque<Message>,
    history_incomplete: bool,
    blocked_by_record: bool,
}

fn capture<E>(
    engine: ReportedEngine,
    session: &SessionId,
    observed_size: u64,
    offset: u64,
    mut read: impl FnMut(u64, usize) -> std::result::Result<Vec<u8>, E>,
) -> std::result::Result<Captured, E> {
    let mut captured = Captured {
        end: offset,
        messages: VecDeque::new(),
        history_incomplete: false,
        blocked_by_record: false,
    };
    let mut units = 0;
    let mut remaining = SOURCE_BYTES;
    for _ in 0..PAGES {
        if captured.end >= observed_size || remaining == 0 {
            break;
        }
        let limit = observed_size.min(captured.end + remaining);
        let page = conversation::page_with_scan_limit(
            engine,
            session,
            limit,
            captured.end,
            remaining,
            |offset, length| {
                remaining -= length as u64;
                read(offset, length)
            },
        )?;
        captured.history_incomplete |= page.history_incomplete;
        for message in page.messages {
            units += message.text.encode_utf16().count();
            captured.messages.push_back(message);
            while units > TEXT_UNITS {
                let oldest = captured
                    .messages
                    .pop_front()
                    .expect("messages carry text units");
                units -= oldest.text.encode_utf16().count();
                captured.history_incomplete = true;
            }
        }
        if page.end == captured.end {
            captured.blocked_by_record =
                captured.end == offset && remaining == 0 && limit < observed_size;
            break;
        }
        captured.end = page.end;
        if !page.more {
            break;
        }
    }
    Ok(captured)
}

#[cfg(test)]
mod tests;
