//! Bounded fold of Codex-owned child lifecycle records, with incremental JSONL input.
pub(crate) mod envelope;
use envelope::Envelope;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::collections::{HashMap, HashSet};

const MAX_LINE: usize = 256 * 1024;
const MAX: usize = 256;
const MAX_IDS: usize = 20_000;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Child {
    pub id: String,
    pub started_at_ms: i64,
    pub depth: u8,
    pub description: Option<String>,
    pub kind: Option<String>,
    pub reasoning_effort: Option<String>,
    pub reasoning_effort_basis: Option<&'static str>,
    /// A fold fact, never a live process observation.
    pub state: Option<&'static str>,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Snapshot {
    pub count: usize,
    pub count_basis: Option<&'static str>,
    pub items: Vec<Child>,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Terminal {
    pub id: String,
    pub started_at_ms: i64,
    pub ended_at_ms: i64,
    pub event_id: String,
    pub terminal_status: &'static str,
    pub description: Option<String>,
    pub kind: Option<String>,
}
#[derive(Clone, Default)]
struct Meta {
    description: Option<String>,
    kind: Option<String>,
    effort: Option<String>,
}
#[derive(Clone)]
struct Relation {
    child: Child,
    terminal: bool,
}

#[derive(Clone)]
pub struct Scan {
    parent: String,
    line: Vec<u8>,
    size: usize,
    envelope: Option<Envelope>,
    invalid: bool,
    first: bool,
    cwd: Option<String>,
    seen: bool,
    limited: bool,
    malformed: bool,
    records: HashSet<[u8; 32]>,
    active: HashMap<String, Child>,
    order: Vec<String>,
    metadata: HashMap<String, Meta>,
    uncertain: HashSet<String>,
    relations: HashMap<String, Relation>,
    references: HashMap<String, Child>,
    ends: HashMap<String, Terminal>,
    end_order: Vec<String>,
}
fn valid_id(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 128
        && s.bytes()
            .all(|c| c.is_ascii_alphanumeric() || b"_:.-".contains(&c))
}
fn label(value: Option<&Value>, max: usize) -> Option<String> {
    let raw = value?.as_str()?;
    let sanitized: String = raw
        .chars()
        .map(|c| {
            if c <= '\u{1f}' || c == '\u{7f}' {
                ' '
            } else {
                c
            }
        })
        .collect();
    let trimmed = sanitized.trim();
    let mut units = 0;
    let result: String = trimmed
        .chars()
        .take_while(|c| {
            units += c.len_utf16();
            units <= max
        })
        .collect();
    (!result.is_empty()).then_some(result)
}
fn merge(child: &mut Child, meta: &Meta) {
    if meta.description.is_some() {
        child.description = meta.description.clone();
    }
    if meta.kind.is_some() {
        child.kind = meta.kind.clone();
    }
    if meta.effort.is_some() {
        child.reasoning_effort = meta.effort.clone();
        child.reasoning_effort_basis = Some("creation");
    }
}
impl Scan {
    pub fn new(parent: &str) -> Self {
        Self {
            parent: parent.to_owned(),
            line: Vec::new(),
            size: 0,
            envelope: None,
            invalid: false,
            first: false,
            cwd: None,
            seen: false,
            limited: false,
            malformed: false,
            records: HashSet::new(),
            active: HashMap::new(),
            order: Vec::new(),
            metadata: HashMap::new(),
            uncertain: HashSet::new(),
            relations: HashMap::new(),
            references: HashMap::new(),
            ends: HashMap::new(),
            end_order: Vec::new(),
        }
    }
    pub fn invalid(&self) -> bool {
        self.invalid
    }
    pub fn partial(&self) -> bool {
        self.size != 0
    }
    pub fn parent_cwd(&self) -> Option<&str> {
        self.cwd.as_deref()
    }
    pub fn consume(&mut self, bytes: &[u8]) {
        for part in bytes.split_inclusive(|b| *b == b'\n') {
            if self.invalid {
                return;
            }
            let complete = part.ends_with(b"\n");
            let piece = if complete {
                &part[..part.len() - 1]
            } else {
                part
            };
            if let Some(envelope) = &mut self.envelope {
                if !envelope.feed(piece) {
                    self.invalid = true;
                }
            } else if self.size.saturating_add(piece.len()) <= MAX_LINE {
                self.line.extend_from_slice(piece);
            } else {
                let mut envelope = Envelope::default();
                if !envelope.feed(&self.line) || !envelope.feed(piece) || !envelope.irrelevant() {
                    self.invalid = true;
                }
                self.line.clear();
                self.envelope = Some(envelope);
            }
            self.size = self.size.saturating_add(piece.len());
            if self.invalid {
                return;
            }
            if complete {
                if let Some(mut envelope) = self.envelope.take() {
                    if !envelope.finish() {
                        self.invalid = true;
                        return;
                    }
                    self.consume_value(None);
                } else if self.size > 0 {
                    let Some(value) = crate::parse_line(&self.line) else {
                        self.invalid = true;
                        return;
                    };
                    self.consume_value(Some(&value));
                }
                self.line.clear();
                self.size = 0;
            }
        }
    }
    fn consume_value(&mut self, row: Option<&Value>) {
        if !self.first {
            self.first = true;
            if let Some(row) = row
                && row["type"] == "session_meta"
                && row["payload"]["id"].as_str() == Some(self.parent.as_str())
            {
                if let Some(cwd) = row["payload"]["cwd"].as_str().filter(|s| {
                    std::path::Path::new(s).is_absolute() && !s.bytes().any(|b| b < 32 || b == 127)
                }) {
                    self.cwd = Some(cwd.to_owned());
                }
            }
        }
        let Some(row) = row else { return };
        let event = &row["payload"];
        let item = &event["item"];
        if row["type"] != "event_msg"
            || event["type"] != "item_completed"
            || event["thread_id"].as_str() != Some(self.parent.as_str())
            || item["type"] != "SubAgentActivity"
        {
            return;
        }
        let (Some(at), Some(event_id), Some(id), Some(kind)) = (
            row.get("timestamp").and_then(crate::timestamp),
            item["id"].as_str(),
            item["agent_thread_id"].as_str(),
            item["kind"].as_str(),
        ) else {
            self.malformed = true;
            return;
        };
        if !valid_id(event_id) || !valid_id(id) || id == self.parent {
            self.malformed = true;
            return;
        }
        let record = format!(
            "c:{event_id}:{}",
            label(item.get("kind"), 64)
                .as_deref()
                .unwrap_or("undefined")
        );
        let record: [u8; 32] = Sha256::digest(record.as_bytes()).into();
        if self.records.contains(&record) {
            return;
        }
        if self.records.len() >= MAX_IDS {
            self.limited = true;
            return;
        }
        self.records.insert(record);
        let desc = label(item.get("agent_path"), 200).and_then(|s| {
            s.rsplit('/')
                .next()
                .filter(|name| !name.is_empty())
                .map(str::to_owned)
        });
        let effort = if kind == "started" {
            item["reasoning_effort"]
                .as_str()
                .filter(|s| {
                    [
                        "none", "minimal", "low", "medium", "high", "xhigh", "max", "ultra",
                    ]
                    .contains(s)
                })
                .map(str::to_owned)
        } else {
            None
        };
        let meta = Meta {
            description: desc,
            kind: label(item.get("model"), 64),
            effort,
        };
        if kind == "interacted" {
            self.ends.remove(id);
            self.end_order.retain(|existing| existing != id);
            if !self.active.contains_key(id) {
                if let Some(relation) = self.relations.get(id).filter(|r| r.terminal) {
                    let mut child = relation.child.clone();
                    merge(&mut child, &meta);
                    child.state = Some("unknown");
                    self.references.insert(id.to_owned(), child);
                }
                self.apply(id, "unknown", at, meta);
            }
            return;
        }
        self.references.remove(id);
        self.ends.remove(id);
        self.end_order.retain(|existing| existing != id);
        if kind == "started" {
            if !self.relations.contains_key(id) && self.relations.len() >= MAX {
                self.limited = true;
                return;
            }
            if let Some(old) = self.metadata.get_mut(id) {
                old.effort = None;
            }
            let mut created = self
                .relations
                .get(id)
                .map(|r| r.child.clone())
                .unwrap_or(Child {
                    id: id.to_owned(),
                    started_at_ms: at,
                    depth: 1,
                    description: None,
                    kind: None,
                    reasoning_effort: None,
                    reasoning_effort_basis: None,
                    state: None,
                });
            created.started_at_ms = at;
            merge(&mut created, &meta);
            created.reasoning_effort = meta.effort.clone();
            created.reasoning_effort_basis = meta.effort.as_ref().map(|_| "creation");
            self.relations.insert(
                id.to_owned(),
                Relation {
                    child: created,
                    terminal: false,
                },
            );
        } else if matches!(kind, "completed" | "interrupted") {
            if let Some(relation) = self.relations.get_mut(id) {
                relation.terminal = true;
                if at >= relation.child.started_at_ms {
                    self.end_order.push(id.to_owned());
                    self.ends.insert(
                        id.to_owned(),
                        Terminal {
                            id: id.to_owned(),
                            started_at_ms: relation.child.started_at_ms,
                            ended_at_ms: at,
                            event_id: json!([event_id, kind, at]).to_string(),
                            terminal_status: if kind == "completed" {
                                "completed"
                            } else {
                                "aborted"
                            },
                            description: relation.child.description.clone(),
                            kind: relation.child.kind.clone(),
                        },
                    );
                }
            }
        } else {
            self.relations.remove(id);
        }
        self.apply(
            id,
            if kind == "started" {
                "active"
            } else if matches!(kind, "completed" | "interrupted") {
                "terminal"
            } else {
                "unknown"
            },
            at,
            meta,
        );
    }
    fn apply(&mut self, id: &str, status: &str, at: i64, meta: Meta) {
        self.seen = true;
        if status == "terminal" {
            self.active.remove(id);
            self.order.retain(|v| v != id);
            self.metadata.remove(id);
            self.uncertain.remove(id);
            return;
        }
        if !self.metadata.contains_key(id) && self.metadata.len() >= MAX {
            self.limited = true;
            return;
        }
        let old = self.metadata.entry(id.to_owned()).or_default();
        if meta.description.is_some() {
            old.description = meta.description;
        }
        if meta.kind.is_some() {
            old.kind = meta.kind;
        }
        if meta.effort.is_some() {
            old.effort = meta.effort;
        }
        if status == "unknown" {
            self.active.remove(id);
            self.order.retain(|v| v != id);
            self.uncertain.insert(id.to_owned());
            return;
        }
        self.uncertain.remove(id);
        if !self.active.contains_key(id) {
            self.order.push(id.to_owned());
        }
        let started = self.active.get(id).map_or(at, |v| v.started_at_ms);
        self.active.insert(
            id.to_owned(),
            Child {
                id: id.to_owned(),
                started_at_ms: started,
                depth: 1,
                description: old.description.clone(),
                kind: old.kind.clone(),
                reasoning_effort: old.effort.clone(),
                reasoning_effort_basis: old.effort.as_ref().map(|_| "creation"),
                state: None,
            },
        );
    }
    pub fn snapshot(&self) -> Option<Snapshot> {
        if !self.seen || self.limited || self.malformed {
            return None;
        }
        if self
            .uncertain
            .iter()
            .any(|id| !self.references.contains_key(id))
        {
            return None;
        }
        let uncertain = !self.uncertain.is_empty();
        let mut items: Vec<_> = self
            .order
            .iter()
            .filter_map(|id| self.active.get(id).cloned())
            .collect();
        if uncertain {
            for child in &mut items {
                child.state = Some("working");
            }
            items.extend(
                self.uncertain
                    .iter()
                    .filter_map(|id| self.references.get(id).cloned()),
            );
            items.sort_by(|a, b| a.started_at_ms.cmp(&b.started_at_ms).then(a.id.cmp(&b.id)));
        } else {
            items.sort_by_key(|child| child.started_at_ms);
        }
        let count = items.len();
        items.truncate(64);
        Some(Snapshot {
            count,
            count_basis: uncertain.then_some("alive"),
            items,
        })
    }
    pub fn terminals(&self) -> Option<Vec<Terminal>> {
        if !self.seen || self.limited || self.malformed {
            return None;
        }
        Some(
            self.end_order
                .iter()
                .filter_map(|id| self.ends.get(id).cloned())
                .collect(),
        )
    }
}

#[cfg(test)]
mod tests;
