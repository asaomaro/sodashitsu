//! Semantic operations shared by the UI and `sodactl plugin call`.
//!
//! All input validation (types, lengths, formats, enums, unknown keys) is
//! enforced fail-closed here before reaching the data or agent layers.

use crate::agents::{
    AGENT_KINDS, AgentView, AgentsManager, AvailableKinds, LOG_LEVELS, LogEntry, OpContext,
    PaneInfo, RelatedAgent, Settings, WORKER_STATUSES, is_valid_model, is_valid_pane_id,
    is_valid_worker_slug,
};
use crate::data::{
    self, BacklogFile, Overview, StatusCache, WaitMode, WorkSummary, is_valid_doc_name,
    is_valid_read_slug,
};
use crate::{PluginError, Result, clip_hard};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};
use std::collections::HashMap;
use std::path::Path;

pub const TEXT_MAX_BYTES: usize = 16 * 1024;
pub const RESULT_MAX_BYTES: usize = 200 * 1024;

/// Operation definitions for Sodashitsu's `app.register` RPC (`input_schema` in snake_case).
pub fn operation_definitions() -> Vec<Value> {
    let slug_schema = json!({
        "type": "string",
        "pattern": "^[A-Za-z0-9][A-Za-z0-9._-]{0,127}$",
        "description": "作業の名前（aidev の work の slug。日付の付いたフォルダ名も可）"
    });
    let fresh_schema = json!({
        "type": "boolean",
        "description": "再開できる会話があっても、新しい会話で始める（前の会話の ID は previousSessions に残す）"
    });
    let text_schema = json!({ "type": "string", "minLength": 1, "maxLength": 16384 });
    let kind_schema = json!({
        "enum": ["", "claude", "codex", "copilot", "bob"],
        "description": "種類（空なら設定の既定）。選べるのは Sodashitsu の設定「エージェント連携」で導入済みのものだけ（agents-list の kinds.available）"
    });
    let pane_schema = json!({
        "type": "string",
        "pattern": "^[0-9a-f][0-9a-f-]{3,63}$",
        "description": "pane の ID（UUID または先頭 4 文字以上）"
    });

    let obj = |props: Value, required: &[&str]| {
        let mut m = Map::new();
        m.insert("type".to_owned(), json!("object"));
        m.insert("properties".to_owned(), props);
        if !required.is_empty() {
            m.insert("required".to_owned(), json!(required));
        }
        m.insert("additionalProperties".to_owned(), json!(false));
        Value::Object(m)
    };

    vec![
        json!({
            "name": "works-list",
            "description": "作業の一覧（slug・current・next・mode・profile・state・tasks の進み・担当の状態）。all を省くと進行中だけ",
            "input_schema": obj(json!({ "all": { "type": "boolean" } }), &[])
        }),
        json!({
            "name": "work-get",
            "description": "作業の詳細（state・工程・tasks・文書の一覧・events・担当）",
            "input_schema": obj(json!({ "slug": { "type": "string", "minLength": 1, "maxLength": 128 } }), &["slug"])
        }),
        json!({
            "name": "work-doc",
            "description": "作業の文書の本文（作業フォルダ直下の *.md。512 KiB で切る）",
            "input_schema": obj(json!({ "slug": { "type": "string", "minLength": 1, "maxLength": 128 }, "name": { "type": "string", "minLength": 1, "maxLength": 120 } }), &["slug", "name"])
        }),
        json!({
            "name": "backlog-list",
            "description": "backlog のファイルごとの未着手の数と項目（先頭 50 件）",
            "input_schema": obj(json!({}), &[])
        }),
        json!({
            "name": "agents-list",
            "description": "監督・担当のエージェント（セッション ID・状態・pane・設定）と、選べる種類 kinds（available＝起動先で選べる種類。operator=trueは操作元のClaude/Codexで起動時確認。legacy＝古いサーバ）",
            "input_schema": obj(json!({}), &[])
        }),
        json!({
            "name": "supervisor-start",
            "description": "監督エージェントを起動する（動いていれば何もしない）。接続先は導入済みのclaude|codex|copilot|bob。操作元はclaude|codex、起動要求の承認が必要、モデル引数は未対応",
            "input_schema": obj(json!({ "kind": kind_schema, "model": { "type": "string", "maxLength": 64 }, "fresh": fresh_schema }), &[])
        }),
        json!({
            "name": "supervisor-resume",
            "description": "接続先モードの監督を記録したセッションIDで再開。操作元モードは操作元の作業ペインで確認する",
            "input_schema": obj(json!({}), &[])
        }),
        json!({
            "name": "supervisor-prompt",
            "description": "監督へ追加指示。操作元モードは受付後、同じ担当が待機になったときだけ送信（状態はagents-list）",
            "input_schema": obj(json!({ "text": text_schema }), &["text"])
        }),
        json!({
            "name": "worker-start",
            "description": "設定の起動先で担当を起動。接続先は新しい作業paneと監督への線、操作元は起動要求を作り利用者の承認を待つ",
            "input_schema": obj(json!({ "slug": slug_schema, "instruction": { "type": "string", "maxLength": 16384 }, "kind": kind_schema, "model": { "type": "string", "maxLength": 64 }, "fresh": fresh_schema }), &["slug"])
        }),
        json!({
            "name": "worker-resume",
            "description": "接続先モードの担当を記録したセッションIDで再開。操作元では新しい会話での起動を選ぶ",
            "input_schema": obj(json!({ "slug": slug_schema }), &["slug"])
        }),
        json!({
            "name": "worker-prompt",
            "description": "担当へ追加指示。操作元モードは受付後、同じ担当の待機時に送信（状態はagents-list）",
            "input_schema": obj(json!({ "slug": slug_schema, "text": text_schema }), &["slug", "text"])
        }),
        json!({
            "name": "worker-report",
            "description": "担当から監督・利用者への報告（progress|done|question|blocked|failed）。担当が呼ぶ",
            "input_schema": obj(json!({ "slug": slug_schema, "status": { "enum": WORKER_STATUSES }, "message": text_schema }), &["slug", "status", "message"])
        }),
        json!({
            "name": "report",
            "description": "監督から利用者への知らせ。アプリのログに出す（level: info|warn|question）",
            "input_schema": obj(json!({ "message": text_schema, "level": { "enum": LOG_LEVELS } }), &["message"])
        }),
        json!({
            "name": "work-agents",
            "description": "作業の担当と、担当が起こした関連するエージェント（グラフの線で連なるもの＋登録分）",
            "input_schema": obj(json!({ "slug": slug_schema }), &["slug"])
        }),
        json!({
            "name": "work-agent-register",
            "description": "担当が、自分で起こした別のエージェントの pane を、作業の関連として登録する（線が自動で引かれないときの保険）",
            "input_schema": obj(json!({ "slug": slug_schema, "paneId": pane_schema }), &["slug", "paneId"])
        }),
        json!({
            "name": "work-agent-prompt",
            "description": "作業の担当または関連するエージェントへ指示を送る",
            "input_schema": obj(json!({ "slug": slug_schema, "paneId": pane_schema, "text": text_schema }), &["slug", "paneId", "text"])
        }),
        json!({
            "name": "work-agent-read",
            "description": "作業の担当または関連するエージェントの画面の末尾を読む",
            "input_schema": obj(json!({ "slug": slug_schema, "paneId": pane_schema, "lines": { "type": "integer", "minimum": 1, "maximum": 200 } }), &["slug", "paneId"])
        }),
        json!({
            "name": "log-list",
            "description": "アプリのログ（新しい順）",
            "input_schema": obj(json!({ "limit": { "type": "integer", "minimum": 1, "maximum": 300 } }), &[])
        }),
        json!({
            "name": "refresh",
            "description": ".aidev と台帳を読み直して画面を更新する",
            "input_schema": obj(json!({}), &[])
        }),
    ]
}

// ---- Input Validation ---------------------------------------------------------------------------

fn only<'a>(params: &'a Value, allowed: &[&str]) -> Result<&'a Map<String, Value>> {
    static EMPTY: std::sync::OnceLock<Map<String, Value>> = std::sync::OnceLock::new();
    if params.is_null() {
        return Ok(EMPTY.get_or_init(Map::new));
    }
    let Some(obj) = params.as_object() else {
        return Err(PluginError::expected(
            "パラメータは JSON オブジェクトで指定してください",
        ));
    };
    for key in obj.keys() {
        if !allowed.contains(&key.as_str()) {
            return Err(PluginError::expected(format!(
                "知らないパラメータです: {}",
                clip_hard(key, 40)
            )));
        }
    }
    Ok(obj)
}

fn has_disallowed_control(s: &str) -> bool {
    s.chars().any(|c| {
        let code = c as u32;
        (code <= 0x08)
            || code == 0x0b
            || code == 0x0c
            || (0x0e..=0x1f).contains(&code)
            || code == 0x7f
    })
}

fn check_text(value: Option<&Value>, label: &str, required: bool) -> Result<String> {
    let Some(v) = value else {
        return if required {
            Err(PluginError::expected(format!(
                "{label}は文字列で指定してください"
            )))
        } else {
            Ok(String::new())
        };
    };
    let Some(s) = v.as_str() else {
        return Err(PluginError::expected(format!(
            "{label}は文字列で指定してください"
        )));
    };
    if has_disallowed_control(s) {
        return Err(PluginError::expected(format!(
            "{label}に制御文字は使えません"
        )));
    }
    if s.len() > TEXT_MAX_BYTES {
        return Err(PluginError::expected(format!("{label}は 16 KiB までです")));
    }
    let trimmed = s.trim();
    if required && trimmed.is_empty() {
        return Err(PluginError::expected(format!("{label}が空です")));
    }
    Ok(trimmed.to_owned())
}

pub fn check_worker_slug(value: Option<&Value>) -> Result<String> {
    let Some(s) = value.and_then(Value::as_str) else {
        return Err(PluginError::expected(
            "slug は英数字と . _ - の 1〜128 文字です（先頭は英数字）",
        ));
    };
    if !is_valid_worker_slug(s) {
        return Err(PluginError::expected(
            "slug は英数字と . _ - の 1〜128 文字です（先頭は英数字）",
        ));
    }
    Ok(s.to_owned())
}

fn check_read_slug(value: Option<&Value>) -> Result<String> {
    let Some(s) = value.and_then(Value::as_str) else {
        return Err(PluginError::expected("作業名の書式が不正です"));
    };
    if !is_valid_read_slug(s) {
        return Err(PluginError::expected("作業名の書式が不正です"));
    }
    Ok(s.to_owned())
}

fn check_doc_name(value: Option<&Value>) -> Result<String> {
    let Some(s) = value.and_then(Value::as_str) else {
        return Err(PluginError::expected(
            "文書名が不正です（作業フォルダ直下の *.md だけ）",
        ));
    };
    if !is_valid_doc_name(s) {
        return Err(PluginError::expected(
            "文書名が不正です（作業フォルダ直下の *.md だけ）",
        ));
    }
    Ok(s.to_owned())
}

fn check_bool(value: Option<&Value>, label: &str) -> Result<bool> {
    match value {
        None => Ok(false),
        Some(v) => v
            .as_bool()
            .ok_or_else(|| PluginError::expected(format!("{label} は true か false です"))),
    }
}

fn check_kind(value: Option<&Value>) -> Result<String> {
    match value {
        None => Ok(String::new()),
        Some(v) => {
            let Some(s) = v.as_str() else {
                return Err(PluginError::expected(format!(
                    "種類は {} です",
                    AGENT_KINDS.join(" か ")
                )));
            };
            if s.is_empty() || AGENT_KINDS.contains(&s) {
                Ok(s.to_owned())
            } else {
                Err(PluginError::expected(format!(
                    "種類は {} です",
                    AGENT_KINDS.join(" か ")
                )))
            }
        }
    }
}

fn check_pane_id(value: Option<&Value>) -> Result<String> {
    let Some(s) = value.and_then(Value::as_str) else {
        return Err(PluginError::expected("pane の ID の書式が不正です"));
    };
    if !is_valid_pane_id(s) {
        return Err(PluginError::expected("pane の ID の書式が不正です"));
    }
    Ok(s.to_owned())
}

fn check_model(value: Option<&Value>) -> Result<String> {
    match value {
        None => Ok(String::new()),
        Some(v) => {
            let Some(s) = v.as_str() else {
                return Err(PluginError::expected(
                    "モデル名は英数字と . _ - [ ] の 1〜64 文字です",
                ));
            };
            if s.is_empty() || is_valid_model(s) {
                Ok(s.to_owned())
            } else {
                Err(PluginError::expected(
                    "モデル名は英数字と . _ - [ ] の 1〜64 文字です",
                ))
            }
        }
    }
}

fn check_int_range(
    value: Option<&Value>,
    default: u32,
    min: u32,
    max: u32,
    label: &str,
) -> Result<u32> {
    let Some(v) = value else {
        return Ok(default);
    };
    let Some(n) = v.as_i64() else {
        return Err(PluginError::expected(format!(
            "{label} は {min}〜{max} の整数です"
        )));
    };
    if n < i64::from(min) || n > i64::from(max) {
        return Err(PluginError::expected(format!(
            "{label} は {min}〜{max} の整数です"
        )));
    }
    Ok(n as u32)
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ValidatedOp {
    WorksList {
        all: bool,
    },
    WorkGet {
        slug: String,
    },
    WorkDoc {
        slug: String,
        name: String,
    },
    BacklogList,
    AgentsList,
    SupervisorStart {
        kind: String,
        model: String,
        fresh: bool,
    },
    SupervisorResume,
    SupervisorPrompt {
        text: String,
    },
    WorkerStart {
        slug: String,
        instruction: String,
        kind: String,
        model: String,
        fresh: bool,
    },
    WorkerResume {
        slug: String,
    },
    WorkerPrompt {
        slug: String,
        text: String,
    },
    WorkerReport {
        slug: String,
        status: String,
        message: String,
    },
    Report {
        message: String,
        level: String,
    },
    WorkAgents {
        slug: String,
    },
    WorkAgentRegister {
        slug: String,
        pane_id: String,
    },
    WorkAgentPrompt {
        slug: String,
        pane_id: String,
        text: String,
    },
    WorkAgentRead {
        slug: String,
        pane_id: String,
        lines: u32,
    },
    LogList {
        limit: u32,
    },
    Refresh,
}

pub fn validate_params(name: &str, params: &Value) -> Result<ValidatedOp> {
    match name {
        "works-list" => {
            let o = only(params, &["all"])?;
            Ok(ValidatedOp::WorksList {
                all: check_bool(o.get("all"), "all")?,
            })
        }
        "work-get" => {
            let o = only(params, &["slug"])?;
            Ok(ValidatedOp::WorkGet {
                slug: check_read_slug(o.get("slug"))?,
            })
        }
        "work-doc" => {
            let o = only(params, &["slug", "name"])?;
            Ok(ValidatedOp::WorkDoc {
                slug: check_read_slug(o.get("slug"))?,
                name: check_doc_name(o.get("name"))?,
            })
        }
        "backlog-list" => {
            only(params, &[])?;
            Ok(ValidatedOp::BacklogList)
        }
        "agents-list" => {
            only(params, &[])?;
            Ok(ValidatedOp::AgentsList)
        }
        "supervisor-start" => {
            let o = only(params, &["kind", "model", "fresh"])?;
            Ok(ValidatedOp::SupervisorStart {
                kind: check_kind(o.get("kind"))?,
                model: check_model(o.get("model"))?,
                fresh: check_bool(o.get("fresh"), "fresh")?,
            })
        }
        "supervisor-resume" => {
            only(params, &[])?;
            Ok(ValidatedOp::SupervisorResume)
        }
        "supervisor-prompt" => {
            let o = only(params, &["text"])?;
            Ok(ValidatedOp::SupervisorPrompt {
                text: check_text(o.get("text"), "指示", true)?,
            })
        }
        "worker-start" => {
            let o = only(params, &["slug", "instruction", "kind", "model", "fresh"])?;
            Ok(ValidatedOp::WorkerStart {
                slug: check_worker_slug(o.get("slug"))?,
                instruction: check_text(o.get("instruction"), "指示", false)?,
                kind: check_kind(o.get("kind"))?,
                model: check_model(o.get("model"))?,
                fresh: check_bool(o.get("fresh"), "fresh")?,
            })
        }
        "worker-resume" => {
            let o = only(params, &["slug"])?;
            Ok(ValidatedOp::WorkerResume {
                slug: check_worker_slug(o.get("slug"))?,
            })
        }
        "worker-prompt" => {
            let o = only(params, &["slug", "text"])?;
            Ok(ValidatedOp::WorkerPrompt {
                slug: check_worker_slug(o.get("slug"))?,
                text: check_text(o.get("text"), "指示", true)?,
            })
        }
        "worker-report" => {
            let o = only(params, &["slug", "status", "message"])?;
            let status = o
                .get("status")
                .and_then(Value::as_str)
                .filter(|s| WORKER_STATUSES.contains(s))
                .ok_or_else(|| {
                    PluginError::expected(format!(
                        "status は {} のどれかです",
                        WORKER_STATUSES.join("・")
                    ))
                })?
                .to_owned();
            Ok(ValidatedOp::WorkerReport {
                slug: check_worker_slug(o.get("slug"))?,
                status,
                message: check_text(o.get("message"), "報告", true)?,
            })
        }
        "report" => {
            let o = only(params, &["message", "level"])?;
            let level = match o.get("level") {
                None => "info".to_owned(),
                Some(v) => v
                    .as_str()
                    .filter(|l| LOG_LEVELS.contains(l))
                    .ok_or_else(|| {
                        PluginError::expected(format!(
                            "level は {} のどれかです",
                            LOG_LEVELS.join("・")
                        ))
                    })?
                    .to_owned(),
            };
            Ok(ValidatedOp::Report {
                message: check_text(o.get("message"), "知らせ", true)?,
                level,
            })
        }
        "work-agents" => {
            let o = only(params, &["slug"])?;
            Ok(ValidatedOp::WorkAgents {
                slug: check_worker_slug(o.get("slug"))?,
            })
        }
        "work-agent-register" => {
            let o = only(params, &["slug", "paneId"])?;
            Ok(ValidatedOp::WorkAgentRegister {
                slug: check_worker_slug(o.get("slug"))?,
                pane_id: check_pane_id(o.get("paneId"))?,
            })
        }
        "work-agent-prompt" => {
            let o = only(params, &["slug", "paneId", "text"])?;
            Ok(ValidatedOp::WorkAgentPrompt {
                slug: check_worker_slug(o.get("slug"))?,
                pane_id: check_pane_id(o.get("paneId"))?,
                text: check_text(o.get("text"), "指示", true)?,
            })
        }
        "work-agent-read" => {
            let o = only(params, &["slug", "paneId", "lines"])?;
            Ok(ValidatedOp::WorkAgentRead {
                slug: check_worker_slug(o.get("slug"))?,
                pane_id: check_pane_id(o.get("paneId"))?,
                lines: check_int_range(o.get("lines"), 60, 1, 200, "lines")?,
            })
        }
        "log-list" => {
            let o = only(params, &["limit"])?;
            Ok(ValidatedOp::LogList {
                limit: check_int_range(o.get("limit"), 50, 1, 300, "limit")?,
            })
        }
        "refresh" => {
            only(params, &[])?;
            Ok(ValidatedOp::Refresh)
        }
        _ => Err(PluginError::expected("未対応の操作です")),
    }
}

/// Convert string-only UI `display.action` values (e.g. `fresh: "true"`) to JSON booleans.
pub fn from_ui(data: &Value) -> Value {
    let Some(obj) = data.as_object() else {
        return data.clone();
    };
    let mut out = obj.clone();
    if let Some(v) = out.get("fresh").and_then(Value::as_str) {
        match v {
            "true" => {
                out.insert("fresh".to_owned(), Value::Bool(true));
            }
            "false" | "" => {
                out.insert("fresh".to_owned(), Value::Bool(false));
            }
            _ => {}
        }
    }
    Value::Object(out)
}

// ---- Model & Summary ----------------------------------------------------------------------------

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkWithWorker {
    #[serde(flatten)]
    pub summary: WorkSummary,
    pub worker: Option<AgentView>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Model {
    pub project: String,
    pub root: String,
    pub available: bool,
    pub cli: bool,
    pub truncated: bool,
    pub total: usize,
    pub current: Option<String>,
    pub works: Vec<WorkWithWorker>,
    pub backlog: Vec<BacklogFile>,
    pub supervisor: Option<AgentView>,
    pub workers: Vec<AgentView>,
    pub settings: Settings,
    pub kinds: AvailableKinds,
    pub log: Vec<LogEntry>,
    pub related: Vec<RelatedAgent>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CurrentSummary {
    pub slug: String,
    pub phase: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModelSummary {
    pub supervisor: String,
    pub active: usize,
    pub current: Option<CurrentSummary>,
    pub working: usize,
    pub blocked: usize,
    pub questions: usize,
}

pub async fn build_model(
    root: &Path,
    panes: &[PaneInfo],
    cache: &StatusCache,
    agents: &AgentsManager,
    loaded: Option<Overview>,
    wait: WaitMode,
) -> Result<Model> {
    let overview = match loaded {
        Some(o) => o,
        None => data::load_overview(root, cache, wait, None).await,
    };
    let (agent_state, related_by_slug) = tokio::join!(
        agents.overview(root, panes, 60),
        agents.related(root, panes, false),
    );
    let agent_state = agent_state?;
    let related_by_slug = related_by_slug.unwrap_or_default();
    let worker_by_slug: HashMap<&str, &AgentView> = agent_state
        .workers
        .iter()
        .filter_map(|w| w.slug.as_deref().map(|s| (s, w)))
        .collect();
    let works = overview
        .works
        .into_iter()
        .map(|w| {
            let worker = worker_by_slug.get(w.slug.as_str()).cloned().cloned();
            WorkWithWorker { summary: w, worker }
        })
        .collect();
    let root_str = root.to_string_lossy().to_string();
    let project = root
        .file_name()
        .and_then(|s| s.to_str())
        .filter(|s| !s.is_empty())
        .unwrap_or(&root_str)
        .to_owned();
    let related: Vec<RelatedAgent> = related_by_slug.into_values().flatten().collect();

    Ok(Model {
        project,
        root: root_str,
        available: overview.available,
        cli: overview.cli,
        truncated: overview.truncated,
        total: overview.total,
        current: overview.current,
        works,
        backlog: overview.backlog,
        supervisor: agent_state.supervisor,
        workers: agent_state.workers,
        settings: agent_state.settings,
        kinds: agent_state.kinds,
        log: agent_state.log,
        related,
    })
}

pub fn summarize(model: &Model) -> ModelSummary {
    let active = model
        .works
        .iter()
        .filter(|w| w.summary.state == "active")
        .count();
    let current = model
        .works
        .iter()
        .find(|w| w.summary.is_current)
        .map(|w| CurrentSummary {
            slug: w.summary.slug.clone(),
            phase: w.summary.current.clone(),
        });
    let alive_workers: Vec<&AgentView> = model.workers.iter().filter(|w| w.alive).collect();
    let working = alive_workers
        .iter()
        .filter(|w| w.status == "working")
        .count();
    let blocked = alive_workers
        .iter()
        .filter(|w| w.status == "blocked")
        .count();
    let questions = model
        .log
        .iter()
        .filter(|e| e.level.as_deref() == Some("question"))
        .count();
    ModelSummary {
        supervisor: model
            .supervisor
            .as_ref()
            .map(|s| s.status.clone())
            .unwrap_or_else(|| "none".to_owned()),
        active,
        current,
        working,
        blocked,
        questions,
    }
}

// ---- Result Sizing ------------------------------------------------------------------------------

fn json_bytes(v: &Value) -> usize {
    serde_json::to_vec(v).map(|b| b.len()).unwrap_or(usize::MAX)
}

fn cut_utf8_bytes(text: &str, max_bytes: usize) -> String {
    if text.len() <= max_bytes {
        return text.to_owned();
    }
    let mut end = max_bytes;
    while end > 0 && !text.is_char_boundary(end) {
        end -= 1;
    }
    text[..end].to_owned()
}

fn fit_array(mut result: Value, key: &str, max: usize) -> Value {
    if let Some(obj) = result.as_object_mut()
        && let Some(arr) = obj.get(key).and_then(Value::as_array).cloned()
    {
        let mut cur = arr;
        while cur.len() > 1 {
            let mut probe = obj.clone();
            probe.insert(key.to_owned(), Value::Array(cur.clone()));
            probe.insert("truncated".to_owned(), Value::Bool(true));
            if key == "works" {
                probe.insert("shown".to_owned(), json!(cur.len()));
            }
            if json_bytes(&Value::Object(probe)) <= max {
                break;
            }
            let next_len = ((cur.len() as f64) * 0.7).floor().max(1.0) as usize;
            cur.truncate(next_len);
        }
        let shown = cur.len();
        obj.insert(key.to_owned(), Value::Array(cur));
        obj.insert("truncated".to_owned(), Value::Bool(true));
        if key == "works" {
            obj.insert("shown".to_owned(), json!(shown));
        }
    }
    result
}

pub fn fit_result(name: &str, result: Value, max: usize) -> Result<Value> {
    let orig_bytes = json_bytes(&result);
    if orig_bytes <= max {
        return Ok(result);
    }
    let mut out = result;
    if name == "work-doc"
        && let Some(obj) = out.as_object_mut()
        && let Some(text) = obj.get("text").and_then(Value::as_str).map(str::to_owned)
    {
        let mut empty = obj.clone();
        empty.insert("text".to_owned(), Value::String(String::new()));
        let base_size = json_bytes(&Value::Object(empty));
        let room = max.saturating_sub(base_size).saturating_sub(1024).max(1024);
        obj.insert(
            "text".to_owned(),
            Value::String(cut_utf8_bytes(&text, room)),
        );
        obj.insert("truncated".to_owned(), Value::Bool(true));
    } else if name == "log-list" {
        out = fit_array(out, "log", max);
    } else if name == "works-list" {
        out = fit_array(out, "works", max);
    } else if name == "backlog-list" {
        out = fit_array(out, "backlog", max);
    }
    if json_bytes(&out) > max {
        return Err(PluginError::expected(format!(
            "結果が大きすぎます（{} KiB）。範囲を絞ってください",
            (orig_bytes as f64 / 1024.0).round() as usize
        )));
    }
    Ok(out)
}

// ---- Dispatcher ---------------------------------------------------------------------------------

#[derive(Clone)]
pub struct Operations {
    pub cache: StatusCache,
    pub agents: AgentsManager,
}

impl Operations {
    pub fn new(cache: StatusCache, agents: AgentsManager) -> Self {
        Self { cache, agents }
    }

    pub async fn call(
        &self,
        name: &str,
        params: &Value,
        ctx: &OpContext,
        source: &str,
    ) -> Result<Value> {
        let op = validate_params(name, params)?;
        let raw = match op {
            ValidatedOp::WorksList { all } => {
                let model = build_model(
                    &ctx.root,
                    &ctx.panes,
                    &self.cache,
                    &self.agents,
                    None,
                    WaitMode::IfEmpty,
                )
                .await?;
                let works: Vec<WorkWithWorker> = if all {
                    model.works
                } else {
                    model
                        .works
                        .into_iter()
                        .filter(|w| w.summary.state == "active")
                        .collect()
                };
                json!({
                    "available": model.available,
                    "total": model.total,
                    "shown": works.len(),
                    "truncated": model.truncated,
                    "current": model.current,
                    "cli": model.cli,
                    "works": works,
                })
            }
            ValidatedOp::WorkGet { slug } => {
                let (detail, state) = tokio::join!(
                    data::load_work_detail(&ctx.root, &slug, &self.cache, WaitMode::IfEmpty),
                    self.agents.overview(&ctx.root, &ctx.panes, 60),
                );
                let detail = detail?;
                let state = state?;
                let worker = state
                    .workers
                    .into_iter()
                    .find(|w| w.slug.as_deref() == Some(slug.as_str()));
                let mut val = serde_json::to_value(detail)
                    .map_err(|e| PluginError::internal(format!("詳細シリアライズ失敗: {e}")))?;
                if let Some(obj) = val.as_object_mut() {
                    obj.insert("worker".to_owned(), serde_json::to_value(worker).unwrap());
                }
                val
            }
            ValidatedOp::WorkDoc { slug, name } => {
                let doc = data::load_doc(&ctx.root, &slug, &name).await?;
                serde_json::to_value(doc)
                    .map_err(|e| PluginError::internal(format!("文書シリアライズ失敗: {e}")))?
            }
            ValidatedOp::BacklogList => {
                let model = build_model(
                    &ctx.root,
                    &ctx.panes,
                    &self.cache,
                    &self.agents,
                    None,
                    WaitMode::NoWait,
                )
                .await?;
                let todo: usize = model.backlog.iter().map(|b| b.todo).sum();
                json!({ "backlog": model.backlog, "todo": todo })
            }
            ValidatedOp::AgentsList => {
                let state = self.agents.overview(&ctx.root, &ctx.panes, 60).await?;
                json!({
                    "supervisor": state.supervisor,
                    "workers": state.workers,
                    "settings": state.settings,
                    "kinds": state.kinds,
                })
            }
            ValidatedOp::SupervisorStart { kind, model, fresh } => {
                self.agents
                    .start_supervisor(&ctx.root, ctx, &kind, &model, fresh)
                    .await?
            }
            ValidatedOp::SupervisorResume => self.agents.resume_supervisor(&ctx.root, ctx).await?,
            ValidatedOp::SupervisorPrompt { text } => {
                self.agents
                    .prompt_supervisor(&ctx.root, ctx, &text, source)
                    .await?
            }
            ValidatedOp::WorkerStart {
                slug,
                instruction,
                kind,
                model,
                fresh,
            } => {
                self.agents
                    .start_worker(&ctx.root, ctx, &slug, &instruction, &kind, &model, fresh)
                    .await?
            }
            ValidatedOp::WorkerResume { slug } => {
                self.agents.resume_worker(&ctx.root, ctx, &slug).await?
            }
            ValidatedOp::WorkerPrompt { slug, text } => {
                self.agents
                    .prompt_worker(&ctx.root, ctx, &slug, &text, source)
                    .await?
            }
            ValidatedOp::WorkerReport {
                slug,
                status,
                message,
            } => {
                self.agents
                    .report_worker(&ctx.root, ctx, &slug, &status, &message)
                    .await?
            }
            ValidatedOp::Report { message, level } => {
                self.agents.report(&ctx.root, &message, &level).await?
            }
            ValidatedOp::WorkAgents { slug } => {
                let (state, rel) = tokio::join!(
                    self.agents.overview(&ctx.root, &ctx.panes, 60),
                    self.agents.related(&ctx.root, &ctx.panes, true),
                );
                let state = state?;
                let rel = rel?;
                let worker = state
                    .workers
                    .into_iter()
                    .find(|w| w.slug.as_deref() == Some(slug.as_str()));
                let agents = rel.get(&slug).cloned().unwrap_or_default();
                json!({ "slug": slug, "worker": worker, "agents": agents })
            }
            ValidatedOp::WorkAgentRegister { slug, pane_id } => {
                self.agents
                    .register_related(&ctx.root, ctx, &slug, &pane_id)
                    .await?
            }
            ValidatedOp::WorkAgentPrompt {
                slug,
                pane_id,
                text,
            } => {
                self.agents
                    .prompt_related(&ctx.root, ctx, &slug, &pane_id, &text, source)
                    .await?
            }
            ValidatedOp::WorkAgentRead {
                slug,
                pane_id,
                lines,
            } => {
                self.agents
                    .read_related(&ctx.root, ctx, &slug, &pane_id, lines)
                    .await?
            }
            ValidatedOp::LogList { limit } => {
                self.agents.log_list(&ctx.root, limit as usize).await?
            }
            ValidatedOp::Refresh => json!({ "updated": true }),
        };
        fit_result(name, raw, RESULT_MAX_BYTES)
    }

    pub async fn delegate(&self, ctx: &OpContext, slug: &str) -> Result<Value> {
        let clean = check_worker_slug(Some(&Value::String(slug.to_owned())))?;
        self.agents.delegate(&ctx.root, ctx, &clean).await
    }
}
