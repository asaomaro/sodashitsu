//! Provider child observations held by the existing per-report owner.
use super::{Broker, Failure, RecordRead, Result, codex_children::Entry};
use crate::runtime::panes::BindingScope;
use sodashitsu_agent_usage::{
    ProviderChildRef, ProviderChildUsageScan, ProviderParentPage, ProviderParentScan,
};
use sodashitsu_protocol::{
    agent_conversation::Cursor, agent_report::ReportedEngine, child_transcript::Page,
    child_usage::Usage, subagent_report::Id,
};
use std::{
    sync::{Arc, Weak},
    time::Instant,
};
use uuid::Uuid;

#[derive(Default)]
pub(super) struct State {
    scan: ProviderParentScan,
    namespace: Option<String>,
    facts: Vec<Fact>,
    revision: Option<Uuid>,
    view: Option<View>,
    muse_cursor: usize,
}
#[derive(Clone)]
struct Fact {
    id: String,
    proof: ProviderChildRef,
    entry: Uuid,
}
struct View {
    token: Uuid,
    metadata: sodashitsu_persist::file::Metadata,
    namespace: String,
}
#[derive(Clone)]
pub(in crate::runtime) struct Selection {
    entry: Weak<Entry>,
    id: Id,
    proof: ProviderChildRef,
    history: Option<Uuid>,
    terminal: bool,
}
#[derive(Clone)]
pub(in crate::runtime) struct Proof {
    entry: Weak<Entry>,
    token: Uuid,
    muse_update: Option<Arc<std::sync::Mutex<Option<super::muse_metadata::Collected>>>>,
}
impl Proof {
    pub(in crate::runtime) fn publish<T>(&self, f: impl FnOnce() -> T) -> Result<T> {
        let entry = self.entry.upgrade().ok_or(Failure::Changed)?;
        let state = entry.state.lock().map_err(|_| Failure::Internal)?;
        if state
            .provider
            .view
            .as_ref()
            .is_none_or(|view| view.token != self.token)
        {
            return Err(Failure::Changed);
        }
        if let Some(update) = &self.muse_update {
            if let Ok(mut update) = update.lock() {
                if let Some(value) = update.take() {
                    value.commit();
                }
            }
        }
        Ok(f())
    }
}
pub(in crate::runtime) struct Observation {
    pub status: &'static str,
    pub count: Option<usize>,
    pub agents: Vec<serde_json::Value>,
    pub items: Vec<serde_json::Value>,
    pub revision: Option<Uuid>,
    pub partial: bool,
}
pub(in crate::runtime) enum Read {
    Open {
        usage: bool,
        birth_witness: Option<String>,
    },
    Transcript {
        selection: Uuid,
        cursor: Option<Cursor>,
    },
    Usage {
        scan: ProviderChildUsageScan,
    },
}
pub(in crate::runtime) enum Payload {
    Open,
    Transcript(Page),
    Usage(ProviderChildUsageScan, Option<Usage>),
}
pub(in crate::runtime) struct Selected {
    pub selection: Selection,
    pub proof: Proof,
    pub payload: Payload,
    pub live: bool,
}
fn valid_engine(e: ReportedEngine) -> bool {
    matches!(
        e,
        ReportedEngine::Agy | ReportedEngine::Muse | ReportedEngine::Copilot | ReportedEngine::Grok
    )
}
fn changed() -> sodashitsu_persist::Error {
    sodashitsu_persist::Error::new(
        sodashitsu_persist::Kind::ConditionChanged,
        sodashitsu_persist::Stage::Read,
    )
}
fn capable(c: &sodashitsu_agent_usage::ProviderChild, usage: bool) -> bool {
    c.proof.is_some()
        && if usage {
            c.usage_available
        } else {
            c.transcript_available
        }
}
fn label(value: &Option<String>, max: usize) -> Option<String> {
    value.as_ref().map(|s| {
        let mut remaining = max;
        s.chars()
            .take_while(|c| {
                let n = c.len_utf16();
                if n > remaining {
                    false
                } else {
                    remaining -= n;
                    true
                }
            })
            .collect()
    })
}
fn item(c: &sodashitsu_agent_usage::ProviderChild, engine: ReportedEngine) -> serde_json::Value {
    let mut row = serde_json::json!({"agent_id":c.id,"started_at_ms":u64::try_from(c.started_at_ms).ok(),"agent_type":label(&c.kind,64),"description":label(&c.description,200),"state":if matches!(c.state,"idle" | "working") { c.state } else { "unknown" },"model":label(&c.model,128),"model_basis":c.model_basis,"reasoning_effort":label(&c.reasoning_effort,64),"reasoning_effort_basis":c.reasoning_effort_basis,"transcript_available":engine != ReportedEngine::Copilot && engine != ReportedEngine::Grok && capable(c,false),"usage_available":engine != ReportedEngine::Copilot && capable(c,true)});
    if engine == ReportedEngine::Grok {
        if let Some(witness) = c.proof.as_ref().and_then(ProviderChildRef::birth_witness) {
            row["birth_witness"] = witness.into();
        }
    }
    row
}
impl State {
    fn adopt(
        &mut self,
        scan: ProviderParentScan,
        page: ProviderParentPage,
        engine: ReportedEngine,
    ) -> Observation {
        self.scan = scan;
        self.view = None;
        if page.status != "ok"
            || page.scanning
            || page.metadata.is_none()
            || page.namespace.is_none()
        {
            return Observation {
                status: if page.status == "ok" {
                    "pending"
                } else {
                    page.status
                },
                count: None,
                agents: vec![],
                items: vec![],
                revision: None,
                partial: true,
            };
        }
        if self.namespace != page.namespace {
            self.facts.clear();
            self.revision = None;
            self.namespace = page.namespace.clone();
        }
        let mut facts = Vec::new();
        let mut items = Vec::new();
        for terminal in page.terminals.iter().rev().take(256) {
            let Some(proof) = terminal.child.proof.as_ref() else {
                continue;
            };
            let entry = self
                .facts
                .iter()
                .find(|f| f.id == terminal.child.id && f.proof.same_terminal(proof))
                .map(|f| f.entry)
                .unwrap_or_else(Uuid::new_v4);
            facts.push(Fact {
                id: terminal.child.id.clone(),
                proof: proof.clone(),
                entry,
            });
            let mut item = serde_json::json!({"entry_id":entry,"agent_id":terminal.child.id,"terminal_status":terminal.terminal_status,"started_at_ms":u64::try_from(terminal.child.started_at_ms).ok(),"ended_at_ms":terminal.ended_at_ms.and_then(|n|u64::try_from(n).ok()),"description":label(&terminal.child.description,200),"agent_type":label(&terminal.child.kind,64),"transcript_available":capable(&terminal.child,false),"usage_available":engine != ReportedEngine::Copilot && capable(&terminal.child,true)});
            if engine == ReportedEngine::Grok {
                item["model"] = serde_json::json!(label(&terminal.child.model, 128));
                item["model_basis"] = serde_json::json!(terminal.child.model_basis);
                item["reasoning_effort"] =
                    serde_json::json!(label(&terminal.child.reasoning_effort, 64));
                item["reasoning_effort_basis"] =
                    serde_json::json!(terminal.child.reasoning_effort_basis);
            }
            items.push(item);
        }
        if self.revision.is_none()
            || self.facts.len() != facts.len()
            || self
                .facts
                .iter()
                .zip(&facts)
                .any(|(a, b)| a.entry != b.entry)
        {
            self.revision = Some(Uuid::new_v4());
        }
        self.facts = facts;
        self.view = Some(View {
            token: Uuid::new_v4(),
            metadata: page.metadata.unwrap(),
            namespace: page.namespace.unwrap(),
        });
        Observation {
            status: "ok",
            count: page.count,
            agents: page.items.iter().map(|child| item(child, engine)).collect(),
            items,
            revision: self.revision,
            partial: page.partial,
        }
    }
}
impl Broker {
    pub(in crate::runtime) async fn provider_children(
        self: &Arc<Self>,
        scope: BindingScope,
        deadline: Instant,
        search: std::ffi::OsString,
        live_metadata: bool,
    ) -> RecordRead<(Observation, Option<Proof>)> {
        let entry = self.codex_children.entry(scope.report_revision())?;
        let permit = entry
            .gate
            .clone()
            .try_acquire_owned()
            .map_err(|_| Failure::Busy)?;
        let (scan, cursor) = {
            let mut state = entry.state.lock().map_err(|_| Failure::Internal)?;
            state.provider.view = None;
            (state.provider.scan.clone(), state.provider.muse_cursor)
        };
        let owner = scope.report_revision();
        let ((scan, page, engine, metadata, permit), scope) = self
            .read_record(scope, deadline, move |sources, ctx, engine, session| {
                let permit = permit;
                if !valid_engine(engine) {
                    return Err(changed());
                }
                let (scan, page) = sources.provider_children(ctx, engine, session, scan)?;
                let metadata = if live_metadata
                    && engine == ReportedEngine::Muse
                    && page.status == "ok"
                    && !page.scanning
                    && page.count.is_some()
                {
                    Some(super::muse_metadata::collect(
                        ctx, sources, session, &page, owner, cursor, &search,
                    )?)
                } else {
                    None
                };
                Ok((scan, page, engine, metadata, permit))
            })
            .await
            .map_err(|error| {
                if let Ok(mut state) = entry.state.lock() {
                    state.provider.scan = Default::default();
                    state.provider.view = None;
                }
                error
            })?;
        scope.check_report()?;
        let mut state = entry.state.lock().map_err(|_| Failure::Internal)?;
        let mut observation = state.provider.adopt(scan, page, engine);
        if let Some(value) = metadata.as_ref() {
            state.provider.muse_cursor = value.next;
            value.apply(&mut observation.agents);
        }
        let token = state.provider.view.as_ref().map(|v| v.token);
        drop(state);
        drop(permit);
        let proof = token.map(|token| Proof {
            entry: Arc::downgrade(&entry),
            token,
            muse_update: metadata.map(|v| Arc::new(std::sync::Mutex::new(Some(v)))),
        });
        Ok(((observation, proof), scope))
    }
    pub(in crate::runtime) async fn provider_selected(
        self: &Arc<Self>,
        scope: BindingScope,
        id: Id,
        previous: Option<Selection>,
        history: Option<Uuid>,
        read: Read,
        deadline: Instant,
    ) -> RecordRead<Selected> {
        let entry = match &previous {
            Some(s) => s.entry.upgrade().ok_or(Failure::Changed)?,
            None => self.codex_children.entry(scope.report_revision())?,
        };
        let permit = entry
            .gate
            .clone()
            .try_acquire_owned()
            .map_err(|_| Failure::Busy)?;
        let (scan, facts) = {
            let mut state = entry.state.lock().map_err(|_| Failure::Internal)?;
            state.provider.view = None;
            (state.provider.scan.clone(), state.provider.facts.clone())
        };
        let history = history.or_else(|| previous.as_ref().and_then(|s| s.history));
        let old = previous.clone();
        let sid = id.clone();
        let ((scan, page, engine, selected, permit), scope) = self
            .read_record(scope, deadline, move |sources, ctx, engine, session| {
                let permit = permit;
                if !valid_engine(engine) {
                    return Err(changed());
                }
                let (scan, page) = sources.provider_children(ctx, engine, session, scan)?;
                if page.status != "ok"
                    || page.scanning
                    || page.namespace.is_none()
                    || page.metadata.is_none()
                {
                    return Ok((scan, page, engine, None, permit));
                }
                let usage = matches!(read, Read::Open { usage: true, .. } | Read::Usage { .. });
                let (child, live) = if let Some(entry_id) = history {
                    let fact = facts
                        .iter()
                        .find(|f| f.entry == entry_id && f.id == sid.as_str())
                        .ok_or_else(changed)?;
                    let terminal = page
                        .terminals
                        .iter()
                        .find(|t| {
                            t.child.id == sid.as_str()
                                && t.child
                                    .proof
                                    .as_ref()
                                    .is_some_and(|p| p.same_terminal(&fact.proof))
                        })
                        .ok_or_else(changed)?;
                    (&terminal.child, false)
                } else if let Some(child) = page.items.iter().find(|c| c.id == sid.as_str()) {
                    (child, true)
                } else if let Some(old) = old.as_ref() {
                    if engine == ReportedEngine::Grok {
                        return Err(changed());
                    }
                    let t = page
                        .terminals
                        .iter()
                        .find(|t| {
                            t.child.id == sid.as_str()
                                && t.child
                                    .proof
                                    .as_ref()
                                    .is_some_and(|p| p.same_birth_binding(&old.proof))
                        })
                        .ok_or_else(changed)?;
                    (&t.child, false)
                } else {
                    return Err(changed());
                };
                if !capable(child, usage)
                    || (engine == ReportedEngine::Copilot && (live || usage))
                    || (engine == ReportedEngine::Grok && live && !usage)
                {
                    return Err(changed());
                }
                let proof = child.proof.as_ref().ok_or_else(changed)?.clone();
                if let Read::Open {
                    usage,
                    birth_witness,
                } = &read
                {
                    if engine == ReportedEngine::Grok && *usage && live && history.is_none() {
                        if birth_witness
                            .as_ref()
                            .is_none_or(|witness| proof.birth_witness().as_ref() != Some(witness))
                        {
                            return Err(changed());
                        }
                    } else if birth_witness.is_some() {
                        return Err(changed());
                    }
                }
                if let Some(old) = old.as_ref() {
                    if old.id != sid
                        || old.history != history
                        || !proof.same_birth_binding(&old.proof)
                        || (old.terminal && (live || !proof.same_terminal(&old.proof)))
                        || (history.is_some() && !proof.same_terminal(&old.proof))
                    {
                        return Err(changed());
                    }
                }
                let payload = match read {
                    Read::Open { .. } => Payload::Open,
                    Read::Transcript { selection, cursor } => {
                        Payload::Transcript(sources.provider_child_transcript(
                            ctx,
                            engine,
                            session,
                            &proof,
                            *selection.as_bytes(),
                            cursor.as_ref(),
                        )?)
                    }
                    Read::Usage { scan } => {
                        let (scan, usage) =
                            sources.provider_child_usage(ctx, engine, session, &proof, scan)?;
                        Payload::Usage(scan, usage)
                    }
                };
                Ok((scan, page, engine, Some((proof, live, payload)), permit))
            })
            .await
            .map_err(|error| {
                if let Ok(mut state) = entry.state.lock() {
                    state.provider.scan = Default::default();
                    state.provider.view = None;
                }
                error
            })?;
        scope.check_report()?;
        let mut state = entry.state.lock().map_err(|_| Failure::Internal)?;
        let observation = state.provider.adopt(scan, page, engine);
        let Some((proof, live, payload)) = selected else {
            return Err(Failure::Busy);
        };
        if observation.status != "ok" {
            return Err(Failure::Changed);
        }
        let token = state.provider.view.as_ref().ok_or(Failure::Changed)?.token;
        drop(state);
        drop(permit);
        let selection = Selection {
            entry: Arc::downgrade(&entry),
            id,
            proof,
            history,
            terminal: !live,
        };
        let proof = Proof {
            entry: Arc::downgrade(&entry),
            token,
            muse_update: None,
        };
        proof.publish(|| ())?;
        Ok((
            Selected {
                selection,
                proof,
                payload,
                live,
            },
            scope,
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sodashitsu_persist::file::{FileType, Identity, Metadata};
    #[test]
    fn changing_sealed_view_revokes_queued_proof_even_when_metadata_is_identical() {
        let entry = Arc::new(Entry {
            state: std::sync::Mutex::new(Default::default()),
            gate: Arc::new(tokio::sync::Semaphore::new(1)),
        });
        let metadata = Metadata {
            identity: Identity {
                device: 1,
                inode: 1,
            },
            file_type: FileType::Regular,
            uid: 1,
            mode: 0o600,
            len: 4,
            links: 1,
            mtime: (0, 0),
            ctime: (0, 0),
        };
        let first = Uuid::new_v4();
        entry.state.lock().unwrap().provider.view = Some(View {
            token: first,
            metadata,
            namespace: "same-parent".into(),
        });
        let proof = Proof {
            entry: Arc::downgrade(&entry),
            token: first,
            muse_update: None,
        };
        assert!(proof.publish(|| ()).is_ok());
        entry.state.lock().unwrap().provider.view = Some(View {
            token: Uuid::new_v4(),
            metadata,
            namespace: "same-parent".into(),
        });
        assert!(proof.publish(|| ()).is_err());
    }
}
