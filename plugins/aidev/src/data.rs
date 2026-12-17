//! Read-only `.aidev/` data layer.
//!
//! Never writes to `.aidev/`. Enforces symlink containment and size caps.

use crate::{PluginError, Result, clip_ellipsis, now_ms};
use regex::Regex;
use serde::{Deserialize, Serialize};
use sha1::{Digest, Sha1};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::future::Future;
use std::path::{Path, PathBuf};
use std::pin::Pin;
use std::sync::{Arc, OnceLock};
use std::time::{Duration, UNIX_EPOCH};
use tokio::fs;
use tokio::io::AsyncReadExt;
use tokio::process::Command;
use tokio::sync::Mutex;

pub const LIMIT_WORKS: usize = 1000;
pub const LIMIT_DOC_BYTES: usize = 512 * 1024;
pub const LIMIT_SMALL_BYTES: usize = 1024 * 1024;
pub const LIMIT_STATE_BYTES: usize = 64 * 1024;
pub const LIMIT_EVENTS: usize = 30;
pub const LIMIT_TASKS: usize = 300;
pub const LIMIT_BACKLOG_ITEMS: usize = 50;
pub const LIMIT_BACKLOG_FILES: usize = 100;
pub const LIMIT_TEXT: usize = 200;

pub const PHASES: &[&str] = &[
    "requirements",
    "research",
    "design",
    "architecture",
    "tasks",
    "coding",
    "test",
    "review",
    "deliver",
    "retro",
];

pub const OPTIONAL_PHASES: &[&str] = &["research", "architecture", "retro"];

pub fn phase_doc(phase: &str) -> Option<&'static str> {
    match phase {
        "requirements" => Some("requirements.md"),
        "research" => Some("research.md"),
        "design" => Some("design.md"),
        "architecture" => Some("architecture.md"),
        "tasks" => Some("tasks.md"),
        "test" => Some("test-result.md"),
        "review" => Some("review.md"),
        "retro" => Some("retro.md"),
        _ => None,
    }
}

pub fn is_valid_read_slug(slug: &str) -> bool {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"^[A-Za-z0-9][A-Za-z0-9._-]{0,127}$").unwrap())
        .is_match(slug)
}

pub fn is_valid_doc_name(name: &str) -> bool {
    static RE: OnceLock<Regex> = OnceLock::new();
    let re = RE.get_or_init(|| Regex::new(r"^[^/\\\x00]{1,120}\.md$").unwrap());
    re.is_match(name) && name != "." && !name.contains("..")
}

fn within(base: &Path, target: &Path) -> bool {
    target == base || target.starts_with(base)
}

/// Result of reading a regular file with a byte cap.
#[derive(Clone, Debug)]
pub struct CappedRead {
    pub text: String,
    pub truncated: bool,
    pub size: u64,
    pub mtime_ms: f64,
}

/// Read a regular file (rejecting symlinks) up to `max_bytes`.
pub async fn read_capped(file: &Path, max_bytes: usize) -> Result<CappedRead> {
    let meta = fs::symlink_metadata(file)
        .await
        .map_err(|e| PluginError::internal(format!("ファイルを読めません: {e}")))?;
    if !meta.file_type().is_file() {
        return Err(PluginError::expected("通常のファイルではありません"));
    }
    let size = meta.len();
    let mtime_ms = meta
        .modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_secs_f64() * 1000.0)
        .unwrap_or(0.0);

    let mut handle = fs::File::open(file)
        .await
        .map_err(|e| PluginError::internal(format!("ファイルを開けません: {e}")))?;
    let to_read = usize::try_from(size.min(max_bytes as u64)).unwrap_or(max_bytes);
    let mut buf = vec![0u8; to_read];
    let mut read_total = 0usize;
    while read_total < to_read {
        let n = handle
            .read(&mut buf[read_total..])
            .await
            .map_err(|e| PluginError::internal(format!("読み込みエラー: {e}")))?;
        if n == 0 {
            break;
        }
        read_total += n;
    }
    buf.truncate(read_total);
    let truncated = size > max_bytes as u64;
    let text = String::from_utf8_lossy(&buf).into_owned();
    Ok(CappedRead {
        text,
        truncated,
        size,
        mtime_ms,
    })
}

async fn read_optional(file: &Path, max_bytes: usize) -> Option<CappedRead> {
    read_capped(file, max_bytes).await.ok()
}

/// Resolve `<root>/.aidev` ensuring it stays strictly inside `root`.
pub async fn resolve_aidev(root: &Path) -> Option<PathBuf> {
    let real_root = fs::canonicalize(root).await.ok()?;
    let real_aidev = fs::canonicalize(root.join(".aidev")).await.ok()?;
    if real_aidev != real_root && within(&real_root, &real_aidev) {
        Some(real_aidev)
    } else {
        None
    }
}

async fn resolve_works_dir(aidev: &Path) -> Option<PathBuf> {
    let real = fs::canonicalize(aidev.join("works")).await.ok()?;
    within(aidev, &real).then_some(real)
}

async fn resolve_backlog_dir(aidev: &Path) -> Option<PathBuf> {
    let real = fs::canonicalize(aidev.join("backlog")).await.ok()?;
    within(aidev, &real).then_some(real)
}

// ---- Parsers ------------------------------------------------------------------------------------

/// Parsed value from a top-level `state.yml` line.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum StateValue {
    String(String),
    List(Vec<String>),
}

impl StateValue {
    pub fn as_str(&self) -> Option<&str> {
        match self {
            Self::String(s) => Some(s.as_str()),
            Self::List(_) => None,
        }
    }

    pub fn as_list(&self) -> Vec<String> {
        match self {
            Self::List(items) => items.clone(),
            Self::String(s) if !s.is_empty() => vec![s.clone()],
            Self::String(_) => Vec::new(),
        }
    }
}

fn unquote(v: &str) -> &str {
    if v.len() >= 2
        && ((v.starts_with('"') && v.ends_with('"')) || (v.starts_with('\'') && v.ends_with('\'')))
    {
        &v[1..v.len() - 1]
    } else {
        v
    }
}

fn parse_value(raw: &str) -> StateValue {
    static COMMENT_RE: OnceLock<Regex> = OnceLock::new();
    let comment_re = COMMENT_RE.get_or_init(|| Regex::new(r"\s+#.*$").unwrap());

    let mut v = raw.trim();
    let owned;
    if !v.starts_with('"') && !v.starts_with('\'') {
        owned = comment_re.replace(v, "").trim().to_owned();
        v = &owned;
    }
    if v == "~" || v == "null" {
        return StateValue::String(String::new());
    }
    if v.starts_with('[') && v.ends_with(']') {
        let inner = &v[1..v.len() - 1];
        let items = inner
            .split(',')
            .map(|part| unquote(part.trim()))
            .filter(|part| !part.is_empty())
            .take(64)
            .map(|part| clip_ellipsis(part, 120))
            .collect();
        return StateValue::List(items);
    }
    StateValue::String(clip_ellipsis(unquote(v), 300))
}

/// Parse top-level `key: value` and `[a, b]` lines from `state.yml`.
pub fn parse_state(text: &str) -> BTreeMap<String, StateValue> {
    static LINE_RE: OnceLock<Regex> = OnceLock::new();
    let line_re =
        LINE_RE.get_or_init(|| Regex::new(r"^([A-Za-z_][A-Za-z0-9_-]{0,63}):\s*(.*)$").unwrap());

    let mut out = BTreeMap::new();
    for line in text.lines() {
        let line = line.strip_suffix('\r').unwrap_or(line);
        if line.is_empty()
            || line.starts_with('#')
            || line.chars().next().is_some_and(char::is_whitespace)
        {
            continue;
        }
        let Some(cap) = line_re.captures(line) else {
            continue;
        };
        let key = &cap[1];
        if matches!(key, "__proto__" | "constructor" | "prototype")
            || out.contains_key(key)
            || out.len() >= 64
        {
            continue;
        }
        out.insert(key.to_owned(), parse_value(&cap[2]));
    }
    out
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TaskItem {
    pub done: bool,
    pub text: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ParsedTasks {
    pub done: usize,
    pub total: usize,
    pub items: Vec<TaskItem>,
}

/// Parse top-level markdown checklist items (`- [ ]` / `- [x]` / `- [X]`).
pub fn parse_tasks(text: &str) -> ParsedTasks {
    static RE: OnceLock<Regex> = OnceLock::new();
    let re = RE.get_or_init(|| Regex::new(r"^- \[( |x|X)\]\s*(.*)$").unwrap());

    let mut items = Vec::new();
    let mut done = 0usize;
    let mut total = 0usize;
    for line in text.lines() {
        let line = line.strip_suffix('\r').unwrap_or(line);
        let Some(cap) = re.captures(line) else {
            continue;
        };
        total += 1;
        let checked = &cap[1] != " ";
        if checked {
            done += 1;
        }
        if items.len() < LIMIT_TASKS {
            items.push(TaskItem {
                done: checked,
                text: clip_ellipsis(&cap[2], LIMIT_TEXT),
            });
        }
    }
    ParsedTasks { done, total, items }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorkEvent {
    pub ts: String,
    pub phase: String,
    pub event: String,
    pub note: String,
}

/// Parse `metrics.yml` event lines (`- { ts: ..., phase: ..., event: ... }`).
pub fn parse_events(text: &str) -> Vec<WorkEvent> {
    static EVENT_RE: OnceLock<Regex> = OnceLock::new();
    static STAGE_RE: OnceLock<Regex> = OnceLock::new();
    static RESULT_RE: OnceLock<Regex> = OnceLock::new();
    static TASK_RE: OnceLock<Regex> = OnceLock::new();

    let event_re = EVENT_RE.get_or_init(|| {
        Regex::new(r"^\s*-\s*\{\s*ts:\s*([^,}]+?)\s*,\s*phase:\s*([^,}]+?)\s*,\s*event:\s*([^,}]+?)\s*(?:,|\})").unwrap()
    });
    let stage_re = STAGE_RE.get_or_init(|| Regex::new(r"[{,]\s*stage:\s*([^,}\s]+)").unwrap());
    let result_re = RESULT_RE.get_or_init(|| Regex::new(r"[{,]\s*result:\s*([^,}\s]+)").unwrap());
    let task_re = TASK_RE.get_or_init(|| Regex::new(r"[{,]\s*task:\s*([^,}\s]+)").unwrap());

    let mut events = Vec::new();
    for line in text.lines() {
        let line = line.strip_suffix('\r').unwrap_or(line);
        let Some(cap) = event_re.captures(line) else {
            continue;
        };
        let mut note_parts = Vec::new();
        for re in [stage_re, result_re, task_re] {
            if let Some(m) = re.captures(line) {
                note_parts.push(m[1].to_owned());
            }
        }
        events.push(WorkEvent {
            ts: clip_ellipsis(&cap[1], 40),
            phase: clip_ellipsis(&cap[2], 40),
            event: clip_ellipsis(&cap[3], 40),
            note: clip_ellipsis(&note_parts.join(" "), 80),
        });
    }
    events
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ParsedBacklog {
    pub todo: usize,
    pub done: usize,
    pub items: Vec<String>,
}

pub fn parse_backlog(text: &str) -> ParsedBacklog {
    static RE: OnceLock<Regex> = OnceLock::new();
    let re = RE.get_or_init(|| Regex::new(r"^\s*-\s\[( |x|X)\]\s*(.*)$").unwrap());

    let mut todo = 0usize;
    let mut done = 0usize;
    let mut items = Vec::new();
    for line in text.lines() {
        let line = line.strip_suffix('\r').unwrap_or(line);
        let Some(cap) = re.captures(line) else {
            continue;
        };
        if &cap[1] == " " {
            todo += 1;
            if items.len() < LIMIT_BACKLOG_ITEMS {
                items.push(clip_ellipsis(&cap[2], LIMIT_TEXT));
            }
        } else {
            done += 1;
        }
    }
    ParsedBacklog { todo, done, items }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StatusRow {
    pub ticket: String,
    pub mode: String,
    pub current: String,
    pub next: String,
    pub state: String,
    pub deps: String,
}

/// Parse `aidev status --all --format tsv` output.
pub fn parse_status_tsv(text: &str) -> HashMap<String, StatusRow> {
    let mut rows = HashMap::new();
    let dash = |v: &str| {
        if v == "-" {
            String::new()
        } else {
            clip_ellipsis(v, 120)
        }
    };
    for line in text.lines() {
        let line = line.strip_suffix('\r').unwrap_or(line);
        let cols: Vec<&str> = line.split('\t').collect();
        if cols.len() < 8 || cols[0] != "work" || !is_valid_read_slug(cols[1]) {
            continue;
        }
        rows.insert(
            cols[1].to_owned(),
            StatusRow {
                ticket: dash(cols[2]),
                mode: dash(cols[3]),
                current: dash(cols[4]),
                next: dash(cols[5]),
                state: dash(cols[6]),
                deps: clip_ellipsis(cols[7], 200),
            },
        );
    }
    rows
}

// ---- aidev CLI ----------------------------------------------------------------------------------

/// Find `aidev` CLI in `<project>/.claude/skills/aidev-docs/bin/aidev`,
/// `<project>/.agents/skills/aidev-docs/bin/aidev`, then `$HOME`.
pub async fn find_cli(root: &Path, home: Option<&Path>) -> Option<PathBuf> {
    let mut bases = vec![root];
    if let Some(h) = home {
        bases.push(h);
    }
    for base in bases {
        for dir in [".claude", ".agents"] {
            let file = base
                .join(dir)
                .join("skills")
                .join("aidev-docs")
                .join("bin")
                .join("aidev");
            if let Ok(meta) = fs::symlink_metadata(&file).await
                && meta.file_type().is_file()
            {
                return Some(file);
            }
        }
    }
    None
}

pub type BoxFuture<'a, T> = Pin<Box<dyn Future<Output = T> + Send + 'a>>;

/// Pluggable runner for invoking `sh <cli> status --all --format tsv`.
pub trait CliRunner: Send + Sync {
    fn run_status<'a>(&'a self, cli: &'a Path, root: &'a Path) -> BoxFuture<'a, Option<String>>;
}

pub struct RealCliRunner;

impl CliRunner for RealCliRunner {
    fn run_status<'a>(&'a self, cli: &'a Path, root: &'a Path) -> BoxFuture<'a, Option<String>> {
        Box::pin(async move {
            let fut = Command::new("sh")
                .arg(cli)
                .args(["status", "--all", "--format", "tsv"])
                .current_dir(root)
                .kill_on_drop(true)
                .output();
            let output = tokio::time::timeout(Duration::from_secs(15), fut)
                .await
                .ok()?
                .ok()?;
            if !output.status.success() {
                return None;
            }
            if output.stdout.len() > 8 * 1024 * 1024 {
                return None;
            }
            Some(String::from_utf8_lossy(&output.stdout).into_owned())
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WaitMode {
    NoWait,
    IfEmpty,
    Always,
}

struct CachedStatus {
    text: Option<String>,
    sig: Option<String>,
    last_start_ms: i64,
    running: bool,
}

/// Background-refreshing status cache for `aidev status --all --format tsv`.
#[derive(Clone)]
pub struct StatusCache {
    inner: Arc<Mutex<HashMap<PathBuf, CachedStatus>>>,
    runner: Arc<dyn CliRunner>,
    home: Option<PathBuf>,
    min_interval_ms: i64,
}

impl Default for StatusCache {
    fn default() -> Self {
        Self::new(
            Arc::new(RealCliRunner),
            std::env::var_os("HOME").map(PathBuf::from),
        )
    }
}

impl StatusCache {
    pub fn new(runner: Arc<dyn CliRunner>, home: Option<PathBuf>) -> Self {
        Self {
            inner: Arc::new(Mutex::new(HashMap::new())),
            runner,
            home,
            min_interval_ms: 30_000,
        }
    }

    pub async fn reset(&self) {
        self.inner.lock().await.clear();
    }

    pub async fn status_text(&self, root: &Path, sig: &str, wait: WaitMode) -> Option<String> {
        let now = now_ms();
        let (should_run, existing_text) = {
            let mut map = self.inner.lock().await;
            let rec = map.entry(root.to_path_buf()).or_insert(CachedStatus {
                text: None,
                sig: None,
                last_start_ms: i64::MIN / 2,
                running: false,
            });
            let due = rec.sig.is_none()
                || (rec.sig.as_deref() != Some(sig)
                    && now - rec.last_start_ms >= self.min_interval_ms);
            if !rec.running && due {
                rec.running = true;
                rec.last_start_ms = now;
                rec.sig = Some(sig.to_owned());
                (true, rec.text.clone())
            } else {
                (false, rec.text.clone())
            }
        };

        if should_run {
            let wait_now = matches!(wait, WaitMode::Always)
                || (matches!(wait, WaitMode::IfEmpty) && existing_text.is_none());
            if wait_now {
                let text = self.fetch_once(root).await;
                let mut map = self.inner.lock().await;
                if let Some(rec) = map.get_mut(root) {
                    if let Some(t) = text {
                        rec.text = Some(t);
                    }
                    rec.running = false;
                    return rec.text.clone();
                }
                return None;
            } else {
                let cache = self.clone();
                let root_owned = root.to_path_buf();
                tokio::spawn(async move {
                    let text = cache.fetch_once(&root_owned).await;
                    let mut map = cache.inner.lock().await;
                    if let Some(rec) = map.get_mut(&root_owned) {
                        if let Some(t) = text {
                            rec.text = Some(t);
                        }
                        rec.running = false;
                    }
                });
            }
        }
        existing_text
    }

    async fn fetch_once(&self, root: &Path) -> Option<String> {
        let cli = find_cli(root, self.home.as_deref()).await?;
        self.runner.run_status(&cli, root).await
    }
}

// ---- Works & Backlog ----------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TaskCounts {
    pub done: usize,
    pub total: usize,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkSummary {
    pub slug: String,
    pub state: String,
    pub current: String,
    pub next: String,
    pub mode: String,
    pub profile: String,
    pub ticket: String,
    pub approved: Vec<String>,
    pub depends_on: Vec<String>,
    pub deps: String,
    pub tasks: TaskCounts,
    pub is_current: bool,
    pub broken: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BacklogFile {
    pub file: String,
    pub todo: usize,
    pub done: usize,
    pub items: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Overview {
    pub available: bool,
    pub works: Vec<WorkSummary>,
    pub total: usize,
    pub truncated: bool,
    pub current: Option<String>,
    pub backlog: Vec<BacklogFile>,
    pub cli: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PhaseInfo {
    pub phase: String,
    pub status: String,
    pub has_doc: bool,
    pub dim: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DocInfo {
    pub name: String,
    pub size: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkDetail {
    #[serde(flatten)]
    pub summary: WorkSummary,
    pub values: BTreeMap<String, StateValue>,
    pub phases: Vec<PhaseInfo>,
    pub tasks_list: Vec<TaskItem>,
    pub docs: Vec<DocInfo>,
    pub events: Vec<WorkEvent>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorkDoc {
    pub slug: String,
    pub name: String,
    pub text: String,
    pub truncated: bool,
    pub size: u64,
}

fn derive_state(state: &BTreeMap<String, StateValue>, has_state: bool) -> String {
    if !has_state {
        return "broken".to_owned();
    }
    if state.get("status").and_then(StateValue::as_str) == Some("abandoned") {
        return "abandoned".to_owned();
    }
    let approved = state
        .get("approved")
        .map(StateValue::as_list)
        .unwrap_or_default();
    if approved.iter().any(|p| p == "deliver") {
        "done".to_owned()
    } else {
        "active".to_owned()
    }
}

async fn list_work_slugs(aidev: &Path) -> (Option<PathBuf>, Vec<String>, bool) {
    let Some(dir) = resolve_works_dir(aidev).await else {
        return (None, Vec::new(), false);
    };
    let Ok(mut rd) = fs::read_dir(&dir).await else {
        return (None, Vec::new(), false);
    };
    let mut all = Vec::new();
    while let Ok(Some(entry)) = rd.next_entry().await {
        let Ok(ft) = entry.file_type().await else {
            continue;
        };
        if !ft.is_dir() {
            continue;
        }
        let Some(name) = entry.file_name().to_str().map(str::to_owned) else {
            continue;
        };
        if is_valid_read_slug(&name) {
            all.push(name);
        }
    }
    all.sort();
    let truncated = all.len() > LIMIT_WORKS;
    let slugs = if truncated {
        all.split_off(all.len() - LIMIT_WORKS)
    } else {
        all
    };
    (Some(dir), slugs, truncated)
}

async fn read_work_summary(
    works_dir: &Path,
    slug: &str,
    cli_row: Option<&StatusRow>,
    current: Option<&str>,
) -> WorkSummary {
    let base = works_dir.join(slug);
    let state_path = base.join("state.yml");
    let tasks_path = base.join("tasks.md");
    let (state_file, tasks_file) = tokio::join!(
        read_optional(&state_path, LIMIT_STATE_BYTES),
        read_optional(&tasks_path, LIMIT_SMALL_BYTES),
    );
    let has_state = state_file.is_some();
    let state = state_file
        .as_ref()
        .map(|f| parse_state(&f.text))
        .unwrap_or_default();
    let tasks = tasks_file
        .as_ref()
        .map(|f| parse_tasks(&f.text))
        .unwrap_or(ParsedTasks {
            done: 0,
            total: 0,
            items: Vec::new(),
        });
    let derived = derive_state(&state, has_state);

    let current_phase = state
        .get("current")
        .and_then(StateValue::as_str)
        .or_else(|| cli_row.map(|r| r.current.as_str()))
        .unwrap_or("");
    let mode = state
        .get("mode")
        .and_then(StateValue::as_str)
        .or_else(|| cli_row.map(|r| r.mode.as_str()))
        .unwrap_or("");
    let profile = state
        .get("profile")
        .and_then(StateValue::as_str)
        .unwrap_or("");
    let approved: Vec<String> = state
        .get("approved")
        .map(StateValue::as_list)
        .unwrap_or_default()
        .into_iter()
        .take(16)
        .collect();
    let depends_on: Vec<String> = state
        .get("dependsOn")
        .map(StateValue::as_list)
        .unwrap_or_default()
        .into_iter()
        .take(16)
        .collect();

    WorkSummary {
        slug: slug.to_owned(),
        state: derived,
        current: clip_ellipsis(current_phase, 40),
        next: cli_row.map(|r| r.next.clone()).unwrap_or_default(),
        mode: clip_ellipsis(mode, 40),
        profile: clip_ellipsis(profile, 40),
        ticket: cli_row.map(|r| r.ticket.clone()).unwrap_or_default(),
        approved,
        depends_on,
        deps: cli_row.map(|r| r.deps.clone()).unwrap_or_default(),
        tasks: TaskCounts {
            done: tasks.done,
            total: tasks.total,
        },
        is_current: current == Some(slug),
        broken: !has_state,
    }
}

pub async fn read_current(aidev: &Path) -> Option<String> {
    let file = read_optional(&aidev.join("current"), 1024).await?;
    let line = file.text.lines().next()?.trim();
    is_valid_read_slug(line).then(|| line.to_owned())
}

pub async fn read_backlog(aidev: &Path) -> Vec<BacklogFile> {
    let Some(dir) = resolve_backlog_dir(aidev).await else {
        return Vec::new();
    };
    let Ok(mut rd) = fs::read_dir(&dir).await else {
        return Vec::new();
    };
    let mut files = Vec::new();
    while let Ok(Some(entry)) = rd.next_entry().await {
        let Ok(ft) = entry.file_type().await else {
            continue;
        };
        if !ft.is_file() {
            continue;
        }
        let Some(name) = entry.file_name().to_str().map(str::to_owned) else {
            continue;
        };
        if name.ends_with(".md") && !name.contains('/') && !name.contains('\\') {
            files.push(name);
        }
    }
    files.sort();
    files.truncate(LIMIT_BACKLOG_FILES);
    let mut out = Vec::new();
    for file in files {
        if let Some(read) = read_optional(&dir.join(&file), LIMIT_SMALL_BYTES).await {
            let parsed = parse_backlog(&read.text);
            out.push(BacklogFile {
                file: clip_ellipsis(&file, 120),
                todo: parsed.todo,
                done: parsed.done,
                items: parsed.items,
            });
        }
    }
    out
}

pub async fn load_overview(
    root: &Path,
    cache: &StatusCache,
    wait: WaitMode,
    sig_override: Option<&str>,
) -> Overview {
    let Some(aidev) = resolve_aidev(root).await else {
        return Overview {
            available: false,
            works: Vec::new(),
            total: 0,
            truncated: false,
            current: None,
            backlog: Vec::new(),
            cli: false,
        };
    };
    let sig = match sig_override {
        Some(s) => s.to_owned(),
        None => data_signature(root).await,
    };
    let ((works_dir, slugs, truncated), text, current, backlog) = tokio::join!(
        list_work_slugs(&aidev),
        cache.status_text(root, &sig, wait),
        read_current(&aidev),
        read_backlog(&aidev),
    );
    let rows = text.as_deref().map(parse_status_tsv).unwrap_or_default();
    let mut works = Vec::with_capacity(slugs.len());
    if let Some(dir) = works_dir {
        for slug in &slugs {
            works.push(read_work_summary(&dir, slug, rows.get(slug), current.as_deref()).await);
        }
    }
    let total = works.len();
    Overview {
        available: true,
        works,
        total,
        truncated,
        current,
        backlog,
        cli: text.is_some(),
    }
}

async fn list_docs(base: &Path) -> Vec<DocInfo> {
    let Ok(mut rd) = fs::read_dir(base).await else {
        return Vec::new();
    };
    let mut out = Vec::new();
    while let Ok(Some(entry)) = rd.next_entry().await {
        let Ok(ft) = entry.file_type().await else {
            continue;
        };
        if !ft.is_file() {
            continue;
        }
        let Some(name) = entry.file_name().to_str().map(str::to_owned) else {
            continue;
        };
        if !is_valid_doc_name(&name) {
            continue;
        }
        if let Ok(meta) = fs::symlink_metadata(base.join(&name)).await
            && meta.file_type().is_file()
        {
            out.push(DocInfo {
                name,
                size: meta.len(),
            });
        }
    }
    out.sort_by(|a, b| a.name.cmp(&b.name));
    out.truncate(64);
    out
}

pub async fn load_work_detail(
    root: &Path,
    slug: &str,
    cache: &StatusCache,
    wait: WaitMode,
) -> Result<WorkDetail> {
    if !is_valid_read_slug(slug) {
        return Err(PluginError::expected("作業名の書式が不正です"));
    }
    let aidev = resolve_aidev(root)
        .await
        .ok_or_else(|| PluginError::expected(".aidev が見つかりません"))?;
    let (works_dir, slugs, _) = list_work_slugs(&aidev).await;
    let dir = works_dir.ok_or_else(|| PluginError::expected("作業が見つかりません"))?;
    if !slugs.iter().any(|s| s == slug) {
        return Err(PluginError::expected("作業が見つかりません"));
    }
    let sig = data_signature(root).await;
    let (text, current) = tokio::join!(cache.status_text(root, &sig, wait), read_current(&aidev));
    let rows = text.as_deref().map(parse_status_tsv).unwrap_or_default();
    let summary = read_work_summary(&dir, slug, rows.get(slug), current.as_deref()).await;
    let base = dir.join(slug);
    let state_path = base.join("state.yml");
    let tasks_path = base.join("tasks.md");
    let metrics_path = base.join("metrics.yml");
    let (state_file, tasks_file, metrics_file, docs) = tokio::join!(
        read_optional(&state_path, LIMIT_STATE_BYTES),
        read_optional(&tasks_path, LIMIT_SMALL_BYTES),
        read_optional(&metrics_path, LIMIT_SMALL_BYTES),
        list_docs(&base),
    );
    let values = state_file
        .as_ref()
        .map(|f| parse_state(&f.text))
        .unwrap_or_default();
    let doc_names: HashSet<&str> = docs.iter().map(|d| d.name.as_str()).collect();
    let phases = PHASES
        .iter()
        .map(|&phase| {
            let approved = summary.approved.iter().any(|p| p == phase);
            let is_current = summary.state == "active" && summary.current == phase;
            let has_doc = phase_doc(phase).is_some_and(|doc| doc_names.contains(doc));
            let status = if approved {
                "approved"
            } else if is_current {
                "current"
            } else {
                "pending"
            };
            let dim = OPTIONAL_PHASES.contains(&phase) && !approved && !is_current && !has_doc;
            PhaseInfo {
                phase: phase.to_owned(),
                status: status.to_owned(),
                has_doc,
                dim,
            }
        })
        .collect();
    let mut events = metrics_file
        .as_ref()
        .map(|f| parse_events(&f.text))
        .unwrap_or_default();
    if events.len() > LIMIT_EVENTS {
        events = events.split_off(events.len() - LIMIT_EVENTS);
    }
    events.reverse();
    let tasks_list = tasks_file
        .as_ref()
        .map(|f| parse_tasks(&f.text).items)
        .unwrap_or_default();
    Ok(WorkDetail {
        summary,
        values,
        phases,
        tasks_list,
        docs,
        events,
    })
}

pub async fn load_doc(root: &Path, slug: &str, name: &str) -> Result<WorkDoc> {
    if !is_valid_read_slug(slug) {
        return Err(PluginError::expected("作業名の書式が不正です"));
    }
    if !is_valid_doc_name(name) {
        return Err(PluginError::expected("文書名が不正です"));
    }
    let aidev = resolve_aidev(root)
        .await
        .ok_or_else(|| PluginError::expected(".aidev が見つかりません"))?;
    let (works_dir, slugs, _) = list_work_slugs(&aidev).await;
    let dir = works_dir.ok_or_else(|| PluginError::expected("作業が見つかりません"))?;
    if !slugs.iter().any(|s| s == slug) {
        return Err(PluginError::expected("作業が見つかりません"));
    }
    let base = dir.join(slug);
    let docs = list_docs(&base).await;
    if !docs.iter().any(|d| d.name == name) {
        return Err(PluginError::expected("その文書は一覧にありません"));
    }
    let file = base.join(name);
    let real_file = fs::canonicalize(&file)
        .await
        .map_err(|_| PluginError::expected("作業フォルダの外は読めません"))?;
    if !within(&base, &real_file) {
        return Err(PluginError::expected("作業フォルダの外は読めません"));
    }
    let read = read_capped(&file, LIMIT_DOC_BYTES).await?;
    Ok(WorkDoc {
        slug: slug.to_owned(),
        name: name.to_owned(),
        text: read.text,
        truncated: read.truncated,
        size: read.size,
    })
}

/// Fast change-detection signature over mtime and size of relevant `.aidev/` files.
pub async fn data_signature(root: &Path) -> String {
    let Some(aidev) = resolve_aidev(root).await else {
        return "none".to_owned();
    };
    let (works_dir, slugs, _) = list_work_slugs(&aidev).await;
    let mut files = vec![aidev.join("current"), aidev.join("backlog")];
    if let Some(backlog_dir) = resolve_backlog_dir(&aidev).await
        && let Ok(mut rd) = fs::read_dir(&backlog_dir).await
    {
        let mut names = Vec::new();
        while let Ok(Some(entry)) = rd.next_entry().await {
            if entry.file_type().await.is_ok_and(|ft| ft.is_file()) {
                names.push(entry.file_name());
            }
        }
        names.sort();
        for name in names {
            files.push(backlog_dir.join(name));
        }
    }
    if let Some(dir) = works_dir {
        files.push(dir.clone());
        for s in &slugs {
            let wdir = dir.join(s);
            files.push(wdir.clone());
            files.push(wdir.join("state.yml"));
            files.push(wdir.join("tasks.md"));
            files.push(wdir.join("metrics.yml"));
        }
    }
    let mut hasher = Sha1::new();
    for (idx, file) in files.iter().enumerate() {
        if idx > 0 {
            hasher.update(b"\n");
        }
        let stamp = match fs::symlink_metadata(file).await {
            Ok(meta) => {
                let mtime = meta
                    .modified()
                    .ok()
                    .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                    .map(|d| d.as_nanos())
                    .unwrap_or(0);
                format!("{}|{}|{}", file.display(), mtime, meta.len())
            }
            Err(_) => format!("{}|-", file.display()),
        };
        hasher.update(stamp.as_bytes());
    }
    format!("{:x}", hasher.finalize())
}
