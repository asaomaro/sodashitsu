//! Entry point for the native Rust `soda-plugin-aidev` Sodashitsu extension.
//!
//! Communicates with Sodashitsu over NDJSON stdio via `sodashitsu-extension-sdk`.

use serde_json::{Map, Value, json};
use sha1::{Digest, Sha1};
use soda_plugin_aidev::agents::{
    AgentsManager, LogEntry, OpContext, PaneInfo, RealSodaRunner, TaskCaller,
};
use soda_plugin_aidev::data::{self, BoxFuture, Overview, StatusCache, WaitMode};
use soda_plugin_aidev::operations::{self, Model, Operations, build_model, from_ui};
use soda_plugin_aidev::ui::{
    app_html, band_html, chunk_items, chunk_text, static_html, strip_control, terminal_markdown,
    ui_model,
};
use soda_plugin_aidev::{PluginError, Result, clip_hard, now_ms};
use sodashitsu_extension_sdk::{CallOptions, Client, Options, Session};
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::Mutex;
use uuid::Uuid;

const NAME: &str = "aidev";
const TERMINAL_NAME: &str = "aidev-terminal";
const VIEW_ID: &str = "progress";
const POLL_MS: u64 = 3_000;
const SEND_GAP_MS: i64 = 60;
const CAPTURE_MS: i64 = 8_000;
const CALL_DEADLINE_MS: u64 = 25_000;
const AUTO_START_AFTER_MS: i64 = 8_000;
const RESTORE_WAIT_MS: i64 = 35_000;
const FEATURES_POLL_MS: i64 = 15_000;

const LAUNCH_OPS: &[&str] = &[
    "supervisor-start",
    "supervisor-resume",
    "worker-start",
    "worker-resume",
];

struct SdkTaskCaller {
    client: Client,
    supported: bool,
}

impl TaskCaller for SdkTaskCaller {
    fn call<'a>(&'a self, method: &'a str, params: Value) -> BoxFuture<'a, Result<Value>> {
        Box::pin(async move {
            if !self.supported {
                return Err(PluginError::expected(
                    "操作元の担当に対応したSodashitsuとagent-start許可が必要です",
                ));
            }
            self.client
                .call(
                    method,
                    Some(params),
                    CallOptions {
                        timeout: Duration::from_secs(15),
                    },
                )
                .await
                .map_err(|e| {
                    if let Some(svc) = e.service() {
                        PluginError::coded(svc.code(), svc.message())
                    } else {
                        PluginError::internal(format!("SDK task call failed: {e}"))
                    }
                })?
                .ok_or_else(|| PluginError::internal("SDK task call returned empty result"))
        })
    }
}

#[derive(Clone, Debug)]
struct ViewBinding {
    instance_id: Option<Uuid>,
    pane_id: String,
    placement: String,
    display_name: String,
    terminal_display: Option<String>,
}

#[derive(Clone, Debug)]
struct ParsedPane {
    info: PaneInfo,
    anchor: bool,
    anchor_instance: Option<Uuid>,
    terminal_display: Option<String>,
    views: Vec<ViewBinding>,
}

impl ParsedPane {
    fn is_ours(&self) -> bool {
        !self.info.project_dir.is_empty() && (self.anchor || !self.views.is_empty())
    }
}

fn parse_panes(value: &Value, ext_key: &str) -> Vec<ParsedPane> {
    let Some(arr) = value.as_array() else {
        return Vec::new();
    };
    let mut out = Vec::with_capacity(arr.len());
    for raw in arr {
        let Some(id) = raw.get("id").and_then(Value::as_str) else {
            continue;
        };
        let tab_id = raw
            .get("tabId")
            .or_else(|| raw.get("tab_id"))
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_owned();
        let workspace_id = raw
            .get("workspaceId")
            .or_else(|| raw.get("workspace_id"))
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_owned();
        let project_dir = raw
            .get("projectDir")
            .or_else(|| raw.get("project_dir"))
            .or_else(|| raw.get("cwd"))
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_owned();
        let virtual_pane = raw.get("virtual").and_then(Value::as_bool) == Some(true);
        let agent = raw.get("agent").and_then(|v| {
            v.as_str()
                .map(str::to_owned)
                .or_else(|| v.get("kind").and_then(Value::as_str).map(str::to_owned))
        });
        let agent_state = raw
            .get("agentState")
            .or_else(|| raw.get("agent_state"))
            .and_then(Value::as_str)
            .map(str::to_owned);
        let label = raw
            .get("label")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_owned();

        // Native Rust app binding: content.kind == "app" && content.binding.extension_key == ext_key
        let native_binding = raw
            .get("content")
            .filter(|c| c.get("kind").and_then(Value::as_str) == Some("app"))
            .and_then(|c| c.get("binding"));
        let native_anchor = native_binding
            .is_some_and(|b| b.get("extension_key").and_then(Value::as_str) == Some(ext_key));
        let native_instance = native_binding
            .and_then(|b| b.get("id"))
            .and_then(Value::as_str)
            .and_then(|s| Uuid::parse_str(s).ok());

        // Legacy/JS plugin binding shape fallback
        let plugin_anchor = raw.get("plugin").is_some_and(|p| {
            p.get("extensionKey").and_then(Value::as_str) == Some(ext_key)
                && p.get("display").and_then(Value::as_str) == Some(NAME)
        });
        let anchor = (native_anchor || plugin_anchor) && !project_dir.is_empty();
        let terminal_display = if native_anchor {
            Some(TERMINAL_NAME.to_owned())
        } else {
            raw.get("plugin")
                .and_then(|p| p.get("terminalDisplay"))
                .and_then(Value::as_str)
                .map(str::to_owned)
        };

        let mut views = Vec::new();
        if let Some(raw_views) = raw.get("views").and_then(Value::as_array) {
            for v in raw_views {
                let v_key = v
                    .get("extension_key")
                    .or_else(|| v.get("extensionKey"))
                    .and_then(Value::as_str);
                if v_key != Some(ext_key) {
                    continue;
                }
                let v_id = v
                    .get("view_id")
                    .or_else(|| v.get("viewId"))
                    .and_then(Value::as_str);
                if let Some(vid) = v_id
                    && vid != VIEW_ID
                {
                    continue;
                }
                let instance_id = v
                    .get("id")
                    .and_then(Value::as_str)
                    .and_then(|s| Uuid::parse_str(s).ok());
                let display_name = v
                    .get("display")
                    .and_then(Value::as_str)
                    .map(str::to_owned)
                    .or_else(|| instance_id.map(|u| u.simple().to_string()))
                    .unwrap_or_else(|| VIEW_ID.to_owned());
                let terminal_display = v
                    .get("terminal_display")
                    .or_else(|| v.get("terminalDisplay"))
                    .and_then(Value::as_str)
                    .map(str::to_owned);
                let placement = v
                    .get("placement")
                    .and_then(Value::as_str)
                    .unwrap_or("right")
                    .to_owned();
                let pane_id = v
                    .get("paneId")
                    .or_else(|| v.get("pane_id"))
                    .and_then(Value::as_str)
                    .unwrap_or(id)
                    .to_owned();
                views.push(ViewBinding {
                    instance_id,
                    pane_id,
                    placement,
                    display_name,
                    terminal_display,
                });
            }
        }

        out.push(ParsedPane {
            info: PaneInfo {
                id: id.to_owned(),
                tab_id,
                workspace_id,
                project_dir,
                virtual_pane,
                agent,
                agent_state,
                label,
            },
            anchor,
            anchor_instance: native_instance,
            terminal_display,
            views,
        });
    }
    out
}

struct RootState {
    first_seen_ms: i64,
    auto_tried: bool,
    sig: String,
    overview: Option<Overview>,
    model: Option<Model>,
    last_capture_ms: i64,
    housekeeping: bool,
}

#[derive(Default)]
struct SentMemo {
    state: String,
    lists: HashMap<String, String>,
    detail: String,
}

struct AppState {
    client: Client,
    run_id: Uuid,
    ext_key: String,
    reg_version: String,
    script_allowed: bool,
    script_enabled: bool,
    operator_supported: bool,
    last_features_ms: i64,
    seq: u64,
    panes: Vec<ParsedPane>,
    roots: HashMap<PathBuf, RootState>,
    shown: HashMap<String, String>,
    active: HashMap<String, (String, String)>,
    ready: HashSet<String>,
    dismissed: HashSet<String>,
    sent: HashMap<String, SentMemo>,
    selected: HashMap<String, String>,
    last_send_ms: HashMap<String, i64>,
    reported: HashSet<String>,
    ops: Operations,
}

impl AppState {
    fn log_once(&mut self, msg: &str) {
        let clipped = clip_hard(msg, 1000);
        if self.reported.insert(clipped.clone()) {
            if self.reported.len() > 100 {
                self.reported.clear();
            }
            eprintln!("{clipped}");
        }
    }

    fn pane_infos(&self) -> Vec<PaneInfo> {
        self.panes.iter().map(|p| p.info.clone()).collect()
    }

    fn context_for_pane(&self, pane_id: &str) -> Result<OpContext> {
        let pane = self
            .panes
            .iter()
            .find(|p| p.info.id == pane_id && p.is_ours())
            .ok_or_else(|| {
                PluginError::expected("対象の aidev アプリ（またはビュー）が見つかりません")
            })?;
        Ok(OpContext {
            root: PathBuf::from(&pane.info.project_dir),
            tab_id: pane.info.tab_id.clone(),
            workspace_id: pane.info.workspace_id.clone(),
            pane_id: pane.info.id.clone(),
            panes: self.pane_infos(),
        })
    }

    fn matches_app_target(&self, pane_id: &str, instance_id: Uuid) -> bool {
        self.panes.iter().any(|p| {
            p.info.id == pane_id
                && (p.anchor_instance == Some(instance_id)
                    || p.views.iter().any(|v| v.instance_id == Some(instance_id)))
        })
    }

    async fn rpc(&self, method: &str, params: Option<Value>) -> Result<Value> {
        self.client
            .call(
                method,
                params,
                CallOptions {
                    timeout: Duration::from_secs(15),
                },
            )
            .await
            .map_err(|e| {
                if let Some(svc) = e.service() {
                    PluginError::coded(svc.code(), svc.message())
                } else {
                    PluginError::internal(format!("{method}: {e}"))
                }
            })?
            .ok_or_else(|| PluginError::internal(format!("{method}: empty result")))
    }

    async fn set_display(
        &mut self,
        pane_id: &str,
        name: &str,
        mut params: Map<String, Value>,
        signature: &str,
    ) -> bool {
        let id = format!("{pane_id}|{name}");
        self.active
            .insert(id.clone(), (pane_id.to_owned(), name.to_owned()));
        if self.dismissed.contains(&id)
            || self.shown.get(&id).map(String::as_str) == Some(signature)
        {
            return false;
        }
        if name == NAME {
            self.ready.remove(pane_id);
            self.sent.remove(pane_id);
        }
        params.insert("paneId".to_owned(), json!(pane_id));
        params.insert("name".to_owned(), json!(name));
        match self.rpc("display.set", Some(Value::Object(params))).await {
            Ok(_) => {
                self.shown.insert(id, signature.to_owned());
                true
            }
            Err(e) => {
                self.log_once(&e.message);
                false
            }
        }
    }

    async fn send(&mut self, pane_id: &str, data: Value) -> bool {
        let now = now_ms();
        let next_slot = now.max(self.last_send_ms.get(pane_id).copied().unwrap_or(0) + SEND_GAP_MS);
        self.last_send_ms.insert(pane_id.to_owned(), next_slot);
        if next_slot > now {
            tokio::time::sleep(Duration::from_millis((next_slot - now) as u64)).await;
        }
        match self
            .rpc(
                "display.send",
                Some(json!({ "paneId": pane_id, "name": NAME, "data": data })),
            )
            .await
        {
            Ok(_) => true,
            Err(e) => {
                self.log_once(&e.message);
                self.ready.remove(pane_id);
                false
            }
        }
    }

    async fn send_list(
        &mut self,
        pane_id: &str,
        name: &str,
        list_key: &str,
        items: &[Value],
    ) -> bool {
        let parts = chunk_items(items, 40_000);
        self.seq += 1;
        let generation = self.seq;
        let total = parts.len();
        for (i, part) in parts.into_iter().enumerate() {
            if !self
                .send(
                    pane_id,
                    json!({
                        "type": "list",
                        "name": name,
                        "key": list_key,
                        "gen": generation,
                        "part": i,
                        "parts": total,
                        "items": part,
                    }),
                )
                .await
            {
                return false;
            }
        }
        true
    }

    async fn send_detail(&mut self, pane_id: &str, root: &PathBuf, slug: &str) -> Result<()> {
        let detail = data::load_work_detail(root, slug, &self.ops.cache, WaitMode::NoWait).await?;
        let tasks_items: Vec<Value> = detail
            .tasks_list
            .iter()
            .map(|t| serde_json::to_value(t).unwrap_or(Value::Null))
            .collect();
        let event_items: Vec<Value> = detail
            .events
            .iter()
            .map(|e| serde_json::to_value(e).unwrap_or(Value::Null))
            .collect();
        let mut core = serde_json::to_value(&detail)
            .map_err(|e| PluginError::internal(format!("detail json error: {e}")))?;
        if let Some(obj) = core.as_object_mut() {
            obj.remove("tasksList");
            obj.remove("events");
            if serde_json::to_vec(&Value::Object(obj.clone()))
                .map(|b| b.len())
                .unwrap_or(0)
                > 55_000
            {
                obj.insert("values".to_owned(), json!({}));
            }
        }
        self.send(pane_id, json!({ "type": "detail", "detail": core }))
            .await;
        self.send_list(pane_id, "tasks", slug, &tasks_items).await;
        self.send_list(pane_id, "events", slug, &event_items).await;
        Ok(())
    }

    async fn send_doc(
        &mut self,
        pane_id: &str,
        root: &PathBuf,
        slug: &str,
        name: &str,
    ) -> Result<()> {
        let doc = data::load_doc(root, slug, name).await?;
        let clean = strip_control(&doc.text);
        let parts = chunk_text(&clean, 40_000);
        self.seq += 1;
        let generation = self.seq;
        let total = parts.len();
        for (i, text) in parts.into_iter().enumerate() {
            self.send(
                pane_id,
                json!({
                    "type": "doc",
                    "slug": slug,
                    "name": name,
                    "gen": generation,
                    "part": i,
                    "parts": total,
                    "text": text,
                    "truncated": doc.truncated,
                }),
            )
            .await;
        }
        Ok(())
    }

    async fn notify(&mut self, pane_id: &str, level: &str, text: &str) {
        if self.ready.contains(pane_id) {
            self.send(
                pane_id,
                json!({ "type": "notice", "level": level, "text": text }),
            )
            .await;
        }
    }

    async fn push_data(
        &mut self,
        pane_id: &str,
        root: &PathBuf,
        model: &Model,
        sig: &str,
        force: bool,
    ) {
        let payload = ui_model(model);
        let mut state = payload.state;
        let mut state_json = state.to_string();
        if state_json.len() > 58_000
            && let Some(obj) = state.as_object_mut()
            && let Some(log) = obj.get_mut("log").and_then(Value::as_array_mut)
        {
            log.truncate(8);
            state_json = state.to_string();
        }
        let mut memo = if force {
            SentMemo::default()
        } else {
            self.sent.remove(pane_id).unwrap_or_default()
        };
        if memo.state != state_json {
            if !self
                .send(pane_id, json!({ "type": "state", "state": state }))
                .await
            {
                self.sent.insert(pane_id.to_owned(), memo);
                return;
            }
            memo.state = state_json;
        }
        for (name, items) in [
            ("works", &payload.works),
            ("workers", &payload.workers),
            ("backlog", &payload.backlog),
            ("related", &payload.related),
        ] {
            let j = serde_json::to_string(items).unwrap_or_default();
            if memo.lists.get(name).map(String::as_str) != Some(j.as_str()) {
                if !self.send_list(pane_id, name, "", items).await {
                    self.sent.insert(pane_id.to_owned(), memo);
                    return;
                }
                memo.lists.insert(name.to_owned(), j);
            }
        }
        if let Some(slug) = self.selected.get(pane_id).cloned() {
            let detail_sig = format!("{sig}|{slug}");
            if memo.detail != detail_sig {
                memo.detail = detail_sig;
                if let Err(e) = self.send_detail(pane_id, root, &slug).await {
                    let msg = e.public_message();
                    self.send(
                        pane_id,
                        json!({ "type": "notice", "level": "warn", "text": msg }),
                    )
                    .await;
                }
            }
        }
        self.sent.insert(pane_id.to_owned(), memo);
    }

    async fn reconcile(&mut self, force: bool) {
        let now = now_ms();
        if now - self.last_features_ms > FEATURES_POLL_MS {
            self.last_features_ms = now;
            if let Ok(r) = self.rpc("ext.features", Some(json!({}))).await
                && let Some(enabled) = r
                    .get("display")
                    .and_then(|d| d.get("scriptEnabled"))
                    .and_then(Value::as_bool)
            {
                self.script_enabled = self.script_allowed && enabled;
            }
        }

        let mut wanted: HashSet<String> = HashSet::new();
        let mut by_root: HashMap<PathBuf, Vec<ParsedPane>> = HashMap::new();
        for p in &self.panes {
            if p.is_ours() {
                by_root
                    .entry(PathBuf::from(&p.info.project_dir))
                    .or_default()
                    .push(p.clone());
            }
        }
        self.roots.retain(|r, _| by_root.contains_key(r));

        let pane_infos = self.pane_infos();
        for (root, group) in by_root {
            let sig = data::data_signature(&root).await;
            let rec = self.roots.entry(root.clone()).or_insert(RootState {
                first_seen_ms: now,
                auto_tried: false,
                sig: String::new(),
                overview: None,
                model: None,
                last_capture_ms: 0,
                housekeeping: false,
            });
            if force || rec.sig != sig || rec.overview.is_none() {
                rec.overview = Some(
                    data::load_overview(&root, &self.ops.cache, WaitMode::NoWait, Some(&sig)).await,
                );
                rec.sig = sig.clone();
            }
            let model = match build_model(
                &root,
                &pane_infos,
                &self.ops.cache,
                &self.ops.agents,
                rec.overview.clone(),
                WaitMode::NoWait,
            )
            .await
            {
                Ok(m) => m,
                Err(e) => {
                    self.log_once(&e.message);
                    for (id, (pid, _)) in &self.active {
                        if group.iter().any(|p| p.info.id == *pid) {
                            wanted.insert(id.clone());
                        }
                    }
                    continue;
                }
            };
            rec.model = Some(model.clone());

            let needs_cap = model
                .supervisor
                .as_ref()
                .is_some_and(|s| s.session_pending && s.recorded_status != "failed")
                || model
                    .workers
                    .iter()
                    .any(|w| w.session_pending && w.recorded_status != "failed");
            if now - rec.last_capture_ms > CAPTURE_MS && needs_cap {
                rec.last_capture_ms = now;
                let _ = self.ops.agents.capture_sessions(&root).await;
            }

            let anchor_pane = group.iter().find(|p| p.anchor).cloned();
            if let Some(anchor) = &anchor_pane
                && std::env::var_os("SODA_SERVER_URL").is_some()
                && !rec.housekeeping
            {
                rec.housekeeping = true;
                if let Ok(ctx) = self.context_for_pane(&anchor.info.id) {
                    let agents = self.ops.agents.clone();
                    let root_clone = root.clone();
                    tokio::spawn(async move {
                        let _ = agents.finish_all(&root_clone, &ctx).await;
                        let _ = agents.finish_done(&root_clone, &ctx).await;
                    });
                }
                if let Some(r) = self.roots.get_mut(&root) {
                    r.housekeeping = false;
                }
            }

            for pane in &group {
                if pane.anchor {
                    let use_script = self.script_enabled;
                    wanted.insert(format!("{}|{NAME}", pane.info.id));
                    let (content, fmt, display_sig) = if use_script {
                        (app_html(), "script-html", "script".to_owned())
                    } else {
                        let html = static_html(
                            &model,
                            "設定「スクリプトが動く表示」が無効なため、読むだけの画面です。操作は sodactl plugin call で行えます。",
                        );
                        let s = format!("html|{}", sha1_hex(&html));
                        (html, "html", s)
                    };
                    let mut params = Map::new();
                    params.insert("title".to_owned(), json!("aidev"));
                    params.insert("kind".to_owned(), json!("panel"));
                    params.insert("format".to_owned(), json!(fmt));
                    params.insert("content".to_owned(), json!(content));
                    params.insert("dock".to_owned(), json!("right"));
                    params.insert("size".to_owned(), json!(360));
                    self.set_display(&pane.info.id, NAME, params, &display_sig)
                        .await;
                    if use_script && self.ready.contains(&pane.info.id) {
                        self.push_data(&pane.info.id, &root, &model, &sig, force)
                            .await;
                    }
                    if let Some(term_name) = &pane.terminal_display {
                        wanted.insert(format!("{}|{term_name}", pane.info.id));
                        let md = terminal_markdown(&model);
                        let md_sig = sha1_hex(&md);
                        let mut params = Map::new();
                        params.insert("title".to_owned(), json!("aidev"));
                        params.insert("kind".to_owned(), json!("panel"));
                        params.insert("format".to_owned(), json!("markdown"));
                        params.insert("content".to_owned(), json!(md));
                        params.insert("dock".to_owned(), json!("right"));
                        params.insert("size".to_owned(), json!(360));
                        self.set_display(&pane.info.id, term_name, params, &md_sig)
                            .await;
                    }
                    self.maybe_auto_start(&root, &pane.info.id, &model).await;
                }

                for v in &pane.views {
                    let html = band_html(&model);
                    let html_sig = format!("{}|{}", sha1_hex(&html), v.placement);
                    wanted.insert(format!("{}|{}", v.pane_id, v.display_name));
                    let mut params = view_placement(&v.placement);
                    params.insert("title".to_owned(), json!("aidev の進捗"));
                    params.insert("format".to_owned(), json!("html"));
                    params.insert("content".to_owned(), json!(html));
                    self.set_display(&v.pane_id, &v.display_name, params, &html_sig)
                        .await;

                    if let Some(term_name) = &v.terminal_display {
                        let md = terminal_markdown(&model);
                        let md_sig = format!("{}|{}", sha1_hex(&md), v.placement);
                        wanted.insert(format!("{}|{term_name}", v.pane_id));
                        let mut params = view_placement(&v.placement);
                        params.insert("title".to_owned(), json!("aidev の進捗"));
                        params.insert("format".to_owned(), json!("markdown"));
                        params.insert("content".to_owned(), json!(md));
                        self.set_display(&v.pane_id, term_name, params, &md_sig)
                            .await;
                    }
                }
            }
        }

        let stale: Vec<(String, String, String)> = self
            .active
            .iter()
            .filter(|(id, _)| !wanted.contains(*id))
            .map(|(id, (pid, name))| (id.clone(), pid.clone(), name.clone()))
            .collect();
        for (id, pid, name) in stale {
            self.active.remove(&id);
            self.shown.remove(&id);
            self.dismissed.remove(&id);
            if name == NAME {
                self.ready.remove(&pid);
                self.sent.remove(&pid);
                self.selected.remove(&pid);
                self.last_send_ms.remove(&pid);
            }
            let _ = self
                .rpc(
                    "display.close",
                    Some(json!({ "paneId": pid, "name": name })),
                )
                .await;
        }
    }

    async fn maybe_auto_start(&mut self, root: &PathBuf, anchor_pane_id: &str, model: &Model) {
        if std::env::var_os("SODA_SERVER_URL").is_none() {
            return;
        }
        let now = now_ms();
        let Some(rec) = self.roots.get_mut(root) else {
            return;
        };
        if rec.auto_tried {
            return;
        }
        let elapsed = now - rec.first_seen_ms;
        if elapsed < AUTO_START_AFTER_MS {
            return;
        }
        if let Some(sup) = &model.supervisor
            && !sup.alive
            && self.panes.iter().any(|p| p.info.id == sup.pane_id)
            && elapsed < RESTORE_WAIT_MS
        {
            return;
        }
        rec.auto_tried = true;
        if model.supervisor.as_ref().is_some_and(|s| s.alive)
            || !model.settings.auto_start_supervisor
        {
            return;
        }
        let Ok(ctx) = self.context_for_pane(anchor_pane_id) else {
            return;
        };
        match self.ops.agents.auto_start(root, &ctx).await {
            Ok(result) => {
                let warn = result.get("warning").and_then(Value::as_str).or_else(|| {
                    (result.get("status").and_then(Value::as_str) == Some("blocked"))
                        .then(|| result.get("message").and_then(Value::as_str))
                        .flatten()
                });
                if let Some(msg) = warn {
                    self.notify(anchor_pane_id, "warn", msg).await;
                }
            }
            Err(e) => {
                self.log_once(&e.message);
                self.ops
                    .agents
                    .note(
                        root,
                        LogEntry {
                            at: String::new(),
                            from: "app".to_owned(),
                            slug: None,
                            kind: "error".to_owned(),
                            level: None,
                            message: format!(
                                "監督の自動起動に失敗しました: {}",
                                e.public_message()
                            ),
                        },
                    )
                    .await;
            }
        }
    }

    async fn handle_action(&mut self, value: &Value) {
        let Some(pane_id) = value.get("paneId").and_then(Value::as_str) else {
            return;
        };
        let Some(name) = value.get("name").and_then(Value::as_str) else {
            return;
        };
        let Some(action) = value.get("action").and_then(Value::as_str) else {
            return;
        };
        if name != NAME {
            return;
        }
        let Some(pane) = self
            .panes
            .iter()
            .find(|p| p.info.id == pane_id && p.anchor)
            .cloned()
        else {
            return;
        };
        let root = PathBuf::from(&pane.info.project_dir);
        let data = value.get("data").cloned().unwrap_or_else(|| json!({}));
        let Ok(ctx) = self.context_for_pane(pane_id) else {
            return;
        };

        let res: Result<bool> = async {
            match action {
                "ready" => {
                    self.ready.insert(pane_id.to_owned());
                    self.sent.remove(pane_id);
                    Ok(true)
                }
                "refresh" => {
                    self.notify(pane_id, "info", "読み直しました").await;
                    Ok(true)
                }
                "select" => {
                    let slug = data.get("slug").and_then(Value::as_str).unwrap_or("");
                    data::load_work_detail(&root, slug, &self.ops.cache, WaitMode::NoWait).await?;
                    self.selected.insert(pane_id.to_owned(), slug.to_owned());
                    if let Some(memo) = self.sent.get_mut(pane_id) {
                        memo.detail.clear();
                    }
                    Ok(true)
                }
                "doc" => {
                    let slug = data.get("slug").and_then(Value::as_str).unwrap_or("");
                    let doc_name = data.get("name").and_then(Value::as_str).unwrap_or("");
                    self.send_doc(pane_id, &root, slug, doc_name).await?;
                    Ok(false)
                }
                "settings-save" => {
                    if data.get("execution").and_then(Value::as_str) == Some("operator")
                        && !self.operator_supported
                    {
                        return Err(PluginError::expected(
                            "操作元の担当に対応したSodashitsuとagent-start許可が必要です",
                        ));
                    }
                    let payload = json!({
                        "execution": data.get("execution").and_then(Value::as_str).unwrap_or("server"),
                        "supervisorModel": data.get("supervisorModel").and_then(Value::as_str).unwrap_or(""),
                        "workerModel": data.get("workerModel").and_then(Value::as_str).unwrap_or(""),
                        "permissionMode": data.get("permissionMode").and_then(Value::as_str).unwrap_or(""),
                        "autoStartSupervisor": data.get("autoStartSupervisor").and_then(Value::as_str) == Some("true"),
                        "supervisorKind": data.get("supervisorKind").and_then(Value::as_str).unwrap_or("claude"),
                        "workerKind": data.get("workerKind").and_then(Value::as_str).unwrap_or("claude"),
                        "codexPermission": data.get("codexPermission").and_then(Value::as_str).unwrap_or(""),
                        "exitOnDone": data.get("exitOnDone").and_then(Value::as_str) != Some("false"),
                    });
                    self.ops.agents.save_settings(&root, &payload).await?;
                    self.notify(pane_id, "info", "設定を保存しました").await;
                    Ok(true)
                }
                "delegate" => {
                    let slug = data.get("slug").and_then(Value::as_str).unwrap_or("");
                    let r = self.ops.delegate(&ctx, slug).await?;
                    self.notify(pane_id, "info", &result_text(&r)).await;
                    Ok(true)
                }
                "supervisor-start"
                | "supervisor-resume"
                | "supervisor-prompt"
                | "worker-start"
                | "worker-resume"
                | "worker-prompt"
                | "work-agent-prompt" => {
                    let params = if action == "supervisor-resume" {
                        json!({})
                    } else {
                        from_ui(&data)
                    };
                    let r = self.ops.call(action, &params, &ctx, "ui").await?;
                    let level = if r.get("status").and_then(Value::as_str) == Some("blocked") {
                        "warn"
                    } else {
                        "info"
                    };
                    self.notify(pane_id, level, &result_text(&r)).await;
                    Ok(true)
                }
                _ => Ok(false),
            }
        }
        .await;

        match res {
            Ok(should_reconcile) => {
                if should_reconcile {
                    self.reconcile(true).await;
                }
            }
            Err(e) => {
                if !e.expected {
                    self.log_once(&e.message);
                }
                let msg = e.public_message();
                self.ops
                    .agents
                    .note(
                        &root,
                        LogEntry {
                            at: String::new(),
                            from: "app".to_owned(),
                            slug: None,
                            kind: "error".to_owned(),
                            level: None,
                            message: format!("{action}: {msg}"),
                        },
                    )
                    .await;
                self.notify(pane_id, "error", &msg).await;
                self.reconcile(true).await;
            }
        }
    }
}

fn view_placement(placement: &str) -> Map<String, Value> {
    let mut map = Map::new();
    if let Some(edge) = placement.strip_prefix("band-") {
        map.insert("kind".to_owned(), json!("band"));
        map.insert("edge".to_owned(), json!(edge));
    } else {
        map.insert("kind".to_owned(), json!("panel"));
        map.insert("dock".to_owned(), json!(placement));
        map.insert("size".to_owned(), json!(360));
        map.insert("collapsed".to_owned(), json!(false));
    }
    map
}

fn sha1_hex(s: &str) -> String {
    let digest = Sha1::digest(s.as_bytes());
    digest.iter().map(|b| format!("{b:02x}")).collect()
}

fn result_text(r: &Value) -> String {
    let Some(obj) = r.as_object() else {
        return "完了しました".to_owned();
    };
    let base = obj
        .get("message")
        .and_then(Value::as_str)
        .or_else(|| match obj.get("status").and_then(Value::as_str) {
            Some("started") => Some("起動しました"),
            Some("resumed") => Some("再開しました"),
            Some("sent") => Some("送りました"),
            Some("recorded") => Some("記録しました"),
            _ => None,
        })
        .unwrap_or("完了しました");
    let mut extra = Vec::new();
    if let Some(w) = obj.get("warning").and_then(Value::as_str)
        && !w.is_empty()
    {
        extra.push(w);
    }
    if let Some(ws) = obj.get("warnings").and_then(Value::as_array) {
        for w in ws {
            if let Some(s) = w.as_str()
                && !s.is_empty()
            {
                extra.push(s);
            }
        }
    }
    if extra.is_empty() {
        base.to_owned()
    } else {
        format!("{base}（注意: {}）", extra.join(" / "))
    }
}

async fn run() -> std::result::Result<(), Box<dyn std::error::Error>> {
    let mut session = Session::stdio(Options::default()).await?;
    let hello = session.hello().clone();
    let run_id = hello.run_id();
    let client = session.client();

    let script_allowed = hello.allow().iter().any(|a| a == "script-html");
    let script_enabled = script_allowed
        && hello
            .display()
            .get("scriptEnabled")
            .and_then(Value::as_bool)
            == Some(true);
    let operator_supported = (hello.supports("task.status") && hello.supports("task.prompt"))
        || (hello.supports("task.operator.request")
            && hello.supports("task.operator.status")
            && hello.supports("task.operator.prompt"))
        || (hello.supports("task.operator_request")
            && hello.supports("task.operator_status")
            && hello.supports("task.operator_prompt"));

    let (ext_key, reg_version) = if hello.supports("app.register") {
        let registered = client
            .call(
                "app.register",
                Some(json!({ "operations": operations::operation_definitions() })),
                CallOptions::default(),
            )
            .await?
            .ok_or("app.register missing result")?;
        let key = registered
            .get("key")
            .and_then(Value::as_str)
            .ok_or("app.register missing key")?
            .to_owned();
        let version = registered
            .get("version")
            .and_then(Value::as_str)
            .unwrap_or("1")
            .to_owned();
        (key, version)
    } else {
        let fallback_key = match hello.extension().root() {
            Some(root) => {
                use sha2::{Digest as _, Sha256};
                let hex: String = Sha256::digest(root.as_bytes())
                    .iter()
                    .map(|b| format!("{b:02x}"))
                    .collect();
                format!("project:{hex}:{}", hello.extension().id())
            }
            None => format!("user:{}", hello.extension().id()),
        };
        (fallback_key, String::new())
    };

    let task_caller: Arc<dyn TaskCaller> = Arc::new(SdkTaskCaller {
        client: client.clone(),
        supported: operator_supported,
    });
    let agents = AgentsManager::new(Arc::new(RealSodaRunner), Some(task_caller));
    let ops = Operations::new(StatusCache::default(), agents);

    let initial_panes = client
        .call("ext.panes", None, CallOptions::default())
        .await?
        .unwrap_or_else(|| json!([]));
    let parsed_panes = parse_panes(&initial_panes, &ext_key);

    let state = Arc::new(Mutex::new(AppState {
        client: client.clone(),
        run_id,
        ext_key: ext_key.clone(),
        reg_version,
        script_allowed,
        script_enabled,
        operator_supported,
        last_features_ms: now_ms(),
        seq: 0,
        panes: parsed_panes,
        roots: HashMap::new(),
        shown: HashMap::new(),
        active: HashMap::new(),
        ready: HashSet::new(),
        dismissed: HashSet::new(),
        sent: HashMap::new(),
        selected: HashMap::new(),
        last_send_ms: HashMap::new(),
        reported: HashSet::new(),
        ops,
    }));

    state.lock().await.reconcile(false).await;

    let mut poll = tokio::time::interval(Duration::from_millis(POLL_MS));
    poll.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);

    loop {
        tokio::select! {
            _ = poll.tick() => {
                state.lock().await.reconcile(false).await;
            }
            event = session.next_event() => {
                let Some(event) = event? else {
                    break;
                };
                match event.kind() {
                    "ext.panes" => {
                        let panes_val = &event.value()["panes"];
                        let mut st = state.lock().await;
                        st.panes = parse_panes(panes_val, &st.ext_key);
                        st.reconcile(false).await;
                    }
                    "display.action" => {
                        let val = event.value().clone();
                        state.lock().await.handle_action(&val).await;
                    }
                    "display.closed" => {
                        let val = event.value();
                        if let (Some(pid), Some(name)) = (
                            val.get("paneId").and_then(Value::as_str),
                            val.get("name").and_then(Value::as_str),
                        ) {
                            let mut st = state.lock().await;
                            let id = format!("{pid}|{name}");
                            st.shown.remove(&id);
                            if name == NAME {
                                st.ready.remove(pid);
                                st.sent.remove(pid);
                            }
                            match val.get("reason").and_then(Value::as_str) {
                                Some("dismissed") => { st.dismissed.insert(id); }
                                Some("script_disabled") => { st.script_enabled = false; }
                                _ => {}
                            }
                            st.reconcile(false).await;
                        }
                    }
                    "app.call" => {
                        if let Ok(Some(call)) = event.app_call() {
                            let state_clone = state.clone();
                            tokio::spawn(async move {
                                let target = call.target();
                                let pane_id = target.pane_id().to_string();
                                let instance_id = target.instance_id().as_uuid();
                                let op_name = call.operation().as_str().to_owned();
                                let params = call.params().clone();
                                let call_id = call.call_id();

                                let (valid_target, ctx_res, ops, client) = {
                                    let st = state_clone.lock().await;
                                    let valid = target.run_id().as_uuid() == st.run_id
                                        && target.extension_key().as_str() == st.ext_key
                                        && (st.reg_version.is_empty()
                                            || target.registration_version().to_string()
                                                == st.reg_version)
                                        && st.matches_app_target(&pane_id, instance_id);
                                    (
                                        valid,
                                        st.context_for_pane(&pane_id),
                                        st.ops.clone(),
                                        st.client.clone(),
                                    )
                                };

                                let outcome: Result<Value> = if !valid_target {
                                    Err(PluginError::expected(
                                        "対象の aidev アプリ（またはビュー）が見つかりません",
                                    ))
                                } else {
                                    match ctx_res {
                                        Err(e) => Err(e),
                                        Ok(ctx) => {
                                            if LAUNCH_OPS.contains(&op_name.as_str()) {
                                                let ops_bg = ops.clone();
                                                let op_bg = op_name.clone();
                                                let ctx_bg = ctx.clone();
                                                let handle = tokio::spawn(async move {
                                                    let res = ops_bg
                                                        .call(&op_bg, &params, &ctx_bg, "cli")
                                                        .await;
                                                    if let Err(ref e) = res {
                                                        ops_bg
                                                            .agents
                                                            .note(
                                                                &ctx_bg.root,
                                                                LogEntry {
                                                                    at: String::new(),
                                                                    from: "app".to_owned(),
                                                                    slug: None,
                                                                    kind: "error".to_owned(),
                                                                    level: None,
                                                                    message: format!(
                                                                        "{op_bg}: {}",
                                                                        e.public_message()
                                                                    ),
                                                                },
                                                            )
                                                            .await;
                                                    }
                                                    res
                                                });
                                                match tokio::time::timeout(
                                                    Duration::from_millis(CALL_DEADLINE_MS),
                                                    handle,
                                                )
                                                .await
                                                {
                                                    Ok(Ok(r)) => r,
                                                    Ok(Err(_)) => Err(PluginError::internal(
                                                        "操作タスクが異常終了しました",
                                                    )),
                                                    Err(_) => Ok(json!({
                                                        "status": "pending",
                                                        "message": "処理を続けています。結果は agents-list か log-list で確かめてください（自動では再試行しません）"
                                                    })),
                                                }
                                            } else {
                                                ops.call(&op_name, &params, &ctx, "cli").await
                                            }
                                        }
                                    }
                                };

                                let reply_params = match outcome {
                                    Ok(result) => json!({
                                        "call_id": call_id,
                                        "ok": true,
                                        "result": result,
                                    }),
                                    Err(e) => json!({
                                        "call_id": call_id,
                                        "ok": false,
                                        "error": e.public_message(),
                                    }),
                                };
                                let _ = client
                                    .call("app.result", Some(reply_params), CallOptions::default())
                                    .await;
                                state_clone.lock().await.reconcile(true).await;
                            });
                        }
                    }
                    _ => {}
                }
            }
        }
    }

    if !session.closed().await.transport_closed {
        return Err("incomplete SDK close".into());
    }
    Ok(())
}

#[tokio::main(flavor = "current_thread")]
async fn main() {
    if let Err(e) = run().await {
        eprintln!("soda-plugin-aidev failed: {e}");
        std::process::exit(1);
    }
}
