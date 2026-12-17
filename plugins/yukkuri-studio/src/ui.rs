use crate::audit_ui::audit_ui;
use crate::completion::completion_labels;
use crate::delivery::{delivery_fields, delivery_summary};
use crate::model::{
    ARTIFACTS, MAX_CONCURRENT_VIDEOS, STAGE_NAMES, STAGES, artifact_name, concurrency_limit,
    preview_size_limit,
};
use crate::operation_state::{WorkerInfo, operation_block};
use crate::preview::preview_popup;
use crate::search::{production_status, search_projects};
use crate::series::{MV_STAGE_NAMES, SERIES_CHOICES, is_mv, series_of};
use crate::youtube_ui::{
    playlists_ui, thumbnail_ui, youtube_summary, youtube_table_cells, youtube_ui,
};
use crate::{escape_html, now_ms, parse_iso_ms, pid_alive};
use regex::Regex;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::OnceLock;
use uuid::Uuid;

pub fn esc(x: &str) -> String {
    escape_html(x)
}

const CSS: &str = r####"<style>[hidden]{display:none!important}*{box-sizing:border-box}body{margin:0;background:var(--soda-bg);color:var(--soda-fg);font:14px/1.6 system-ui}main{padding:16px;max-width:1160px;margin:auto}main:has(>[data-studio-screen]){width:100%;max-width:none;margin:0;height:100vh;display:flex;flex-direction:column;overflow:hidden}main:has(>[data-studio-screen])>h1,main:has(>[data-studio-screen])>.muted,main:has(>[data-studio-screen])>.card,main:has(>[data-studio-screen])>.studio-nav{flex-shrink:0}main>[data-studio-screen]{flex:1;min-height:0;overflow:auto;position:relative}h1{font-size:20px;margin:0 0 4px}h2{font-size:15px;margin:14px 0 8px}.muted,small{opacity:.75}.card{padding:12px;margin:10px 0;border:1px solid var(--soda-menu-border);border-radius:10px;background:var(--soda-menu-bg)}button,input,textarea,select{font:inherit;color:inherit;background:var(--soda-subtle-bg);border:1px solid var(--soda-menu-border);border-radius:6px;padding:5px 8px}option{background:var(--soda-menu-bg);color:var(--soda-fg)}button{cursor:pointer}button:hover{border-color:var(--soda-accent)}input,textarea,select{width:100%;margin:4px 0 8px}button:disabled{opacity:.7;cursor:default}.row{display:flex;align-items:center;gap:8px;flex-wrap:wrap}.row>*{flex:0 1 auto}.stage{display:grid;grid-template-columns:1fr auto;gap:8px;padding:5px 0;border-bottom:1px solid var(--soda-menu-border)}.badge{font-size:12px;border:1px solid var(--soda-menu-border);border-radius:20px;padding:1px 8px}.done{color:#70d8a0}.failed{color:var(--soda-error-fg)}.working,.review{color:var(--soda-warn-fg)}progress{width:100%;height:6px;accent-color:var(--soda-accent)}pre{white-space:pre-wrap;overflow-wrap:anywhere;font-size:12px}.title{font-size:16px;font-weight:600}label{display:block}a{color:var(--soda-accent)}.studio-nav{display:flex;gap:8px;padding:14px 0;margin-bottom:12px;border-bottom:1px solid var(--soda-menu-border)}.studio-nav button[aria-current="page"]{background:var(--soda-accent);color:var(--soda-bg);font-weight:700}.production-table-scroll{overflow-x:auto}.production-table{width:100%;min-width:1540px;border-collapse:collapse;table-layout:fixed}.production-table th,.production-table td{padding:10px 8px;border-bottom:1px solid var(--soda-menu-border);white-space:nowrap;text-align:left;font-weight:400}.production-table thead th{font-size:12px;opacity:.75}.production-table th:first-child{width:auto}.production-table th:nth-child(2){width:90px}.production-table th:nth-child(3){width:105px}.production-table th:nth-child(4){width:100px}.production-table th:nth-child(5){width:105px}.production-table th:nth-child(6){width:135px}.production-table th:nth-child(7){width:150px}.production-table th:nth-child(8){width:65px}.production-table th:nth-child(9){width:90px}.production-table th:nth-child(10){width:110px}.production-table th:nth-child(11){width:280px}.production-table .source-video{white-space:normal;overflow-wrap:anywhere}.source-video button{max-width:100%;white-space:normal;text-align:left}.production-title{display:block;width:100%;max-width:100%;overflow:hidden;text-overflow:ellipsis;white-space:nowrap;font-weight:600;text-align:left;color:var(--soda-accent);background:transparent;border:0;border-radius:0;padding:0}.production-title:hover{text-decoration:underline}.production-title:focus-visible{outline:2px solid var(--soda-accent);outline-offset:2px}.production-table tbody tr:hover{background:var(--soda-subtle-bg)}h3{font-size:14px;margin:0 0 8px}details{margin:12px 0}.studio-nav{position:sticky;top:0;background:var(--soda-bg);z-index:1}.artifact-list{width:100%;border-collapse:collapse}.artifact-list th,.artifact-list td{padding:10px 8px;border-bottom:1px solid var(--soda-menu-border);text-align:left}.artifact-list td:nth-child(2){overflow-wrap:anywhere}.artifact-list th{white-space:nowrap}.detail-heading h2{font-size:22px;margin:12px 0 4px}.detail-nav{display:flex;gap:8px;flex-wrap:wrap;margin:16px 0;padding-bottom:12px;border-bottom:1px solid var(--soda-menu-border)}.detail-nav [aria-pressed="true"],.detail-nav [aria-current="page"]{border-color:var(--soda-accent);font-weight:700}.stage-editor summary{display:flex;justify-content:space-between;gap:12px;cursor:pointer;padding:10px;border:1px solid var(--soda-menu-border);border-radius:6px}.stage-editor form{padding:12px}.terminal-input{display:flex;align-items:center;gap:8px}.terminal-input input{width:auto;margin:0}[data-studio-terminal]{background:#14151d;border:1px solid var(--soda-menu-border)}.audit,.audit *{min-width:0}.audit{overflow-wrap:anywhere}.audit-fields{margin:8px 0}.audit-fields>div{display:grid;grid-template-columns:minmax(100px,160px) minmax(0,1fr);gap:8px;padding:6px 0;border-bottom:1px solid var(--soda-menu-border)}.audit-fields dt{font-weight:600}.audit-fields dd{margin:0;white-space:pre-wrap;overflow-wrap:anywhere}.audit-files{padding-left:20px}.audit-files small{display:block;overflow-wrap:anywhere}.audit-files li{margin:8px 0}.audit summary{cursor:pointer}.youtube-text{font:inherit;overflow-wrap:anywhere;white-space:pre-wrap}.youtube-counts{display:flex;gap:24px;flex-wrap:wrap}.youtube-counts dd{margin:0;font-size:22px;font-weight:700}.youtube-check{display:flex;gap:8px;align-items:center}.youtube-check input{width:auto;margin:0}.youtube-panel{overflow-wrap:anywhere;min-width:0}.youtube-panel form{margin:12px 0}.youtube-panel fieldset{min-width:0}.studio-nav{flex-wrap:wrap}@media(max-width:560px){.audit-fields>div{display:block}.audit-fields dd{margin-top:4px}.audit-files{padding-left:14px}.audit{padding:10px}}.studio-header{display:flex;align-items:center;justify-content:space-between;gap:16px;flex-wrap:wrap;flex-shrink:0;padding-bottom:10px;border-bottom:1px solid var(--soda-menu-border)}.studio-header h1{margin:0;white-space:nowrap}.studio-header .studio-nav{position:static;margin:0;padding:0;border:0;justify-content:flex-end;flex:1;min-width:0;flex-wrap:wrap}.request-nav{flex-shrink:0;margin:8px 0;padding:8px 0}.detail-toolbar{flex-shrink:0;padding:8px 0;border-bottom:1px solid var(--soda-menu-border)}.detail-toolbar .detail-nav{margin:0;padding:0;border:0}.detail-toolbar .row{gap:12px}.studio-notice{flex-shrink:0;max-height:18vh;overflow:auto}.detail-overview{display:flex;align-items:flex-start;gap:16px;margin:14px 0}.detail-overview>div{flex:1;min-width:0}.detail-overview>.video-thumbnail{flex:none}.video-thumbnail{display:block;width:112px;height:63px;object-fit:contain;background:var(--soda-subtle-bg);border-radius:6px;flex-shrink:0}.thumbnail-placeholder{font-size:11px;text-align:center;display:flex;flex-direction:column;justify-content:center;color:var(--soda-fg);opacity:.65}.detail-thumbnail{width:240px;height:135px;max-width:35vw}.video-title-cell{display:flex;align-items:center;gap:10px;min-width:0}.production-table{min-width:2200px}.production-table th:first-child{width:350px}.production-table th:nth-child(12){width:250px}.production-table th:nth-child(2){width:220px}.production-table th:nth-child(3),.production-table th:nth-child(4),.production-table th:nth-child(5){width:100px}.production-table th:nth-child(6){width:90px}.production-table th:nth-child(7){width:105px}.production-table th:nth-child(8){width:100px}.production-table th:nth-child(9){width:105px}.production-table th:nth-child(10){width:135px}.production-table th:nth-child(11){width:150px}.production-table th:nth-child(12){width:65px}.production-table th:nth-child(13){width:90px}.production-table th:nth-child(14){width:110px}.production-table th:nth-child(15){width:280px}.youtube-memberships{white-space:normal!important;overflow-wrap:anywhere}.youtube-summary{padding:12px;border:1px solid var(--soda-menu-border);border-radius:8px;margin:12px 0}.youtube-summary p{margin:4px 0}.youtube-summary .youtube-counts{margin:8px 0}.youtube-summary small{display:block}@media(max-width:600px){main{padding:10px}.studio-header{gap:8px}.studio-header .studio-nav{justify-content:flex-start;flex-basis:100%}.detail-toolbar .row{gap:6px}.detail-toolbar button{padding:5px 7px}.detail-overview{gap:10px}.detail-thumbnail{width:120px;height:68px}.detail-heading h2{font-size:17px;margin-top:0}.youtube-counts{gap:16px}.youtube-counts dd{font-size:18px}}</style>"####;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct AgentKind {
    pub kind: String,
    pub label: String,
    pub available: bool,
}

#[derive(Clone, Debug, Default)]
pub struct RenderContext {
    pub tab_id: Option<String>,
    pub screen: Option<String>,
    pub detail_tab: Option<String>,
    pub playlist_id: Option<String>,
    pub youtube_page: usize,
    pub search_request_id: Option<String>,
    pub fragment: bool,
}

fn status_label(st: &str) -> &'static str {
    match st {
        "pending" => "未着手",
        "working" => "作業中",
        "review" => "確認待ち",
        "done" => "完了",
        "failed" => "要対応",
        _ => "不明",
    }
}

fn agent_state_label(st: &str) -> &'static str {
    match st {
        "working" => "作業中",
        "blocked" => "入力待ち",
        "idle" => "待機中",
        _ => "状態不明",
    }
}

fn button(action: &str, value: &str, text: &str) -> String {
    format!(
        "<button type=\"button\" data-soda-action=\"{action}\" data-soda-value=\"{}\">{}</button>",
        esc(value),
        esc(text)
    )
}

fn source_summary(p: &Value) -> String {
    if p.get("videoType").and_then(Value::as_str) != Some("short") {
        return "—".to_owned();
    }
    let Some(source) = p
        .get("sourceVideo")
        .filter(|s| s.get("status").and_then(Value::as_str) != Some("unknown"))
    else {
        return "元動画未確認".to_owned();
    };
    let title = source.get("title").and_then(Value::as_str).unwrap_or("");
    let main = if let Some(pid) = source.get("projectId").and_then(Value::as_str) {
        button("select", pid, title)
    } else {
        esc(title)
    };
    let chapter = source
        .get("chapter")
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
        .map(|c| format!("<small> · {}</small>", esc(c)))
        .unwrap_or_default();
    let url = source
        .get("url")
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
        .map(|u| {
            format!(
                " · <a href=\"{}\" target=\"_blank\" rel=\"noopener noreferrer\">YouTube</a>",
                esc(u)
            )
        })
        .unwrap_or_default();
    format!("{main}{chapter}{url}")
}

pub fn assignment_active(project: &Value, workers: &[WorkerInfo], time_ms: i64) -> bool {
    let Some(a) = project.get("assignment").filter(|v| v.is_object()) else {
        return false;
    };
    let status = a.get("status").and_then(Value::as_str).unwrap_or("");
    if !matches!(status, "queued" | "starting" | "submitted" | "attention") {
        return false;
    }
    if matches!(status, "queued" | "attention") {
        return true;
    }
    let recent = a
        .get("at")
        .and_then(Value::as_str)
        .and_then(parse_iso_ms)
        .is_some_and(|at| time_ms - at < 30_000);
    let pane_id = a.get("paneId").and_then(Value::as_str);
    recent || workers.iter().any(|w| Some(w.id.as_str()) == pane_id)
}

pub fn library_signature(
    state: &Value,
    workers: &[WorkerInfo],
    kinds: &[AgentKind],
    time_ms: Option<i64>,
) -> String {
    let t = time_ms.unwrap_or_else(now_ms);
    let active_flags: Vec<bool> = state
        .get("projects")
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .map(|p| assignment_active(p, workers, t))
                .collect()
        })
        .unwrap_or_default();
    json!([state, workers, kinds, active_flags]).to_string()
}

fn disable_command_buttons(body: &str) -> String {
    static RE_CMD_FORM: OnceLock<Regex> = OnceLock::new();
    static RE_OPEN_BTN: OnceLock<Regex> = OnceLock::new();
    let re_form = RE_CMD_FORM.get_or_init(|| {
        Regex::new(r#"(?s)<form data-soda-action="(?:manual-delivery|instruction|start-agent|youtube-draft-request)"[^>]*>.*?</form>"#).unwrap()
    });
    let re_btn = RE_OPEN_BTN.get_or_init(|| Regex::new(r"<button([^>]*)>").unwrap());
    let pass1 = re_form.replace_all(body, |caps: &regex::Captures| {
        let form_html = caps.get(0).unwrap().as_str();
        re_btn
            .replace_all(form_html, |bcaps: &regex::Captures| {
                let attrs = bcaps.get(1).unwrap().as_str();
                if attrs.contains("disabled") {
                    bcaps.get(0).unwrap().as_str().to_owned()
                } else {
                    format!("<button disabled{attrs}>")
                }
            })
            .into_owned()
    });
    pass1.replace(
        "<button type=\"button\" data-soda-action=\"job\"",
        "<button disabled type=\"button\" data-soda-action=\"job\"",
    )
}

#[allow(clippy::too_many_arguments)]
pub fn library_ui(
    state: &Value,
    selected: Option<&str>,
    message: &str,
    workers: &[WorkerInfo],
    agent_kinds: &[AgentKind],
    task_supported: bool,
    filters: Option<&Value>,
    context: &RenderContext,
) -> String {
    let projects = state
        .get("projects")
        .and_then(Value::as_array)
        .map(Vec::as_slice)
        .unwrap_or(&[]);
    let p = selected.and_then(|sid| {
        projects
            .iter()
            .find(|item| item.get("id").and_then(Value::as_str) == Some(sid))
    });
    let screen = if p.is_some() {
        "detail"
    } else {
        match context.screen.as_deref() {
            Some(
                s @ ("request" | "free" | "supervisor" | "sessions" | "settings" | "playlists"),
            ) => s,
            _ => "list",
        }
    };

    let nav_items: String = [
        ("request", "依頼"),
        ("list", "制作一覧"),
        ("supervisor", "監督"),
        ("sessions", "セッション一覧"),
        ("playlists", "プレイリスト"),
        ("settings", "設定"),
    ]
    .iter()
    .map(|&(key, label)| {
        let current = screen == key
            || (key == "request" && screen == "free")
            || (screen == "detail" && key == "list");
        format!(
            "<button type=\"button\" data-soda-action=\"navigate\" data-soda-value=\"{key}\"{}>{label}</button>",
            if current { " aria-current=\"page\"" } else { "" }
        )
    })
    .collect();

    let mut body = format!(
        "<header class=\"studio-header\"><h1>Yukkuri Studio</h1><nav class=\"studio-nav\" aria-label=\"Studioの画面\">{nav_items}</nav></header>"
    );
    if !message.is_empty() {
        body.push_str(&format!(
            "<div class=\"card studio-notice\" role=\"status\">{}</div>",
            esc(message)
        ));
    }

    if matches!(screen, "request" | "free") {
        let req_nav: String = [("request", "通常依頼"), ("free", "自由依頼")]
            .iter()
            .map(|&(key, label)| {
                format!(
                    "<button type=\"button\" data-soda-action=\"navigate\" data-soda-value=\"{key}\"{}>{label}</button>",
                    if screen == key { " aria-current=\"page\"" } else { "" }
                )
            })
            .collect();
        body.push_str(&format!(
            "<nav class=\"request-nav detail-nav\" aria-label=\"依頼方法\">{req_nav}</nav>"
        ));
    }

    let detail_active = match context.detail_tab.as_deref() {
        Some(t @ ("progress" | "agent" | "review" | "publish" | "manage" | "youtube")) => t,
        _ => "progress",
    };

    if p.is_some() {
        let tabs_html: String = [
            ("progress", "進捗"),
            ("agent", "担当・指示"),
            ("review", "成果物・レビュー"),
            ("publish", "録画・投稿"),
            ("youtube", "視聴情報・コメント"),
            ("manage", "制作設定"),
        ]
        .iter()
        .map(|&(key, label)| {
            format!(
                "<button type=\"button\" data-detail-tab=\"{key}\" data-soda-action=\"detail-section\" data-soda-value=\"{key}\" aria-pressed=\"{}\">{label}</button>",
                key == detail_active
            )
        })
        .collect();
        body.push_str(&format!(
            "<header class=\"detail-toolbar\"><div class=\"row\">{}<nav class=\"detail-nav\" aria-label=\"制作詳細の操作\">{tabs_html}</nav></div></header>",
            button("select", "", "← 制作一覧")
        ));
    }

    body.push_str(&format!("<section data-studio-screen=\"{screen}\">"));
    let main = state.get("supervisor").filter(|v| v.is_object());
    let main_pane_id = main.and_then(|m| m.get("paneId")).and_then(Value::as_str);
    let main_worker = workers.iter().find(|w| Some(w.id.as_str()) == main_pane_id);
    let has_available_kind = agent_kinds.iter().any(|k| k.available);

    if screen == "free" {
        let kind_opts: String = agent_kinds
            .iter()
            .map(|k| {
                format!(
                    "<option value=\"{}\"{}>{}</option>",
                    esc(&k.kind),
                    if !k.available { " disabled" } else { "" },
                    esc(&k.label)
                )
            })
            .collect();
        body.push_str(&format!(
            "<h2>自由依頼</h2><section class=\"card\"><h3>自由に依頼する</h3><p class=\"muted\">本数やテーマをまとめて依頼できます。監督が企画を整理し、1動画1タブで制作します。</p><form data-soda-action=\"free-request\"><label>依頼文<textarea name=\"text\" required maxlength=\"6000\" rows=\"4\" placeholder=\"10選動画をテーマお任せで2本作っておいて\"></textarea></label>{}<label>担当エージェント<select name=\"kind\">{kind_opts}</select></label><button{}>依頼して制作を始める</button></form><small>未指定の条件は監督が補います。テーマの指定は任意です。</small></section>",
            delivery_fields(None),
            if !task_supported || !has_available_kind {
                " disabled"
            } else {
                ""
            }
        ));
        if let Some(reqs) = state.get("requests").and_then(Value::as_array)
            && !reqs.is_empty()
        {
            body.push_str("<details open><summary>自由依頼の進捗</summary>");
            for r in reqs.iter().rev().take(10) {
                let rtext = r.get("text").and_then(Value::as_str).unwrap_or("");
                let rstatus = r.get("status").and_then(Value::as_str).unwrap_or("");
                let rlabel = match rstatus {
                    "queued" => "監督の空きを待っています",
                    "planning" => "企画を整理中",
                    "producing" => "制作中",
                    "completed" => "完了",
                    "attention" => "要確認",
                    other => other,
                };
                let pids = r
                    .get("projectIds")
                    .and_then(Value::as_array)
                    .map(Vec::as_slice)
                    .unwrap_or(&[]);
                let err_html = r
                    .get("error")
                    .and_then(Value::as_str)
                    .filter(|s| !s.is_empty())
                    .map(|e| format!("<p class=\"failed\">{}</p>", esc(e)))
                    .unwrap_or_default();
                let retry_btn = if rstatus == "attention" && pids.is_empty() {
                    button(
                        "retry-request",
                        r.get("id").and_then(Value::as_str).unwrap_or(""),
                        "受信状態を確認したので再依頼",
                    )
                } else {
                    String::new()
                };
                let proj_btns: String = pids
                    .iter()
                    .filter_map(Value::as_str)
                    .map(|pid| {
                        let title = projects
                            .iter()
                            .find(|pr| pr.get("id").and_then(Value::as_str) == Some(pid))
                            .and_then(|pr| pr.get("title").and_then(Value::as_str))
                            .unwrap_or(pid);
                        button("select", pid, title)
                    })
                    .collect();
                body.push_str(&format!(
                    "<article class=\"card\"><p>{}</p><small>{} · {}本登録</small>{err_html}{retry_btn}<div class=\"row\">{proj_btns}</div></article>",
                    esc(rtext),
                    esc(rlabel),
                    pids.len()
                ));
            }
            body.push_str("</details>");
        }
    }

    if screen == "request" {
        let kind_opts: String = agent_kinds
            .iter()
            .filter(|k| matches!(k.kind.as_str(), "codex" | "claude"))
            .map(|k| {
                format!(
                    "<option value=\"{}\"{}>{}{}</option>",
                    esc(&k.kind),
                    if !task_supported || !k.available {
                        " disabled"
                    } else {
                        ""
                    },
                    esc(&k.label),
                    if !k.available { "（未導入）" } else { "" }
                )
            })
            .collect();
        body.push_str(&format!(
            "<h2>通常依頼</h2><p class=\"muted\">題とシリーズを指定して、1本の動画を依頼します。担当を選ぶと登録後すぐに起動処理を開始します。</p><section class=\"card\"><form data-soda-action=\"create\"><label>題<input name=\"title\" required maxlength=\"120\" placeholder=\"空はなぜ青いのか\"></label><label>テーマ・対象者<textarea name=\"theme\" maxlength=\"2000\" placeholder=\"初めて見る人へ、身近な例で説明する\"></textarea></label><label>シリーズ<select name=\"series\"><option value=\"kaisetsu\">解説</option><option value=\"10sen\">10選</option><option value=\"tabi\">旅</option><option value=\"ranking\">ランキング</option><option value=\"konto\">コント</option><option value=\"mv\">MV</option></select></label><label>動画名（ローマ字）<input name=\"videoName\" maxlength=\"100\" placeholder=\"nihon-no-kyodai-na-damu-10sen\"></label><small>新規フォルダは videos/シリーズ/動画名、ショートは videos/シリーズ/short/動画名 に作成（ランキングは top10）します。半角英小文字・数字・ハイフンを使ってください。同名があれば -2、-3 を付けます。既存フォルダを指定する場合は省略できます。</small><label>制作フォルダ（PJ内・空欄は動画名で自動作成）<input name=\"workDir\" placeholder=\"videos/kaisetsu/chatgpt-dots\"></label><label>成果物の名前（拡張子なし）<input name=\"artifactPrefix\" value=\"video\" placeholder=\"chatgpt-dots\"></label>{}<label>担当エージェント<select name=\"kind\"><option value=\"\">後で設定（登録のみ）</option>{kind_opts}</select></label><small>担当を選ぶと、登録後に動画専用タブで制作を始めます。空きメモリに応じて起動します。</small><button>依頼して制作を始める</button></form></section>",
            delivery_fields(None)
        ));
    }

    if screen == "list" {
        let result = search_projects(projects, filters);
        let f = &result.options;
        let render_options = |values: &[(&str, String)], current: &str| -> String {
            values
                .iter()
                .map(|(k, label)| {
                    format!(
                        "<option value=\"{}\"{}>{}</option>",
                        esc(k),
                        if *k == current { " selected" } else { "" },
                        esc(label)
                    )
                })
                .collect()
        };
        let render_select = |name: &str, label: &str, choices: &[(&str, String)], current: &str| {
            let mut all = vec![("", "すべて".to_owned())];
            all.extend(choices.iter().cloned());
            format!(
                "<label>{label}<select name=\"{name}\" aria-label=\"{label}\">{}</select></label>",
                render_options(&all, current)
            )
        };

        let mut series_set: BTreeSet<String> = BTreeSet::new();
        for pr in projects {
            let s = series_of(pr);
            if !s.is_empty() {
                series_set.insert(s);
            }
        }
        let mut series_choices: Vec<(String, String)> = vec![(String::new(), "すべて".to_owned())];
        for s in &series_set {
            let label = SERIES_CHOICES
                .iter()
                .find(|(k, _)| *k == s.as_str())
                .map(|(_, l)| (*l).to_owned())
                .unwrap_or_else(|| s.clone());
            series_choices.push((s.clone(), label));
        }
        if !f.series.is_empty() && !series_set.contains(&f.series) {
            series_choices.push((f.series.clone(), format!("{}（現在該当なし）", f.series)));
        }
        let series_opts: String = series_choices
            .iter()
            .map(|(k, label)| {
                format!(
                    "<option value=\"{}\"{}>{}</option>",
                    esc(k),
                    if *k == f.series { " selected" } else { "" },
                    esc(label)
                )
            })
            .collect();

        let mut sources_map: BTreeMap<String, String> = BTreeMap::new();
        for pr in projects {
            if let Some(sv) = pr.get("sourceVideo")
                && let Some(title) = sv
                    .get("title")
                    .and_then(Value::as_str)
                    .filter(|s| !s.is_empty())
            {
                let key = sv
                    .get("projectId")
                    .and_then(Value::as_str)
                    .map(ToOwned::to_owned)
                    .unwrap_or_else(|| {
                        format!(
                            "file:{}",
                            sv.get("file").and_then(Value::as_str).unwrap_or("")
                        )
                    });
                sources_map.insert(key, title.to_owned());
            }
        }
        if !f.source.is_empty() && f.source != "unknown" && !sources_map.contains_key(&f.source) {
            sources_map.insert(f.source.clone(), "元動画（現在該当なし）".to_owned());
        }
        let mut source_choices: Vec<(String, String)> = sources_map.into_iter().collect();
        source_choices.push(("unknown".to_owned(), "元動画未確認のショート".to_owned()));
        let source_opts: String = std::iter::once((String::new(), "すべて".to_owned()))
            .chain(source_choices)
            .map(|(k, label)| {
                format!(
                    "<option value=\"{}\"{}>{}</option>",
                    esc(&k),
                    if k == f.source { " selected" } else { "" },
                    esc(&label)
                )
            })
            .collect();

        let stage_names = if f.series == "mv" {
            MV_STAGE_NAMES
        } else {
            STAGE_NAMES
        };
        let stage_choices: Vec<(&str, String)> = STAGES
            .iter()
            .enumerate()
            .map(|(i, &k)| (k, stage_names[i].to_owned()))
            .collect();
        let progress_choices: Vec<(String, String)> =
            (0..10).map(|i| (i.to_string(), format!("{i}/9"))).collect();
        let progress_refs: Vec<(&str, String)> = progress_choices
            .iter()
            .map(|(k, v)| (k.as_str(), v.clone()))
            .collect();

        let extra = format!(
            "<label>動画名<input name=\"title\" maxlength=\"120\" value=\"{}\" placeholder=\"動画名の一部\"></label>{}{}{}{}{}{}<label>切り抜き元<select name=\"source\" aria-label=\"切り抜き元\">{source_opts}</select></label>{}{}",
            esc(&f.title),
            render_select(
                "videoType",
                "種別",
                &[
                    ("normal", "通常動画".to_owned()),
                    ("short", "ショート動画".to_owned()),
                    ("unknown", "未確認".to_owned()),
                ],
                &f.video_type
            ),
            render_select(
                "publication",
                "投稿設定",
                &[
                    ("none", "投稿しない".to_owned()),
                    ("private", "非公開".to_owned()),
                    ("unlisted", "限定公開".to_owned()),
                    ("public", "公開".to_owned()),
                    ("scheduled", "予約公開".to_owned()),
                    ("unknown", "未設定".to_owned()),
                ],
                &f.publication
            ),
            render_select(
                "video",
                "動画ファイル",
                &[
                    ("created", "作成済".to_owned()),
                    ("missing", "未作成".to_owned()),
                    ("attention", "要確認".to_owned()),
                    ("unknown", "未確認".to_owned()),
                ],
                &f.video
            ),
            render_select(
                "upload",
                "YouTube",
                &[
                    ("uploaded", "アップロード済".to_owned()),
                    ("stale", "再投稿待ち".to_owned()),
                    ("deleted", "削除記録あり".to_owned()),
                    ("missing", "記録なし".to_owned()),
                    ("attention", "記録要確認".to_owned()),
                    ("unknown", "未確認".to_owned()),
                ],
                &f.upload
            ),
            render_select("progress", "完了工程数", &progress_refs, &f.progress),
            render_select(
                "htmlReview",
                "HTML確認",
                &[
                    ("pending", "未確認".to_owned()),
                    ("approved", "レビューOK".to_owned()),
                    ("changes", "修正が必要".to_owned()),
                    ("stale", "再確認が必要".to_owned()),
                ],
                &f.html_review
            ),
            render_select("stage", "個別工程", &stage_choices, &f.stage),
            render_select(
                "stageStatus",
                "個別工程の状態",
                &[
                    ("pending", "未着手".to_owned()),
                    ("working", "作業中".to_owned()),
                    ("review", "確認待ち".to_owned()),
                    ("done", "完了".to_owned()),
                    ("failed", "要対応".to_owned()),
                ],
                &f.stage_status
            ),
        );

        let vt_suffix = match f.video_type.as_str() {
            "normal" => " · 種別: 通常動画",
            "short" => " · 種別: ショート動画",
            "unknown" => " · 種別: 未確認",
            _ => "",
        };
        body.push_str(&format!(
            "<h2>制作一覧</h2><form data-soda-action=\"search\" role=\"search\" data-search-request-id=\"{}\"><label>キーワード<input type=\"search\" name=\"query\" maxlength=\"300\" value=\"{}\" placeholder=\"タイトル・動画名・フォルダ・メモ（空白でAND検索）\"></label><div class=\"row\"><label>シリーズ<select name=\"series\" aria-label=\"シリーズ\">{series_opts}</select></label><label>制作状態<select name=\"status\" aria-label=\"制作状態\">{}</select></label><label>レビュー結果<select name=\"review\" aria-label=\"レビュー結果\">{}</select></label><label>並び順<select name=\"sort\" aria-label=\"並び順\">{}</select></label></div><div class=\"row\">{extra}</div><small>条件は組み合わせて絞り込みます。個別工程は工程と状態の両方を選んでください。</small><button>検索する</button> {}</form><p role=\"status\" data-search-count>{} / {} 件 · {} / {} ページ{vt_suffix}</p><p data-search-feedback role=\"status\" hidden></p>",
            esc(context.search_request_id.as_deref().unwrap_or("")),
            esc(&f.query),
            render_options(
                &[
                    ("", "すべて".to_owned()),
                    ("pending", "未確認・未着手".to_owned()),
                    ("working", "作業中".to_owned()),
                    ("review", "確認待ち".to_owned()),
                    ("done", "全工程完了".to_owned()),
                    ("failed", "要対応".to_owned()),
                ],
                &f.status
            ),
            render_options(
                &[
                    ("", "すべて".to_owned()),
                    ("pending", "未確認".to_owned()),
                    ("changes", "修正が必要".to_owned()),
                    ("approved", "承認済み".to_owned()),
                ],
                &f.review
            ),
            render_options(
                &[
                    ("updated", "更新が新しい順".to_owned()),
                    ("title", "タイトル順".to_owned()),
                    ("progress", "完了工程が多い順".to_owned()),
                ],
                &f.sort
            ),
            button("search-reset", "", "条件をクリア"),
            result.matched,
            result.total,
            f.page,
            result.pages,
        ));

        if !projects.is_empty() && result.matched == 0 {
            body.push_str("<p>条件に一致する制作がありません。キーワードや絞り込み条件を変更してください。</p>");
        }
        if projects.is_empty() {
            body.push_str("<p class=\"muted\">まだ制作はありません。「通常依頼」または「自由依頼」から始められます。</p>");
        }
        body.push_str(&format!(
            "<p>{} <small>表示中の投稿済み動画を取得します。数値・所属は取得日時時点です。</small></p><p>{} <small>録画ファイルとローカル投稿記録から確認します。YouTube上の現在の公開状態は照会しません。</small></p>",
            button("youtube-list-refresh", "", "一覧のYouTube集計・所属を取得・更新"),
            button("refresh-completion", "", "成果物の状態を更新"),
        ));

        if !result.items.is_empty() {
            body.push_str("<div class=\"production-table-scroll\"><table class=\"production-table\" aria-label=\"制作一覧\"><thead><tr><th scope=\"col\">動画名</th><th scope=\"col\">所属プレイリスト</th><th scope=\"col\">再生数</th><th scope=\"col\">コメント数</th><th scope=\"col\">イイネ数</th><th scope=\"col\">シリーズ</th><th scope=\"col\">種別</th><th scope=\"col\">投稿設定</th><th scope=\"col\">状態</th><th scope=\"col\">動画ファイル</th><th scope=\"col\">YouTube</th><th scope=\"col\">工程</th><th scope=\"col\">レビュー</th><th scope=\"col\">HTML確認</th><th scope=\"col\">切り抜き元</th></tr></thead><tbody>");
            for item in &result.items {
                let id = item.get("id").and_then(Value::as_str).unwrap_or("");
                let title = item.get("title").and_then(Value::as_str).unwrap_or("");
                let done = STAGES
                    .iter()
                    .filter(|s| {
                        item.get("stages")
                            .and_then(|st| st.get(*s))
                            .and_then(|v| v.get("status"))
                            .and_then(Value::as_str)
                            == Some("done")
                    })
                    .count();
                let st = production_status(item);
                let ser = series_of(item);
                let ser_label = match ser.as_str() {
                    "10sen" => "10選",
                    "kaisetsu" => "解説",
                    "tabi" => "旅",
                    "ranking" | "top10" => "ランキング",
                    "konto" => "コント",
                    "mv" => "MV",
                    "" => "未設定",
                    other => other,
                };
                let delivery = delivery_summary(item);
                let (comp_video, comp_upload) = completion_labels(item);
                let comp_file = item
                    .get("completion")
                    .and_then(|c| c.get("file"))
                    .and_then(Value::as_str)
                    .unwrap_or("");
                let comp_receipt = item
                    .get("completion")
                    .and_then(|c| c.get("receipt"))
                    .and_then(Value::as_str)
                    .unwrap_or("");
                let comp_url = item
                    .get("completion")
                    .and_then(|c| c.get("url"))
                    .and_then(Value::as_str)
                    .unwrap_or("");
                let upload_cell = if !comp_url.is_empty() {
                    format!(
                        "<a href=\"{}\" target=\"_blank\" rel=\"noopener noreferrer\">{}</a>",
                        esc(comp_url),
                        esc(comp_upload)
                    )
                } else {
                    esc(comp_upload)
                };
                let rev_label = match item
                    .get("review")
                    .and_then(|r| r.get("status"))
                    .and_then(Value::as_str)
                {
                    Some("approved") => "承認済み",
                    Some("changes") => "修正依頼",
                    _ => "未確認",
                };
                let hr_label = match item
                    .get("completion")
                    .and_then(|c| c.get("htmlReviewStatus"))
                    .and_then(Value::as_str)
                {
                    Some("approved") => "レビューOK",
                    Some("changes") => "修正が必要",
                    Some("stale") => "再確認が必要",
                    _ => "未確認",
                };
                body.push_str(&format!(
                    "<tr data-project-row=\"{}\"><th scope=\"row\"><div class=\"video-title-cell\">{}<button type=\"button\" class=\"production-title\" data-soda-action=\"select\" data-soda-value=\"{}\" title=\"{}\">{}</button></div></th>{}<td>{}</td><td>{}</td><td title=\"{}\">{}</td><td><span class=\"badge {st}\">{}</span></td><td title=\"{}\">{}</td><td title=\"{}\">{upload_cell}</td><td>{done}/9</td><td>{rev_label}</td><td>{hr_label}</td><td class=\"source-video\">{}</td></tr>",
                    esc(id),
                    thumbnail_ui(item, false),
                    esc(id),
                    esc(title),
                    esc(title),
                    youtube_table_cells(item),
                    esc(ser_label),
                    delivery.video_type,
                    esc(&delivery.time),
                    delivery.publication,
                    status_label(st),
                    esc(comp_file),
                    esc(&comp_video),
                    esc(comp_receipt),
                    source_summary(item),
                ));
            }
            body.push_str("</tbody></table></div>");
        }
        if result.pages > 1 {
            body.push_str(&format!(
                "<nav aria-label=\"制作一覧のページ\"><button data-soda-action=\"search-page\" data-soda-value=\"{}\"{}>前のページ</button> <span>{} / {}</span> <button data-soda-action=\"search-page\" data-soda-value=\"{}\"{}>次のページ</button></nav>",
                f.page.saturating_sub(1),
                if f.page <= 1 { " disabled" } else { "" },
                f.page,
                result.pages,
                f.page + 1,
                if f.page >= result.pages { " disabled" } else { "" },
            ));
        }
    } else if let Some(proj) = p {
        let pid = proj.get("id").and_then(Value::as_str).unwrap_or("");
        let title = proj.get("title").and_then(Value::as_str).unwrap_or("");
        let theme = proj.get("theme").and_then(Value::as_str).unwrap_or("");
        let detail_stage_names = if is_mv(proj) {
            MV_STAGE_NAMES
        } else {
            STAGE_NAMES
        };
        let done = STAGES
            .iter()
            .filter(|s| {
                proj.get("stages")
                    .and_then(|st| st.get(*s))
                    .and_then(|v| v.get("status"))
                    .and_then(Value::as_str)
                    == Some("done")
            })
            .count();
        let current_idx = STAGES.iter().position(|s| {
            matches!(
                proj.get("stages")
                    .and_then(|st| st.get(*s))
                    .and_then(|v| v.get("status"))
                    .and_then(Value::as_str),
                Some("working" | "review" | "failed")
            )
        });
        let current_suffix = current_idx
            .map(|idx| {
                let st = proj
                    .get("stages")
                    .and_then(|s| s.get(STAGES[idx]))
                    .and_then(|v| v.get("status"))
                    .and_then(Value::as_str)
                    .unwrap_or("pending");
                format!(" · {}: {}", detail_stage_names[idx], status_label(st))
            })
            .unwrap_or_default();
        let short_line = if proj.get("videoType").and_then(Value::as_str) == Some("short") {
            format!("<p>切り抜き元：{}</p>", source_summary(proj))
        } else {
            String::new()
        };

        body.push_str(&format!(
            "<header class=\"detail-heading\"><div class=\"detail-overview\">{}<div><h2>{}</h2><p>{} · {done}/{}工程完了{current_suffix}</p><progress max=\"{}\" value=\"{done}\"></progress>{short_line}</div></div>{}</header><div data-detail-project=\"{}\" data-detail-active=\"{detail_active}\"><div data-operation-notice></div>",
            thumbnail_ui(proj, true),
            esc(title),
            delivery_summary(proj).video_type,
            STAGES.len(),
            STAGES.len(),
            youtube_summary(proj),
            esc(pid),
        ));

        // Progress tab
        let mut progress = format!(
            "<p class=\"muted\">{}</p><h3>制作の進捗</h3><p class=\"muted\">工程を保存すると稼働中の担当へ通知します。具体的な作業指示は「担当・指示」から送信してください。録画・投稿は別途指示します。</p>",
            esc(theme)
        );
        for (i, &stage) in STAGES.iter().enumerate() {
            let st_obj = proj.get("stages").and_then(|s| s.get(stage));
            let st = st_obj
                .and_then(|v| v.get("status"))
                .and_then(Value::as_str)
                .unwrap_or("pending");
            let note = st_obj
                .and_then(|v| v.get("note"))
                .and_then(Value::as_str)
                .unwrap_or("");
            let opts: String = [
                ("pending", "未着手"),
                ("working", "作業中"),
                ("review", "確認待ち"),
                ("done", "完了"),
                ("failed", "要対応"),
            ]
            .iter()
            .map(|&(v, l)| {
                format!(
                    "<option value=\"{v}\"{}>{l}</option>",
                    if v == st { " selected" } else { "" }
                )
            })
            .collect();
            progress.push_str(&format!(
                "<details class=\"stage-editor\"><summary><span>{}. {}</span><span class=\"badge {}\">{}</span></summary>{}<form data-soda-action=\"stage\" data-form-key=\"{}\"><input type=\"hidden\" name=\"project\" value=\"{}\"><input type=\"hidden\" name=\"stage-kind-{pid}\" value=\"{stage}\"><label>状態<select name=\"stage-status-{pid}\">{opts}</select></label><label>工程のメモ<textarea name=\"stage-note-{pid}\" maxlength=\"2000\">{}</textarea></label><button>この工程を更新</button></form></details>",
                i + 1,
                detail_stage_names[i],
                esc(st),
                status_label(st),
                if !note.is_empty() {
                    format!("<p>{}</p>", esc(note))
                } else {
                    String::new()
                },
                esc(&format!("{pid}:{stage}")),
                esc(pid),
                esc(note),
            ));
        }
        progress.push_str("<div class=\"row\"><button type=\"button\" data-detail-tab=\"agent\" data-soda-action=\"detail-section\" data-soda-value=\"agent\">担当に指示する</button><button type=\"button\" data-detail-tab=\"review\" data-soda-action=\"detail-section\" data-soda-value=\"review\">成果物を確認する</button></div>");

        // Review tab
        let mut review = audit_ui(proj);
        let art_rows: String = ARTIFACTS
            .iter()
            .map(|&(kind, _)| {
                let klabel = match kind {
                    "brief" => "制作依頼",
                    "facts" => "出典・事実",
                    "outline" => "構成",
                    "script" => "台本",
                    "movie" => "動画HTML",
                    "timeline" => "時間割",
                    "qa" => "検査結果",
                    "description" => "概要欄",
                    "thumbnail" => "サムネイル",
                    other => other,
                };
                let fname = proj
                    .get("artifactFiles")
                    .and_then(|f| f.get(kind))
                    .and_then(Value::as_str)
                    .map(ToOwned::to_owned)
                    .unwrap_or_else(|| {
                        let base = artifact_name(proj, kind).unwrap_or_default();
                        if kind == "movie" && is_mv(proj) {
                            format!("{base} / index.html")
                        } else {
                            base
                        }
                    });
                format!(
                    "<tr><th scope=\"row\">{klabel}</th><td>{}</td><td>{}</td></tr>",
                    esc(&fname),
                    button("artifact", &format!("{pid}:{kind}"), "開く")
                )
            })
            .collect();
        review.push_str(&format!(
            "<h2>成果物を確認</h2><table class=\"artifact-list\" aria-label=\"成果物一覧\"><thead><tr><th>成果物</th><th>ファイル</th><th>操作</th></tr></thead><tbody>{art_rows}</tbody></table>"
        ));

        let hr = proj.get("htmlReview").filter(|v| v.is_object());
        let hr_current = proj
            .get("htmlReviewCurrent")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        let has_html = proj
            .get("hasHtml")
            .and_then(Value::as_bool)
            .or_else(|| {
                proj.get("completion")
                    .and_then(|c| c.get("hasHtml"))
                    .and_then(Value::as_bool)
            })
            .unwrap_or(false);
        let hr_status_label = if hr.is_some() && !hr_current {
            "HTML更新により再確認が必要"
        } else {
            match hr.and_then(|h| h.get("status")).and_then(Value::as_str) {
                Some("approved") => "レビューOK",
                Some("changes") => "修正が必要",
                _ => "未確認",
            }
        };
        let hr_selected = if hr_current {
            hr.and_then(|h| h.get("status"))
                .and_then(Value::as_str)
                .unwrap_or("pending")
        } else {
            "pending"
        };
        let hr_note = hr
            .and_then(|h| h.get("note"))
            .and_then(Value::as_str)
            .unwrap_or("");
        let hr_at = hr
            .and_then(|h| h.get("at"))
            .and_then(Value::as_str)
            .unwrap_or("");
        let hr_opts: String = [
            ("pending", "未確認"),
            ("approved", "レビューOK"),
            ("changes", "修正が必要"),
        ]
        .iter()
        .map(|&(v, l)| {
            format!(
                "<option value=\"{v}\"{}>{l}</option>",
                if hr_selected == v { " selected" } else { "" }
            )
        })
        .collect();
        review.push_str(&format!(
            "<section class=\"card\"><h3>生成HTMLの人間レビュー</h3><p>結果: {} {}</p>{}<form data-soda-action=\"html-review\"><input type=\"hidden\" name=\"project\" value=\"{}\"><label>このHTMLの確認結果<select name=\"status\">{hr_opts}</select></label><label>確認メモ<textarea name=\"note\" maxlength=\"2000\">{}</textarea></label><button{}>HTMLレビューを記録</button></form><small>保存は記録だけで、録画・投稿は開始しません。レビューOKの後は「録画・投稿」で録画を指示してください。修正が必要なら「担当・指示」から修正内容を送ってください。HTML更新後は再確認が必要です。</small></section>",
            esc(hr_status_label),
            esc(hr_at),
            if !hr_note.is_empty() {
                format!("<p>{}</p>", esc(hr_note))
            } else {
                String::new()
            },
            esc(pid),
            esc(hr_note),
            if has_html { "" } else { " disabled" }
        ));
        review.push_str(&format!(
            "<details><summary>制作全体のレビュー</summary><p>結果: {} {}</p><form data-soda-action=\"review\"><input type=\"hidden\" name=\"project\" value=\"{pid}\"><select name=\"review-status-{pid}\"><option value=\"approved\">承認</option><option value=\"changes\">修正が必要</option><option value=\"pending\">未確認</option></select><textarea name=\"review-note-{pid}\" maxlength=\"2000\" placeholder=\"画面・字幕・読み・出典・素材の規約を確認した内容\"></textarea><button>レビューを記録</button></form><small>保存すると稼働中の担当へ通知します。修正内容は「担当・指示」から送信できます。承認だけでは録画・投稿は開始しません。</small></details>",
            esc(proj
                .get("review")
                .and_then(|r| r.get("status"))
                .and_then(Value::as_str)
                .unwrap_or("pending")),
            esc(proj
                .get("review")
                .and_then(|r| r.get("note"))
                .and_then(Value::as_str)
                .unwrap_or("")),
        ));

        // Publish tab
        let manual_mode = proj
            .get("manualDelivery")
            .and_then(|m| m.get("publication"))
            .and_then(|pub_| pub_.get("mode"))
            .and_then(Value::as_str)
            .or_else(|| {
                proj.get("publication")
                    .and_then(|pub_| pub_.get("mode"))
                    .and_then(Value::as_str)
            })
            .filter(|m| matches!(*m, "unlisted" | "private" | "public" | "scheduled"))
            .unwrap_or("unlisted");
        let record_blocked = if !task_supported {
            "指示の送信には拡張機能の agent-start 許可が必要です。設定の拡張機能を確認してください。"
        } else if !has_html {
            "対象HTMLがありません。先にHTMLを作成してください。"
        } else {
            ""
        };
        let comp_video_st = proj
            .get("completion")
            .and_then(|c| c.get("video"))
            .and_then(Value::as_str)
            .unwrap_or("");
        let upload_blocked = if !record_blocked.is_empty() {
            record_blocked
        } else if !matches!(comp_video_st, "created" | "missing") {
            "動画ファイルの状態を確認できません。「ファイル状態を再確認」を押し、保存先を確認してください。"
        } else {
            ""
        };
        let (comp_v_lbl, comp_u_lbl) = completion_labels(proj);
        let comp_url = proj
            .get("completion")
            .and_then(|c| c.get("url"))
            .and_then(Value::as_str)
            .unwrap_or("");
        let upload_link = if !comp_url.is_empty() {
            format!(
                "<a href=\"{}\" target=\"_blank\" rel=\"noopener noreferrer\">{}</a>",
                esc(comp_url),
                esc(comp_u_lbl)
            )
        } else {
            esc(comp_u_lbl)
        };
        let manual_opts: String = [
            ("unlisted", "限定公開"),
            ("private", "非公開"),
            ("public", "公開"),
            ("scheduled", "予約公開"),
        ]
        .iter()
        .map(|&(v, l)| {
            format!(
                "<option value=\"{v}\"{}>{l}</option>",
                if manual_mode == v { " selected" } else { "" }
            )
        })
        .collect();
        let prev_manual = proj
            .get("manualDelivery")
            .filter(|v| v.is_object())
            .map(|md| {
                let act = if md.get("action").and_then(Value::as_str) == Some("record") {
                    "録画"
                } else {
                    "アップロード"
                };
                let st = if md.get("status").and_then(Value::as_str) == Some("delegated") {
                    "監督へ依頼済み"
                } else {
                    "指示送信済み"
                };
                format!(
                    "<p>前回: {act} · {st} {}</p>",
                    esc(md.get("at").and_then(Value::as_str).unwrap_or(""))
                )
            })
            .unwrap_or_default();
        let publish = format!(
            "<p>動画ファイル: {} · 投稿: {upload_link}</p><section class=\"card\"><h3>手動で録画・アップロードを指示</h3><form data-soda-action=\"manual-delivery\"><input type=\"hidden\" name=\"project\" value=\"{}\"><input type=\"hidden\" name=\"requestId\" value=\"{}\"><input type=\"hidden\" name=\"operation\" value=\"record\"><button{}>動画作成のみ</button>{}</form><form data-soda-action=\"manual-delivery\"><input type=\"hidden\" name=\"project\" value=\"{}\"><input type=\"hidden\" name=\"requestId\" value=\"{}\"><input type=\"hidden\" name=\"operation\" value=\"upload\"><label>アップロード方法<select name=\"publishMode\" data-publication-mode>{manual_opts}</select></label><label data-publish-time{}>予約公開日時（日本時間）<input type=\"datetime-local\" name=\"publishAt\"{}></label><button{}>指定方法でアップロードを指示</button>{}</form>{}<small>担当へ送信し、閉じていれば再開します。会話IDがなければ監督へ依頼します。「動画作成のみ」は録画までです。「指定方法でアップロードを指示」は既存動画を使い、未作成なら録画してから投稿します。</small>{prev_manual}</section>",
            esc(&comp_v_lbl),
            esc(pid),
            Uuid::new_v4(),
            if !record_blocked.is_empty() {
                " disabled aria-describedby=\"record-blocked\""
            } else {
                ""
            },
            if !record_blocked.is_empty() {
                format!(
                    "<p id=\"record-blocked\" role=\"status\">{}</p>",
                    esc(record_blocked)
                )
            } else {
                String::new()
            },
            esc(pid),
            Uuid::new_v4(),
            if manual_mode == "scheduled" {
                ""
            } else {
                " hidden"
            },
            if manual_mode == "scheduled" {
                " required"
            } else {
                " disabled"
            },
            if !upload_blocked.is_empty() {
                " disabled aria-describedby=\"upload-blocked\""
            } else {
                ""
            },
            if !upload_blocked.is_empty() {
                format!(
                    "<p id=\"upload-blocked\" role=\"status\">{}</p>",
                    esc(upload_blocked)
                )
            } else {
                String::new()
            },
            button("refresh-files", "", "ファイル状態を再確認"),
        );

        // Manage tab
        let job_working = proj
            .get("job")
            .and_then(|j| j.get("status"))
            .and_then(Value::as_str)
            == Some("working");
        let assign_busy = matches!(
            proj.get("assignment")
                .and_then(|a| a.get("status"))
                .and_then(Value::as_str),
            Some("starting" | "submitted")
        );
        let default_wdir = format!(".yukkuri-studio/projects/{pid}");
        let wdir = proj
            .get("workDir")
            .and_then(Value::as_str)
            .filter(|s| !s.is_empty())
            .unwrap_or(&default_wdir);
        let aprefix = proj
            .get("artifactPrefix")
            .and_then(Value::as_str)
            .filter(|s| !s.is_empty())
            .unwrap_or("video");
        let mut manage = format!(
            "<details><summary>動画種別・投稿設定を変更</summary><form data-soda-action=\"delivery\"><input type=\"hidden\" name=\"project\" value=\"{pid}\"><fieldset{}>{}<button>種別・投稿設定を保存</button></fieldset></form></details><p>制作フォルダ: {}</p><details><summary>制作フォルダを設定</summary><form data-soda-action=\"folder\"><input type=\"hidden\" name=\"project\" value=\"{pid}\"><label>制作フォルダ（PJ内）<input name=\"workDir\" required value=\"{}\"></label><label>成果物の名前（拡張子なし）<input name=\"artifactPrefix\" required value=\"{}\"></label><small>既存ファイルを移動・上書きせず、このフォルダを使います。台帳と制作指示は管理フォルダに保存します。</small><button>制作フォルダを保存</button></form></details>",
            if job_working || assign_busy {
                " disabled"
            } else {
                ""
            },
            delivery_fields(Some(proj)),
            esc(wdir),
            esc(wdir),
            esc(aprefix),
        );
        if is_mv(proj) {
            manage.push_str("<h2>MVの制作・検査</h2><p>採用音源・歌詞・生成画像を使い、担当・指示からMV専用手順で進めます。掛け合い用の台本検査・音声合成は使用しません。</p>");
        } else {
            let job_btns: String = [
                ("check", "台本検査"),
                ("readings", "読みの確認"),
                ("render", "動画生成"),
                ("voice", "音声付き生成"),
                ("qa", "品質確認"),
            ]
            .iter()
            .map(|&(k, name)| button("job", &format!("{pid}:{k}"), name))
            .collect();
            let cancel_btn = if job_working {
                button("cancel", pid, "ジョブを中止")
            } else {
                String::new()
            };
            manage.push_str(&format!(
                "<h2>制作ジョブ</h2><div class=\"row\">{job_btns}{cancel_btn}</div>"
            ));
        }
        if let Some(job) = proj.get("job").filter(|v| v.is_object()) {
            manage.push_str(&format!(
                "<div class=\"card\"><strong>{} · {}</strong><pre>{}</pre></div>",
                esc(job.get("kind").and_then(Value::as_str).unwrap_or("")),
                esc(job.get("status").and_then(Value::as_str).unwrap_or("")),
                esc(job.get("log").and_then(Value::as_str).unwrap_or("")),
            ));
        }
        if let Some(notif) = proj.get("notification").filter(|v| v.is_object()) {
            let nst = notif.get("status").and_then(Value::as_str).unwrap_or("");
            let nlbl = match nst {
                "sent" => "送信済み",
                "delegated" => "監督へ継続依頼済み",
                "failed" => "送信失敗",
                "unassigned" => "担当未設定",
                other => other,
            };
            manage.push_str(&format!(
                "<p role=\"status\">エージェントへの通知: {} {}</p>",
                esc(nlbl),
                esc(notif.get("error").and_then(Value::as_str).unwrap_or(""))
            ));
            if nst == "failed" {
                manage.push_str(&format!(
                    "<p>作業画面で受信状況を確認してから再通知してください。sodactlのログインが必要な場合は、サーバと同じOS利用者で sodactl login を行ってください。</p>{}",
                    button("retry-notification", pid, "受信状況を確認したので再通知")
                ));
            }
        }
        manage.push_str(&format!(
            "<h3>制作指示ファイル</h3>{}",
            button("task", pid, "制作指示ファイルを作る")
        ));

        // Agent tab
        let a = proj.get("assignment").filter(|v| v.is_object());
        let active = assignment_active(proj, workers, now_ms());
        let mut agent_view = String::new();
        if let Some(av) = a {
            let ast = av.get("status").and_then(Value::as_str).unwrap_or("");
            let albl = match ast {
                "queued" => "空きメモリを待っています",
                "starting" => "起動中",
                "submitted" => "依頼済み",
                "completed" => "担当完了",
                "stopped" => "セッション終了",
                "attention" => "起動状態の確認が必要",
                other => other,
            };
            let tab_tag = if av.get("tabId").and_then(Value::as_str).is_some() {
                "· 動画専用タブ"
            } else {
                ""
            };
            agent_view.push_str(&format!(
                "<p>担当: {} {} {tab_tag}</p>{}",
                esc(albl),
                esc(av.get("error").and_then(Value::as_str).unwrap_or("")),
                if ast == "attention" {
                    button("confirm-worker", pid, "起動・受信を確認した担当を使う")
                } else {
                    String::new()
                }
            ));
        }
        if task_supported {
            let a_kind = a.and_then(|av| av.get("kind")).and_then(Value::as_str);
            let kopts: String = agent_kinds
                .iter()
                .map(|k| {
                    format!(
                        "<option value=\"{}\"{}{}>{}{}</option>",
                        esc(&k.kind),
                        if !k.available { " disabled" } else { "" },
                        if a_kind == Some(k.kind.as_str()) {
                            " selected"
                        } else {
                            ""
                        },
                        esc(&k.label),
                        if !k.available { "（未導入）" } else { "" }
                    )
                })
                .collect();
            agent_view.push_str(&format!(
                "<details{}><summary>担当の設定・起動</summary><form data-soda-action=\"start-agent\"><input type=\"hidden\" name=\"project\" value=\"{pid}\"><label>使うエージェント<select name=\"agent-kind-{pid}\">{kopts}</select></label><button{}>動画専用タブで依頼</button></form></details>",
                if a.is_none() { " open" } else { "" },
                if active || !has_available_kind {
                    " disabled"
                } else {
                    ""
                }
            ));
        } else {
            agent_view.push_str("<p class=\"muted\">自動依頼には対応サーバとプラグインの agent-start 許可が必要です。</p>");
        }

        let last_instr = proj.get("lastInstruction").filter(|v| v.is_object());
        let last_st = last_instr
            .and_then(|l| l.get("status"))
            .and_then(Value::as_str)
            .unwrap_or("");
        let instr_busy = matches!(last_st, "sending" | "resuming")
            && last_instr
                .and_then(|l| l.get("ownerPid"))
                .and_then(Value::as_i64)
                .is_some_and(|pid_n| pid_n > 0 && pid_alive(pid_n as i32));
        let instr_history = proj
            .get("instructionHistory")
            .and_then(Value::as_array)
            .map(Vec::as_slice)
            .unwrap_or(&[]);
        let instr_draft = if last_st == "failed" {
            let lid = last_instr.and_then(|l| l.get("id")).and_then(Value::as_str);
            instr_history
                .iter()
                .find(|r| r.get("id").and_then(Value::as_str) == lid)
                .and_then(|r| r.get("text"))
                .and_then(Value::as_str)
                .unwrap_or("")
        } else {
            ""
        };
        let instr_status = if !instr_busy && matches!(last_st, "sending" | "resuming") {
            "attention"
        } else {
            last_st
        };
        let sess_note = if let Some(s) = proj.get("agentSession").filter(|v| v.is_object()) {
            format!(
                "記録済みセッション: {} · {}",
                esc(s.get("kind").and_then(Value::as_str).unwrap_or("")),
                esc(s.get("sessionId").and_then(Value::as_str).unwrap_or(""))
            )
        } else {
            "会話IDは担当の稼働中に自動記録します。会話IDが未記録で再開できない場合は、監督へ別エージェントでの継続を依頼します。".to_owned()
        };
        let a_pending_start = matches!(
            a.and_then(|av| av.get("status")).and_then(Value::as_str),
            Some("queued" | "starting")
        );
        agent_view.push_str(&format!(
            "<section class=\"card\"><h3>担当エージェントへ指示</h3><p class=\"muted\">{sess_note}</p><form data-soda-action=\"instruction\"><input type=\"hidden\" name=\"project\" value=\"{}\"><input type=\"hidden\" name=\"requestId\" value=\"{}\"><label>追加の指示<textarea name=\"text\" maxlength=\"6000\" required placeholder=\"修正内容や追加作業を入力\"{}>{}</textarea></label><button{}>{}</button></form><small>既存の担当へ送信します。閉じていれば記録した会話を再開します。会話IDがなければ監督へ代替担当の起動と指示の実行を依頼します。起動時は並列数とメモリ制限を確認します。</small>",
            esc(pid),
            Uuid::new_v4(),
            if instr_busy { " disabled" } else { "" },
            esc(instr_draft),
            if instr_busy || !task_supported || a_pending_start {
                " disabled"
            } else {
                ""
            },
            if instr_busy {
                "送信・再開中…"
            } else {
                "指示を送信"
            }
        ));
        if let Some(li) = last_instr {
            let ilbl = match instr_status {
                "resolved" => "終了・受信確認済み",
                "sending" => "送信準備中",
                "resuming" => "セッションを再開中",
                "resumed" => "セッション再開済み",
                "sent" => "送信済み",
                "delegated" => "監督へ継続依頼済み",
                "failed" => "送信失敗",
                "attention" => "受信状態を確認してください",
                other => other,
            };
            agent_view.push_str(&format!(
                "<p role=\"status\">{} {}</p>",
                esc(ilbl),
                esc(li.get("error").and_then(Value::as_str).unwrap_or(""))
            ));
        }
        if !instr_history.is_empty() {
            agent_view.push_str("<details><summary>最近の指示</summary>");
            for r in instr_history.iter().rev() {
                let rst = r.get("status").and_then(Value::as_str).unwrap_or("");
                let rlbl = match rst {
                    "resolved" => "終了・受信確認済み",
                    "sent" => "送信済み",
                    "delegated" => "監督へ継続依頼済み",
                    "attention" => "受信要確認",
                    "failed" => "失敗",
                    "sending" => "送信準備",
                    "resuming" => "再開中",
                    "resumed" => "再開済み",
                    other => other,
                };
                agent_view.push_str(&format!(
                    "<p>{} · {}</p><pre>{}</pre>",
                    esc(r.get("at").and_then(Value::as_str).unwrap_or("")),
                    esc(rlbl),
                    esc(r.get("text").and_then(Value::as_str).unwrap_or(""))
                ));
            }
            agent_view.push_str("</details>");
        }
        agent_view.push_str("</section>");

        if let Some(av) = a
            && proj.get("agentSession").is_none_or(Value::is_null)
            && !matches!(
                av.get("status").and_then(Value::as_str),
                Some("queued" | "starting" | "submitted")
            )
        {
            manage.push_str(&format!(
                "<details><summary>以前に閉じた担当の会話IDを登録</summary><p>この機能の導入前に閉じた担当は、会話IDを入力すると再開できます。</p><form data-soda-action=\"register-session\"><input type=\"hidden\" name=\"project\" value=\"{}\"><label>{}の会話ID<input name=\"sessionId\" required placeholder=\"UUID形式のセッションID\"></label><button>会話IDを保存</button></form></details>",
                esc(pid),
                esc(av.get("kind").and_then(Value::as_str).unwrap_or(""))
            ));
        }

        let worker = workers.iter().find(|w| {
            w.agent.is_some()
                && a.and_then(|av| av.get("paneId")).and_then(Value::as_str) == Some(w.id.as_str())
                && a.and_then(|av| av.get("tabId")).and_then(Value::as_str)
                    == Some(w.tab_id.as_str())
        });
        let terminal = if let Some(w) = worker {
            format!(
                "<section class=\"card\"><h3>担当エージェントの端末</h3><p>{} · {}</p><label class=\"terminal-input\"><input type=\"checkbox\" data-terminal-input>端末で入力する</label><div data-studio-terminal data-pane-id=\"{}\" style=\"width:100%;height:420px;min-height:240px;resize:vertical;overflow:auto\"></div><p data-terminal-notice class=\"muted\">端末を表示しています…</p></section>",
                esc(w.agent.as_deref().unwrap_or("")),
                agent_state_label(&w.state),
                esc(&w.id),
            )
        } else {
            "<section class=\"card\"><h3>担当エージェントの端末</h3><p>担当の稼働中パネルがありません。担当の起動、または下の追加指示から作業を再開できます。</p></section>".to_owned()
        };
        let full_agent_view = format!("{terminal}{agent_view}");

        let empty_lists = json!({ "playlists": [], "contents": {} });
        let yt_lists = state.get("youtubePlaylists").unwrap_or(&empty_lists);
        let yt_html = youtube_ui(proj, yt_lists, context.youtube_page.max(1), task_supported);

        for (key, panel_html) in [
            ("progress", progress),
            ("agent", full_agent_view),
            ("review", review),
            ("publish", publish),
            ("youtube", yt_html),
            ("manage", manage),
        ] {
            body.push_str(&format!(
                "<section data-detail-panel=\"{key}\"{}>{panel_html}</section>",
                if key == detail_active { "" } else { " hidden" }
            ));
        }
        body.push_str("</div>");
    }

    if screen == "playlists" {
        body.push_str(&playlists_ui(state, context.playlist_id.as_deref()));
    }

    if screen == "supervisor" {
        let sup_status = match main {
            Some(m)
                if m.get("status").and_then(Value::as_str) == Some("ready")
                    && main_worker.is_some() =>
            {
                "設定済み"
            }
            Some(_) => "要確認",
            None => "依頼時に作成",
        };
        let sup_small = main
            .map(|m| {
                format!(
                    "<small>パネル: {} {}</small>",
                    esc(m
                        .get("paneId")
                        .and_then(Value::as_str)
                        .filter(|s| !s.is_empty())
                        .unwrap_or("起動中")),
                    esc(m.get("error").and_then(Value::as_str).unwrap_or(""))
                )
            })
            .unwrap_or_default();
        let kopts: String = agent_kinds
            .iter()
            .map(|k| {
                format!(
                    "<option value=\"{}\"{}>{}{}</option>",
                    esc(&k.kind),
                    if !k.available { " disabled" } else { "" },
                    esc(&k.label),
                    if !k.available { "（未導入）" } else { "" }
                )
            })
            .collect();
        let launch_st = state
            .get("supervisorLaunch")
            .and_then(|l| l.get("status"))
            .and_then(Value::as_str);
        let start_disabled = !task_supported
            || !has_available_kind
            || matches!(launch_st, Some("starting" | "attention"))
            || (main.and_then(|m| m.get("status")).and_then(Value::as_str) == Some("ready")
                && main_worker.is_some()
                && main.and_then(|m| m.get("tabId")).and_then(Value::as_str)
                    == context.tab_id.as_deref());
        let launch_notice = state
            .get("supervisorLaunch")
            .filter(|v| v.is_object())
            .map(|l| {
                let st = l.get("status").and_then(Value::as_str).unwrap_or("");
                let lbl = match st {
                    "starting" => "監督を起動中",
                    "submitted" => "監督の起動・設定完了",
                    "attention" => "起動・受信状態を確認してください",
                    other => other,
                };
                format!(
                    "<p role=\"status\">{} {}</p>",
                    esc(lbl),
                    esc(l.get("error").and_then(Value::as_str).unwrap_or(""))
                )
            })
            .unwrap_or_default();
        let agent_workers: Vec<&WorkerInfo> =
            workers.iter().filter(|w| w.agent.is_some()).collect();
        let wopts: String = agent_workers
            .iter()
            .map(|w| {
                let lbl = w
                    .tab_label
                    .as_deref()
                    .or(w.label.as_deref())
                    .or(w.agent.as_deref())
                    .unwrap_or("");
                format!(
                    "<option value=\"{}\"{}>{} · {}</option>",
                    esc(&w.id),
                    if main_pane_id == Some(w.id.as_str()) {
                        " selected"
                    } else {
                        ""
                    },
                    esc(lbl),
                    esc(&w.id[..w.id.len().min(8)])
                )
            })
            .collect();

        body.push_str(&format!(
            "<section class=\"card\"><h3>監督のメインセッション · {sup_status}</h3><p>監督はStudioの作業画面、動画担当は動画ごとの別タブで動きます。制作が終わっても監督パネルは残します。</p>{sup_small}<form data-soda-action=\"start-supervisor\"><label>起動する監督エージェント<select name=\"supervisorKind\">{kopts}</select></label><button{}>監督役を起動して設定</button></form><small>このStudioの作業画面で起動し、自動で監督役に割り当てます。</small>{launch_notice}<h2>既存の監督を手動で設定</h2><form data-soda-action=\"bind-supervisor\"><label>既存の監督パネル<select name=\"supervisorPane\">{wopts}</select></label><button{}>監督として使う</button></form></section>",
            if start_disabled { " disabled" } else { "" },
            if agent_workers.is_empty() { " disabled" } else { "" },
        ));
        let sup_sid = state
            .get("supervisorSession")
            .and_then(|s| s.get("sessionId"))
            .and_then(Value::as_str)
            .unwrap_or("未記録（起動後に自動記録）");
        let end_btn = if main_worker.is_some_and(|w| w.agent.is_some()) {
            button("session-end", "supervisor", "セッションを終了")
        } else {
            String::new()
        };
        body.push_str(&format!(
            "<section class=\"card\"><h3>監督セッション</h3><p>会話ID: {}</p><div class=\"row\">{}{end_btn}</div></section>",
            esc(sup_sid),
            button("session-resume", "supervisor", "起動・再開")
        ));
        if let Some(mw) = main_worker.filter(|w| w.agent.is_some()) {
            body.push_str(&format!(
                "<section class=\"card\"><h3>監督の端末</h3><label class=\"terminal-input\"><input type=\"checkbox\" data-terminal-input>端末で入力する</label><div data-studio-terminal data-pane-id=\"{}\" style=\"width:100%;height:420px;min-height:240px;resize:vertical;overflow:auto\"></div><p data-terminal-notice class=\"muted\">端末を表示しています…</p></section>",
                esc(&mw.id)
            ));
        }
    }

    if screen == "sessions" {
        let mut rows: Vec<(String, String, Option<&Value>, Option<&Value>)> = vec![(
            "supervisor".to_owned(),
            "監督".to_owned(),
            main,
            state.get("supervisorSession").filter(|v| v.is_object()),
        )];
        for pr in projects {
            if pr.get("assignment").is_some_and(Value::is_object)
                || pr.get("agentSession").is_some_and(Value::is_object)
            {
                rows.push((
                    pr.get("id")
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .to_owned(),
                    pr.get("title")
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .to_owned(),
                    pr.get("assignment").filter(|v| v.is_object()),
                    pr.get("agentSession").filter(|v| v.is_object()),
                ));
            }
        }
        let tbody: String = rows
            .iter()
            .map(|(rid, rtitle, binding, ref_obj)| {
                let w = workers.iter().find(|w| {
                    w.agent.is_some()
                        && binding.and_then(|b| b.get("paneId")).and_then(Value::as_str)
                            == Some(w.id.as_str())
                        && binding.and_then(|b| b.get("tabId")).and_then(Value::as_str)
                            == Some(w.tab_id.as_str())
                });
                let nav_btn = if rid == "supervisor" {
                    button("navigate", "supervisor", rtitle)
                } else {
                    button("select", rid, rtitle)
                };
                let state_str = match w {
                    Some(wk) => agent_state_label(&wk.state),
                    None => "停止中",
                };
                let kind_str = ref_obj
                    .and_then(|r| r.get("kind"))
                    .and_then(Value::as_str)
                    .or_else(|| binding.and_then(|b| b.get("kind")).and_then(Value::as_str))
                    .unwrap_or("未設定");
                let sid_str = ref_obj
                    .and_then(|r| r.get("sessionId"))
                    .and_then(Value::as_str)
                    .unwrap_or("未記録");
                let op_btn = if w.is_some() {
                    button("session-end", rid, "終了")
                } else {
                    button("session-resume", rid, "起動・再開")
                };
                format!(
                    "<tr><td>{nav_btn}</td><td>{state_str} · {}</td><td style=\"overflow-wrap:anywhere\">{}</td><td>{op_btn}</td></tr>",
                    esc(kind_str),
                    esc(sid_str),
                )
            })
            .collect();
        body.push_str(&format!(
            "<h2>関連するセッション</h2><p class=\"muted\">監督と制作担当の会話IDを記録します。停止中は保存した会話を再開し、IDが未記録の制作は監督に引き継ぎを依頼します。</p><table class=\"artifact-list\"><thead><tr><th>担当</th><th>状態・エージェント</th><th>会話ID</th><th>操作</th></tr></thead><tbody>{tbody}</tbody></table>"
        ));
    }

    if screen == "settings" {
        let conc = concurrency_limit(state.get("maxConcurrentVideos")).unwrap_or(2);
        let psize = preview_size_limit(state.get("previewLimitMiB")).unwrap_or(64);
        let skill_dir = state.get("skillDir").and_then(Value::as_str).unwrap_or("");
        body.push_str(&format!(
            "<h2>設定</h2><section class=\"card\"><h3>動画制作の並列数</h3><form data-soda-action=\"concurrency\"><label>最大並列数<input type=\"number\" name=\"maxConcurrentVideos\" min=\"1\" max=\"{MAX_CONCURRENT_VIDEOS}\" step=\"1\" required value=\"{conc}\"></label><button>保存</button></form><small>1〜8本（初期値2本）。空きメモリと他の作業中・入力待ちエージェントも考慮して起動します。メモリを測れない場合は1本ずつ。上限を下げても制作中の動画は停止せず、次の起動から適用します。</small></section><section class=\"card\"><h3>成果物の表示サイズ</h3><form data-soda-action=\"preview-size\"><label>表示前に確認するサイズ（MiB）<input type=\"number\" name=\"previewLimitMiB\" min=\"0\" step=\"1\" required value=\"{psize}\"></label><button>保存</button></form><small>初期値64MiB。超えた場合も確認で「OK」を押すと表示できます。0はサイズ確認なし。動画HTML・テキスト・画像の成果物に適用します。</small></section><h2>制作環境</h2><section class=\"card\"><h3>制作スキル</h3><form data-soda-action=\"settings\"><label>yukkuri-kaisetsu のフォルダ<input name=\"skillDir\" value=\"{}\" placeholder=\"/path/to/skills/video/yukkuri-kaisetsu\"></label><button>保存</button></form><small>素材・VOICEVOX・公開ツールは導入先で用意します。</small></section>",
            esc(skill_dir)
        ));
        if !workers.is_empty() {
            let badges: String = workers
                .iter()
                .map(|w| {
                    let name = w
                        .agent
                        .as_deref()
                        .or(w.label.as_deref())
                        .unwrap_or("ターミナル");
                    let st = if w.agent.is_some() {
                        agent_state_label(&w.state)
                    } else {
                        "端末"
                    };
                    format!(
                        "<span class=\"badge\">{} · {st} · {}</span>",
                        esc(name),
                        esc(&w.id[..w.id.len().min(8)])
                    )
                })
                .collect();
            body.push_str(&format!(
                "<section aria-label=\"この制作環境の作業ペイン\"><h2>作業ペイン・エージェント</h2><div class=\"row\">{badges}</div></section>"
            ));
        }
        body.push_str(&format!(
            "<div class=\"row\">{}</div><small>videos配下を読み取り、登録済みを除いて一覧へ追加します。工程は未確認として登録します。</small>",
            button("import", "", "既存の制作物を取り込む")
        ));
    }

    body.push_str("</section>");

    if let Some(proj) = p {
        let reason = operation_block(proj, workers);
        if !reason.is_empty() {
            let status_card = format!(
                "<section class=\"card\" role=\"status\" data-operation-block><strong>次の指示は送信できません</strong><p>{}</p><small>同じ動画への作成・投稿・追加指示・制作ジョブをまとめて制御しています。画面切替、成果物確認、中止操作は利用できます。</small></section>",
                esc(reason)
            );
            body = body.replace("<div data-operation-notice></div>", &status_card);
            body = disable_command_buttons(&body);
            let last_instr = proj.get("lastInstruction").filter(|v| v.is_object());
            if let Some(li) = last_instr
                && matches!(
                    li.get("status").and_then(Value::as_str),
                    Some("sent" | "delegated" | "attention" | "sending" | "resuming")
                )
            {
                let pid = proj.get("id").and_then(Value::as_str).unwrap_or("");
                let lid = li.get("id").and_then(Value::as_str).unwrap_or("");
                body.push_str(&format!(
                    "<details><summary>担当の終了・受信状況を確認した場合</summary><p>担当の作業と投稿結果を確認してから記録してください。作業中の解除や、指示の取消・再送は行いません。</p><form data-soda-action=\"confirm-instruction\"><input type=\"hidden\" name=\"project\" value=\"{}\"><input type=\"hidden\" name=\"instructionId\" value=\"{}\"><label><input type=\"checkbox\" name=\"confirmed\" value=\"yes\" required>担当の作業が終了し、前の指示の受信状況を確認しました</label><button>終了・受信の確認を記録</button></form></details>",
                    esc(pid),
                    esc(lid)
                ));
            }
        }
    }

    if context.fragment {
        return body;
    }
    format!("{CSS}<main>{body}</main>{}", preview_popup())
}

pub fn band_ui(state: &Value, selected: Option<&str>) -> String {
    let projects = state
        .get("projects")
        .and_then(Value::as_array)
        .map(Vec::as_slice)
        .unwrap_or(&[]);
    let p = selected.and_then(|sid| {
        projects
            .iter()
            .find(|item| item.get("id").and_then(Value::as_str) == Some(sid))
    });
    let detail_stage_names = if p.is_some_and(is_mv) {
        MV_STAGE_NAMES
    } else {
        STAGE_NAMES
    };
    let title = p
        .and_then(|pr| pr.get("title").and_then(Value::as_str))
        .unwrap_or("Yukkuri Studio");

    let summary = if let Some(proj) = p {
        let done = STAGES
            .iter()
            .filter(|s| {
                proj.get("stages")
                    .and_then(|st| st.get(*s))
                    .and_then(|v| v.get("status"))
                    .and_then(Value::as_str)
                    == Some("done")
            })
            .count();
        let current = STAGES.iter().position(|s| {
            matches!(
                proj.get("stages")
                    .and_then(|st| st.get(*s))
                    .and_then(|v| v.get("status"))
                    .and_then(Value::as_str),
                Some("working" | "review" | "failed")
            )
        });
        let suffix = current
            .map(|idx| {
                let st = proj
                    .get("stages")
                    .and_then(|s| s.get(STAGES[idx]))
                    .and_then(|v| v.get("status"))
                    .and_then(Value::as_str)
                    .unwrap_or("pending");
                format!(" · {}: {}", detail_stage_names[idx], status_label(st))
            })
            .unwrap_or_default();
        format!("{done}/9 工程完了{suffix}")
    } else {
        let count_status = |target: &str| -> usize {
            projects
                .iter()
                .map(|item| {
                    STAGES
                        .iter()
                        .filter(|s| {
                            item.get("stages")
                                .and_then(|st| st.get(*s))
                                .and_then(|v| v.get("status"))
                                .and_then(Value::as_str)
                                == Some(target)
                        })
                        .count()
                })
                .sum()
        };
        format!(
            "{} 制作 · {}/{} 工程完了 · 作業中 {} · 確認待ち {} · 要対応 {}",
            projects.len(),
            count_status("done"),
            projects.len() * STAGES.len(),
            count_status("working"),
            count_status("review"),
            count_status("failed"),
        )
    };

    format!(
        "{CSS}<div class=\"row\" style=\"padding:4px 10px\"><strong>🎬 {}</strong><small>{summary}</small></div>",
        esc(title)
    )
}

pub fn text_preview(title: &str, text: &str) -> String {
    format!(
        "{CSS}<main><h1>{}</h1><pre>{}</pre></main>",
        esc(title),
        esc(text)
    )
}

pub fn movie_preview() -> String {
    format!(
        "{CSS}<main><h1>動画を確認</h1><p id=\"loading\">転送を待っています…</p><iframe id=\"movie\" title=\"動画プレビュー\" sandbox=\"allow-scripts\" style=\"width:100%;height:65vh;border:0\"></iframe></main><script>\n(()=>{{let chunks=[],bytes=0,url=null,stream=null;const loading=document.getElementById('loading'),frame=document.getElementById('movie');\nsoda.onMessage(d=>{{if(d.type==='start'){{chunks=[];bytes=0;stream=d.stream;loading.textContent='動画を転送しています…';return}}if(d.stream!==stream)return;if(d.type==='chunk'){{const raw=atob(d.data);bytes+=raw.length;if(bytes>67108864){{chunks=[];loading.textContent='動画が64MiBを超えています';return}}chunks.push(Uint8Array.from(raw,c=>c.charCodeAt(0)));loading.textContent=(bytes/1048576).toFixed(1)+' MiB 転送済み'}}if(d.type==='end'){{if(url)URL.revokeObjectURL(url);url=URL.createObjectURL(new Blob(chunks,{{type:'text/html;charset=utf-8'}}));chunks=[];frame.src=url;loading.textContent='再生・字幕・音声・クレジットを確認してください'}}}});\nsoda.action('preview-ready');}})();</script>"
    )
}
