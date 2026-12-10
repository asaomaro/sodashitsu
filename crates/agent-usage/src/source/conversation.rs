use super::{
    BoundedFile, FILE_BYTES, Record, Search, Sources, agy, claude, codex, copilot, grok_cursor,
    muse,
};
use crate::conversation;
use sha2::{Digest, Sha256};
use sodashitsu_persist::{Error, Kind, Result, Stage, operation::Context};
use sodashitsu_protocol::{
    agent_conversation::{Cursor, Page},
    agent_report::{Engine, ReportedEngine, SessionId},
};
use std::{fmt::Write, path::Path};

const CHECKPOINT_BYTES: u64 = 4096;

impl Sources {
    #[cfg(any(test, feature = "test-support"))]
    pub fn after_conversation_open_for_test(&self, action: impl FnOnce(&Context) + Send + 'static) {
        *self.after_conversation_open.lock().unwrap() = Some(Box::new(action));
    }

    /// Read the transcript for a session already verified against its pane.
    pub fn conversation(
        &self,
        context: &Context,
        engine: ReportedEngine,
        session: &SessionId,
        cursor: Option<&Cursor>,
    ) -> Result<Option<Page>> {
        let initial = self.read_page(context, engine, session, cursor);
        match initial {
            Err(error)
                if matches!(engine, ReportedEngine::Core(_))
                    && matches!(error.kind, Kind::IdentityChanged | Kind::ParentChanged) =>
            {
                self.read_page(context, engine, session, cursor)?
                    .map(Some)
                    .ok_or(error)
            }
            result => result,
        }
    }

    /// Read a bounded suffix of a verified conversation, without changing its cursor.
    pub fn notification_excerpt(
        &self,
        context: &Context,
        engine: ReportedEngine,
        session: &SessionId,
    ) -> Result<Option<conversation::NotificationExcerpt>> {
        const SUFFIX_BYTES: u64 = 1024 * 1024;
        let (mut result, partial) = self.with_conversation_record(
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
                let offset = size.saturating_sub(SUFFIX_BYTES);
                let starts_at_line =
                    offset == 0 || record.file.read_window_stable(context, offset - 1, 1)? == b"\n";
                let bytes =
                    record
                        .file
                        .read_window_stable(context, offset, (size - offset) as usize)?;
                let excerpt = conversation::notification_excerpt(
                    engine,
                    session,
                    offset,
                    size,
                    starts_at_line,
                    &bytes,
                );
                if !record.still_named(context, search)? {
                    return Err(Error::new(Kind::IdentityChanged, Stage::Read));
                }
                Ok(Some(excerpt))
            },
        )?;
        if let Some(Some(excerpt)) = &mut result {
            excerpt.partial |= partial;
        }
        Ok(result.flatten())
    }

    fn read_page(
        &self,
        context: &Context,
        engine: ReportedEngine,
        session: &SessionId,
        cursor: Option<&Cursor>,
    ) -> Result<Option<Page>> {
        let (selected, partial) = self.with_conversation_record(
            context,
            engine,
            session,
            FILE_BYTES,
            |search, record| self.read_record(context, search, record, engine, session, cursor),
        )?;
        let mut result = selected.flatten();
        if let Some(page) = &mut result {
            page.partial |= partial;
        }
        Ok(result)
    }

    pub(super) fn with_conversation_record<T>(
        &self,
        context: &Context,
        engine: ReportedEngine,
        session: &SessionId,
        maximum: u64,
        mut use_record: impl FnMut(&mut Search, Record<'_, '_>) -> Result<T>,
    ) -> Result<(Option<T>, bool)> {
        context.ensure_live()?;
        let mut search = Search::default();
        let mut read = |search: &mut Search, record: Record<'_, '_>| {
            #[cfg(any(test, feature = "test-support"))]
            {
                let action = self.after_conversation_open.lock().unwrap().take();
                if let Some(action) = action {
                    action(context);
                }
            }
            use_record(search, record).map(Some)
        };
        let selected = match engine {
            ReportedEngine::Core(Engine::Claude) => {
                let name = format!("{}.jsonl", session.as_str());
                let name = Path::new(&name);
                if let Some((parent, metadata)) =
                    claude::latest(context, &mut search, &self.claude, name)?
                {
                    #[cfg(test)]
                    {
                        let action = self.before_conversation_open.lock().unwrap().take();
                        if let Some(action) = action {
                            action();
                        }
                    }
                    if let Some(record) =
                        Record::open(context, &mut search, &parent, name, metadata)?
                    {
                        record.verify_size(maximum)?;
                        read(&mut search, record)?
                    } else {
                        None
                    }
                } else {
                    None
                }
            }
            ReportedEngine::Core(Engine::Codex) => codex::visit(
                context,
                &mut search,
                self.codex.as_deref(),
                session.as_str(),
                maximum,
                read,
            )?,
            ReportedEngine::Muse => muse::visit(
                context,
                &mut search,
                self.muse.as_deref(),
                session,
                maximum,
                read,
            )?,
            ReportedEngine::Agy => agy::visit(
                context,
                &mut search,
                self.agy.as_deref(),
                session,
                maximum,
                read,
            )?,
            ReportedEngine::Grok | ReportedEngine::Cursor => grok_cursor::visit(
                context,
                &mut search,
                if engine == ReportedEngine::Grok {
                    self.grok.as_deref()
                } else {
                    self.cursor.as_deref()
                },
                engine,
                session,
                maximum,
                read,
            )?,
            ReportedEngine::Copilot => copilot::visit(
                context,
                &mut search,
                self.copilot.as_deref(),
                session,
                maximum,
                read,
            )?,
        };
        context.ensure_live()?;
        if selected.is_none() && search.changed {
            return Err(Error::new(Kind::IdentityChanged, Stage::Read));
        }
        Ok((selected, search.partial))
    }

    fn read_record(
        &self,
        context: &Context,
        search: &mut Search,
        record: Record<'_, '_>,
        engine: ReportedEngine,
        session: &SessionId,
        cursor: Option<&Cursor>,
    ) -> Result<Option<Page>> {
        let size = record.file.metadata().len;
        let offset = cursor.map_or(0, Cursor::offset);
        if offset > size {
            return Err(Error::new(Kind::ConditionChanged, Stage::Read));
        }
        if let Some(cursor) = cursor
            && revision(context, &record.file, offset)? != cursor.revision()
        {
            return Err(Error::new(Kind::ConditionChanged, Stage::Read));
        }
        if offset != 0 && record.file.read_window_stable(context, offset - 1, 1)? != b"\n" {
            return Err(Error::new(Kind::InvalidLimit, Stage::Read));
        }
        if engine == ReportedEngine::Copilot
            && !copilot::matching_header(context, &record.file, session)?
        {
            if !record.still_named(context, search)? {
                return Err(Error::new(Kind::IdentityChanged, Stage::Read));
            }
            return Ok(None);
        }
        let content = conversation::page(engine, session, size, offset, |at, len| {
            record.file.read_window_stable(context, at, len)
        })?;
        let end = if let Some(cursor) = cursor.filter(|_| offset == content.end) {
            cursor.clone()
        } else {
            let digest = revision(context, &record.file, content.end)?;
            Cursor::new(content.end, digest).ok_or(Error::new(Kind::InvalidLimit, Stage::Read))?
        };
        if !record.still_named(context, search)? {
            return Err(Error::new(Kind::IdentityChanged, Stage::Read));
        }
        Ok(Some(Page {
            engine,
            session_id: session.clone(),
            messages: content.messages,
            end,
            more: content.more,
            partial: content.partial,
        }))
    }
}

pub(super) fn revision(context: &Context, file: &BoundedFile<'_>, offset: u64) -> Result<String> {
    let size = offset.min(CHECKPOINT_BYTES) as usize;
    let head = file.read_window_stable(context, 0, size)?;
    let identity = file.metadata().identity;
    let mut hash = Sha256::new();
    hash.update(identity.device.to_be_bytes());
    hash.update(identity.inode.to_be_bytes());
    hash.update(offset.to_be_bytes());
    hash.update(&head);
    if offset <= CHECKPOINT_BYTES {
        hash.update(&head);
    } else {
        hash.update(file.read_window_stable(context, offset - size as u64, size)?);
    }
    let mut revision = String::with_capacity(64);
    for byte in hash.finalize() {
        write!(&mut revision, "{byte:02x}").expect("writing into a string cannot fail");
    }
    Ok(revision)
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod copilot_tests;

#[cfg(test)]
mod grok_cursor_tests;
