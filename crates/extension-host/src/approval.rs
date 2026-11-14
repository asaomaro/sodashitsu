//! Pure fingerprints and approval records. A successful lookup is not a spawn
//! authorization token; the host must re-read configuration/state before launch.
use crate::config::{
    Allow, Entry, PathFlavor, Scope, Unresponsive, fields::Fields, unicode::has_forbidden_units,
};
use sha2::{Digest as _, Sha256};
use sodashitsu_protocol::raw_json::{Kind, RawJson, Utf16String, parse_raw};
use std::{collections::BTreeSet, fmt};
pub const FILE_BYTES: usize = 512 * 1024;
pub const RECORDS_MAX: usize = 256;
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Digest([u8; 32]);
impl Digest {
    pub fn from_hex(text: &str) -> Option<Self> {
        if text.len() != 64
            || !text
                .bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
        {
            return None;
        }
        let mut bytes = [0; 32];
        for (i, byte) in bytes.iter_mut().enumerate() {
            *byte = u8::from_str_radix(&text[i * 2..i * 2 + 2], 16).ok()?;
        }
        Some(Self(bytes))
    }
    pub fn to_hex(self) -> String {
        const HEX: &[u8; 16] = b"0123456789abcdef";
        let mut out = String::with_capacity(64);
        for b in self.0 {
            out.push(HEX[(b >> 4) as usize] as char);
            out.push(HEX[(b & 15) as usize] as char);
        }
        out
    }
}
impl fmt::Debug for Digest {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.to_hex())
    }
}
fn hash(bytes: &[u8]) -> Digest {
    Digest(Sha256::digest(bytes).into())
}
fn quote(text: &str) -> String {
    Utf16String::from(text).to_json_string()
}
fn optional_text(text: Option<&Utf16String>) -> String {
    text.map_or_else(|| "null".into(), Utf16String::to_json_string)
}
pub fn entry_digest(root: &str, entry: &Entry) -> Digest {
    let mut allow: Vec<_> = entry.allow.iter().map(|a| a.as_str()).collect();
    allow.sort();
    let allow = allow.into_iter().map(quote).collect::<Vec<_>>().join(",");
    let json = format!(
        "{{\"v\":1,\"root\":{},\"id\":{},\"command\":{},\"description\":{},\"enabled\":{},\"allow\":[{}],\"onUnresponsive\":{},\"cwd\":{}}}",
        quote(root),
        quote(&entry.id),
        entry.command.to_json_string(),
        optional_text(entry.description.as_ref()),
        entry.enabled,
        allow,
        quote(entry.on_unresponsive.as_str()),
        optional_text(entry.cwd.as_ref())
    );
    hash(json.as_bytes())
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MissingProjectRoot;
impl fmt::Display for MissingProjectRoot {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("project extension needs a root")
    }
}
impl std::error::Error for MissingProjectRoot {}
pub fn instance_key(
    scope: Scope,
    root: Option<&str>,
    id: &str,
) -> Result<String, MissingProjectRoot> {
    match scope {
        Scope::User => Ok(format!("user:{id}")),
        Scope::Project => Ok(format!(
            "project:{}:{id}",
            hash(root.ok_or(MissingProjectRoot)?.as_bytes()).to_hex()
        )),
    }
}
#[derive(Clone, PartialEq, Eq)]
pub struct ApprovalEntry {
    pub id: String,
    pub command: Utf16String,
    pub description: Option<Utf16String>,
    pub enabled: bool,
    pub allow: Vec<Allow>,
    pub on_unresponsive: Unresponsive,
}
impl From<&Entry> for ApprovalEntry {
    fn from(e: &Entry) -> Self {
        Self {
            id: e.id.clone(),
            command: e.command.clone(),
            description: e.description.clone(),
            enabled: e.enabled,
            allow: e.allow.clone(),
            on_unresponsive: e.on_unresponsive,
        }
    }
}
#[derive(Clone, PartialEq, Eq)]
pub struct Approved {
    pub digest: Digest,
    pub at: Utf16String,
    pub entry: ApprovalEntry,
}
#[derive(Clone, PartialEq, Eq)]
pub struct Denied {
    pub digest: Digest,
    pub at: Utf16String,
}
#[derive(Clone, PartialEq, Eq)]
pub struct Record {
    pub root: String,
    pub id: String,
    pub approved: Option<Approved>,
    pub denied: Option<Denied>,
}
impl fmt::Debug for Record {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ApprovalRecord")
            .field("id", &self.id)
            .field("approved", &self.approved.is_some())
            .field("denied", &self.denied.is_some())
            .finish()
    }
}
pub enum Lookup<'a> {
    Approved,
    Denied,
    None {
        previous: Option<&'a ApprovalEntry>,
        denied_before: bool,
    },
}
pub struct Heading<'a> {
    pub root: &'a str,
    pub id: &'a str,
    pub approved_at: Option<&'a Utf16String>,
    pub denied_at: Option<&'a Utf16String>,
}
#[derive(Default)]
pub struct ApprovalSet {
    pub records: Vec<Record>,
    pub problem: Option<String>,
}
impl fmt::Debug for ApprovalSet {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ApprovalSet")
            .field("records", &self.records.len())
            .field("problem", &self.problem)
            .finish()
    }
}
impl ApprovalSet {
    pub fn list(&self) -> Vec<Heading<'_>> {
        self.records
            .iter()
            .map(|record| Heading {
                root: &record.root,
                id: &record.id,
                approved_at: record.approved.as_ref().map(|a| &a.at),
                denied_at: record.denied.as_ref().map(|a| &a.at),
            })
            .collect()
    }
    pub fn find(&self, root: &str, id: &str) -> Option<&Record> {
        self.records.iter().find(|r| r.root == root && r.id == id)
    }
    pub fn lookup(&self, root: &str, id: &str, digest: Digest) -> Lookup<'_> {
        let r = self.find(root, id);
        if r.and_then(|r| r.approved.as_ref())
            .is_some_and(|a| a.digest == digest)
        {
            return Lookup::Approved;
        }
        if r.and_then(|r| r.denied.as_ref())
            .is_some_and(|a| a.digest == digest)
        {
            return Lookup::Denied;
        }
        Lookup::None {
            previous: r.and_then(|r| r.approved.as_ref()).map(|a| &a.entry),
            denied_before: r.is_some_and(|r| r.denied.is_some()),
        }
    }
}
#[derive(Debug)]
pub enum Read {
    Loaded(Vec<Record>),
    Corrupt(&'static str),
    Future,
}
impl Read {
    pub fn into_set(self) -> ApprovalSet {
        match self {
            Self::Loaded(records) => ApprovalSet {
                records,
                problem: None,
            },
            other => ApprovalSet {
                records: Vec::new(),
                problem: Some(format!(
                    "extension-approvals.json: {}。承認の記録がないものとして扱います（すべて承認待ちです）",
                    match other {
                        Self::Corrupt(p) => p,
                        Self::Future => "新しい版が書いた記録なので読みません",
                        Self::Loaded(_) => unreachable!(),
                    }
                )),
            },
        }
    }
}
fn object<'a>(raw: RawJson<'a>, keys: &[&str]) -> Option<Fields<'a>> {
    let fields = Fields::new(raw)?;
    (!fields.has_unknown(keys)).then_some(fields)
}
fn string(raw: RawJson<'_>, min: usize, max: usize) -> Option<Utf16String> {
    let s = raw.string_utf16(max.checked_mul(2)?).ok()?;
    let count = char::decode_utf16(s.units().iter().copied()).count();
    (count >= min && count <= max).then_some(s)
}
fn array(raw: RawJson<'_>) -> Option<Vec<RawJson<'_>>> {
    if raw.kind() != Kind::Array {
        return None;
    }
    let mut items = Vec::new();
    raw.visit_array_values(|r| items.push(r)).ok()?;
    Some(items)
}
fn boolean(raw: RawJson<'_>) -> Option<bool> {
    match raw.as_str() {
        "true" => Some(true),
        "false" => Some(false),
        _ => None,
    }
}
fn identifier(raw: RawJson<'_>) -> Option<String> {
    let s = string(raw, 1, 64)?.to_string_strict().ok()?;
    let lower = |b: u8| b.is_ascii_lowercase() || b.is_ascii_digit();
    (lower(s.as_bytes()[0]) && s.bytes().all(|b| lower(b) || b == b'-' || b == b'_')).then_some(s)
}
fn digest(raw: RawJson<'_>) -> Option<Digest> {
    Digest::from_hex(&string(raw, 64, 64)?.to_string_strict().ok()?)
}
fn allow(raw: RawJson<'_>) -> Option<Vec<Allow>> {
    let raw = array(raw)?;
    if raw.len() > 3 {
        return None;
    }
    raw.into_iter()
        .map(|r| {
            if r.string_matches("script-html") {
                Some(Allow::ScriptHtml)
            } else if r.string_matches("agent-start") {
                Some(Allow::AgentStart)
            } else if r.string_matches("desktop-agent") {
                Some(Allow::DesktopAgent)
            } else {
                None
            }
        })
        .collect()
}
fn unresponsive(raw: RawJson<'_>) -> Option<Unresponsive> {
    if raw.string_matches("pass") {
        Some(Unresponsive::Pass)
    } else if raw.string_matches("block") {
        Some(Unresponsive::Block)
    } else {
        None
    }
}
fn approval_entry(raw: RawJson<'_>) -> Option<ApprovalEntry> {
    let f = object(
        raw,
        &[
            "id",
            "command",
            "description",
            "enabled",
            "allow",
            "onUnresponsive",
            "cwd",
        ],
    )?;
    if f.get("cwd")?.kind() != Kind::Null {
        return None;
    }
    let description = f.get("description")?;
    let description = if description.kind() == Kind::Null {
        None
    } else {
        Some(string(description, 0, 200)?)
    };
    Some(ApprovalEntry {
        id: identifier(f.get("id")?)?,
        command: string(f.get("command")?, 1, 1024)?,
        description,
        enabled: boolean(f.get("enabled")?)?,
        allow: allow(f.get("allow")?)?,
        on_unresponsive: unresponsive(f.get("onUnresponsive")?)?,
    })
}
fn approved(raw: RawJson<'_>) -> Option<Approved> {
    let f = object(raw, &["digest", "at", "entry"])?;
    Some(Approved {
        digest: digest(f.get("digest")?)?,
        at: string(f.get("at")?, 1, 40)?,
        entry: approval_entry(f.get("entry")?)?,
    })
}
fn denied(raw: RawJson<'_>) -> Option<Denied> {
    let f = object(raw, &["digest", "at"])?;
    Some(Denied {
        digest: digest(f.get("digest")?)?,
        at: string(f.get("at")?, 1, 40)?,
    })
}
fn record(raw: RawJson<'_>, flavor: PathFlavor) -> Option<Record> {
    let f = object(raw, &["root", "id", "approved", "denied"])?;
    let root = string(f.get("root")?, 1, 1024)?;
    if !flavor.is_absolute(&root) || has_forbidden_units(root.units()) {
        return None;
    }
    let approved = f.get("approved").map(approved).transpose_option()?;
    let denied = f.get("denied").map(denied).transpose_option()?;
    if approved.is_none() && denied.is_none() {
        return None;
    }
    Some(Record {
        root: root.to_string_strict().ok()?,
        id: identifier(f.get("id")?)?,
        approved,
        denied,
    })
}
trait TransposeOption<T> {
    fn transpose_option(self) -> Option<Option<T>>;
}
impl<T> TransposeOption<T> for Option<Option<T>> {
    fn transpose_option(self) -> Option<Option<T>> {
        match self {
            None => Some(None),
            Some(value) => value.map(Some),
        }
    }
}
pub fn parse_approval_json(text: &str, flavor: PathFlavor) -> Read {
    if text.len() > FILE_BYTES {
        return Read::Corrupt("大きすぎます");
    }
    let raw = match parse_raw(text) {
        Ok(r) => r,
        Err(_) => return Read::Corrupt("JSON として読めません"),
    };
    // Future must precede schema deserialization, including overflow -> Infinity.
    if let Some(f) = Fields::new(raw)
        && f.get("version").is_some_and(|r| {
            r.kind() == Kind::Number && r.as_str().parse::<f64>().is_ok_and(|n| n > 1.0)
        })
    {
        return Read::Future;
    }
    let records = (|| {
        let f = object(raw, &["version", "records"])?;
        let version = f.get("version")?;
        if version.kind() != Kind::Number || version.as_str().parse::<f64>().ok() != Some(1.0) {
            return None;
        }
        let values = array(f.get("records")?)?;
        if values.len() > RECORDS_MAX {
            return None;
        }
        values
            .into_iter()
            .map(|r| record(r, flavor))
            .collect::<Option<Vec<_>>>()
    })();
    let Some(records) = records else {
        return Read::Corrupt("形が正しくありません");
    };
    let mut seen = BTreeSet::new();
    for r in &records {
        if !seen.insert((&r.root, &r.id)) {
            return Read::Corrupt("同じ登録の記録が重複しています");
        }
    }
    Read::Loaded(records)
}
/// Stable retention for timestamps emitted by the store. Unknown legacy locale
/// ordering is refused instead of silently evicting a different approval.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LegacyOrderingRequired;
impl fmt::Display for LegacyOrderingRequired {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("legacy timestamp ordering is required; approval records were not replaced")
    }
}
impl std::error::Error for LegacyOrderingRequired {}
fn stamp(record: &Record) -> &[u16] {
    let a = record.approved.as_ref().map_or(&[][..], |a| a.at.units());
    let b = record.denied.as_ref().map_or(&[][..], |a| a.at.units());
    a.max(b)
}
fn sortable_iso(units: &[u16]) -> bool {
    units.len() == 24
        && units.iter().enumerate().all(|(i, &u)| match i {
            4 | 7 => u == 45,
            10 => u == 84,
            13 | 16 => u == 58,
            19 => u == 46,
            23 => u == 90,
            _ => (48..=57).contains(&u),
        })
}
pub fn trim(mut records: Vec<Record>) -> Result<Vec<Record>, LegacyOrderingRequired> {
    if records.len() <= RECORDS_MAX {
        return Ok(records);
    }
    if records.iter().any(|r| !sortable_iso(stamp(r))) {
        return Err(LegacyOrderingRequired);
    }
    records.sort_by(|a, b| stamp(b).cmp(stamp(a)));
    records.truncate(RECORDS_MAX);
    Ok(records)
}

impl ApprovalEntry {
    pub fn to_json(&self) -> String {
        format!(
            "{{\"id\":{},\"command\":{},\"description\":{},\"enabled\":{},\"allow\":[{}],\"onUnresponsive\":{},\"cwd\":null}}",
            quote(&self.id),
            self.command.to_json_string(),
            optional_text(self.description.as_ref()),
            self.enabled,
            self.allow
                .iter()
                .map(|a| quote(a.as_str()))
                .collect::<Vec<_>>()
                .join(","),
            quote(self.on_unresponsive.as_str())
        )
    }
}
impl Record {
    pub fn to_json(&self) -> String {
        let mut json = format!(
            "{{\"root\":{},\"id\":{}",
            quote(&self.root),
            quote(&self.id)
        );
        if let Some(a) = &self.approved {
            json.push_str(&format!(
                ",\"approved\":{{\"digest\":{},\"at\":{},\"entry\":{}}}",
                quote(&a.digest.to_hex()),
                a.at.to_json_string(),
                a.entry.to_json()
            ));
        }
        if let Some(a) = &self.denied {
            json.push_str(&format!(
                ",\"denied\":{{\"digest\":{},\"at\":{}}}",
                quote(&a.digest.to_hex()),
                a.at.to_json_string()
            ));
        }
        json.push('}');
        json
    }
}
pub fn records_json(records: &[Record]) -> String {
    format!(
        "{{\"version\":1,\"records\":[{}]}}\n",
        records
            .iter()
            .map(Record::to_json)
            .collect::<Vec<_>>()
            .join(",")
    )
}
pub enum Change<'a> {
    Approve {
        root: &'a str,
        entry: &'a crate::config::ValidatedEntry,
        digest: Digest,
    },
    Deny {
        root: &'a str,
        id: &'a str,
        digest: Digest,
    },
    Revoke {
        root: &'a str,
        id: &'a str,
    },
    RevokeApproved {
        root: &'a str,
        id: &'a str,
    },
}
pub fn plan_change(
    records: &[Record],
    change: Change<'_>,
    at: &Utf16String,
) -> Result<Vec<Record>, LegacyOrderingRequired> {
    let mut next = records.to_vec();
    match change {
        Change::Approve {
            root,
            entry,
            digest,
        } => {
            let e = entry.entry();
            next.retain(|r| r.root != root || r.id != e.id);
            next.push(Record {
                root: root.into(),
                id: e.id.clone(),
                approved: Some(Approved {
                    digest,
                    at: at.clone(),
                    entry: ApprovalEntry::from(e),
                }),
                denied: None,
            });
        }
        Change::Deny { root, id, digest } => {
            let approved = next
                .iter()
                .find(|r| r.root == root && r.id == id)
                .and_then(|r| r.approved.clone());
            next.retain(|r| r.root != root || r.id != id);
            next.push(Record {
                root: root.into(),
                id: id.into(),
                approved,
                denied: Some(Denied {
                    digest,
                    at: at.clone(),
                }),
            });
        }
        Change::Revoke { root, id } => next.retain(|r| r.root != root || r.id != id),
        Change::RevokeApproved { root, id } => {
            next.retain_mut(|r| {
                if r.root == root && r.id == id && r.approved.is_some() {
                    r.approved = None;
                    r.denied.is_some()
                } else {
                    true
                }
            });
        }
    }
    trim(next)
}
