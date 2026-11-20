use super::{BoundedFile, Record, Search, Sources, claude, codex};
use crate::conversation;
use sha2::{Digest, Sha256};
use sodashitsu_persist::{Error, Kind, Result, Stage, operation::Context};
use sodashitsu_protocol::{
    agent_conversation::{Cursor, Page},
    agent_report::{Engine, SessionId},
};
use std::{fmt::Write, path::Path};

const CHECKPOINT_BYTES: u64 = 4096;

impl Sources {
    #[cfg(feature = "test-support")]
    pub fn after_conversation_open_for_test(&self, action: impl FnOnce(&Context) + Send + 'static) {
        *self.after_conversation_open.lock().unwrap() = Some(Box::new(action));
    }

    /// Read the transcript for a session already verified against its pane.
    pub fn conversation(
        &self,
        context: &Context,
        engine: Engine,
        session: &SessionId,
        cursor: Option<&Cursor>,
    ) -> Result<Option<Page>> {
        let initial = self.read_page(context, engine, session, cursor);
        match initial {
            Err(error) if matches!(error.kind, Kind::IdentityChanged | Kind::ParentChanged) => self
                .read_page(context, engine, session, cursor)?
                .map(Some)
                .ok_or(error),
            result => result,
        }
    }

    fn read_page(
        &self,
        context: &Context,
        engine: Engine,
        session: &SessionId,
        cursor: Option<&Cursor>,
    ) -> Result<Option<Page>> {
        context.ensure_live()?;
        let mut search = Search::default();
        let mut output = match engine {
            Engine::Claude => {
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
                    Record::open(context, &mut search, &parent, name, metadata)?
                        .map(|record| {
                            self.read_record(context, &mut search, record, engine, session, cursor)
                        })
                        .transpose()?
                } else {
                    None
                }
            }
            Engine::Codex => codex::visit(
                context,
                &mut search,
                self.codex.as_deref(),
                session.as_str(),
                |search, record| {
                    self.read_record(context, search, record, engine, session, cursor)
                        .map(Some)
                },
            )?,
        };
        context.ensure_live()?;
        if let Some(page) = &mut output {
            page.partial |= search.partial;
        } else if search.changed {
            return Err(Error::new(Kind::IdentityChanged, Stage::Read));
        }
        Ok(output)
    }
    fn read_record(
        &self,
        context: &Context,
        search: &mut Search,
        record: Record<'_, '_>,
        engine: Engine,
        session: &SessionId,
        cursor: Option<&Cursor>,
    ) -> Result<Page> {
        #[cfg(feature = "test-support")]
        {
            let action = self.after_conversation_open.lock().unwrap().take();
            if let Some(action) = action {
                action(context);
            }
        }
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
        Ok(Page {
            engine,
            session_id: session.clone(),
            messages: content.messages,
            end,
            more: content.more,
            partial: content.partial,
        })
    }
}

fn revision(context: &Context, file: &BoundedFile<'_>, offset: u64) -> Result<String> {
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
