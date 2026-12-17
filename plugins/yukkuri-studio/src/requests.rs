use crate::delivery::delivery_options;
use crate::model::{
    concurrency_limit, create_project, folder_within, load, project_of, project_of_mut, update,
    video_folder_name,
};
use crate::operation_state::operation_block;
use crate::series::SERIES_NAMES;
use crate::sessions::capture_sessions;
use crate::tasks::write_task;
use crate::{
    Result, StudioError, is_uuid_ci, now_iso, pid_alive, studio_exe_path, write_new_file_0600,
};
use serde_json::{Value, json};
use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Mutex, OnceLock};
use std::thread;
use std::time::Duration;
use uuid::Uuid;

pub trait SodaRunner: Send + Sync {
    fn run(&self, args: &[&str]) -> Result<Value>;
}

pub struct SodactlRunner {
    root: PathBuf,
    url: String,
}

impl SodactlRunner {
    pub fn new(root: &Path) -> Result<Self> {
        let url = std::env::var("SODA_SERVER_URL")
            .ok()
            .filter(|s| !s.is_empty())
            .ok_or_else(|| StudioError::new("sodactlの接続先サーバがありません"))?;
        Ok(Self {
            root: root.to_path_buf(),
            url,
        })
    }
}

impl SodaRunner for SodactlRunner {
    fn run(&self, args: &[&str]) -> Result<Value> {
        let mut argv: Vec<String> = Vec::with_capacity(args.len() + 2);
        if let Some(pos) = args.iter().position(|a| *a == "--") {
            argv.extend(args[..pos].iter().map(|s| (*s).to_owned()));
            argv.push("--url".to_owned());
            argv.push(self.url.clone());
            argv.extend(args[pos..].iter().map(|s| (*s).to_owned()));
        } else {
            argv.extend(args.iter().map(|s| (*s).to_owned()));
            argv.push("--url".to_owned());
            argv.push(self.url.clone());
        }

        let mut cmd = Command::new("sodactl");
        cmd.args(&argv)
            .current_dir(&self.root)
            .env("SODACTL_URL", &self.url)
            .env_remove("SODA_PANE_ID")
            .env_remove("SODA_PANE_SOCKET")
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());

        let output = cmd.output()?;
        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr);
            let code = serde_json::from_str::<Value>(&stderr)
                .ok()
                .and_then(|v| {
                    v.get("error")
                        .and_then(|e| e.get("code"))
                        .and_then(Value::as_str)
                        .map(|c| {
                            c.chars()
                                .filter(|ch| ch.is_ascii_alphanumeric() || *ch == '_')
                                .take(80)
                                .collect::<String>()
                        })
                })
                .filter(|c| !c.is_empty())
                .unwrap_or_else(|| "sodactl_failed".to_owned());
            return Err(StudioError::with_code(
                format!("sodactlの操作に失敗しました: {code}"),
                code,
            ));
        }
        let stdout = String::from_utf8_lossy(&output.stdout);
        let value: Value = serde_json::from_str(&stdout)?;
        if let Some(err) = value.get("error") {
            let code = err
                .get("code")
                .and_then(Value::as_str)
                .unwrap_or("sodactlの操作に失敗しました");
            return Err(StudioError::with_code(code, code));
        }
        Ok(value)
    }
}

static WORKER_LAUNCHES: OnceLock<Mutex<HashSet<PathBuf>>> = OnceLock::new();

pub fn worker_launches() -> &'static Mutex<HashSet<PathBuf>> {
    WORKER_LAUNCHES.get_or_init(|| Mutex::new(HashSet::new()))
}

pub fn request_of<'a>(state: &'a Value, id: &str) -> Result<&'a Value> {
    state
        .get("requests")
        .and_then(Value::as_array)
        .and_then(|arr| {
            arr.iter()
                .find(|r| r.get("id").and_then(Value::as_str) == Some(id))
        })
        .ok_or_else(|| StudioError::new("依頼が見つかりません"))
}

pub fn request_of_mut<'a>(state: &'a mut Value, id: &str) -> Result<&'a mut Value> {
    state
        .get_mut("requests")
        .and_then(Value::as_array_mut)
        .and_then(|arr| {
            arr.iter_mut()
                .find(|r| r.get("id").and_then(Value::as_str) == Some(id))
        })
        .ok_or_else(|| StudioError::new("依頼が見つかりません"))
}

pub fn submit_request(
    root: &Path,
    text: &str,
    kind: &str,
    delivery: Option<&Value>,
) -> Result<Value> {
    if text.trim().is_empty() || text.chars().count() > 6000 {
        return Err(StudioError::new("依頼文は1〜6000文字で入力してください"));
    }
    if !matches!(kind, "codex" | "claude") {
        return Err(StudioError::new("エージェントを選んでください"));
    }
    let validated_delivery = match delivery {
        Some(d) => Some(delivery_options(Some(d), None)?),
        None => None,
    };
    update(root, |state| {
        let reqs = state
            .as_object_mut()
            .unwrap()
            .entry("requests")
            .or_insert_with(|| Value::Array(Vec::new()))
            .as_array_mut()
            .unwrap();
        if reqs.len() >= 100 {
            return Err(StudioError::new("自由依頼は100件までです"));
        }
        let mut req = json!({
            "id": Uuid::new_v4().to_string(),
            "text": text.trim(),
            "kind": kind,
            "status": "queued",
            "at": now_iso(),
            "projectIds": [],
        });
        if let Some(del) = validated_delivery {
            req.as_object_mut()
                .unwrap()
                .insert("delivery".to_owned(), serde_json::to_value(del)?);
        }
        reqs.push(req.clone());
        Ok(req)
    })
}

pub struct NormalRequestResult {
    pub project: Value,
    pub start_error: String,
}

pub fn submit_normal_request(
    root: &Path,
    workspace_id: &str,
    data: &Value,
    soda: Option<&dyn SodaRunner>,
    memory_fn: Option<&dyn Fn() -> u64>,
) -> Result<NormalRequestResult> {
    let kind = data.get("kind").and_then(Value::as_str).unwrap_or("");
    if !kind.is_empty() && !matches!(kind, "codex" | "claude") {
        return Err(StudioError::new("担当エージェントを選んでください"));
    }
    let title = data.get("title").and_then(Value::as_str).unwrap_or("");
    let theme = data.get("theme").and_then(Value::as_str).unwrap_or("");
    let work_dir = data.get("workDir").and_then(Value::as_str).unwrap_or("");
    let prefix = data
        .get("artifactPrefix")
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
        .unwrap_or("video");
    let video_name = data.get("videoName").and_then(Value::as_str).unwrap_or("");
    let series = data
        .get("series")
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
        .unwrap_or("kaisetsu");
    let delivery = json!({
        "videoType": data.get("videoType").and_then(Value::as_str).unwrap_or("normal"),
        "publishMode": data.get("publishMode").and_then(Value::as_str).unwrap_or("none"),
        "publishAt": data.get("publishAt"),
    });

    let project = update(root, |state| {
        let mut p = create_project(
            root,
            state,
            title,
            theme,
            work_dir,
            prefix,
            video_name,
            series,
            Some(&delivery),
        )?;
        if !kind.is_empty() {
            let pid = p.get("id").and_then(Value::as_str).unwrap().to_owned();
            let pm = project_of_mut(state, &pid)?;
            queue_assignment(pm, kind)?;
            p = pm.clone();
        }
        Ok(p)
    })?;

    let mut start_error = String::new();
    if !kind.is_empty() {
        if let Err(e) = orchestration_tick(root, workspace_id, soda, memory_fn, true) {
            start_error = e.message;
        }
    }
    let pid = project.get("id").and_then(Value::as_str).unwrap_or("");
    let refreshed = project_of(&load(root)?, pid)?.clone();
    Ok(NormalRequestResult {
        project: refreshed,
        start_error,
    })
}

pub fn register_plan(root: &Path, id: &str, items: &Value) -> Result<Vec<Value>> {
    let arr = items
        .as_array()
        .filter(|a| !a.is_empty() && a.len() <= 20)
        .ok_or_else(|| StudioError::new("企画は1〜20本の配列にしてください"))?;

    for p in arr {
        let title = p.get("title").and_then(Value::as_str).unwrap_or("");
        let theme = p.get("theme").and_then(Value::as_str);
        let series = p.get("series").and_then(Value::as_str).unwrap_or("");
        let tab_label = p.get("tabLabel").and_then(Value::as_str).unwrap_or("");
        let video_name = p.get("videoName").and_then(Value::as_str).unwrap_or("");
        if title.trim().is_empty()
            || title.chars().count() > 120
            || theme.is_none_or(|t| t.chars().count() > 2000)
            || !SERIES_NAMES.contains(&series)
            || tab_label.trim().is_empty()
            || tab_label.chars().count() > 20
            || tab_label.chars().any(|c| (c as u32) <= 0x1f)
        {
            return Err(StudioError::new(
                "題・テーマ・シリーズ・タブ名を確認してください",
            ));
        }
        delivery_options(p.get("delivery"), None)?;
        video_folder_name(title, video_name)?;
        if video_name.is_empty() {
            return Err(StudioError::new("動画名（ローマ字）を指定してください"));
        }
    }

    update(root, |state| {
        let req = request_of(state, id)?.clone();
        if let Some(existing_ids) = req.get("projectIds").and_then(Value::as_array)
            && !existing_ids.is_empty()
        {
            let mut out = Vec::with_capacity(existing_ids.len());
            for pid in existing_ids {
                out.push(project_of(state, pid.as_str().unwrap_or(""))?.clone());
            }
            return Ok(out);
        }
        let status = req.get("status").and_then(Value::as_str).unwrap_or("");
        if !matches!(status, "queued" | "planning" | "attention") {
            return Err(StudioError::new("この依頼には企画を登録できません"));
        }
        let current_len = state
            .get("projects")
            .and_then(Value::as_array)
            .map_or(0, Vec::len);
        if current_len + arr.len() > 500 {
            return Err(StudioError::new("制作は500件までです"));
        }

        let req_kind = req
            .get("kind")
            .and_then(Value::as_str)
            .unwrap_or("codex")
            .to_owned();
        let req_delivery = req.get("delivery").cloned();
        let mut projects = Vec::with_capacity(arr.len());
        let mut project_ids = Vec::with_capacity(arr.len());

        for item in arr {
            let title = item.get("title").and_then(Value::as_str).unwrap();
            let theme = item.get("theme").and_then(Value::as_str).unwrap();
            let video_name = item.get("videoName").and_then(Value::as_str).unwrap();
            let series = item.get("series").and_then(Value::as_str).unwrap();
            let tab_label = item.get("tabLabel").and_then(Value::as_str).unwrap().trim();
            let del = req_delivery.as_ref().or_else(|| item.get("delivery"));

            let created = create_project(
                root, state, title, theme, "", video_name, video_name, series, del,
            )?;
            let pid = created
                .get("id")
                .and_then(Value::as_str)
                .unwrap()
                .to_owned();
            let pm = project_of_mut(state, &pid)?;
            let obj = pm.as_object_mut().unwrap();
            obj.insert("series".to_owned(), Value::String(series.to_owned()));
            obj.insert("tabLabel".to_owned(), Value::String(tab_label.to_owned()));
            obj.insert("requestId".to_owned(), Value::String(id.to_owned()));
            obj.insert(
                "assignment".to_owned(),
                json!({ "kind": req_kind, "status": "queued", "at": now_iso() }),
            );
            projects.push(pm.clone());
            project_ids.push(Value::String(pid));
        }

        let rm = request_of_mut(state, id)?;
        let robj = rm.as_object_mut().unwrap();
        robj.insert("projectIds".to_owned(), Value::Array(project_ids));
        robj.insert("status".to_owned(), Value::String("producing".to_owned()));
        robj.insert("plannedAt".to_owned(), Value::String(now_iso()));
        robj.remove("error");

        Ok(projects)
    })
}

fn owner_alive_val(binding: Option<&Value>) -> bool {
    binding
        .and_then(|b| b.get("ownerPid"))
        .and_then(Value::as_i64)
        .is_some_and(|pid| pid > 0 && pid_alive(pid as i32))
}

pub fn queue_assignment(project: &mut Value, kind: &str) -> Result<()> {
    let reason = operation_block(project, &[]);
    if !reason.is_empty() {
        return Err(StudioError::new(reason));
    }
    if matches!(
        project
            .get("lastInstruction")
            .and_then(|l| l.get("status"))
            .and_then(Value::as_str),
        Some("sending" | "resuming")
    ) && owner_alive_val(project.get("lastInstruction"))
    {
        return Err(StudioError::new("担当への指示を送信中です"));
    }
    if !matches!(kind, "codex" | "claude") {
        return Err(StudioError::new("エージェントを選んでください"));
    }
    if matches!(
        project
            .get("assignment")
            .and_then(|a| a.get("status"))
            .and_then(Value::as_str),
        Some("starting" | "submitted" | "queued")
    ) {
        return Err(StudioError::new("すでに担当への依頼があります"));
    }
    let title_prefix: String = project
        .get("title")
        .and_then(Value::as_str)
        .unwrap_or("")
        .chars()
        .take(12)
        .collect();
    let obj = project.as_object_mut().unwrap();
    if obj
        .get("tabLabel")
        .and_then(Value::as_str)
        .is_none_or(str::is_empty)
    {
        obj.insert("tabLabel".to_owned(), Value::String(title_prefix));
    }
    obj.insert(
        "assignment".to_owned(),
        json!({ "kind": kind, "status": "queued", "at": now_iso() }),
    );
    Ok(())
}

pub fn queue_project(root: &Path, id: &str, kind: &str) -> Result<Value> {
    update(root, |state| {
        let p = project_of_mut(state, id)?;
        queue_assignment(p, kind)?;
        Ok(p.clone())
    })
}

pub fn finish_project(root: &Path, id: &str, note: &str) -> Result<Value> {
    update(root, |state| {
        let p = project_of_mut(state, id)?;
        if p.get("assignment")
            .and_then(|a| a.get("status"))
            .and_then(Value::as_str)
            != Some("submitted")
        {
            return Err(StudioError::new("依頼済みの動画ではありません"));
        }
        let now = now_iso();
        let trimmed_note: String = note.chars().take(2000).collect();
        if let Some(a) = p.get_mut("assignment").and_then(Value::as_object_mut) {
            a.insert("status".to_owned(), Value::String("completed".to_owned()));
            a.insert("finishedAt".to_owned(), Value::String(now.clone()));
            a.insert("note".to_owned(), Value::String(trimmed_note));
        }
        p.as_object_mut()
            .unwrap()
            .insert("updatedAt".to_owned(), Value::String(now.clone()));
        let req_id = p
            .get("requestId")
            .and_then(Value::as_str)
            .map(ToOwned::to_owned);
        let result = p.clone();

        if let Some(rid) = req_id {
            let pids: Vec<String> = request_of(state, &rid)?
                .get("projectIds")
                .and_then(Value::as_array)
                .map(|arr| {
                    arr.iter()
                        .filter_map(Value::as_str)
                        .map(ToOwned::to_owned)
                        .collect()
                })
                .unwrap_or_default();
            let all_done = pids.iter().all(|pid| {
                project_of(state, pid).is_ok_and(|proj| {
                    proj.get("assignment")
                        .and_then(|a| a.get("status"))
                        .and_then(Value::as_str)
                        == Some("completed")
                })
            });
            if all_done {
                let rm = request_of_mut(state, &rid)?;
                let robj = rm.as_object_mut().unwrap();
                robj.insert("status".to_owned(), Value::String("completed".to_owned()));
                robj.insert("finishedAt".to_owned(), Value::String(now));
            }
        }
        Ok(result)
    })
}

pub fn retry_request(root: &Path, id: &str) -> Result<Value> {
    update(root, |s| {
        let r = request_of_mut(s, id)?;
        let status = r.get("status").and_then(Value::as_str).unwrap_or("");
        let has_projects = r
            .get("projectIds")
            .and_then(Value::as_array)
            .is_some_and(|a| !a.is_empty());
        if status != "attention" || has_projects {
            return Err(StudioError::new("再送できる依頼ではありません"));
        }
        let obj = r.as_object_mut().unwrap();
        obj.insert("status".to_owned(), Value::String("queued".to_owned()));
        obj.remove("error");
        Ok(r.clone())
    })
}

pub fn memory_available() -> u64 {
    let Ok(text) = fs::read_to_string("/proc/meminfo") else {
        return 0;
    };
    for line in text.lines() {
        if let Some(rest) = line.strip_prefix("MemAvailable:") {
            if let Some(kb) = rest
                .split_whitespace()
                .next()
                .and_then(|s| s.parse::<u64>().ok())
            {
                return kb * 1024;
            }
        }
    }
    0
}

pub fn worker_capacity(bytes: u64, active: usize, limit: u64) -> Result<usize> {
    let limit = concurrency_limit(Some(&json!(limit)))? as usize;
    if bytes > 0 {
        let host_reserve = 2u64 * 1024 * 1024 * 1024;
        let per_worker = 3u64 * 1024 * 1024 * 1024;
        let mem_slots = (bytes.saturating_sub(host_reserve) / per_worker) as usize;
        Ok(limit.saturating_sub(active).min(mem_slots))
    } else {
        Ok(1usize.saturating_sub(active))
    }
}

fn check_topology(snapshot: &Value, root: &Path, workspace_id: &str) -> Result<()> {
    let root_str = root.to_string_lossy();
    let ok = snapshot
        .get("workspaces")
        .and_then(Value::as_array)
        .is_some_and(|arr| {
            arr.iter().any(|w| {
                w.get("id").and_then(Value::as_str) == Some(workspace_id)
                    && w.get("projectDir")
                        .or_else(|| w.get("project_dir"))
                        .and_then(Value::as_str)
                        == Some(root_str.as_ref())
            })
        });
    if !ok {
        return Err(StudioError::new("依頼元の動画PJが見つかりません"));
    }
    Ok(())
}

fn identity<'a>(
    snapshot: &'a Value,
    workspace_id: &str,
    binding: Option<&Value>,
) -> Option<&'a Value> {
    let b = binding?;
    let b_pane = b.get("paneId").and_then(Value::as_str)?;
    let b_tab = b.get("tabId").and_then(Value::as_str)?;
    let pane = snapshot
        .get("panes")
        .and_then(Value::as_array)?
        .iter()
        .find(|p| {
            p.get("id").and_then(Value::as_str) == Some(b_pane)
                && p.get("virtual").and_then(Value::as_bool) != Some(true)
                && p.get("tabId")
                    .or_else(|| p.get("tab_id"))
                    .and_then(Value::as_str)
                    == Some(b_tab)
        })?;
    let tab = snapshot
        .get("tabs")
        .and_then(Value::as_array)?
        .iter()
        .find(|t| {
            t.get("id").and_then(Value::as_str) == Some(b_tab)
                && t.get("workspaceId")
                    .or_else(|| t.get("workspace_id"))
                    .and_then(Value::as_str)
                    == Some(workspace_id)
        })?;
    let _ = tab;
    if let Some(inst) = b.get("instanceId").and_then(Value::as_str)
        && pane
            .get("agent")
            .and_then(|a| a.get("instanceId"))
            .and_then(Value::as_str)
            != Some(inst)
    {
        return None;
    }
    Some(pane)
}

fn start_agent(
    soda: &dyn SodaRunner,
    binding: &Value,
    kind: &str,
    root: &Path,
    prompt: &str,
) -> Result<Value> {
    let name = binding.get("name").and_then(Value::as_str).unwrap_or("");
    let pane_id = binding.get("paneId").and_then(Value::as_str).unwrap_or("");
    let tab_id = binding.get("tabId").and_then(Value::as_str).unwrap_or("");
    let root_str = root.to_string_lossy();
    let extra_flag = if kind == "codex" { "-C" } else { "--add-dir" };
    soda.run(&[
        "agent",
        "start",
        name,
        "--kind",
        kind,
        "--pane",
        pane_id,
        "--timeout",
        "30000",
        "--",
        extra_flag,
        &root_str,
    ])?;
    let get_res = soda.run(&["agent", "get", name])?;
    let agent = get_res
        .get("agent")
        .ok_or_else(|| StudioError::new("起動後のエージェントが一致しません"))?;
    let inst = agent
        .get("instanceId")
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty());
    if agent.get("paneId").and_then(Value::as_str) != Some(pane_id)
        || agent.get("tabId").and_then(Value::as_str) != Some(tab_id)
        || agent.get("kind").and_then(Value::as_str) != Some(kind)
        || inst.is_none()
    {
        return Err(StudioError::new("起動後のエージェントが一致しません"));
    }
    let expect = json!({
        "paneId": pane_id,
        "tabId": tab_id,
        "instanceId": inst.unwrap(),
        "projectDir": root_str.as_ref(),
        "name": name,
    })
    .to_string();
    soda.run(&[
        "agent",
        "prompt",
        pane_id,
        prompt,
        "--expect",
        &expect,
        "--wait",
        "--until",
        "working",
        "--until",
        "blocked",
        "--timeout",
        "15000",
    ])?;
    Ok(agent.clone())
}

fn create_tab(soda: &dyn SodaRunner, workspace_id: &str, label: &str) -> Result<(String, String)> {
    let made = soda.run(&[
        "tab",
        "create",
        "--workspace",
        workspace_id,
        "--label",
        label,
    ])?;
    let tab = made.get("tab");
    let pane = made.get("pane");
    let tid = tab.and_then(|t| t.get("id")).and_then(Value::as_str);
    let pid = pane.and_then(|p| p.get("id")).and_then(Value::as_str);
    let tws = tab
        .and_then(|t| t.get("workspaceId"))
        .and_then(Value::as_str);
    let ptid = pane.and_then(|p| p.get("tabId")).and_then(Value::as_str);
    let pvirt = pane.and_then(|p| p.get("virtual")).and_then(Value::as_bool);
    match (tid, pid) {
        (Some(tid), Some(pid))
            if tws == Some(workspace_id) && ptid == Some(tid) && pvirt != Some(true) =>
        {
            Ok((tid.to_owned(), pid.to_owned()))
        }
        _ => Err(StudioError::new("新しい動画タブを確認できません")),
    }
}

fn supervisor_prompt(root: &Path, req: Option<&Value>) -> String {
    let root_str = root.to_string_lossy();
    let Some(r) = req.filter(|r| {
        r.get("id")
            .and_then(Value::as_str)
            .is_some_and(|s| !s.is_empty())
    }) else {
        return format!(
            "Yukkuri Studioの監督役です。PJ {} の .yukkuri-studio/library.json を確認してください。登録済み企画はStudioが1動画1タブで起動します。新しい企画や担当を重複作成しない。メインタブと実ターミナルパネルを残し、担当からの報告を受け、進捗・検査結果・納品を確認してください。",
            json!(root_str.as_ref())
        );
    };
    let cli = studio_exe_path();
    let rid = r.get("id").and_then(Value::as_str).unwrap_or("");
    let text = r.get("text").and_then(Value::as_str).unwrap_or("");
    let delivery = r.get("delivery").cloned().unwrap_or(Value::Null);
    let plan_cmd = json!([
        cli,
        "plan",
        "--workspace",
        root_str.as_ref(),
        "--request",
        rid,
        "--file",
        "<保存したJSONの絶対パス>"
    ]);
    format!(
        "Yukkuri Studioの監督役です。動画制作を自分のタブで行わず、依頼を企画に分解してPJ登録してください。\n依頼原文: {}\n依頼ID: {rid}\nPJ: {root_str}\nまずPJのAGENTS.mdとdocs/VIDEO_PRODUCTION_SETTINGS.mdを読みます。MVはdocs/MV_PRODUCTION.md、掛け合い動画はyukkuri-kaisetsuのSKILL.mdを使います。本数・シリーズ・テーマ・納品条件を原文から判断。テーマお任せなら既存動画を見て重複を避け、テーマを選びます。軽微な未指定は合理的に補い、不明な必須条件だけ利用者に確認。解説のセットはきりたん・ずん子・ずんだもん。\n{cli} の plan コマンドへ渡すJSON配列をPJ内に保存。各要素は {{title,theme,videoName,series,tabLabel,delivery?}}。deliveryは {{videoType:normal|short,publication:{{mode:none|private|unlisted|public|scheduled,publishAt:予約公開のISO日時}}}}。フォームの制作・投稿設定: {delivery}。設定がある場合は全企画へ引き継ぎ、未指定の場合だけ原文から条件を判断。seriesは10sen|kaisetsu|tabi|ranking|konto|mv、MVはdocs/MV_PRODUCTION.mdとdocs/briefs/series/mv.mdを使い、支給原曲・歌詞・採用マスターを確認。掛け合い台本やVOICEVOXを強制しない。videoNameは意味のあるローマ字、tabLabelは動画名の略称20文字以内。themeに納品条件とシリーズに合う制作指示を含めます。\n実行引数(JSON): {plan_cmd}\n登録後Studioが空きメモリを確認して1動画1タブで担当を起動します。追加タブや担当を重複起動しない。監督のメインタブ・実ターミナルパネルは残します。機械検査を優先し過剰な監査と往復を避ける。公開・アップロードは原文に明示指示がある場合のみ。担当の完了報告を受けて台帳を確認し結果を利用者に返してください。",
        json!(text),
    )
}

fn supervisor_instruction(root: &Path, req: Option<&Value>) -> Result<String> {
    let dir = folder_within(root, ".yukkuri-studio/supervisor-tasks", true)?;
    let file = dir.join(format!("{}.md", Uuid::new_v4()));
    write_new_file_0600(
        &file,
        format!("{}\n", supervisor_prompt(root, req)).as_bytes(),
    )?;
    Ok(format!(
        "監督指示ファイル {} を読み、指定された監督作業を進めてください。",
        json!(file.to_string_lossy().as_ref())
    ))
}

pub fn start_supervisor(
    root: &Path,
    workspace_id: &str,
    tab_id: &str,
    kind: &str,
    soda: &dyn SodaRunner,
) -> Result<Value> {
    if !matches!(kind, "codex" | "claude") {
        return Err(StudioError::new("監督エージェントを選んでください"));
    }
    let snapshot = soda.run(&["snapshot"])?;
    check_topology(&snapshot, root, workspace_id)?;
    let tab_ok = snapshot
        .get("tabs")
        .and_then(Value::as_array)
        .is_some_and(|tabs| {
            tabs.iter().any(|t| {
                t.get("id").and_then(Value::as_str) == Some(tab_id)
                    && t.get("workspaceId")
                        .or_else(|| t.get("workspace_id"))
                        .and_then(Value::as_str)
                        == Some(workspace_id)
                    && t.get("plugin")
                        .and_then(|p| p.get("display"))
                        .and_then(Value::as_str)
                        == Some("yukkuri-studio")
            })
        });
    if !tab_ok {
        return Err(StudioError::new("Studioの作業画面が見つかりません"));
    }

    let saved = load(root)?.get("supervisorSession").cloned();
    let resume = saved.filter(|s| {
        s.get("kind").and_then(Value::as_str) == Some(kind)
            && s.get("sessionId")
                .and_then(Value::as_str)
                .is_some_and(is_uuid_ci)
    });

    let token = Uuid::new_v4().to_string();
    let previous = update(root, |s| {
        if let Some(launch) = s.get("supervisorLaunch") {
            let st = launch.get("status").and_then(Value::as_str).unwrap_or("");
            if st == "starting" {
                return Err(StudioError::new(if owner_alive_val(Some(launch)) {
                    "監督エージェントを起動中です"
                } else {
                    "前回の起動パネルを確認し、既存の監督パネルとして設定してください"
                }));
            }
            if st == "attention" {
                return Err(StudioError::new(
                    "前回の起動パネルを確認し、既存の監督パネルとして設定してください",
                ));
            }
        }
        let pane = identity(&snapshot, workspace_id, s.get("supervisor"));
        if s.get("supervisor")
            .and_then(|sup| sup.get("status"))
            .and_then(Value::as_str)
            == Some("ready")
            && pane.and_then(|p| p.get("agent")).is_some()
        {
            return Ok(s.get("supervisor").cloned());
        }
        s.as_object_mut().unwrap().insert(
            "supervisorLaunch".to_owned(),
            json!({
                "token": token,
                "kind": kind,
                "tabId": tab_id,
                "workspaceId": workspace_id,
                "status": "starting",
                "ownerPid": std::process::id(),
                "at": now_iso(),
            }),
        );
        Ok(None)
    })?;

    if let Some(prev) = previous {
        return Ok(prev);
    }

    let mut binding = json!({
        "kind": kind,
        "tabId": tab_id,
        "workspaceId": workspace_id,
        "name": format!("studio-main-{}", &Uuid::new_v4().to_string()[..8]),
        "status": "starting",
        "ownerPid": std::process::id(),
        "at": now_iso(),
    });

    let launch_result: Result<Value> = (|| {
        let candidates: Vec<&Value> = snapshot
            .get("panes")
            .and_then(Value::as_array)
            .map(|arr| {
                arr.iter()
                    .filter(|p| {
                        p.get("tabId")
                            .or_else(|| p.get("tab_id"))
                            .and_then(Value::as_str)
                            == Some(tab_id)
                            && p.get("virtual").and_then(Value::as_bool) != Some(true)
                    })
                    .collect()
            })
            .unwrap_or_default();

        let empty = candidates.iter().find(|p| {
            p.get("agent").is_none_or(Value::is_null)
                && p.get("busy").and_then(Value::as_bool) != Some(true)
                && p.get("status").and_then(Value::as_str) == Some("running")
        });

        let pane_id = if let Some(e) = empty {
            e.get("id").and_then(Value::as_str).unwrap().to_owned()
        } else {
            let anchor = candidates
                .first()
                .ok_or_else(|| StudioError::new("作業ターミナルがありません"))?;
            let anchor_id = anchor.get("id").and_then(Value::as_str).unwrap();
            let made = soda.run(&["pane", "split", anchor_id, "--direction", "right"])?;
            let mp = made.get("pane");
            let mpid = mp.and_then(|p| p.get("id")).and_then(Value::as_str);
            let mtid = mp.and_then(|p| p.get("tabId")).and_then(Value::as_str);
            let mvirt = mp.and_then(|p| p.get("virtual")).and_then(Value::as_bool);
            match mpid {
                Some(id) if mtid == Some(tab_id) && mvirt != Some(true) => id.to_owned(),
                _ => return Err(StudioError::new("新しい監督パネルを確認できません")),
            }
        };

        binding
            .as_object_mut()
            .unwrap()
            .insert("paneId".to_owned(), Value::String(pane_id.clone()));

        update(root, |s| {
            if s.get("supervisorLaunch")
                .and_then(|l| l.get("token"))
                .and_then(Value::as_str)
                != Some(&token)
            {
                return Err(StudioError::new("起動設定が変更されました"));
            }
            if let Some(lobj) = s.get_mut("supervisorLaunch").and_then(Value::as_object_mut)
                && let Some(bobj) = binding.as_object()
            {
                for (k, v) in bobj {
                    lobj.insert(k.clone(), v.clone());
                }
            }
            Ok(())
        })?;

        let agent = if let Some(ref res) = resume {
            let sid = res.get("sessionId").and_then(Value::as_str).unwrap();
            let bname = binding.get("name").and_then(Value::as_str).unwrap();
            let root_str = root.to_string_lossy();
            if kind == "codex" {
                soda.run(&[
                    "agent",
                    "start",
                    bname,
                    "--kind",
                    kind,
                    "--pane",
                    &pane_id,
                    "--timeout",
                    "30000",
                    "--",
                    "resume",
                    sid,
                    "-C",
                    &root_str,
                ])?;
            } else {
                soda.run(&[
                    "agent",
                    "start",
                    bname,
                    "--kind",
                    kind,
                    "--pane",
                    &pane_id,
                    "--timeout",
                    "30000",
                    "--",
                    "--resume",
                    sid,
                    "--add-dir",
                    &root_str,
                ])?;
            }
            let ag = soda
                .run(&["agent", "get", bname])?
                .get("agent")
                .cloned()
                .ok_or_else(|| StudioError::new("再開した監督を確認できません"))?;
            if ag.get("paneId").and_then(Value::as_str) != Some(&pane_id)
                || ag.get("tabId").and_then(Value::as_str) != Some(tab_id)
                || ag.get("kind").and_then(Value::as_str) != Some(kind)
                || ag
                    .get("instanceId")
                    .and_then(Value::as_str)
                    .is_none_or(str::is_empty)
            {
                return Err(StudioError::new("再開した監督を確認できません"));
            }
            for i in 0..13 {
                let current = soda.run(&["snapshot"])?;
                let ref_opt = current
                    .get("panes")
                    .and_then(Value::as_array)
                    .and_then(|arr| {
                        arr.iter()
                            .find(|q| q.get("id").and_then(Value::as_str) == Some(&pane_id))
                    })
                    .and_then(|q| q.get("agentSession"));
                if let Some(r) = ref_opt {
                    if r.get("sessionId").and_then(Value::as_str) != Some(sid)
                        || r.get("kind").and_then(Value::as_str) != Some(kind)
                    {
                        return Err(StudioError::new("監督の会話IDが一致しません"));
                    }
                    break;
                }
                if i == 12 {
                    return Err(StudioError::new("監督の会話IDを確認できません"));
                }
                thread::sleep(Duration::from_millis(250));
            }
            ag
        } else {
            let instr = supervisor_instruction(root, None)?;
            start_agent(soda, &binding, kind, root, &instr)?
        };

        let inst_id = agent.get("instanceId").cloned().unwrap_or(Value::Null);
        let bobj = binding.as_object_mut().unwrap();
        bobj.insert("instanceId".to_owned(), inst_id);
        bobj.insert("status".to_owned(), Value::String("ready".to_owned()));

        update(root, |s| {
            if s.get("supervisorLaunch")
                .and_then(|l| l.get("token"))
                .and_then(Value::as_str)
                != Some(&token)
            {
                return Err(StudioError::new("起動設定が変更されました"));
            }
            let sobj = s.as_object_mut().unwrap();
            if resume.is_none() {
                sobj.remove("supervisorSession");
            }
            sobj.insert("supervisor".to_owned(), binding.clone());
            let mut launched = binding.clone();
            launched
                .as_object_mut()
                .unwrap()
                .insert("token".to_owned(), Value::String(token.clone()));
            launched
                .as_object_mut()
                .unwrap()
                .insert("status".to_owned(), Value::String("submitted".to_owned()));
            sobj.insert("supervisorLaunch".to_owned(), launched);
            Ok(())
        })?;

        let post_snap = soda.run(&["snapshot"])?;
        capture_sessions(root, &post_snap, workspace_id)?;
        Ok(binding.clone())
    })();

    if let Err(e) = launch_result {
        let _ = update(root, |s| {
            if s.get("supervisorLaunch")
                .and_then(|l| l.get("token"))
                .and_then(Value::as_str)
                == Some(&token)
                && let Some(lobj) = s.get_mut("supervisorLaunch").and_then(Value::as_object_mut)
            {
                if let Some(bobj) = binding.as_object() {
                    for (k, v) in bobj {
                        lobj.insert(k.clone(), v.clone());
                    }
                }
                lobj.insert("status".to_owned(), Value::String("attention".to_owned()));
                lobj.insert(
                    "error".to_owned(),
                    Value::String(
                        "起動・受信状態を確認してください。自動再送はしません。".to_owned(),
                    ),
                );
            }
            Ok(())
        });
        return Err(e);
    }

    launch_result
}

pub fn orchestration_tick(
    root: &Path,
    workspace_id: &str,
    soda_opt: Option<&dyn SodaRunner>,
    memory_fn: Option<&dyn Fn() -> u64>,
    projects_only: bool,
) -> Result<()> {
    {
        let mut guard = worker_launches().lock().unwrap();
        if !guard.insert(root.to_path_buf()) {
            return Ok(());
        }
    }
    let result = orchestration_tick_inner(root, workspace_id, soda_opt, memory_fn, projects_only);
    worker_launches().lock().unwrap().remove(root);
    result
}

fn orchestration_tick_inner(
    root: &Path,
    workspace_id: &str,
    soda_opt: Option<&dyn SodaRunner>,
    memory_fn: Option<&dyn Fn() -> u64>,
    projects_only: bool,
) -> Result<()> {
    let mut state = load(root)?;
    if state
        .get("supervisorLaunch")
        .and_then(|l| l.get("status"))
        .and_then(Value::as_str)
        == Some("starting")
        && owner_alive_val(state.get("supervisorLaunch"))
    {
        return Ok(());
    }

    let next = if projects_only {
        None
    } else {
        state
            .get("requests")
            .and_then(Value::as_array)
            .and_then(|arr| {
                arr.iter()
                    .find(|r| r.get("status").and_then(Value::as_str) == Some("queued"))
                    .cloned()
            })
    };
    let waiting: Vec<Value> = state
        .get("projects")
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter(|p| {
                    p.get("assignment")
                        .and_then(|a| a.get("status"))
                        .and_then(Value::as_str)
                        == Some("queued")
                })
                .cloned()
                .collect()
        })
        .unwrap_or_default();

    if next.is_none() && waiting.is_empty() {
        return Ok(());
    }
    if state
        .get("supervisor")
        .and_then(|s| s.get("status"))
        .and_then(Value::as_str)
        == Some("stopped")
    {
        return Ok(());
    }

    let owned_soda;
    let soda: &dyn SodaRunner = match soda_opt {
        Some(s) => s,
        None => {
            owned_soda = SodactlRunner::new(root)?;
            &owned_soda
        }
    };

    let mut snap = soda.run(&["snapshot"])?;
    check_topology(&snap, root, workspace_id)?;
    let mut main = state.get("supervisor").cloned();
    let mut main_pane = identity(&snap, workspace_id, main.as_ref()).cloned();

    if main
        .as_ref()
        .and_then(|m| m.get("status"))
        .and_then(Value::as_str)
        == Some("starting")
    {
        if owner_alive_val(main.as_ref()) {
            return Ok(());
        }
        let recovered_inst = main_pane
            .as_ref()
            .and_then(|p| p.get("agent"))
            .filter(|ag| {
                ag.get("name") == main.as_ref().and_then(|m| m.get("name"))
                    && ag.get("kind") == main.as_ref().and_then(|m| m.get("kind"))
            })
            .and_then(|ag| ag.get("instanceId"))
            .and_then(Value::as_str)
            .map(ToOwned::to_owned);
        if let Some(inst) = recovered_inst {
            if let Some(ref mut m) = main {
                let obj = m.as_object_mut().unwrap();
                obj.insert("status".to_owned(), Value::String("ready".to_owned()));
                obj.insert("instanceId".to_owned(), Value::String(inst));
            }
            update(root, |s| {
                s.as_object_mut()
                    .unwrap()
                    .insert("supervisor".to_owned(), main.clone().unwrap());
                Ok(())
            })?;
        } else {
            update(root, |s| {
                if let Some(sup) = s.get_mut("supervisor").and_then(Value::as_object_mut) {
                    sup.insert("status".to_owned(), Value::String("attention".to_owned()));
                    sup.insert(
                        "error".to_owned(),
                        Value::String("前回の起動状態を確認してください".to_owned()),
                    );
                }
                Ok(())
            })?;
            return Ok(());
        }
    }

    if main
        .as_ref()
        .and_then(|m| m.get("status"))
        .and_then(Value::as_str)
        == Some("attention")
    {
        return Ok(());
    }
    if main.is_some() && main_pane.is_none() {
        return Err(StudioError::new(
            "監督タブまたはメインパネルが見つかりません。設定で監督パネルを確認してください",
        ));
    }

    if let Some(ref m) = main
        && m.get("status").and_then(Value::as_str) == Some("ready")
        && m.get("name")
            .and_then(Value::as_str)
            .is_none_or(str::is_empty)
    {
        let pid = m.get("paneId").and_then(Value::as_str).unwrap_or("");
        main = Some(bind_supervisor(root, workspace_id, pid, soda)?);
        snap = soda.run(&["snapshot"])?;
        main_pane = identity(&snap, workspace_id, main.as_ref()).cloned();
    }

    if main.is_none() {
        let studio_tab_id = snap
            .get("tabs")
            .and_then(Value::as_array)
            .and_then(|tabs| {
                tabs.iter().find(|t| {
                    t.get("workspaceId")
                        .or_else(|| t.get("workspace_id"))
                        .and_then(Value::as_str)
                        == Some(workspace_id)
                        && t.get("plugin")
                            .and_then(|p| p.get("display"))
                            .and_then(Value::as_str)
                            == Some("yukkuri-studio")
                })
            })
            .and_then(|t| t.get("id"))
            .and_then(Value::as_str)
            .map(ToOwned::to_owned);

        if let Some(stid) = studio_tab_id {
            let kind = next
                .as_ref()
                .and_then(|r| r.get("kind"))
                .and_then(Value::as_str)
                .or_else(|| {
                    waiting
                        .first()
                        .and_then(|p| p.get("assignment"))
                        .and_then(|a| a.get("kind"))
                        .and_then(Value::as_str)
                })
                .unwrap_or("codex");
            main = Some(start_supervisor(root, workspace_id, &stid, kind, soda)?);
            snap = soda.run(&["snapshot"])?;
            main_pane = identity(&snap, workspace_id, main.as_ref()).cloned();
        }
    }

    if main.is_none() {
        let kind = next
            .as_ref()
            .and_then(|r| r.get("kind"))
            .and_then(Value::as_str)
            .or_else(|| {
                waiting
                    .first()
                    .and_then(|p| p.get("assignment"))
                    .and_then(|a| a.get("kind"))
                    .and_then(Value::as_str)
            })
            .unwrap_or("codex");
        let mut new_main = json!({
            "status": "starting",
            "ownerPid": std::process::id(),
            "kind": kind,
            "workspaceId": workspace_id,
            "at": now_iso(),
            "name": format!("studio-main-{}", &Uuid::new_v4().to_string()[..8]),
        });
        update(root, |s| {
            if s.get("supervisor").is_some_and(|v| !v.is_null()) {
                return Err(StudioError::new("監督は起動済みです"));
            }
            s.as_object_mut()
                .unwrap()
                .insert("supervisor".to_owned(), new_main.clone());
            if let Some(ref n) = next {
                let nid = n.get("id").and_then(Value::as_str).unwrap();
                request_of_mut(s, nid)?
                    .as_object_mut()
                    .unwrap()
                    .insert("status".to_owned(), Value::String("planning".to_owned()));
            }
            Ok(())
        })?;

        let launch_res: Result<()> = (|| {
            let (tid, pid) = create_tab(soda, workspace_id, "メイン")?;
            let mobj = new_main.as_object_mut().unwrap();
            mobj.insert("tabId".to_owned(), Value::String(tid));
            mobj.insert("paneId".to_owned(), Value::String(pid));
            update(root, |s| {
                s.as_object_mut()
                    .unwrap()
                    .insert("supervisor".to_owned(), new_main.clone());
                Ok(())
            })?;
            let instr = supervisor_instruction(root, next.as_ref())?;
            let agent = start_agent(soda, &new_main, kind, root, &instr)?;
            let mobj = new_main.as_object_mut().unwrap();
            mobj.insert(
                "instanceId".to_owned(),
                agent.get("instanceId").cloned().unwrap_or(Value::Null),
            );
            mobj.insert("status".to_owned(), Value::String("ready".to_owned()));
            update(root, |s| {
                s.as_object_mut()
                    .unwrap()
                    .insert("supervisor".to_owned(), new_main.clone());
                Ok(())
            })?;
            Ok(())
        })();
        if let Err(e) = launch_res {
            let _ = update(root, |s| {
                let mut att = new_main.clone();
                let aobj = att.as_object_mut().unwrap();
                aobj.insert("status".to_owned(), Value::String("attention".to_owned()));
                aobj.insert("error".to_owned(), Value::String(e.message.clone()));
                s.as_object_mut()
                    .unwrap()
                    .insert("supervisor".to_owned(), att);
                if let Some(ref n) = next {
                    let nid = n.get("id").and_then(Value::as_str).unwrap();
                    if let Ok(rm) = request_of_mut(s, nid) {
                        let robj = rm.as_object_mut().unwrap();
                        robj.insert("status".to_owned(), Value::String("attention".to_owned()));
                        robj.insert(
                            "error".to_owned(),
                            Value::String(
                                "送信状態を確認してください。自動再送はしません。".to_owned(),
                            ),
                        );
                    }
                }
                Ok(())
            });
            return Err(e);
        }
        main = Some(new_main);
    } else if let (Some(n), Some(m), Some(mp)) = (&next, &main, &main_pane)
        && m.get("status").and_then(Value::as_str) == Some("ready")
        && let Some(inst) = mp
            .get("agent")
            .and_then(|a| a.get("instanceId"))
            .and_then(Value::as_str)
        && matches!(
            mp.get("agent")
                .and_then(|a| a.get("state"))
                .and_then(Value::as_str),
            Some("idle" | "done")
        )
    {
        let nid = n.get("id").and_then(Value::as_str).unwrap();
        update(root, |s| {
            request_of_mut(s, nid)?
                .as_object_mut()
                .unwrap()
                .insert("status".to_owned(), Value::String("planning".to_owned()));
            Ok(())
        })?;
        let instr = supervisor_instruction(root, Some(n))?;
        let expect = json!({
            "paneId": m.get("paneId"),
            "tabId": m.get("tabId"),
            "instanceId": inst,
            "projectDir": root.to_string_lossy().as_ref(),
            "name": m.get("name"),
        })
        .to_string();
        let mpane_id = m.get("paneId").and_then(Value::as_str).unwrap_or("");
        if let Err(e) = soda.run(&[
            "agent",
            "prompt",
            mpane_id,
            &instr,
            "--expect",
            &expect,
            "--wait",
            "--until",
            "working",
            "--until",
            "blocked",
            "--timeout",
            "15000",
        ]) {
            let err_code = e
                .code
                .clone()
                .unwrap_or_else(|| "sodactl_failed".to_owned());
            let _ = update(root, |s| {
                if let Ok(rm) = request_of_mut(s, nid) {
                    let robj = rm.as_object_mut().unwrap();
                    robj.insert("status".to_owned(), Value::String("attention".to_owned()));
                    robj.insert(
                        "error".to_owned(),
                        Value::String(
                            "監督への送信状態を確認してください。自動再送はしません。".to_owned(),
                        ),
                    );
                    robj.insert("errorCode".to_owned(), Value::String(err_code.clone()));
                }
                Ok(())
            });
            return Err(e);
        }
    }

    let Some(ref main_ref) = main else {
        return Ok(());
    };
    if main_ref.get("status").and_then(Value::as_str) != Some("ready") {
        return Ok(());
    }

    snap = soda.run(&["snapshot"])?;
    check_topology(&snap, root, workspace_id)?;
    if identity(&snap, workspace_id, Some(main_ref)).is_none() {
        return Err(StudioError::new("監督のメインパネルが変更されました"));
    }

    state = load(root)?;
    let starting_projects: Vec<Value> = state
        .get("projects")
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter(|p| {
                    p.get("assignment")
                        .and_then(|a| a.get("status"))
                        .and_then(Value::as_str)
                        == Some("starting")
                })
                .cloned()
                .collect()
        })
        .unwrap_or_default();

    for p in starting_projects {
        let a = p.get("assignment");
        if owner_alive_val(a) {
            continue;
        }
        let pid = p.get("id").and_then(Value::as_str).unwrap_or("");
        let pane = identity(&snap, workspace_id, a);
        let recovered_inst = pane
            .and_then(|q| q.get("agent"))
            .filter(|ag| {
                ag.get("name") == a.and_then(|x| x.get("name"))
                    && ag.get("kind") == a.and_then(|x| x.get("kind"))
            })
            .and_then(|ag| ag.get("instanceId"))
            .and_then(Value::as_str)
            .map(ToOwned::to_owned);
        update(root, |s| {
            let q = project_of_mut(s, pid)?;
            if let Some(aobj) = q.get_mut("assignment").and_then(Value::as_object_mut) {
                if let Some(inst) = recovered_inst {
                    aobj.insert("status".to_owned(), Value::String("submitted".to_owned()));
                    aobj.insert("instanceId".to_owned(), Value::String(inst));
                } else {
                    aobj.insert("status".to_owned(), Value::String("attention".to_owned()));
                    aobj.insert(
                        "error".to_owned(),
                        Value::String(
                            "前回の起動状態を確認してください。自動再送はしません。".to_owned(),
                        ),
                    );
                }
            }
            Ok(())
        })?;
    }

    state = load(root)?;
    let tab_ids: HashSet<String> = snap
        .get("tabs")
        .and_then(Value::as_array)
        .map(|tabs| {
            tabs.iter()
                .filter(|t| {
                    t.get("workspaceId")
                        .or_else(|| t.get("workspace_id"))
                        .and_then(Value::as_str)
                        == Some(workspace_id)
                })
                .filter_map(|t| t.get("id").and_then(Value::as_str).map(ToOwned::to_owned))
                .collect()
        })
        .unwrap_or_default();

    let main_pane_id = main_ref.get("paneId").and_then(Value::as_str);
    let panes_slice = snap
        .get("panes")
        .and_then(Value::as_array)
        .map(Vec::as_slice)
        .unwrap_or(&[]);

    let active = panes_slice
        .iter()
        .filter(|p| {
            p.get("tabId")
                .or_else(|| p.get("tab_id"))
                .and_then(Value::as_str)
                .is_some_and(|tid| tab_ids.contains(tid))
                && p.get("id").and_then(Value::as_str) != main_pane_id
                && p.get("virtual").and_then(Value::as_bool) != Some(true)
                && matches!(
                    p.get("agent")
                        .and_then(|a| a.get("state"))
                        .and_then(Value::as_str),
                    Some("working" | "blocked")
                )
        })
        .count();

    let projects_slice = state
        .get("projects")
        .and_then(Value::as_array)
        .map(Vec::as_slice)
        .unwrap_or(&[]);

    let reserved = projects_slice
        .iter()
        .filter(|p| {
            let a = p.get("assignment");
            let has_tab = a
                .and_then(|x| x.get("tabId"))
                .and_then(Value::as_str)
                .is_some();
            let status_match = matches!(
                a.and_then(|x| x.get("status")).and_then(Value::as_str),
                Some("starting" | "submitted")
            );
            let apane = a.and_then(|x| x.get("paneId")).and_then(Value::as_str);
            let already_active = panes_slice.iter().any(|q| {
                q.get("id").and_then(Value::as_str) == apane
                    && matches!(
                        q.get("agent")
                            .and_then(|ag| ag.get("state"))
                            .and_then(Value::as_str),
                        Some("working" | "blocked")
                    )
            });
            has_tab && status_match && !already_active
        })
        .count();

    let mem_bytes = match memory_fn {
        Some(f) => f(),
        None => memory_available(),
    };
    let max_conc = state
        .get("maxConcurrentVideos")
        .and_then(Value::as_u64)
        .unwrap_or(2);
    let mut slots = worker_capacity(mem_bytes, active + reserved, max_conc)?;
    let mut launched = 0usize;

    let mut queued: Vec<Value> = projects_slice
        .iter()
        .filter(|p| {
            p.get("assignment")
                .and_then(|a| a.get("status"))
                .and_then(Value::as_str)
                == Some("queued")
        })
        .cloned()
        .collect();
    queued.reverse();

    for p in queued {
        if slots == 0 {
            break;
        }
        slots -= 1;
        let pid = p.get("id").and_then(Value::as_str).unwrap_or("");
        let claimed = update(root, |s| {
            let limit = s
                .get("maxConcurrentVideos")
                .and_then(Value::as_u64)
                .unwrap_or(2) as usize;
            let q = project_of_mut(s, pid)?;
            if active + reserved + launched >= limit
                || q.get("assignment")
                    .and_then(|a| a.get("status"))
                    .and_then(Value::as_str)
                    != Some("queued")
            {
                return Ok(false);
            }
            if let Some(aobj) = q.get_mut("assignment").and_then(Value::as_object_mut) {
                aobj.insert("status".to_owned(), Value::String("starting".to_owned()));
                aobj.insert("ownerPid".to_owned(), json!(std::process::id()));
                aobj.insert("at".to_owned(), Value::String(now_iso()));
            }
            Ok(true)
        })?;
        if !claimed {
            continue;
        }
        launched += 1;

        let kind = p
            .get("assignment")
            .and_then(|a| a.get("kind"))
            .and_then(Value::as_str)
            .unwrap_or("codex");
        let label = p
            .get("tabLabel")
            .and_then(Value::as_str)
            .filter(|s| !s.is_empty())
            .map(ToOwned::to_owned)
            .unwrap_or_else(|| {
                p.get("title")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .chars()
                    .take(12)
                    .collect()
            });

        let mut binding: Option<Value> = None;
        let run_res: Result<()> = (|| {
            let task = write_task(root, pid)?;
            let (tid, pane_id) = create_tab(soda, workspace_id, &label)?;
            let mut b = json!({
                "tabId": tid,
                "paneId": pane_id,
                "kind": kind,
                "name": format!("studio-video-{}", &pid[..pid.len().min(8)]),
                "workspaceId": workspace_id,
                "status": "starting",
                "ownerPid": std::process::id(),
                "at": now_iso(),
            });
            binding = Some(b.clone());
            update(root, |s| {
                project_of_mut(s, pid)?
                    .as_object_mut()
                    .unwrap()
                    .insert("assignment".to_owned(), b.clone());
                Ok(())
            })?;

            let task_abs = root.join(&task);
            let prompt = format!(
                "制作指示 {} を読み、この動画だけを制作してください。",
                json!(task_abs.to_string_lossy().as_ref())
            );
            let agent = start_agent(soda, &b, kind, root, &prompt)?;
            let bobj = b.as_object_mut().unwrap();
            bobj.insert(
                "instanceId".to_owned(),
                agent.get("instanceId").cloned().unwrap_or(Value::Null),
            );
            bobj.insert("status".to_owned(), Value::String("submitted".to_owned()));
            binding = Some(b.clone());
            update(root, |s| {
                project_of_mut(s, pid)?
                    .as_object_mut()
                    .unwrap()
                    .insert("assignment".to_owned(), b.clone());
                Ok(())
            })?;

            let post_snap = soda.run(&["snapshot"])?;
            capture_sessions(root, &post_snap, workspace_id)?;
            if let Some(mpid) = main_pane_id
                && let Err(e) = soda.run(&[
                    "graph",
                    "link",
                    "add",
                    &pane_id,
                    mpid,
                    "--kind",
                    "supervise",
                ])
            {
                let _ = update(root, |s| {
                    if let Some(aobj) = project_of_mut(s, pid)?
                        .get_mut("assignment")
                        .and_then(Value::as_object_mut)
                    {
                        aobj.insert(
                            "supervisionError".to_owned(),
                            Value::String(e.message.clone()),
                        );
                    }
                    Ok(())
                });
            }
            Ok(())
        })();

        if let Err(e) = run_res {
            let _ = update(root, |s| {
                let q = project_of_mut(s, pid)?;
                let mut merged = q.get("assignment").cloned().unwrap_or_else(|| json!({}));
                if let Some(ref b) = binding
                    && let (Some(mobj), Some(bobj)) = (merged.as_object_mut(), b.as_object())
                {
                    for (k, v) in bobj {
                        mobj.insert(k.clone(), v.clone());
                    }
                }
                let mobj = merged.as_object_mut().unwrap();
                mobj.insert("status".to_owned(), Value::String("attention".to_owned()));
                mobj.insert(
                    "error".to_owned(),
                    Value::String("起動状態を確認してください。自動再送はしません。".to_owned()),
                );
                mobj.insert("at".to_owned(), Value::String(now_iso()));
                q.as_object_mut()
                    .unwrap()
                    .insert("assignment".to_owned(), merged);
                Ok(())
            });
            return Err(e);
        }
    }

    Ok(())
}

pub fn read_plan_file(path: &Path) -> Result<Value> {
    let st = fs::symlink_metadata(path)?;
    if !st.is_file() || st.len() > 65536 {
        return Err(StudioError::new(
            "企画JSONは64KiB以下の通常ファイルを指定してください",
        ));
    }
    let text = fs::read_to_string(path)?;
    Ok(serde_json::from_str(&text)?)
}

pub fn bind_supervisor(
    root: &Path,
    workspace_id: &str,
    pane_id: &str,
    soda: &dyn SodaRunner,
) -> Result<Value> {
    let snap = soda.run(&["snapshot"])?;
    check_topology(&snap, root, workspace_id)?;
    let pane = snap.get("panes").and_then(Value::as_array).and_then(|arr| {
        arr.iter().find(|p| {
            p.get("id").and_then(Value::as_str) == Some(pane_id)
                && p.get("virtual").and_then(Value::as_bool) != Some(true)
        })
    });
    let pane_tab = pane
        .and_then(|p| p.get("tabId").or_else(|| p.get("tab_id")))
        .and_then(Value::as_str);
    let tab = snap.get("tabs").and_then(Value::as_array).and_then(|arr| {
        arr.iter().find(|t| {
            t.get("id").and_then(Value::as_str) == pane_tab
                && t.get("workspaceId")
                    .or_else(|| t.get("workspace_id"))
                    .and_then(Value::as_str)
                    == Some(workspace_id)
        })
    });
    let pane_inst = pane
        .and_then(|p| p.get("agent"))
        .and_then(|a| a.get("instanceId"))
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty());
    let (Some(tab), Some(pane_inst)) = (tab, pane_inst) else {
        return Err(StudioError::new(
            "動画PJ内の実エージェントパネルを選んでください",
        ));
    };
    let tab_id = tab.get("id").and_then(Value::as_str).unwrap();

    let state = load(root)?;
    let is_worker_tab = state
        .get("projects")
        .and_then(Value::as_array)
        .is_some_and(|arr| {
            arr.iter().any(|p| {
                let a = p.get("assignment");
                a.and_then(|x| x.get("paneId")).and_then(Value::as_str) == Some(pane_id)
                    || a.and_then(|x| x.get("tabId")).and_then(Value::as_str) == Some(tab_id)
            })
        });
    if is_worker_tab {
        return Err(StudioError::new("動画担当のタブは監督に指定できません"));
    }

    let mut agent = soda
        .run(&["agent", "get", pane_id])?
        .get("agent")
        .cloned()
        .ok_or_else(|| {
            StudioError::new("監督エージェントが入れ替わりました。選び直してください")
        })?;
    if agent.get("instanceId").and_then(Value::as_str) != Some(pane_inst)
        || agent.get("paneId").and_then(Value::as_str) != Some(pane_id)
        || agent.get("tabId").and_then(Value::as_str) != Some(tab_id)
    {
        return Err(StudioError::new(
            "監督エージェントが入れ替わりました。選び直してください",
        ));
    }

    if agent
        .get("name")
        .and_then(Value::as_str)
        .is_none_or(str::is_empty)
    {
        let name = format!("studio-main-{}", &Uuid::new_v4().to_string()[..8]);
        soda.run(&["agent", "rename", pane_id, &name])?;
        agent = soda
            .run(&["agent", "get", &name])?
            .get("agent")
            .cloned()
            .ok_or_else(|| {
                StudioError::new("監督エージェントが入れ替わりました。選び直してください")
            })?;
        if agent.get("name").and_then(Value::as_str) != Some(&name)
            || agent.get("instanceId").and_then(Value::as_str) != Some(pane_inst)
            || agent.get("paneId").and_then(Value::as_str) != Some(pane_id)
            || agent.get("tabId").and_then(Value::as_str) != Some(tab_id)
        {
            return Err(StudioError::new(
                "監督エージェントが入れ替わりました。選び直してください",
            ));
        }
    }

    update(root, |s| {
        let conflict = s
            .get("projects")
            .and_then(Value::as_array)
            .is_some_and(|arr| {
                arr.iter().any(|p| {
                    let a = p.get("assignment");
                    a.and_then(|x| x.get("paneId")).and_then(Value::as_str) == Some(pane_id)
                        || a.and_then(|x| x.get("tabId")).and_then(Value::as_str) == Some(tab_id)
                })
            });
        if conflict {
            return Err(StudioError::new("動画担当のタブは監督に指定できません"));
        }
        let binding = json!({
            "paneId": pane_id,
            "tabId": tab_id,
            "workspaceId": workspace_id,
            "kind": agent.get("kind"),
            "name": agent.get("name"),
            "instanceId": agent.get("instanceId"),
            "status": "ready",
            "at": now_iso(),
        });
        let changed = s
            .get("supervisor")
            .and_then(|sup| sup.get("paneId"))
            .and_then(Value::as_str)
            != Some(pane_id)
            || s.get("supervisor")
                .and_then(|sup| sup.get("instanceId"))
                .and_then(Value::as_str)
                != agent.get("instanceId").and_then(Value::as_str);
        let sobj = s.as_object_mut().unwrap();
        if changed {
            sobj.remove("supervisorSession");
        }
        sobj.insert("supervisor".to_owned(), binding.clone());
        if let Some(launch) = sobj
            .get_mut("supervisorLaunch")
            .and_then(Value::as_object_mut)
            && launch.get("paneId").and_then(Value::as_str) == Some(pane_id)
        {
            launch.insert("status".to_owned(), Value::String("submitted".to_owned()));
        }
        Ok(binding)
    })
}

pub fn confirm_worker(
    root: &Path,
    workspace_id: &str,
    id: &str,
    soda: &dyn SodaRunner,
) -> Result<Value> {
    let state = load(root)?;
    let p = project_of(&state, id)?;
    let a = p.get("assignment");
    if a.and_then(|x| x.get("status")).and_then(Value::as_str) != Some("attention") {
        return Err(StudioError::new("起動確認が必要な担当ではありません"));
    }
    let snap = soda.run(&["snapshot"])?;
    check_topology(&snap, root, workspace_id)?;
    let pane = identity(&snap, workspace_id, a);
    let ag = pane.and_then(|q| q.get("agent"));
    let inst = ag
        .and_then(|x| x.get("instanceId"))
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty());
    let sup_pane = state
        .get("supervisor")
        .and_then(|s| s.get("paneId"))
        .and_then(Value::as_str);
    if inst.is_none()
        || ag.and_then(|x| x.get("name")) != a.and_then(|x| x.get("name"))
        || ag.and_then(|x| x.get("kind")) != a.and_then(|x| x.get("kind"))
        || pane.and_then(|q| q.get("id")).and_then(Value::as_str) == sup_pane
    {
        return Err(StudioError::new(
            "起動済みの担当エージェントが確認できません",
        ));
    }
    let inst_str = inst.unwrap().to_owned();
    update(root, |s| {
        let q = project_of_mut(s, id)?;
        if let Some(aobj) = q.get_mut("assignment").and_then(Value::as_object_mut) {
            aobj.insert("status".to_owned(), Value::String("submitted".to_owned()));
            aobj.insert("instanceId".to_owned(), Value::String(inst_str));
            aobj.remove("error");
        }
        Ok(q.clone())
    })
}
