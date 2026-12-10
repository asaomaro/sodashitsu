//! Isolated provider lifecycle fold. Not an authority until complete EOF,
//! parent `still_named`, associated binding and descriptor verification.
use serde_json::Value;
use sha2::{Digest, Sha256};
use sodashitsu_protocol::agent_report::ReportedEngine;
use std::collections::{BTreeMap, BTreeSet};
const MAX_LINE: usize = 256 * 1024;
const MAX_EVENTS: usize = 20_000;
const MAX_CHILDREN: usize = 256;
#[derive(Clone)]
pub(crate) struct ChildFact {
    pub id: String,
    pub birth_us: u64,
    pub start_event: String,
    pub binding: Option<String>,
    pub objective: Option<String>,
    pub kind: Option<String>,
    pub terminal: Option<(String, u64, &'static str)>,
    pub active: bool,
    pub messages: BTreeMap<String, [u8; 32]>,
    pub public_invalid: bool,
    pub public_omitted: bool,
}
#[derive(Clone)]
enum AgyStep {
    Other,
    Invoke,
    Created { id: String, at: u64 },
}
#[derive(Clone)]
pub(crate) struct ProviderFold {
    pub engine: ReportedEngine,
    pub parent: String,
    pub facts: BTreeMap<String, ChildFact>,
    pub seen: bool,
    pub uncertain: BTreeSet<String>,
    pending: Vec<u8>,
    events: BTreeSet<String>,
    pub invalid: bool,
    pub limited: bool,
    agy_steps: BTreeMap<u64, AgyStep>,
    grok_events: BTreeMap<String, [u8; 32]>,
    grok_attempts: BTreeMap<String, BTreeSet<String>>,
    pub grok_working: BTreeSet<String>,
    pub grok_models: BTreeMap<String, String>,
}
impl ProviderFold {
    pub fn new(engine: ReportedEngine, parent: &str) -> Self {
        Self {
            engine,
            parent: parent.into(),
            facts: BTreeMap::new(),
            seen: false,
            uncertain: BTreeSet::new(),
            pending: Vec::new(),
            events: BTreeSet::new(),
            invalid: false,
            limited: false,
            agy_steps: BTreeMap::new(),
            grok_events: BTreeMap::new(),
            grok_attempts: BTreeMap::new(),
            grok_working: BTreeSet::new(),
            grok_models: BTreeMap::new(),
        }
    }
    pub fn partial(&self) -> bool {
        !self.pending.is_empty()
    }
    pub fn consume(&mut self, bytes: &[u8]) {
        for &byte in bytes {
            if self.invalid || self.limited {
                return;
            }
            if byte == b'\n' {
                let line = std::mem::take(&mut self.pending);
                if line.iter().all(u8::is_ascii_whitespace) {
                    continue;
                }
                match crate::parse_line(&line) {
                    Some(row) => self.row(&row),
                    None => self.invalid = true,
                }
            } else if self.pending.len() < MAX_LINE {
                self.pending.push(byte);
            } else {
                self.invalid = true;
            }
        }
    }
    fn admit(&mut self, id: &str) -> bool {
        if self.events.contains(id) {
            return false;
        }
        if self.events.len() >= MAX_EVENTS {
            self.limited = true;
            return false;
        }
        self.events.insert(id.to_owned());
        true
    }
    fn row(&mut self, row: &Value) {
        match self.engine {
            ReportedEngine::Muse => self.muse(row),
            ReportedEngine::Agy => self.agy(row),
            ReportedEngine::Copilot => self.copilot(row),
            ReportedEngine::Grok => self.grok(row),
            _ => {}
        }
    }
    fn grok(&mut self, row: &Value) {
        if row["method"] != "_x.ai/session/update" {
            return;
        }
        let p = &row["params"];
        let u = &p["update"];
        let Some(kind) = u["sessionUpdate"]
            .as_str()
            .filter(|s| s.starts_with("subagent_"))
        else {
            return;
        };
        let text = |v: &Value, max: usize| {
            v.as_str()
                .filter(|s| {
                    !s.is_empty()
                        && s.encode_utf16().count() <= max
                        && !s
                            .chars()
                            .any(|c| c <= '\u{1f}' || ('\u{7f}'..='\u{9f}').contains(&c))
                })
                .map(str::to_owned)
        };
        let parsed = (|| {
            let id = u["child_session_id"].as_str()?;
            ReportedEngine::Grok.parse_session(id)?;
            if id == self.parent
                || u["subagent_id"].as_str()? != id
                || p["sessionId"].as_str()? != self.parent
            {
                return None;
            }
            let event = text(&p["_meta"]["eventId"], 256)?;
            let at = p["_meta"]["agentTimestampMs"]
                .as_u64()
                .filter(|n| *n <= 9_007_199_254_740_991)?;
            let attempt = match u.get("attempt_id") {
                None => String::new(),
                Some(v) => text(v, 128)?,
            };
            if !matches!(
                kind,
                "subagent_spawned" | "subagent_progress" | "subagent_finished"
            ) {
                return None;
            }
            Some((id.to_owned(), event, at, attempt))
        })();
        let Some((id, event, at, attempt)) = parsed else {
            self.invalid = true;
            return;
        };
        let fields = match kind {
            "subagent_spawned" => vec![
                u["parent_session_id"].clone(),
                u["model"].clone(),
                u["subagent_type"].clone(),
                u["description"].clone(),
            ],
            "subagent_progress" => vec![u["parent_session_id"].clone()],
            _ => vec![u["status"].clone()],
        };
        let fingerprint: [u8; 32] = Sha256::digest(
            serde_json::to_vec(&(kind, &id, &attempt, at, fields)).expect("bounded JSON"),
        )
        .into();
        if let Some(old) = self.grok_events.get(&event) {
            if *old != fingerprint {
                self.invalid = true;
            }
            return;
        }
        if self.grok_events.len() >= MAX_EVENTS {
            self.limited = true;
            return;
        }
        self.grok_events.insert(event.clone(), fingerprint);
        self.seen = true;
        if kind == "subagent_spawned" {
            if u["parent_session_id"].as_str() != Some(self.parent.as_str())
                || u.get("model").is_some_and(|v| text(v, 128).is_none())
                || u.get("subagent_type")
                    .is_some_and(|v| text(v, 200).is_none())
                || u.get("description")
                    .is_some_and(|v| text(v, 2000).is_none())
            {
                self.invalid = true;
                return;
            }
            if !self.facts.contains_key(&id) && self.facts.len() >= MAX_CHILDREN {
                self.limited = true;
                return;
            }
            if self
                .grok_attempts
                .get(&id)
                .is_some_and(|a| a.contains(&attempt))
            {
                return;
            }
            if self.facts.get(&id).is_some_and(|f| at <= f.birth_us / 1000) {
                self.invalid = true;
                return;
            }
            let attempts = self.grok_attempts.entry(id.clone()).or_default();
            if attempts.len() >= 256 {
                self.limited = true;
                return;
            }
            attempts.insert(attempt.clone());
            let Some(birth_us) = at.checked_mul(1000) else {
                self.invalid = true;
                return;
            };
            self.grok_working.remove(&id);
            self.grok_models.remove(&id);
            if let Some(model) = text(&u["model"], 128) {
                self.grok_models.insert(id.clone(), model);
            }
            self.facts.insert(
                id.clone(),
                ChildFact {
                    id,
                    birth_us,
                    start_event: event,
                    binding: Some(attempt),
                    objective: text(&u["description"], 2000),
                    kind: text(&u["subagent_type"], 200),
                    terminal: None,
                    active: true,
                    messages: BTreeMap::new(),
                    public_invalid: false,
                    public_omitted: false,
                },
            );
            return;
        }
        if !self
            .grok_attempts
            .get(&id)
            .is_some_and(|a| a.contains(&attempt))
        {
            self.invalid = true;
            return;
        }
        let Some(fact) = self.facts.get_mut(&id) else {
            self.invalid = true;
            return;
        };
        if fact.binding.as_deref() != Some(attempt.as_str()) {
            return;
        }
        if at < fact.birth_us / 1000 {
            self.invalid = true;
            return;
        }
        if kind == "subagent_progress" {
            if u["parent_session_id"].as_str() != Some(self.parent.as_str()) || !fact.active {
                self.invalid = true;
                return;
            }
            self.grok_working.insert(id);
        } else {
            if !fact.active {
                self.invalid = true;
                return;
            }
            let status = match u["status"].as_str() {
                Some("completed") => "completed",
                Some("failed") => "error",
                Some("cancelled") => "aborted",
                _ => {
                    self.invalid = true;
                    return;
                }
            };
            let Some(end) = at.checked_mul(1000) else {
                self.invalid = true;
                return;
            };
            fact.active = false;
            fact.terminal = Some((event, end, status));
            self.grok_working.remove(&id);
        }
    }
    fn agy(&mut self, row: &Value) {
        let Some(step) = row["step_index"]
            .as_u64()
            .filter(|v| *v <= 9_007_199_254_740_991)
        else {
            self.invalid = true;
            return;
        };
        if self.agy_steps.contains_key(&step) {
            self.invalid = true;
            return;
        }
        if self.agy_steps.len() >= MAX_EVENTS {
            self.limited = true;
            return;
        }
        let parsed = if row["source"] == "MODEL"
            && row["status"] == "DONE"
            && row["type"] == "PLANNER_RESPONSE"
            && row["tool_calls"]
                .as_array()
                .is_some_and(|calls| calls.len() == 1 && calls[0]["name"] == "invoke_subagent")
        {
            AgyStep::Invoke
        } else if row["source"] == "MODEL" && row["status"] == "DONE" && row["type"] == "GENERIC" {
            const PREFIX: &str = "Created the following subagent:\n";
            const SUFFIX: &str = "\nThe subagent will send you a message when it has completed its task or requires guidance. There is no need to poll for its response.";
            let result = (|| {
                let text = row["content"].as_str()?;
                if text.len() > 32 * 1024 {
                    return None;
                }
                let mut lines = text.splitn(3, '\n');
                if !lines.next()?.starts_with("Created At: ")
                    || !lines.next()?.starts_with("Completed At: ")
                {
                    return None;
                }
                let payload = lines.next()?.strip_prefix(PREFIX)?.strip_suffix(SUFFIX)?;
                let value: Value = serde_json::from_str(payload).ok()?;
                let id = value["conversationId"].as_str()?;
                sodashitsu_protocol::pane_invocation::parse_id(&id.to_ascii_lowercase())?;
                let at = u64::try_from(crate::timestamp(&row["created_at"])?).ok()?;
                Some((id.to_owned(), at))
            })();
            match result {
                Some((id, at)) => AgyStep::Created { id, at },
                None => AgyStep::Other,
            }
        } else {
            AgyStep::Other
        };
        self.agy_steps.insert(step, parsed);
    }
    /// Returns only parent-side pairs; each must still match one safely opened
    /// descriptor before a child can be published.
    pub fn agy_pairs(&self) -> Option<Vec<(u64, String, u64)>> {
        if self.invalid || self.limited || self.partial() {
            return None;
        }
        Some(
            self.agy_steps
                .iter()
                .filter_map(|(step, value)| {
                    match (
                        step.checked_sub(1).and_then(|n| self.agy_steps.get(&n)),
                        value,
                    ) {
                        (Some(AgyStep::Invoke), AgyStep::Created { id, at }) => {
                            Some((*step, id.clone(), *at))
                        }
                        _ => None,
                    }
                })
                .collect(),
        )
    }
    fn copilot(&mut self, row: &Value) {
        if let Some(message) = crate::provider_child_public::copilot_entry(row) {
            let total_public: usize = self.facts.values().map(|fact| fact.messages.len()).sum();
            if let Some(fact) = self.facts.get_mut(&message.child) {
                if fact.terminal.is_none() && !fact.public_invalid {
                    if let Some(prior) = fact.messages.get(&message.event_id) {
                        if prior != &message.fingerprint {
                            fact.messages.clear();
                            fact.public_invalid = true;
                        }
                    } else if fact.messages.len() < 64 && total_public < 4096 {
                        fact.messages.insert(message.event_id, message.fingerprint);
                    } else {
                        fact.public_omitted = true;
                    }
                }
            }
        }
        let Some(kind) = row["type"].as_str() else {
            return;
        };
        if !kind.starts_with("custom_agent.") && !kind.starts_with("subagent.") {
            return;
        }
        if matches!(kind, "subagent.selected" | "subagent.deselected") {
            return;
        }
        if row["ephemeral"] == true {
            self.invalid = true;
            return;
        }
        let Some(id) = row["data"]["toolCallId"].as_str().filter(|s| valid_id(s)) else {
            self.invalid = true;
            return;
        };
        let Some(event) = row["id"].as_str().filter(|s| valid_id(s)) else {
            self.invalid = true;
            return;
        };
        let Some(at) = crate::timestamp(&row["timestamp"]).and_then(|v| u64::try_from(v).ok())
        else {
            self.invalid = true;
            return;
        };
        if !self.admit(event) {
            return;
        }
        self.seen = true;
        let phase = kind.split_once('.').map(|(_, v)| v).unwrap_or("");
        match phase {
            "started" => {
                if !self.facts.contains_key(id) && self.facts.len() >= MAX_CHILDREN {
                    self.limited = true;
                    return;
                }
                self.facts.insert(
                    id.into(),
                    ChildFact {
                        id: id.into(),
                        birth_us: at * 1000,
                        start_event: event.into(),
                        binding: Some(id.into()),
                        objective: None,
                        kind: None,
                        terminal: None,
                        active: true,
                        messages: BTreeMap::new(),
                        public_invalid: false,
                        public_omitted: false,
                    },
                );
            }
            "completed" | "failed" => {
                if let Some(f) = self.facts.get_mut(id) {
                    if at >= f.birth_us / 1000 {
                        f.terminal = Some((
                            event.into(),
                            at * 1000,
                            if phase == "completed" {
                                "completed"
                            } else {
                                "error"
                            },
                        ));
                    }
                    f.active = false;
                }
            }
            _ => {
                self.invalid = true;
            }
        }
    }
    fn muse(&mut self, row: &Value) {
        if row["stream"]["kind"] != "session"
            || row["stream"]["id"] != self.parent
            || row["payload"]["kind"] != "subagent_control"
        {
            return;
        }
        let record = &row["payload"]["record"];
        if record
            .get("parent_session_id")
            .is_some_and(|v| v.as_str() != Some(self.parent.as_str()))
        {
            return;
        }
        let Some(event) = row["payload_type"]
            .as_str()
            .and_then(|v| v.strip_prefix("subagent.control."))
        else {
            return;
        };
        let Some(id) = record["subagent_id"].as_str().filter(|v| valid_id(v)) else {
            return;
        };
        let expected = match event {
            "spawn_accepted" => 4,
            "runtime_observed" | "result_ready" => 2,
            "resume_context_recorded"
            | "child_session_bound"
            | "start_attested"
            | "status_updated"
            | "attempt_admitted" => 1,
            _ => {
                self.facts.remove(id);
                if !self.uncertain.contains(id) && self.uncertain.len() >= MAX_CHILDREN {
                    self.limited = true;
                } else {
                    self.uncertain.insert(id.to_owned());
                }
                return;
            }
        };
        let valid = row["schema_version"] == 1
            && row["record_type"] == "event"
            && row["durability"] == "durable"
            && row["payload_schema_version"] == expected
            && record["kind"] == event;
        let Some(at) = row["recorded_at"]
            .as_u64()
            .filter(|v| *v <= 9_007_199_254_740_991)
        else {
            self.facts.remove(id);
            if !self.uncertain.contains(id) && self.uncertain.len() >= MAX_CHILDREN {
                self.limited = true;
            } else {
                self.uncertain.insert(id.to_owned());
            }
            return;
        };
        let Some(event_id) = row["id"].as_str().filter(|v| valid_id(v)) else {
            self.facts.remove(id);
            if !self.uncertain.contains(id) && self.uncertain.len() >= MAX_CHILDREN {
                self.limited = true;
            } else {
                self.uncertain.insert(id.to_owned());
            }
            return;
        };
        if !valid {
            self.facts.remove(id);
            if !self.uncertain.contains(id) && self.uncertain.len() >= MAX_CHILDREN {
                self.limited = true;
            } else {
                self.uncertain.insert(id.to_owned());
            }
            return;
        }
        if !self.admit(event_id) {
            return;
        }
        self.seen = true;
        if !self.facts.contains_key(id) && self.facts.len() >= MAX_CHILDREN {
            self.limited = true;
            return;
        }
        match event {
            "spawn_accepted" | "resume_context_recorded" => {
                let objective = record["objective"]
                    .as_str()
                    .map(|v| crate::conversation::text_at_limit(v, 4000).0.to_owned());
                let kind = record["role"]
                    .as_str()
                    .map(|v| crate::conversation::text_at_limit(v, 64).0.to_owned());
                let retained = if event == "resume_context_recorded" {
                    self.facts.get(id).and_then(|f| f.binding.clone())
                } else {
                    None
                };
                self.facts.insert(
                    id.to_owned(),
                    ChildFact {
                        id: id.into(),
                        birth_us: at,
                        start_event: String::new(),
                        binding: retained,
                        objective,
                        kind,
                        terminal: None,
                        active: false,
                        messages: BTreeMap::new(),
                        public_invalid: false,
                        public_omitted: false,
                    },
                );
            }
            "child_session_bound" => {
                let Some(fact) = self.facts.get_mut(id) else {
                    return;
                };
                let child = record["child_session_id"].as_str().and_then(|s| {
                    sodashitsu_protocol::pane_invocation::parse_id(&s.to_ascii_lowercase())
                        .map(|_| s.to_owned())
                });
                if record["schema_version"] != 1
                    || record["storage_layout"] != "nested_session_v1"
                    || child.as_deref() == Some(self.parent.as_str())
                    || child.is_none()
                {
                    fact.binding = None;
                    fact.start_event.clear();
                    fact.terminal = None;
                    return;
                }
                if fact.binding.is_some() {
                    fact.start_event.clear();
                    fact.active = false;
                }
                fact.binding = child;
                fact.terminal = None;
            }
            "start_attested" => {
                let fact = self
                    .facts
                    .entry(id.to_owned())
                    .or_insert_with(|| ChildFact {
                        id: id.into(),
                        birth_us: at,
                        start_event: String::new(),
                        binding: None,
                        objective: None,
                        kind: None,
                        terminal: None,
                        active: false,
                        messages: BTreeMap::new(),
                        public_invalid: false,
                        public_omitted: false,
                    });
                self.uncertain.remove(id);
                fact.birth_us = at;
                fact.start_event = event_id.to_owned();
                fact.terminal = None;
                fact.active = true;
            }
            "result_ready" => {
                let Some(fact) = self.facts.get_mut(id) else {
                    return;
                };
                if fact.binding.is_some() && !fact.start_event.is_empty() && at >= fact.birth_us {
                    fact.terminal = Some((event_id.to_owned(), at, "completed"));
                } else {
                    fact.terminal = None;
                }
                self.uncertain.remove(id);
                fact.active = false;
            }
            "status_updated" => {
                let Some(fact) = self.facts.get_mut(id) else {
                    return;
                };
                match record["control_status"].as_str() {
                    Some("running" | "starting") => {
                        self.uncertain.remove(id);
                        fact.terminal = None;
                        fact.active = true
                    }
                    Some("result_ready" | "resultReady" | "closing" | "closed") => {
                        self.uncertain.remove(id);
                        fact.active = false
                    }
                    _ => {
                        if !self.uncertain.contains(id) && self.uncertain.len() >= MAX_CHILDREN {
                            self.limited = true;
                        } else {
                            self.uncertain.insert(id.to_owned());
                        }
                        fact.active = false;
                        fact.terminal = None;
                    }
                }
            }
            "attempt_admitted" => {
                if let Some(f) = self.facts.get_mut(id) {
                    f.active = false;
                    f.terminal = None;
                    f.start_event.clear();
                }
            }
            "runtime_observed" => {}
            _ => {}
        }
    }
}
fn valid_id(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 128
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"_:.-".contains(&b))
}
#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    fn push(f: &mut ProviderFold, row: Value) {
        f.consume((row.to_string() + "\n").as_bytes())
    }
    fn muse_event(id: &str, kind: &str, version: u64, at: u64, body: Value) -> Value {
        json!({"schema_version":1,"payload_schema_version":version,"record_type":"event","durability":"durable","id":id,"recorded_at":at,"stream":{"kind":"session","id":"parent"},"payload_type":format!("subagent.control.{kind}"),"payload":{"kind":"subagent_control","record":body}})
    }
    #[test]
    fn grok_attempts_and_conflicting_event_ids_fail_closed() {
        let parent = "11111111-1111-4111-8111-111111111111";
        let child = "22222222-2222-4222-8222-222222222222";
        let event = |kind: &str, id: &str, at: u64, attempt: &str, extra: Value| {
            let mut update = json!({"sessionUpdate":kind,"child_session_id":child,"subagent_id":child,"attempt_id":attempt});
            update
                .as_object_mut()
                .unwrap()
                .extend(extra.as_object().unwrap().clone());
            json!({"method":"_x.ai/session/update","params":{"sessionId":parent,"update":update,"_meta":{"eventId":id,"agentTimestampMs":at}}})
        };
        let mut f = ProviderFold::new(ReportedEngine::Grok, parent);
        let spawn = event(
            "subagent_spawned",
            "s1",
            10,
            "a",
            json!({"parent_session_id":parent}),
        );
        push(&mut f, spawn.clone());
        push(&mut f, spawn);
        push(
            &mut f,
            event(
                "subagent_spawned",
                "s2",
                20,
                "b",
                json!({"parent_session_id":parent}),
            ),
        );
        push(
            &mut f,
            event(
                "subagent_finished",
                "old",
                30,
                "a",
                json!({"status":"completed"}),
            ),
        );
        assert!(f.facts[child].active);
        push(
            &mut f,
            event(
                "subagent_progress",
                "progress",
                21,
                "b",
                json!({"parent_session_id":parent}),
            ),
        );
        assert!(f.grok_working.contains(child));
        push(
            &mut f,
            event(
                "subagent_finished",
                "end",
                22,
                "b",
                json!({"status":"completed"}),
            ),
        );
        assert!(!f.facts[child].active);
        push(
            &mut f,
            event(
                "subagent_finished",
                "end",
                22,
                "b",
                json!({"status":"failed"}),
            ),
        );
        assert!(f.invalid);
        let mut f2 = ProviderFold::new(ReportedEngine::Grok, parent);
        push(
            &mut f2,
            event(
                "subagent_spawned",
                "s1",
                10,
                "a",
                json!({"parent_session_id":parent}),
            ),
        );
        push(
            &mut f2,
            event(
                "subagent_finished",
                "e1",
                12,
                "a",
                json!({"status":"completed"}),
            ),
        );
        assert!(!f2.invalid && !f2.facts[child].active);
        push(
            &mut f2,
            event(
                "subagent_finished",
                "e2",
                13,
                "a",
                json!({"status":"failed"}),
            ),
        );
        assert!(f2.invalid);
    }
    #[test]
    fn muse_unknown_events_are_bounded_and_stop_consumption() {
        let mut fold = ProviderFold::new(ReportedEngine::Muse, "parent");
        for n in 0..=MAX_CHILDREN {
            push(
                &mut fold,
                muse_event(
                    &format!("event-{n}"),
                    "unknown",
                    1,
                    n as u64,
                    json!({"kind":"unknown","subagent_id":format!("child-{n}")}),
                ),
            );
        }
        assert!(fold.limited);
        assert_eq!(fold.uncertain.len(), MAX_CHILDREN);
        push(
            &mut fold,
            muse_event(
                "later",
                "unknown",
                1,
                300,
                json!({"kind":"unknown","subagent_id":"extra"}),
            ),
        );
        assert_eq!(fold.uncertain.len(), MAX_CHILDREN);
    }

    #[test]
    fn muse_binding_and_same_millisecond_birth_are_distinct() {
        let mut f = ProviderFold::new(ReportedEngine::Muse, "parent");
        push(
            &mut f,
            muse_event(
                "spawn",
                "spawn_accepted",
                4,
                1000,
                json!({"kind":"spawn_accepted","subagent_id":"child","objective":"work"}),
            ),
        );
        push(
            &mut f,
            muse_event(
                "bind",
                "child_session_bound",
                1,
                1001,
                json!({"kind":"child_session_bound","subagent_id":"child","schema_version":1,"storage_layout":"nested_session_v1","child_session_id":"11111111-1111-4111-8111-111111111111"}),
            ),
        );
        push(
            &mut f,
            muse_event(
                "start",
                "start_attested",
                1,
                1002,
                json!({"kind":"start_attested","subagent_id":"child"}),
            ),
        );
        assert_eq!(f.facts["child"].birth_us, 1002);
        push(
            &mut f,
            muse_event(
                "done",
                "result_ready",
                2,
                1003,
                json!({"kind":"result_ready","subagent_id":"child"}),
            ),
        );
        assert!(!f.facts["child"].active);
        assert!(f.facts["child"].terminal.is_some());
    }
    #[test]
    fn copilot_conflicting_public_event_retires_terminal() {
        let mut f = ProviderFold::new(ReportedEngine::Copilot, "parent");
        let lifecycle = |id: &str, kind: &str| json!({"id":id,"type":kind,"timestamp":"2026-01-01T00:00:00Z","data":{"toolCallId":"child"}});
        push(&mut f, lifecycle("start", "custom_agent.started"));
        let msg = |text: &str| json!({"type":"assistant.message","id":"e","timestamp":"2026-01-01T00:00:00Z","data":{"parentToolCallId":"child","messageId":"m","content":text}});
        push(&mut f, msg("one"));
        push(&mut f, msg("two"));
        push(&mut f, lifecycle("end", "custom_agent.completed"));
        assert!(f.facts["child"].terminal.is_some());
        assert!(f.facts["child"].public_invalid);
    }
    #[test]
    fn agy_requires_exact_pair_and_rejects_duplicate_steps() {
        let mut f = ProviderFold::new(ReportedEngine::Agy, "parent");
        push(
            &mut f,
            json!({"source":"MODEL","type":"PLANNER_RESPONSE","status":"DONE","step_index":1,"tool_calls":[{"name":"invoke_subagent"}]}),
        );
        push(
            &mut f,
            json!({"source":"MODEL","type":"GENERIC","status":"DONE","step_index":2,"created_at":"2026-01-01T00:00:00Z","content":"Created At: now\nCompleted At: now\nCreated the following subagent:\n{\"conversationId\":\"11111111-1111-4111-8111-111111111111\"}\nThe subagent will send you a message when it has completed its task or requires guidance. There is no need to poll for its response."}),
        );
        assert_eq!(f.agy_pairs().unwrap().len(), 1);
        push(&mut f, json!({"step_index":2}));
        assert!(f.agy_pairs().is_none());
    }
}
