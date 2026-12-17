//! Agent ledger (`<project>/.soda/aidev/`) and supervisor/worker orchestration.
//!
//! Never writes to `.aidev/`. Persists session IDs, settings, prompts, and logs
//! atomically inside `<project>/.soda/aidev/`.

use crate::data::BoxFuture;
use crate::prompts::{
    delegate_instruction, operator_prompt, read_file_instruction, supervisor_prompt,
    supervisor_resume_note, trigger_prompt, worker_prompt, worker_resume_note,
};
use crate::{PluginError, Result, clip_hard, compact_stamp, format_iso, now_ms, parse_iso_ms};
use regex::Regex;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock};
use std::time::Duration;
use tokio::fs;
use tokio::io::AsyncWriteExt;
use tokio::process::Command;
use tokio::sync::Mutex;
use uuid::Uuid;

pub const AGENT_KINDS: &[&str] = &["claude", "codex", "copilot", "bob"];
pub const LEGACY_KINDS: &[&str] = &["claude", "codex"];
pub const PERMISSION_MODES: &[&str] = &["", "default", "acceptEdits", "auto", "plan"];
pub const WORKER_STATUSES: &[&str] = &["progress", "done", "question", "blocked", "failed"];
pub const LOG_LEVELS: &[&str] = &["info", "warn", "question"];
pub const PENDING_KINDS: &[&str] = &["role", "note", "links"];
pub const LEDGER_LOG_LIMIT: usize = 300;
pub const LEDGER_MESSAGE_LIMIT: usize = 8 * 1024;
pub const PREVIOUS_SESSIONS_MAX: usize = 5;

const INTEGRATIONS_TTL_MS: i64 = 5_000;
const STARTING_GRACE_MS: i64 = 20_000;
const RELATED_DEPTH: usize = 3;
const MAX_TAB_PANES: usize = 6;
const TRIGGER_CHECK_GAP_MS: i64 = 20_000;
const FINISH_GAP_MS: i64 = 20_000;
const FINISH_MAX_TRIES: u32 = 3;
const EXIT_GRACE_MS: i64 = 20_000;
const EXIT_GIVE_UP_MS: i64 = 30 * 60_000;
const RELATED_TTL_MS: i64 = 5_000;

const RESUME_LOST: &[&str] = &["agent_start_failed"];
const ORPHAN_CODES: &[&str] = &[
    "timeout",
    "agent_kind_mismatch",
    "agent_start_failed",
    "agent_not_ready",
];
const RELAYED: &[&str] = &["question", "failed", "blocked"];
const LOGIN_HINT: &str = "（sodactl のログインが要ります。Sodashitsu のサーバと同じ OS 利用者で `sodactl login` を実行してください）";

pub fn kind_label(kind: &str) -> &str {
    match kind {
        "claude" => "Claude Code",
        "codex" => "Codex",
        "copilot" => "Copilot CLI",
        "bob" => "Bob Shell",
        other => other,
    }
}

pub fn codex_permission_args(perm: &str) -> Option<&'static [&'static str]> {
    match perm {
        "" => Some(&[]),
        "read-only" => Some(&["-s", "read-only", "-a", "on-request"]),
        "workspace-write" => Some(&["-s", "workspace-write", "-a", "on-request"]),
        "workspace-write-never" => Some(&["-s", "workspace-write", "-a", "never"]),
        _ => None,
    }
}

pub fn not_installed_message(kind: &str) -> String {
    let label = kind_label(kind);
    format!(
        "{label} は導入されていません。Sodashitsu の設定「エージェント連携」で {label} を導入してください"
    )
}

pub fn is_valid_worker_slug(slug: &str) -> bool {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"^[A-Za-z0-9][A-Za-z0-9._-]{0,127}$").unwrap())
        .is_match(slug)
}

pub fn is_valid_model(model: &str) -> bool {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"^[A-Za-z0-9._\-\[\]]{1,64}$").unwrap())
        .is_match(model)
}

pub fn is_valid_pane_id(pane_id: &str) -> bool {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"^[0-9a-fA-F][0-9a-fA-F-]{3,63}$").unwrap())
        .is_match(pane_id)
}

pub fn is_valid_uuid(id: &str) -> bool {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(r"^[0-9a-fA-F]{8}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{12}$")
            .unwrap()
    })
    .is_match(id)
}

fn is_valid_bob_id(id: &str) -> bool {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"^[0-9a-fA-F]{32}$").unwrap())
        .is_match(id)
}

/// Session ID format is per agent kind (32 hex chars for bob; UUID for claude/codex/copilot).
pub fn session_id_ok(kind: &str, id: &str) -> bool {
    if kind == "bob" {
        is_valid_bob_id(id)
    } else if AGENT_KINDS.contains(&kind) {
        is_valid_uuid(id)
    } else {
        false
    }
}

fn short_hash(input: &str, len: usize) -> String {
    let digest = Sha256::digest(input.as_bytes());
    let hex: String = digest.iter().map(|b| format!("{b:02x}")).collect();
    hex.chars().take(len).collect()
}

pub fn supervisor_name(root: &str) -> String {
    format!("aidev-sup-{}", short_hash(root, 6))
}

pub fn worker_name(root: &str, slug: &str) -> String {
    static DATE_PREFIX: OnceLock<Regex> = OnceLock::new();
    static NON_ALNUM: OnceLock<Regex> = OnceLock::new();
    let date_re = DATE_PREFIX.get_or_init(|| Regex::new(r"^\d{8}-").unwrap());
    let non_alnum = NON_ALNUM.get_or_init(|| Regex::new(r"[^a-z0-9]+").unwrap());

    let lower = slug.to_ascii_lowercase();
    let stripped = date_re.replace(&lower, "");
    let dashed = non_alnum.replace_all(&stripped, "-");
    let trimmed = dashed.trim_start_matches('-');
    let clipped: String = trimmed.chars().take(14).collect();
    let part = clipped.trim_end_matches('-');
    let part = if part.is_empty() { "work" } else { part };
    format!(
        "aidev-w-{}-{}-{}",
        short_hash(root, 4),
        part,
        short_hash(slug, 4)
    )
}

fn guard_dash(text: &str) -> String {
    if text.trim_start().starts_with('-') {
        format!("指示: {text}")
    } else {
        text.to_owned()
    }
}

// ---- Context & Pane Info ------------------------------------------------------------------------

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PaneInfo {
    pub id: String,
    pub tab_id: String,
    pub workspace_id: String,
    pub project_dir: String,
    #[serde(default)]
    pub virtual_pane: bool,
    #[serde(default)]
    pub agent: Option<String>,
    #[serde(default)]
    pub agent_state: Option<String>,
    #[serde(default)]
    pub label: String,
}

#[derive(Clone, Debug)]
pub struct OpContext {
    pub root: PathBuf,
    pub tab_id: String,
    pub workspace_id: String,
    pub pane_id: String,
    pub panes: Vec<PaneInfo>,
}

// ---- Ledger & Settings Data Types ---------------------------------------------------------------

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PreviousSession {
    pub session_id: String,
    pub kind: String,
    pub ended_at: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkerReportRecord {
    pub status: String,
    pub message: String,
    pub at: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OperatorAgentStatus {
    pub pane_id: String,
    pub state: String,
    pub updated_at: i64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OperatorInstructionStatus {
    pub state: String,
    pub message: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OperatorTaskStatus {
    #[serde(default)]
    pub status: String,
    #[serde(default)]
    pub connection: String,
    #[serde(default)]
    pub agent: Option<OperatorAgentStatus>,
    #[serde(default)]
    pub instruction: Option<OperatorInstructionStatus>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AgentEntry {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub execution: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub request_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub anchor_pane_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub task_status: Option<OperatorTaskStatus>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub slug: Option<String>,
    pub name: String,
    pub kind: String,
    pub session_id: String,
    pub pane_id: String,
    pub tab_id: String,
    pub workspace_id: String,
    pub model: String,
    pub started_at: String,
    pub resumed_at: Option<String>,
    pub status: String,
    pub error: Option<String>,
    pub pending: Vec<String>,
    pub previous_sessions: Vec<PreviousSession>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub last_report: Option<Option<WorkerReportRecord>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub link_errors: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub instruction: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub done_at: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub no_auto_close: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub related: Option<Vec<String>>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LogEntry {
    pub at: String,
    pub from: String,
    pub slug: Option<String>,
    pub kind: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub level: Option<String>,
    pub message: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Ledger {
    pub version: u32,
    pub supervisor: Option<AgentEntry>,
    pub workers: BTreeMap<String, AgentEntry>,
    pub log: Vec<LogEntry>,
}

impl Default for Ledger {
    fn default() -> Self {
        Self {
            version: 1,
            supervisor: None,
            workers: BTreeMap::new(),
            log: Vec::new(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Settings {
    pub execution: String,
    pub supervisor_model: String,
    pub worker_model: String,
    pub permission_mode: String,
    pub auto_start_supervisor: bool,
    pub supervisor_kind: String,
    pub worker_kind: String,
    pub codex_permission: String,
    pub exit_on_done: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            execution: "server".to_owned(),
            supervisor_model: String::new(),
            worker_model: String::new(),
            permission_mode: String::new(),
            auto_start_supervisor: true,
            supervisor_kind: "claude".to_owned(),
            worker_kind: "claude".to_owned(),
            codex_permission: String::new(),
            exit_on_done: true,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct KindDetail {
    pub installed: bool,
    pub needs_update: bool,
    pub cli_detected: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AvailableKinds {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub operator: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub legacy: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub unreadable: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
    pub available: Vec<String>,
    pub details: BTreeMap<String, KindDetail>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RelatedAgent {
    pub slug: String,
    pub pane_id: String,
    pub kind: String,
    pub status: String,
    pub label: String,
    pub depth: usize,
    pub registered: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AgentView {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub execution: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub request_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub anchor_pane_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub task_status: Option<OperatorTaskStatus>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub operator_waiting: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub slug: Option<String>,
    pub name: String,
    pub kind: String,
    pub session_id: String,
    pub pane_id: String,
    pub tab_id: String,
    pub workspace_id: String,
    pub model: String,
    pub status: String,
    pub recorded_status: String,
    pub agent_state: Option<String>,
    pub alive: bool,
    pub resumable: bool,
    pub session_pending: bool,
    pub pending: Vec<String>,
    pub previous_sessions: usize,
    pub done_at: Option<String>,
    pub started_at: String,
    pub resumed_at: Option<String>,
    pub error: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub last_report: Option<Option<WorkerReportRecord>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub link_errors: Option<Vec<String>>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AgentsOverview {
    pub kinds: AvailableKinds,
    pub supervisor: Option<AgentView>,
    pub workers: Vec<AgentView>,
    pub settings: Settings,
    pub log: Vec<LogEntry>,
}

// ---- Cleaning & Normalization -------------------------------------------------------------------

fn val_str(v: Option<&Value>, max: usize) -> String {
    v.and_then(Value::as_str)
        .map(|s| clip_hard(s, max))
        .unwrap_or_default()
}

fn parse_operator_task_status(v: &Value) -> Option<OperatorTaskStatus> {
    let obj = v.as_object()?;
    let agent = obj
        .get("agent")
        .and_then(Value::as_object)
        .map(|a| OperatorAgentStatus {
            pane_id: val_str(a.get("paneId"), 128),
            state: val_str(a.get("state"), 20),
            updated_at: a.get("updatedAt").and_then(Value::as_i64).unwrap_or(0),
        });
    let instruction =
        obj.get("instruction")
            .and_then(Value::as_object)
            .map(|i| OperatorInstructionStatus {
                state: val_str(i.get("state"), 20),
                message: val_str(i.get("message"), 500),
            });
    Some(OperatorTaskStatus {
        status: val_str(obj.get("status"), 20),
        connection: val_str(obj.get("connection"), 20),
        agent,
        instruction,
    })
}

pub fn clean_agent_value(raw: &Value, slug: Option<&str>) -> Option<AgentEntry> {
    let obj = raw.as_object()?;
    let is_operator = obj.get("execution").and_then(Value::as_str) == Some("operator");
    let raw_kind = obj.get("kind").and_then(Value::as_str).unwrap_or("claude");
    let kind = if AGENT_KINDS.contains(&raw_kind) {
        raw_kind.to_owned()
    } else {
        "claude".to_owned()
    };
    let raw_sid = obj.get("sessionId").and_then(Value::as_str).unwrap_or("");
    let session_id = if session_id_ok(&kind, raw_sid) {
        raw_sid.to_owned()
    } else {
        String::new()
    };
    let raw_model = obj.get("model").and_then(Value::as_str).unwrap_or("");
    let model = if is_valid_model(raw_model) {
        raw_model.to_owned()
    } else {
        String::new()
    };
    let raw_status = obj
        .get("status")
        .and_then(Value::as_str)
        .unwrap_or("stopped");
    let status = if ["running", "blocked", "stopped", "failed"].contains(&raw_status) {
        raw_status.to_owned()
    } else {
        "stopped".to_owned()
    };
    let pending: Vec<String> = obj
        .get("pending")
        .and_then(Value::as_array)
        .map(|arr| {
            let set: HashSet<&str> = arr.iter().filter_map(Value::as_str).collect();
            PENDING_KINDS
                .iter()
                .filter(|k| set.contains(**k))
                .map(|k| (*k).to_owned())
                .collect()
        })
        .unwrap_or_default();

    let previous_sessions: Vec<PreviousSession> = obj
        .get("previousSessions")
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(|item| {
                    let o = item.as_object()?;
                    let k = o.get("kind").and_then(Value::as_str).unwrap_or("claude");
                    let k = if AGENT_KINDS.contains(&k) {
                        k
                    } else {
                        "claude"
                    };
                    let sid = o.get("sessionId").and_then(Value::as_str)?;
                    if !session_id_ok(k, sid) {
                        return None;
                    }
                    Some(PreviousSession {
                        session_id: sid.to_owned(),
                        kind: k.to_owned(),
                        ended_at: val_str(o.get("endedAt"), 40),
                    })
                })
                .take(PREVIOUS_SESSIONS_MAX)
                .collect()
        })
        .unwrap_or_default();

    let (execution, request_id, anchor_pane_id, task_status) = if is_operator {
        let req = obj.get("requestId").and_then(Value::as_str).unwrap_or("");
        (
            Some("operator".to_owned()),
            Some(if is_valid_uuid(req) {
                req.to_owned()
            } else {
                String::new()
            }),
            Some(val_str(obj.get("anchorPaneId"), 128)),
            obj.get("taskStatus").and_then(parse_operator_task_status),
        )
    } else {
        (None, None, None, None)
    };

    let (last_report, link_errors, instruction, done_at, no_auto_close, related) = if slug.is_some()
    {
        let lr = obj.get("lastReport").and_then(Value::as_object).map(|r| {
            let st = r
                .get("status")
                .and_then(Value::as_str)
                .unwrap_or("progress");
            WorkerReportRecord {
                status: if WORKER_STATUSES.contains(&st) {
                    st.to_owned()
                } else {
                    "progress".to_owned()
                },
                message: val_str(r.get("message"), LEDGER_MESSAGE_LIMIT),
                at: val_str(r.get("at"), 40),
            }
        });
        let le = obj
            .get("linkErrors")
            .and_then(Value::as_array)
            .map(|arr| arr.iter().take(5).map(|v| val_str(Some(v), 300)).collect())
            .unwrap_or_default();
        let mut seen_rel = HashSet::new();
        let rel: Vec<String> = obj
            .get("related")
            .and_then(Value::as_array)
            .map(|arr| {
                arr.iter()
                    .filter_map(Value::as_str)
                    .filter(|id| is_valid_pane_id(id) && seen_rel.insert((*id).to_owned()))
                    .take(16)
                    .map(str::to_owned)
                    .collect()
            })
            .unwrap_or_default();
        (
            Some(lr),
            Some(le),
            Some(val_str(obj.get("instruction"), 16 * 1024)),
            Some(val_str(obj.get("doneAt"), 40)),
            Some(obj.get("noAutoClose").and_then(Value::as_bool) == Some(true)),
            Some(rel),
        )
    } else {
        (None, None, None, None, None, None)
    };

    Some(AgentEntry {
        execution,
        request_id,
        anchor_pane_id,
        task_status,
        slug: slug.map(str::to_owned),
        name: val_str(obj.get("name"), 32),
        kind,
        session_id,
        pane_id: val_str(obj.get("paneId"), 64),
        tab_id: val_str(obj.get("tabId"), 64),
        workspace_id: val_str(obj.get("workspaceId"), 64),
        model,
        started_at: val_str(obj.get("startedAt"), 40),
        resumed_at: obj
            .get("resumedAt")
            .and_then(Value::as_str)
            .filter(|s| !s.is_empty())
            .map(|s| clip_hard(s, 40)),
        status,
        error: obj
            .get("error")
            .and_then(Value::as_str)
            .filter(|s| !s.is_empty())
            .map(|s| clip_hard(s, 1000)),
        pending,
        previous_sessions,
        last_report,
        link_errors,
        instruction,
        done_at,
        no_auto_close,
        related,
    })
}

pub fn clean_ledger(raw: &Value) -> Ledger {
    let mut out = Ledger::default();
    let Some(obj) = raw.as_object() else {
        return out;
    };
    if let Some(sup) = obj.get("supervisor") {
        out.supervisor = clean_agent_value(sup, None);
    }
    if let Some(workers) = obj.get("workers").and_then(Value::as_object) {
        for (slug, w) in workers {
            if is_valid_worker_slug(slug)
                && let Some(cleaned) = clean_agent_value(w, Some(slug))
            {
                out.workers.insert(slug.clone(), cleaned);
            }
        }
    }
    if let Some(log) = obj.get("log").and_then(Value::as_array) {
        let start = log.len().saturating_sub(LEDGER_LOG_LIMIT);
        for item in &log[start..] {
            let Some(o) = item.as_object() else {
                continue;
            };
            let from = o.get("from").and_then(Value::as_str).unwrap_or("app");
            let from = if ["user", "supervisor", "worker", "app"].contains(&from) {
                from
            } else {
                "app"
            };
            let slug = o
                .get("slug")
                .and_then(Value::as_str)
                .filter(|s| is_valid_worker_slug(s))
                .map(str::to_owned);
            let kind = o.get("kind").and_then(Value::as_str).unwrap_or("event");
            let kind = if ["instruction", "report", "event", "error"].contains(&kind) {
                kind
            } else {
                "event"
            };
            let level = o
                .get("level")
                .and_then(Value::as_str)
                .filter(|l| LOG_LEVELS.contains(l))
                .map(str::to_owned);
            out.log.push(LogEntry {
                at: val_str(o.get("at"), 40),
                from: from.to_owned(),
                slug,
                kind: kind.to_owned(),
                level,
                message: val_str(o.get("message"), LEDGER_MESSAGE_LIMIT),
            });
        }
    }
    out
}

pub fn normalize_settings(input: &Value, base: &Settings) -> Result<Settings> {
    let mut s = base.clone();
    let Some(obj) = input.as_object() else {
        return Ok(s);
    };
    const ALLOWED: &[&str] = &[
        "execution",
        "supervisorModel",
        "workerModel",
        "permissionMode",
        "autoStartSupervisor",
        "supervisorKind",
        "workerKind",
        "codexPermission",
        "exitOnDone",
    ];
    for key in obj.keys() {
        if !ALLOWED.contains(&key.as_str()) {
            return Err(PluginError::expected(format!(
                "知らない設定です: {}",
                clip_hard(key, 40)
            )));
        }
    }
    for (key, target) in [
        ("supervisorModel", &mut s.supervisor_model),
        ("workerModel", &mut s.worker_model),
    ] {
        if let Some(v) = obj.get(key) {
            let Some(text) = v.as_str() else {
                return Err(PluginError::expected(
                    "モデル名は英数字と . _ - [ ] の 1〜64 文字です（空なら指定しません）",
                ));
            };
            if !text.is_empty() && !is_valid_model(text) {
                return Err(PluginError::expected(
                    "モデル名は英数字と . _ - [ ] の 1〜64 文字です（空なら指定しません）",
                ));
            }
            *target = text.to_owned();
        }
    }
    if let Some(v) = obj.get("execution") {
        let Some(exec) = v.as_str().filter(|e| matches!(*e, "server" | "operator")) else {
            return Err(PluginError::expected("起動先は server / operator です"));
        };
        s.execution = exec.to_owned();
    }
    if let Some(v) = obj.get("permissionMode") {
        let Some(mode) = v.as_str().filter(|m| PERMISSION_MODES.contains(m)) else {
            return Err(PluginError::expected(
                "権限のモードは default・acceptEdits・auto・plan のどれかです",
            ));
        };
        s.permission_mode = mode.to_owned();
    }
    for (key, target) in [
        ("supervisorKind", &mut s.supervisor_kind),
        ("workerKind", &mut s.worker_kind),
    ] {
        if let Some(v) = obj.get(key) {
            let Some(k) = v.as_str().filter(|k| AGENT_KINDS.contains(k)) else {
                return Err(PluginError::expected(format!(
                    "エージェントの種類は {} のどれかです",
                    AGENT_KINDS.join("・")
                )));
            };
            *target = k.to_owned();
        }
    }
    if let Some(v) = obj.get("codexPermission") {
        let Some(perm) = v.as_str().filter(|p| codex_permission_args(p).is_some()) else {
            return Err(PluginError::expected(
                "Codex の権限は read-only・workspace-write・workspace-write-never のどれかです",
            ));
        };
        s.codex_permission = perm.to_owned();
    }
    if let Some(v) = obj.get("exitOnDone") {
        let Some(b) = v.as_bool() else {
            return Err(PluginError::expected("完了時の終了は true か false です"));
        };
        s.exit_on_done = b;
    }
    if let Some(v) = obj.get("autoStartSupervisor") {
        let Some(b) = v.as_bool() else {
            return Err(PluginError::expected("自動起動は true か false です"));
        };
        s.auto_start_supervisor = b;
    }
    Ok(s)
}

// ---- State Directory & File I/O -----------------------------------------------------------------

/// Ensure `<root>/.soda/aidev/` exists without traversing symlinks.
pub async fn ensure_state_dir(root: &Path, create: bool) -> Result<Option<PathBuf>> {
    let real_root = fs::canonicalize(root)
        .await
        .map_err(|e| PluginError::internal(format!("PJ フォルダを確認できません: {e}")))?;
    let soda = real_root.join(".soda");
    let dir = soda.join("aidev");
    for p in [&soda, &dir] {
        match fs::symlink_metadata(p).await {
            Ok(meta) => {
                if meta.file_type().is_symlink() || !meta.file_type().is_dir() {
                    return Err(PluginError::expected(format!(
                        "{} がフォルダではない（またはシンボリックリンク）ため使えません",
                        p.display()
                    )));
                }
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => return Err(PluginError::internal(format!("台帳の確認エラー: {e}"))),
        }
    }
    if create {
        fs::create_dir_all(&dir)
            .await
            .map_err(|e| PluginError::internal(format!("台帳フォルダを作れません: {e}")))?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o700)).await;
        }
    }
    let real = match fs::canonicalize(&dir).await {
        Ok(p) => p,
        Err(e) if !create && e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(PluginError::internal(format!("台帳のパス解決エラー: {e}"))),
    };
    if !real.starts_with(&real_root) || real == real_root {
        return Err(PluginError::expected(
            "台帳の置き場所が PJ の外を指しています",
        ));
    }
    if create {
        let gitignore = real.join(".gitignore");
        let _ = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&gitignore)
            .await
            .map(|mut f| async move {
                let _ = f.write_all(b"*\n").await;
            });
        // Ensure .gitignore content is written if newly created
        if fs::symlink_metadata(&gitignore)
            .await
            .is_ok_and(|m| m.len() == 0)
        {
            let _ = fs::write(&gitignore, "*\n").await;
        }
    }
    Ok(Some(real))
}

async fn read_state_file(file: &Path) -> Result<Option<String>> {
    match fs::symlink_metadata(file).await {
        Ok(meta) => {
            if meta.file_type().is_symlink() || !meta.file_type().is_file() {
                return Err(PluginError::expected(format!(
                    "{} は通常のファイルではない（またはシンボリックリンク）ため使えません",
                    file.display()
                )));
            }
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(PluginError::internal(format!("台帳の読み込みエラー: {e}"))),
    }
    let text = fs::read_to_string(file)
        .await
        .map_err(|e| PluginError::internal(format!("台帳を読めません: {e}")))?;
    Ok(Some(text))
}

async fn atomic_write(file: &Path, text: &str) -> Result<()> {
    let suffix = Uuid::new_v4().simple().to_string();
    let tmp = file.with_file_name(format!(
        "{}.{}.{}.tmp",
        file.file_name().and_then(|s| s.to_str()).unwrap_or("state"),
        std::process::id(),
        &suffix[..8]
    ));
    let mut opts = fs::OpenOptions::new();
    opts.write(true).create_new(true);
    #[cfg(unix)]
    opts.mode(0o600);
    let mut handle = opts
        .open(&tmp)
        .await
        .map_err(|e| PluginError::internal(format!("一時ファイルを作れません: {e}")))?;
    if let Err(e) = handle.write_all(text.as_bytes()).await {
        let _ = fs::remove_file(&tmp).await;
        return Err(PluginError::internal(format!("書き込みエラー: {e}")));
    }
    let _ = handle.flush().await;
    drop(handle);
    if let Err(e) = fs::rename(&tmp, file).await {
        let _ = fs::remove_file(&tmp).await;
        return Err(PluginError::internal(format!("保存エラー: {e}")));
    }
    Ok(())
}

pub async fn read_ledger(root: &Path) -> Result<Ledger> {
    let Some(dir) = ensure_state_dir(root, false).await? else {
        return Ok(Ledger::default());
    };
    let file = dir.join("agents.json");
    let Some(text) = read_state_file(&file).await? else {
        return Ok(Ledger::default());
    };
    match serde_json::from_str::<Value>(&text) {
        Ok(val) => Ok(clean_ledger(&val)),
        Err(_) => {
            let corrupt = file.with_extension("json.corrupt");
            let _ = fs::rename(&file, corrupt).await;
            Ok(Ledger::default())
        }
    }
}

pub async fn load_settings(root: &Path) -> Settings {
    let Ok(Some(dir)) = ensure_state_dir(root, false).await else {
        return Settings::default();
    };
    let Ok(Some(text)) = read_state_file(&dir.join("settings.json")).await else {
        return Settings::default();
    };
    let Ok(val) = serde_json::from_str::<Value>(&text) else {
        return Settings::default();
    };
    normalize_settings(&val, &Settings::default()).unwrap_or_default()
}

pub fn push_log(ledger: &mut Ledger, now_epoch_ms: i64, mut entry: LogEntry) {
    entry.at = format_iso(now_epoch_ms);
    entry.message = clip_hard(&entry.message, LEDGER_MESSAGE_LIMIT);
    ledger.log.push(entry);
    if ledger.log.len() > LEDGER_LOG_LIMIT {
        let excess = ledger.log.len() - LEDGER_LOG_LIMIT;
        ledger.log.drain(0..excess);
    }
}

// ---- View Projection ----------------------------------------------------------------------------

pub fn agent_view(entry: &AgentEntry, panes: &[PaneInfo], now_epoch_ms: i64) -> AgentView {
    if entry.execution.as_deref() == Some("operator") {
        let t = entry.task_status.as_ref();
        let a = t.and_then(|s| s.agent.as_ref());
        let online = t.is_some_and(|s| s.connection == "online")
            && a.is_some_and(|ag| now_epoch_ms - ag.updated_at < 15_000);
        let waiting = t.is_some_and(|s| matches!(s.status.as_str(), "pending" | "claimed"));
        let alive = online
            && a.is_some_and(|ag| {
                matches!(
                    ag.state.as_str(),
                    "starting" | "idle" | "working" | "blocked"
                )
            });
        let status = if waiting {
            "starting".to_owned()
        } else if alive {
            a.map(|ag| ag.state.clone())
                .unwrap_or_else(|| "idle".to_owned())
        } else if t.is_some_and(|s| matches!(s.status.as_str(), "failed" | "rejected")) {
            "failed".to_owned()
        } else {
            "stopped".to_owned()
        };
        return AgentView {
            execution: entry.execution.clone(),
            request_id: entry.request_id.clone(),
            anchor_pane_id: entry.anchor_pane_id.clone(),
            task_status: entry.task_status.clone(),
            operator_waiting: Some(waiting),
            slug: entry.slug.clone(),
            name: entry.name.clone(),
            kind: entry.kind.clone(),
            session_id: entry.session_id.clone(),
            pane_id: entry.pane_id.clone(),
            tab_id: entry.tab_id.clone(),
            workspace_id: entry.workspace_id.clone(),
            model: entry.model.clone(),
            status,
            recorded_status: entry.status.clone(),
            agent_state: a.map(|ag| ag.state.clone()),
            alive,
            resumable: false,
            session_pending: false,
            pending: Vec::new(),
            previous_sessions: entry.previous_sessions.len(),
            done_at: entry.done_at.clone().filter(|s| !s.is_empty()),
            started_at: entry.started_at.clone(),
            resumed_at: entry.resumed_at.clone(),
            error: entry.error.clone(),
            last_report: entry.last_report.clone(),
            link_errors: entry.link_errors.clone(),
        };
    }

    let pane = panes.iter().find(|p| p.id == entry.pane_id);
    let alive = pane.is_some_and(|p| p.agent.as_deref() == Some(entry.kind.as_str()));
    let agent_state = if alive {
        Some(
            pane.and_then(|p| p.agent_state.clone())
                .unwrap_or_else(|| "unknown".to_owned()),
        )
    } else {
        None
    };
    let status = if alive {
        match agent_state.as_deref() {
            Some("working") => "working",
            Some("blocked") => "blocked",
            _ => "idle",
        }
    } else if entry.status == "failed" {
        "failed"
    } else {
        let ts = entry
            .resumed_at
            .as_deref()
            .filter(|s| !s.is_empty())
            .unwrap_or(&entry.started_at);
        if entry.status == "running"
            && parse_iso_ms(ts).is_some_and(|t| now_epoch_ms - t < STARTING_GRACE_MS)
        {
            "starting"
        } else {
            "stopped"
        }
    };
    let resumable = !alive
        && !entry.session_id.is_empty()
        && entry.status != "failed"
        && !entry.pending.iter().any(|p| p == "role");
    let session_pending = entry.session_id.is_empty() && entry.kind != "claude";
    AgentView {
        execution: None,
        request_id: None,
        anchor_pane_id: None,
        task_status: None,
        operator_waiting: None,
        slug: entry.slug.clone(),
        name: entry.name.clone(),
        kind: entry.kind.clone(),
        session_id: entry.session_id.clone(),
        pane_id: entry.pane_id.clone(),
        tab_id: entry.tab_id.clone(),
        workspace_id: entry.workspace_id.clone(),
        model: entry.model.clone(),
        status: status.to_owned(),
        recorded_status: entry.status.clone(),
        agent_state,
        alive,
        resumable,
        session_pending,
        pending: entry.pending.clone(),
        previous_sessions: entry.previous_sessions.len(),
        done_at: entry.done_at.clone().filter(|s| !s.is_empty()),
        started_at: entry.started_at.clone(),
        resumed_at: entry.resumed_at.clone(),
        error: entry.error.clone(),
        last_report: entry.last_report.clone(),
        link_errors: entry.link_errors.clone(),
    }
}

pub fn launch_args(
    settings: &Settings,
    kind: &str,
    session_id: &str,
    resume: bool,
    model: &str,
    root: &str,
) -> Vec<String> {
    if kind == "copilot" {
        let mut args = Vec::new();
        if resume {
            args.push(format!("--resume={session_id}"));
        }
        if !model.is_empty() {
            args.push("--model".to_owned());
            args.push(model.to_owned());
        }
        return args;
    }
    if kind == "bob" {
        return if resume {
            vec!["--resume".to_owned(), session_id.to_owned()]
        } else {
            Vec::new()
        };
    }
    if kind == "codex" {
        let mut common = vec!["-C".to_owned(), root.to_owned()];
        if !model.is_empty() {
            common.push("-m".to_owned());
            common.push(model.to_owned());
        }
        if let Some(perm) = codex_permission_args(&settings.codex_permission) {
            common.extend(perm.iter().map(|s| (*s).to_owned()));
        }
        if resume {
            let mut out = vec!["resume".to_owned(), session_id.to_owned()];
            out.extend(common);
            return out;
        }
        return common;
    }
    let mut args = vec![
        if resume { "--resume" } else { "--session-id" }.to_owned(),
        session_id.to_owned(),
    ];
    if !model.is_empty() {
        args.push("--model".to_owned());
        args.push(model.to_owned());
    }
    if !settings.permission_mode.is_empty() {
        args.push("--permission-mode".to_owned());
        args.push(settings.permission_mode.clone());
    }
    args
}

// ---- External Runners (sodactl & SDK task.*) ----------------------------------------------------

#[derive(Clone, Copy, Debug)]
pub struct SodaCallOptions {
    pub timeout_ms: u64,
    pub raw_max: usize,
}

impl Default for SodaCallOptions {
    fn default() -> Self {
        Self {
            timeout_ms: 45_000,
            raw_max: 2_000,
        }
    }
}

pub trait SodaRunner: Send + Sync {
    fn call<'a>(
        &'a self,
        root: &'a Path,
        args: Vec<String>,
        opts: SodaCallOptions,
    ) -> BoxFuture<'a, Result<Value>>;
}

pub struct RealSodaRunner;

impl SodaRunner for RealSodaRunner {
    fn call<'a>(
        &'a self,
        root: &'a Path,
        args: Vec<String>,
        opts: SodaCallOptions,
    ) -> BoxFuture<'a, Result<Value>> {
        Box::pin(async move {
            let url = std::env::var("SODA_SERVER_URL").unwrap_or_default();
            if url.is_empty() {
                return Err(PluginError::coded(
                    "no_server",
                    "sodactl の接続先サーバ（SODA_SERVER_URL）がありません",
                ));
            }
            let mut argv = Vec::with_capacity(args.len() + 2);
            if let Some(div) = args.iter().position(|a| a == "--") {
                argv.extend_from_slice(&args[..div]);
                argv.push("--url".to_owned());
                argv.push(url.clone());
                argv.extend_from_slice(&args[div..]);
            } else {
                argv.extend(args);
                argv.push("--url".to_owned());
                argv.push(url.clone());
            }

            let mut cmd = Command::new("sodactl");
            cmd.args(&argv).current_dir(root).kill_on_drop(true);
            cmd.env("SODACTL_URL", &url);
            cmd.env_remove("SODA_PANE_ID");
            cmd.env_remove("SODA_PANE_SOCKET");

            let output = match tokio::time::timeout(
                Duration::from_millis(opts.timeout_ms),
                cmd.output(),
            )
            .await
            {
                Ok(Ok(out)) => out,
                Ok(Err(e)) if e.kind() == std::io::ErrorKind::NotFound => {
                    return Err(PluginError::coded(
                        "sodactl_missing",
                        "sodactl が見つかりません（PATH を確かめてください）",
                    ));
                }
                Ok(Err(e)) => {
                    return Err(PluginError::coded(
                        "sodactl_failed",
                        format!("sodactl が失敗しました: {e}"),
                    ));
                }
                Err(_) => {
                    return Err(PluginError::coded(
                        "timeout",
                        "sodactl が時間内に終わりませんでした（操作が実行されたかは、状態を読んで確かめてください）",
                    ));
                }
            };

            if !output.status.success() {
                let stderr = String::from_utf8_lossy(&output.stderr);
                let mut code = "sodactl_failed".to_owned();
                let mut message = "sodactl が失敗しました".to_owned();
                if let Ok(val) = serde_json::from_str::<Value>(&stderr)
                    && let Some(err) = val.get("error").and_then(Value::as_object)
                    && let Some(c) = err.get("code").and_then(Value::as_str)
                {
                    code = clip_hard(c, 60);
                    if let Some(m) = err.get("message").and_then(Value::as_str)
                        && !m.is_empty()
                    {
                        message = clip_hard(m, 400);
                    }
                } else {
                    let trimmed = stderr.trim();
                    if !trimmed.is_empty() {
                        message = clip_hard(&format!("{message}: {trimmed}"), 400);
                    }
                }
                let lower = format!("{code} {message}").to_ascii_lowercase();
                if ["login", "auth", "unauthor", "forbidden", "session"]
                    .iter()
                    .any(|kw| lower.contains(kw))
                {
                    message.push_str(LOGIN_HINT);
                }
                return Err(PluginError::coded(code, message));
            }

            let stdout = String::from_utf8_lossy(&output.stdout);
            match serde_json::from_str::<Value>(&stdout) {
                Ok(val) => Ok(val),
                Err(_) => Ok(json!({ "raw": clip_hard(&stdout, opts.raw_max) })),
            }
        })
    }
}

pub trait TaskCaller: Send + Sync {
    fn call<'a>(&'a self, method: &'a str, params: Value) -> BoxFuture<'a, Result<Value>>;
}

// ---- AgentsManager ------------------------------------------------------------------------------

struct CachedKinds {
    at_ms: i64,
    value: AvailableKinds,
}

struct CachedRelated {
    at_ms: i64,
    map: HashMap<String, Vec<RelatedAgent>>,
}

struct FinishTry {
    count: u32,
    at_ms: i64,
}

struct TriggerMemo {
    at_ms: i64,
    value: Option<bool>,
}

#[derive(Clone)]
pub struct AgentsManager {
    soda: Arc<dyn SodaRunner>,
    task_caller: Option<Arc<dyn TaskCaller>>,
    clock: Arc<dyn Fn() -> i64 + Send + Sync>,
    ledger_locks: Arc<Mutex<HashMap<PathBuf, Arc<Mutex<()>>>>>,
    launching: Arc<Mutex<HashSet<PathBuf>>>,
    kinds_memo: Arc<Mutex<HashMap<PathBuf, CachedKinds>>>,
    related_cache: Arc<Mutex<HashMap<PathBuf, CachedRelated>>>,
    finish_tries: Arc<Mutex<HashMap<String, FinishTry>>>,
    trigger_memo: Arc<Mutex<HashMap<String, TriggerMemo>>>,
}

impl Default for AgentsManager {
    fn default() -> Self {
        Self::new(Arc::new(RealSodaRunner), None)
    }
}

impl AgentsManager {
    pub fn new(soda: Arc<dyn SodaRunner>, task_caller: Option<Arc<dyn TaskCaller>>) -> Self {
        Self {
            soda,
            task_caller,
            clock: Arc::new(now_ms),
            ledger_locks: Arc::new(Mutex::new(HashMap::new())),
            launching: Arc::new(Mutex::new(HashSet::new())),
            kinds_memo: Arc::new(Mutex::new(HashMap::new())),
            related_cache: Arc::new(Mutex::new(HashMap::new())),
            finish_tries: Arc::new(Mutex::new(HashMap::new())),
            trigger_memo: Arc::new(Mutex::new(HashMap::new())),
        }
    }

    pub fn with_clock(mut self, clock: Arc<dyn Fn() -> i64 + Send + Sync>) -> Self {
        self.clock = clock;
        self
    }

    fn now(&self) -> i64 {
        (self.clock)()
    }

    async fn ledger_lock(&self, root: &Path) -> Arc<Mutex<()>> {
        let mut map = self.ledger_locks.lock().await;
        map.entry(root.to_path_buf())
            .or_insert_with(|| Arc::new(Mutex::new(())))
            .clone()
    }

    pub async fn update_ledger<F, R>(&self, root: &Path, mutate: F) -> Result<R>
    where
        F: FnOnce(&mut Ledger) -> R,
    {
        let lock = self.ledger_lock(root).await;
        let _guard = lock.lock().await;
        let mut ledger = read_ledger(root).await?;
        let result = mutate(&mut ledger);
        if ledger.log.len() > LEDGER_LOG_LIMIT {
            let excess = ledger.log.len() - LEDGER_LOG_LIMIT;
            ledger.log.drain(0..excess);
        }
        let dir = ensure_state_dir(root, true)
            .await?
            .ok_or_else(|| PluginError::internal("台帳フォルダを作れません"))?;
        let target = dir.join("agents.json");
        let _ = read_state_file(&target).await?;
        let json = serde_json::to_string_pretty(&ledger)
            .map_err(|e| PluginError::internal(format!("台帳のシリアライズ失敗: {e}")))?;
        atomic_write(&target, &(json + "\n")).await?;
        Ok(result)
    }

    pub async fn note(&self, root: &Path, entry: LogEntry) {
        let now = self.now();
        let _ = self
            .update_ledger(root, move |l| push_log(l, now, entry))
            .await;
    }

    pub async fn save_settings(&self, root: &Path, input: &Value) -> Result<Settings> {
        let current = load_settings(root).await;
        let next = normalize_settings(input, &current)?;
        if next.execution == "operator"
            && (!LEGACY_KINDS.contains(&next.supervisor_kind.as_str())
                || !LEGACY_KINDS.contains(&next.worker_kind.as_str()))
        {
            return Err(PluginError::expected(
                "操作元のエージェントは Claude Code / Codex に対応しています",
            ));
        }
        if next.execution != "operator" {
            let kinds = self.available_kinds(root, Some(&next.execution)).await?;
            let obj = input.as_object();
            for (key, next_val, cur_val) in [
                (
                    "supervisorKind",
                    &next.supervisor_kind,
                    &current.supervisor_kind,
                ),
                ("workerKind", &next.worker_kind, &current.worker_kind),
            ] {
                if obj.is_some_and(|o| o.contains_key(key))
                    && next_val != cur_val
                    && !kinds.available.iter().any(|k| k == next_val)
                {
                    return Err(PluginError::expected(not_installed_message(next_val)));
                }
            }
        }
        let dir = ensure_state_dir(root, true)
            .await?
            .ok_or_else(|| PluginError::internal("設定フォルダを作れません"))?;
        let target = dir.join("settings.json");
        let _ = read_state_file(&target).await?;
        let json = serde_json::to_string_pretty(&next)
            .map_err(|e| PluginError::internal(format!("設定のシリアライズ失敗: {e}")))?;
        atomic_write(&target, &(json + "\n")).await?;
        Ok(next)
    }

    pub async fn available_kinds(
        &self,
        root: &Path,
        execution_override: Option<&str>,
    ) -> Result<AvailableKinds> {
        let execution = match execution_override {
            Some(e) => e.to_owned(),
            None => load_settings(root).await.execution,
        };
        if execution == "operator" {
            let Some(tc) = &self.task_caller else {
                return Ok(AvailableKinds {
                    operator: None,
                    legacy: None,
                    unreadable: Some(true),
                    reason: Some("操作元の担当APIに対応したSodashitsuが必要です".to_owned()),
                    available: Vec::new(),
                    details: BTreeMap::new(),
                });
            };
            let reply = tc
                .call("task.kinds", json!({ "execution": "operator" }))
                .await?;
            let available: Vec<String> = reply
                .get("kinds")
                .and_then(Value::as_array)
                .map(|arr| {
                    arr.iter()
                        .filter(|k| k.get("available").and_then(Value::as_bool) == Some(true))
                        .filter_map(|k| k.get("kind").and_then(Value::as_str).map(str::to_owned))
                        .collect()
                })
                .unwrap_or_default();
            return Ok(AvailableKinds {
                operator: Some(true),
                legacy: None,
                unreadable: None,
                reason: None,
                available,
                details: BTreeMap::new(),
            });
        }

        let now = self.now();
        {
            let memo = self.kinds_memo.lock().await;
            if let Some(hit) = memo.get(root)
                && now - hit.at_ms < INTEGRATIONS_TTL_MS
            {
                return Ok(hit.value.clone());
            }
        }

        let value = match self
            .soda
            .call(
                root,
                vec![
                    "agent".to_owned(),
                    "integrations".to_owned(),
                    "--json".to_owned(),
                ],
                SodaCallOptions {
                    timeout_ms: 20_000,
                    raw_max: 2_000,
                },
            )
            .await
        {
            Ok(res) => {
                if let Some(agents_map) = res.get("agents").and_then(Value::as_object) {
                    let mut details = BTreeMap::new();
                    let mut available = Vec::new();
                    for &kind in AGENT_KINDS {
                        let a = agents_map.get(kind);
                        let detail = KindDetail {
                            installed: a.and_then(|v| v.get("installed")).and_then(Value::as_bool)
                                == Some(true),
                            needs_update: a
                                .and_then(|v| v.get("needsUpdate"))
                                .and_then(Value::as_bool)
                                == Some(true),
                            cli_detected: a
                                .and_then(|v| v.get("cliDetected"))
                                .and_then(Value::as_bool)
                                == Some(true),
                        };
                        if detail.installed {
                            available.push(kind.to_owned());
                        }
                        details.insert(kind.to_owned(), detail);
                    }
                    AvailableKinds {
                        operator: None,
                        legacy: Some(false),
                        unreadable: None,
                        reason: None,
                        available,
                        details,
                    }
                } else {
                    fallback_kinds(false, Some("agents がありません".to_owned()))
                }
            }
            Err(e) => {
                if e.code.as_deref() == Some("not_found") {
                    fallback_kinds(true, None)
                } else {
                    fallback_kinds(false, Some(clip_hard(&e.message, 200)))
                }
            }
        };

        self.kinds_memo.lock().await.insert(
            root.to_path_buf(),
            CachedKinds {
                at_ms: now,
                value: value.clone(),
            },
        );
        Ok(value)
    }

    async fn acquire_launch_lock(&self, root: &Path) -> Result<LaunchGuard> {
        let mut set = self.launching.lock().await;
        if !set.insert(root.to_path_buf()) {
            return Err(PluginError::expected(
                "別の起動・再開の操作が実行中です。終わってからやり直してください",
            ));
        }
        Ok(LaunchGuard {
            set: self.launching.clone(),
            root: root.to_path_buf(),
        })
    }

    async fn write_prompt_file(&self, root: &Path, kind: &str, content: &str) -> Result<PathBuf> {
        let base = ensure_state_dir(root, true)
            .await?
            .ok_or_else(|| PluginError::internal("台帳フォルダを作れません"))?;
        let dir = base.join("prompts");
        match fs::symlink_metadata(&dir).await {
            Ok(meta) => {
                if meta.file_type().is_symlink() || !meta.file_type().is_dir() {
                    return Err(PluginError::expected(format!(
                        "{} はフォルダではない（またはシンボリックリンク）ため使えません",
                        dir.display()
                    )));
                }
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => return Err(PluginError::internal(format!("prompts 確認エラー: {e}"))),
        }
        fs::create_dir_all(&dir)
            .await
            .map_err(|e| PluginError::internal(format!("prompts フォルダを作れません: {e}")))?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o700)).await;
        }
        let real_dir = fs::canonicalize(&dir)
            .await
            .map_err(|e| PluginError::internal(format!("prompts パス解決エラー: {e}")))?;
        if !real_dir.starts_with(&base) || real_dir == base {
            return Err(PluginError::expected(
                "役割の文面の置き場所が PJ の外を指しています",
            ));
        }
        let safe_kind: String = kind
            .chars()
            .map(|c| {
                if c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-') {
                    c
                } else {
                    '_'
                }
            })
            .collect();
        let stem = format!("{safe_kind}-{}", compact_stamp(self.now()));
        for i in 0..=20 {
            let name = if i == 0 {
                format!("{stem}.md")
            } else {
                format!("{stem}-{i}.md")
            };
            let file = real_dir.join(name);
            let mut opts = fs::OpenOptions::new();
            opts.write(true).create_new(true);
            #[cfg(unix)]
            opts.mode(0o600);
            match opts.open(&file).await {
                Ok(mut f) => {
                    f.write_all(content.as_bytes())
                        .await
                        .map_err(|e| PluginError::internal(format!("役割ファイル書込失敗: {e}")))?;
                    let _ = f.flush().await;
                    return Ok(file);
                }
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists && i < 20 => continue,
                Err(e) => {
                    return Err(PluginError::internal(format!("役割ファイル作成失敗: {e}")));
                }
            }
        }
        Err(PluginError::internal("役割ファイルを作成できませんでした"))
    }

    async fn place_pane(
        &self,
        root: &Path,
        ctx: &OpContext,
        prefer_pane_id: Option<&str>,
        label: &str,
        extra_tab_ids: &[String],
    ) -> Result<(String, String)> {
        if let Some(pref) = prefer_pane_id
            && !pref.is_empty()
            && let Some(p) = ctx.panes.iter().find(|x| x.id == pref)
            && !p.virtual_pane
            && p.agent.is_none()
        {
            let tab = if p.tab_id.is_empty() {
                ctx.tab_id.clone()
            } else {
                p.tab_id.clone()
            };
            return Ok((p.id.clone(), tab));
        }
        let snap = self
            .soda
            .call(
                root,
                vec!["snapshot".to_owned()],
                SodaCallOptions::default(),
            )
            .await?;
        let snap_panes = snap
            .get("panes")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        let tab_panes: Vec<&Value> = snap_panes
            .iter()
            .filter(|p| {
                p.get("tabId").and_then(Value::as_str) == Some(ctx.tab_id.as_str())
                    && p.get("virtual").and_then(Value::as_bool) != Some(true)
            })
            .collect();
        let is_free = |p: &&Value| {
            p.get("agent").is_none_or(Value::is_null)
                && p.get("busy").and_then(Value::as_bool) != Some(true)
                && matches!(
                    p.get("status").and_then(Value::as_str),
                    None | Some("running")
                )
        };
        if let Some(free) = tab_panes.iter().find(|p| is_free(p))
            && let Some(id) = free.get("id").and_then(Value::as_str)
        {
            return Ok((id.to_owned(), ctx.tab_id.clone()));
        }
        if tab_panes.is_empty() {
            return Err(PluginError::expected(
                "アプリのタブに作業ターミナルがありません",
            ));
        }
        if tab_panes.len() >= MAX_TAB_PANES {
            for tab_id in extra_tab_ids {
                let extra_panes: Vec<&Value> = snap_panes
                    .iter()
                    .filter(|p| {
                        p.get("tabId").and_then(Value::as_str) == Some(tab_id.as_str())
                            && p.get("virtual").and_then(Value::as_bool) != Some(true)
                    })
                    .collect();
                if extra_panes.is_empty() {
                    continue;
                }
                if let Some(spare) = extra_panes.iter().find(|p| is_free(p))
                    && let Some(id) = spare.get("id").and_then(Value::as_str)
                {
                    return Ok((id.to_owned(), tab_id.clone()));
                }
                let direction = if extra_panes.len() % 2 == 1 {
                    "right"
                } else {
                    "down"
                };
                if let Some(last_id) = extra_panes
                    .last()
                    .and_then(|p| p.get("id"))
                    .and_then(Value::as_str)
                {
                    let split = self
                        .soda
                        .call(
                            root,
                            vec![
                                "pane".to_owned(),
                                "split".to_owned(),
                                last_id.to_owned(),
                                "--direction".to_owned(),
                                direction.to_owned(),
                            ],
                            SodaCallOptions::default(),
                        )
                        .await?;
                    if let Some(pane) = split.get("pane")
                        && let Some(id) = pane.get("id").and_then(Value::as_str)
                        && pane.get("tabId").and_then(Value::as_str) == Some(tab_id.as_str())
                        && pane.get("virtual").and_then(Value::as_bool) != Some(true)
                    {
                        return Ok((id.to_owned(), tab_id.clone()));
                    }
                }
            }
            let tab_label = clip_hard(&format!("aidev:{label}"), 30);
            let made = self
                .soda
                .call(
                    root,
                    vec![
                        "tab".to_owned(),
                        "create".to_owned(),
                        "--workspace".to_owned(),
                        ctx.workspace_id.clone(),
                        "--label".to_owned(),
                        tab_label,
                    ],
                    SodaCallOptions::default(),
                )
                .await?;
            let tab_id = made
                .get("tab")
                .and_then(|t| t.get("id"))
                .and_then(Value::as_str);
            let pane = made.get("pane");
            let pane_id = pane.and_then(|p| p.get("id")).and_then(Value::as_str);
            if let (Some(tid), Some(pid), Some(p)) = (tab_id, pane_id, pane)
                && p.get("tabId").and_then(Value::as_str) == Some(tid)
                && p.get("virtual").and_then(Value::as_bool) != Some(true)
            {
                return Ok((pid.to_owned(), tid.to_owned()));
            }
            return Err(PluginError::expected("新しい端末タブを確認できません"));
        }
        let direction = if tab_panes.len() % 2 == 1 {
            "right"
        } else {
            "down"
        };
        let last_id = tab_panes
            .last()
            .and_then(|p| p.get("id"))
            .and_then(Value::as_str)
            .ok_or_else(|| PluginError::expected("新しい作業ターミナルを確認できません"))?;
        let made = self
            .soda
            .call(
                root,
                vec![
                    "pane".to_owned(),
                    "split".to_owned(),
                    last_id.to_owned(),
                    "--direction".to_owned(),
                    direction.to_owned(),
                ],
                SodaCallOptions::default(),
            )
            .await?;
        if let Some(pane) = made.get("pane")
            && let Some(id) = pane.get("id").and_then(Value::as_str)
            && pane.get("tabId").and_then(Value::as_str) == Some(ctx.tab_id.as_str())
            && pane.get("virtual").and_then(Value::as_bool) != Some(true)
        {
            return Ok((id.to_owned(), ctx.tab_id.clone()));
        }
        Err(PluginError::expected(
            "新しい作業ターミナルを確認できません",
        ))
    }

    async fn start_agent_cli(
        &self,
        root: &Path,
        name: &str,
        kind: &str,
        pane_id: &str,
        extra_args: &[String],
    ) -> Result<Value> {
        let mut args = vec![
            "agent".to_owned(),
            "start".to_owned(),
            name.to_owned(),
            "--kind".to_owned(),
            kind.to_owned(),
            "--pane".to_owned(),
            pane_id.to_owned(),
            "--timeout".to_owned(),
            "60000".to_owned(),
            "--".to_owned(),
        ];
        args.extend(extra_args.iter().cloned());
        let res = self
            .soda
            .call(
                root,
                args,
                SodaCallOptions {
                    timeout_ms: 90_000,
                    raw_max: 2_000,
                },
            )
            .await?;
        let agent = if res
            .get("agent")
            .and_then(|a| a.get("instanceId"))
            .and_then(Value::as_str)
            .is_some()
        {
            res["agent"].clone()
        } else {
            self.soda
                .call(
                    root,
                    vec!["agent".to_owned(), "get".to_owned(), pane_id.to_owned()],
                    SodaCallOptions::default(),
                )
                .await?
                .get("agent")
                .cloned()
                .unwrap_or(Value::Null)
        };
        let valid = agent.get("paneId").and_then(Value::as_str) == Some(pane_id)
            && agent.get("instanceId").and_then(Value::as_str).is_some()
            && agent.get("tabId").and_then(Value::as_str).is_some()
            && agent
                .get("kind")
                .and_then(Value::as_str)
                .is_none_or(|k| k == kind);
        if !valid {
            return Err(PluginError::expected(
                "起動後のエージェントを確認できません",
            ));
        }
        Ok(agent)
    }

    async fn bind_agent(&self, root: &Path, entry: &AgentEntry) -> Result<Value> {
        let mut agent = self
            .soda
            .call(
                root,
                vec!["agent".to_owned(), "get".to_owned(), entry.pane_id.clone()],
                SodaCallOptions::default(),
            )
            .await?
            .get("agent")
            .cloned()
            .unwrap_or(Value::Null);
        let ok = agent.get("paneId").and_then(Value::as_str) == Some(entry.pane_id.as_str())
            && agent
                .get("kind")
                .and_then(Value::as_str)
                .is_none_or(|k| k == entry.kind);
        if !ok {
            return Err(PluginError::expected(
                "エージェントが見つかりません（入れ替わった可能性があります）",
            ));
        }
        if agent.get("name").and_then(Value::as_str) != Some(entry.name.as_str()) {
            let renamed = self
                .soda
                .call(
                    root,
                    vec![
                        "agent".to_owned(),
                        "rename".to_owned(),
                        entry.pane_id.clone(),
                        entry.name.clone(),
                    ],
                    SodaCallOptions::default(),
                )
                .await?;
            if let Some(a) = renamed.get("agent")
                && !a.is_null()
            {
                agent = a.clone();
            }
        }
        if agent.get("instanceId").and_then(Value::as_str).is_none()
            || agent.get("tabId").and_then(Value::as_str).is_none()
        {
            return Err(PluginError::expected(
                "エージェントの識別子を確認できません",
            ));
        }
        Ok(agent)
    }

    async fn send_prompt(
        &self,
        root: &Path,
        entry: &AgentEntry,
        text: &str,
        known: Option<&Value>,
    ) -> Result<Value> {
        if entry.execution.as_deref() == Some("operator") {
            let tc = self
                .task_caller
                .as_ref()
                .ok_or_else(|| PluginError::expected("操作元への追加指示に対応していません"))?;
            let file = self
                .write_prompt_file(root, "operator-instruction", text)
                .await?;
            let real_root = fs::canonicalize(root)
                .await
                .unwrap_or_else(|_| root.to_path_buf());
            let rel = file
                .strip_prefix(&real_root)
                .unwrap_or(&file)
                .to_string_lossy()
                .replace('\\', "/");
            return tc
                .call(
                    "task.prompt",
                    json!({
                        "paneId": entry.anchor_pane_id.as_deref().unwrap_or(""),
                        "requestId": entry.request_id.as_deref().unwrap_or(""),
                        "taskFile": rel,
                    }),
                )
                .await;
        }
        let owned;
        let agent = match known {
            Some(a) => a,
            None => {
                owned = self.bind_agent(root, entry).await?;
                &owned
            }
        };
        let expect = json!({
            "paneId": entry.pane_id,
            "instanceId": agent["instanceId"],
            "tabId": agent["tabId"],
            "projectDir": root.to_string_lossy(),
            "name": entry.name,
        });
        self.soda
            .call(
                root,
                vec![
                    "agent".to_owned(),
                    "prompt".to_owned(),
                    entry.name.clone(),
                    guard_dash(text),
                    "--expect".to_owned(),
                    expect.to_string(),
                ],
                SodaCallOptions {
                    timeout_ms: 60_000,
                    raw_max: 2_000,
                },
            )
            .await
    }

    async fn refresh_operator(&self, root: &Path, entry: &mut AgentEntry) -> Result<()> {
        let tc = self
            .task_caller
            .as_ref()
            .ok_or_else(|| PluginError::expected("操作元の担当APIに対応していません"))?;
        match tc
            .call(
                "task.status",
                json!({
                    "paneId": entry.anchor_pane_id.as_deref().unwrap_or(""),
                    "requestId": entry.request_id.as_deref().unwrap_or(""),
                }),
            )
            .await
        {
            Ok(val) => {
                entry.task_status = parse_operator_task_status(&val);
                entry.error = None;
            }
            Err(e) => {
                entry.task_status = Some(OperatorTaskStatus {
                    status: "failed".to_owned(),
                    connection: String::new(),
                    agent: None,
                    instruction: None,
                });
                entry.error = Some(format!(
                    "担当の状態を取得できません。操作元で確認してください: {}",
                    clip_hard(&e.message, 300)
                ));
            }
        }
        let slug = entry.slug.clone();
        let req_id = entry.request_id.clone();
        let task_status = entry.task_status.clone();
        let err = entry.error.clone();
        let _ = self
            .update_ledger(root, move |l| {
                let saved = match slug.as_deref() {
                    Some(s) => l.workers.get_mut(s),
                    None => l.supervisor.as_mut(),
                };
                if let Some(saved) = saved
                    && saved.request_id == req_id
                {
                    saved.task_status = task_status;
                    saved.error = err;
                }
            })
            .await;
        Ok(())
    }

    async fn alive_supervisor(
        &self,
        root: &Path,
        ctx: &OpContext,
    ) -> Result<(AgentEntry, AgentView)> {
        let mut sup = read_ledger(root).await?.supervisor.ok_or_else(|| {
            PluginError::expected("監督が動いていません。先に監督を起動（または再開）してください")
        })?;
        if sup.execution.as_deref() == Some("operator") {
            self.refresh_operator(root, &mut sup).await?;
        }
        let view = agent_view(&sup, &ctx.panes, self.now());
        if !view.alive {
            return Err(PluginError::expected(
                "監督が動いていません。先に監督を起動（または再開）してください",
            ));
        }
        Ok((sup, view))
    }

    async fn link_worker(
        &self,
        root: &Path,
        worker_pane: &str,
        supervisor_pane: &str,
        slug: &str,
    ) -> Vec<String> {
        let specs: Vec<(&str, Vec<String>)> = vec![
            (
                "監督",
                vec![
                    "graph",
                    "link",
                    "add",
                    worker_pane,
                    supervisor_pane,
                    "--kind",
                    "supervise",
                    "--json",
                ]
                .into_iter()
                .map(str::to_owned)
                .collect(),
            ),
            (
                "承認の代理",
                vec![
                    "graph",
                    "link",
                    "add",
                    worker_pane,
                    supervisor_pane,
                    "--kind",
                    "approval",
                    "--mode",
                    "notify",
                    "--limit",
                    "100",
                    "--json",
                ]
                .into_iter()
                .map(str::to_owned)
                .collect(),
            ),
            (
                "トリガ",
                vec![
                    "graph".to_owned(),
                    "link".to_owned(),
                    "add".to_owned(),
                    worker_pane.to_owned(),
                    supervisor_pane.to_owned(),
                    "--kind".to_owned(),
                    "trigger".to_owned(),
                    "--on".to_owned(),
                    "done".to_owned(),
                    format!("--prompt={}", trigger_prompt(slug)),
                    "--output".to_owned(),
                    "60".to_owned(),
                    "--when-busy".to_owned(),
                    "wait".to_owned(),
                    "--limit".to_owned(),
                    "100".to_owned(),
                    "--json".to_owned(),
                ],
            ),
        ];
        let mut errors = Vec::new();
        for (label, args) in specs {
            if let Err(e) = self.soda.call(root, args, SodaCallOptions::default()).await {
                errors.push(format!("{label}の線: {}", e.message));
            }
        }
        errors
    }

    async fn finish_pending(
        &self,
        root: &Path,
        ctx: &OpContext,
        slug: Option<&str>,
        known: Option<&Value>,
    ) -> Result<(Vec<String>, Vec<String>)> {
        let ledger = read_ledger(root).await?;
        let entry = match slug {
            Some(s) => ledger.workers.get(s),
            None => ledger.supervisor.as_ref(),
        };
        let Some(entry) = entry else {
            return Ok((Vec::new(), Vec::new()));
        };
        if entry.pending.is_empty() {
            return Ok((Vec::new(), Vec::new()));
        }
        let mut warnings = Vec::new();
        let mut left: HashSet<String> = entry.pending.iter().cloned().collect();
        let root_str = root.to_string_lossy().to_string();

        if left.contains("role") || left.contains("note") {
            let prompt_res: Result<String> = async {
                if left.contains("role") {
                    let content = match slug {
                        Some(s) => worker_prompt(
                            &root_str,
                            &ctx.tab_id,
                            s,
                            ledger
                                .supervisor
                                .as_ref()
                                .map(|sup| sup.name.as_str())
                                .unwrap_or(""),
                            entry.instruction.as_deref().unwrap_or(""),
                        ),
                        None => supervisor_prompt(&root_str, &ctx.tab_id),
                    };
                    let kind_label = match slug {
                        Some(s) => format!("worker-{s}"),
                        None => "supervisor".to_owned(),
                    };
                    let file = self.write_prompt_file(root, &kind_label, &content).await?;
                    let role = match slug {
                        Some(s) => format!("作業 {s} の担当"),
                        None => "監督".to_owned(),
                    };
                    Ok(read_file_instruction(&file.to_string_lossy(), &role))
                } else {
                    Ok(match slug {
                        Some(s) => worker_resume_note(s, &ctx.tab_id),
                        None => supervisor_resume_note(&ctx.tab_id),
                    })
                }
            }
            .await;

            match prompt_res {
                Ok(text) => match self.send_prompt(root, entry, &text, known).await {
                    Ok(_) => {
                        left.remove("role");
                        left.remove("note");
                    }
                    Err(e) => warnings.push(format!("役割の送信に失敗しました: {}", e.message)),
                },
                Err(e) => warnings.push(format!("役割の送信に失敗しました: {}", e.message)),
            }
        }

        let mut link_errors: Option<Vec<String>> = None;
        if left.contains("links") {
            if let (Some(sup), Some(s)) = (ledger.supervisor.as_ref(), slug)
                && agent_view(sup, &ctx.panes, self.now()).alive
            {
                let errs = self
                    .link_worker(root, &entry.pane_id, &sup.pane_id, s)
                    .await;
                warnings.extend(errs.iter().cloned());
                link_errors = Some(errs);
                left.remove("links");
            } else {
                warnings.push(
                    "監督が動いていないため、線は結べませんでした（監督が動けば仕上げます）"
                        .to_owned(),
                );
            }
        }

        let remaining: Vec<String> = PENDING_KINDS
            .iter()
            .filter(|k| left.contains(**k))
            .map(|k| (*k).to_owned())
            .collect();
        let entry_pane = entry.pane_id.clone();
        let slug_owned = slug.map(str::to_owned);
        let rem_clone = remaining.clone();
        let warn_clone = warnings.clone();
        let now = self.now();
        self.update_ledger(root, move |l| {
            let target = match slug_owned.as_deref() {
                Some(s) => l.workers.get_mut(s),
                None => l.supervisor.as_mut(),
            };
            if let Some(t) = target
                && t.pane_id == entry_pane
            {
                t.pending = rem_clone;
                if let Some(errs) = link_errors {
                    t.link_errors = Some(errs.into_iter().take(5).collect());
                }
                for w in warn_clone {
                    push_log(
                        l,
                        now,
                        LogEntry {
                            at: String::new(),
                            from: "app".to_owned(),
                            slug: slug_owned.clone(),
                            kind: "error".to_owned(),
                            level: None,
                            message: w,
                        },
                    );
                }
            }
        })
        .await?;
        Ok((warnings, remaining))
    }

    pub async fn finish_all(&self, root: &Path, ctx: &OpContext) -> Result<usize> {
        if self.launching.lock().await.contains(root) {
            return Ok(0);
        }
        let ledger = read_ledger(root).await?;
        let mut entries: Vec<(Option<String>, AgentEntry)> = Vec::new();
        if let Some(sup) = ledger.supervisor {
            entries.push((None, sup));
        }
        for (slug, w) in ledger.workers {
            entries.push((Some(slug), w));
        }
        let mut n = 0usize;
        for (slug, entry) in entries {
            if entry.pending.is_empty() {
                continue;
            }
            let view = agent_view(&entry, &ctx.panes, self.now());
            if !view.alive || view.status != "idle" {
                continue;
            }
            let key = format!(
                "{}|{}|{}",
                root.display(),
                slug.as_deref().unwrap_or(""),
                entry.pane_id
            );
            let now = self.now();
            {
                let mut tries = self.finish_tries.lock().await;
                let rec = tries.entry(key).or_insert(FinishTry { count: 0, at_ms: 0 });
                if rec.count >= FINISH_MAX_TRIES || now - rec.at_ms < FINISH_GAP_MS {
                    continue;
                }
                rec.count += 1;
                rec.at_ms = now;
            }
            let (_, remaining) = self
                .finish_pending(root, ctx, slug.as_deref(), None)
                .await?;
            if remaining.is_empty() {
                n += 1;
                let label = match slug.as_deref() {
                    Some(s) => format!("担当 {s}"),
                    None => "監督".to_owned(),
                };
                self.note(
                    root,
                    LogEntry {
                        at: String::new(),
                        from: "app".to_owned(),
                        slug,
                        kind: "event".to_owned(),
                        level: None,
                        message: format!("{label}の起動の仕上げを行いました"),
                    },
                )
                .await;
            }
        }
        Ok(n)
    }

    async fn record_after_failure(
        &self,
        root: &Path,
        role: &str,
        slug: Option<&str>,
        entry: AgentEntry,
        error: &PluginError,
        resume: bool,
    ) {
        let code = error.code.as_deref().unwrap_or("");
        let blocked = code == "agent_not_ready";
        let lost = resume && RESUME_LOST.contains(&code);
        let orphan = !resume && !entry.pane_id.is_empty() && ORPHAN_CODES.contains(&code);
        let message = clip_hard(&error.message, 1000);
        let role_owned = role.to_owned();
        let slug_owned = slug.map(str::to_owned);
        let err_msg = error.message.clone();
        let now = self.now();

        let _ = self
            .update_ledger(root, move |l| {
                let prev = match slug_owned.as_deref() {
                    Some(s) => l.workers.get(s).cloned(),
                    None => l.supervisor.clone(),
                };
                let next = if blocked {
                    AgentEntry {
                        status: "blocked".to_owned(),
                        error: Some(message),
                        ..entry
                    }
                } else if lost && let Some(mut p) = prev {
                    p.status = "failed".to_owned();
                    p.error = Some(format!(
                        "会話を再開できませんでした（{message}）。「新しい会話で始める」を使ってください"
                    ));
                    p
                } else if orphan {
                    AgentEntry {
                        status: "failed".to_owned(),
                        error: Some(message),
                        ..entry
                    }
                } else if let Some(mut p) = prev
                    && !p.session_id.is_empty()
                {
                    p.error = Some(message);
                    p
                } else {
                    AgentEntry {
                        status: "failed".to_owned(),
                        error: Some(message),
                        ..entry
                    }
                };
                match slug_owned.as_deref() {
                    Some(s) => {
                        l.workers.insert(s.to_owned(), next);
                    }
                    None => l.supervisor = Some(next),
                }
                push_log(
                    l,
                    now,
                    LogEntry {
                        at: String::new(),
                        from: "app".to_owned(),
                        slug: slug_owned,
                        kind: "error".to_owned(),
                        level: None,
                        message: format!(
                            "{role_owned}の{}: {err_msg}",
                            if resume { "再開" } else { "起動" }
                        ),
                    },
                );
            })
            .await;
    }

    async fn launch_server(
        &self,
        root: &Path,
        ctx: &OpContext,
        slug: Option<&str>,
        resume: bool,
        model: &str,
        want_kind: &str,
        instruction: &str,
    ) -> Result<Value> {
        let is_worker = slug.is_some();
        let role_label = match slug {
            Some(s) => format!("担当 {s}"),
            None => "監督".to_owned(),
        };
        if is_worker {
            self.alive_supervisor(root, ctx).await?;
        }
        let settings = load_settings(root).await;
        let ledger = read_ledger(root).await?;
        let prev = match slug {
            Some(s) => ledger.workers.get(s),
            None => ledger.supervisor.as_ref(),
        };
        let kind = if resume {
            prev.map(|p| p.kind.clone())
                .unwrap_or_else(|| "claude".to_owned())
        } else if !want_kind.is_empty() {
            want_kind.to_owned()
        } else if is_worker {
            settings.worker_kind.clone()
        } else {
            settings.supervisor_kind.clone()
        };
        if !resume {
            let kinds = self.available_kinds(root, None).await?;
            if !kinds.available.iter().any(|k| k == &kind) {
                return Err(PluginError::expected(not_installed_message(&kind)));
            }
        }
        let session_id = if resume {
            prev.map(|p| p.session_id.clone()).unwrap_or_default()
        } else if kind == "claude" {
            Uuid::new_v4().to_string()
        } else {
            String::new()
        };
        let root_str = root.to_string_lossy().to_string();
        let name = match slug {
            Some(s) => worker_name(&root_str, s),
            None => supervisor_name(&root_str),
        };
        let use_model = if !model.is_empty() {
            model.to_owned()
        } else if is_worker {
            settings.worker_model.clone()
        } else {
            settings.supervisor_model.clone()
        };
        let mut previous_sessions = prev
            .map(|p| p.previous_sessions.clone())
            .unwrap_or_default();
        if !resume
            && let Some(p) = prev
            && !p.session_id.is_empty()
            && !p.pending.iter().any(|k| k == "role")
        {
            previous_sessions.insert(
                0,
                PreviousSession {
                    session_id: p.session_id.clone(),
                    kind: p.kind.clone(),
                    ended_at: format_iso(self.now()),
                },
            );
        }
        previous_sessions.truncate(PREVIOUS_SESSIONS_MAX);

        let now_iso = format_iso(self.now());
        let mut pending = vec![if resume { "note" } else { "role" }.to_owned()];
        if is_worker {
            pending.push("links".to_owned());
        }
        let base = AgentEntry {
            execution: None,
            request_id: None,
            anchor_pane_id: None,
            task_status: None,
            slug: slug.map(str::to_owned),
            name: name.clone(),
            kind: kind.clone(),
            session_id: session_id.clone(),
            pane_id: String::new(),
            tab_id: String::new(),
            workspace_id: ctx.workspace_id.clone(),
            model: use_model.clone(),
            started_at: if resume
                && let Some(p) = prev
                && !p.started_at.is_empty()
            {
                p.started_at.clone()
            } else {
                now_iso.clone()
            },
            resumed_at: if resume { Some(now_iso) } else { None },
            status: "running".to_owned(),
            error: None,
            pending,
            previous_sessions,
            last_report: if is_worker {
                Some(if resume {
                    prev.and_then(|p| p.last_report.clone()).flatten()
                } else {
                    None
                })
            } else {
                None
            },
            link_errors: if is_worker { Some(Vec::new()) } else { None },
            instruction: if is_worker {
                Some(if resume {
                    prev.and_then(|p| p.instruction.clone()).unwrap_or_default()
                } else {
                    instruction.to_owned()
                })
            } else {
                None
            },
            done_at: if is_worker { Some(String::new()) } else { None },
            no_auto_close: if is_worker { Some(false) } else { None },
            related: if is_worker {
                Some(if resume {
                    prev.and_then(|p| p.related.clone()).unwrap_or_default()
                } else {
                    Vec::new()
                })
            } else {
                None
            },
        };

        let mut extra_tabs: Vec<String> = Vec::new();
        let mut seen_tabs = HashSet::new();
        for w in ledger.workers.values() {
            if !w.tab_id.is_empty() && w.tab_id != ctx.tab_id && seen_tabs.insert(w.tab_id.clone())
            {
                extra_tabs.push(w.tab_id.clone());
            }
        }
        extra_tabs.reverse();

        let place = self
            .place_pane(
                root,
                ctx,
                prev.map(|p| p.pane_id.as_str()),
                slug.unwrap_or("sup"),
                &extra_tabs,
            )
            .await;

        let (pane_id, tab_id) = match place {
            Ok(pair) => pair,
            Err(e) => {
                self.record_after_failure(root, &role_label, slug, base, &e, resume)
                    .await;
                return Err(e);
            }
        };

        let args = launch_args(&settings, &kind, &session_id, resume, &use_model, &root_str);
        let mut started_late = false;
        let agent = match self
            .start_agent_cli(root, &name, &kind, &pane_id, &args)
            .await
        {
            Ok(a) => a,
            Err(e) => {
                let mut recovered = None;
                if e.code.as_deref() == Some("timeout")
                    && let Ok(res) = self
                        .soda
                        .call(
                            root,
                            vec!["agent".to_owned(), "get".to_owned(), pane_id.clone()],
                            SodaCallOptions::default(),
                        )
                        .await
                    && let Some(got) = res.get("agent")
                    && got.get("paneId").and_then(Value::as_str) == Some(pane_id.as_str())
                    && got.get("name").and_then(Value::as_str) == Some(name.as_str())
                    && got.get("instanceId").and_then(Value::as_str).is_some()
                    && got.get("tabId").and_then(Value::as_str).is_some()
                    && got
                        .get("kind")
                        .and_then(Value::as_str)
                        .is_none_or(|k| k == kind)
                {
                    recovered = Some(got.clone());
                    started_late = true;
                }
                if let Some(a) = recovered {
                    a
                } else {
                    let mut failed_entry = base;
                    failed_entry.pane_id = pane_id;
                    failed_entry.tab_id = tab_id;
                    self.record_after_failure(
                        root,
                        &role_label,
                        slug,
                        failed_entry.clone(),
                        &e,
                        resume,
                    )
                    .await;
                    if e.code.as_deref() == Some("agent_not_ready") {
                        failed_entry.status = "blocked".to_owned();
                        let view = agent_view(&failed_entry, &ctx.panes, self.now());
                        let mut out = Map::new();
                        out.insert("status".to_owned(), json!("blocked"));
                        if let Some(s) = slug {
                            out.insert("slug".to_owned(), json!(s));
                            out.insert("worker".to_owned(), serde_json::to_value(view).unwrap());
                        } else {
                            out.insert(
                                "supervisor".to_owned(),
                                serde_json::to_value(view).unwrap(),
                            );
                        }
                        out.insert(
                            "message".to_owned(),
                            json!("エージェントが確認（信頼・承認など）を待っています。端末で答えてください（答えた後に［起動］を押し直すと、役割と線が届きます）。"),
                        );
                        return Ok(Value::Object(out));
                    }
                    return Err(e);
                }
            }
        };

        let mut entry = base;
        entry.pane_id = pane_id.clone();
        entry.tab_id = tab_id;
        entry.status = "running".to_owned();
        entry.error = None;
        let entry_clone = entry.clone();
        let slug_owned = slug.map(str::to_owned);
        let role_owned = role_label.clone();
        let name_clone = name.clone();
        let now = self.now();
        self.update_ledger(root, move |l| {
            match slug_owned.as_deref() {
                Some(s) => {
                    l.workers.insert(s.to_owned(), entry_clone);
                }
                None => l.supervisor = Some(entry_clone),
            }
            push_log(
                l,
                now,
                LogEntry {
                    at: String::new(),
                    from: "app".to_owned(),
                    slug: slug_owned,
                    kind: "event".to_owned(),
                    level: None,
                    message: format!(
                        "{role_owned}を{}しました（{name_clone}）",
                        if resume { "再開" } else { "起動" }
                    ),
                },
            );
        })
        .await?;

        let warnings = if started_late {
            vec!["起動に時間がかかっています。待機になったら、役割（と線）を届けます".to_owned()]
        } else {
            self.finish_pending(root, ctx, slug, Some(&agent)).await?.0
        };
        if session_id.is_empty() {
            let _ = self.capture_sessions(root).await;
        }
        let fresh = read_ledger(root).await?;
        let mut live_panes: Vec<PaneInfo> = ctx
            .panes
            .iter()
            .filter(|p| p.id != pane_id)
            .cloned()
            .collect();
        live_panes.push(PaneInfo {
            id: pane_id,
            agent: Some(kind),
            agent_state: Some("idle".to_owned()),
            ..PaneInfo::default()
        });
        let saved = match slug {
            Some(s) => fresh.workers.get(s).unwrap_or(&entry),
            None => fresh.supervisor.as_ref().unwrap_or(&entry),
        };
        let view = agent_view(saved, &live_panes, self.now());
        let mut out = Map::new();
        out.insert(
            "status".to_owned(),
            json!(if resume { "resumed" } else { "started" }),
        );
        if let Some(s) = slug {
            out.insert("slug".to_owned(), json!(s));
            out.insert("worker".to_owned(), serde_json::to_value(view).unwrap());
        } else {
            out.insert("supervisor".to_owned(), serde_json::to_value(view).unwrap());
        }
        if !warnings.is_empty() {
            out.insert("warnings".to_owned(), json!(warnings));
        }
        Ok(Value::Object(out))
    }

    async fn launch_operator(
        &self,
        root: &Path,
        ctx: &OpContext,
        slug: Option<&str>,
        instruction: &str,
        want_kind: &str,
        model: &str,
        fresh: bool,
    ) -> Result<Value> {
        let tc = self.task_caller.as_ref().ok_or_else(|| {
            PluginError::expected("操作元の担当APIに対応したSodashitsuとagent-start許可が必要です")
        })?;
        let settings = load_settings(root).await;
        let ledger = read_ledger(root).await?;
        let prev = match slug {
            Some(s) => ledger.workers.get(s).cloned(),
            None => ledger.supervisor.clone(),
        };
        let kind = if !want_kind.is_empty() {
            want_kind.to_owned()
        } else if slug.is_some() {
            settings.worker_kind.clone()
        } else {
            settings.supervisor_kind.clone()
        };
        if !LEGACY_KINDS.contains(&kind.as_str()) {
            return Err(PluginError::expected(
                "操作元は Claude Code / Codex のみ対応しています",
            ));
        }
        let configured_model = if slug.is_some() {
            &settings.worker_model
        } else {
            &settings.supervisor_model
        };
        if !model.is_empty() || !configured_model.is_empty() {
            return Err(PluginError::expected(
                "操作元モードのモデルは起動後に操作元の担当で選んでください。モデル指定を空にしてください",
            ));
        }
        if let Some(mut p) = prev
            && p.execution.as_deref() == Some("operator")
        {
            self.refresh_operator(root, &mut p).await?;
            let view = agent_view(&p, &[], self.now());
            if view.alive || view.operator_waiting == Some(true) {
                let mut out = Map::new();
                out.insert("status".to_owned(), json!("already"));
                out.insert(
                    "message".to_owned(),
                    json!("操作元で起動を確認してください"),
                );
                out.insert(
                    if slug.is_some() {
                        "worker"
                    } else {
                        "supervisor"
                    }
                    .to_owned(),
                    serde_json::to_value(view).unwrap(),
                );
                return Ok(Value::Object(out));
            }
            if !fresh {
                return Err(PluginError::expected(
                    "操作元の担当が停止または切断されています。操作元で確認し、新しい会話で始めるを選んでください",
                ));
            }
        }
        if slug.is_some() {
            self.alive_supervisor(root, ctx).await?;
        }
        let root_str = root.to_string_lossy().to_string();
        let role = match slug {
            Some(s) => format!("作業 {s} の担当"),
            None => "aidev の監督".to_owned(),
        };
        let content = operator_prompt(&root_str, slug, instruction);
        let prompt_kind = match slug {
            Some(s) => format!("operator-{s}"),
            None => "operator-supervisor".to_owned(),
        };
        let file = self.write_prompt_file(root, &prompt_kind, &content).await?;
        let real_root = fs::canonicalize(root)
            .await
            .unwrap_or_else(|_| root.to_path_buf());
        let rel = file
            .strip_prefix(&real_root)
            .unwrap_or(&file)
            .to_string_lossy()
            .replace('\\', "/");
        let result = tc
            .call(
                "task.start",
                json!({
                    "paneId": ctx.pane_id,
                    "execution": "operator",
                    "kind": kind,
                    "taskFile": rel,
                }),
            )
            .await?;
        let request_id = result
            .get("requestId")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_owned();
        let name = match slug {
            Some(s) => worker_name(&root_str, s),
            None => supervisor_name(&root_str),
        };
        let entry = AgentEntry {
            execution: Some("operator".to_owned()),
            request_id: Some(if is_valid_uuid(&request_id) {
                request_id
            } else {
                String::new()
            }),
            anchor_pane_id: Some(ctx.pane_id.clone()),
            task_status: parse_operator_task_status(&result),
            slug: slug.map(str::to_owned),
            name,
            kind,
            session_id: String::new(),
            pane_id: String::new(),
            tab_id: ctx.tab_id.clone(),
            workspace_id: ctx.workspace_id.clone(),
            model: String::new(),
            started_at: format_iso(self.now()),
            resumed_at: None,
            status: "running".to_owned(),
            error: None,
            pending: Vec::new(),
            previous_sessions: Vec::new(),
            last_report: slug.map(|_| None),
            link_errors: slug.map(|_| Vec::new()),
            instruction: slug.map(|_| instruction.to_owned()),
            done_at: slug.map(|_| String::new()),
            no_auto_close: slug.map(|_| true),
            related: slug.map(|_| Vec::new()),
        };
        let entry_clone = entry.clone();
        let slug_owned = slug.map(str::to_owned);
        let now = self.now();
        self.update_ledger(root, move |l| {
            match slug_owned.as_deref() {
                Some(s) => {
                    l.workers.insert(s.to_owned(), entry_clone);
                }
                None => l.supervisor = Some(entry_clone),
            }
            push_log(
                l,
                now,
                LogEntry {
                    at: String::new(),
                    from: "app".to_owned(),
                    slug: slug_owned,
                    kind: "event".to_owned(),
                    level: None,
                    message: format!("{role}の起動を操作元へ依頼しました"),
                },
            );
        })
        .await?;
        let view = agent_view(&entry, &[], self.now());
        let mut out = Map::new();
        out.insert("status".to_owned(), json!("pending"));
        out.insert(
            "message".to_owned(),
            json!("操作元の画面で起動要求を確認してください"),
        );
        out.insert(
            if slug.is_some() {
                "worker"
            } else {
                "supervisor"
            }
            .to_owned(),
            serde_json::to_value(view).unwrap(),
        );
        Ok(Value::Object(out))
    }

    async fn already_or_finish(
        &self,
        root: &Path,
        ctx: &OpContext,
        slug: Option<&str>,
        view: &AgentView,
        label: &str,
    ) -> Result<Map<String, Value>> {
        let mut out = Map::new();
        if let Some(s) = slug {
            out.insert("slug".to_owned(), json!(s));
        }
        if !view.pending.is_empty() && view.status == "idle" {
            let (warnings, remaining) = self.finish_pending(root, ctx, slug, None).await?;
            out.insert("status".to_owned(), json!("finished"));
            out.insert(
                "message".to_owned(),
                json!(if remaining.is_empty() {
                    format!("{label}の役割（と線）を届けました")
                } else {
                    format!("{label}の仕上げは一部残っています")
                }),
            );
            if !warnings.is_empty() {
                out.insert("warnings".to_owned(), json!(warnings));
            }
            return Ok(out);
        }
        out.insert("status".to_owned(), json!("already"));
        if !view.pending.is_empty() {
            out.insert(
                "message".to_owned(),
                json!(format!(
                    "{label}は確認待ち・作業中です。端末で答えてから、もう一度押してください（役割と線が未送信です）"
                )),
            );
        } else {
            out.insert(
                "message".to_owned(),
                json!(format!("{label}はすでに動いています")),
            );
        }
        Ok(out)
    }

    // ---- Public Operations ----------------------------------------------------------------------

    pub async fn start_supervisor(
        &self,
        root: &Path,
        ctx: &OpContext,
        kind: &str,
        model: &str,
        fresh: bool,
    ) -> Result<Value> {
        let _guard = self.acquire_launch_lock(root).await?;
        let mut prev = read_ledger(root).await?.supervisor;
        if let Some(p) = prev.as_mut()
            && p.execution.as_deref() == Some("operator")
        {
            self.refresh_operator(root, p).await?;
        }
        let view = prev.as_ref().map(|p| agent_view(p, &ctx.panes, self.now()));
        if let Some(v) = &view {
            if v.alive {
                let mut out = self.already_or_finish(root, ctx, None, v, "監督").await?;
                out.insert("supervisor".to_owned(), serde_json::to_value(v).unwrap());
                return Ok(Value::Object(out));
            }
            if v.resumable && !fresh {
                return Err(PluginError::expected(
                    "再開できる会話があります。「監督を再開」を使うか、「新しい会話で始める」を選んでください",
                ));
            }
        }
        if load_settings(root).await.execution == "operator" {
            return self
                .launch_operator(root, ctx, None, "", kind, model, fresh)
                .await;
        }
        self.launch_server(root, ctx, None, false, model, kind, "")
            .await
    }

    pub async fn resume_supervisor(&self, root: &Path, ctx: &OpContext) -> Result<Value> {
        let _guard = self.acquire_launch_lock(root).await?;
        let mut prev = read_ledger(root).await?.supervisor;
        if let Some(p) = prev.as_mut()
            && p.execution.as_deref() == Some("operator")
        {
            self.refresh_operator(root, p).await?;
        }
        let view = prev.as_ref().map(|p| agent_view(p, &ctx.panes, self.now()));
        if let Some(v) = &view
            && v.alive
        {
            let mut out = self.already_or_finish(root, ctx, None, v, "監督").await?;
            out.insert("supervisor".to_owned(), serde_json::to_value(v).unwrap());
            return Ok(Value::Object(out));
        }
        if let Some(why) = no_resume_reason("監督", view.as_ref()) {
            return Err(PluginError::expected(why));
        }
        self.launch_server(root, ctx, None, true, "", "", "").await
    }

    pub async fn prompt_supervisor(
        &self,
        root: &Path,
        ctx: &OpContext,
        text: &str,
        source: &str,
    ) -> Result<Value> {
        let (entry, _) = self.alive_supervisor(root, ctx).await?;
        self.send_prompt(root, &entry, text, None).await?;
        self.note(
            root,
            if source == "ui" {
                LogEntry {
                    at: String::new(),
                    from: "user".to_owned(),
                    slug: None,
                    kind: "instruction".to_owned(),
                    level: None,
                    message: text.to_owned(),
                }
            } else {
                LogEntry {
                    at: String::new(),
                    from: "app".to_owned(),
                    slug: None,
                    kind: "instruction".to_owned(),
                    level: None,
                    message: format!("[CLI から] {text}"),
                }
            },
        )
        .await;
        if entry.execution.as_deref() == Some("operator") {
            Ok(json!({
                "status": "pending",
                "message": "追加指示を受け付けました。担当の待機時に送信します"
            }))
        } else {
            Ok(json!({ "status": "sent" }))
        }
    }

    pub async fn start_worker(
        &self,
        root: &Path,
        ctx: &OpContext,
        slug: &str,
        instruction: &str,
        kind: &str,
        model: &str,
        fresh: bool,
    ) -> Result<Value> {
        let _guard = self.acquire_launch_lock(root).await?;
        let mut prev = read_ledger(root).await?.workers.remove(slug);
        if let Some(p) = prev.as_mut()
            && p.execution.as_deref() == Some("operator")
        {
            self.refresh_operator(root, p).await?;
        }
        let view = prev.as_ref().map(|p| agent_view(p, &ctx.panes, self.now()));
        if let Some(v) = &view {
            if v.alive {
                let mut out = self
                    .already_or_finish(root, ctx, Some(slug), v, &format!("作業 {slug} の担当"))
                    .await?;
                out.insert("worker".to_owned(), serde_json::to_value(v).unwrap());
                return Ok(Value::Object(out));
            }
            if v.resumable && !fresh {
                return Err(PluginError::expected(format!(
                    "作業 {slug} の担当は再開できる会話があります。再開（worker-resume）を使うか、「新しい会話で始める」（fresh:true）を選んでください"
                )));
            }
        }
        if load_settings(root).await.execution == "operator" {
            return self
                .launch_operator(root, ctx, Some(slug), instruction, kind, model, fresh)
                .await;
        }
        self.launch_server(root, ctx, Some(slug), false, model, kind, instruction)
            .await
    }

    pub async fn resume_worker(&self, root: &Path, ctx: &OpContext, slug: &str) -> Result<Value> {
        let _guard = self.acquire_launch_lock(root).await?;
        let mut prev = read_ledger(root).await?.workers.remove(slug);
        if let Some(p) = prev.as_mut()
            && p.execution.as_deref() == Some("operator")
        {
            self.refresh_operator(root, p).await?;
        }
        let view = prev.as_ref().map(|p| agent_view(p, &ctx.panes, self.now()));
        if let Some(v) = &view
            && v.alive
        {
            let mut out = self
                .already_or_finish(root, ctx, Some(slug), v, &format!("作業 {slug} の担当"))
                .await?;
            out.insert("worker".to_owned(), serde_json::to_value(v).unwrap());
            return Ok(Value::Object(out));
        }
        if let Some(why) = no_resume_reason(&format!("作業 {slug} の担当"), view.as_ref()) {
            return Err(PluginError::expected(why));
        }
        self.launch_server(root, ctx, Some(slug), true, "", "", "")
            .await
    }

    pub async fn prompt_worker(
        &self,
        root: &Path,
        ctx: &OpContext,
        slug: &str,
        text: &str,
        source: &str,
    ) -> Result<Value> {
        let mut w = read_ledger(root)
            .await?
            .workers
            .remove(slug)
            .ok_or_else(|| {
                PluginError::expected(format!("作業 {slug} の担当の記録がありません"))
            })?;
        if w.execution.as_deref() == Some("operator") {
            self.refresh_operator(root, &mut w).await?;
        }
        if !agent_view(&w, &ctx.panes, self.now()).alive {
            return Err(PluginError::expected(format!(
                "作業 {slug} の担当は動いていません。再開（worker-resume）を使ってください"
            )));
        }
        self.send_prompt(root, &w, text, None).await?;
        let slug_owned = slug.to_owned();
        self.update_ledger(root, move |l| {
            if let Some(worker) = l.workers.get_mut(&slug_owned) {
                worker.done_at = Some(String::new());
            }
        })
        .await?;
        self.note(
            root,
            LogEntry {
                at: String::new(),
                from: if source == "ui" { "user" } else { "supervisor" }.to_owned(),
                slug: Some(slug.to_owned()),
                kind: "instruction".to_owned(),
                level: None,
                message: text.to_owned(),
            },
        )
        .await;
        if w.execution.as_deref() == Some("operator") {
            Ok(json!({
                "status": "pending",
                "slug": slug,
                "message": "追加指示を受け付けました。担当の待機時に送信します"
            }))
        } else {
            Ok(json!({ "status": "sent", "slug": slug }))
        }
    }

    pub async fn report_worker(
        &self,
        root: &Path,
        ctx: &OpContext,
        slug: &str,
        status: &str,
        message: &str,
    ) -> Result<Value> {
        let settings = load_settings(root).await;
        let slug_owned = slug.to_owned();
        let status_owned = status.to_owned();
        let msg_owned = message.to_owned();
        let now = self.now();
        let found = self
            .update_ledger(root, move |l| {
                let Some(w) = l.workers.get_mut(&slug_owned) else {
                    return false;
                };
                w.last_report = Some(Some(WorkerReportRecord {
                    status: status_owned.clone(),
                    message: clip_hard(&msg_owned, LEDGER_MESSAGE_LIMIT),
                    at: format_iso(now),
                }));
                if status_owned == "done" && settings.exit_on_done && w.no_auto_close != Some(true)
                {
                    w.done_at = Some(format_iso(now));
                } else if status_owned != "done" {
                    w.done_at = Some(String::new());
                }
                push_log(
                    l,
                    now,
                    LogEntry {
                        at: String::new(),
                        from: "worker".to_owned(),
                        slug: Some(slug_owned),
                        kind: "report".to_owned(),
                        level: None,
                        message: format!("[{status_owned}] {msg_owned}"),
                    },
                );
                true
            })
            .await?;
        if !found {
            return Err(PluginError::expected(format!(
                "作業 {slug} の担当の記録がありません"
            )));
        }
        let mut relayed: Option<bool> = None;
        if RELAYED.contains(&status) {
            match self.alive_supervisor(root, ctx).await {
                Ok((entry, _)) => {
                    let relay_text = format!("[aidev 担当 {slug} の報告: {status}] {message}");
                    match self.send_prompt(root, &entry, &relay_text, None).await {
                        Ok(_) => relayed = Some(true),
                        Err(e) => {
                            relayed = Some(false);
                            self.note(
                                root,
                                LogEntry {
                                    at: String::new(),
                                    from: "app".to_owned(),
                                    slug: Some(slug.to_owned()),
                                    kind: "error".to_owned(),
                                    level: None,
                                    message: format!("監督への中継に失敗しました: {}", e.message),
                                },
                            )
                            .await;
                        }
                    }
                }
                Err(e) => {
                    relayed = Some(false);
                    self.note(
                        root,
                        LogEntry {
                            at: String::new(),
                            from: "app".to_owned(),
                            slug: Some(slug.to_owned()),
                            kind: "error".to_owned(),
                            level: None,
                            message: format!("監督への中継に失敗しました: {}", e.message),
                        },
                    )
                    .await;
                }
            }
        }
        Ok(json!({ "status": "recorded", "slug": slug, "relayed": relayed }))
    }

    pub async fn report(&self, root: &Path, message: &str, level: &str) -> Result<Value> {
        let now = self.now();
        let msg = message.to_owned();
        let lvl = level.to_owned();
        self.update_ledger(root, move |l| {
            push_log(
                l,
                now,
                LogEntry {
                    at: String::new(),
                    from: "supervisor".to_owned(),
                    slug: None,
                    kind: "report".to_owned(),
                    level: Some(lvl),
                    message: msg,
                },
            );
        })
        .await?;
        Ok(json!({ "status": "recorded" }))
    }

    pub async fn overview(
        &self,
        root: &Path,
        panes: &[PaneInfo],
        log_limit: usize,
    ) -> Result<AgentsOverview> {
        let (ledger, settings, kinds) = tokio::join!(
            read_ledger(root),
            load_settings(root),
            self.available_kinds(root, None),
        );
        let mut ledger = ledger?;
        let kinds = kinds?;
        if let Some(sup) = ledger.supervisor.as_mut()
            && sup.execution.as_deref() == Some("operator")
        {
            self.refresh_operator(root, sup).await?;
        }
        for w in ledger.workers.values_mut() {
            if w.execution.as_deref() == Some("operator") {
                self.refresh_operator(root, w).await?;
            }
        }
        let now = self.now();
        let supervisor = ledger
            .supervisor
            .as_ref()
            .map(|s| agent_view(s, panes, now));
        let workers = ledger
            .workers
            .values()
            .map(|w| agent_view(w, panes, now))
            .collect();
        let start = ledger.log.len().saturating_sub(log_limit);
        let mut log = ledger.log[start..].to_vec();
        log.reverse();
        Ok(AgentsOverview {
            kinds,
            supervisor,
            workers,
            settings,
            log,
        })
    }

    pub async fn log_list(&self, root: &Path, limit: usize) -> Result<Value> {
        let ledger = read_ledger(root).await?;
        let start = ledger.log.len().saturating_sub(limit);
        let mut log = ledger.log[start..].to_vec();
        log.reverse();
        Ok(json!({ "log": log }))
    }

    // ---- Related Agents -------------------------------------------------------------------------

    pub async fn related(
        &self,
        root: &Path,
        panes: &[PaneInfo],
        force: bool,
    ) -> Result<HashMap<String, Vec<RelatedAgent>>> {
        let now = self.now();
        if !force {
            let cache = self.related_cache.lock().await;
            if let Some(hit) = cache.get(root)
                && now - hit.at_ms < RELATED_TTL_MS
            {
                return Ok(hit.map.clone());
            }
        }
        let ledger = read_ledger(root).await?;
        let workers: Vec<&AgentEntry> = ledger
            .workers
            .values()
            .filter(|w| w.execution.as_deref() != Some("operator"))
            .collect();
        let mut map = HashMap::new();
        if !workers.is_empty() {
            let links = self
                .soda
                .call(
                    root,
                    vec!["graph".to_owned(), "show".to_owned(), "--json".to_owned()],
                    SodaCallOptions {
                        timeout_ms: 20_000,
                        raw_max: 2_000,
                    },
                )
                .await
                .ok()
                .and_then(|v| v.get("graph")?.get("links")?.as_array().cloned())
                .unwrap_or_default();
            let mut children: HashMap<String, Vec<String>> = HashMap::new();
            for l in &links {
                let kind = l.get("kind").and_then(Value::as_str).unwrap_or("");
                if kind != "supervise" && kind != "approval" {
                    continue;
                }
                let parent = l
                    .get("to")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .trim_start_matches("local:")
                    .to_owned();
                let child = l
                    .get("from")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .trim_start_matches("local:")
                    .to_owned();
                children.entry(parent).or_default().push(child);
            }
            let mut reserved: HashSet<String> = HashSet::new();
            if let Some(sup) = &ledger.supervisor
                && !sup.pane_id.is_empty()
            {
                reserved.insert(sup.pane_id.clone());
            }
            for w in &workers {
                if !w.pane_id.is_empty() {
                    reserved.insert(w.pane_id.clone());
                }
            }
            let by_id: HashMap<&str, &PaneInfo> =
                panes.iter().map(|p| (p.id.as_str(), p)).collect();
            for w in workers {
                let slug = w.slug.clone().unwrap_or_default();
                let mut seen: HashSet<String> = HashSet::new();
                seen.insert(w.pane_id.clone());
                let mut out = Vec::new();
                let mut frontier = vec![w.pane_id.clone()];
                for depth in 1..=RELATED_DEPTH {
                    if frontier.is_empty() {
                        break;
                    }
                    let mut next = Vec::new();
                    for parent in frontier {
                        if let Some(kids) = children.get(&parent) {
                            for child in kids {
                                if seen.contains(child) || reserved.contains(child) {
                                    continue;
                                }
                                seen.insert(child.clone());
                                next.push(child.clone());
                                if let Some(pane) = by_id.get(child.as_str())
                                    && let Some(agent_kind) = &pane.agent
                                {
                                    out.push(RelatedAgent {
                                        slug: slug.clone(),
                                        pane_id: child.clone(),
                                        kind: agent_kind.clone(),
                                        status: pane_status(pane).to_owned(),
                                        label: clip_hard(&pane.label, 60),
                                        depth,
                                        registered: false,
                                    });
                                }
                            }
                        }
                    }
                    frontier = next;
                }
                if let Some(rel_ids) = &w.related {
                    for id in rel_ids {
                        if let Some(pane) = by_id.get(id.as_str())
                            && let Some(agent_kind) = &pane.agent
                            && !seen.contains(id)
                            && !reserved.contains(id)
                        {
                            seen.insert(id.clone());
                            out.push(RelatedAgent {
                                slug: slug.clone(),
                                pane_id: id.clone(),
                                kind: agent_kind.clone(),
                                status: pane_status(pane).to_owned(),
                                label: clip_hard(&pane.label, 60),
                                depth: 1,
                                registered: true,
                            });
                        }
                    }
                }
                map.insert(slug, out);
            }
        }
        self.related_cache.lock().await.insert(
            root.to_path_buf(),
            CachedRelated {
                at_ms: now,
                map: map.clone(),
            },
        );
        Ok(map)
    }

    pub async fn register_related(
        &self,
        root: &Path,
        ctx: &OpContext,
        slug: &str,
        pane_id: &str,
    ) -> Result<Value> {
        let known = read_ledger(root).await?;
        let worker = known.workers.get(slug).ok_or_else(|| {
            PluginError::expected(format!("作業 {slug} の担当の記録がありません"))
        })?;
        if worker.execution.as_deref() == Some("operator") {
            return Err(PluginError::expected(
                "操作元の担当は接続先のグラフに登録できません",
            ));
        }
        if pane_id == worker.pane_id
            || known
                .supervisor
                .as_ref()
                .is_some_and(|s| s.pane_id == pane_id)
        {
            return Err(PluginError::expected("担当・監督自身は登録できません"));
        }
        let pane = ctx
            .panes
            .iter()
            .find(|p| p.id == pane_id)
            .filter(|p| p.agent.is_some())
            .ok_or_else(|| PluginError::expected("その pane にエージェントが居ません"))?;
        let root_str = root.to_string_lossy();
        if pane.project_dir != root_str
            && !ctx
                .panes
                .iter()
                .any(|p| p.id == pane_id && p.workspace_id == ctx.workspace_id)
        {
            return Err(PluginError::expected("この PJ の pane ではありません"));
        }
        let links = self
            .soda
            .call(
                root,
                vec!["graph".to_owned(), "show".to_owned(), "--json".to_owned()],
                SodaCallOptions {
                    timeout_ms: 20_000,
                    raw_max: 2_000,
                },
            )
            .await
            .map_err(|e| {
                PluginError::expected(format!(
                    "グラフを読めないため、登録を確かめられません（{}）",
                    e.message
                ))
            })?
            .get("graph")
            .and_then(|g| g.get("links"))
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        let mut down: HashSet<String> = HashSet::new();
        down.insert(worker.pane_id.clone());
        for _ in 0..6 {
            for l in &links {
                let kind = l.get("kind").and_then(Value::as_str).unwrap_or("");
                if kind == "supervise" || kind == "approval" {
                    let to = l
                        .get("to")
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .trim_start_matches("local:");
                    if down.contains(to) {
                        let from = l
                            .get("from")
                            .and_then(Value::as_str)
                            .unwrap_or("")
                            .trim_start_matches("local:")
                            .to_owned();
                        down.insert(from);
                    }
                }
            }
        }
        if !down.contains(pane_id) {
            return Err(PluginError::expected(
                "その pane は、担当の pane から線で連なっていません（担当が自分の pane から起こしたものだけ登録できます）",
            ));
        }

        let slug_owned = slug.to_owned();
        let pane_owned = pane_id.to_owned();
        let agent_kind = pane.agent.clone().unwrap_or_default();
        let now = self.now();
        let status = self
            .update_ledger(root, move |l| {
                let sup_pane = l.supervisor.as_ref().map(|s| s.pane_id.clone());
                let Some(w) = l.workers.get_mut(&slug_owned) else {
                    return "missing";
                };
                if pane_owned == w.pane_id || sup_pane.as_deref() == Some(pane_owned.as_str()) {
                    return "self";
                }
                let rel = w.related.get_or_insert_with(Vec::new);
                if !rel.iter().any(|id| id == &pane_owned) {
                    rel.push(pane_owned.clone());
                }
                if rel.len() > 16 {
                    let excess = rel.len() - 16;
                    rel.drain(0..excess);
                }
                push_log(
                    l,
                    now,
                    LogEntry {
                        at: String::new(),
                        from: "worker".to_owned(),
                        slug: Some(slug_owned),
                        kind: "event".to_owned(),
                        level: None,
                        message: format!(
                            "関連するエージェントを登録しました（{}・{agent_kind}）",
                            clip_hard(&pane_owned, 8)
                        ),
                    },
                );
                "ok"
            })
            .await?;
        match status {
            "missing" => {
                return Err(PluginError::expected(format!(
                    "作業 {slug} の担当の記録がありません"
                )));
            }
            "self" => return Err(PluginError::expected("担当・監督自身は登録できません")),
            _ => {}
        }
        self.related_cache.lock().await.remove(root);
        Ok(json!({ "status": "recorded", "slug": slug, "paneId": pane_id }))
    }

    async fn verify_related_target(
        &self,
        root: &Path,
        ctx: &OpContext,
        slug: &str,
        pane_id: &str,
    ) -> Result<bool> {
        let ledger = read_ledger(root).await?;
        let w = ledger.workers.get(slug).ok_or_else(|| {
            PluginError::expected(format!("作業 {slug} の担当の記録がありません"))
        })?;
        if w.execution.as_deref() == Some("operator") {
            return Err(PluginError::expected(
                "操作元の担当への指示は worker-prompt、画面は操作元の作業ペインを使ってください",
            ));
        }
        if pane_id == w.pane_id {
            return Ok(true);
        }
        let rel = self.related(root, &ctx.panes, true).await?;
        let found = rel
            .get(slug)
            .is_some_and(|list| list.iter().any(|a| a.pane_id == pane_id));
        if !found {
            return Err(PluginError::expected(format!(
                "その pane は作業 {slug} の関連するエージェントではありません"
            )));
        }
        Ok(false)
    }

    pub async fn prompt_related(
        &self,
        root: &Path,
        ctx: &OpContext,
        slug: &str,
        pane_id: &str,
        text: &str,
        source: &str,
    ) -> Result<Value> {
        let is_worker_itself = self.verify_related_target(root, ctx, slug, pane_id).await?;
        let agent = self
            .soda
            .call(
                root,
                vec!["agent".to_owned(), "get".to_owned(), pane_id.to_owned()],
                SodaCallOptions::default(),
            )
            .await?
            .get("agent")
            .cloned()
            .unwrap_or(Value::Null);
        if agent.get("paneId").and_then(Value::as_str) != Some(pane_id) {
            return Err(PluginError::expected(
                "エージェントが見つかりません（入れ替わった可能性があります）",
            ));
        }
        let mut args = vec![
            "agent".to_owned(),
            "prompt".to_owned(),
            pane_id.to_owned(),
            guard_dash(text),
        ];
        if let (Some(name), Some(instance_id), Some(tab_id)) = (
            agent.get("name").and_then(Value::as_str),
            agent.get("instanceId").and_then(Value::as_str),
            agent.get("tabId").and_then(Value::as_str),
        ) {
            let expect = json!({
                "paneId": pane_id,
                "instanceId": instance_id,
                "tabId": tab_id,
                "projectDir": root.to_string_lossy(),
                "name": name,
            });
            args.push("--expect".to_owned());
            args.push(expect.to_string());
        }
        self.soda
            .call(
                root,
                args,
                SodaCallOptions {
                    timeout_ms: 60_000,
                    raw_max: 2_000,
                },
            )
            .await?;
        if is_worker_itself {
            let slug_owned = slug.to_owned();
            let pane_owned = pane_id.to_owned();
            self.update_ledger(root, move |l| {
                if let Some(w) = l.workers.get_mut(&slug_owned)
                    && w.pane_id == pane_owned
                {
                    w.done_at = Some(String::new());
                }
            })
            .await?;
        }
        self.note(
            root,
            LogEntry {
                at: String::new(),
                from: if source == "ui" { "user" } else { "supervisor" }.to_owned(),
                slug: Some(slug.to_owned()),
                kind: "instruction".to_owned(),
                level: None,
                message: format!("[関連 {}] {text}", clip_hard(pane_id, 8)),
            },
        )
        .await;
        Ok(json!({ "status": "sent", "slug": slug, "paneId": pane_id }))
    }

    pub async fn read_related(
        &self,
        root: &Path,
        ctx: &OpContext,
        slug: &str,
        pane_id: &str,
        lines: u32,
    ) -> Result<Value> {
        self.verify_related_target(root, ctx, slug, pane_id).await?;
        let res = self
            .soda
            .call(
                root,
                vec![
                    "agent".to_owned(),
                    "read".to_owned(),
                    pane_id.to_owned(),
                    "--lines".to_owned(),
                    lines.to_string(),
                ],
                SodaCallOptions {
                    timeout_ms: 20_000,
                    raw_max: 40_000,
                },
            )
            .await?;
        let text = res
            .get("raw")
            .or_else(|| res.get("text"))
            .and_then(Value::as_str)
            .unwrap_or("");
        Ok(json!({ "slug": slug, "paneId": pane_id, "text": text }))
    }

    // ---- Housekeeping (finishDone & captureSessions & autoStart) --------------------------------

    async fn trigger_sent(
        &self,
        root: &Path,
        worker_pane: &str,
        supervisor_pane: &str,
        since_ms: i64,
    ) -> Option<bool> {
        let links = self
            .soda
            .call(
                root,
                vec!["graph".to_owned(), "show".to_owned(), "--json".to_owned()],
                SodaCallOptions {
                    timeout_ms: 20_000,
                    raw_max: 2_000,
                },
            )
            .await
            .ok()?
            .get("graph")?
            .get("links")?
            .as_array()?
            .clone();
        let from_key = format!("local:{worker_pane}");
        let to_key = format!("local:{supervisor_pane}");
        let link_id = links.iter().find_map(|l| {
            if l.get("kind").and_then(Value::as_str) == Some("trigger")
                && l.get("from").and_then(Value::as_str) == Some(from_key.as_str())
                && l.get("to").and_then(Value::as_str) == Some(to_key.as_str())
            {
                l.get("id").and_then(Value::as_str).map(str::to_owned)
            } else {
                None
            }
        })?;
        let runs = self
            .soda
            .call(
                root,
                vec![
                    "graph".to_owned(),
                    "history".to_owned(),
                    link_id,
                    "--json".to_owned(),
                ],
                SodaCallOptions {
                    timeout_ms: 20_000,
                    raw_max: 2_000,
                },
            )
            .await
            .ok()?
            .get("runs")?
            .as_array()?
            .clone();
        Some(runs.iter().any(|r| {
            r.get("result").and_then(Value::as_str) == Some("sent")
                && r.get("at")
                    .and_then(Value::as_i64)
                    .is_some_and(|at| at >= since_ms)
        }))
    }

    pub async fn finish_done(&self, root: &Path, ctx: &OpContext) -> Result<usize> {
        if self.launching.lock().await.contains(root) {
            return Ok(0);
        }
        let ledger = read_ledger(root).await?;
        let settings = load_settings(root).await;
        let mut n = 0usize;
        for w in ledger.workers.values() {
            if w.execution.as_deref() == Some("operator") {
                continue;
            }
            let Some(done_at) = w.done_at.as_deref().filter(|s| !s.is_empty()) else {
                continue;
            };
            let slug = w.slug.clone().unwrap_or_default();
            let done_ms = parse_iso_ms(done_at);
            let age = done_ms.map(|t| self.now() - t).unwrap_or(-1);
            let view = agent_view(w, &ctx.panes, self.now());
            if !settings.exit_on_done || w.no_auto_close == Some(true) || age < 0 || !view.alive {
                let s = slug.clone();
                let _ = self
                    .update_ledger(root, move |l| {
                        if let Some(worker) = l.workers.get_mut(&s) {
                            worker.done_at = Some(String::new());
                        }
                    })
                    .await;
                continue;
            }
            if age < EXIT_GRACE_MS {
                continue;
            }
            if view.status != "idle" {
                if age > EXIT_GIVE_UP_MS {
                    self.give_up_auto_close(root, &slug, "担当が待機にならないため")
                        .await;
                }
                continue;
            }
            if needs_capture(w) {
                let _ = self.capture_sessions(root).await;
                let refreshed = read_ledger(root).await?;
                if refreshed.workers.get(&slug).is_some_and(needs_capture) {
                    let s = slug.clone();
                    let now = self.now();
                    let _ = self
                        .update_ledger(root, move |l| {
                            if let Some(t) = l.workers.get_mut(&s) {
                                t.done_at = Some(String::new());
                                push_log(
                                    l,
                                    now,
                                    LogEntry {
                                        at: String::new(),
                                        from: "app".to_owned(),
                                        slug: Some(s),
                                        kind: "error".to_owned(),
                                        level: None,
                                        message: "会話 ID が未取得のため、終了を見送りました（終了すると再開できなくなります）".to_owned(),
                                    },
                                );
                            }
                        })
                        .await;
                    continue;
                }
            }
            let memo_key = format!("{}|{}|{}", root.display(), slug, done_at);
            let sent = {
                let memo = self.trigger_memo.lock().await;
                if let Some(hit) = memo.get(&memo_key)
                    && self.now() - hit.at_ms < TRIGGER_CHECK_GAP_MS
                {
                    hit.value
                } else {
                    drop(memo);
                    let val = match (&ledger.supervisor, done_ms) {
                        (Some(sup), Some(since)) => {
                            self.trigger_sent(root, &w.pane_id, &sup.pane_id, since)
                                .await
                        }
                        _ => None,
                    };
                    self.trigger_memo.lock().await.insert(
                        memo_key.clone(),
                        TriggerMemo {
                            at_ms: self.now(),
                            value: val,
                        },
                    );
                    val
                }
            };
            if sent != Some(true) {
                if age > EXIT_GIVE_UP_MS {
                    self.give_up_auto_close(root, &slug, "完了の知らせが監督へ届いていないので")
                        .await;
                }
                continue;
            }
            let rel_map = self.related(root, &ctx.panes, true).await?;
            let rel = rel_map.get(&slug).cloned().unwrap_or_default();
            let auto: Vec<&RelatedAgent> = rel.iter().filter(|a| !a.registered).collect();
            let kept_count = rel.iter().filter(|a| a.registered).count();
            if auto.iter().any(|a| a.status != "idle") {
                if age > EXIT_GIVE_UP_MS {
                    self.give_up_auto_close(
                        root,
                        &slug,
                        "関連するエージェントが作業中・承認待ちのため",
                    )
                    .await;
                }
                continue;
            }
            let mut close_ids: Vec<String> = auto.iter().rev().map(|a| a.pane_id.clone()).collect();
            close_ids.push(w.pane_id.clone());
            let mut errors = Vec::new();
            for pid in close_ids {
                if let Err(e) = self
                    .soda
                    .call(
                        root,
                        vec!["pane".to_owned(), "close".to_owned(), pid.clone()],
                        SodaCallOptions::default(),
                    )
                    .await
                {
                    errors.push(format!("{}: {}", clip_hard(&pid, 8), e.message));
                }
            }
            let auto_count = auto.len();
            let s = slug.clone();
            let wpane = w.pane_id.clone();
            let now = self.now();
            self.update_ledger(root, move |l| {
                let Some(t) = l.workers.get_mut(&s) else {
                    return;
                };
                if t.pane_id != wpane {
                    return;
                }
                t.done_at = Some(String::new());
                t.status = "stopped".to_owned();
                t.pending.clear();
                let tail = if kept_count > 0 {
                    format!("。登録された関連するエージェント {kept_count} 件は閉じていません")
                } else {
                    String::new()
                };
                let message = if !errors.is_empty() {
                    format!("完了後の終了に失敗した pane があります: {}", errors.join(" / "))
                } else {
                    let rel_part = if auto_count > 0 {
                        format!("と関連するエージェント {auto_count} 件")
                    } else {
                        String::new()
                    };
                    format!(
                        "作業 {s} が完了したため、担当{rel_part}を終了しました（会話 ID は記録済み。再開できます）{tail}"
                    )
                };
                push_log(
                    l,
                    now,
                    LogEntry {
                        at: String::new(),
                        from: "app".to_owned(),
                        slug: Some(s),
                        kind: if errors.is_empty() { "event" } else { "error" }.to_owned(),
                        level: None,
                        message,
                    },
                );
            })
            .await?;
            self.related_cache.lock().await.remove(root);
            self.trigger_memo.lock().await.remove(&memo_key);
            n += 1;
        }
        Ok(n)
    }

    async fn give_up_auto_close(&self, root: &Path, slug: &str, why: &str) {
        let s = slug.to_owned();
        let why_owned = why.to_owned();
        let now = self.now();
        let _ = self
            .update_ledger(root, move |l| {
                if let Some(t) = l.workers.get_mut(&s) {
                    t.done_at = Some(String::new());
                    t.no_auto_close = Some(true);
                    push_log(
                        l,
                        now,
                        LogEntry {
                            at: String::new(),
                            from: "app".to_owned(),
                            slug: Some(s),
                            kind: "error".to_owned(),
                            level: None,
                            message: format!(
                                "{why_owned}、担当を閉じませんでした（以後この担当は自動では閉じません）"
                            ),
                        },
                    );
                }
            })
            .await;
    }

    pub async fn capture_sessions(&self, root: &Path) -> Result<usize> {
        let ledger = read_ledger(root).await?;
        let mut pending: Vec<(Option<String>, AgentEntry)> = Vec::new();
        if let Some(sup) = ledger.supervisor
            && needs_capture(&sup)
        {
            pending.push((None, sup));
        }
        for (slug, w) in ledger.workers {
            if needs_capture(&w) {
                pending.push((Some(slug), w));
            }
        }
        if pending.is_empty() {
            return Ok(0);
        }
        let snap = self
            .soda
            .call(
                root,
                vec!["snapshot".to_owned()],
                SodaCallOptions::default(),
            )
            .await?;
        let panes = snap
            .get("panes")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        let mut found = Vec::new();
        for (slug, e) in pending {
            if let Some(pane) = panes.iter().find(|p| {
                p.get("id").and_then(Value::as_str) == Some(e.pane_id.as_str())
                    && p.get("virtual").and_then(Value::as_bool) != Some(true)
            }) && pane
                .get("agent")
                .and_then(|a| a.get("kind"))
                .and_then(Value::as_str)
                == Some(e.kind.as_str())
                && pane
                    .get("agent")
                    .and_then(|a| a.get("name"))
                    .and_then(Value::as_str)
                    == Some(e.name.as_str())
                && let Some(agent_session) = pane.get("agentSession")
                && agent_session.get("kind").and_then(Value::as_str) == Some(e.kind.as_str())
                && let Some(sid) = agent_session.get("sessionId").and_then(Value::as_str)
                && session_id_ok(&e.kind, sid)
            {
                found.push((slug, e.pane_id, e.name, sid.to_owned()));
            }
        }
        if found.is_empty() {
            return Ok(0);
        }
        let now = self.now();
        self.update_ledger(root, move |l| {
            let mut n = 0usize;
            for (slug, pane_id, name, sid) in found {
                let target = match slug.as_deref() {
                    Some(s) => l.workers.get_mut(s),
                    None => l.supervisor.as_mut(),
                };
                if let Some(t) = target
                    && t.pane_id == pane_id
                    && t.name == name
                    && t.session_id.is_empty()
                {
                    t.session_id = sid.clone();
                    n += 1;
                    let label = match slug.as_deref() {
                        Some(s) => format!("担当 {s}"),
                        None => "監督".to_owned(),
                    };
                    push_log(
                        l,
                        now,
                        LogEntry {
                            at: String::new(),
                            from: "app".to_owned(),
                            slug,
                            kind: "event".to_owned(),
                            level: None,
                            message: format!(
                                "{label}の会話 ID を記録しました（{}）",
                                clip_hard(&sid, 8)
                            ),
                        },
                    );
                }
            }
            n
        })
        .await
    }

    pub async fn auto_start(&self, root: &Path, ctx: &OpContext) -> Result<Value> {
        let settings = load_settings(root).await;
        if !settings.auto_start_supervisor {
            return Ok(json!({ "status": "disabled" }));
        }
        let prev = read_ledger(root).await?.supervisor;
        if let Some(p) = &prev {
            if p.execution.as_deref() == Some("operator") {
                return Ok(json!({
                    "status": "already",
                    "message": "操作元で担当の起動・接続を確認してください"
                }));
            }
            let view = agent_view(p, &ctx.panes, self.now());
            if view.alive {
                return Ok(json!({ "status": "already" }));
            }
            if view.resumable {
                return self.resume_supervisor(root, ctx).await;
            }
        }
        self.start_supervisor(root, ctx, "", "", false).await
    }

    pub async fn delegate(&self, root: &Path, ctx: &OpContext, slug: &str) -> Result<Value> {
        self.prompt_supervisor(root, ctx, &delegate_instruction(slug), "ui")
            .await
    }
}

pub fn needs_capture(entry: &AgentEntry) -> bool {
    entry.execution.as_deref() != Some("operator")
        && entry.session_id.is_empty()
        && entry.kind != "claude"
        && entry.status != "failed"
}

fn pane_status(pane: &PaneInfo) -> &'static str {
    match pane.agent_state.as_deref() {
        Some("working") => "working",
        Some("blocked") => "blocked",
        _ => "idle",
    }
}

fn no_resume_reason(what: &str, view: Option<&AgentView>) -> Option<String> {
    let Some(v) = view else {
        return Some(format!(
            "再開できる{what}の記録がありません。起動を使ってください"
        ));
    };
    if v.pending.iter().any(|p| p == "role") {
        return Some(format!(
            "{what}は役割を送る前に止まったため、再開できる会話がありません。起動（新しい会話）を使ってください"
        ));
    }
    if v.recorded_status == "failed" {
        return Some(format!(
            "{what}の前回の起動・再開に失敗しています。「新しい会話で始める」を使ってください"
        ));
    }
    if v.session_id.is_empty() {
        return Some(format!(
            "{what}の会話 ID をまだ取得できていないため再開できません。起動し直してください"
        ));
    }
    None
}

fn fallback_kinds(legacy: bool, reason: Option<String>) -> AvailableKinds {
    let mut details = BTreeMap::new();
    for &k in AGENT_KINDS {
        details.insert(
            k.to_owned(),
            KindDetail {
                installed: LEGACY_KINDS.contains(&k),
                needs_update: false,
                cli_detected: false,
            },
        );
    }
    AvailableKinds {
        operator: None,
        legacy: Some(legacy),
        unreadable: if legacy { None } else { Some(true) },
        reason,
        available: LEGACY_KINDS.iter().map(|s| (*s).to_owned()).collect(),
        details,
    }
}

struct LaunchGuard {
    set: Arc<Mutex<HashSet<PathBuf>>>,
    root: PathBuf,
}

impl Drop for LaunchGuard {
    fn drop(&mut self) {
        let set = self.set.clone();
        let root = self.root.clone();
        if let Ok(mut guard) = set.try_lock() {
            guard.remove(&root);
        } else {
            tokio::spawn(async move {
                set.lock().await.remove(&root);
            });
        }
    }
}
