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
    pub(super) provider: super::provider_children::State,
    pub(super) cursor: super::cursor_children::State,
    pub(super) view: Option<View>,
    pub(super) scan: CodexParentScan,
    pub(super) namespace: Option<String>,
    pub(super) facts: Vec<(Terminal, Item)>,
    revision: Option<Uuid>,
    turn_cursor: usize,
}
#[derive(Clone)]
struct Turn {
    birth: u64,
    scan: Arc<sodashitsu_agent_usage::CodexChildTurnScan>,
    observation: Option<sodashitsu_agent_usage::CodexChildTurnObservation>,
    touch: Instant,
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
#[derive(Clone, Hash, PartialEq, Eq)]
struct TurnKey {
    owner: Uuid,
    namespace: String,
    child: String,
    birth: u64,
}
#[derive(Default)]
struct CacheData {
    entries: HashMap<Uuid, Arc<Entry>>,
    turns: HashMap<TurnKey, Turn>,
}
#[derive(Clone, Default)]
pub(super) struct Cache {
    inner: Arc<Mutex<CacheData>>,
}
impl Cache {
    pub(super) fn new() -> Self {
        Self::default()
    }
    pub(super) fn entry(&self, key: Uuid) -> Result<Arc<Entry>> {
        let mut cache = self.inner.lock().map_err(|_| Failure::Internal)?;
        if let Some(value) = cache.entries.get(&key) {
            return Ok(value.clone());
        }
        let mut retired = Vec::new();
        let mut retired_entry = None;
        if cache.entries.len() >= 64 {
            let Some(old) = cache.entries.iter().find_map(|(id, e)| {
                (Arc::strong_count(e) == 1 && e.gate.available_permits() != 0).then_some(*id)
            }) else {
                return Err(Failure::Busy);
            };
            retired_entry = cache.entries.remove(&old);
            let keys: Vec<_> = cache
                .turns
                .keys()
                .filter(|key| key.owner == old)
                .cloned()
                .collect();
            for key in keys {
                if let Some(turn) = cache.turns.remove(&key) {
                    retired.push(turn);
                }
            }
        }
        let entry = Arc::new(Entry {
            state: Mutex::new(State::default()),
            gate: Arc::new(Semaphore::new(1)),
        });
        cache.entries.insert(key, entry.clone());
        drop(cache);
        drop(retired);
        drop(retired_entry);
        Ok(entry)
    }
    /// Called only by this owner's gate holder after a complete parent page.
    fn snapshot(
        &self,
        owner: Uuid,
        namespace: &str,
        children: &[(String, Option<u64>)],
    ) -> Result<HashMap<String, Turn>> {
        let mut cache = self.inner.lock().map_err(|_| Failure::Internal)?;
        let keys: Vec<_> = cache
            .turns
            .keys()
            .filter(|key| {
                key.owner == owner
                    && (key.namespace != namespace
                        || !children
                            .iter()
                            .any(|(id, birth)| id == &key.child && *birth == Some(key.birth)))
            })
            .cloned()
            .collect();
        let mut retired = Vec::new();
        for key in keys {
            if let Some(value) = cache.turns.remove(&key) {
                retired.push(value);
            }
        }
        let result = cache
            .turns
            .iter()
            .filter(|(key, _)| key.owner == owner && key.namespace == namespace)
            .map(|(key, value)| (key.child.clone(), value.clone()))
            .collect();
        drop(cache);
        drop(retired);
        Ok(result)
    }
    fn reserve(
        &self,
        owner: Uuid,
        namespace: &str,
        child: &str,
        birth: u64,
    ) -> Result<Option<Turn>> {
        let key = TurnKey {
            owner,
            namespace: namespace.to_owned(),
            child: child.to_owned(),
            birth,
        };
        let mut cache = self.inner.lock().map_err(|_| Failure::Internal)?;
        if let Some(turn) = cache.turns.get_mut(&key) {
            turn.touch = Instant::now();
            return Ok(Some(turn.clone()));
        }
        let mut retired = None;
        if cache.turns.len() >= 64 {
            let oldest = cache
                .turns
                .iter()
                .filter(|(key, turn)| {
                    !turn.scan.needs_progress()
                        && (key.owner == owner
                            || cache
                                .entries
                                .get(&key.owner)
                                .is_none_or(|entry| entry.gate.available_permits() != 0))
                })
                .min_by_key(|(_, turn)| turn.touch)
                .map(|(key, _)| key.clone());
            let Some(oldest) = oldest else {
                return Ok(None);
            };
            retired = cache.turns.remove(&oldest);
        }
        let turn = Turn {
            birth,
            scan: Arc::new(Default::default()),
            observation: None,
            touch: Instant::now(),
        };
        cache.turns.insert(key, turn.clone());
        drop(cache);
        drop(retired);
        Ok(Some(turn))
    }
    fn publish(&self, owner: Uuid, namespace: &str, turns: &HashMap<String, Turn>) -> Result<()> {
        let mut cache = self.inner.lock().map_err(|_| Failure::Internal)?;
        let mut retired = Vec::new();
        for (id, turn) in turns {
            let key = TurnKey {
                owner,
                namespace: namespace.to_owned(),
                child: id.clone(),
                birth: turn.birth,
            };
            if let Some(current) = cache.turns.get_mut(&key) {
                retired.push(std::mem::replace(current, turn.clone()));
            }
        }
        drop(cache);
        drop(retired);
        Ok(())
    }
}

fn turn_indices(
    count: usize,
    cursor: usize,
    mut eligible: impl FnMut(usize) -> bool,
) -> (Vec<usize>, usize) {
    if count == 0 {
        return (Vec::new(), 0);
    }
    let mut indices = Vec::new();
    let mut next = cursor % count;
    for n in 0..count {
        let index = (cursor + n) % count;
        if eligible(index) {
            indices.push(index);
            next = (index + 1) % count;
        }
        if indices.len() == 4 {
            break;
        }
    }
    (indices, next)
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
        let (scan, mut turn_cursor) = {
            let mut state = entry.state.lock().map_err(|_| Failure::Internal)?;
            state.view = None;
            (state.scan.clone(), state.turn_cursor)
        };
        let cache = self.codex_children.clone();
        let owner = scope.report_revision();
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
                let mut states = Vec::new();
                let mut turns = HashMap::new();
                if page.status == "ok" {
                    if let (Some(snapshot), Some(metadata)) = (&page.snapshot, page.metadata) {
                        let children: Vec<_> = snapshot
                            .items
                            .iter()
                            .filter_map(|child| {
                                let id = sodashitsu_protocol::pane_invocation::parse_id(&child.id)?;
                                if id.to_string() != child.id || child.id == session.as_str() {
                                    return None;
                                }
                                Some((child.id.clone(), u64::try_from(child.started_at_ms).ok()))
                            })
                            .collect();
                        let namespace = page.namespace.as_deref().ok_or_else(|| {
                            sodashitsu_persist::Error::new(
                                sodashitsu_persist::Kind::IdentityChanged,
                                sodashitsu_persist::Stage::Read,
                            )
                        })?;
                        turns = cache.snapshot(owner, namespace, &children).map_err(|_| {
                            sodashitsu_persist::Error::new(
                                sodashitsu_persist::Kind::IdentityChanged,
                                sodashitsu_persist::Stage::Read,
                            )
                        })?;
                        if let Some(home) = sources.codex_home() {
                            states = crate::runtime::agent_summary::catalog::codex::child_status(
                                context,
                                home,
                                session.as_str(),
                                &children
                                    .iter()
                                    .map(|(id, _)| id.clone())
                                    .collect::<Vec<_>>(),
                            );
                        }
                        if !children.is_empty() {
                            // Probe all retained observations before choosing up to four
                            // incomplete or absent candidates for physical work.
                            for (id, _) in &children {
                                if let Some(turn) = turns.get_mut(id)
                                    && turn.observation.is_some()
                                    && !matches!(
                                        sources.probe_codex_child_turn(context, &turn.scan),
                                        Ok(true)
                                    )
                                {
                                    turn.observation = None;
                                }
                            }
                            let (indices, next) =
                                turn_indices(children.len(), turn_cursor, |index| {
                                    let (id, birth) = &children[index];
                                    birth.is_some()
                                        && turns.get(id).is_none_or(|turn| {
                                            turn.observation.is_none() || turn.scan.needs_progress()
                                        })
                                });
                            for index in indices {
                                let (id, birth) = &children[index];
                                let Some(birth) = birth else {
                                    continue;
                                };
                                let Some(valid_id) =
                                    sodashitsu_protocol::subagent_report::Id::parse(id)
                                else {
                                    continue;
                                };
                                let Some(mut turn) =
                                    cache.reserve(owner, namespace, id, *birth).map_err(|_| {
                                        sodashitsu_persist::Error::new(
                                            sodashitsu_persist::Kind::IdentityChanged,
                                            sodashitsu_persist::Stage::Read,
                                        )
                                    })?
                                else {
                                    continue;
                                };
                                // Retain the freshly probed observation state, if present.
                                if let Some(probed) = turns.get(id) {
                                    turn.observation = probed.observation.clone();
                                }
                                match sources.codex_child_turn(
                                    context,
                                    session,
                                    &valid_id,
                                    *birth,
                                    (*turn.scan).clone(),
                                ) {
                                    Ok((scan, observation)) => {
                                        turn.scan = Arc::new(scan);
                                        turn.observation =
                                            observation.has_transcript.then_some(observation);
                                    }
                                    Err(_) => {
                                        turn.scan = Arc::new(Default::default());
                                        turn.observation = None;
                                    }
                                }
                                turn.touch = Instant::now();
                                turns.insert(id.clone(), turn);
                            }
                            turn_cursor = next;
                        }
                        if !directory.matches_path()
                            || !sources.verify_codex_parent(
                                context,
                                session,
                                directory.path(),
                                metadata,
                            )?
                        {
                            return Err(sodashitsu_persist::Error::new(
                                sodashitsu_persist::Kind::IdentityChanged,
                                sodashitsu_persist::Stage::Read,
                            ));
                        }
                        cache.publish(owner, namespace, &turns).map_err(|_| {
                            sodashitsu_persist::Error::new(
                                sodashitsu_persist::Kind::IdentityChanged,
                                sodashitsu_persist::Stage::Read,
                            )
                        })?;
                        if states.len() != children.len() {
                            states = vec!["unknown"; children.len()];
                        }
                        let states = children
                            .into_iter()
                            .map(|(id, _)| id)
                            .zip(states)
                            .collect::<HashMap<_, _>>();
                        return Ok((scan, page, permit, turns, turn_cursor, states));
                    }
                    turn_cursor = 0;
                }
                if !directory.matches_path() {
                    return Err(sodashitsu_persist::Error::new(
                        sodashitsu_persist::Kind::IdentityChanged,
                        sodashitsu_persist::Stage::Read,
                    ));
                }
                Ok((scan, page, permit, turns, turn_cursor, HashMap::new()))
            })
            .await
            .map_err(|error| {
                if let Ok(mut state) = entry.state.lock() {
                    state.scan = Default::default();
                    state.view = None;
                }
                error
            })?;
        let (scan, page, _permit, turns, turn_cursor, states) = result;
        scope.check_report()?;
        let mut state = entry.state.lock().map_err(|_| Failure::Internal)?;
        let mut observation = state.adopt(scan, page);
        state.turn_cursor = turn_cursor;
        for agent in &mut observation.agents {
            agent.state = states.get(&agent.agent_id).copied().unwrap_or("unknown");
            if let Some(turn) = turns
                .get(&agent.agent_id)
                .and_then(|turn| turn.observation.as_ref())
            {
                agent.model = turn.model.clone();
                agent.model_basis = agent.model.as_ref().map(|_| "turn");
                agent.reasoning_effort = turn.reasoning_effort.clone();
                agent.reasoning_effort_basis = agent.reasoning_effort.as_ref().map(|_| "turn");
            }
        }
        drop(state);
        self.codex_control
            .observe(scope.report_revision(), &observation);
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
                        birth_witness: None,
                        started_at_ms: u64::try_from(child.started_at_ms).ok(),
                        agent_type: child.kind,
                        description: child.description,
                        state: "unknown",
                        model: None,
                        model_basis: None,
                        reasoning_effort: None,
                        reasoning_effort_basis: None,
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

    #[test]
    fn turn_scan_is_bounded_and_fair_for_all_visible_children() {
        assert_eq!(turn_indices(0, 0, |_| true), (vec![], 0));
        let (first, next) = turn_indices(9, 0, |_| true);
        assert_eq!(first, vec![0, 1, 2, 3]);
        let (second, next) = turn_indices(9, next, |_| true);
        assert_eq!(second, vec![4, 5, 6, 7]);
        assert_eq!(turn_indices(9, next, |_| true), (vec![8, 0, 1, 2], 3));
    }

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

    #[tokio::test]
    async fn global_turn_budget_protects_pending_and_active_then_evicts_oldest() {
        let home = Temp(std::env::temp_dir().join(format!("soda-codex-budget-{}", Uuid::new_v4())));
        fs::DirBuilder::new().mode(0o700).create(&home.0).unwrap();
        let dir = home.0.join(".codex/sessions/2026/01/01");
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join(format!("rollout-2026-01-01T00-00-00-{CHILD}.jsonl"));
        let header = json!({"type":"session_meta","payload":{"id":CHILD,"source":{"subagent":{"thread_spawn":{"parent_thread_id":PARENT}}}}});
        let mut file = fs::File::create(path).unwrap();
        writeln!(file, "{header}").unwrap();
        file.write_all(b"{\"type\":\"response_item\",\"payload\":{\"text\":\"")
            .unwrap();
        file.write_all(&vec![b'x'; 6 * 1024 * 1024]).unwrap();
        writeln!(file, "\"}}").unwrap();
        drop(file);
        let sources = Sources::new(Some(home.0.clone()), None, None);
        let operation = OperationPool::new()
            .start(Duration::from_secs(5), move |ctx| {
                let parent = SessionId::parse(PARENT).unwrap();
                let id = sodashitsu_protocol::subagent_report::Id::parse(CHILD).unwrap();
                let (pending, _) =
                    sources.codex_child_turn(ctx, &parent, &id, 0, Default::default())?;
                assert!(pending.needs_progress());
                let cache = Cache::new();
                let a = Uuid::new_v4();
                let b = Uuid::new_v4();
                let ea = cache.entry(a).unwrap();
                let _eb = cache.entry(b).unwrap();
                for n in 0..64 {
                    let owner = if n < 32 { a } else { b };
                    cache
                        .reserve(owner, "ns", &format!("child-{n}"), 1)
                        .unwrap()
                        .unwrap();
                }
                {
                    let mut data = cache.inner.lock().unwrap();
                    for turn in data.turns.values_mut() {
                        turn.scan = Arc::new(pending.clone());
                    }
                    assert_eq!(data.turns.len(), 64);
                }
                // 128 eligible children across two parents cannot force out pending work.
                for n in 64..128 {
                    assert!(
                        cache
                            .reserve(b, "ns", &format!("child-{n}"), 1)
                            .unwrap()
                            .is_none()
                    );
                }
                let permit = ea.gate.clone().try_acquire_owned().unwrap();
                {
                    let mut data = cache.inner.lock().unwrap();
                    let key = TurnKey {
                        owner: a,
                        namespace: "ns".into(),
                        child: "child-0".into(),
                        birth: 1,
                    };
                    let turn = data.turns.get_mut(&key).unwrap();
                    turn.scan = Arc::new(Default::default());
                    turn.touch = Instant::now().checked_sub(Duration::from_secs(10)).unwrap();
                }
                assert!(cache.reserve(b, "ns", "new", 1).unwrap().is_none());
                drop(permit);
                assert!(cache.reserve(b, "ns", "new", 1).unwrap().is_some());
                let data = cache.inner.lock().unwrap();
                assert_eq!(data.turns.len(), 64);
                assert!(
                    !data
                        .turns
                        .keys()
                        .any(|key| key.owner == a && key.child == "child-0")
                );
                drop(data);
                cache.snapshot(b, "new-ns", &[]).unwrap();
                assert_eq!(cache.inner.lock().unwrap().turns.len(), 31);
                Ok(())
            })
            .unwrap();
        match operation.wait().await {
            Outcome::Finished(Ok(())) => {}
            other => panic!("fixture: {other:?}"),
        }
    }
    #[test]
    fn parent_eviction_releases_its_turns() {
        let cache = Cache::new();
        let owner = Uuid::new_v4();
        let entry = cache.entry(owner).unwrap();
        cache.reserve(owner, "ns", "child", 1).unwrap().unwrap();
        let permit = entry.gate.clone().try_acquire_owned().unwrap();
        drop(entry);
        let mut keep = Vec::new();
        for _ in 0..63 {
            keep.push(cache.entry(Uuid::new_v4()).unwrap());
        }
        assert!(matches!(cache.entry(Uuid::new_v4()), Err(Failure::Busy)));
        drop(permit);
        keep.push(cache.entry(Uuid::new_v4()).unwrap());
        let data = cache.inner.lock().unwrap();
        assert_eq!(data.entries.len(), 64);
        assert!(!data.turns.keys().any(|key| key.owner == owner));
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
