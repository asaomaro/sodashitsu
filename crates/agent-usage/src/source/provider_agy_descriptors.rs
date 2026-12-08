//! AGY descriptor continuation; never publishes a partial result.
use super::{Record, Search, record_metadata_with_limit};
use crate::READ_BYTES;
use sodashitsu_persist::{Error, Kind, Result, Stage, file::Metadata, operation::Context};
use std::{
    collections::{BTreeMap, BTreeSet},
    ffi::OsString,
    path::Path,
};
const DESC_MAX: usize = 32 * 1024;
#[derive(Clone)]
pub(super) struct Descriptor {
    pub id: String,
    pub step: u64,
    pub birth_ms: u64,
    pub terminal: bool,
    pub metadata: Metadata,
    pub description: Option<String>,
    pub kind: Option<String>,
}
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum DescriptorPhase {
    Pending,
    Invalid,
    Done,
}
#[derive(Clone, Default)]
pub(super) struct DescriptorScan {
    pub parent: Option<Metadata>,
    pub directory: Option<Metadata>,
    pub names: Vec<OsString>,
    pub position: usize,
    pub seen: BTreeSet<u64>,
    pub output: Vec<Descriptor>,
}
impl DescriptorScan {
    /// Parent is the already-open exact parent transcript. `pairs` is the
    /// complete-EOF parent proof. Reopen and compare directory metadata on every
    /// slice, check each descriptor by stable FD and name, and recheck parent.
    pub fn step(
        &mut self,
        context: &Context,
        search: &mut Search,
        parent: &Record<'_, '_>,
        pairs: &[(u64, String, u64)],
    ) -> Result<DescriptorPhase> {
        let Some(system) = parent.parent.path().parent() else {
            return Err(Error::new(Kind::InvalidPath, Stage::Read));
        };
        let dirpath = system.join("subagents");
        let Some(dir) = search.root(context, &dirpath)? else {
            return Ok(DescriptorPhase::Invalid);
        };
        let current = dir.metadata(context)?;
        if self.parent.is_some_and(|m| m != parent.file.metadata())
            || self.directory.is_some_and(|m| m != current)
        {
            return Err(Error::new(Kind::IdentityChanged, Stage::Read));
        }
        if self.directory.is_none() {
            let names = search.names(context, &dir)?;
            if search.partial || names.len() > 256 {
                return Ok(DescriptorPhase::Invalid);
            };
            self.parent = Some(parent.file.metadata());
            self.directory = Some(current);
            self.names = names;
        }
        // Directory timestamps do not change on writes to existing files.
        // Re-check every prior descriptor's full metadata before continuing.
        for previous in &self.output {
            let filename = format!("{}.json", previous.id);
            if dir.entry_metadata(context, Path::new(&filename))? != previous.metadata {
                return Err(Error::new(Kind::IdentityChanged, Stage::Read));
            }
        }
        let expected: BTreeMap<_, _> = pairs
            .iter()
            .map(|(step, id, birth)| (*step, (id.as_str(), *birth)))
            .collect();
        if expected.len() != pairs.len() {
            return Ok(DescriptorPhase::Invalid);
        }
        while self.position < self.names.len() {
            context.ensure_live()?;
            let name = Path::new(&self.names[self.position]);
            let Some(rawname) = name.to_str() else {
                return Ok(DescriptorPhase::Invalid);
            };
            let Some(id) = rawname.strip_suffix(".json") else {
                self.position += 1;
                continue;
            };
            if sodashitsu_protocol::pane_invocation::parse_id(&id.to_ascii_lowercase()).is_none() {
                return Ok(DescriptorPhase::Invalid);
            }
            let Some(metadata) =
                record_metadata_with_limit(context, search, &dir, name, DESC_MAX as u64)?
            else {
                return Ok(DescriptorPhase::Invalid);
            };
            let remaining = READ_BYTES.saturating_sub(search.bytes);
            if metadata.len as usize > remaining {
                dir.verify_current(context)?;
                if dir.metadata(context)? != current || !parent.still_named(context, search)? {
                    return Err(Error::new(Kind::IdentityChanged, Stage::Read));
                }
                return Ok(DescriptorPhase::Pending);
            }
            let Some(record) =
                Record::open_with_limit(context, search, &dir, name, metadata, DESC_MAX)?
            else {
                return Ok(DescriptorPhase::Invalid);
            };
            let Some(bytes) = search.window(context, &record.file, 0, metadata.len as usize)?
            else {
                return Ok(DescriptorPhase::Invalid);
            };
            let Some(row) = crate::parse_line(&bytes) else {
                return Ok(DescriptorPhase::Invalid);
            };
            let Some(step) = row["spawnStepIndex"]
                .as_u64()
                .filter(|v| *v <= 9_007_199_254_740_991)
            else {
                return Ok(DescriptorPhase::Invalid);
            };
            let Some((expected_id, birth)) = expected.get(&step) else {
                return Ok(DescriptorPhase::Invalid);
            };
            if row["conversationId"].as_str() != Some(id)
                || *expected_id != id
                || !self.seen.insert(step)
            {
                return Ok(DescriptorPhase::Invalid);
            }
            let terminal = match row["state"].as_str() {
                Some("SUBAGENT_STATE_ALIVE") => false,
                Some("SUBAGENT_STATE_KILLED") => true,
                _ => return Ok(DescriptorPhase::Invalid),
            };
            if !record.still_named(context, search)? {
                return Err(Error::new(Kind::IdentityChanged, Stage::Read));
            }
            let label = |v: &serde_json::Value, limit: usize| -> Option<String> {
                let raw = v.as_str()?;
                let clean: String = raw
                    .chars()
                    .map(|c| if c.is_control() { ' ' } else { c })
                    .collect();
                let (text, _) = crate::conversation::text_at_limit(clean.trim(), limit);
                (!text.is_empty()).then(|| text.to_owned())
            };
            let description = label(&row["subagentDescriptor"]["role"], 200);
            let kind = label(&row["subagentDescriptor"]["typeName"], 64);
            self.output.push(Descriptor {
                id: id.to_owned(),
                step,
                birth_ms: *birth,
                terminal,
                metadata,
                description,
                kind,
            });
            self.position += 1;
        }
        dir.verify_current(context)?;
        if dir.metadata(context)? != current || !parent.still_named(context, search)? {
            return Err(Error::new(Kind::IdentityChanged, Stage::Read));
        }
        Ok(if self.seen.len() == expected.len() {
            DescriptorPhase::Done
        } else {
            DescriptorPhase::Invalid
        })
    }
}
