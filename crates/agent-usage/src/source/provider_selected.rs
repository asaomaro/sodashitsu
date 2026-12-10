//! Selection-bound provider child reads.
use super::provider_children::ProviderChildRef;
use super::{
    Record, Search, Sources, agy, child_transcript, conversation, grok_cursor,
    record_metadata_with_limit,
};
use sodashitsu_persist::{Error, Kind, Result, Stage, operation::Context};
use sodashitsu_protocol::{
    agent_conversation::Cursor,
    agent_report::{ReportedEngine, SessionId},
    child_transcript::Page,
};
use std::path::Path;
const HEADER: u64 = 256 * 1024;

impl Sources {
    fn with_grok_child<T>(
        &self,
        context: &Context,
        parent: &SessionId,
        proof: &ProviderChildRef,
        leaf: grok_cursor::Leaf,
        maximum: u64,
        mut read: impl FnMut(&mut Search, Record<'_, '_>) -> Result<Option<T>>,
    ) -> Result<Option<T>> {
        let Some(child) = ReportedEngine::Grok.parse_session(proof.id()) else {
            return Ok(None);
        };
        let mut search = Search::default();
        let result = grok_cursor::visit_leaf(
            context,
            &mut search,
            self.grok.as_deref(),
            ReportedEngine::Grok,
            parent,
            512 * 1024 * 1024,
            grok_cursor::Leaf::Updates,
            |search, parent_record| {
                if parent_record.file.metadata() != proof.seal() {
                    return Err(Error::new(Kind::IdentityChanged, Stage::Read));
                }
                let selected = grok_cursor::visit_leaf(
                    context,
                    search,
                    self.grok.as_deref(),
                    ReportedEngine::Grok,
                    &child,
                    maximum,
                    leaf,
                    |search, record| {
                        let meta = record.file.metadata();
                        let value = read(search, record)?;
                        let same = grok_cursor::visit_leaf(
                            context,
                            search,
                            self.grok.as_deref(),
                            ReportedEngine::Grok,
                            &child,
                            maximum,
                            leaf,
                            |search, again| {
                                Ok(Some(
                                    again.file.metadata() == meta
                                        && again.still_named(context, search)?,
                                ))
                            },
                        )? == Some(true);
                        if !same {
                            return Err(Error::new(Kind::IdentityChanged, Stage::Read));
                        }
                        Ok(Some(value))
                    },
                )?;
                let Some(value) = selected.flatten() else {
                    return Ok(None);
                };
                if search.partial || search.changed {
                    return Ok(None);
                }
                if !parent_record.still_named(context, search)? {
                    return Err(Error::new(Kind::IdentityChanged, Stage::Read));
                }
                let same = grok_cursor::visit_leaf(
                    context,
                    search,
                    self.grok.as_deref(),
                    ReportedEngine::Grok,
                    parent,
                    512 * 1024 * 1024,
                    grok_cursor::Leaf::Updates,
                    |search, again| {
                        Ok(Some(
                            again.file.metadata() == proof.seal()
                                && again.still_named(context, search)?,
                        ))
                    },
                )? == Some(true);
                if !same {
                    return Err(Error::new(Kind::IdentityChanged, Stage::Read));
                }
                Ok(Some(Some(value)))
            },
        )?;
        if search.partial || search.changed {
            return Ok(None);
        }
        Ok(result.flatten())
    }
    pub fn cursor_child_transcript(
        &self,
        context: &Context,
        parent: &SessionId,
        child: &str,
        expected_parent: &sodashitsu_persist::file::Metadata,
        expected_child: &sodashitsu_persist::file::Metadata,
        selection: [u8; 16],
        cursor: Option<&Cursor>,
    ) -> Result<sodashitsu_protocol::child_transcript::Page> {
        if sodashitsu_protocol::agent_report::CursorSessionId::parse(child).is_none()
            || child == parent.as_str()
        {
            return Ok(child_transcript::empty("unreadable", cursor));
        }
        let mut search = Search::default();
        let child_file = std::path::PathBuf::from(format!("{child}.jsonl"));
        let page = grok_cursor::visit(
            context,
            &mut search,
            self.cursor.as_deref(),
            ReportedEngine::Cursor,
            parent,
            512 * 1024 * 1024,
            |search, parent_record| {
                if parent_record.file.metadata() != *expected_parent {
                    return Err(Error::new(Kind::IdentityChanged, Stage::Read));
                }
                let Some(subagents_dir) = search.child(
                    context,
                    parent_record.parent,
                    std::path::Path::new("subagents"),
                )?
                else {
                    return Ok(None);
                };
                let Some(meta) = record_metadata_with_limit(
                    context,
                    search,
                    &subagents_dir,
                    &child_file,
                    512 * 1024 * 1024,
                )?
                else {
                    return Ok(None);
                };
                if meta != *expected_child {
                    return Err(Error::new(Kind::IdentityChanged, Stage::Read));
                }
                let Some(record) = Record::open_with_limit(
                    context,
                    search,
                    &subagents_dir,
                    &child_file,
                    meta,
                    512 * 1024 * 1024,
                )?
                else {
                    return Ok(None);
                };
                let value = child_transcript::page(
                    context,
                    search,
                    &record,
                    parent,
                    child,
                    selection,
                    cursor,
                    |row| {
                        let Some((role, text)) = crate::conversation::cursor_message_text(row)
                        else {
                            return Vec::new();
                        };
                        let kind = match role {
                            sodashitsu_protocol::agent_conversation::Role::User => "prompt",
                            sodashitsu_protocol::agent_conversation::Role::Assistant => "say",
                        };
                        vec![child_transcript::entry(kind, &text, None, None, None)]
                    },
                )?;
                if !record.still_named(context, search)?
                    || record.file.metadata() != *expected_child
                    || !parent_record.still_named(context, search)?
                    || parent_record.file.metadata() != *expected_parent
                {
                    return Err(Error::new(Kind::IdentityChanged, Stage::Read));
                }
                Ok(Some(value))
            },
        )?;
        if search.partial || search.changed {
            return Ok(child_transcript::empty("unreadable", cursor));
        }
        Ok(page.unwrap_or_else(|| child_transcript::empty("unreadable", cursor)))
    }

    pub fn provider_child_transcript(
        &self,
        context: &Context,
        engine: ReportedEngine,
        parent: &SessionId,
        proof: &ProviderChildRef,
        selection: [u8; 16],
        cursor: Option<&Cursor>,
    ) -> Result<Page> {
        if !proof.belongs_to(engine, parent) {
            return Ok(child_transcript::empty("unreadable", cursor));
        }
        let id = proof.id();
        if engine == ReportedEngine::Grok {
            if !proof.is_terminal() {
                return Ok(child_transcript::empty("unreadable", cursor));
            }
            let value = self.with_grok_child(
                context,
                parent,
                proof,
                grok_cursor::Leaf::Conversation,
                512 * 1024 * 1024,
                |search, record| {
                    child_transcript::page(
                        context,
                        search,
                        &record,
                        parent,
                        id,
                        selection,
                        cursor,
                        |row| {
                            let Some((role, text)) = crate::conversation::grok_message_text(row)
                            else {
                                return Vec::new();
                            };
                            let kind = match role {
                                sodashitsu_protocol::agent_conversation::Role::User => "prompt",
                                sodashitsu_protocol::agent_conversation::Role::Assistant => "say",
                            };
                            let at = row["created_at"]
                                .as_str()
                                .filter(|s| s.len() <= 64)
                                .map(str::to_owned);
                            vec![child_transcript::entry(kind, &text, None, at, None)]
                        },
                    )
                    .map(Some)
                },
            )?;
            return Ok(value.unwrap_or_else(|| child_transcript::empty("unreadable", cursor)));
        }
        let (value, partial) = self.with_conversation_record(
            context,
            engine,
            parent,
            512 * 1024 * 1024,
            |search, record| {
                if record.file.metadata() != proof.seal() {
                    return Err(Error::new(Kind::IdentityChanged, Stage::Read));
                }
                let result = match engine {
                    ReportedEngine::Muse => self.muse_child(
                        context,
                        search,
                        &record,
                        proof,
                        512 * 1024 * 1024,
                        true,
                        |search, child| {
                            if !verify_child(context, &child, proof)? {
                                return Err(Error::new(Kind::IdentityChanged, Stage::Read));
                            }
                            let mut page = child_transcript::page(
                                context,
                                search,
                                &child,
                                parent,
                                id,
                                selection,
                                cursor,
                                |row| {
                                    crate::provider_child_public::muse_entry(row, proof.binding())
                                        .into_iter()
                                        .collect()
                                },
                            )?;
                            if cursor.is_none() || page.reset {
                                if let Some(objective) = proof.objective() {
                                    if page.entries.len()
                                        >= sodashitsu_protocol::child_transcript::MAX_ENTRIES
                                    {
                                        page.entries.remove(0);
                                        page.omitted_before = true;
                                    }
                                    page.entries.insert(
                                        0,
                                        child_transcript::entry(
                                            "prompt", objective, None, None, None,
                                        ),
                                    );
                                }
                            }
                            Ok(Some(page))
                        },
                    )?,
                    ReportedEngine::Agy => {
                        if !verify_descriptor(context, search, &record, proof)? {
                            return Err(Error::new(Kind::IdentityChanged, Stage::Read));
                        }
                        let Some(child) = ReportedEngine::Agy.parse_session(proof.id()) else {
                            return Err(Error::new(Kind::IdentityChanged, Stage::Read));
                        };
                        agy::visit(
                            context,
                            search,
                            self.agy.as_deref(),
                            &child,
                            512 * 1024 * 1024,
                            |search, child_record| {
                                if !verify_child(context, &child_record, proof)? {
                                    return Err(Error::new(Kind::IdentityChanged, Stage::Read));
                                }
                                child_transcript::page(
                                    context,
                                    search,
                                    &child_record,
                                    parent,
                                    id,
                                    selection,
                                    cursor,
                                    |row| {
                                        crate::provider_child_public::agy_entries(
                                            row,
                                            parent.as_str(),
                                        )
                                    },
                                )
                                .map(Some)
                            },
                        )?
                    }
                    ReportedEngine::Copilot => {
                        if !proof.is_terminal() || proof.public_invalid() {
                            return Ok(None);
                        }
                        let mut page = child_transcript::page(
                            context,
                            search,
                            &record,
                            parent,
                            id,
                            selection,
                            cursor,
                            |row| {
                                let Some(message) =
                                    crate::provider_child_public::copilot_entry(row)
                                else {
                                    return Vec::new();
                                };
                                if message.child == proof.id()
                                    && proof.public_message_matches(
                                        &message.event_id,
                                        &message.fingerprint,
                                    )
                                {
                                    vec![message.entry]
                                } else {
                                    Vec::new()
                                }
                            },
                        )?;
                        page.omitted_before |= proof.public_omitted();
                        Some(page)
                    }
                    _ => None,
                };
                if !record.still_named(context, search)?
                    || engine == ReportedEngine::Agy
                        && !verify_descriptor(context, search, &record, proof)?
                {
                    return Err(Error::new(Kind::IdentityChanged, Stage::Read));
                }
                Ok(result)
            },
        )?;
        if partial {
            return Ok(child_transcript::empty("unreadable", cursor));
        }
        Ok(value
            .flatten()
            .unwrap_or_else(|| child_transcript::empty("pending", cursor)))
    }
    pub(super) fn muse_child<T>(
        &self,
        context: &Context,
        search: &mut Search,
        parent: &Record<'_, '_>,
        proof: &ProviderChildRef,
        maximum: u64,
        verify_stream: bool,
        mut read: impl FnMut(&mut Search, Record<'_, '_>) -> Result<Option<T>>,
    ) -> Result<Option<T>> {
        if sodashitsu_protocol::pane_invocation::parse_id(&proof.binding().to_ascii_lowercase())
            .is_none()
        {
            return Ok(None);
        }
        if proof.binding() == proof.parent() {
            return Ok(None);
        }
        let Some(base) = search.child(context, parent.parent, Path::new("subagent"))? else {
            return Ok(None);
        };
        let Some(dir) = search.child(context, &base, Path::new(proof.binding()))? else {
            return Ok(None);
        };
        let name = Path::new("session.jsonl");
        let Some(metadata) = record_metadata_with_limit(context, search, &dir, name, maximum)?
        else {
            return Ok(None);
        };
        let Some(child) =
            Record::open_with_limit(context, search, &dir, name, metadata, maximum as usize)?
        else {
            return Ok(None);
        };
        if verify_stream {
            let Some(bytes) =
                search.window(context, &child.file, 0, metadata.len.min(HEADER) as usize)?
            else {
                return Ok(None);
            };
            let present = bytes
                .split_inclusive(|v| *v == b'\n')
                .filter_map(|line| line.strip_suffix(b"\n"))
                .filter_map(crate::parse_line)
                .any(|row| {
                    row["schema_version"] == 1
                        && row["stream"]["kind"] == "session"
                        && row["stream"]["id"] == proof.binding()
                });
            if !present {
                return Ok(None);
            }
        }
        let result = read(search, child)?;
        dir.verify_current(context)?;
        base.verify_current(context)?;
        Ok(result)
    }
}
fn verify_descriptor(
    context: &Context,
    search: &mut Search,
    parent: &Record<'_, '_>,
    proof: &ProviderChildRef,
) -> Result<bool> {
    let Some(system) = parent.parent.path().parent() else {
        return Ok(false);
    };
    let Some(dir) = search.root(context, &system.join("subagents"))? else {
        return Ok(false);
    };
    let filename = format!("{}.json", proof.id());
    let name = Path::new(&filename);
    let Some(metadata) = record_metadata_with_limit(context, search, &dir, name, 32 * 1024)? else {
        return Ok(false);
    };
    if Some(metadata) != proof.descriptor() {
        return Ok(false);
    }
    let Some(record) = Record::open_with_limit(context, search, &dir, name, metadata, 32 * 1024)?
    else {
        return Ok(false);
    };
    let bytes = record
        .file
        .read_window_stable(context, 0, metadata.len as usize)?;
    let Some(row) = crate::parse_line(&bytes) else {
        return Ok(false);
    };
    let state = if proof.is_terminal() {
        "SUBAGENT_STATE_KILLED"
    } else {
        "SUBAGENT_STATE_ALIVE"
    };
    let valid = row["conversationId"].as_str() == Some(proof.id())
        && row["spawnStepIndex"].as_u64() == proof.spawn_step()
        && row["state"] == state;
    Ok(valid && record.still_named(context, search)?)
}

#[derive(Clone, Default)]
pub struct ProviderChildUsageScan {
    proof: Option<ProviderChildRef>,
    offset: u64,
    checkpoint: Option<String>,
    metadata: Option<sodashitsu_persist::file::Metadata>,
    skipping: bool,
    replaced: bool,
    accumulator: Option<crate::provider_child_usage::ProviderUsage>,
}
impl ProviderChildUsageScan {
    pub fn replaced(&self) -> bool {
        self.replaced
    }
}
impl Sources {
    pub fn provider_child_usage(
        &self,
        context: &Context,
        engine: ReportedEngine,
        parent: &SessionId,
        proof: &ProviderChildRef,
        scan: ProviderChildUsageScan,
    ) -> Result<(
        ProviderChildUsageScan,
        Option<sodashitsu_protocol::child_usage::Usage>,
    )> {
        if engine == ReportedEngine::Grok && proof.belongs_to(engine, parent) {
            let _claim = self.grok_usage.claim(proof.id())?;
            let Some(child) = ReportedEngine::Grok.parse_session(proof.id()) else {
                return Ok((ProviderChildUsageScan::default(), None));
            };
            let usage = self.with_grok_child(
                context,
                parent,
                proof,
                grok_cursor::Leaf::GrokUsage,
                2 * 1024 * 1024,
                |search, record| {
                    let size = record.file.metadata().len as usize;
                    let Some(bytes) = search.window(context, &record.file, 0, size)? else {
                        return Ok(None);
                    };
                    let Some(reading) = crate::grok::parse_grok(&bytes, &child) else {
                        return Ok(None);
                    };
                    let sodashitsu_protocol::agent_usage::State::Grok { usage: Some(value) } =
                        reading.state
                    else {
                        return Ok(None);
                    };
                    let Ok(updated_at) = u64::try_from(value.updated_at) else {
                        return Ok(None);
                    };
                    if updated_at < proof.birth() / 1000 {
                        return Ok(None);
                    }
                    let positive = value.cost_ticks.filter(|v| *v > 0);
                    let t = value.tokens;
                    Ok(Some(sodashitsu_protocol::child_usage::Usage {
                        source: "grok-usage",
                        consumption_scope: "subtree",
                        observed_at_ms: Some(updated_at),
                        tokens: Some(sodashitsu_protocol::child_usage::Tokens {
                            input: Some(t.input),
                            output: t.output,
                            cache_read: Some(t.cache_read),
                            cache_write: Some(t.cache_write),
                            total: Some(t.total),
                            reasoning: t.reasoning,
                        }),
                        context_tokens: None,
                        context_window_tokens: None,
                        partial: reading.partial,
                        scanning: false,
                        basis: "cumulative",
                        cost_ticks: positive,
                        cost_partial: value.cost_partial.then_some(true),
                        cost_as_of_ms: positive.map(|_| updated_at),
                    }))
                },
            )?;
            return Ok((ProviderChildUsageScan::default(), usage));
        }
        if !proof.belongs_to(engine, parent)
            || !matches!(engine, ReportedEngine::Muse | ReportedEngine::Agy)
        {
            return Ok((ProviderChildUsageScan::default(), None));
        }
        let mut pending = Some(scan);
        let (value, partial) = self.with_conversation_record(
            context,
            engine,
            parent,
            512 * 1024 * 1024,
            |search, parent_record| {
                if parent_record.file.metadata() != proof.seal() {
                    return Err(Error::new(Kind::IdentityChanged, Stage::Read));
                }
                let mut one = |search: &mut Search, child: Record<'_, '_>| {
                    let mut scan = pending
                        .take()
                        .ok_or_else(|| Error::new(Kind::IdentityChanged, Stage::Read))?;
                    let same = scan
                        .proof
                        .as_ref()
                        .is_some_and(|old| old.same_birth_binding(proof));
                    let metadata = child.file.metadata();
                    if !verify_child(context, &child, proof)? {
                        return Err(Error::new(Kind::IdentityChanged, Stage::Read));
                    }
                    let file_same = scan.metadata.is_some_and(|old| {
                        old.identity == metadata.identity
                            && old.len <= metadata.len
                            && (old.len != metadata.len || old == metadata)
                    });
                    let valid = if same && file_same && scan.offset <= metadata.len {
                        match &scan.checkpoint {
                            Some(expected) => {
                                conversation::revision(context, &child.file, scan.offset)?
                                    == *expected
                            }
                            None => scan.offset == 0,
                        }
                    } else {
                        false
                    };
                    if !valid {
                        let replaced = same && scan.checkpoint.is_some();
                        let Some(child_session) = SessionId::parse(proof.binding()) else {
                            return Ok(None);
                        };
                        let Some(accumulator) = crate::provider_child_usage::ProviderUsage::new(
                            engine,
                            child_session,
                            proof.birth(),
                        ) else {
                            return Ok(None);
                        };
                        scan = ProviderChildUsageScan {
                            proof: Some(proof.clone()),
                            replaced,
                            accumulator: Some(accumulator),
                            ..Default::default()
                        };
                        if replaced {
                            return Ok(Some((scan, None)));
                        }
                    }
                    let len = (metadata.len - scan.offset)
                        .min(crate::READ_BYTES.saturating_sub(search.bytes) as u64)
                        as usize;
                    let bytes = child.file.read_window_stable(context, scan.offset, len)?;
                    let acc = scan
                        .accumulator
                        .as_mut()
                        .ok_or_else(|| Error::new(Kind::IdentityChanged, Stage::Read))?;
                    let consumed = super::child_usage::scan_lines(
                        context,
                        &bytes,
                        &mut scan.skipping,
                        |row| match row {
                            Some(row) => acc.record(&row),
                            None => acc.mark_partial(),
                        },
                    )?;
                    scan.offset += consumed as u64;
                    scan.checkpoint =
                        Some(conversation::revision(context, &child.file, scan.offset)?);
                    scan.metadata = Some(metadata);
                    if !child.still_named(context, search)? {
                        return Err(Error::new(Kind::IdentityChanged, Stage::Read));
                    }
                    let usage = scan
                        .accumulator
                        .as_ref()
                        .and_then(|a| a.usage(scan.offset < metadata.len || scan.skipping));
                    Ok(Some((scan, usage)))
                };
                let result = match engine {
                    ReportedEngine::Muse => self.muse_child(
                        context,
                        search,
                        &parent_record,
                        proof,
                        512 * 1024 * 1024,
                        true,
                        &mut one,
                    )?,
                    ReportedEngine::Agy => {
                        if !verify_descriptor(context, search, &parent_record, proof)? {
                            return Err(Error::new(Kind::IdentityChanged, Stage::Read));
                        }
                        let Some(child) = ReportedEngine::Agy.parse_session(proof.id()) else {
                            return Ok(None);
                        };
                        agy::visit(
                            context,
                            search,
                            self.agy.as_deref(),
                            &child,
                            512 * 1024 * 1024,
                            &mut one,
                        )?
                    }
                    _ => None,
                };
                if !parent_record.still_named(context, search)?
                    || engine == ReportedEngine::Agy
                        && !verify_descriptor(context, search, &parent_record, proof)?
                {
                    return Err(Error::new(Kind::IdentityChanged, Stage::Read));
                }
                Ok(result)
            },
        )?;
        match value.flatten() {
            Some((mut scan, usage)) if !partial => {
                scan.proof = Some(proof.clone());
                Ok((scan, usage))
            }
            _ => Ok((ProviderChildUsageScan::default(), None)),
        }
    }
}

pub(super) fn verify_child(
    context: &Context,
    child: &Record<'_, '_>,
    proof: &ProviderChildRef,
) -> Result<bool> {
    let Some(old) = proof.child_metadata() else {
        return Ok(false);
    };
    let Some(expected) = proof.child_checkpoint() else {
        return Ok(false);
    };
    let current = child.file.metadata();
    if old.identity != current.identity
        || old.len > current.len
        || old.len == current.len && old != current
    {
        return Ok(false);
    }
    Ok(conversation::revision(context, &child.file, old.len)? == expected)
}
