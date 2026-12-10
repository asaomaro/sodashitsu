//! Bounded scans of verified provider-owned child records.
use super::provider_agy_descriptors::{DescriptorPhase, DescriptorScan};
use super::{Record, Search, Sources, agy, conversation, copilot, grok_cursor};
use crate::{READ_BYTES, provider_children_fold::ProviderFold};
use sha2::{Digest, Sha256};
use sodashitsu_persist::{Error, Kind, Result, Stage, file::Metadata, operation::Context};
use sodashitsu_protocol::agent_report::{ReportedEngine, SessionId};
use std::fmt::Write;
const PARENT_LIMIT: u64 = 512 * 1024 * 1024;

#[derive(Clone, Default)]
pub struct ProviderParentScan {
    parent: Option<String>,
    engine: Option<ReportedEngine>,
    offset: u64,
    metadata: Option<Metadata>,
    checkpoint: Option<String>,
    namespace: Option<String>,
    fold: Option<ProviderFold>,
    descriptors: DescriptorScan,
    // Muse only: exact head-stream evidence, scoped to one binding and child metadata.
    probes: std::collections::BTreeMap<String, ProviderChildRef>,
    probe_next: usize,
}
#[derive(Clone, PartialEq, Eq)]
pub struct ProviderChildRef {
    engine: ReportedEngine,
    parent: String,
    namespace: String,
    id: String,
    // binding includes child UUID/step, raw microsecond birth, and parent event id.
    binding: String,
    birth: u64,
    terminal: Option<String>,
    seal: Metadata,
    descriptor: Option<Metadata>,
    spawn_step: Option<u64>,
    child_metadata: Option<Metadata>,
    child_checkpoint: Option<String>,
    public_messages: std::collections::BTreeMap<String, [u8; 32]>,
    public_invalid: bool,
    public_omitted: bool,
    objective: Option<String>,
}
impl ProviderChildRef {
    pub(super) fn belongs_to(&self, engine: ReportedEngine, parent: &SessionId) -> bool {
        self.engine == engine && self.parent == parent.as_str()
    }
    pub(super) fn id(&self) -> &str {
        &self.id
    }
    pub(super) fn parent(&self) -> &str {
        &self.parent
    }
    pub(super) fn binding(&self) -> &str {
        &self.binding
    }
    pub(super) fn seal(&self) -> Metadata {
        self.seal
    }
    pub(super) fn birth(&self) -> u64 {
        self.birth
    }
    pub(super) fn descriptor(&self) -> Option<Metadata> {
        self.descriptor
    }
    pub(super) fn child_metadata(&self) -> Option<Metadata> {
        self.child_metadata
    }
    pub(super) fn child_checkpoint(&self) -> Option<&str> {
        self.child_checkpoint.as_deref()
    }
    pub(super) fn spawn_step(&self) -> Option<u64> {
        self.spawn_step
    }
    pub(super) fn is_terminal(&self) -> bool {
        self.terminal.is_some()
    }
    pub(super) fn public_omitted(&self) -> bool {
        self.public_omitted
    }
    pub(super) fn public_invalid(&self) -> bool {
        self.public_invalid
    }
    pub(super) fn objective(&self) -> Option<&str> {
        self.objective.as_deref()
    }
    pub(super) fn public_message_matches(&self, id: &str, fingerprint: &[u8; 32]) -> bool {
        self.public_messages.get(id) == Some(fingerprint)
    }
    pub fn birth_witness(&self) -> Option<String> {
        if self.engine != ReportedEngine::Grok {
            return None;
        }
        let mut hash = Sha256::new();
        for value in [&self.parent, &self.namespace, &self.id, &self.binding] {
            hash.update((value.len() as u64).to_be_bytes());
            hash.update(value.as_bytes());
        }
        hash.update(self.birth.to_be_bytes());
        let mut out = String::new();
        for byte in hash.finalize() {
            write!(&mut out, "{byte:02x}").expect("hex");
        }
        Some(out)
    }
    pub fn same_birth_binding(&self, other: &Self) -> bool {
        self.engine == other.engine
            && self.parent == other.parent
            && self.namespace == other.namespace
            && self.id == other.id
            && self.binding == other.binding
            && self.birth == other.birth
            && self.spawn_step == other.spawn_step
            && self.descriptor.map(|m| m.identity) == other.descriptor.map(|m| m.identity)
            && self.child_metadata.map(|m| m.identity) == other.child_metadata.map(|m| m.identity)
    }
    pub fn same_terminal(&self, other: &Self) -> bool {
        self.same_birth_binding(other)
            && self.terminal.is_some()
            && self.terminal == other.terminal
            && self.descriptor == other.descriptor
            && self.public_messages == other.public_messages
            && self.public_invalid == other.public_invalid
            && self.public_omitted == other.public_omitted
    }
}
#[derive(Clone)]
pub struct ProviderChild {
    pub id: String,
    pub started_at_ms: i64,
    pub state: &'static str,
    pub description: Option<String>,
    pub kind: Option<String>,
    pub transcript_available: bool,
    pub usage_available: bool,
    pub model: Option<String>,
    pub model_basis: Option<&'static str>,
    pub reasoning_effort: Option<String>,
    pub reasoning_effort_basis: Option<&'static str>,
    pub proof: Option<ProviderChildRef>,
}
#[derive(Clone)]
pub struct ProviderTerminal {
    pub child: ProviderChild,
    pub ended_at_ms: Option<i64>,
    pub terminal_status: &'static str,
    pub event_id: String,
}
pub struct ProviderParentPage {
    pub status: &'static str,
    pub items: Vec<ProviderChild>,
    pub count: Option<usize>,
    pub terminals: Vec<ProviderTerminal>,
    pub namespace: Option<String>,
    pub metadata: Option<Metadata>,
    pub scanning: bool,
    pub partial: bool,
}
fn unavailable() -> ProviderParentPage {
    ProviderParentPage {
        status: "unavailable",
        items: Vec::new(),
        count: None,
        terminals: Vec::new(),
        namespace: None,
        metadata: None,
        scanning: false,
        partial: false,
    }
}
fn namespace(m: Metadata, checkpoint: &str, previous: Option<&str>) -> String {
    let mut h = Sha256::new();
    h.update(m.identity.device.to_be_bytes());
    h.update(m.identity.inode.to_be_bytes());
    h.update(m.len.to_be_bytes());
    h.update(m.mtime.0.to_be_bytes());
    h.update(m.mtime.1.to_be_bytes());
    h.update(m.ctime.0.to_be_bytes());
    h.update(m.ctime.1.to_be_bytes());
    h.update(checkpoint.as_bytes());
    if let Some(p) = previous {
        h.update(p.as_bytes());
    }
    let mut out = String::new();
    for byte in h.finalize() {
        write!(&mut out, "{byte:02x}").expect("hex");
    }
    out
}
impl Sources {
    pub fn provider_children(
        &self,
        context: &Context,
        engine: ReportedEngine,
        parent: &SessionId,
        scan: ProviderParentScan,
    ) -> Result<(ProviderParentScan, ProviderParentPage)> {
        if !matches!(
            engine,
            ReportedEngine::Muse
                | ReportedEngine::Agy
                | ReportedEngine::Copilot
                | ReportedEngine::Grok
        ) {
            return Ok((ProviderParentScan::default(), unavailable()));
        }
        let mut scan = Some(scan);
        let (selected, partial) = if engine == ReportedEngine::Grok {
            let mut search = Search::default();
            let value = grok_cursor::visit_leaf(
                context,
                &mut search,
                self.grok.as_deref(),
                engine,
                parent,
                PARENT_LIMIT,
                grok_cursor::Leaf::Updates,
                |search, record| {
                    let metadata = record.file.metadata();
                    let result = read_parent(
                        self,
                        context,
                        search,
                        record,
                        engine,
                        parent,
                        scan.take()
                            .ok_or_else(|| Error::new(Kind::IdentityChanged, Stage::Read))?,
                    )?;
                    let same = grok_cursor::visit_leaf(
                        context,
                        search,
                        self.grok.as_deref(),
                        engine,
                        parent,
                        PARENT_LIMIT,
                        grok_cursor::Leaf::Updates,
                        |search, check| {
                            Ok(Some(
                                check.file.metadata() == metadata
                                    && check.still_named(context, search)?,
                            ))
                        },
                    )? == Some(true);
                    if !same {
                        return Err(Error::new(Kind::IdentityChanged, Stage::Read));
                    }
                    Ok(Some(result))
                },
            )?;
            (value, search.partial || search.changed)
        } else {
            self.with_conversation_record(
                context,
                engine,
                parent,
                PARENT_LIMIT,
                |search, record| {
                    read_parent(
                        self,
                        context,
                        search,
                        record,
                        engine,
                        parent,
                        scan.take()
                            .ok_or_else(|| Error::new(Kind::IdentityChanged, Stage::Read))?,
                    )
                },
            )?
        };
        match selected.flatten() {
            Some(value) if !partial => Ok(value),
            _ => Ok((ProviderParentScan::default(), unavailable())),
        }
    }
}
fn read_parent(
    sources: &Sources,
    context: &Context,
    search: &mut Search,
    record: Record<'_, '_>,
    engine: ReportedEngine,
    parent: &SessionId,
    mut scan: ProviderParentScan,
) -> Result<Option<(ProviderParentScan, ProviderParentPage)>> {
    if engine == ReportedEngine::Copilot
        && !copilot::matching_header_budgeted(context, search, &record.file, parent)?
    {
        return Ok(None);
    }
    let metadata = record.file.metadata();
    let same_parent =
        scan.engine == Some(engine) && scan.parent.as_deref() == Some(parent.as_str());
    let same_file = scan.metadata.is_some_and(|old| {
        old.identity == metadata.identity
            && old.len <= metadata.len
            && (old.len != metadata.len || old == metadata)
    });
    let valid = if same_parent && same_file && scan.offset <= metadata.len {
        match &scan.checkpoint {
            Some(checkpoint) => {
                conversation::revision(context, &record.file, scan.offset)? == *checkpoint
            }
            None => scan.offset == 0,
        }
    } else {
        false
    };
    if !valid {
        let initial = conversation::revision(context, &record.file, 0)?;
        let ns = namespace(metadata, &initial, scan.namespace.as_deref());
        scan = ProviderParentScan {
            parent: Some(parent.as_str().to_owned()),
            engine: Some(engine),
            offset: 0,
            metadata: None,
            checkpoint: Some(initial),
            namespace: Some(ns),
            fold: Some(ProviderFold::new(engine, parent.as_str())),
            descriptors: DescriptorScan::default(),
            probes: Default::default(),
            probe_next: 0,
        };
    }
    let length =
        (metadata.len - scan.offset).min(READ_BYTES.saturating_sub(search.bytes) as u64) as usize;
    let bytes = record
        .file
        .read_window_stable(context, scan.offset, length)?;
    search.bytes += length;
    let fold = scan
        .fold
        .as_mut()
        .ok_or_else(|| Error::new(Kind::IdentityChanged, Stage::Read))?;
    fold.consume(&bytes);
    scan.offset += length as u64;
    scan.checkpoint = Some(conversation::revision(context, &record.file, scan.offset)?);
    if !record.still_named(context, search)? {
        return Err(Error::new(Kind::IdentityChanged, Stage::Read));
    }
    context.ensure_live()?;
    scan.metadata = Some(metadata);
    let fold = scan.fold.as_ref().expect("initialized");
    if fold.invalid || fold.limited {
        return Ok(Some((ProviderParentScan::default(), unavailable())));
    }
    if scan.offset < metadata.len || fold.partial() {
        return Ok(Some((
            scan,
            ProviderParentPage {
                status: "pending",
                items: Vec::new(),
                count: None,
                terminals: Vec::new(),
                namespace: None,
                metadata: None,
                scanning: true,
                partial: true,
            },
        )));
    }
    let ns = scan
        .namespace
        .clone()
        .ok_or_else(|| Error::new(Kind::IdentityChanged, Stage::Read))?;
    if engine == ReportedEngine::Agy {
        let pairs = fold
            .agy_pairs()
            .ok_or_else(|| Error::new(Kind::IdentityChanged, Stage::Read))?;
        match scan.descriptors.step(context, search, &record, &pairs)? {
            DescriptorPhase::Pending => {
                return Ok(Some((
                    scan,
                    ProviderParentPage {
                        status: "pending",
                        items: Vec::new(),
                        count: None,
                        terminals: Vec::new(),
                        namespace: None,
                        metadata: None,
                        scanning: true,
                        partial: true,
                    },
                )));
            }
            DescriptorPhase::Invalid => {
                return Ok(Some((ProviderParentScan::default(), unavailable())));
            }
            DescriptorPhase::Done => {}
        }
        let mut items = Vec::new();
        let mut terminals = Vec::new();
        let mut count = 0;
        let mut descriptors: Vec<_> = scan.descriptors.output.iter().collect();
        descriptors.sort_by(|a, b| a.birth_ms.cmp(&b.birth_ms).then_with(|| a.id.cmp(&b.id)));
        for desc in descriptors {
            let terminal = desc.terminal.then(|| {
                format!(
                    "{}:{}:{}:{}:{}",
                    desc.id,
                    desc.step,
                    desc.birth_ms,
                    desc.metadata.identity.device,
                    desc.metadata.identity.inode
                )
            });
            let proof = ProviderChildRef {
                engine,
                parent: parent.as_str().into(),
                namespace: ns.clone(),
                id: desc.id.clone(),
                binding: desc.id.clone(),
                birth: desc.birth_ms,
                terminal: terminal.clone(),
                seal: metadata,
                descriptor: Some(desc.metadata),
                spawn_step: Some(desc.step),
                child_metadata: None,
                child_checkpoint: None,
                public_messages: Default::default(),
                public_invalid: false,
                public_omitted: false,
                objective: None,
            };
            let child = ProviderChild {
                id: desc.id.clone(),
                started_at_ms: desc.birth_ms as i64,
                state: "unknown",
                description: desc.description.clone(),
                kind: desc.kind.clone(),
                transcript_available: false,
                usage_available: false,
                model: None,
                model_basis: None,
                reasoning_effort: None,
                reasoning_effort_basis: None,
                proof: Some(proof),
            };
            if let Some(event_id) = terminal {
                terminals.push(ProviderTerminal {
                    child,
                    ended_at_ms: None,
                    terminal_status: "aborted",
                    event_id,
                });
            } else {
                count += 1;
                if items.len() < 64 {
                    items.push(child);
                }
            }
        }
        let mut page = ProviderParentPage {
            status: "ok",
            items,
            count: Some(count),
            terminals,
            namespace: Some(ns),
            metadata: Some(metadata),
            scanning: false,
            partial: false,
        };
        probe_page(
            sources,
            context,
            search,
            &record,
            &mut page,
            &mut scan.probes,
            &mut scan.probe_next,
        )?;
        if scan.descriptors.step(context, search, &record, &pairs)? != DescriptorPhase::Done {
            return Err(Error::new(Kind::IdentityChanged, Stage::Read));
        }
        return Ok(Some((scan, page)));
    }
    if !fold.seen {
        return Ok(Some((scan, unavailable())));
    }
    let mut items = Vec::new();
    let mut terminals = Vec::new();
    let mut count = 0;
    let mut facts: Vec<_> = fold.facts.values().collect();
    facts.sort_by(|a, b| a.birth_us.cmp(&b.birth_us).then_with(|| a.id.cmp(&b.id)));
    for fact in facts {
        let binding = fact.binding.clone();
        let public_messages = fact
            .messages
            .iter()
            .map(|(id, hash)| (id.clone(), *hash))
            .collect();
        let terminal = fact.terminal.as_ref().map(|(end, at, status)| {
            if engine == ReportedEngine::Grok {
                serde_json::to_string(&(&fact.start_event, end, at, status))
                    .expect("bounded terminal")
            } else {
                format!("{}:{}:{}", fact.start_event, end, at)
            }
        });
        let proof = binding
            .filter(|_| !fact.start_event.is_empty())
            .map(|binding| ProviderChildRef {
                engine,
                parent: parent.as_str().into(),
                namespace: ns.clone(),
                id: fact.id.clone(),
                binding: if engine == ReportedEngine::Grok {
                    serde_json::to_string(&(binding, &fact.start_event)).expect("bounded binding")
                } else {
                    binding
                },
                birth: fact.birth_us,
                terminal: terminal.clone(),
                seal: metadata,
                descriptor: None,
                spawn_step: None,
                child_metadata: None,
                child_checkpoint: None,
                public_messages,
                public_invalid: fact.public_invalid,
                public_omitted: fact.public_omitted,
                objective: fact.objective.clone(),
            });
        let can_read = false; // Probe exact child record before enabling.
        let child = ProviderChild {
            id: fact.id.clone(),
            started_at_ms: (fact.birth_us / 1000) as i64,
            state: if engine == ReportedEngine::Grok && fold.grok_working.contains(&fact.id) {
                "working"
            } else {
                "unknown"
            },
            description: fact
                .objective
                .as_deref()
                .map(|s| crate::conversation::text_at_limit(s, 200).0.to_owned()),
            kind: fact.kind.clone(),
            transcript_available: can_read,
            usage_available: false,
            model: fold.grok_models.get(&fact.id).cloned(),
            model_basis: fold.grok_models.get(&fact.id).map(|_| "creation"),
            reasoning_effort: None,
            reasoning_effort_basis: None,
            proof,
        };
        if fact.active {
            count += 1;
            if items.len() < 64 {
                items.push(child.clone());
            }
        }
        if let (Some((_, at, status)), Some(event_id)) = (&fact.terminal, terminal) {
            if engine == ReportedEngine::Grok && fact.binding.as_deref() == Some("") {
                continue;
            }
            terminals.push(ProviderTerminal {
                child,
                ended_at_ms: Some((at / 1000) as i64),
                terminal_status: status,
                event_id,
            });
        }
    }
    if engine == ReportedEngine::Grok
        && fold
            .facts
            .values()
            .any(|f| f.terminal.is_some() && f.binding.as_deref() == Some(""))
    {
        terminals.clear();
    }
    let count = if fold.uncertain.is_empty() {
        Some(count)
    } else {
        items.clear();
        None
    };
    let mut page = ProviderParentPage {
        status: "ok",
        items,
        count,
        terminals,
        namespace: Some(ns),
        metadata: Some(metadata),
        scanning: false,
        partial: engine == ReportedEngine::Grok
            && fold
                .facts
                .values()
                .any(|f| f.terminal.is_some() && f.binding.as_deref() == Some("")),
    };
    probe_page(
        sources,
        context,
        search,
        &record,
        &mut page,
        &mut scan.probes,
        &mut scan.probe_next,
    )?;
    Ok(Some((scan, page)))
}

/// Probe only bounded exact child records; no guessed path and no content
/// published. Exhaustion leaves the capability disabled and marks partial.
fn probe_page(
    sources: &Sources,
    context: &Context,
    search: &mut Search,
    parent: &Record<'_, '_>,
    page: &mut ProviderParentPage,
    probes: &mut std::collections::BTreeMap<String, ProviderChildRef>,
    probe_next: &mut usize,
) -> Result<()> {
    let current: std::collections::BTreeSet<String> = page
        .items
        .iter()
        .chain(page.terminals.iter().map(|t| &t.child))
        .map(|c| c.id.clone())
        .collect();
    probes.retain(|id, _| current.contains(id));
    let item_count = page.items.len();
    let total = item_count + page.terminals.len();
    let start = if total == 0 { 0 } else { *probe_next % total };
    let mut deferred = None;
    for offset in 0..total {
        let index = (start + offset) % total;
        let child = if index < item_count {
            &mut page.items[index]
        } else {
            &mut page.terminals[index - item_count].child
        };
        let Some(proof) = child.proof.as_mut() else {
            continue;
        };
        if proof.engine == ReportedEngine::Grok {
            let Some(id) = ReportedEngine::Grok.parse_session(proof.id()) else {
                continue;
            };
            if !search.has_budget(256 * 1024, 64, 500, std::time::Duration::from_millis(250)) {
                page.partial = true;
                if deferred.is_none() {
                    deferred = Some(index);
                }
                continue;
            }
            let has = |search: &mut Search,
                       leaf: grok_cursor::Leaf,
                       limit,
                       page_partial: &mut bool|
             -> Result<bool> {
                let old_partial = search.partial;
                let old_changed = search.changed;
                search.partial = false;
                search.changed = false;
                let found = grok_cursor::visit_leaf(
                    context,
                    search,
                    sources.grok.as_deref(),
                    ReportedEngine::Grok,
                    &id,
                    limit,
                    leaf,
                    |search, child| {
                        let metadata = child.file.metadata();
                        if !child.still_named(context, search)? {
                            return Ok(Some(false));
                        }
                        let same = grok_cursor::visit_leaf(
                            context,
                            search,
                            sources.grok.as_deref(),
                            ReportedEngine::Grok,
                            &id,
                            limit,
                            leaf,
                            |search, again| {
                                Ok(Some(
                                    again.file.metadata() == metadata
                                        && again.still_named(context, search)?,
                                ))
                            },
                        )? == Some(true);
                        Ok(Some(same))
                    },
                )?;
                if search.partial || search.changed {
                    *page_partial = true;
                }
                search.partial = old_partial;
                search.changed = old_changed;
                Ok(found == Some(true))
            };
            child.usage_available = has(
                search,
                grok_cursor::Leaf::GrokUsage,
                2 * 1024 * 1024,
                &mut page.partial,
            )?;
            child.transcript_available = proof.is_terminal()
                && has(
                    search,
                    grok_cursor::Leaf::Conversation,
                    PARENT_LIMIT,
                    &mut page.partial,
                )?;
            if !search.has_budget(512 * 1024, 96, 1000, std::time::Duration::from_millis(350)) {
                page.partial = true;
                continue;
            }
            // Optional observation shares the budget, but its own failures do not
            // remove the already verified parent lifecycle or child capabilities.
            let old_partial = search.partial;
            let old_changed = search.changed;
            search.partial = false;
            search.changed = false;
            let model = grok_cursor::visit_leaf(
                context,
                search,
                sources.grok.as_deref(),
                ReportedEngine::Grok,
                &id,
                PARENT_LIMIT,
                grok_cursor::Leaf::Updates,
                |search, record| {
                    let size = record.file.metadata().len;
                    let len = size.min(256 * 1024) as usize;
                    let Some(bytes) =
                        search.window(context, &record.file, size - len as u64, len)?
                    else {
                        return Ok(None);
                    };
                    let value = grok_model_observation(
                        &bytes,
                        proof.id(),
                        proof.birth() / 1000,
                        size > len as u64,
                    );
                    let meta = record.file.metadata();
                    if !record.still_named(context, search)? {
                        return Ok(None);
                    }
                    let same = grok_cursor::visit_leaf(
                        context,
                        search,
                        sources.grok.as_deref(),
                        ReportedEngine::Grok,
                        &id,
                        PARENT_LIMIT,
                        grok_cursor::Leaf::Updates,
                        |search, again| {
                            Ok(Some(
                                again.file.metadata() == meta
                                    && again.still_named(context, search)?,
                            ))
                        },
                    )? == Some(true);
                    if !same {
                        return Ok(None);
                    }
                    Ok(Some(value))
                },
            );
            let probe_partial = search.partial;
            let probe_changed = search.changed;
            search.partial = old_partial;
            search.changed = old_changed;
            if probe_partial || probe_changed || model.is_err() {
                page.partial = true;
            }
            if let Ok(Some(Some((model, effort)))) = model {
                child.model = model;
                child.model_basis = child.model.as_ref().map(|_| "session");
                child.reasoning_effort = effort;
                child.reasoning_effort_basis = child.reasoning_effort.as_ref().map(|_| "session");
            }
            continue;
        }
        if proof.engine == ReportedEngine::Copilot {
            child.transcript_available = proof.terminal.is_some()
                && !proof.public_invalid
                && !proof.public_messages.is_empty();
            continue;
        }
        if proof.engine == ReportedEngine::Muse {
            if let Some(cached) = probes.get(&proof.id).cloned() {
                // Parent seal/terminal may change on append; compare only the
                // birth+binding, then verify the exact child metadata again.
                let mut previous = cached.clone();
                previous.child_metadata = None;
                previous.child_checkpoint = None;
                if previous.same_birth_binding(proof) {
                    let checked = sources.muse_child(
                        context,
                        search,
                        parent,
                        proof,
                        512 * 1024 * 1024,
                        false,
                        |search, record| {
                            let metadata = record.file.metadata();
                            if !record.still_named(context, search)? {
                                return Err(Error::new(Kind::IdentityChanged, Stage::Read));
                            }
                            Ok(Some(metadata))
                        },
                    )?;
                    if checked.is_some() && checked == cached.child_metadata {
                        proof.child_metadata = cached.child_metadata;
                        proof.child_checkpoint = cached.child_checkpoint;
                        child.transcript_available = true;
                        child.usage_available = true;
                        continue;
                    }
                }
                probes.remove(&proof.id);
            }
        }
        if proof.engine == ReportedEngine::Muse
            && READ_BYTES.saturating_sub(search.bytes) < 256 * 1024
        {
            page.partial = true;
            if deferred.is_none() {
                deferred = Some(index);
            }
            continue;
        }
        let found = match proof.engine {
            ReportedEngine::Muse => sources.muse_child(
                context,
                search,
                parent,
                proof,
                512 * 1024 * 1024,
                true,
                |search, child| {
                    let metadata = child.file.metadata();
                    let checkpoint = conversation::revision(context, &child.file, metadata.len)?;
                    if !child.still_named(context, search)? {
                        return Err(Error::new(Kind::IdentityChanged, Stage::Read));
                    }
                    Ok(Some((metadata, checkpoint)))
                },
            )?,
            ReportedEngine::Agy => {
                let Some(id) = ReportedEngine::Agy.parse_session(proof.id()) else {
                    continue;
                };
                agy::visit(
                    context,
                    search,
                    sources.agy.as_deref(),
                    &id,
                    512 * 1024 * 1024,
                    |search, child| {
                        let metadata = child.file.metadata();
                        let checkpoint =
                            conversation::revision(context, &child.file, metadata.len)?;
                        if !child.still_named(context, search)? {
                            return Err(Error::new(Kind::IdentityChanged, Stage::Read));
                        }
                        Ok(Some((metadata, checkpoint)))
                    },
                )?
            }
            _ => None,
        };
        if let Some((metadata, checkpoint)) = found {
            proof.child_metadata = Some(metadata);
            proof.child_checkpoint = Some(checkpoint);
            if proof.engine == ReportedEngine::Muse {
                probes.insert(proof.id.clone(), proof.clone());
            }
            child.transcript_available = true;
            child.usage_available = true;
        }
    }
    *probe_next = deferred.unwrap_or(0);
    if !parent.still_named(context, search)? {
        return Err(Error::new(Kind::IdentityChanged, Stage::Read));
    }
    Ok(())
}

fn grok_model_observation(
    bytes: &[u8],
    child: &str,
    born: u64,
    partial_head: bool,
) -> Option<(Option<String>, Option<String>)> {
    let mut lines: Vec<&[u8]> = bytes.split(|b| *b == b'\n').collect();
    let tail = lines.pop().unwrap_or_default();
    if tail
        .windows(b"\"model_changed\"".len())
        .any(|w| w == b"\"model_changed\"")
    {
        return Some((None, None));
    }
    if partial_head && !lines.is_empty() {
        lines.remove(0);
    }
    for line in lines.into_iter().rev() {
        if !line
            .windows(b"\"model_changed\"".len())
            .any(|w| w == b"\"model_changed\"")
        {
            continue;
        }
        let Some(row) = crate::parse_line(line) else {
            return Some((None, None));
        };
        if row["method"] != "_x.ai/session/update"
            || row["params"]["update"]["sessionUpdate"] != "model_changed"
        {
            continue;
        }
        let p = &row["params"];
        let u = &p["update"];
        if p["sessionId"].as_str() != Some(child)
            || !p["_meta"]["agentTimestampMs"]
                .as_u64()
                .is_some_and(|n| n >= born && n <= 9_007_199_254_740_991)
        {
            return Some((None, None));
        }
        let model = u["model_id"]
            .as_str()
            .filter(|s| {
                !s.is_empty()
                    && s.encode_utf16().count() <= 128
                    && !s
                        .chars()
                        .any(|c| c <= '\u{1f}' || ('\u{7f}'..='\u{9f}').contains(&c))
            })
            .map(str::to_owned);
        let effort = u["reasoning_effort"]
            .as_str()
            .filter(|s| {
                matches!(
                    *s,
                    "none" | "minimal" | "low" | "medium" | "high" | "xhigh" | "max"
                )
            })
            .map(str::to_owned);
        return Some((model, effort));
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::source::tests::{Temporary, run};
    use serde_json::json;
    use std::fs;
    #[test]
    fn grok_model_change_replaces_creation_and_clears_partial_update() {
        let child = "22222222-2222-4222-8222-222222222222";
        let row = json!({"method":"_x.ai/session/update","params":{"sessionId":child,"update":{"sessionUpdate":"model_changed","model_id":"grok-v2","reasoning_effort":"high"},"_meta":{"agentTimestampMs":12}}});
        assert_eq!(
            grok_model_observation(format!("{}\n", row).as_bytes(), child, 10, false),
            Some((Some("grok-v2".into()), Some("high".into())))
        );
        assert_eq!(
            grok_model_observation(b"{\"model_changed\"", child, 10, false),
            Some((None, None))
        );
        assert_eq!(
            grok_model_observation(format!("{}\n", row).as_bytes(), child, 13, false),
            Some((None, None))
        );
    }
    #[tokio::test]
    async fn grok_uses_child_ledger_and_formal_terminal_history() {
        let home = Temporary::new();
        let parent = "11111111-1111-4111-8111-111111111111";
        let child = "22222222-2222-4222-8222-222222222222";
        let root = home.0.join(".grok/sessions/one");
        let parent_dir = root.join(parent);
        let child_dir = root.join(child);
        fs::create_dir_all(&parent_dir).unwrap();
        fs::create_dir_all(&child_dir).unwrap();
        let event = |kind: &str, e: &str, at: u64, extra: serde_json::Value| {
            let mut update = json!({"sessionUpdate":kind,"child_session_id":child,"subagent_id":child,"attempt_id":"a"});
            update
                .as_object_mut()
                .unwrap()
                .extend(extra.as_object().unwrap().clone());
            json!({"method":"_x.ai/session/update","params":{"sessionId":parent,"update":update,"_meta":{"eventId":e,"agentTimestampMs":at}}})
        };
        let start = event(
            "subagent_spawned",
            "start",
            1,
            json!({"parent_session_id":parent,"model":"grok-child"}),
        );
        let finish = event(
            "subagent_finished",
            "finish",
            2,
            json!({"status":"completed"}),
        );
        fs::write(
            parent_dir.join("updates.jsonl"),
            format!("{}\n{}\n", start, finish),
        )
        .unwrap();
        fs::write(
            child_dir.join("chat_history.jsonl"),
            format!("{}\n", json!({"type":"assistant","content":"result"})),
        )
        .unwrap();
        fs::write(child_dir.join("usage.json"),json!({"sessionId":child,"updatedAt":"2026-12-01T00:00:00Z","session":{"inputTokens":100,"outputTokens":20,"cachedReadTokens":10,"cacheCreationTokens":5,"reasoningTokens":2,"totalTokens":120,"modelCalls":1,"costUsdTicks":123456789}}).to_string()).unwrap();
        let roots = Sources::new(Some(home.0.clone()), None, None);
        run(move |ctx| {
            let parent = ReportedEngine::Grok.parse_session(parent).unwrap();
            let (_, page) = roots.provider_children(
                ctx,
                ReportedEngine::Grok,
                &parent,
                ProviderParentScan::default(),
            )?;
            assert_eq!(page.count, Some(0));
            assert_eq!(page.terminals.len(), 1);
            let proof = page.terminals[0].child.proof.as_ref().unwrap();
            let (_, usage) = roots.provider_child_usage(
                ctx,
                ReportedEngine::Grok,
                &parent,
                proof,
                Default::default(),
            )?;
            let usage = usage.unwrap();
            assert_eq!(usage.tokens.unwrap().total, Some(120));
            assert_eq!(usage.cost_ticks, Some(123456789));
            let transcript = roots.provider_child_transcript(
                ctx,
                ReportedEngine::Grok,
                &parent,
                proof,
                [1; 16],
                None,
            )?;
            assert_eq!(transcript.entries[0].text, "result");
            fs::create_dir_all(home.0.join(".grok/sessions/two").join(child)).unwrap();
            assert!(
                roots
                    .provider_child_usage(
                        ctx,
                        ReportedEngine::Grok,
                        &parent,
                        proof,
                        Default::default()
                    )?
                    .1
                    .is_none()
            );
            Ok(())
        })
        .await;
    }
    #[tokio::test]
    async fn grok_optional_model_probe_failure_keeps_usage_and_empty_attempt_terminal_is_partial() {
        let home = Temporary::new();
        let parent = "11111111-1111-4111-8111-111111111111";
        let child1 = "22222222-2222-4222-8222-222222222222";
        let child2 = "33333333-3333-4333-8333-333333333333";
        let root = home.0.join(".grok/sessions/one");
        let parent_dir = root.join(parent);
        let child1_dir = root.join(child1);
        let child2_dir = root.join(child2);
        fs::create_dir_all(&parent_dir).unwrap();
        fs::create_dir_all(&child1_dir).unwrap();
        fs::create_dir_all(&child2_dir).unwrap();
        let spawn1 = json!({"method":"_x.ai/session/update","params":{"sessionId":parent,"update":{"sessionUpdate":"subagent_spawned","child_session_id":child1,"subagent_id":child1,"attempt_id":"a","parent_session_id":parent,"model":"grok-init"},"_meta":{"eventId":"s1","agentTimestampMs":1}}});
        let spawn2 = json!({"method":"_x.ai/session/update","params":{"sessionId":parent,"update":{"sessionUpdate":"subagent_spawned","child_session_id":child2,"subagent_id":child2,"parent_session_id":parent},"_meta":{"eventId":"s2","agentTimestampMs":2}}});
        let finish2 = json!({"method":"_x.ai/session/update","params":{"sessionId":parent,"update":{"sessionUpdate":"subagent_finished","child_session_id":child2,"subagent_id":child2,"status":"completed"},"_meta":{"eventId":"f2","agentTimestampMs":3}}});
        fs::write(
            parent_dir.join("updates.jsonl"),
            format!("{spawn1}\n{spawn2}\n{finish2}\n"),
        )
        .unwrap();
        fs::write(child1_dir.join("usage.json"), json!({"sessionId":child1,"updatedAt":"2026-12-01T00:00:00Z","session":{"inputTokens":100,"outputTokens":20,"cachedReadTokens":10,"cacheCreationTokens":5,"reasoningTokens":2,"totalTokens":120,"modelCalls":1}}).to_string()).unwrap();
        // Make child1 updates.jsonl a symlink so optional model probe fails closed without dropping usage_available.
        std::os::unix::fs::symlink(
            parent_dir.join("updates.jsonl"),
            child1_dir.join("updates.jsonl"),
        )
        .unwrap();
        let roots = Sources::new(Some(home.0.clone()), None, None);
        run(move |ctx| {
            let parent = ReportedEngine::Grok.parse_session(parent).unwrap();
            let (_, page) = roots.provider_children(
                ctx,
                ReportedEngine::Grok,
                &parent,
                ProviderParentScan::default(),
            )?;
            assert_eq!(page.count, Some(1));
            assert_eq!(page.items.len(), 1);
            assert!(page.items[0].usage_available);
            assert!(!page.items[0].transcript_available);
            assert_eq!(page.items[0].model.as_deref(), Some("grok-init"));
            assert_eq!(page.items[0].model_basis, Some("creation"));
            assert!(page.terminals.is_empty());
            assert!(page.partial);
            Ok(())
        })
        .await;
    }
    #[tokio::test]
    async fn grok_many_children_reserve_budget_for_parent_recheck() {
        let home = Temporary::new();
        let parent = "11111111-1111-4111-8111-111111111111";
        let root = home.0.join(".grok/sessions/one");
        let parent_dir = root.join(parent);
        fs::create_dir_all(&parent_dir).unwrap();
        let mut lines = String::new();
        for i in 1..=30u32 {
            let child = format!("22222222-2222-4222-8222-{i:012}");
            let child_dir = root.join(&child);
            fs::create_dir_all(&child_dir).unwrap();
            fs::write(child_dir.join("usage.json"), json!({"sessionId":child,"updatedAt":"2026-12-01T00:00:00Z","session":{"inputTokens":100,"outputTokens":20,"cachedReadTokens":10,"cacheCreationTokens":5,"reasoningTokens":2,"totalTokens":120,"modelCalls":1}}).to_string()).unwrap();
            lines.push_str(&json!({"method":"_x.ai/session/update","params":{"sessionId":parent,"update":{"sessionUpdate":"subagent_spawned","child_session_id":child,"subagent_id":child,"attempt_id":"a","parent_session_id":parent},"_meta":{"eventId":format!("s{i}"),"agentTimestampMs":i as u64}}}).to_string());
            lines.push('\n');
        }
        fs::write(parent_dir.join("updates.jsonl"), lines).unwrap();
        let roots = Sources::new(Some(home.0.clone()), None, None);
        run(move |ctx| {
            let parent = ReportedEngine::Grok.parse_session(parent).unwrap();
            let (_, page) = roots.provider_children(
                ctx,
                ReportedEngine::Grok,
                &parent,
                ProviderParentScan::default(),
            )?;
            assert_eq!(page.status, "ok");
            assert_eq!(page.count, Some(30));
            assert_eq!(page.items.len(), 30);
            assert!(page.items.iter().any(|c| c.usage_available));
            Ok(())
        })
        .await;
    }
    #[tokio::test]
    async fn copilot_terminal_without_public_messages_remains_history_only() {
        let home = Temporary::new();
        let parent = "11111111-1111-4111-8111-111111111111";
        let dir = home.0.join(".copilot/session-state").join(parent);
        fs::create_dir_all(&dir).unwrap();
        let rows = [
            json!({"type":"session.start","data":{"sessionId":parent}}),
            json!({"id":"start","type":"custom_agent.started","timestamp":"2026-01-01T00:00:00Z","data":{"toolCallId":"call:no-text"}}),
            json!({"id":"hidden","type":"assistant.message","timestamp":"2026-01-01T00:00:01Z","hidden":true,"data":{"parentToolCallId":"call:no-text","messageId":"message","content":"private"}}),
            json!({"id":"end","type":"custom_agent.completed","timestamp":"2026-01-01T00:00:02Z","data":{"toolCallId":"call:no-text"}}),
        ];
        fs::write(
            dir.join("events.jsonl"),
            rows.iter()
                .map(|row| format!("{row}\n"))
                .collect::<String>(),
        )
        .unwrap();
        let roots = Sources::new(Some(home.0.clone()), None, None);
        run(move |ctx| {
            let parent = ReportedEngine::Copilot.parse_session(parent).unwrap();
            let (_, page) = roots.provider_children(
                ctx,
                ReportedEngine::Copilot,
                &parent,
                ProviderParentScan::default(),
            )?;
            assert_eq!(page.count, Some(0));
            assert_eq!(page.terminals.len(), 1);
            let child = &page.terminals[0].child;
            assert!(child.proof.is_some());
            assert!(!child.transcript_available);
            assert!(!child.usage_available);
            Ok(())
        })
        .await;
    }
    #[tokio::test]
    async fn muse_exact_binding_public_content_and_parent_replacement() {
        let home = Temporary::new();
        let parent = "01991b28-c400-7000-8000-000000000001";
        let child = "11111111-1111-4111-8111-111111111111";
        let dir = home
            .0
            .join(".local/share/muse/sessions")
            .join("2025/09/05")
            .join(parent);
        let sub = dir.join("subagent").join(child);
        fs::create_dir_all(&sub).unwrap();
        let ev = |id: &str, kind: &str, v: u64, at: u64, record: serde_json::Value| json!({"schema_version":1,"payload_schema_version":v,"record_type":"event","durability":"durable","id":id,"recorded_at":at,"stream":{"kind":"session","id":parent},"payload_type":format!("subagent.control.{kind}"),"payload":{"kind":"subagent_control","record":record}});
        let rows = [
            ev(
                "spawn",
                "spawn_accepted",
                4,
                1000,
                json!({"kind":"spawn_accepted","subagent_id":"workflow:child.1","objective":"public objective"}),
            ),
            ev(
                "start",
                "start_attested",
                1,
                1001,
                json!({"kind":"start_attested","subagent_id":"workflow:child.1"}),
            ),
            ev(
                "bind",
                "child_session_bound",
                1,
                1002,
                json!({"kind":"child_session_bound","subagent_id":"workflow:child.1","schema_version":1,"storage_layout":"nested_session_v1","child_session_id":child}),
            ),
        ];
        let file = dir.join("session.jsonl");
        fs::write(
            &file,
            rows.iter()
                .map(|r| r.to_string() + "\n")
                .collect::<String>(),
        )
        .unwrap();
        let result = json!({"schema_version":1,"payload_schema_version":1,"stream":{"kind":"session","id":child},"payload_type":"runtime.session","payload":{"kind":"run","event":{"kind":"workflow_child_result_submitted","child_session_stream":{"kind":"session","id":child},"payload":{"text":"public result"}}}});
        let model = json!({"schema_version":1,"payload_schema_version":1,"stream":{"kind":"session","id":child},"payload_type":"run.model.configured","recorded_at":1002,"payload":{"kind":"run_model","record":{"model_id":"fixture-model[1m]"}}});
        let child_file = sub.join("session.jsonl");
        fs::write(&child_file, format!("{result}\n{model}\n")).unwrap();
        let roots = Sources::new(Some(home.0.clone()), None, None);
        run(move |ctx| {
            let session = ReportedEngine::Muse.parse_session(parent).unwrap();
            let (_, page) = roots.provider_children(
                ctx,
                ReportedEngine::Muse,
                &session,
                ProviderParentScan::default(),
            )?;
            assert_eq!(page.status, "ok");
            assert_eq!(page.count, Some(1));
            assert!(page.items[0].transcript_available);
            let proof = page.items[0].proof.as_ref().unwrap();
            let child_page = roots.provider_child_transcript(
                ctx,
                ReportedEngine::Muse,
                &session,
                proof,
                [1; 16],
                None,
            )?;
            assert_eq!(child_page.entries[0].text, "public objective");
            assert_eq!(child_page.entries[1].text, "public result");
            let observed = roots.muse_child_observation(ctx, &session, proof)?.unwrap();
            assert_eq!(observed.model.as_deref(), Some("fixture-model[1m]"));
            assert_eq!(observed.child_session, child);
            assert!(roots.verify_muse_child_observation(ctx, &session, proof, &observed)?);
            fs::write(&child_file, format!("{result}\n{model}\n{{}}\n")).unwrap();
            assert!(!roots.verify_muse_child_observation(ctx, &session, proof, &observed)?);
            fs::rename(&file, dir.join("old.jsonl")).unwrap();
            fs::write(&file, "{}\n").unwrap();
            assert!(
                roots
                    .provider_child_transcript(
                        ctx,
                        ReportedEngine::Muse,
                        &session,
                        proof,
                        [1; 16],
                        None
                    )
                    .is_err()
            );
            Ok(())
        })
        .await;
    }
    #[tokio::test]
    async fn muse_head_probes_progress_and_replacement_retires_old_identity() {
        let home = Temporary::new();
        let parent = "01991b28-c400-7000-8000-000000000001";
        let dir = home
            .0
            .join(".local/share/muse/sessions")
            .join("2025/09/05")
            .join(parent);
        fs::create_dir_all(&dir).unwrap();
        let mut rows = Vec::new();
        for i in 0..20u64 {
            let id = format!("child-{i}");
            let child = format!("00000000-0000-4000-8000-{i:012x}");
            let event = |name: &str, at: u64, record: serde_json::Value| {
                json!({
                "schema_version":1,"payload_schema_version":1,"record_type":"event","durability":"durable",
                "id":format!("{name}-{i}"),"recorded_at":at,"stream":{"kind":"session","id":parent},
                "payload_type":format!("subagent.control.{name}"),"payload":{"kind":"subagent_control","record":record}})
            };
            rows.push(event(
                "start_attested",
                1000 + i,
                json!({"kind":"start_attested","subagent_id":id}),
            ));
            rows.push(event("child_session_bound",2000+i,json!({"kind":"child_session_bound","subagent_id":id,"schema_version":1,"storage_layout":"nested_session_v1","child_session_id":child})));
            let leaf = dir.join("subagent").join(&child);
            fs::create_dir_all(&leaf).unwrap();
            let header = json!({"schema_version":1,"stream":{"kind":"session","id":child}});
            fs::write(
                leaf.join("session.jsonl"),
                format!("{header}\n{}", "x".repeat(256 * 1024)),
            )
            .unwrap();
        }
        fs::write(
            dir.join("session.jsonl"),
            rows.iter()
                .map(|v| v.to_string() + "\n")
                .collect::<String>(),
        )
        .unwrap();
        let roots = Sources::new(Some(home.0.clone()), None, None);
        run(move |ctx| {
            let session=ReportedEngine::Muse.parse_session(parent).unwrap();
            let (scan,first)=roots.provider_children(ctx,ReportedEngine::Muse,&session,ProviderParentScan::default())?;
            assert!(first.partial);
            assert!(first.items.iter().any(|item| !item.transcript_available));
            // Every poll, early active child records grow. They invalidate
            // their cached full metadata and require a new bounded head read.
            let grow_front = || {
                for i in 0..15u64 {
                    let path=dir.join("subagent").join(format!("00000000-0000-4000-8000-{i:012x}")).join("session.jsonl");
                    let mut file=fs::OpenOptions::new().append(true).open(path).unwrap();
                    std::io::Write::write_all(&mut file,b"x").unwrap();
                }
            };
            grow_front();
            let (scan,second)=roots.provider_children(ctx,ReportedEngine::Muse,&session,scan)?;
            let last=second.items.iter().find(|item|item.id=="child-19").unwrap();
            assert!(last.transcript_available && last.usage_available);
            let old=last.proof.as_ref().unwrap().clone();
            grow_front();
            let (scan,third)=roots.provider_children(ctx,ReportedEngine::Muse,&session,scan)?;
            assert!(third.items.iter().find(|item|item.id=="child-19").unwrap().transcript_available);
            let child=dir.join("subagent/00000000-0000-4000-8000-000000000013/session.jsonl");
            fs::rename(&child,child.with_extension("old")).unwrap();
            fs::write(&child,format!("{}\n",json!({"schema_version":1,"stream":{"kind":"session","id":"00000000-0000-4000-8000-000000000013"}}))).unwrap();
            let (_,next)=roots.provider_children(ctx,ReportedEngine::Muse,&session,scan)?;
            let current=next.items.iter().find(|item|item.id=="child-19").unwrap().proof.as_ref().unwrap();
            assert!(next.items.iter().find(|item|item.id=="child-19").unwrap().transcript_available);
            assert!(!old.same_birth_binding(current));
            Ok(())
        }).await;
    }

    #[tokio::test]
    async fn agy_descriptor_identity_and_parent_proof_are_both_required() {
        let home = Temporary::new();
        let parent = "11111111-1111-4111-8111-111111111111";
        let child = "22222222-2222-4222-8222-222222222222";
        let root = home.0.join(".gemini/antigravity-cli/brain");
        let system = root.join(parent).join(".system_generated");
        let logs = system.join("logs");
        let subs = system.join("subagents");
        fs::create_dir_all(&logs).unwrap();
        fs::create_dir_all(&subs).unwrap();
        let start = json!({"step_index":1,"source":"MODEL","type":"PLANNER_RESPONSE","status":"DONE","tool_calls":[{"name":"invoke_subagent"}]});
        let content = format!(
            "Created At: now\nCompleted At: now\nCreated the following subagent:\n{{\"conversationId\":\"{child}\"}}\nThe subagent will send you a message when it has completed its task or requires guidance. There is no need to poll for its response."
        );
        let result = json!({"step_index":2,"source":"MODEL","type":"GENERIC","status":"DONE","created_at":"2026-01-01T00:00:00Z","content":content});
        fs::write(
            logs.join("transcript.jsonl"),
            format!("{start}\n{result}\n"),
        )
        .unwrap();
        let desc = subs.join(format!("{child}.json"));
        fs::write(
            &desc,
            json!({"conversationId":child,"spawnStepIndex":2,"state":"SUBAGENT_STATE_ALIVE"})
                .to_string(),
        )
        .unwrap();
        let child_logs = root.join(child).join(".system_generated/logs");
        fs::create_dir_all(&child_logs).unwrap();
        fs::write(child_logs.join("transcript.jsonl"), "{}\n").unwrap();
        let roots = Sources::new(Some(home.0.clone()), None, None);
        run(move |ctx| {
            let parent = ReportedEngine::Agy.parse_session(parent).unwrap();
            let (scan, page) = roots.provider_children(
                ctx,
                ReportedEngine::Agy,
                &parent,
                ProviderParentScan::default(),
            )?;
            assert_eq!(page.count, Some(1));
            assert!(page.items[0].transcript_available);
            let proof = page.items[0].proof.as_ref().unwrap();
            fs::write(
                &desc,
                json!({"conversationId":child,"spawnStepIndex":999,"state":"SUBAGENT_STATE_ALIVE"})
                    .to_string(),
            )
            .unwrap();
            assert!(
                roots
                    .provider_child_transcript(
                        ctx,
                        ReportedEngine::Agy,
                        &parent,
                        proof,
                        [1; 16],
                        None
                    )
                    .is_err()
            );
            assert!(
                roots
                    .provider_children(ctx, ReportedEngine::Agy, &parent, scan)
                    .is_err()
            );
            Ok(())
        })
        .await;
    }
    #[tokio::test]
    async fn copilot_public_conflict_blocks_terminal_and_pending_has_no_count() {
        let home = Temporary::new();
        let id = "11111111-1111-4111-8111-111111111111";
        let dir = home.0.join(".copilot/session-state").join(id);
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("events.jsonl");
        let start = json!({"type":"session.start","data":{"sessionId":id}});
        let child = json!({"id":"one","type":"custom_agent.started","timestamp":"2026-01-01T00:00:00Z","data":{"toolCallId":"child:one"}});
        fs::write(&path, format!("{start}\n{child}\n{{")).unwrap();
        let roots = Sources::new(Some(home.0.clone()), None, None);
        run(move |ctx| {
            let session = ReportedEngine::Copilot.parse_session(id).unwrap();
            let (_, page) = roots.provider_children(
                ctx,
                ReportedEngine::Copilot,
                &session,
                ProviderParentScan::default(),
            )?;
            assert_eq!(page.status, "pending");
            assert_eq!(page.count, None);
            assert!(page.items.is_empty());
            Ok(())
        })
        .await;
    }
}
