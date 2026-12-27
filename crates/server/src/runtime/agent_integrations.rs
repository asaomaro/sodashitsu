pub(super) mod agy_hooks;
pub(super) mod grok_cursor_hooks;
pub(super) mod muse_hooks;
mod statusline_command;
mod statusline_edit;
pub(super) mod statusline_owner;
mod statusline_plan;
mod statusline_state;
mod statusline_status;
mod statusline_storage;
pub(super) mod statusline_workflow;
use serde_json::Value;
use sodashitsu_persist::{
    Kind,
    file::{BoundedFile, ReadPolicy},
    operation::{Context, OperationPool},
};
use sodashitsu_protocol::{
    agent_integrations::{AgentStatus, Agents, CliStatus, HookStatus, Status},
    json::{self, Limits},
};
#[cfg(unix)]
use std::os::unix::{ffi::OsStrExt, fs::PermissionsExt};
use std::{
    ffi::OsString,
    path::{Path, PathBuf},
};

fn os_str_bytes(value: &std::ffi::OsStr) -> std::borrow::Cow<'_, [u8]> {
    #[cfg(unix)]
    {
        std::borrow::Cow::Borrowed(value.as_bytes())
    }
    #[cfg(not(unix))]
    {
        match value.to_string_lossy() {
            std::borrow::Cow::Borrowed(s) => std::borrow::Cow::Borrowed(s.as_bytes()),
            std::borrow::Cow::Owned(s) => std::borrow::Cow::Owned(s.into_bytes()),
        }
    }
}

#[derive(Clone)]
pub(super) struct RootSources {
    pub(super) path: Option<OsString>,
    pub(super) muse_anchor: Option<(PathBuf, bool)>,
    pub(super) files: [Option<PathBuf>; 7],
}
impl RootSources {
    fn valid(path: &Path) -> bool {
        let bytes = os_str_bytes(path.as_os_str());
        path.is_absolute() && bytes.len() <= 4096 && !bytes.contains(&0)
    }
    fn config(var: &str, home: Option<&Path>, default: &str, suffix: &str) -> Option<PathBuf> {
        let value = std::env::var_os(var).filter(|v| !v.is_empty());
        let base = match value {
            Some(v) => PathBuf::from(v),
            None => home?.join(default),
        };
        if !Self::valid(&base) {
            return None;
        }
        let path = base.join(suffix);
        Self::valid(&path).then_some(path)
    }
    pub(super) fn capture() -> Self {
        let home = std::env::var_os("HOME")
            .or_else(|| {
                #[cfg(windows)]
                {
                    std::env::var_os("USERPROFILE")
                }
                #[cfg(not(windows))]
                {
                    None
                }
            })
            .map(PathBuf::from)
            .filter(|p| Self::valid(p));
        let muse_anchor = match std::env::var_os("XDG_CONFIG_HOME").filter(|v| !v.is_empty()) {
            Some(value) => {
                let path = PathBuf::from(value);
                Self::valid(&path).then_some((path, false))
            }
            None => home.clone().map(|path| (path, true)),
        };
        let muse_file = muse_anchor.as_ref().map(|(anchor, default)| {
            if *default {
                anchor.join(".config/muse/settings.json")
            } else {
                anchor.join("muse/settings.json")
            }
        });
        Self {
            path: std::env::var_os("PATH"),
            muse_anchor,
            files: [
                Self::config(
                    "CLAUDE_CONFIG_DIR",
                    home.as_deref(),
                    ".claude",
                    "settings.json",
                ),
                Self::config("CODEX_HOME", home.as_deref(), ".codex", "hooks.json"),
                Self::config(
                    "COPILOT_HOME",
                    home.as_deref(),
                    ".copilot",
                    "hooks/soda-agent-report.json",
                ),
                home.as_deref().map(|p| p.join(".gemini/config/hooks.json")),
                muse_file,
                home.as_deref()
                    .map(|p| p.join(".grok/hooks/soda-agent-report.json"))
                    .filter(|p| Self::valid(p)),
                home.as_deref()
                    .map(|p| p.join(".cursor/hooks.json"))
                    .filter(|p| Self::valid(p)),
            ],
        }
    }
}
#[derive(Clone)]
pub(super) struct Service {
    sources: RootSources,
    pub pool: OperationPool,
    pub statusline_owner: statusline_owner::Owner,
    #[cfg(test)]
    pub override_sources: std::sync::Arc<std::sync::Mutex<Option<RootSources>>>,
}
impl Service {
    pub fn new() -> Self {
        Self {
            sources: RootSources::capture(),
            pool: OperationPool::new(),
            statusline_owner: Default::default(),
            #[cfg(test)]
            override_sources: Default::default(),
        }
    }
    pub(super) fn claude_path(&self) -> Option<PathBuf> {
        self.sources().files[0].clone()
    }
    pub(super) fn codex_path(&self) -> Option<PathBuf> {
        self.sources().files[1].clone()
    }
    pub(super) fn copilot_path(&self) -> Option<PathBuf> {
        self.sources().files[2].clone()
    }
    pub(super) fn agy_path(&self) -> Option<PathBuf> {
        self.sources().files[3].clone()
    }
    pub(super) fn grok_path(&self) -> Option<PathBuf> {
        self.sources().files[5].clone()
    }
    pub(super) fn cursor_path(&self) -> Option<PathBuf> {
        self.sources().files[6].clone()
    }
    pub(super) fn muse_anchor(&self) -> Option<(PathBuf, bool)> {
        self.sources().muse_anchor.clone()
    }
    pub(super) fn statusline_paths(&self) -> Option<statusline_workflow::Paths> {
        paths_for(&self.sources())
    }
    pub async fn drain(&self) {
        self.statusline_owner.drain().await;
        while self.pool.in_flight() != 0 {
            tokio::time::sleep(std::time::Duration::from_millis(1)).await;
        }
    }
    pub fn sources(&self) -> RootSources {
        #[cfg(test)]
        if let Some(sources) = self.override_sources.lock().unwrap().as_ref() {
            return sources.clone();
        }
        self.sources.clone()
    }
}
fn cli(path: &Option<OsString>, name: &str) -> CliStatus {
    let Some(path) = path else {
        return CliStatus::Unknown;
    };
    if os_str_bytes(path.as_os_str()).len() > sodashitsu_tasks::limits::PATH_BYTES {
        return CliStatus::Unknown;
    }
    let parts: Vec<_> = std::env::split_paths(path)
        .take(sodashitsu_tasks::limits::PATH_ENTRIES + 1)
        .collect();
    if parts.len() > sodashitsu_tasks::limits::PATH_ENTRIES {
        return CliStatus::Unknown;
    }
    let mut unknown = false;
    #[cfg(windows)]
    let names = [
        name.to_owned(),
        format!("{name}.exe"),
        format!("{name}.cmd"),
        format!("{name}.bat"),
    ];
    #[cfg(not(windows))]
    let names = [name.to_owned()];
    for dir in parts {
        if dir.as_os_str().is_empty() || !dir.is_absolute() {
            continue;
        }
        for candidate_name in &names {
            let candidate = dir.join(candidate_name);
            if !RootSources::valid(&candidate) {
                unknown = true;
                continue;
            }
            match std::fs::metadata(&candidate) {
                #[cfg(unix)]
                Ok(m) if m.is_file() && m.permissions().mode() & 0o111 != 0 => {
                    return CliStatus::Detected;
                }
                #[cfg(not(unix))]
                Ok(m) if m.is_file() => {
                    return CliStatus::Detected;
                }
                Ok(_) => {}
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
                Err(_) => unknown = true,
            }
        }
    }
    if unknown {
        CliStatus::Unknown
    } else {
        CliStatus::NotDetected
    }
}
fn trace(v: &Value) -> bool {
    let command = v.get("command").and_then(Value::as_str);
    if command == Some("sodactl")
        && v.get("args")
            .and_then(Value::as_array)
            .is_some_and(|a| a.len() >= 2 && a[0] == "agent" && a[1] == "report-hook")
    {
        return true;
    }
    [
        command,
        v.get("bash").and_then(Value::as_str),
        v.get("powershell").and_then(Value::as_str),
    ]
        .into_iter()
        .flatten()
        .any(|s| {
            let mut w = s.split_ascii_whitespace();
            w.next() == Some("sodactl")
                && w.next() == Some("agent")
                && w.next() == Some("report-hook")
        })
}
fn exact(v: &Value, kind: usize, event: &str) -> bool {
    if v.get("type").and_then(Value::as_str) != Some("command") {
        return false;
    }
    match kind {
        0 => {
            v.get("command").and_then(Value::as_str)
                == Some("sodactl agent report-hook --engine claude")
                && v.get("args").is_none()
        }
        1 => {
            v.get("command").and_then(Value::as_str)
                == Some(if event == "Stop" {
                    "sodactl agent report-hook --engine codex; printf '{}\\n'"
                } else {
                    "sodactl agent report-hook --engine codex"
                })
        }
        _ => {
            v.get("bash").and_then(Value::as_str)
                == Some("sodactl agent report-hook --engine copilot")
                && v.get("powershell").and_then(Value::as_str)
                    == Some("sodactl agent report-hook --engine copilot")
        }
    }
}
fn matcher(v: Option<&Value>, claude: bool, ignored: bool) -> Result<Option<Vec<String>>, ()> {
    let s = match v {
        None => return Ok(None),
        Some(Value::String(s)) => s.as_str(),
        _ => return Err(()),
    };
    if ignored || s.is_empty() || s == "*" || s == ".*" {
        return Ok(None);
    }
    let words: Vec<_> = if claude {
        s.split(['|', ',']).map(str::trim).collect()
    } else {
        s.split('|').collect()
    };
    if words.iter().all(|w| {
        !w.is_empty()
            && w.bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
    }) {
        Ok(Some(words.into_iter().map(str::to_owned).collect()))
    } else {
        Ok(Some(vec![]))
    }
}
fn classify(root: &Value, kind: usize) -> HookStatus {
    let Some(obj) = root.as_object() else {
        return HookStatus::Unknown;
    };
    if kind == 2 && obj.get("version").is_some_and(|v| v != 1) {
        return HookStatus::Unknown;
    }
    let hooks = match obj.get("hooks") {
        None => return HookStatus::NotInstalled,
        Some(Value::Object(v)) => v,
        _ => return HookStatus::Unknown,
    };
    let events: &[(&str, &[&str])] = match kind {
        0 => &[
            (
                "SessionStart",
                &["startup", "resume", "clear", "compact", "fork"],
            ),
            ("Notification", &["idle_prompt"]),
            ("Stop", &[]),
            ("PreToolUse", &["Agent", "Task"]),
            ("SessionEnd", &[]),
            ("UserPromptSubmit", &[]),
            ("SubagentStart", &[]),
            ("SubagentStop", &[]),
        ],
        1 => &[
            (
                "SessionStart",
                &["startup", "resume", "clear", "compact", "fork"],
            ),
            ("UserPromptSubmit", &[]),
            ("Stop", &[]),
            ("SessionEnd", &[]),
        ],
        _ => &[("sessionStart", &[])],
    };
    let mut has_trace = false;
    let mut complete = true;
    let mut uncertain = false;
    let mut definite_missing = false;
    for (name, value) in hooks {
        if let Some(groups) = value.as_array() {
            for group in groups {
                if kind == 2 {
                    has_trace |= trace(group);
                } else if let Some(items) = group.get("hooks").and_then(Value::as_array) {
                    for item in items {
                        has_trace |= trace(item);
                    }
                }
            }
        }
        let _ = name;
    }
    for (event, required) in events {
        let Some(value) = hooks.get(*event) else {
            complete = false;
            definite_missing = true;
            continue;
        };
        let Some(groups) = value.as_array() else {
            return HookStatus::Unknown;
        };
        let mut all = false;
        let mut words = Vec::new();
        let mut maybe = false;
        for group in groups {
            if kind == 2 {
                if !group.is_object() {
                    return HookStatus::Unknown;
                }
                if exact(group, kind, event) {
                    all = true;
                }
                continue;
            }
            let Some(group) = group.as_object() else {
                return HookStatus::Unknown;
            };
            let ignored = (*event == "UserPromptSubmit") || (kind == 1 && *event == "Stop");
            let m = match matcher(group.get("matcher"), kind == 0, ignored) {
                Ok(v) => v,
                Err(()) => return HookStatus::Unknown,
            };
            let items = match group.get("hooks") {
                None => continue,
                Some(Value::Array(a)) => a,
                _ => return HookStatus::Unknown,
            };
            for item in items {
                if !item.is_object() {
                    return HookStatus::Unknown;
                }
                if exact(item, kind, event) {
                    match &m {
                        None => all = true,
                        Some(w) if w.is_empty() => maybe = true,
                        Some(w) => words.extend(w.iter().cloned()),
                    }
                }
            }
        }
        let covered =
            all || (!required.is_empty() && required.iter().all(|w| words.iter().any(|s| s == w)));
        if !covered {
            complete = false;
            uncertain |= maybe;
            definite_missing |= !maybe;
        }
    }
    if complete && (kind != 2 || obj.get("version") == Some(&Value::from(1))) {
        HookStatus::Installed
    } else if uncertain && !definite_missing {
        HookStatus::Unknown
    } else if has_trace {
        HookStatus::NeedsUpdate
    } else {
        HookStatus::NotInstalled
    }
}
fn hook(ctx: &Context, path: &Option<PathBuf>, kind: usize) -> HookStatus {
    let Some(path) = path else {
        return HookStatus::Unknown;
    };
    let policy = match ReadPolicy::private(256 * 1024) {
        Ok(p) => p,
        Err(_) => return HookStatus::Unknown,
    };
    let file = match BoundedFile::open(ctx, path, policy) {
        Ok(f) => f,
        Err(e) if e.kind == Kind::Io(std::io::ErrorKind::NotFound) => {
            return HookStatus::NotInstalled;
        }
        Err(_) => return HookStatus::Unknown,
    };
    let bytes = match file.read_stable(ctx) {
        Ok(b) => b,
        Err(_) => return HookStatus::Unknown,
    };
    let value = match json::parse(
        &bytes,
        Limits {
            input_bytes: 256 * 1024,
            max_depth: 32,
            max_nodes: 16384,
            ..Limits::default()
        },
    ) {
        Ok(v) => v,
        Err(_) => return HookStatus::Unknown,
    };
    if kind == 3 {
        agy_hooks::classify(&value)
    } else if kind == 4 {
        muse_hooks::classify(&value)
    } else if kind == 5 {
        grok_cursor_hooks::classify(&value, grok_cursor_hooks::Provider::Grok)
    } else if kind == 6 {
        grok_cursor_hooks::classify(&value, grok_cursor_hooks::Provider::Cursor)
    } else {
        let status = classify(&value, kind);
        if kind == 1 && status == HookStatus::Installed {
            let cfg_ok = path
                .parent()
                .map(|p| p.join("config.toml"))
                .and_then(|p| std::fs::read_to_string(p).ok())
                .is_some_and(|s| codex_config_hooks_enabled(&s));
            if !cfg_ok {
                return HookStatus::NeedsUpdate;
            }
        }
        status
    }
}

fn toml_table_header(line: &str) -> Option<&str> {
    let trimmed = line.trim();
    if !trimmed.starts_with('[') {
        return None;
    }
    let without_comment = trimmed.split('#').next().unwrap_or(trimmed).trim();
    if without_comment.starts_with("[[") && without_comment.ends_with("]]") {
        Some(without_comment)
    } else if without_comment.starts_with('[') && without_comment.ends_with(']') {
        Some(without_comment[1..without_comment.len() - 1].trim())
    } else {
        None
    }
}

fn toml_key_val(line: &str) -> Option<(&str, &str)> {
    let trimmed = line.trim();
    if trimmed.is_empty() || trimmed.starts_with('#') || trimmed.starts_with('[') {
        return None;
    }
    let (key, rest) = trimmed.split_once('=')?;
    let val = rest.split('#').next().unwrap_or(rest).trim();
    Some((key.trim(), val))
}

fn codex_config_hooks_enabled(content: &str) -> bool {
    let mut in_features = false;
    let mut hooks_val: Option<bool> = None;
    let mut legacy_val: Option<bool> = None;
    for line in content.lines() {
        if let Some(table) = toml_table_header(line) {
            in_features = table == "features";
            continue;
        }
        if !in_features {
            continue;
        }
        if let Some((key, val)) = toml_key_val(line) {
            if key == "hooks" {
                hooks_val = Some(val == "true");
            } else if key == "codex_hooks" {
                legacy_val = Some(val == "true");
            }
        }
    }
    hooks_val.or(legacy_val).unwrap_or(false)
}

fn build_codex_config_with_hooks(content: &str) -> String {
    let mut out: Vec<String> = Vec::new();
    let mut in_features = false;
    let mut saw_features = false;
    let mut wrote_hooks = false;
    for line in content.lines() {
        if let Some(table) = toml_table_header(line) {
            if in_features && !wrote_hooks {
                out.push("hooks = true".to_owned());
                wrote_hooks = true;
            }
            in_features = table == "features";
            if in_features {
                saw_features = true;
            }
            out.push(line.to_owned());
            continue;
        }
        if in_features {
            if let Some((key, _)) = toml_key_val(line) {
                if key == "codex_hooks" {
                    // Replace deprecated key with `hooks = true` once.
                    if !wrote_hooks {
                        out.push("hooks = true".to_owned());
                        wrote_hooks = true;
                    }
                    continue;
                }
                if key == "hooks" {
                    if !wrote_hooks {
                        out.push("hooks = true".to_owned());
                        wrote_hooks = true;
                    }
                    continue;
                }
            }
        }
        out.push(line.to_owned());
    }
    if in_features && !wrote_hooks {
        out.push("hooks = true".to_owned());
        wrote_hooks = true;
    }
    if !saw_features {
        if !out.is_empty() && !out.last().is_some_and(|l| l.trim().is_empty()) {
            out.push(String::new());
        }
        out.push("[features]".to_owned());
        out.push("hooks = true".to_owned());
    }
    let mut joined = out.join("\n");
    if !joined.ends_with('\n') {
        joined.push('\n');
    }
    joined
}
fn paths_for(sources: &RootSources) -> Option<statusline_workflow::Paths> {
    let settings = sources.files[0].clone()?;
    let sidecar = settings
        .parent()?
        .join(".sodashitsu-statusline")
        .join("state.json");
    RootSources::valid(&settings).then_some(())?;
    RootSources::valid(&sidecar).then_some(())?;
    Some(statusline_workflow::Paths { settings, sidecar })
}
pub(super) async fn change_core_hook(
    pool: OperationPool,
    path: PathBuf,
    kind: sodashitsu_protocol::agent_integrations::HookKind,
    grant: crate::runtime::lifecycle::ConnectionGrant,
    install: bool,
) -> std::result::Result<statusline_workflow::ResultValue, statusline_workflow::Failure> {
    use self::statusline_owner::{Phase, settle};
    use self::statusline_workflow::{Failure, ResultValue};
    use sodashitsu_persist::{Error, Kind, Stage};
    use sodashitsu_protocol::agent_integrations::HookKind;

    let op = pool
        .start(std::time::Duration::from_secs(10), move |ctx| {
            let invalid = || Error::new(Kind::ConditionChanged, Stage::Operation);
            ctx.ensure_live()?;
            grant.check().map_err(|_| invalid())?;
            let parent = path.parent().ok_or_else(invalid)?;
            if std::fs::symlink_metadata(&path)
                .ok()
                .is_some_and(|m| m.file_type().is_symlink())
            {
                return Err(invalid());
            }
            let existing = std::fs::read(&path).ok();
            if !install && existing.is_none() {
                return Ok(false);
            }
            let mut root: Value = match existing.as_deref() {
                None => serde_json::json!({}),
                Some(bytes) => serde_json::from_slice(bytes).map_err(|_| invalid())?,
            };
            let Some(obj) = root.as_object_mut() else {
                return Err(invalid());
            };
            match kind {
                HookKind::Claude => {
                    let cmd = serde_json::json!({
                        "type": "command",
                        "command": "sodactl agent report-hook --engine claude"
                    });
                    if !install && !obj.contains_key("hooks") {
                        return Ok(false);
                    }
                    let hooks = obj
                        .entry("hooks")
                        .or_insert_with(|| serde_json::json!({}))
                        .as_object_mut()
                        .ok_or_else(invalid)?;
                    for (ev, matcher_val) in [
                        ("SessionStart", None),
                        ("Notification", None),
                        ("Stop", None),
                        ("PreToolUse", Some("Agent|Task")),
                        ("SessionEnd", None),
                        ("UserPromptSubmit", None),
                        ("SubagentStart", None),
                        ("SubagentStop", None),
                    ] {
                        if !install && !hooks.contains_key(ev) {
                            continue;
                        }
                        let arr = hooks
                            .entry(ev)
                            .or_insert_with(|| serde_json::json!([]))
                            .as_array_mut()
                            .ok_or_else(invalid)?;
                        arr.retain(|entry| {
                            !entry
                                .get("hooks")
                                .and_then(Value::as_array)
                                .is_some_and(|h| h.iter().any(trace))
                        });
                        if install {
                            let entry = if let Some(m) = matcher_val {
                                serde_json::json!({ "matcher": m, "hooks": [cmd.clone()] })
                            } else {
                                serde_json::json!({ "hooks": [cmd.clone()] })
                            };
                            arr.push(entry);
                        } else if arr.is_empty() {
                            hooks.remove(ev);
                        }
                    }
                }
                HookKind::Codex => {
                    if !install && !obj.contains_key("hooks") {
                        return Ok(false);
                    }
                    let hooks = obj
                        .entry("hooks")
                        .or_insert_with(|| serde_json::json!({}))
                        .as_object_mut()
                        .ok_or_else(invalid)?;
                    for (ev, cmd_str) in [
                        ("SessionStart", "sodactl agent report-hook --engine codex"),
                        ("UserPromptSubmit", "sodactl agent report-hook --engine codex"),
                        (
                            "Stop",
                            "sodactl agent report-hook --engine codex; printf '{}\\n'",
                        ),
                        ("SessionEnd", "sodactl agent report-hook --engine codex"),
                    ] {
                        if !install && !hooks.contains_key(ev) {
                            continue;
                        }
                        let arr = hooks
                            .entry(ev)
                            .or_insert_with(|| serde_json::json!([]))
                            .as_array_mut()
                            .ok_or_else(invalid)?;
                        arr.retain(|entry| {
                            !entry
                                .get("hooks")
                                .and_then(Value::as_array)
                                .is_some_and(|h| h.iter().any(trace))
                        });
                        if install {
                            arr.push(serde_json::json!({
                                "hooks": [{ "type": "command", "command": cmd_str }]
                            }));
                        } else if arr.is_empty() {
                            hooks.remove(ev);
                        }
                    }
                    if install {
                        // Ensure `[features] hooks = true` in sibling `config.toml` (herdr parity).
                        let cfg_path = parent.join("config.toml");
                        if cfg_path.is_symlink() {
                            return Err(invalid());
                        }
                        let existing_cfg = match std::fs::read_to_string(&cfg_path) {
                            Ok(s) => s,
                            Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
                            Err(_) => return Err(invalid()),
                        };
                        let updated = build_codex_config_with_hooks(&existing_cfg);
                        std::fs::create_dir_all(parent).map_err(|_| invalid())?;
                        let tmp = parent.join(format!(".config.toml.{}.tmp", uuid::Uuid::new_v4()));
                        std::fs::write(&tmp, updated.as_bytes()).map_err(|_| invalid())?;
                        if std::fs::rename(&tmp, &cfg_path).is_err() {
                            let _ = std::fs::remove_file(&tmp);
                            return Err(invalid());
                        }
                    }
                }
                HookKind::Copilot => {
                    if !install {
                        let _ = std::fs::remove_file(&path);
                        return Ok(true);
                    }
                    obj.insert("version".into(), serde_json::json!(1));
                    obj.insert(
                        "hooks".into(),
                        serde_json::json!({
                            "sessionStart": [{
                                "type": "command",
                                "bash": "sodactl agent report-hook --engine copilot",
                                "powershell": "sodactl agent report-hook --engine copilot",
                                "timeoutSec": 10
                            }]
                        }),
                    );
                }
                _ => return Ok(false),
            }
            if install {
                std::fs::create_dir_all(parent).map_err(|_| invalid())?;
            }
            let bytes = serde_json::to_vec_pretty(&root).map_err(|_| invalid())?;
            let tmp = path.with_extension("json.tmp");
            std::fs::write(&tmp, &bytes).map_err(|_| invalid())?;
            std::fs::rename(&tmp, &path).map_err(|_| {
                Error::new(Kind::Io(std::io::ErrorKind::Other), Stage::Commit)
            })?;
            Ok(true)
        })
        .map_err(|_| Failure::Busy)?;
    match settle(op).await {
        Phase::Done(Ok(true)) => Ok(ResultValue::Committed),
        Phase::Done(Ok(false)) => Ok(ResultValue::Unchanged),
        Phase::Done(Err(e)) if e.effect == sodashitsu_persist::TargetEffect::None => {
            Err(Failure::Changed)
        }
        Phase::Rejected => Err(Failure::Changed),
        _ => Err(Failure::Unknown),
    }
}

pub(super) fn read(ctx: &Context, sources: &RootSources) -> sodashitsu_persist::Result<Status> {
    ctx.ensure_live()?;
    let one = |i, name| AgentStatus {
        cli: cli(&sources.path, name),
        hook: hook(ctx, &sources.files[i], i),
    };
    let agents = Agents {
        claude: one(0, "claude"),
        codex: one(1, "codex"),
        copilot: one(2, "copilot"),
        agy: one(3, "agy"),
        muse: one(4, "muse"),
        grok: one(5, "grok"),
        cursor: one(6, "cursor-agent"),
    };
    let status_line = paths_for(sources).map_or(
        sodashitsu_protocol::statusline_wrap::State::Invalid,
        |paths| statusline_status::read(ctx, &paths.settings, &paths.sidecar),
    );
    ctx.publish_read(|| Status {
        agents,
        status_line,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn limited_matchers_and_hook_shapes() {
        let command = json!({"type":"command","command":"sodactl agent report-hook --engine claude"});
        let mut hooks = serde_json::Map::new();
        for name in [
            "SessionStart",
            "Notification",
            "Stop",
            "SessionEnd",
            "UserPromptSubmit",
            "SubagentStart",
            "SubagentStop",
        ] {
            hooks.insert(name.into(), json!([{"hooks":[command.clone()]}]));
        }
        hooks.insert(
            "PreToolUse".into(),
            json!([{"matcher":"Agent|Task","hooks":[command.clone()]}]),
        );
        let mut root = json!({"hooks":hooks});
        assert_eq!(classify(&root, 0), HookStatus::Installed);
        root["hooks"]["SessionStart"][0]["matcher"] = json!("fork|clear|resume|startup|compact");
        assert_eq!(classify(&root, 0), HookStatus::Installed);
        root["hooks"]["SessionStart"][0]["matcher"] = json!("startup.*");
        assert_eq!(classify(&root, 0), HookStatus::Unknown);
        let missing = json!({"hooks":{"SessionStart":[{"matcher":"startup.*","hooks":[command]}]}});
        assert_eq!(classify(&missing, 0), HookStatus::NeedsUpdate);
        root["hooks"]["SessionStart"][0]["matcher"] = json!("startup");
        assert_eq!(classify(&root, 0), HookStatus::NeedsUpdate);
        assert_eq!(
            classify(
                &json!({"hooks":{"SessionStart":[{"hooks":[{"command":"echo sodactl agent report-hook"}]}]}}),
                0
            ),
            HookStatus::NotInstalled
        );
        assert_eq!(
            classify(&json!({"version":2,"hooks":{}}), 2),
            HookStatus::Unknown
        );
        let codex = json!({"hooks":{
            "SessionStart":[{"hooks":[{"type":"command","command":"sodactl agent report-hook --engine codex"}]}],
            "UserPromptSubmit":[{"hooks":[{"type":"command","command":"sodactl agent report-hook --engine codex"}]}],
            "Stop":[{"hooks":[{"type":"command","command":"sodactl agent report-hook --engine codex; printf '{}\\n'"}]}],
            "SessionEnd":[{"hooks":[{"type":"command","command":"sodactl agent report-hook --engine codex"}]}]
        }});
        assert_eq!(classify(&codex, 1), HookStatus::Installed);
        let copilot = json!({"version":1,"hooks":{"sessionStart":[{"type":"command","bash":"sodactl agent report-hook --engine copilot","powershell":"sodactl agent report-hook --engine copilot","timeoutSec":10}]}});
        assert_eq!(classify(&copilot, 2), HookStatus::Installed);
    }
    #[test]
    fn cli_metadata_only_and_missing() {
        let p = std::env::temp_dir().join(format!(
            "soda-integration-{}",
            sodashitsu_domain::new_id().unwrap()
        ));
        std::fs::create_dir(&p).unwrap();
        let file = p.join("claude");
        let marker = p.join("executed");
        std::fs::write(&file, format!("#!/bin/sh\ntouch {}\n", marker.display())).unwrap();
        std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o700)).unwrap();
        assert_eq!(
            cli(&Some(p.as_os_str().to_owned()), "claude"),
            CliStatus::Detected
        );
        assert_eq!(
            cli(&Some(p.as_os_str().to_owned()), "codex"),
            CliStatus::NotDetected
        );
        assert!(!marker.exists());
        std::fs::remove_file(file).unwrap();
        std::fs::remove_dir(p).unwrap();
    }
    #[tokio::test]
    async fn private_sources_missing_symlink_and_secret_are_bounded() {
        use sodashitsu_persist::operation::Outcome;
        use std::os::unix::fs::symlink;
        let dir = std::env::temp_dir().join(format!(
            "soda-integration-private-{}",
            sodashitsu_domain::new_id().unwrap()
        ));
        std::fs::create_dir(&dir).unwrap();
        let config = dir.join("settings.json");
        std::fs::write(&config, br#"{"secret":"PRIVATE_MARKER","hooks":{}}"#).unwrap();
        std::fs::set_permissions(&config, std::fs::Permissions::from_mode(0o600)).unwrap();
        let link = dir.join("link");
        symlink(&config, &link).unwrap();
        let sources = RootSources {
            path: Some(dir.as_os_str().to_owned()),
            muse_anchor: None,
            files: [
                Some(config.clone()),
                Some(link.clone()),
                Some(dir.join("missing")),
                None,
                None,
                None,
                None,
            ],
        };
        let pool = OperationPool::new();
        let result = pool
            .start(std::time::Duration::from_secs(2), move |ctx| {
                read(ctx, &sources)
            })
            .unwrap()
            .wait()
            .await;
        let Outcome::Finished(Ok(status)) = result else {
            panic!("bounded read failed")
        };
        assert_eq!(status.agents.claude.hook, HookStatus::NotInstalled);
        assert_eq!(status.agents.codex.hook, HookStatus::Unknown);
        assert_eq!(status.agents.copilot.hook, HookStatus::NotInstalled);
        assert!(
            !serde_json::to_string(&status)
                .unwrap()
                .contains("PRIVATE_MARKER")
        );
        std::fs::remove_file(link).unwrap();
        std::fs::remove_file(config).unwrap();
        std::fs::remove_dir(dir).unwrap();
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn pool_full_and_timed_out_worker_retains_slot() {
        use sodashitsu_persist::operation::Outcome;
        let pool = OperationPool::with_limit(1).unwrap();
        let (entered_tx, entered_rx) = std::sync::mpsc::channel();
        let (release_tx, release_rx) = std::sync::mpsc::channel();
        let job = pool
            .start(std::time::Duration::from_millis(100), move |ctx| {
                entered_tx.send(()).unwrap();
                release_rx.recv().unwrap();
                ctx.ensure_live()?;
                Ok(())
            })
            .unwrap();
        entered_rx
            .recv_timeout(std::time::Duration::from_secs(2))
            .unwrap();
        assert!(
            pool.start(std::time::Duration::from_secs(1), |_| Ok(()))
                .is_err()
        );
        assert!(matches!(job.wait().await, Outcome::TimedOut(_)));
        assert!(
            pool.start(std::time::Duration::from_secs(1), |_| Ok(()))
                .is_err()
        );
        release_tx.send(()).unwrap();
        tokio::time::timeout(std::time::Duration::from_secs(2), async {
            while pool.in_flight() != 0 {
                tokio::task::yield_now().await;
            }
        })
        .await
        .unwrap();
    }

    #[tokio::test]
    async fn oversized_directory_and_duplicate_settings_are_unknown() {
        use sodashitsu_persist::operation::Outcome;
        let root = tempfile::tempdir().unwrap();
        let large = root.path().join("large.json");
        std::fs::write(
            &large,
            serde_json::to_vec(&json!({"hooks":{},"secret":"x".repeat(256*1024)})).unwrap(),
        )
        .unwrap();
        let directory = root.path().join("directory.json");
        std::fs::create_dir(&directory).unwrap();
        let duplicate = root.path().join("duplicate.json");
        std::fs::write(&duplicate, b"{\"hooks\":{},\"hooks\":{}}").unwrap();
        let sources = RootSources {
            path: Some(root.path().as_os_str().to_owned()),
            muse_anchor: None,
            files: [
                Some(large),
                Some(directory),
                Some(duplicate),
                None,
                None,
                None,
                None,
            ],
        };
        let result = OperationPool::new()
            .start(std::time::Duration::from_secs(2), move |ctx| {
                read(ctx, &sources)
            })
            .unwrap()
            .wait()
            .await;
        let Outcome::Finished(Ok(status)) = result else {
            panic!("bounded configuration inspection failed");
        };
        assert_eq!(status.agents.claude.hook, HookStatus::Unknown);
        assert_eq!(status.agents.codex.hook, HookStatus::Unknown);
        assert_eq!(status.agents.copilot.hook, HookStatus::Unknown);
    }
}
