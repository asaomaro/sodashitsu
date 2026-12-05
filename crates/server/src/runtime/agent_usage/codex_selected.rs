//! Synchronous proof over the last accepted sealed Codex scan.
use super::{Failure, Result, codex_children::Entry};
use sodashitsu_persist::file::Metadata;
use sodashitsu_protocol::subagent_report::Id;
use std::sync::Weak;
use uuid::Uuid;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::runtime) enum Relation {
    Active { birth: Option<u64>, stopped: bool },
    History { entry: Uuid },
}
#[derive(Clone)]
pub(in crate::runtime) struct Selection {
    pub(super) entry: Weak<Entry>,
    pub namespace: String,
    pub id: Id,
    pub relation: Relation,
}
#[derive(Clone)]
pub(in crate::runtime) struct Proof {
    pub(super) selection: Selection,
    pub(super) metadata: Metadata,
}
impl Proof {
    /// Retain the same parent owner used by listing and selection scans.
    /// Failure never waits and never consumes a one-use control lease.
    pub(in crate::runtime) fn hold_parent(&self) -> Result<tokio::sync::OwnedSemaphorePermit> {
        let entry = self.selection.entry.upgrade().ok_or(Failure::Changed)?;
        entry
            .gate
            .clone()
            .try_acquire_owned()
            .map_err(|_| Failure::Busy)
    }

    /// Called only inside the existing report/connection publication guard.
    /// No filesystem access or await occurs under this lock.
    pub(in crate::runtime) fn publish<T>(&self, effect: impl FnOnce() -> T) -> Result<T> {
        let entry = self.selection.entry.upgrade().ok_or(Failure::Changed)?;
        let state = entry.state.lock().map_err(|_| Failure::Internal)?;
        let view = state.view.as_ref().ok_or(Failure::Changed)?;
        if view.metadata != self.metadata || view.namespace != self.selection.namespace {
            return Err(Failure::Changed);
        }
        match self.selection.relation {
            Relation::Active { birth, stopped } => {
                let snapshot = view.snapshot.as_ref().ok_or(Failure::Changed)?;
                let found = snapshot
                    .items
                    .iter()
                    .find(|child| child.id == self.selection.id.as_str());
                if stopped {
                    if found.is_some()
                        || snapshot.count != snapshot.items.len()
                        || !state.facts.iter().any(|(terminal, _)| {
                            terminal.id == self.selection.id.as_str()
                                && u64::try_from(terminal.started_at_ms).ok() == birth
                        })
                    {
                        return Err(Failure::Changed);
                    }
                } else if !found
                    .is_some_and(|child| u64::try_from(child.started_at_ms).ok() == birth)
                {
                    return Err(Failure::Changed);
                }
            }
            Relation::History { entry } => {
                if !state.facts.iter().any(|(_, item)| {
                    item.entry_id == entry && item.agent_id == self.selection.id.as_str()
                }) {
                    return Err(Failure::Changed);
                }
            }
        }
        Ok(effect())
    }
}

use super::{Broker, RecordRead};
use crate::runtime::panes::BindingScope;
use sodashitsu_agent_usage::CodexChildUsageScan;
use sodashitsu_protocol::{agent_conversation::Cursor, child_transcript::Page, child_usage::Usage};
use std::{sync::Arc, time::Instant};

pub(in crate::runtime) enum Read {
    Open,
    Transcript {
        selection_id: Uuid,
        cursor: Option<Cursor>,
    },
    Usage {
        scan: CodexChildUsageScan,
    },
}
pub(in crate::runtime) enum Payload {
    Open,
    Transcript(Page, sodashitsu_protocol::child_transcript::ObservedState),
    Usage(CodexChildUsageScan, Option<Usage>),
}
enum Work {
    Pending(
        sodashitsu_agent_usage::CodexParentScan,
        sodashitsu_agent_usage::CodexParentPage,
        tokio::sync::OwnedSemaphorePermit,
    ),
    Ready(
        sodashitsu_agent_usage::CodexParentScan,
        sodashitsu_agent_usage::CodexParentPage,
        String,
        Metadata,
        Relation,
        bool,
        Payload,
        tokio::sync::OwnedSemaphorePermit,
    ),
}
pub(in crate::runtime) struct SelectedRead {
    pub selection: Selection,
    pub proof: Proof,
    pub payload: Payload,
    pub live: bool,
}
impl Broker {
    /// Scan and read within the same physical owner. The entry is never
    /// reacquired by key for an existing selection.
    pub(in crate::runtime) async fn codex_selected(
        self: &Arc<Self>,
        scope: BindingScope,
        id: Id,
        previous: Option<Selection>,
        history: Option<Uuid>,
        allow_stopped: bool,
        read: Read,
        deadline: Instant,
    ) -> RecordRead<SelectedRead> {
        if sodashitsu_protocol::pane_invocation::parse_id(id.as_str()).is_none() {
            return Err(Failure::Invalid);
        }
        let entry = match &previous {
            Some(selection) => selection.entry.upgrade().ok_or(Failure::Changed)?,
            None => self.codex_children.entry(scope.report_revision())?,
        };
        let permit = entry
            .gate
            .clone()
            .try_acquire_owned()
            .map_err(|_| Failure::Busy)?;
        let (scan, facts) = {
            let mut state = entry.state.lock().map_err(|_| Failure::Internal)?;
            state.view = None;
            (state.scan.clone(), state.facts.clone())
        };
        let origin = scope.reported_origin().ok_or(Failure::NotFound)?;
        let selected_id = id.clone();
        let old = previous.clone();
        let (result, scope) = self
            .read_record(scope, deadline, move |sources, ctx, engine, session| {
                use sodashitsu_persist::{Error, Kind, Stage};
                let changed = || Error::new(Kind::ConditionChanged, Stage::Read);
                if engine
                    != sodashitsu_protocol::agent_report::ReportedEngine::Core(
                        sodashitsu_protocol::agent_report::Engine::Codex,
                    )
                {
                    return Err(changed());
                }
                let directory = origin.directory(deadline).ok_or_else(changed)?;
                let (scan, page) = sources.codex_children(ctx, session, directory.path(), scan)?;
                if page.status != "ok" {
                    return Ok(Work::Pending(scan, page, permit));
                }
                let namespace = page.namespace.as_ref().ok_or_else(changed)?.clone();
                let metadata = page.metadata.ok_or_else(changed)?;
                if old
                    .as_ref()
                    .is_some_and(|old| old.namespace != namespace || old.id != selected_id)
                {
                    return Err(changed());
                }
                let (relation, live) = if let Some(entry_id) = history {
                    let (terminal, _item) = facts
                        .iter()
                        .find(|(_, item)| {
                            item.entry_id == entry_id && item.agent_id == selected_id.as_str()
                        })
                        .ok_or_else(changed)?;
                    if !page.terminals.contains(terminal)
                        || old
                            .as_ref()
                            .is_some_and(|s| s.relation != (Relation::History { entry: entry_id }))
                    {
                        return Err(changed());
                    }
                    (Relation::History { entry: entry_id }, false)
                } else {
                    let snapshot = page.snapshot.as_ref().ok_or_else(changed)?;
                    let member = snapshot
                        .items
                        .iter()
                        .find(|child| child.id == selected_id.as_str());
                    let prior_birth = match old.as_ref().map(|s| &s.relation) {
                        Some(Relation::Active { birth, .. }) => Some(*birth),
                        Some(_) => return Err(changed()),
                        None => None,
                    };
                    let birth = match member {
                        Some(child) => {
                            let current = u64::try_from(child.started_at_ms).ok();
                            if prior_birth.is_some_and(|old| old != current) {
                                return Err(changed());
                            }
                            current
                        }
                        None if allow_stopped && snapshot.count == snapshot.items.len() => {
                            let birth = prior_birth.ok_or_else(changed)?;
                            if !page.terminals.iter().any(|terminal| {
                                terminal.id == selected_id.as_str()
                                    && u64::try_from(terminal.started_at_ms).ok() == birth
                            }) {
                                return Err(changed());
                            }
                            birth
                        }
                        None => return Err(changed()),
                    };
                    (
                        Relation::Active {
                            birth,
                            stopped: member.is_none(),
                        },
                        member.is_some(),
                    )
                };
                let payload = match read {
                    Read::Open => Payload::Open,
                    Read::Transcript {
                        selection_id,
                        cursor,
                    } => {
                        let page = sources.codex_child_transcript(
                            ctx,
                            session,
                            &selected_id,
                            *selection_id.as_bytes(),
                            cursor.as_ref(),
                        )?;
                        let state = if live {
                            sources
                                .codex_home()
                                .map(|home| {
                                    crate::runtime::agent_summary::catalog::codex::child_status(
                                        ctx,
                                        home,
                                        session.as_str(),
                                        &[selected_id.as_str().to_owned()],
                                    )
                                })
                                .and_then(|states| states.first().copied())
                                .unwrap_or("unknown")
                        } else {
                            "unknown"
                        };
                        let state = match state {
                            "working" => {
                                sodashitsu_protocol::child_transcript::ObservedState::Working
                            }
                            "idle" => sodashitsu_protocol::child_transcript::ObservedState::Idle,
                            _ => sodashitsu_protocol::child_transcript::ObservedState::Unknown,
                        };
                        Payload::Transcript(page, state)
                    }
                    Read::Usage { scan } => {
                        let birth = match relation {
                            Relation::Active { birth, .. } => birth,
                            Relation::History { entry } => facts
                                .iter()
                                .find(|(_, item)| item.entry_id == entry)
                                .and_then(|(_, item)| item.started_at_ms),
                        }
                        .ok_or_else(changed)?;
                        let (scan, usage) =
                            sources.codex_child_usage(ctx, session, &selected_id, birth, scan)?;
                        if !live && matches!(relation, Relation::Active { .. }) && scan.replaced() {
                            return Err(changed());
                        }
                        Payload::Usage(scan, usage)
                    }
                };
                if !directory.matches_path()
                    || !sources.verify_codex_parent(ctx, session, directory.path(), metadata)?
                {
                    return Err(changed());
                }
                Ok(Work::Ready(
                    scan, page, namespace, metadata, relation, live, payload, permit,
                ))
            })
            .await?;
        scope.check_report()?;
        let (scan, page, namespace, metadata, relation, live, payload, _permit) = match result {
            Work::Pending(scan, page, _permit) => {
                entry
                    .state
                    .lock()
                    .map_err(|_| Failure::Internal)?
                    .adopt(scan, page);
                return Err(Failure::Busy);
            }
            Work::Ready(scan, page, namespace, metadata, relation, live, payload, permit) => (
                scan, page, namespace, metadata, relation, live, payload, permit,
            ),
        };
        {
            let mut state = entry.state.lock().map_err(|_| Failure::Internal)?;
            state.adopt(scan, page);
        }
        let selection = Selection {
            entry: Arc::downgrade(&entry),
            namespace,
            id,
            relation,
        };
        let proof = Proof {
            selection: selection.clone(),
            metadata,
        };
        proof.publish(|| ())?;
        Ok((
            SelectedRead {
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
    use super::super::codex_children::{Entry, State, View};
    use super::*;
    use sodashitsu_agent_usage::codex_children::{Child, Snapshot, Terminal};
    use sodashitsu_persist::file::{FileType, Identity};
    use sodashitsu_protocol::codex_children::Item;
    use std::sync::Mutex;
    use tokio::sync::Semaphore;

    fn metadata(n: u64) -> Metadata {
        Metadata {
            identity: Identity {
                device: 1,
                inode: 1,
            },
            file_type: FileType::Regular,
            uid: 1,
            mode: 0o600,
            len: n,
            links: 1,
            mtime: (0, 0),
            ctime: (0, 0),
        }
    }
    fn fixture() -> (Arc<Entry>, Selection) {
        let id = Id::parse("22222222-2222-4222-8222-222222222222").unwrap();
        let child = Child {
            id: id.as_str().to_owned(),
            started_at_ms: 10,
            depth: 1,
            description: None,
            kind: None,
            reasoning_effort: None,
            reasoning_effort_basis: None,
            state: Some("unknown"),
        };
        let mut state = State::default();
        state.view = Some(View {
            metadata: metadata(1),
            namespace: "parent".into(),
            snapshot: Some(Snapshot {
                count: 1,
                count_basis: None,
                items: vec![child],
            }),
        });
        let entry = Arc::new(Entry {
            state: Mutex::new(state),
            gate: Arc::new(Semaphore::new(1)),
        });
        let selection = Selection {
            entry: Arc::downgrade(&entry),
            namespace: "parent".into(),
            id,
            relation: Relation::Active {
                birth: Some(10),
                stopped: false,
            },
        };
        (entry, selection)
    }
    #[test]
    fn queued_proof_rejects_pending_new_revision_and_changed_birth() {
        let (entry, selection) = fixture();
        let proof = Proof {
            selection,
            metadata: metadata(1),
        };
        assert_eq!(proof.publish(|| 7).unwrap(), 7);
        entry.state.lock().unwrap().view = None;
        assert!(proof.publish(|| ()).is_err());
        let (other, selection) = fixture();
        let proof = Proof {
            selection,
            metadata: metadata(1),
        };
        other.state.lock().unwrap().view.as_mut().unwrap().metadata = metadata(2);
        assert!(proof.publish(|| ()).is_err());
        other.state.lock().unwrap().view.as_mut().unwrap().metadata = metadata(1);
        other
            .state
            .lock()
            .unwrap()
            .view
            .as_mut()
            .unwrap()
            .snapshot
            .as_mut()
            .unwrap()
            .items[0]
            .started_at_ms = 11;
        assert!(proof.publish(|| ()).is_err());
    }
    #[test]
    fn history_proof_requires_exact_entry_and_stop_proof_requires_absence() {
        let (entry, mut selection) = fixture();
        let item_id = Uuid::new_v4();
        let item = Item {
            entry_id: item_id,
            agent_id: selection.id.as_str().into(),
            terminal_status: "completed",
            started_at_ms: Some(10),
            ended_at_ms: Some(20),
            description: None,
            agent_type: None,
        };
        let terminal = Terminal {
            id: selection.id.as_str().into(),
            started_at_ms: 10,
            ended_at_ms: 20,
            event_id: "end".into(),
            terminal_status: "completed",
            description: None,
            kind: None,
        };
        entry.state.lock().unwrap().facts.push((terminal, item));
        selection.relation = Relation::History { entry: item_id };
        let proof = Proof {
            selection: selection.clone(),
            metadata: metadata(1),
        };
        assert!(proof.publish(|| ()).is_ok());
        let saved = entry.state.lock().unwrap().facts.pop().unwrap();
        assert!(proof.publish(|| ()).is_err());
        entry.state.lock().unwrap().facts.push(saved);
        selection.relation = Relation::Active {
            birth: Some(10),
            stopped: true,
        };
        let proof = Proof {
            selection,
            metadata: metadata(1),
        };
        assert!(proof.publish(|| ()).is_err());
        let mut state = entry.state.lock().unwrap();
        let snapshot = state.view.as_mut().unwrap().snapshot.as_mut().unwrap();
        snapshot.items.clear();
        snapshot.count = 0;
        drop(state);
        assert!(proof.publish(|| ()).is_ok());
        entry.state.lock().unwrap().facts[0].0.started_at_ms = 11;
        assert!(proof.publish(|| ()).is_err());
    }
}
