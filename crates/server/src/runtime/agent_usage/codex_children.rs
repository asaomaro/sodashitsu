//! One bounded scan and terminal binding per current report.
use super::{Broker, Failure, RecordRead, Result};
use crate::runtime::panes::BindingScope;
use sodashitsu_agent_usage::{CodexParentPage, CodexParentScan, codex_children::Terminal};
use sodashitsu_protocol::{
    agent_report::{Engine, ReportedEngine},
    codex_children::{Agent, Item},
};
use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
    time::Instant,
};
use tokio::sync::Semaphore;
use uuid::Uuid;

#[derive(Default)]
pub(super) struct State {
    pub(super) view: Option<View>,
    pub(super) scan: CodexParentScan,
    pub(super) namespace: Option<String>,
    pub(super) facts: Vec<(Terminal, Item)>,
    revision: Option<Uuid>,
}
pub(super) struct Entry {
    pub(super) state: Mutex<State>,
    pub(super) gate: Arc<Semaphore>,
}
#[derive(Clone)]
pub(super) struct View {
    pub(super) metadata: sodashitsu_persist::file::Metadata,
    pub(super) namespace: String,
    pub(super) snapshot: Option<sodashitsu_agent_usage::codex_children::Snapshot>,
}
pub(super) struct Cache {
    entries: Mutex<HashMap<Uuid, Arc<Entry>>>,
}
impl Cache {
    pub(super) fn new() -> Self {
        Self {
            entries: Mutex::new(HashMap::new()),
        }
    }
    pub(super) fn entry(&self, key: Uuid) -> Result<Arc<Entry>> {
        let mut entries = self.entries.lock().map_err(|_| Failure::Internal)?;
        if let Some(value) = entries.get(&key) {
            return Ok(value.clone());
        }
        if entries.len() >= 64 {
            let Some(old) = entries
                .iter()
                .find_map(|(id, e)| (Arc::strong_count(e) == 1).then_some(*id))
            else {
                return Err(Failure::Busy);
            };
            entries.remove(&old);
        }
        let entry = Arc::new(Entry {
            state: Mutex::new(State::default()),
            gate: Arc::new(Semaphore::new(1)),
        });
        entries.insert(key, entry.clone());
        Ok(entry)
    }
}

pub(in crate::runtime) struct Observation {
    pub status: &'static str,
    pub agents: Vec<Agent>,
    pub count: Option<usize>,
    pub items: Vec<Item>,
    pub revision: Option<Uuid>,
}
impl Broker {
    pub(in crate::runtime) async fn codex_children(
        self: &Arc<Self>,
        scope: BindingScope,
        deadline: Instant,
    ) -> RecordRead<Observation> {
        let entry = self.codex_children.entry(scope.report_revision())?;
        let permit = entry
            .gate
            .clone()
            .try_acquire_owned()
            .map_err(|_| Failure::Busy)?;
        let scan = entry
            .state
            .lock()
            .map_err(|_| Failure::Internal)?
            .scan
            .clone();
        let origin = scope.reported_origin().ok_or(Failure::NotFound)?;
        let (result, scope) = self
            .read_record(scope, deadline, move |sources, context, engine, session| {
                if engine != ReportedEngine::Core(Engine::Codex) {
                    return Err(sodashitsu_persist::Error::new(
                        sodashitsu_persist::Kind::Unsupported,
                        sodashitsu_persist::Stage::Read,
                    ));
                }
                let directory = origin.directory(deadline).ok_or_else(|| {
                    sodashitsu_persist::Error::new(
                        sodashitsu_persist::Kind::IdentityChanged,
                        sodashitsu_persist::Stage::Read,
                    )
                })?;
                let (scan, page) =
                    sources.codex_children(context, session, directory.path(), scan)?;
                if !directory.matches_path() {
                    return Err(sodashitsu_persist::Error::new(
                        sodashitsu_persist::Kind::IdentityChanged,
                        sodashitsu_persist::Stage::Read,
                    ));
                }
                Ok((scan, page, permit))
            })
            .await?;
        let (scan, page, _permit) = result;
        scope.check_report()?;
        let mut state = entry.state.lock().map_err(|_| Failure::Internal)?;
        let observation = state.adopt(scan, page);
        Ok((observation, scope))
    }
}

impl State {
    pub(super) fn adopt(&mut self, scan: CodexParentScan, page: CodexParentPage) -> Observation {
        self.scan = scan;
        self.view = match (&page.metadata, &page.namespace, &page.snapshot) {
            (Some(metadata), Some(namespace), snapshot) if page.status == "ok" => Some(View {
                metadata: *metadata,
                namespace: namespace.clone(),
                snapshot: snapshot.clone(),
            }),
            _ => None,
        };
        if page.status != "ok" {
            // No prior snapshot is authoritative while a new scan is incomplete.
            return Observation {
                status: page.status,
                agents: Vec::new(),
                count: None,
                items: Vec::new(),
                revision: None,
            };
        }
        if self.namespace != page.namespace {
            self.facts.clear();
            self.revision = None;
            self.namespace = page.namespace;
        }
        let mut facts = Vec::new();
        for terminal in page.terminals.into_iter().rev().take(256) {
            let item = self
                .facts
                .iter()
                .find(|(old, _)| *old == terminal)
                .map(|(_, item)| item.clone())
                .unwrap_or_else(|| Item {
                    entry_id: Uuid::new_v4(),
                    agent_id: terminal.id.clone(),
                    terminal_status: terminal.terminal_status,
                    started_at_ms: u64::try_from(terminal.started_at_ms).ok(),
                    ended_at_ms: u64::try_from(terminal.ended_at_ms).ok(),
                    description: terminal.description.clone(),
                    agent_type: terminal.kind.clone(),
                });
            facts.push((terminal, item));
        }
        if self.revision.is_none() || self.facts != facts {
            self.revision = Some(Uuid::new_v4());
        }
        self.facts = facts;
        let items = self.facts.iter().map(|(_, item)| item.clone()).collect();
        let (count, agents) = match page.snapshot {
            Some(snapshot) => (
                Some(snapshot.count),
                snapshot
                    .items
                    .into_iter()
                    .map(|child| Agent {
                        agent_id: child.id,
                        started_at_ms: u64::try_from(child.started_at_ms).ok(),
                        agent_type: child.kind,
                        description: child.description,
                        state: "unknown",
                    })
                    .collect(),
            ),
            None => (None, Vec::new()),
        };
        Observation {
            status: "ok",
            agents,
            count,
            items,
            revision: self.revision,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use sodashitsu_agent_usage::Sources;
    use sodashitsu_persist::operation::{OperationPool, Outcome};
    use sodashitsu_protocol::agent_report::SessionId;
    use std::{fs, io::Write, os::unix::fs::DirBuilderExt, time::Duration};

    const PARENT: &str = "11111111-1111-4111-8111-111111111111";
    const CHILD: &str = "22222222-2222-4222-8222-222222222222";
    fn event(id: &str, kind: &str) -> String {
        format!(
            "{}\n",
            json!({"type":"event_msg","timestamp":"2026-01-01T00:00:01Z","payload":{"type":"item_completed","thread_id":PARENT,"item":{"type":"SubAgentActivity","id":id,"agent_thread_id":CHILD,"kind":kind}}})
        )
    }
    struct Temp(std::path::PathBuf);
    impl Drop for Temp {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[tokio::test]
    async fn real_rollout_keeps_and_retires_terminal_bindings() {
        let home =
            Temp(std::env::temp_dir().join(format!("soda-codex-children-{}", Uuid::new_v4())));
        fs::DirBuilder::new().mode(0o700).create(&home.0).unwrap();
        let dir = home.0.join(".codex/sessions/2026/01/01");
        fs::create_dir_all(&dir).unwrap();
        let cwd = home.0.join("project");
        fs::create_dir(&cwd).unwrap();
        let path = dir.join(format!("rollout-2026-01-01T00-00-00-{PARENT}.jsonl"));
        let header = format!(
            "{}\n",
            json!({"type":"session_meta","payload":{"id":PARENT,"cwd":cwd}})
        );
        fs::write(
            &path,
            format!(
                "{}{}{}",
                header,
                event("start", "started"),
                event("end", "completed")
            ),
        )
        .unwrap();
        let sources = Sources::new(Some(home.0.clone()), None, None);
        let operation = OperationPool::new()
            .start(Duration::from_secs(5), move |ctx| {
                let session = SessionId::parse(PARENT).unwrap();
                let mut state = State::default();
                let (scan, page) =
                    sources.codex_children(ctx, &session, &cwd, state.scan.clone())?;
                let first = state.adopt(scan, page);
                assert_eq!(first.status, "ok");
                assert_eq!(first.items.len(), 1);
                let entry = first.items[0].entry_id;
                let revision = first.revision.unwrap();
                let mut file = fs::OpenOptions::new().append(true).open(&path).unwrap();
                file.write_all(b"{\"type\":\"response_item\"").unwrap();
                drop(file);
                let (scan, page) =
                    sources.codex_children(ctx, &session, &cwd, state.scan.clone())?;
                let partial = state.adopt(scan, page);
                assert_eq!(partial.status, "pending");
                assert!(partial.items.is_empty());
                assert_eq!(partial.count, None);
                let mut file = fs::OpenOptions::new().append(true).open(&path).unwrap();
                file.write_all(b"}\n").unwrap();
                drop(file);
                let (scan, page) =
                    sources.codex_children(ctx, &session, &cwd, state.scan.clone())?;
                let appended = state.adopt(scan, page);
                assert_eq!(appended.items[0].entry_id, entry);
                assert_eq!(appended.revision, Some(revision));
                let mut file = fs::OpenOptions::new().append(true).open(&path).unwrap();
                file.write_all(event("follow", "interacted").as_bytes())
                    .unwrap();
                drop(file);
                let (scan, page) =
                    sources.codex_children(ctx, &session, &cwd, state.scan.clone())?;
                let follow = state.adopt(scan, page);
                assert!(follow.items.is_empty());
                assert_ne!(follow.revision, Some(revision));
                let mut file = fs::OpenOptions::new().append(true).open(&path).unwrap();
                file.write_all(event("end2", "completed").as_bytes())
                    .unwrap();
                drop(file);
                let (scan, page) =
                    sources.codex_children(ctx, &session, &cwd, state.scan.clone())?;
                let again = state.adopt(scan, page);
                assert_eq!(again.items.len(), 1);
                assert_ne!(again.items[0].entry_id, entry);
                fs::rename(&path, path.with_extension("old")).unwrap();
                fs::write(
                    &path,
                    format!(
                        "{}{}{}",
                        header,
                        event("start", "started"),
                        event("end", "completed")
                    ),
                )
                .unwrap();
                let (scan, page) =
                    sources.codex_children(ctx, &session, &cwd, state.scan.clone())?;
                let replaced = state.adopt(scan, page);
                assert_eq!(replaced.items.len(), 1);
                assert_ne!(replaced.items[0].entry_id, entry);
                Ok(())
            })
            .unwrap();
        match operation.wait().await {
            Outcome::Finished(Ok(())) => {}
            other => panic!("fixture failed: {other:?}"),
        }
    }

    #[test]
    fn separate_report_revisions_never_share_a_cache_owner() {
        let cache = Cache::new();
        let one = Uuid::new_v4();
        let two = Uuid::new_v4();
        let a = cache.entry(one).unwrap();
        let b = cache.entry(two).unwrap();
        assert!(!Arc::ptr_eq(&a, &b));
        assert!(Arc::ptr_eq(&a, &cache.entry(one).unwrap()));
        let _permit = a.gate.clone().try_acquire_owned().unwrap();
        assert!(a.gate.clone().try_acquire_owned().is_err());
        assert!(b.gate.clone().try_acquire_owned().is_ok());
    }
}
