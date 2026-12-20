use base64::Engine as _;
use serde_json::{Value, json};
use sodashitsu_extension_sdk::{
    CallOptions, Client, Options, Session,
    artifact::{Open, Reference, stamp},
    codec::Extension,
};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tokio::io::AsyncReadExt;
use tokio::process::Command as TokioCommand;
use uuid::Uuid;

use yukkuri_studio::{
    Result, StudioError,
    audit::{audit_evidence, load_audit},
    completion::{completion_state, invalidate_completion},
    delivery::delivery_options,
    import::import_productions,
    instructions::{
        PostInstructionOptions, confirm_instruction_finished, instruction_history, post_instruction,
    },
    model::{
        artifact_name, artifact_path, concurrency_limit, init, load, metadata_dir,
        preview_size_limit, project_dir, project_of, project_of_mut, set_project_folder,
        set_review, set_stage, update,
    },
    notifications::{PaneScope, send_notification},
    operation_state::{WorkerInfo, assert_operation_available, is_quiet_action},
    playlist_routing::{apply_playlist_routing, read_playlist_routing},
    production_controls::{html_identity, record_html_review, request_manual_delivery, same_html},
    requests::{
        SodactlRunner, bind_supervisor, confirm_worker, orchestration_tick, queue_project,
        retry_request, start_supervisor, submit_normal_request, submit_request,
    },
    search::{search_options, search_projects},
    series::assert_dialogue_job,
    session_controls::{end_session, resume_session},
    sessions::{capture_sessions, register_session},
    sha256_hex,
    studio::{is_cli_command, main_cli},
    tasks::write_task,
    thumbnails::{read_thumbnail, thumbnail_descriptor},
    ui::{AgentKind, RenderContext, band_ui, library_signature, library_ui},
    write_atomic,
    youtube_feedback::{
        PythonYoutubeBridge, add_to_playlist, change_memberships, fetch_playlist_items,
        load_youtube_replies, playlist_view, refresh_memberships, refresh_playlists,
        refresh_youtube, refresh_youtube_summaries, request_youtube_draft, save_playlist_targets,
        save_youtube_draft, send_youtube_reply, youtube_view,
    },
};

#[derive(Clone, Debug)]
struct PaneInfo {
    id: String,
    workspace_id: String,
    tab_id: String,
    tab_label: Option<String>,
    label: Option<String>,
    project_dir: String,
    is_virtual: bool,
    agent: Option<String>,
    agent_state: String,
    instance_id: Option<String>,
    is_studio_main: bool,
    views: Vec<ViewBinding>,
}

#[derive(Clone, Debug)]
struct ViewBinding {
    id: String,
    pane_id: String,
    extension_key: String,
    view_id: String,
    placement: String,
    display: String,
}

struct PendingPreview {
    value: String,
    fingerprint: String,
    evidence: bool,
}

struct ActivePreview {
    token: String,
    file_ref: Option<Reference>,
    pending: Option<PendingPreview>,
}

struct ActiveJob {
    id: String,
    token: String,
    log: Arc<Mutex<String>>,
    cancelled: Arc<std::sync::atomic::AtomicBool>,
    pid: Option<u32>,
}

struct RuntimeState {
    client: Client,
    run_id: Uuid,
    extension_key: String,
    reg_version: Option<String>,
    http_artifacts: bool,
    task_supported: bool,
    script_enabled: bool,
    agent_kinds: Vec<AgentKind>,
    last_kinds_at: Option<Instant>,
    last_session_poll: Option<Instant>,
    available: Vec<PaneInfo>,
    available_observed_at: i64,
    panes: HashMap<String, PaneInfo>,
    selected: HashMap<String, String>,
    notices: HashMap<String, String>,
    closed: HashMap<String, HashSet<String>>,
    signatures: HashMap<String, String>,
    screens: HashMap<String, String>,
    detail_sections: HashMap<String, String>,
    playlist_selections: HashMap<String, String>,
    comment_pages: HashMap<String, usize>,
    searches: HashMap<String, Value>,
    search_requests: HashMap<String, String>,
    mounted: HashSet<String>,
    ready: HashSet<String>,
    movies: HashMap<String, ActivePreview>,
    view_signatures: HashMap<String, String>,
    view_instances: HashMap<String, ViewBinding>,
    display_sent_at: HashMap<String, Instant>,
    jobs: Arc<Mutex<HashMap<PathBuf, ActiveJob>>>,
}

impl RuntimeState {
    async fn rpc(&self, method: &str, params: Value) -> Result<Value> {
        self.client
            .call(method, Some(params), CallOptions::default())
            .await
            .map_err(|e| {
                if let Some(svc) = e.service() {
                    StudioError::new(svc.message())
                } else {
                    StudioError::new(format!("Sodashitsu の操作に失敗しました ({e})"))
                }
            })?
            .ok_or_else(|| StudioError::new("Sodashitsu の応答がありません"))
    }

    async fn display_send(&mut self, pane_id: &str, name: &str, data: Value) -> Result<()> {
        if let Some(last) = self.display_sent_at.get(pane_id) {
            let elapsed = last.elapsed();
            let gap = Duration::from_millis(65);
            if elapsed < gap {
                tokio::time::sleep(gap - elapsed).await;
            }
        }
        self.display_sent_at
            .insert(pane_id.to_owned(), Instant::now());
        let _ = self
            .rpc(
                "display.send",
                json!({ "paneId": pane_id, "name": name, "data": data }),
            )
            .await?;
        Ok(())
    }

    async fn set_display(
        &self,
        pane_id: &str,
        name: &str,
        title: &str,
        content: String,
        extra: Value,
    ) -> Result<()> {
        if self
            .closed
            .get(pane_id)
            .is_some_and(|set| set.contains(name))
        {
            return Ok(());
        }
        let mut params = json!({
            "paneId": pane_id,
            "name": name,
            "title": title,
            "kind": "panel",
            "format": "html",
            "content": content,
        });
        if let (Some(pobj), Some(eobj)) = (params.as_object_mut(), extra.as_object()) {
            for (k, v) in eobj {
                pobj.insert(k.clone(), v.clone());
            }
        }
        let _ = self.rpc("display.set", params).await?;
        Ok(())
    }

    fn actors(&self, pane: &PaneInfo) -> Vec<WorkerInfo> {
        self.available
            .iter()
            .filter(|p| {
                p.workspace_id == pane.workspace_id
                    && p.project_dir == pane.project_dir
                    && !p.is_virtual
            })
            .map(|p| WorkerInfo {
                id: p.id.clone(),
                tab_id: p.tab_id.clone(),
                tab_label: p.tab_label.clone(),
                label: p.label.clone(),
                agent: p.agent.clone(),
                state: p.agent_state.clone(),
                observed_at: Some(self.available_observed_at),
            })
            .collect()
    }

    fn pane_scopes(&self) -> Vec<PaneScope> {
        self.available
            .iter()
            .map(|p| PaneScope {
                id: p.id.clone(),
                tab_id: p.tab_id.clone(),
                project_dir: p.project_dir.clone(),
                is_virtual: p.is_virtual,
            })
            .collect()
    }

    async fn send_view(&mut self, pane_id: &str, html: String) -> Result<()> {
        let direct = json!({ "type": "studio-view", "html": html });
        if serde_json::to_string(&direct)?.len() <= 60_000 {
            return self.display_send(pane_id, "yukkuri-studio", direct).await;
        }
        let bytes = html.as_bytes();
        let token = Uuid::new_v4().to_string();
        self.display_send(
            pane_id,
            "yukkuri-studio",
            json!({ "type": "studio-view-start", "token": token, "bytes": bytes.len() }),
        )
        .await?;
        for chunk in bytes.chunks(32_768) {
            let encoded = base64::engine::general_purpose::STANDARD.encode(chunk);
            self.display_send(
                pane_id,
                "yukkuri-studio",
                json!({ "type": "studio-view-chunk", "token": token, "data": encoded }),
            )
            .await?;
        }
        self.display_send(
            pane_id,
            "yukkuri-studio",
            json!({ "type": "studio-view-end", "token": token }),
        )
        .await
    }

    async fn close_artifact(&mut self, pane_id: &str) {
        if let Some(current) = self.movies.remove(pane_id)
            && let Some(file_ref) = current.file_ref
        {
            let _ = self
                .client
                .artifact_close(&file_ref, CallOptions::default())
                .await;
        }
    }

    async fn render(&mut self, pane_id: &str) -> Result<()> {
        let Some(pane) = self.panes.get(pane_id).cloned() else {
            return Ok(());
        };
        if pane.project_dir.is_empty() || self.movies.contains_key(pane_id) {
            return Ok(());
        }
        let root = PathBuf::from(&pane.project_dir);
        let selected_id = self.selected.get(pane_id).cloned();
        let filters = self.searches.get(pane_id).cloned();
        let mut state = completion_state(&root, &load(&root)?)?;
        let playlists = playlist_view(&root)
            .unwrap_or_else(|e| json!({ "playlists": [], "contents": {}, "error": e.message }));
        state
            .as_object_mut()
            .unwrap()
            .insert("youtubePlaylists".to_owned(), playlists);

        hydrate_metadata(&root, &mut state, filters.as_ref(), selected_id.as_deref())?;
        if let Some(ref sid) = selected_id {
            let audit = load_audit(&root, project_of(&state, sid)?);
            let yt = youtube_view(&root, project_of(&state, sid)?);
            let hist_all = instruction_history(&root, sid)?;
            let hist_tail: Vec<Value> = hist_all
                .into_iter()
                .rev()
                .take(5)
                .collect::<Vec<_>>()
                .into_iter()
                .rev()
                .collect();
            let p = project_of_mut(&mut state, sid)?;
            let (has_html, hr_current) = match html_identity(&root, p) {
                Ok(ident) => (
                    true,
                    same_html(
                        p.get("htmlReview").and_then(|h| h.get("artifact")),
                        Some(&ident),
                    ),
                ),
                Err(_) => (false, false),
            };
            let pobj = p.as_object_mut().unwrap();
            pobj.insert("audit".to_owned(), audit);
            pobj.insert("youtube".to_owned(), yt);
            pobj.insert("instructionHistory".to_owned(), Value::Array(hist_tail));
            pobj.insert("hasHtml".to_owned(), Value::Bool(has_html));
            pobj.insert("htmlReviewCurrent".to_owned(), Value::Bool(hr_current));
        }

        let workers = self.actors(&pane);
        self.signatures.insert(
            pane_id.to_owned(),
            library_signature(&state, &workers, &self.agent_kinds, None),
        );

        let notice = self.notices.get(pane_id).map(String::as_str).unwrap_or("");
        let mut ctx = RenderContext {
            tab_id: Some(pane.tab_id.clone()),
            screen: self.screens.get(pane_id).cloned(),
            detail_tab: self.detail_sections.get(pane_id).cloned(),
            playlist_id: self.playlist_selections.get(pane_id).cloned(),
            youtube_page: self.comment_pages.get(pane_id).copied().unwrap_or(1),
            search_request_id: self.search_requests.get(pane_id).cloned(),
            fragment: false,
        };

        if self.script_enabled && self.ready.contains(pane_id) {
            ctx.fragment = true;
            let html = library_ui(
                &state,
                selected_id.as_deref(),
                notice,
                &workers,
                &self.agent_kinds,
                self.task_supported,
                filters.as_ref(),
                &ctx,
            );
            self.send_view(pane_id, html).await?;
        } else if !self.script_enabled || !self.mounted.contains(pane_id) {
            let html = library_ui(
                &state,
                selected_id.as_deref(),
                notice,
                &workers,
                &self.agent_kinds,
                self.task_supported,
                filters.as_ref(),
                &ctx,
            );
            self.set_display(
                pane_id,
                "yukkuri-studio",
                "Yukkuri Studio · 制作",
                html,
                json!({
                    "format": if self.script_enabled { "script-html" } else { "html" },
                    "dock": "right",
                    "size": 360
                }),
            )
            .await?;
            if self.script_enabled {
                self.mounted.insert(pane_id.to_owned());
            }
        }

        let band = band_ui(&state, selected_id.as_deref());
        self.set_display(
            pane_id,
            "yukkuri-progress",
            "動画制作の進捗",
            band,
            json!({ "kind": "band", "edge": "bottom" }),
        )
        .await?;
        Ok(())
    }

    async fn notify(&mut self, pane_id: &str, text: String) -> Result<()> {
        self.notices.insert(pane_id.to_owned(), text);
        self.render(pane_id).await
    }

    async fn reconcile(&mut self, list: Vec<PaneInfo>, fresh_list: bool) {
        if fresh_list {
            self.available_observed_at = yukkuri_studio::now_ms();
            self.available = list;
        }
        if self.task_supported
            && self
                .last_kinds_at
                .is_none_or(|t| t.elapsed() > Duration::from_secs(5))
            && let Some((pane_id, instance_id)) = self.available.iter().find_map(|p| {
                let inst = p.instance_id.as_deref().filter(|s| !s.is_empty())?;
                Some((p.id.as_str(), inst))
            })
        {
            if let Ok(res) = self
                .rpc(
                    "task.kinds",
                    json!({ "pane_id": pane_id, "instance_id": instance_id }),
                )
                .await
            {
                if let Some(arr) = res.get("kinds").and_then(Value::as_array) {
                    self.agent_kinds = arr
                        .iter()
                        .filter_map(|k| serde_json::from_value::<AgentKind>(k.clone()).ok())
                        .collect();
                }
                self.last_kinds_at = Some(Instant::now());
            }
        }

        let mut wanted: HashMap<String, PaneInfo> = HashMap::new();
        for pane in &self.available {
            if !pane.is_studio_main || pane.project_dir.is_empty() || wanted.len() >= 4 {
                continue;
            }
            let root = PathBuf::from(&pane.project_dir);
            match load(&root) {
                Ok(_) => {}
                Err(e) if e.is_enoent() => {
                    if init(&root, None).is_err() {
                        continue;
                    }
                }
                Err(_) => continue,
            }
            wanted.insert(pane.id.clone(), pane.clone());
        }

        let stale_ids: Vec<String> = self
            .panes
            .iter()
            .filter(|(id, old)| {
                wanted
                    .get(*id)
                    .is_none_or(|next| next.project_dir != old.project_dir)
            })
            .map(|(id, _)| id.clone())
            .collect();
        for id in stale_ids {
            let _ = self
                .rpc("display.close", json!({ "paneId": id, "all": true }))
                .await;
            self.panes.remove(&id);
            self.selected.remove(&id);
            self.searches.remove(&id);
            self.screens.remove(&id);
            self.mounted.remove(&id);
            self.ready.remove(&id);
            self.signatures.remove(&id);
            self.closed.remove(&id);
            self.close_artifact(&id).await;
        }

        for (id, pane) in wanted {
            let fresh = !self.panes.contains_key(&id);
            self.panes.insert(id.clone(), pane.clone());
            if fresh {
                let root = PathBuf::from(&pane.project_dir);
                let _ = update(&root, |s| {
                    if let Some(arr) = s.get_mut("projects").and_then(Value::as_array_mut) {
                        for p in arr {
                            let dead_job =
                                p.get("job")
                                    .filter(|j| {
                                        j.get("status").and_then(Value::as_str) == Some("working")
                                    })
                                    .is_some_and(|j| {
                                        !j.get("ownerPid").and_then(Value::as_i64).is_some_and(
                                            |pid| pid > 0 && yukkuri_studio::pid_alive(pid as i32),
                                        )
                                    });
                            if dead_job {
                                let kind = p
                                    .get("job")
                                    .and_then(|j| j.get("kind"))
                                    .and_then(Value::as_str)
                                    .unwrap_or("")
                                    .to_owned();
                                if let Some(jobj) = p.get_mut("job").and_then(Value::as_object_mut)
                                {
                                    jobj.insert(
                                        "status".to_owned(),
                                        Value::String("failed".to_owned()),
                                    );
                                    let prev_log =
                                        jobj.get("log").and_then(Value::as_str).unwrap_or("");
                                    jobj.insert(
                                        "log".to_owned(),
                                        Value::String(format!(
                                            "{prev_log}\n前の拡張が終了したため中断しました。"
                                        )),
                                    );
                                }
                                let stage = match kind.as_str() {
                                    "check" => Some("script"),
                                    "readings" => Some("readings"),
                                    "render" => Some("render"),
                                    "voice" => Some("voice"),
                                    "qa" => Some("qa"),
                                    _ => None,
                                };
                                if let Some(st) = stage {
                                    let _ = set_stage(
                                        p,
                                        st,
                                        "failed",
                                        "前の拡張が終了したため中断しました",
                                    );
                                }
                            }
                        }
                    }
                    Ok(())
                });
                if let Err(e) = self.render(&id).await {
                    eprintln!("{}", e.message);
                }
            }
        }

        // Reconcile production-progress views
        let mut active_views: HashMap<String, ViewBinding> = HashMap::new();
        for pane in self.available.clone() {
            for v in pane.views {
                if v.extension_key != self.extension_key
                    || v.view_id != "production-progress"
                    || pane.project_dir.is_empty()
                {
                    continue;
                }
                let root = PathBuf::from(&pane.project_dir);
                active_views.insert(v.id.clone(), v.clone());
                let state_res = match load(&root) {
                    Ok(s) => Ok(s),
                    Err(e) if e.is_enoent() => init(&root, None).and_then(|_| load(&root)),
                    Err(e) => Err(e),
                };
                if let Ok(state) = state_res {
                    let sig = json!([pane.project_dir, state]).to_string();
                    if self.view_signatures.get(&v.id) != Some(&sig) {
                        let is_band = v.placement.starts_with("band-");
                        let extra = if is_band {
                            json!({ "kind": "band", "edge": &v.placement[5..] })
                        } else {
                            json!({ "kind": "panel", "dock": v.placement, "size": 360, "collapsed": false })
                        };
                        if self
                            .set_display(
                                &v.pane_id,
                                &v.display,
                                "動画制作の進捗",
                                band_ui(&state, None),
                                extra,
                            )
                            .await
                            .is_ok()
                        {
                            self.view_signatures.insert(v.id.clone(), sig);
                        }
                    }
                }
            }
        }

        let old_views: Vec<(String, ViewBinding)> = self
            .view_instances
            .iter()
            .filter(|(id, _)| !active_views.contains_key(*id))
            .map(|(k, v)| (k.clone(), v.clone()))
            .collect();
        for (id, v) in old_views {
            let _ = self
                .rpc(
                    "display.close",
                    json!({ "paneId": v.pane_id, "name": v.display }),
                )
                .await;
            self.view_signatures.remove(&id);
        }
        self.view_instances = active_views;
    }

    async fn open_artifact(
        &mut self,
        pane_id: &str,
        value: &str,
        approved: Option<&str>,
        evidence: bool,
    ) -> Result<()> {
        if !self.script_enabled {
            return Err(StudioError::new(
                "成果物のポップアップには設定「スクリプトが動く表示」を有効にしてください",
            ));
        }
        let pane = self
            .panes
            .get(pane_id)
            .cloned()
            .ok_or_else(|| StudioError::new("ペインが見つかりません"))?;
        let root = PathBuf::from(&pane.project_dir);
        let (id, kind) = value
            .split_once(':')
            .ok_or_else(|| StudioError::new("成果物の指定が不正です"))?;

        self.close_artifact(pane_id).await;
        let token = Uuid::new_v4().to_string();
        self.movies.insert(
            pane_id.to_owned(),
            ActivePreview {
                token: token.clone(),
                file_ref: None,
                pending: None,
            },
        );
        self.display_send(
            pane_id,
            "yukkuri-studio",
            json!({ "stream": token, "type": "start", "title": "成果物を確認", "bytes": 0 }),
        )
        .await?;

        let open_res: Result<()> = async {
            let state = load(&root)?;
            let p = project_of(&state, id)?;
            let proof = if evidence {
                Some(audit_evidence(&root, p, kind)?)
            } else {
                None
            };
            let path = match &proof {
                Some(pr) => pr.path.clone(),
                None => artifact_path(&root, id, kind, Some(p))?,
            };
            let stat = fs::symlink_metadata(&path)?;
            let label = match &proof {
                Some(pr) => pr.label.clone(),
                None => artifact_name(p, kind)?,
            };
            let title = format!(
                "{} · {label}",
                p.get("title").and_then(Value::as_str).unwrap_or("")
            );
            use std::os::unix::fs::MetadataExt;
            let fingerprint = json!([
                path.to_string_lossy().as_ref(),
                stat.len(),
                yukkuri_studio::stat_mtime_ms(&stat),
                stat.ino()
            ])
            .to_string();
            let limit = state
                .get("previewLimitMiB")
                .and_then(Value::as_u64)
                .unwrap_or(64);
            if limit > 0
                && stat.len() > limit * 1024 * 1024
                && approved != Some(fingerprint.as_str())
            {
                if let Some(prev) = self.movies.get_mut(pane_id) {
                    prev.pending = Some(PendingPreview {
                        value: value.to_owned(),
                        fingerprint,
                        evidence,
                    });
                }
                self.display_send(
                    pane_id,
                    "yukkuri-studio",
                    json!({
                        "stream": token,
                        "type": "size-confirm",
                        "title": title,
                        "bytes": stat.len(),
                        "limitMiB": limit
                    }),
                )
                .await?;
                return Ok(());
            }
            if !self.http_artifacts {
                return Err(StudioError::new(
                    "成果物の直接表示には操舵室サーバの更新が必要です",
                ));
            }
            self.display_send(
                pane_id,
                "yukkuri-studio",
                json!({ "stream": token, "type": "phase", "message": "成果物を開いています…" }),
            )
            .await?;

            let art_kind = proof.as_ref().map(|pr| pr.kind).unwrap_or(match kind {
                "movie" => "html",
                "thumbnail" => "image",
                _ => "text",
            });
            let base = fs::canonicalize(&root)?;
            let rel = yukkuri_studio::relative_path(&base, &fs::canonicalize(&path)?);
            let rel_str = rel.to_string_lossy().replace('\\', "/");
            let instance_id = pane
                .instance_id
                .as_deref()
                .ok_or_else(|| StudioError::new("アプリインスタンスを確認できません"))?;
            let meta = fs::metadata(&path)?;
            let file_stamp = stamp(&meta)
                .map_err(|_| StudioError::new("成果物のファイル情報を取得できません"))?;
            let open_req = Open::from_value(json!({
                "pane_id": pane_id,
                "instance_id": instance_id,
                "path": rel_str,
                "kind": art_kind,
                "stamp": file_stamp,
            }))
            .map_err(|_| StudioError::new("成果物の要求形式が不正です"))?;

            let reference = self
                .client
                .artifact_open(&open_req, CallOptions::default())
                .await
                .map_err(|e| {
                    e.service()
                        .map(|s| StudioError::new(s.message()))
                        .unwrap_or_else(|| StudioError::new("成果物を開けません"))
                })?;

            if self.movies.get(pane_id).is_none_or(|m| m.token != token) {
                let _ = self
                    .client
                    .artifact_close(&reference, CallOptions::default())
                    .await;
                return Ok(());
            }
            let art_url_path = reference.path();
            if let Some(prev) = self.movies.get_mut(pane_id) {
                prev.file_ref = Some(reference);
            }
            self.display_send(
                pane_id,
                "yukkuri-studio",
                json!({ "stream": token, "type": "url", "title": title, "path": art_url_path }),
            )
            .await?;
            Ok(())
        }
        .await;

        if let Err(e) = open_res {
            let msg = if e.is_enoent() {
                "この成果物はまだ作成されていません。".to_owned()
            } else {
                e.message
            };
            let _ = self
                .display_send(
                    pane_id,
                    "yukkuri-studio",
                    json!({ "stream": token, "type": "error", "message": msg }),
                )
                .await;
        }
        Ok(())
    }

    async fn run_job(&mut self, pane_id: &str, value: &str) -> Result<()> {
        let (id, kind) = value
            .split_once(':')
            .ok_or_else(|| StudioError::new("知らないジョブです"))?;
        if !matches!(kind, "check" | "readings" | "render" | "voice" | "qa") {
            return Err(StudioError::new("知らないジョブです"));
        }
        let pane = self
            .panes
            .get(pane_id)
            .cloned()
            .ok_or_else(|| StudioError::new("ペインが見つかりません"))?;
        let root = PathBuf::from(&pane.project_dir);
        let state = load(&root)?;
        let location = project_of(&state, id)?.clone();
        assert_dialogue_job(&location)?;
        let soda = SodactlRunner::new(&root)?;
        assert_operation_available(&root, id, &soda)?;

        let loc_key = json!([location.get("workDir"), location.get("artifactPrefix")]).to_string();
        let work = project_dir(&root, id, Some(&location))?;
        let any_working = self.jobs.lock().unwrap().contains_key(&root)
            || state
                .get("projects")
                .and_then(Value::as_array)
                .is_some_and(|arr| {
                    arr.iter().any(|p| {
                        p.get("job")
                            .and_then(|j| j.get("status"))
                            .and_then(Value::as_str)
                            == Some("working")
                    })
                });
        if any_working {
            return Err(StudioError::new("この制作室には実行中のジョブがあります"));
        }
        let skill_dir_str = state
            .get("skillDir")
            .and_then(Value::as_str)
            .filter(|s| !s.is_empty())
            .ok_or_else(|| {
                StudioError::new("設定で yukkuri-kaisetsu のフォルダを指定してください")
            })?;
        let skill_dir = fs::canonicalize(skill_dir_str)?;
        let script = artifact_path(&root, id, "script", Some(&location))?;
        let script_file = match kind {
            "check" => skill_dir.join("script_check.py"),
            "qa" => skill_dir
                .parent()
                .unwrap_or(&skill_dir)
                .join("yukkuri-qa")
                .join("qa.py"),
            _ => skill_dir.join("kaisetsu.py"),
        };
        let _ = fs::canonicalize(&script_file)?;

        let mut args: Vec<String> = vec![
            script_file.to_string_lossy().into_owned(),
            script.to_string_lossy().into_owned(),
        ];
        if kind == "readings" {
            args.push("--readings".to_owned());
        } else if kind == "voice" {
            args.push("--voicevox".to_owned());
        }
        if matches!(kind, "readings" | "render" | "voice") {
            args.push("--voicevox-url".to_owned());
            args.push("soda-cli".to_owned());
        }
        let stage = match kind {
            "check" => "script",
            "readings" => "readings",
            "render" => "render",
            "voice" => "voice",
            "qa" => "qa",
            _ => unreachable!(),
        };
        let token = Uuid::new_v4().to_string();

        update(&root, |s| {
            if s.get("projects")
                .and_then(Value::as_array)
                .is_some_and(|arr| {
                    arr.iter().any(|p| {
                        p.get("job")
                            .and_then(|j| j.get("status"))
                            .and_then(Value::as_str)
                            == Some("working")
                    })
                })
            {
                return Err(StudioError::new("実行中のジョブがあります"));
            }
            let p = project_of_mut(s, id)?;
            if p.get("lastInstruction") != location.get("lastInstruction") {
                return Err(StudioError::new(
                    "指示の状態が変わりました。再確認してください",
                ));
            }
            if matches!(
                p.get("lastInstruction")
                    .and_then(|l| l.get("status"))
                    .and_then(Value::as_str),
                Some("sending" | "resuming")
            ) {
                return Err(StudioError::new("指示を送信中です"));
            }
            if json!([p.get("workDir"), p.get("artifactPrefix")]).to_string() != loc_key {
                return Err(StudioError::new(
                    "制作フォルダが変更されました。ジョブを再実行してください",
                ));
            }
            p.as_object_mut().unwrap().insert(
                "job".to_owned(),
                json!({
                    "token": token,
                    "kind": kind,
                    "ownerPid": std::process::id(),
                    "status": "working",
                    "log": "",
                    "startedAt": yukkuri_studio::now_iso(),
                }),
            );
            set_stage(p, stage, "working", "")?;
            Ok(())
        })?;

        let mut child = TokioCommand::new("python3")
            .args(&args)
            .current_dir(&work)
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped())
            .spawn()?;

        let pid = child.id();
        let log_buf = Arc::new(Mutex::new(String::new()));
        let cancelled = Arc::new(std::sync::atomic::AtomicBool::new(false));
        self.jobs.lock().unwrap().insert(
            root.clone(),
            ActiveJob {
                id: id.to_owned(),
                token: token.clone(),
                log: log_buf.clone(),
                cancelled: cancelled.clone(),
                pid,
            },
        );

        let jobs_map = self.jobs.clone();
        let id_owned = id.to_owned();
        let stage_owned = stage.to_owned();
        let stdout = child.stdout.take();
        let stderr = child.stderr.take();
        let log_out = log_buf.clone();
        let log_err = log_buf.clone();

        tokio::spawn(async move {
            let append = |buf: &Arc<Mutex<String>>, data: &[u8]| {
                let mut g = buf.lock().unwrap();
                g.push_str(&String::from_utf8_lossy(data));
                if g.len() > 12_000 {
                    let mut start = g.len() - 12_000;
                    while !g.is_char_boundary(start) && start < g.len() {
                        start += 1;
                    }
                    g.drain(..start);
                }
            };
            let t1 = tokio::spawn(async move {
                if let Some(mut s) = stdout {
                    let mut tmp = [0u8; 4096];
                    while let Ok(n) = s.read(&mut tmp).await {
                        if n == 0 {
                            break;
                        }
                        append(&log_out, &tmp[..n]);
                    }
                }
            });
            let t2 = tokio::spawn(async move {
                if let Some(mut s) = stderr {
                    let mut tmp = [0u8; 4096];
                    while let Ok(n) = s.read(&mut tmp).await {
                        if n == 0 {
                            break;
                        }
                        append(&log_err, &tmp[..n]);
                    }
                }
            });
            let wait_res = child.wait().await;
            let _ = tokio::join!(t1, t2);
            let final_log = log_buf.lock().unwrap().clone();
            let is_cancelled = cancelled.load(std::sync::atomic::Ordering::Acquire);
            let status = if is_cancelled {
                "cancelled"
            } else if wait_res.as_ref().is_ok_and(|s| s.success()) {
                "review"
            } else {
                "failed"
            };
            let err_log = wait_res.err().map(|e| e.to_string()).unwrap_or(final_log);
            let _ = update(&root, |s| {
                let p = project_of_mut(s, &id_owned)?;
                if p.get("job")
                    .and_then(|j| j.get("token"))
                    .and_then(Value::as_str)
                    != Some(token.as_str())
                {
                    return Ok(());
                }
                if let Some(jobj) = p.get_mut("job").and_then(Value::as_object_mut) {
                    jobj.insert("status".to_owned(), Value::String(status.to_owned()));
                    jobj.insert("log".to_owned(), Value::String(err_log));
                    jobj.insert(
                        "finishedAt".to_owned(),
                        Value::String(yukkuri_studio::now_iso()),
                    );
                }
                let (st, note) = if status == "review" {
                    ("review", "生成結果を確認してください")
                } else {
                    ("failed", "ジョブログを確認してください")
                };
                set_stage(p, &stage_owned, st, note)?;
                Ok(())
            });
            jobs_map.lock().unwrap().remove(&root);
        });

        Ok(())
    }

    async fn send_change(&mut self, pane_id: &str, id: &str, change: &str) -> Result<()> {
        let pane = self
            .panes
            .get(pane_id)
            .cloned()
            .ok_or_else(|| StudioError::new("ペインが見つかりません"))?;
        let root = PathBuf::from(&pane.project_dir);
        let project = project_of(&load(&root)?, id)?.clone();
        let source = PaneScope {
            id: pane.id.clone(),
            tab_id: pane.tab_id.clone(),
            project_dir: pane.project_dir.clone(),
            is_virtual: pane.is_virtual,
        };
        let scopes = self.pane_scopes();
        let result = send_notification(&root, &project, Some(&source), &scopes, change);
        update(&root, |state| {
            project_of_mut(state, id)?
                .as_object_mut()
                .unwrap()
                .insert("notification".to_owned(), result.clone());
            Ok(())
        })?;
        let msg = match result.get("status").and_then(Value::as_str) {
            Some("sent") => "保存し、担当エージェントへ通知しました。",
            Some("unassigned") => {
                "保存しました。稼働中の担当へは通知していません。作業を依頼する場合は「担当・指示」から送信してください。"
            }
            _ => "保存しましたが、通知できませんでした。作業画面で受信状況を確認してください。",
        };
        self.notices.insert(pane_id.to_owned(), msg.to_owned());
        Ok(())
    }

    async fn handle_action(&mut self, msg: &Value) -> Result<()> {
        let pane_id = msg.get("paneId").and_then(Value::as_str).unwrap_or("");
        let Some(pane) = self.panes.get(pane_id).cloned() else {
            return Ok(());
        };
        let name = msg.get("name").and_then(Value::as_str).unwrap_or("");
        if name != "yukkuri-studio" {
            return Ok(());
        }
        let action = msg.get("action").and_then(Value::as_str).unwrap_or("");
        let data = msg.get("data").cloned().unwrap_or_else(|| json!({}));
        let value = data.get("value").and_then(Value::as_str).unwrap_or("");
        let root = PathBuf::from(&pane.project_dir);

        if data.get("__studioRequestId").is_some() || is_quiet_action(action) {
            self.notices.remove(pane_id);
        }

        let yt_api = PythonYoutubeBridge;

        match action {
            "view-ready" => {
                if !self.script_enabled {
                    return Ok(());
                }
                self.ready.insert(pane_id.to_owned());
            }
            "navigate" => {
                if !matches!(
                    value,
                    "request"
                        | "free"
                        | "list"
                        | "supervisor"
                        | "sessions"
                        | "settings"
                        | "playlists"
                ) {
                    return Ok(());
                }
                self.screens.insert(pane_id.to_owned(), value.to_owned());
                self.selected.remove(pane_id);
                self.close_artifact(pane_id).await;
            }
            "search" => {
                let req_id: String = data
                    .get("__studioSearchId")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .chars()
                    .take(100)
                    .collect();
                self.search_requests.insert(pane_id.to_owned(), req_id);
                let mut merged = data.clone();
                if let Some(obj) = merged.as_object_mut() {
                    obj.insert("page".to_owned(), json!(1));
                }
                let opts = search_options(Some(&merged));
                self.searches
                    .insert(pane_id.to_owned(), serde_json::to_value(opts)?);
            }
            "refresh-completion" | "refresh-files" => {
                invalidate_completion(&root);
                self.notices.insert(
                    pane_id.to_owned(),
                    "HTML・動画・投稿レシートのファイル状態を再確認しました。".to_owned(),
                );
            }
            "search-reset" => {
                let req_id: String = data
                    .get("__studioSearchId")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .chars()
                    .take(100)
                    .collect();
                self.search_requests.insert(pane_id.to_owned(), req_id);
                self.searches.remove(pane_id);
            }
            "search-page" => {
                let req_id: String = data
                    .get("__studioSearchId")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .chars()
                    .take(100)
                    .collect();
                self.search_requests.insert(pane_id.to_owned(), req_id);
                let mut prev = self
                    .searches
                    .get(pane_id)
                    .cloned()
                    .unwrap_or_else(|| json!({}));
                if let Some(obj) = prev.as_object_mut() {
                    obj.insert("page".to_owned(), Value::String(value.to_owned()));
                }
                let opts = search_options(Some(&prev));
                self.searches
                    .insert(pane_id.to_owned(), serde_json::to_value(opts)?);
            }
            "import" => {
                let result = import_productions(&root)?;
                self.selected.remove(pane_id);
                let added = result.get("added").and_then(Value::as_u64).unwrap_or(0);
                let existing = result.get("existing").and_then(Value::as_u64).unwrap_or(0);
                let skipped = result
                    .get("skipped")
                    .and_then(Value::as_array)
                    .map_or(0, Vec::len);
                self.notices.insert(
                    pane_id.to_owned(),
                    format!(
                        "{added}件を追加しました。登録済み{existing}件、見送り{skipped}件。既存の工程は保持し、追加分の工程は未確認です。"
                    ),
                );
            }
            "select" => {
                if !value.is_empty() {
                    project_of(&load(&root)?, value)?;
                    self.selected.insert(pane_id.to_owned(), value.to_owned());
                } else {
                    self.selected.remove(pane_id);
                }
                self.screens.insert(pane_id.to_owned(), "list".to_owned());
            }
            "free-request" => {
                if !self.task_supported {
                    return Err(StudioError::new(
                        "自動依頼には agent-start の許可が必要です",
                    ));
                }
                let kind = data.get("kind").and_then(Value::as_str).unwrap_or("");
                if !self
                    .agent_kinds
                    .iter()
                    .any(|k| k.kind == kind && k.available)
                {
                    return Err(StudioError::new("起動できるエージェントを選んでください"));
                }
                let del = json!({
                    "videoType": data.get("videoType").and_then(Value::as_str).unwrap_or("normal"),
                    "publishMode": data.get("publishMode").and_then(Value::as_str).unwrap_or("none"),
                    "publishAt": data.get("publishAt"),
                });
                submit_request(
                    &root,
                    data.get("text").and_then(Value::as_str).unwrap_or(""),
                    kind,
                    Some(&del),
                )?;
                self.notices.insert(
                    pane_id.to_owned(),
                    "自由依頼を保存しました。監督が企画を整理し、動画ごとに登録して作業を開始します。"
                        .to_owned(),
                );
            }
            "start-supervisor" => {
                if !self.task_supported {
                    return Err(StudioError::new(
                        "監督の起動には agent-start の許可が必要です",
                    ));
                }
                let kind = data
                    .get("supervisorKind")
                    .and_then(Value::as_str)
                    .unwrap_or("");
                if !self
                    .agent_kinds
                    .iter()
                    .any(|k| k.kind == kind && k.available)
                {
                    return Err(StudioError::new(
                        "起動できる監督エージェントを選んでください",
                    ));
                }
                let soda = SodactlRunner::new(&root)?;
                start_supervisor(&root, &pane.workspace_id, &pane.tab_id, kind, &soda)?;
                self.notices.insert(
                    pane_id.to_owned(),
                    "作業画面で監督エージェントを起動し、監督役に設定しました。".to_owned(),
                );
            }
            "session-resume" => {
                if !self.task_supported {
                    return Err(StudioError::new("再開には agent-start の許可が必要です"));
                }
                let soda = SodactlRunner::new(&root)?;
                resume_session(&root, &pane.workspace_id, &pane.tab_id, value, &soda, None)?;
                self.notices.insert(
                    pane_id.to_owned(),
                    "セッションの起動・再開を処理しました。".to_owned(),
                );
            }
            "session-end" => {
                if !self.task_supported {
                    return Err(StudioError::new(
                        "セッション操作には agent-start の許可が必要です",
                    ));
                }
                let soda = SodactlRunner::new(&root)?;
                end_session(&root, &pane.workspace_id, value, &soda)?;
                self.notices.insert(
                    pane_id.to_owned(),
                    "セッションを終了しました。記録済みの会話IDは保持しています。".to_owned(),
                );
            }
            "preview-close" => {
                self.close_artifact(pane_id).await;
            }
            "bind-supervisor" => {
                let soda = SodactlRunner::new(&root)?;
                let sup_pane = data
                    .get("supervisorPane")
                    .and_then(Value::as_str)
                    .unwrap_or("");
                bind_supervisor(&root, &pane.workspace_id, sup_pane, &soda)?;
                let snap = sodactl_snapshot(&soda)?;
                capture_sessions(&root, &snap, &pane.workspace_id)?;
            }
            "retry-request" => {
                retry_request(&root, value)?;
            }
            "confirm-worker" => {
                let soda = SodactlRunner::new(&root)?;
                confirm_worker(&root, &pane.workspace_id, value, &soda)?;
            }
            "create" => {
                let kind = data.get("kind").and_then(Value::as_str).unwrap_or("");
                if !kind.is_empty()
                    && (!self.task_supported
                        || !matches!(kind, "codex" | "claude")
                        || !self
                            .agent_kinds
                            .iter()
                            .any(|k| k.kind == kind && k.available))
                {
                    return Err(StudioError::new(
                        "起動できる担当エージェントを選んでください",
                    ));
                }
                let res = submit_normal_request(&root, &pane.workspace_id, &data, None, None)?;
                let pid = res
                    .project
                    .get("id")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_owned();
                self.selected.insert(pane_id.to_owned(), pid);
                let assign_status = res
                    .project
                    .get("assignment")
                    .and_then(|a| a.get("status"))
                    .and_then(Value::as_str);
                let msg = if !res.start_error.is_empty() {
                    format!(
                        "制作は登録済みですが、起動できませんでした。{}",
                        res.start_error
                    )
                } else if !kind.is_empty() {
                    match assign_status {
                        Some("submitted") => "担当を起動し、制作指示を送信しました。".to_owned(),
                        Some("attention") => {
                            "制作は登録済みです。担当の起動・受信状態を確認してください。"
                                .to_owned()
                        }
                        _ => "制作は登録済みで起動待ちです。並列数・空きメモリと監督の状態を確認してください。".to_owned(),
                    }
                } else {
                    "制作を登録しました。担当は制作詳細から設定できます。".to_owned()
                };
                self.notices.insert(pane_id.to_owned(), msg);
            }
            "stage" => {
                let pid = data.get("project").and_then(Value::as_str).unwrap_or("");
                let stage = data
                    .get(&format!("stage-kind-{pid}"))
                    .or_else(|| data.get("stage"))
                    .and_then(Value::as_str)
                    .unwrap_or("");
                let status = data
                    .get(&format!("stage-status-{pid}"))
                    .or_else(|| data.get("status"))
                    .and_then(Value::as_str)
                    .unwrap_or("");
                let note = data
                    .get(&format!("stage-note-{pid}"))
                    .or_else(|| data.get("note"))
                    .and_then(Value::as_str)
                    .unwrap_or("");
                update(&root, |s| {
                    set_stage(project_of_mut(s, pid)?, stage, status, note)
                })?;
                let change = json!({ "stage": stage, "status": status, "note": note }).to_string();
                self.send_change(pane_id, pid, &change).await?;
            }
            "folder" => {
                let pid = data.get("project").and_then(Value::as_str).unwrap_or("");
                let wdir = data.get("workDir").and_then(Value::as_str).unwrap_or("");
                let prefix = data
                    .get("artifactPrefix")
                    .and_then(Value::as_str)
                    .filter(|s| !s.is_empty())
                    .unwrap_or("video");
                update(&root, |s| {
                    set_project_folder(&root, project_of_mut(s, pid)?, wdir, prefix)
                })?;
                write_task(&root, pid)?;
                self.send_change(
                    pane_id,
                    pid,
                    "制作フォルダと成果物の名前を変更しました。task.mdの保存先を読み直してください。",
                )
                .await?;
            }
            "delivery" => {
                let settings = delivery_options(Some(&data), None)?;
                let pid = data.get("project").and_then(Value::as_str).unwrap_or("");
                let routing = read_playlist_routing(&root)?;
                update(&root, |state| {
                    let p = project_of_mut(state, pid)?;
                    if p.get("job")
                        .and_then(|j| j.get("status"))
                        .and_then(Value::as_str)
                        == Some("working")
                        || matches!(
                            p.get("assignment")
                                .and_then(|a| a.get("status"))
                                .and_then(Value::as_str),
                            Some("starting" | "submitted")
                        )
                    {
                        return Err(StudioError::new(
                            "担当の作業が終わってから投稿設定を変更してください",
                        ));
                    }
                    let pobj = p.as_object_mut().unwrap();
                    pobj.insert(
                        "videoType".to_owned(),
                        Value::String(settings.video_type.clone()),
                    );
                    pobj.insert(
                        "publication".to_owned(),
                        serde_json::to_value(&settings.publication)?,
                    );
                    pobj.insert("deliveryExplicit".to_owned(), Value::Bool(true));
                    pobj.insert(
                        "updatedAt".to_owned(),
                        Value::String(yukkuri_studio::now_iso()),
                    );
                    apply_playlist_routing(p, routing.as_ref());
                    let dir = metadata_dir(&root, pid)?;
                    let order = json!({
                        "title": p.get("title"),
                        "theme": p.get("theme"),
                        "videoType": settings.video_type,
                        "publication": settings.publication,
                    });
                    write_atomic(
                        &dir.join("order.json"),
                        format!("{}\n", serde_json::to_string_pretty(&order)?).as_bytes(),
                    )?;
                    Ok(())
                })?;
                write_task(&root, pid)?;
                self.notices.insert(
                    pane_id.to_owned(),
                    "動画種別と完成後の投稿設定を保存しました。".to_owned(),
                );
            }
            "concurrency" => {
                let limit = concurrency_limit(data.get("maxConcurrentVideos"))?;
                update(&root, |s| {
                    s.as_object_mut()
                        .unwrap()
                        .insert("maxConcurrentVideos".to_owned(), json!(limit));
                    Ok(())
                })?;
            }
            "settings" => {
                let dir =
                    fs::canonicalize(data.get("skillDir").and_then(Value::as_str).unwrap_or(""))?;
                update(&root, |s| {
                    s.as_object_mut().unwrap().insert(
                        "skillDir".to_owned(),
                        Value::String(dir.to_string_lossy().into_owned()),
                    );
                    Ok(())
                })?;
            }
            "detail-section" => {
                if !matches!(
                    value,
                    "progress" | "agent" | "review" | "publish" | "manage" | "youtube"
                ) {
                    return Err(StudioError::new("制作詳細の表示先が不正です"));
                }
                self.detail_sections
                    .insert(pane_id.to_owned(), value.to_owned());
            }
            "html-review" => {
                let pid = data.get("project").and_then(Value::as_str).unwrap_or("");
                let status = data.get("status").and_then(Value::as_str).unwrap_or("");
                let note = data.get("note").and_then(Value::as_str).unwrap_or("");
                record_html_review(&root, pid, status, note)?;
                let msg = match status {
                    "approved" => {
                        "HTMLレビューOKを保存しました。「録画・投稿」で「動画作成のみ」を選んでください。"
                    }
                    "changes" => {
                        "修正点を保存しました。「担当・指示」から修正内容を送信してください。"
                    }
                    _ => "HTMLレビューを保存しました。成果物を確認して判定してください。",
                };
                self.notices.insert(pane_id.to_owned(), msg.to_owned());
            }
            "thumbnail-load" => {
                let pid = data.get("project").and_then(Value::as_str).unwrap_or("");
                let tid = data
                    .get("thumbnailId")
                    .and_then(Value::as_str)
                    .unwrap_or("");
                let load_res = async {
                    let state = completion_state(&root, &load(&root)?)?;
                    let p = project_of(&state, pid)?;
                    read_thumbnail(&root, p, tid).await
                }
                .await;
                match load_res {
                    Ok(r) => {
                        self.display_send(
                            pane_id,
                            "yukkuri-studio",
                            json!({
                                "type": "studio-thumbnail-start",
                                "id": r.id,
                                "bytes": r.data.len(),
                                "mime": r.mime
                            }),
                        )
                        .await?;
                        for chunk in r.data.chunks(32_768) {
                            let enc = base64::engine::general_purpose::STANDARD.encode(chunk);
                            self.display_send(
                                pane_id,
                                "yukkuri-studio",
                                json!({ "type": "studio-thumbnail-chunk", "id": r.id, "data": enc }),
                            )
                            .await?;
                        }
                        self.display_send(
                            pane_id,
                            "yukkuri-studio",
                            json!({ "type": "studio-thumbnail-end", "id": r.id }),
                        )
                        .await?;
                    }
                    Err(_) => {
                        let _ = self
                            .display_send(
                                pane_id,
                                "yukkuri-studio",
                                json!({ "type": "studio-thumbnail-error", "id": tid }),
                            )
                            .await;
                    }
                }
                return Ok(());
            }
            "youtube-list-refresh" => {
                let s = completion_state(&root, &load(&root)?)?;
                let projs = s
                    .get("projects")
                    .and_then(Value::as_array)
                    .map(Vec::as_slice)
                    .unwrap_or(&[]);
                let ids: Vec<String> = search_projects(projs, self.searches.get(pane_id))
                    .items
                    .iter()
                    .filter_map(|p| p.get("id").and_then(Value::as_str).map(ToOwned::to_owned))
                    .collect();
                let r = refresh_youtube_summaries(&root, &ids, &yt_api)?;
                let updated = r.get("updated").and_then(Value::as_u64).unwrap_or(0);
                self.notices.insert(
                    pane_id.to_owned(),
                    format!(
                        "{updated}件のYouTube集計・所属を取得しました。取得日時を確認してください。"
                    ),
                );
            }
            "playlist-memberships-save" => {
                let pid = data.get("project").and_then(Value::as_str).unwrap_or("");
                change_memberships(&root, pid, &data, &yt_api)?;
                self.notices.insert(
                    pane_id.to_owned(),
                    "所属プレイリストの変更結果を確認しました。".to_owned(),
                );
            }
            "youtube-comments-page" => {
                let page = value.parse::<usize>().unwrap_or(1).clamp(1, 50);
                self.comment_pages.insert(pane_id.to_owned(), page);
            }
            "youtube-refresh" => {
                let pid = data.get("project").and_then(Value::as_str).unwrap_or("");
                refresh_youtube(&root, pid, &data, &yt_api)?;
                self.notices.insert(
                    pane_id.to_owned(),
                    "視聴情報・コメントの取得結果を保存しました。取得範囲と日時を確認してください。"
                        .to_owned(),
                );
            }
            "youtube-draft-request" => {
                if !self.task_supported {
                    return Err(StudioError::new(
                        "返信案の作成依頼にはagent-start許可が必要です",
                    ));
                }
                let pid = data.get("project").and_then(Value::as_str).unwrap_or("");
                let soda = SodactlRunner::new(&root)?;
                let r = request_youtube_draft(&root, &pane.workspace_id, pid, &data, &soda)?;
                if !matches!(
                    r.get("status").and_then(Value::as_str),
                    Some("sent" | "delegated")
                ) {
                    return Err(StudioError::new(
                        "返信案の作成依頼の受信状況を確認してください",
                    ));
                }
                self.notices.insert(
                    pane_id.to_owned(),
                    "返信案の作成を依頼しました。返信の送信は許可していません。".to_owned(),
                );
            }
            "youtube-draft-generate" => {
                let pid = data.get("project").and_then(Value::as_str).unwrap_or("");
                save_youtube_draft(&root, pid, &data, true, "human")?;
                self.notices.insert(
                    pane_id.to_owned(),
                    "返信案の定型たたき台を作成しました。内容を編集して保存してください。送信はしていません。"
                        .to_owned(),
                );
            }
            "youtube-draft-save" => {
                let pid = data.get("project").and_then(Value::as_str).unwrap_or("");
                save_youtube_draft(&root, pid, &data, false, "human")?;
                self.notices.insert(
                    pane_id.to_owned(),
                    "返信案を保存しました。YouTubeへは送信していません。".to_owned(),
                );
            }
            "youtube-reply" => {
                let pid = data.get("project").and_then(Value::as_str).unwrap_or("");
                let r = send_youtube_reply(&root, pid, &data, &yt_api)?;
                let rid = r.get("replyId").and_then(Value::as_str).unwrap_or("");
                self.notices.insert(
                    pane_id.to_owned(),
                    format!("YouTubeへの返信を確認しました。返信ID: {rid}"),
                );
            }
            "youtube-replies" => {
                let pid = data.get("project").and_then(Value::as_str).unwrap_or("");
                load_youtube_replies(&root, pid, &data, &yt_api)?;
                self.notices.insert(
                    pane_id.to_owned(),
                    "返信を取得し、送信結果の記録と照合しました。未確認の記録は再送しません。"
                        .to_owned(),
                );
            }
            "playlists-refresh" => {
                refresh_playlists(&root, &yt_api)?;
                self.notices.insert(
                    pane_id.to_owned(),
                    "自分のプレイリスト一覧を取得しました。".to_owned(),
                );
            }
            "playlist-items" => {
                fetch_playlist_items(&root, &data, &yt_api)?;
                if let Some(plid) = data.get("playlistId").and_then(Value::as_str) {
                    self.playlist_selections
                        .insert(pane_id.to_owned(), plid.to_owned());
                }
                self.notices.insert(
                    pane_id.to_owned(),
                    "プレイリスト内の動画一覧を取得しました。".to_owned(),
                );
            }
            "playlist-memberships" => {
                let pid = data.get("project").and_then(Value::as_str).unwrap_or("");
                refresh_memberships(&root, pid, &data, &yt_api)?;
                self.notices.insert(
                    pane_id.to_owned(),
                    "プレイリストへの登録先を取得・再確認しました。".to_owned(),
                );
            }
            "playlist-add" => {
                let pid = data.get("project").and_then(Value::as_str).unwrap_or("");
                let r = add_to_playlist(&root, pid, &data, &yt_api)?;
                let msg = if r.get("alreadyPresent").and_then(Value::as_bool) == Some(true) {
                    "すでに登録済みです。重複追加はしていません。"
                } else {
                    "指定プレイリストへの追加を確認しました。"
                };
                self.notices.insert(pane_id.to_owned(), msg.to_owned());
            }
            "playlist-targets" => {
                let pid = data.get("project").and_then(Value::as_str).unwrap_or("");
                save_playlist_targets(&root, pid, &data)?;
                self.notices.insert(
                    pane_id.to_owned(),
                    "投稿後の追加先設定を保存しました。投稿・登録はまだ実行していません。"
                        .to_owned(),
                );
            }
            "confirm-instruction" => {
                let pid = data.get("project").and_then(Value::as_str).unwrap_or("");
                let iid = data
                    .get("instructionId")
                    .and_then(Value::as_str)
                    .unwrap_or("");
                let confirmed = data.get("confirmed").and_then(Value::as_str).unwrap_or("");
                let soda = SodactlRunner::new(&root)?;
                confirm_instruction_finished(&root, pid, iid, confirmed, &soda)?;
                self.notices.insert(
                    pane_id.to_owned(),
                    "前の指示の終了・受信確認を記録しました。指示の取消・再送はしていません。"
                        .to_owned(),
                );
            }
            "manual-delivery" => {
                if !self.task_supported {
                    return Err(StudioError::new("指示の送信にはagent-start許可が必要です"));
                }
                let pid = data.get("project").and_then(Value::as_str).unwrap_or("");
                let op = data.get("operation").and_then(Value::as_str).unwrap_or("");
                let req_id = data.get("requestId").and_then(Value::as_str).unwrap_or("");
                let soda = SodactlRunner::new(&root)?;
                let result = request_manual_delivery(
                    &root,
                    &pane.workspace_id,
                    pid,
                    op,
                    &data,
                    req_id,
                    PostInstructionOptions::new(&soda),
                )?;
                let st = result.get("status").and_then(Value::as_str).unwrap_or("");
                if !matches!(st, "sent" | "delegated") {
                    return Err(StudioError::new(
                        result
                            .get("error")
                            .and_then(Value::as_str)
                            .unwrap_or("受信状態を確認してください"),
                    ));
                }
                self.notices.insert(
                    pane_id.to_owned(),
                    if st == "delegated" {
                        "監督へ録画・投稿指示を依頼しました"
                    } else {
                        "担当へ録画・投稿指示を送信しました"
                    }
                    .to_owned(),
                );
            }
            "review" => {
                let pid = data.get("project").and_then(Value::as_str).unwrap_or("");
                let status = data
                    .get(&format!("review-status-{pid}"))
                    .or_else(|| data.get("status"))
                    .and_then(Value::as_str)
                    .unwrap_or("");
                let note = data
                    .get(&format!("review-note-{pid}"))
                    .or_else(|| data.get("note"))
                    .and_then(Value::as_str)
                    .unwrap_or("");
                update(&root, |s| set_review(project_of_mut(s, pid)?, status, note))?;
                let change = json!({ "review": status, "note": note }).to_string();
                self.send_change(pane_id, pid, &change).await?;
            }
            "retry-notification" => {
                let p = project_of(&load(&root)?, value)?.clone();
                if p.get("notification")
                    .and_then(|n| n.get("status"))
                    .and_then(Value::as_str)
                    != Some("failed")
                {
                    return Err(StudioError::new("再通知する更新がありません"));
                }
                let change = p
                    .get("notification")
                    .and_then(|n| n.get("change"))
                    .and_then(Value::as_str)
                    .unwrap_or("");
                self.send_change(pane_id, value, change).await?;
            }
            "register-session" => {
                let pid = data.get("project").and_then(Value::as_str).unwrap_or("");
                let sid = data.get("sessionId").and_then(Value::as_str).unwrap_or("");
                register_session(&root, pid, sid)?;
            }
            "instruction" => {
                if !self.task_supported {
                    return Err(StudioError::new(
                        "担当への指示には対応サーバとagent-start許可が必要です",
                    ));
                }
                let pid = data.get("project").and_then(Value::as_str).unwrap_or("");
                let text = data.get("text").and_then(Value::as_str).unwrap_or("");
                let req_id = data.get("requestId").and_then(Value::as_str).unwrap_or("");
                let soda = SodactlRunner::new(&root)?;
                let receipt = post_instruction(
                    &root,
                    pane.workspace_id.clone(),
                    pid,
                    text,
                    req_id,
                    PostInstructionOptions::new(&soda),
                )?;
                let st = receipt.get("status").and_then(Value::as_str).unwrap_or("");
                if !matches!(st, "sent" | "delegated") {
                    return Err(StudioError::new(
                        receipt
                            .get("error")
                            .and_then(Value::as_str)
                            .unwrap_or("送信状態を確認してください"),
                    ));
                }
                self.notices.insert(
                    pane_id.to_owned(),
                    if st == "delegated" {
                        "監督へ別エージェントでの継続を依頼しました"
                    } else {
                        "担当エージェントへ指示を送信しました"
                    }
                    .to_owned(),
                );
            }
            "preview-size" => {
                let limit = preview_size_limit(data.get("previewLimitMiB"))?;
                update(&root, |s| {
                    s.as_object_mut()
                        .unwrap()
                        .insert("previewLimitMiB".to_owned(), json!(limit));
                    Ok(())
                })?;
            }
            "artifact-approve" => {
                let pending = self
                    .movies
                    .get(pane_id)
                    .filter(|m| Some(m.token.as_str()) == data.get("token").and_then(Value::as_str))
                    .and_then(|m| m.pending.as_ref())
                    .map(|p| (p.value.clone(), p.fingerprint.clone(), p.evidence));
                if let Some((val, fp, ev)) = pending {
                    self.open_artifact(pane_id, &val, Some(&fp), ev).await?;
                }
            }
            "audit-evidence" => {
                self.open_artifact(pane_id, value, None, true).await?;
            }
            "artifact" => {
                self.open_artifact(pane_id, value, None, false).await?;
            }
            "job" => {
                self.run_job(pane_id, value).await?;
            }
            "cancel" => {
                let pid_to_kill = {
                    let guard = self.jobs.lock().unwrap();
                    guard.get(&root).filter(|j| j.id == value).and_then(|j| {
                        j.cancelled
                            .store(true, std::sync::atomic::Ordering::Release);
                        j.pid
                    })
                };
                if let Some(pid_u32) = pid_to_kill {
                    let _ = nix::sys::signal::kill(
                        nix::unistd::Pid::from_raw(pid_u32 as i32),
                        nix::sys::signal::Signal::SIGTERM,
                    );
                }
            }
            "task" => {
                write_task(&root, value)?;
                self.notices.insert(
                    pane_id.to_owned(),
                    "管理フォルダに task.md を作りました".to_owned(),
                );
            }
            "start-agent" => {
                let pid = data.get("project").and_then(Value::as_str).unwrap_or("");
                let kind = data
                    .get(&format!("agent-kind-{pid}"))
                    .and_then(Value::as_str)
                    .unwrap_or("");
                if !self.task_supported {
                    return Err(StudioError::new(
                        "自動依頼には対応サーバと agent-start の許可が必要です",
                    ));
                }
                if !self
                    .agent_kinds
                    .iter()
                    .any(|k| k.kind == kind && k.available)
                {
                    return Err(StudioError::new("起動できるエージェントを選んでください"));
                }
                let soda = SodactlRunner::new(&root)?;
                assert_operation_available(&root, pid, &soda)?;
                queue_project(&root, pid, kind)?;
                self.notices.insert(
                    pane_id.to_owned(),
                    "動画専用タブへの依頼を予約しました。空きメモリに応じて起動します。".to_owned(),
                );
            }
            _ => return Ok(()),
        }

        self.render(pane_id).await?;
        if self.task_supported && !action.starts_with("youtube-") && !action.starts_with("playlist")
        {
            self.tick_studio(pane_id).await;
        }
        Ok(())
    }

    async fn tick_studio(&mut self, pane_id: &str) {
        let Some(pane) = self.panes.get(pane_id).cloned() else {
            return;
        };
        if pane.workspace_id.is_empty() {
            return;
        }
        let root = PathBuf::from(&pane.project_dir);
        if let Err(e) = orchestration_tick(&root, &pane.workspace_id, None, None, false) {
            let msg = format!("制作の起動: {}", e.message);
            if self.notices.get(pane_id).map(String::as_str) != Some(msg.as_str()) {
                let _ = self.notify(pane_id, msg).await;
            }
        }
    }

    async fn handle_display_action(&mut self, msg: &Value) {
        let pane_id = msg.get("paneId").and_then(Value::as_str).unwrap_or("");
        let request_id = msg
            .get("data")
            .and_then(|d| d.get("__studioRequestId"))
            .and_then(Value::as_str)
            .filter(|s| s.len() <= 100)
            .map(ToOwned::to_owned);
        let (ok, message) = match self.handle_action(msg).await {
            Ok(()) => (
                true,
                self.notices
                    .get(pane_id)
                    .cloned()
                    .unwrap_or_else(|| "操作を受け付けました。".to_owned()),
            ),
            Err(e) => {
                eprintln!("{}", e.message);
                if self.panes.contains_key(pane_id) {
                    let _ = self.notify(pane_id, e.message.clone()).await;
                }
                (false, e.message)
            }
        };
        if self.script_enabled
            && let Some(req_id) = request_id
            && self.panes.contains_key(pane_id)
        {
            let _ = self
                .display_send(
                    pane_id,
                    "yukkuri-studio",
                    json!({
                        "type": "studio-action-result",
                        "requestId": req_id,
                        "ok": ok,
                        "message": message,
                    }),
                )
                .await;
        }
    }

    async fn poll_tick(&mut self) {
        self.reconcile(Vec::new(), false).await;
        if self.task_supported
            && std::env::var("SODA_SERVER_URL").is_ok_and(|u| !u.is_empty())
            && self
                .last_session_poll
                .is_none_or(|t| t.elapsed() > Duration::from_secs(10))
        {
            self.last_session_poll = Some(Instant::now());
            let mut roots = HashSet::new();
            for pane in self.panes.values() {
                if !roots.insert(pane.project_dir.clone()) {
                    continue;
                }
                let root = PathBuf::from(&pane.project_dir);
                if let Ok(soda) = SodactlRunner::new(&root)
                    && let Ok(snap) = sodactl_snapshot(&soda)
                {
                    let _ = capture_sessions(&root, &snap, &pane.workspace_id);
                }
            }
        }
        let pane_ids: Vec<String> = self.panes.keys().cloned().collect();
        if self.task_supported {
            for id in &pane_ids {
                self.tick_studio(id).await;
            }
        }
        for id in pane_ids {
            let Some(pane) = self.panes.get(&id).cloned() else {
                continue;
            };
            let root = PathBuf::from(&pane.project_dir);
            if let Ok(mut state) = load(&root).and_then(|s| completion_state(&root, &s)) {
                let playlists = playlist_view(&root).unwrap_or_else(
                    |e| json!({ "playlists": [], "contents": {}, "error": e.message }),
                );
                state
                    .as_object_mut()
                    .unwrap()
                    .insert("youtubePlaylists".to_owned(), playlists);
                let sel = self.selected.get(&id).cloned();
                let filt = self.searches.get(&id).cloned();
                let _ = hydrate_metadata(&root, &mut state, filt.as_ref(), sel.as_deref());
                // Sync active job log
                let active_job_info = self
                    .jobs
                    .lock()
                    .unwrap()
                    .get(&root)
                    .map(|j| (j.id.clone(), j.token.clone(), j.log.lock().unwrap().clone()));
                if let Some((jid, jtok, jlog)) = active_job_info {
                    let _ = update(&root, |s| {
                        let p = project_of_mut(s, &jid)?;
                        if p.get("job")
                            .and_then(|j| j.get("token"))
                            .and_then(Value::as_str)
                            == Some(jtok.as_str())
                            && let Some(jobj) = p.get_mut("job").and_then(Value::as_object_mut)
                        {
                            jobj.insert("log".to_owned(), Value::String(jlog));
                        }
                        Ok(())
                    });
                }
                if let Some(ref sid) = sel
                    && let Ok(p) = project_of(&state, sid)
                {
                    let audit = load_audit(&root, p);
                    let yt = youtube_view(&root, p);
                    let hist = instruction_history(&root, sid).unwrap_or_default();
                    let tail: Vec<Value> = hist
                        .into_iter()
                        .rev()
                        .take(5)
                        .collect::<Vec<_>>()
                        .into_iter()
                        .rev()
                        .collect();
                    if let Ok(pm) = project_of_mut(&mut state, sid) {
                        let pobj = pm.as_object_mut().unwrap();
                        pobj.insert("audit".to_owned(), audit);
                        pobj.insert("youtube".to_owned(), yt);
                        pobj.insert("instructionHistory".to_owned(), Value::Array(tail));
                    }
                }
                let sig = library_signature(&state, &self.actors(&pane), &self.agent_kinds, None);
                if self.signatures.get(&id) != Some(&sig) {
                    self.signatures.insert(id.clone(), sig);
                    let _ = self.render(&id).await;
                }
            }
        }
    }
}

fn sodactl_snapshot(soda: &SodactlRunner) -> Result<Value> {
    use yukkuri_studio::requests::SodaRunner;
    soda.run(&["snapshot"])
}

fn hydrate_metadata(
    root: &Path,
    state: &mut Value,
    filters: Option<&Value>,
    selected_id: Option<&str>,
) -> Result<()> {
    let routing = read_playlist_routing(root)?;
    let target_ids: Vec<String> = if let Some(sid) = selected_id {
        vec![sid.to_owned()]
    } else {
        let projs = state
            .get("projects")
            .and_then(Value::as_array)
            .map(Vec::as_slice)
            .unwrap_or(&[]);
        search_projects(projs, filters)
            .items
            .iter()
            .filter_map(|p| p.get("id").and_then(Value::as_str).map(ToOwned::to_owned))
            .collect()
    };
    for pid in target_ids {
        if let Ok(p) = project_of_mut(state, &pid) {
            apply_playlist_routing(p, routing.as_ref());
            let yt = youtube_view(root, p);
            let thumb = thumbnail_descriptor(root, p)
                .and_then(|d| serde_json::to_value(d).ok())
                .unwrap_or(Value::Null);
            let pobj = p.as_object_mut().unwrap();
            pobj.insert("youtube".to_owned(), yt);
            if !thumb.is_null() {
                pobj.insert("thumbnail".to_owned(), thumb);
            }
        }
    }
    Ok(())
}

fn parse_panes(value: &Value, extension_key: &str) -> Vec<PaneInfo> {
    let Some(arr) = value.as_array() else {
        return Vec::new();
    };
    let mut out = Vec::with_capacity(arr.len());
    for pane in arr {
        let Some(id) = pane.get("id").and_then(Value::as_str) else {
            continue;
        };
        let project_dir = pane
            .get("project_dir")
            .or_else(|| pane.get("projectDir"))
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_owned();
        let workspace_id = pane
            .get("workspace_id")
            .or_else(|| pane.get("workspaceId"))
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_owned();
        let tab_id = pane
            .get("tab_id")
            .or_else(|| pane.get("tabId"))
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_owned();

        // Detect main studio binding in both Sodashitsu Rust native format and legacy format
        let native_binding = pane
            .get("content")
            .filter(|c| c.get("kind").and_then(Value::as_str) == Some("app"))
            .and_then(|c| c.get("binding"))
            .filter(|b| b.get("extension_key").and_then(Value::as_str) == Some(extension_key));
        let legacy_match = pane.get("plugin").is_some_and(|pl| {
            pl.get("extensionKey").and_then(Value::as_str) == Some(extension_key)
                && pl.get("display").and_then(Value::as_str) == Some("yukkuri-studio")
        });
        let is_studio_main = native_binding.is_some() || legacy_match;
        let instance_id = native_binding
            .and_then(|b| b.get("id"))
            .and_then(Value::as_str)
            .map(ToOwned::to_owned);

        let mut views = Vec::new();
        if let Some(varr) = pane.get("views").and_then(Value::as_array) {
            for v in varr {
                let vid = v.get("id").and_then(Value::as_str).unwrap_or("");
                let ext_key = v
                    .get("extension_key")
                    .or_else(|| v.get("extensionKey"))
                    .and_then(Value::as_str)
                    .unwrap_or("");
                let view_id = v
                    .get("view_id")
                    .or_else(|| v.get("viewId"))
                    .and_then(Value::as_str)
                    .unwrap_or("");
                let placement = v
                    .get("placement")
                    .and_then(Value::as_str)
                    .unwrap_or("band-bottom");
                let display = v
                    .get("display")
                    .and_then(Value::as_str)
                    .map(ToOwned::to_owned)
                    .unwrap_or_else(|| {
                        Uuid::parse_str(vid)
                            .map(|u| u.simple().to_string())
                            .unwrap_or_else(|_| vid.to_owned())
                    });
                let vpane = v
                    .get("paneId")
                    .or_else(|| v.get("pane_id"))
                    .and_then(Value::as_str)
                    .unwrap_or(id);
                if !vid.is_empty() {
                    views.push(ViewBinding {
                        id: vid.to_owned(),
                        pane_id: vpane.to_owned(),
                        extension_key: ext_key.to_owned(),
                        view_id: view_id.to_owned(),
                        placement: placement.to_owned(),
                        display,
                    });
                }
            }
        }

        let agent = pane.get("agent").and_then(|a| {
            a.as_str().map(ToOwned::to_owned).or_else(|| {
                a.get("name")
                    .or_else(|| a.get("kind"))
                    .and_then(Value::as_str)
                    .map(ToOwned::to_owned)
            })
        });
        let agent_state = pane
            .get("agentState")
            .or_else(|| pane.get("agent").and_then(|a| a.get("state")))
            .and_then(Value::as_str)
            .unwrap_or("unknown")
            .to_owned();

        out.push(PaneInfo {
            id: id.to_owned(),
            workspace_id,
            tab_id,
            tab_label: pane
                .get("tabLabel")
                .or_else(|| pane.get("tab_label"))
                .and_then(Value::as_str)
                .map(ToOwned::to_owned),
            label: pane
                .get("label")
                .and_then(Value::as_str)
                .map(ToOwned::to_owned),
            project_dir,
            is_virtual: pane.get("virtual").and_then(Value::as_bool) == Some(true),
            agent,
            agent_state,
            instance_id,
            is_studio_main,
            views,
        });
    }
    out
}

async fn run_extension() -> std::result::Result<(), Box<dyn std::error::Error>> {
    let mut session = Session::stdio(Options::default()).await?;
    let hello = session.hello().clone();
    let client = session.client();

    let mut extension_key = match hello.extension() {
        Extension::User { id } => format!("user:{id}"),
        Extension::Project { id, root } => format!("project:{}:{id}", sha256_hex(root.as_bytes())),
    };
    let mut reg_version: Option<String> = None;
    if hello.supports("app.register") {
        let ops = json!({
            "operations": [
                {
                    "name": "status",
                    "description": "Yukkuri Studioの現在の状態を取得する",
                    "input_schema": { "type": "object", "properties": {}, "additionalProperties": false }
                }
            ]
        });
        if let Ok(Some(reg)) = client
            .call("app.register", Some(ops), CallOptions::default())
            .await
        {
            if let Some(k) = reg.get("key").and_then(Value::as_str) {
                extension_key = k.to_owned();
            }
            if let Some(v) = reg.get("version").and_then(Value::as_str) {
                reg_version = Some(v.to_owned());
            }
        }
    }

    let script_enabled = hello.allow().iter().any(|a| a == "script-html")
        || hello
            .display()
            .get("scriptEnabled")
            .and_then(Value::as_bool)
            == Some(true);

    let mut rt = RuntimeState {
        client: client.clone(),
        run_id: hello.run_id(),
        extension_key,
        reg_version,
        http_artifacts: hello.supports("artifact.open"),
        task_supported: hello.supports("task.start"),
        script_enabled,
        agent_kinds: Vec::new(),
        last_kinds_at: None,
        last_session_poll: None,
        available: Vec::new(),
        available_observed_at: 0,
        panes: HashMap::new(),
        selected: HashMap::new(),
        notices: HashMap::new(),
        closed: HashMap::new(),
        signatures: HashMap::new(),
        screens: HashMap::new(),
        detail_sections: HashMap::new(),
        playlist_selections: HashMap::new(),
        comment_pages: HashMap::new(),
        searches: HashMap::new(),
        search_requests: HashMap::new(),
        mounted: HashSet::new(),
        ready: HashSet::new(),
        movies: HashMap::new(),
        view_signatures: HashMap::new(),
        view_instances: HashMap::new(),
        display_sent_at: HashMap::new(),
        jobs: Arc::new(Mutex::new(HashMap::new())),
    };

    if hello.supports("ext.panes")
        && let Ok(Some(panes_val)) = client.call("ext.panes", None, CallOptions::default()).await
    {
        let parsed = parse_panes(&panes_val, &rt.extension_key);
        rt.reconcile(parsed, true).await;
    }

    let mut poll = tokio::time::interval(Duration::from_secs(2));
    poll.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);

    loop {
        tokio::select! {
            ev = session.next_event() => {
                match ev? {
                    None => break,
                    Some(event) => {
                        if let Some(call) = event.app_call()? {
                            let t = call.target();
                            let valid = t.run_id().as_uuid() == rt.run_id
                                && t.extension_key().as_str() == rt.extension_key
                                && rt.reg_version.as_deref() == Some(t.registration_version().to_string().as_str())
                                && call.operation().as_str() == "status";
                            let reply = if valid {
                                json!({
                                    "call_id": call.call_id(),
                                    "ok": true,
                                    "result": {
                                        "panes": rt.panes.len(),
                                        "views": rt.view_instances.len(),
                                        "scriptEnabled": rt.script_enabled,
                                    }
                                })
                            } else {
                                json!({
                                    "call_id": call.call_id(),
                                    "ok": false,
                                    "error": "unknown operation or stale target",
                                })
                            };
                            let _ = rt.rpc("app.result", reply).await;
                            continue;
                        }
                        let v = event.value();
                        match event.kind() {
                            "ext.panes" => {
                                let parsed = parse_panes(&v["panes"], &rt.extension_key);
                                rt.reconcile(parsed, true).await;
                            }
                            "display.closed" => {
                                let pane_id = v.get("paneId").and_then(Value::as_str).unwrap_or("");
                                let name = v.get("name").and_then(Value::as_str).unwrap_or("");
                                if name == "yukkuri-studio" {
                                    rt.mounted.remove(pane_id);
                                    rt.ready.remove(pane_id);
                                    rt.close_artifact(pane_id).await;
                                } else if name == "yukkuri-preview" {
                                    rt.close_artifact(pane_id).await;
                                }
                                rt.closed
                                    .entry(pane_id.to_owned())
                                    .or_default()
                                    .insert(name.to_owned());
                            }
                            "display.action" => {
                                rt.handle_display_action(v).await;
                            }
                            _ => {}
                        }
                    }
                }
            }
            _ = poll.tick() => {
                rt.poll_tick().await;
            }
        }
    }

    // Clean up open artifacts and running jobs on shutdown
    let open_panes: Vec<String> = rt.movies.keys().cloned().collect();
    for pid in open_panes {
        rt.close_artifact(&pid).await;
    }
    {
        let jobs_guard = rt.jobs.lock().unwrap();
        for job in jobs_guard.values() {
            if let Some(pid_u32) = job.pid {
                let _ = nix::sys::signal::kill(
                    nix::unistd::Pid::from_raw(pid_u32 as i32),
                    nix::sys::signal::Signal::SIGTERM,
                );
            }
        }
    }
    let _ = session.closed().await;
    Ok(())
}

#[tokio::main(flavor = "current_thread")]
async fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if let Some(first) = args.first()
        && is_cli_command(first)
    {
        match main_cli(&args) {
            Ok(val) => {
                println!(
                    "{}",
                    serde_json::to_string(&val).unwrap_or_else(|_| "null".to_owned())
                );
            }
            Err(e) => {
                eprintln!("{}", e.message);
                std::process::exit(1);
            }
        }
        return;
    }
    if let Err(e) = run_extension().await {
        eprintln!("yukkuri-studio extension failed: {e}");
        std::process::exit(1);
    }
}
