use crate::model::{load, metadata_dir, project_of, project_of_mut, update};
use crate::operation_state::{operation_block, snapshot_workers};
use crate::requests::{SodaRunner, memory_available, worker_capacity, worker_launches};
use crate::series::is_mv;
use crate::sessions::capture_sessions;
use crate::{
    Result, StudioError, is_uuid_ci, now_iso, pid_alive, write_atomic, write_new_file_0600,
};
use serde_json::{Value, json};
use std::collections::HashSet;
use std::fs;
use std::path::Path;
use std::sync::{Mutex, OnceLock};
use std::thread;
use std::time::Duration;

static PENDING: OnceLock<Mutex<HashSet<String>>> = OnceLock::new();

fn pending() -> &'static Mutex<HashSet<String>> {
    PENDING.get_or_init(|| Mutex::new(HashSet::new()))
}

pub fn instruction_history(root: &Path, id: &str) -> Result<Vec<Value>> {
    let path = metadata_dir(root, id)?.join("instructions.json");
    let raw = match fs::read_to_string(&path) {
        Ok(r) => r,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(e.into()),
    };
    if raw.len() > 1024 * 1024 {
        return Err(StudioError::new("指示履歴が大きすぎます"));
    }
    let parsed: Value = serde_json::from_str(&raw)?;
    let rows = parsed
        .as_array()
        .ok_or_else(|| StudioError::new("指示履歴が不正です"))?;
    Ok(rows.clone())
}

fn record_instruction(
    root: &Path,
    id: &str,
    receipt: &Value,
    claim: bool,
    expected: Option<&Value>,
) -> Result<Value> {
    update(root, |s| {
        let p = project_of_mut(s, id)?;
        let mut rows = instruction_history(root, id)?;
        let rid = receipt.get("id").and_then(Value::as_str).unwrap_or("");
        if claim {
            let current_last = p.get("lastInstruction");
            let same = match (current_last, expected) {
                (None, None) | (Some(Value::Null), None) | (None, Some(Value::Null)) => true,
                (Some(a), Some(b)) => a == b,
                _ => false,
            };
            if !same {
                return Err(StudioError::new(
                    "指示の状態が変わりました。再確認してください",
                ));
            }
            if p.get("job")
                .and_then(|j| j.get("status"))
                .and_then(Value::as_str)
                == Some("working")
            {
                return Err(StudioError::new("この動画の制作ジョブを実行中です"));
            }
            if matches!(
                current_last
                    .and_then(|l| l.get("status"))
                    .and_then(Value::as_str),
                Some("sending" | "resuming")
            ) && current_last
                .and_then(|l| l.get("ownerPid"))
                .and_then(Value::as_i64)
                .is_some_and(|pid| pid > 0 && pid_alive(pid as i32))
            {
                return Err(StudioError::new("この制作への指示を送信中です"));
            }
        }

        if let Some(existing) = rows
            .iter_mut()
            .find(|r| r.get("id").and_then(Value::as_str) == Some(rid))
        {
            if let (Some(eobj), Some(robj)) = (existing.as_object_mut(), receipt.as_object()) {
                for (k, v) in robj {
                    eobj.insert(k.clone(), v.clone());
                }
            }
        } else {
            rows.push(receipt.clone());
        }

        while rows.len() > 100 {
            rows.remove(0);
        }
        while rows.len() > 1
            && serde_json::to_string(&rows).map(|s| s.len()).unwrap_or(0) > 900 * 1024
        {
            rows.remove(0);
        }

        let path = metadata_dir(root, id)?.join("instructions.json");
        let text = format!("{}\n", serde_json::to_string_pretty(&rows)?);
        write_atomic(&path, text.as_bytes())?;

        let last = json!({
            "id": rid,
            "status": receipt.get("status"),
            "at": receipt.get("at"),
            "error": receipt.get("error").and_then(Value::as_str).unwrap_or(""),
            "ownerPid": receipt.get("ownerPid"),
        });
        let pobj = p.as_object_mut().unwrap();
        pobj.insert("lastInstruction".to_owned(), last);
        pobj.insert("updatedAt".to_owned(), Value::String(now_iso()));

        Ok(rows
            .into_iter()
            .find(|r| r.get("id").and_then(Value::as_str) == Some(rid))
            .unwrap_or_else(|| receipt.clone()))
    })
}

pub struct PostInstructionOptions<'a> {
    pub soda: &'a dyn SodaRunner,
    pub memory: &'a dyn Fn() -> u64,
    pub resume_only: bool,
}

impl<'a> PostInstructionOptions<'a> {
    pub fn new(soda: &'a dyn SodaRunner) -> Self {
        Self {
            soda,
            memory: &memory_available,
            resume_only: false,
        }
    }
}

pub fn post_instruction(
    root: &Path,
    mut workspace_id: String,
    id: &str,
    text: &str,
    request_id: &str,
    opts: PostInstructionOptions<'_>,
) -> Result<Value> {
    if text.trim().is_empty() || text.chars().count() > 6000 || text.contains('\0') {
        return Err(StudioError::new("指示は1〜6000文字で入力してください"));
    }
    if !is_uuid_ci(request_id) {
        return Err(StudioError::new("指示IDが不正です"));
    }
    let key = format!("{}:{id}", root.display());
    {
        let mut guard = pending().lock().unwrap();
        if !guard.insert(key.clone()) {
            return Err(StudioError::new("この制作への指示を送信中です"));
        }
    }

    let mut receipt = json!({
        "id": request_id,
        "text": text,
        "status": "sending",
        "at": now_iso(),
        "ownerPid": std::process::id(),
    });
    let mut attempted = false;
    let mut registered = false;
    let mut resuming = false;
    let mut launch_held = false;

    let res = (|| -> Result<Value> {
        if let Some(old) = instruction_history(root, id)?
            .into_iter()
            .find(|r| r.get("id").and_then(Value::as_str) == Some(request_id))
        {
            return Ok(old);
        }
        let original = project_of(&load(root)?, id)?.clone();
        let mut snap = opts.soda.run(&["snapshot"])?;
        let reason = operation_block(&original, &snapshot_workers(&snap));
        if !reason.is_empty() {
            return Err(StudioError::new(reason));
        }
        record_instruction(root, id, &receipt, true, original.get("lastInstruction"))?;
        registered = true;

        if let Some(ws) = original
            .get("assignment")
            .and_then(|a| a.get("workspaceId"))
            .and_then(Value::as_str)
            .or_else(|| {
                original
                    .get("agentSession")
                    .and_then(|s| s.get("workspaceId"))
                    .and_then(Value::as_str)
            })
        {
            workspace_id = ws.to_owned();
        }
        let root_str = root.to_string_lossy();
        let ws_ok = snap
            .get("workspaces")
            .and_then(Value::as_array)
            .is_some_and(|arr| {
                arr.iter().any(|w| {
                    w.get("id").and_then(Value::as_str) == Some(&workspace_id)
                        && w.get("projectDir")
                            .or_else(|| w.get("project_dir"))
                            .and_then(Value::as_str)
                            == Some(root_str.as_ref())
                })
            });
        if !ws_ok {
            return Err(StudioError::new("制作のワークスペースを確認してください"));
        }

        capture_sessions(root, &snap, &workspace_id)?;
        let state = load(root)?;
        let p = project_of(&state, id)?.clone();
        let mut a = p.get("assignment").cloned().unwrap_or_else(|| json!({}));

        if let Some(sup) = state.get("supervisor").filter(|v| v.is_object()) {
            let a_pane = a.get("paneId").and_then(Value::as_str);
            let a_tab = a.get("tabId").and_then(Value::as_str);
            let sup_pane = sup.get("paneId").and_then(Value::as_str);
            let sup_tab = sup.get("tabId").and_then(Value::as_str);
            if (a_pane.is_some() && a_pane == sup_pane) || (a_tab.is_some() && a_tab == sup_tab) {
                return Err(StudioError::new(
                    "監督のパネルへ制作指示を送ることはできません",
                ));
            }
        }
        if matches!(
            a.get("status").and_then(Value::as_str),
            Some("queued" | "starting")
        ) {
            return Err(StudioError::new(
                "担当の起動準備中です。起動後に送信してください",
            ));
        }

        let a_pane = a.get("paneId").and_then(Value::as_str);
        let a_tab = a.get("tabId").and_then(Value::as_str);
        let pane = snap
            .get("panes")
            .and_then(Value::as_array)
            .and_then(|arr| {
                arr.iter().find(|q| {
                    q.get("id").and_then(Value::as_str) == a_pane
                        && q.get("virtual").and_then(Value::as_bool) != Some(true)
                })
            })
            .cloned();
        let tab = snap
            .get("tabs")
            .and_then(Value::as_array)
            .and_then(|arr| {
                arr.iter().find(|t| {
                    t.get("id").and_then(Value::as_str) == a_tab
                        && t.get("workspaceId")
                            .or_else(|| t.get("workspace_id"))
                            .and_then(Value::as_str)
                            == Some(&workspace_id)
                })
            })
            .cloned();

        if let Some(ref pn) = pane {
            let tid = tab
                .as_ref()
                .and_then(|t| t.get("id"))
                .and_then(Value::as_str);
            if tid.is_none()
                || pn
                    .get("tabId")
                    .or_else(|| pn.get("tab_id"))
                    .and_then(Value::as_str)
                    != tid
            {
                return Err(StudioError::new("担当のタブが変更されています"));
            }
        }

        if let Some(ref pn) = pane
            && let Some(ag) = pn.get("agent").filter(|v| v.is_object())
        {
            if let Some(exp) = a.get("expectedSessionId").and_then(Value::as_str)
                && pn
                    .get("agentSession")
                    .and_then(|s| s.get("sessionId"))
                    .and_then(Value::as_str)
                    != Some(exp)
            {
                return Err(StudioError::new(
                    "記録した会話と担当のセッションが一致しません",
                ));
            }
            if ag.get("instanceId") != a.get("instanceId")
                || ag.get("kind") != a.get("kind")
                || ag.get("name") != a.get("name")
            {
                return Err(StudioError::new("担当エージェントが入れ替わっています"));
            }
        } else {
            let ref_opt = p.get("agentSession").filter(|v| v.is_object());
            let ref_valid = ref_opt.is_some_and(|r| {
                let rk = r.get("kind").and_then(Value::as_str);
                rk == a.get("kind").and_then(Value::as_str)
                    && matches!(rk, Some("codex" | "claude"))
                    && r.get("sessionId")
                        .and_then(Value::as_str)
                        .is_some_and(is_uuid_ci)
            });

            if !ref_valid {
                // Delegate to supervisor
                let sup = state.get("supervisor").filter(|v| v.is_object());
                let sup_ws = sup
                    .and_then(|s| s.get("workspaceId"))
                    .and_then(Value::as_str);
                let sup_tab_id = sup.and_then(|s| s.get("tabId")).and_then(Value::as_str);
                let sup_pane_id = sup.and_then(|s| s.get("paneId")).and_then(Value::as_str);
                let sup_tab = snap.get("tabs").and_then(Value::as_array).and_then(|arr| {
                    arr.iter().find(|t| {
                        t.get("id").and_then(Value::as_str) == sup_tab_id
                            && t.get("workspaceId")
                                .or_else(|| t.get("workspace_id"))
                                .and_then(Value::as_str)
                                == sup_ws
                    })
                });
                let sup_pane = snap.get("panes").and_then(Value::as_array).and_then(|arr| {
                    arr.iter().find(|q| {
                        q.get("id").and_then(Value::as_str) == sup_pane_id
                            && q.get("virtual").and_then(Value::as_bool) != Some(true)
                            && q.get("tabId")
                                .or_else(|| q.get("tab_id"))
                                .and_then(Value::as_str)
                                == sup_tab.and_then(|t| t.get("id")).and_then(Value::as_str)
                    })
                });
                let sup_ws_ok = snap
                    .get("workspaces")
                    .and_then(Value::as_array)
                    .is_some_and(|arr| {
                        arr.iter().any(|w| {
                            w.get("id").and_then(Value::as_str) == sup_ws
                                && w.get("projectDir")
                                    .or_else(|| w.get("project_dir"))
                                    .and_then(Value::as_str)
                                    == Some(root_str.as_ref())
                        })
                    });

                let Some(sup) = sup else {
                    return Err(StudioError::new(
                        "会話IDが未記録で、依頼できる監督がいません。設定画面で監督を起動・設定してください",
                    ));
                };
                if sup.get("status").and_then(Value::as_str) != Some("ready")
                    || !sup_ws_ok
                    || sup_tab.is_none()
                    || sup_pane
                        .and_then(|q| q.get("agent"))
                        .is_none_or(Value::is_null)
                {
                    return Err(StudioError::new(
                        "会話IDが未記録で、依頼できる監督がいません。設定画面で監督を起動・設定してください",
                    ));
                }
                let sp_ag = sup_pane.unwrap().get("agent").unwrap();
                if sp_ag.get("instanceId") != sup.get("instanceId")
                    || sp_ag.get("name") != sup.get("name")
                    || sp_ag.get("kind") != sup.get("kind")
                {
                    return Err(StudioError::new(
                        "監督エージェントが変更されています。設定を確認してください",
                    ));
                }
                let sup_name = sup.get("name").and_then(Value::as_str).unwrap_or("");
                let ag = opts
                    .soda
                    .run(&["agent", "get", sup_name])?
                    .get("agent")
                    .cloned()
                    .ok_or_else(|| {
                        StudioError::new(
                            "監督エージェントが変更されています。設定を確認してください",
                        )
                    })?;
                if ag.get("instanceId") != sup.get("instanceId")
                    || ag.get("paneId") != sup.get("paneId")
                    || ag.get("tabId") != sup.get("tabId")
                    || ag.get("kind") != sup.get("kind")
                {
                    return Err(StudioError::new(
                        "監督エージェントが変更されています。設定を確認してください",
                    ));
                }
                if opts.resume_only {
                    receipt
                        .as_object_mut()
                        .unwrap()
                        .insert("status".to_owned(), Value::String("resumed".to_owned()));
                    receipt
                        .as_object_mut()
                        .unwrap()
                        .insert("at".to_owned(), Value::String(now_iso()));
                    record_instruction(root, id, &receipt, false, None)?;
                    return Ok(receipt.clone());
                }
                if ag.get("state").and_then(Value::as_str) == Some("blocked") {
                    return Err(StudioError::new(
                        "監督が入力待ちです。監督パネルの質問に回答してから送信してください",
                    ));
                }

                let mdir = metadata_dir(root, id)?;
                let task_md = mdir.join("task.md");
                let doc_ref = if is_mv(&p) {
                    "docs/MV_PRODUCTION.mdとdocs/briefs/series/mv.md"
                } else {
                    "yukkuri-kaisetsuのSKILL.md"
                };
                let max_conc = state
                    .get("maxConcurrentVideos")
                    .and_then(Value::as_u64)
                    .unwrap_or(2);
                let handoff = format!(
                    "既存制作の担当が閉じており、利用可能な会話IDが未記録のため再開できません。別エージェントを呼び出して、次の追加指示に従わせてください。新規動画PJを登録せず、この既存制作を継続してください。\n制作ID: {id}\n制作名: {}\nPJ: {}\n制作情報: {}\n制作指示: {}\n指示受付ID: {request_id}\n\nPJのAGENTS.md、既存成果物、制作指示、{doc_ref}を確認し、工程ごとのエージェント分離に従ってください。1動画1タブとし、既存の動画専用タブを優先し、必要なら動画略称のタブを使ってください。監督のメインタブ・パネルは保持してください。並列数の設定（{max_conc}）と空きメモリを確認して起動してください。既存の台本・素材・進捗を引き継ぎ、追加指示に必要な範囲を作業してください。\n\nユーザーの追加指示（原文）:\n{text}",
                    json!(p.get("title").and_then(Value::as_str).unwrap_or("")),
                    json!(root_str.as_ref()),
                    p,
                    json!(task_md.to_string_lossy().as_ref()),
                );
                let handoff_path = mdir.join(format!("instruction-{request_id}.md"));
                write_new_file_0600(&handoff_path, format!("{handoff}\n").as_bytes())?;
                let robj = receipt.as_object_mut().unwrap();
                robj.insert(
                    "recipient".to_owned(),
                    Value::String("supervisor".to_owned()),
                );
                robj.insert(
                    "supervisor".to_owned(),
                    json!({
                        "paneId": sup.get("paneId"),
                        "tabId": sup.get("tabId"),
                        "instanceId": sup.get("instanceId"),
                        "name": sup.get("name"),
                    }),
                );
                robj.insert("handoff".to_owned(), Value::String(handoff));
                robj.insert(
                    "handoffPath".to_owned(),
                    Value::String(handoff_path.to_string_lossy().into_owned()),
                );
                record_instruction(root, id, &receipt, false, None)?;
                attempted = true;

                let expect = json!({
                    "paneId": sup.get("paneId"),
                    "tabId": sup.get("tabId"),
                    "instanceId": sup.get("instanceId"),
                    "projectDir": root_str.as_ref(),
                    "name": sup.get("name"),
                })
                .to_string();
                let prompt = format!(
                    "既存制作の追加指示です。次のUTF-8ファイルを読み、別エージェントを呼び出して指示に従わせてください。\n{}",
                    json!(handoff_path.to_string_lossy().as_ref())
                );
                opts.soda.run(&[
                    "agent",
                    "prompt",
                    sup_pane_id.unwrap_or(""),
                    &prompt,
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
                let robj = receipt.as_object_mut().unwrap();
                robj.insert("status".to_owned(), Value::String("delegated".to_owned()));
                robj.insert("at".to_owned(), Value::String(now_iso()));
                record_instruction(root, id, &receipt, false, None)?;
                return Ok(receipt.clone());
            }

            // Resume recorded session
            {
                let mut guard = worker_launches().lock().unwrap();
                if !guard.insert(root.to_path_buf()) {
                    return Err(StudioError::new(
                        "別の担当を起動中です。準備が終わってから送信してください",
                    ));
                }
                launch_held = true;
            }

            let tabs_set: HashSet<String> = snap
                .get("tabs")
                .and_then(Value::as_array)
                .map(|arr| {
                    arr.iter()
                        .filter(|t| {
                            t.get("workspaceId")
                                .or_else(|| t.get("workspace_id"))
                                .and_then(Value::as_str)
                                == Some(&workspace_id)
                        })
                        .filter_map(|t| t.get("id").and_then(Value::as_str).map(ToOwned::to_owned))
                        .collect()
                })
                .unwrap_or_default();
            let sup_pane = state
                .get("supervisor")
                .and_then(|s| s.get("paneId"))
                .and_then(Value::as_str);
            let panes_slice = snap
                .get("panes")
                .and_then(Value::as_array)
                .map(Vec::as_slice)
                .unwrap_or(&[]);
            let active = panes_slice
                .iter()
                .filter(|q| {
                    q.get("tabId")
                        .or_else(|| q.get("tab_id"))
                        .and_then(Value::as_str)
                        .is_some_and(|tid| tabs_set.contains(tid))
                        && q.get("id").and_then(Value::as_str) != sup_pane
                        && matches!(
                            q.get("agent")
                                .and_then(|ag| ag.get("state"))
                                .and_then(Value::as_str),
                            Some("working" | "blocked")
                        )
                })
                .count();
            let reserved = state
                .get("projects")
                .and_then(Value::as_array)
                .map(|arr| {
                    arr.iter()
                        .filter(|q| {
                            q.get("id").and_then(Value::as_str) != Some(id)
                                && matches!(
                                    q.get("assignment")
                                        .and_then(|x| x.get("status"))
                                        .and_then(Value::as_str),
                                    Some("starting" | "submitted")
                                )
                                && q.get("assignment")
                                    .and_then(|x| x.get("tabId"))
                                    .and_then(Value::as_str)
                                    .is_some()
                                && !panes_slice.iter().any(|x| {
                                    x.get("id").and_then(Value::as_str)
                                        == q.get("assignment")
                                            .and_then(|a| a.get("paneId"))
                                            .and_then(Value::as_str)
                                        && matches!(
                                            x.get("agent")
                                                .and_then(|ag| ag.get("state"))
                                                .and_then(Value::as_str),
                                            Some("working" | "blocked")
                                        )
                                })
                        })
                        .count()
                })
                .unwrap_or(0);
            let max_conc = state
                .get("maxConcurrentVideos")
                .and_then(Value::as_u64)
                .unwrap_or(2);
            if worker_capacity((opts.memory)(), active + reserved, max_conc)? < 1 {
                return Err(StudioError::new(
                    "並列数または空きメモリの上限に達しています。余裕ができてから送信してください",
                ));
            }

            resuming = true;
            receipt
                .as_object_mut()
                .unwrap()
                .insert("status".to_owned(), Value::String("resuming".to_owned()));
            record_instruction(root, id, &receipt, false, None)?;

            let next_pane_id = if let Some(ref t) = tab {
                let tid = t.get("id").and_then(Value::as_str).unwrap();
                let sup_tid = state
                    .get("supervisor")
                    .and_then(|s| s.get("tabId"))
                    .and_then(Value::as_str);
                let shared_tab =
                    state
                        .get("projects")
                        .and_then(Value::as_array)
                        .is_some_and(|arr| {
                            arr.iter().any(|q| {
                                q.get("id").and_then(Value::as_str) != Some(id)
                                    && q.get("assignment")
                                        .and_then(|x| x.get("tabId"))
                                        .and_then(Value::as_str)
                                        == Some(tid)
                            })
                        });
                if sup_tid == Some(tid) || shared_tab {
                    return Err(StudioError::new("この制作専用のタブではありません"));
                }
                if let Some(ref pn) = pane {
                    pn.get("id").and_then(Value::as_str).unwrap().to_owned()
                } else if let Some(empty) = panes_slice.iter().find(|q| {
                    q.get("tabId")
                        .or_else(|| q.get("tab_id"))
                        .and_then(Value::as_str)
                        == Some(tid)
                        && q.get("virtual").and_then(Value::as_bool) != Some(true)
                        && q.get("agent").is_none_or(Value::is_null)
                }) {
                    empty.get("id").and_then(Value::as_str).unwrap().to_owned()
                } else {
                    let anchor = panes_slice
                        .iter()
                        .find(|q| {
                            q.get("tabId")
                                .or_else(|| q.get("tab_id"))
                                .and_then(Value::as_str)
                                == Some(tid)
                                && q.get("virtual").and_then(Value::as_bool) != Some(true)
                        })
                        .ok_or_else(|| StudioError::new("制作タブのパネルを確認できません"))?;
                    let anchor_id = anchor.get("id").and_then(Value::as_str).unwrap();
                    let made =
                        opts.soda
                            .run(&["pane", "split", anchor_id, "--direction", "right"])?;
                    let mp = made.get("pane");
                    let mpid = mp.and_then(|x| x.get("id")).and_then(Value::as_str);
                    let mtid = mp.and_then(|x| x.get("tabId")).and_then(Value::as_str);
                    let mvirt = mp.and_then(|x| x.get("virtual")).and_then(Value::as_bool);
                    match mpid {
                        Some(pid_str) if mtid == Some(tid) && mvirt != Some(true) => {
                            pid_str.to_owned()
                        }
                        _ => return Err(StudioError::new("新しい制作パネルを確認できません")),
                    }
                }
            } else {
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
                let made = opts.soda.run(&[
                    "tab",
                    "create",
                    "--workspace",
                    &workspace_id,
                    "--label",
                    &label,
                ])?;
                let mt = made.get("tab");
                let mp = made.get("pane");
                let tid = mt.and_then(|x| x.get("id")).and_then(Value::as_str);
                let tws = mt
                    .and_then(|x| x.get("workspaceId"))
                    .and_then(Value::as_str);
                let pid_str = mp.and_then(|x| x.get("id")).and_then(Value::as_str);
                let ptid = mp.and_then(|x| x.get("tabId")).and_then(Value::as_str);
                let pvirt = mp.and_then(|x| x.get("virtual")).and_then(Value::as_bool);
                match (tid, pid_str) {
                    (Some(tid), Some(pid_str))
                        if tws == Some(&workspace_id)
                            && ptid == Some(tid)
                            && pvirt != Some(true) =>
                    {
                        a.as_object_mut()
                            .unwrap()
                            .insert("tabId".to_owned(), Value::String(tid.to_owned()));
                        a.as_object_mut()
                            .unwrap()
                            .insert("paneId".to_owned(), Value::String(pid_str.to_owned()));
                        pid_str.to_owned()
                    }
                    _ => return Err(StudioError::new("新しい制作タブを確認できません")),
                }
            };

            let ref_obj = ref_opt.unwrap();
            let ref_kind = ref_obj.get("kind").and_then(Value::as_str).unwrap();
            let ref_sid = ref_obj.get("sessionId").and_then(Value::as_str).unwrap();
            let agent_name = format!("studio-video-{}", &id[..id.len().min(8)]);
            let aobj = a.as_object_mut().unwrap();
            aobj.insert("paneId".to_owned(), Value::String(next_pane_id.clone()));
            aobj.insert(
                "workspaceId".to_owned(),
                Value::String(workspace_id.clone()),
            );
            aobj.insert("kind".to_owned(), Value::String(ref_kind.to_owned()));
            aobj.insert("name".to_owned(), Value::String(agent_name.clone()));
            aobj.insert("status".to_owned(), Value::String("starting".to_owned()));
            aobj.insert("ownerPid".to_owned(), json!(std::process::id()));
            aobj.insert(
                "expectedSessionId".to_owned(),
                Value::String(ref_sid.to_owned()),
            );
            aobj.insert("at".to_owned(), Value::String(now_iso()));
            update(root, |s| {
                project_of_mut(s, id)?
                    .as_object_mut()
                    .unwrap()
                    .insert("assignment".to_owned(), a.clone());
                Ok(())
            })?;

            if ref_kind == "codex" {
                opts.soda.run(&[
                    "agent",
                    "start",
                    &agent_name,
                    "--kind",
                    ref_kind,
                    "--pane",
                    &next_pane_id,
                    "--timeout",
                    "30000",
                    "--",
                    "resume",
                    ref_sid,
                    "-C",
                    &root_str,
                ])?;
            } else {
                opts.soda.run(&[
                    "agent",
                    "start",
                    &agent_name,
                    "--kind",
                    ref_kind,
                    "--pane",
                    &next_pane_id,
                    "--timeout",
                    "30000",
                    "--",
                    "--resume",
                    ref_sid,
                    "--add-dir",
                    &root_str,
                ])?;
            }

            let ag = opts
                .soda
                .run(&["agent", "get", &agent_name])?
                .get("agent")
                .cloned()
                .ok_or_else(|| StudioError::new("再開した担当を確認できません"))?;
            let tab_id_val = a.get("tabId").and_then(Value::as_str);
            if ag.get("paneId").and_then(Value::as_str) != Some(&next_pane_id)
                || ag.get("tabId").and_then(Value::as_str) != tab_id_val
                || ag.get("kind").and_then(Value::as_str) != Some(ref_kind)
                || ag
                    .get("instanceId")
                    .and_then(Value::as_str)
                    .is_none_or(str::is_empty)
            {
                return Err(StudioError::new("再開した担当を確認できません"));
            }
            let aobj = a.as_object_mut().unwrap();
            aobj.insert(
                "instanceId".to_owned(),
                ag.get("instanceId").cloned().unwrap(),
            );
            aobj.insert("status".to_owned(), Value::String("submitted".to_owned()));
            update(root, |s| {
                project_of_mut(s, id)?
                    .as_object_mut()
                    .unwrap()
                    .insert("assignment".to_owned(), a.clone());
                Ok(())
            })?;

            snap = opts.soda.run(&["snapshot"])?;
            let mut session = snap
                .get("panes")
                .and_then(Value::as_array)
                .and_then(|arr| {
                    arr.iter()
                        .find(|q| q.get("id").and_then(Value::as_str) == Some(&next_pane_id))
                })
                .and_then(|q| q.get("agentSession"))
                .cloned();
            for _ in 0..12 {
                if session.is_some() {
                    break;
                }
                thread::sleep(Duration::from_millis(250));
                snap = opts.soda.run(&["snapshot"])?;
                session = snap
                    .get("panes")
                    .and_then(Value::as_array)
                    .and_then(|arr| {
                        arr.iter()
                            .find(|q| q.get("id").and_then(Value::as_str) == Some(&next_pane_id))
                    })
                    .and_then(|q| q.get("agentSession"))
                    .cloned();
            }
            if session
                .as_ref()
                .and_then(|s| s.get("sessionId"))
                .and_then(Value::as_str)
                != Some(ref_sid)
                || session
                    .as_ref()
                    .and_then(|s| s.get("kind"))
                    .and_then(Value::as_str)
                    != Some(ref_kind)
            {
                return Err(StudioError::new(
                    "再開した会話IDを確認できません。受信状態を確認してください",
                ));
            }
            capture_sessions(root, &snap, &workspace_id)?;
        }

        let aname = a.get("name").and_then(Value::as_str).unwrap_or("");
        let ag = opts
            .soda
            .run(&["agent", "get", aname])?
            .get("agent")
            .cloned()
            .ok_or_else(|| StudioError::new("送信先の担当が変更されました"))?;
        if ag.get("instanceId") != a.get("instanceId")
            || ag.get("paneId") != a.get("paneId")
            || ag.get("tabId") != a.get("tabId")
            || ag.get("kind") != a.get("kind")
        {
            return Err(StudioError::new("送信先の担当が変更されました"));
        }
        if opts.resume_only {
            let robj = receipt.as_object_mut().unwrap();
            robj.insert("status".to_owned(), Value::String("resumed".to_owned()));
            robj.insert("at".to_owned(), Value::String(now_iso()));
            record_instruction(root, id, &receipt, false, None)?;
            return Ok(receipt.clone());
        }
        let ag_state = ag.get("state").and_then(Value::as_str).unwrap_or("");
        if ag_state != "idle" {
            return Err(StudioError::new(if ag_state == "blocked" {
                "担当が入力待ちです。作業パネルの質問に回答してから送信してください"
            } else {
                "担当が作業中、または状態が不明です。完了後に次の指示を送ってください"
            }));
        }

        let prompt = if text.chars().count() > 1000 {
            let instr_path = metadata_dir(root, id)?.join(format!("instruction-{request_id}.md"));
            write_new_file_0600(&instr_path, format!("{text}\n").as_bytes())?;
            receipt.as_object_mut().unwrap().insert(
                "instructionPath".to_owned(),
                Value::String(instr_path.to_string_lossy().into_owned()),
            );
            record_instruction(root, id, &receipt, false, None)?;
            format!(
                "この既存制作への追加指示を次のUTF-8ファイルから読み、実行してください。\n{}",
                json!(instr_path.to_string_lossy().as_ref())
            )
        } else {
            text.to_owned()
        };

        attempted = true;
        let expect = json!({
            "paneId": a.get("paneId"),
            "tabId": a.get("tabId"),
            "instanceId": a.get("instanceId"),
            "projectDir": root_str.as_ref(),
            "name": a.get("name"),
        })
        .to_string();
        let apane_id = a.get("paneId").and_then(Value::as_str).unwrap_or("");
        opts.soda.run(&[
            "agent",
            "prompt",
            apane_id,
            &prompt,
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
        let robj = receipt.as_object_mut().unwrap();
        robj.insert("status".to_owned(), Value::String("sent".to_owned()));
        robj.insert("at".to_owned(), Value::String(now_iso()));
        record_instruction(root, id, &receipt, false, None)?;
        update(root, |s| {
            let q = project_of_mut(s, id)?;
            if let Some(aobj) = q.get_mut("assignment").and_then(Value::as_object_mut) {
                aobj.insert("status".to_owned(), Value::String("submitted".to_owned()));
                aobj.insert("at".to_owned(), Value::String(now_iso()));
            }
            Ok(())
        })?;
        Ok(receipt.clone())
    })();

    pending().lock().unwrap().remove(&key);
    if launch_held {
        worker_launches().lock().unwrap().remove(root);
    }

    if let Err(e) = res {
        let robj = receipt.as_object_mut().unwrap();
        robj.insert(
            "status".to_owned(),
            Value::String(if attempted { "attention" } else { "failed" }.to_owned()),
        );
        robj.insert("at".to_owned(), Value::String(now_iso()));
        robj.insert("error".to_owned(), Value::String(e.message.clone()));
        if registered {
            let _ = record_instruction(root, id, &receipt, false, None);
        }
        if resuming {
            let _ = update(root, |s| {
                let q = project_of_mut(s, id)?;
                if let Some(aobj) = q.get_mut("assignment").and_then(Value::as_object_mut)
                    && aobj.get("status").and_then(Value::as_str) == Some("starting")
                {
                    aobj.insert("status".to_owned(), Value::String("attention".to_owned()));
                    aobj.insert(
                        "error".to_owned(),
                        Value::String(
                            "再開状態を確認してください。自動再送はしません。".to_owned(),
                        ),
                    );
                }
                Ok(())
            });
        }
        return Err(e);
    }

    res
}

pub fn confirm_instruction_finished(
    root: &Path,
    id: &str,
    expected_id: &str,
    confirmed: &str,
    soda: &dyn SodaRunner,
) -> Result<Value> {
    if confirmed != "yes" {
        return Err(StudioError::new("担当の終了・受信状況を確認してください"));
    }
    let state = load(root)?;
    let p = project_of(&state, id)?;
    let last = p
        .get("lastInstruction")
        .filter(|l| {
            l.get("id").and_then(Value::as_str) == Some(expected_id)
                && matches!(
                    l.get("status").and_then(Value::as_str),
                    Some("sent" | "delegated" | "attention" | "sending" | "resuming")
                )
        })
        .cloned()
        .ok_or_else(|| {
            StudioError::new("確認対象の指示が変わりました。画面を再確認してください")
        })?;

    if matches!(
        last.get("status").and_then(Value::as_str),
        Some("sending" | "resuming")
    ) && last
        .get("ownerPid")
        .and_then(Value::as_i64)
        .is_some_and(|pid| pid > 0 && pid_alive(pid as i32))
    {
        return Err(StudioError::new(
            "指示の送信・再開中です。完了を待ってください",
        ));
    }

    let workers = snapshot_workers(&soda.run(&["snapshot"])?);
    let assign_tab = p
        .get("assignment")
        .and_then(|a| a.get("tabId"))
        .and_then(Value::as_str);
    let busy = p
        .get("job")
        .and_then(|j| j.get("status"))
        .and_then(Value::as_str)
        == Some("working")
        || workers.iter().any(|w| {
            w.agent.is_some()
                && assign_tab.is_some()
                && Some(w.tab_id.as_str()) == assign_tab
                && w.state != "idle"
        });
    if busy {
        return Err(StudioError::new(
            "担当の作業中・入力待ち・状態不明の間は解除できません",
        ));
    }

    let rows = instruction_history(root, id)?;
    let old = rows
        .into_iter()
        .find(|r| r.get("id").and_then(Value::as_str) == Some(expected_id))
        .ok_or_else(|| StudioError::new("確認対象の履歴がありません"))?;

    update(root, |s| {
        let q = project_of_mut(s, id)?;
        if q.get("lastInstruction") != Some(&last)
            || q.get("job")
                .and_then(|j| j.get("status"))
                .and_then(Value::as_str)
                == Some("working")
        {
            return Err(StudioError::new(
                "指示の状態が変わりました。再確認してください",
            ));
        }
        let resolved_at = now_iso();
        let mut receipt = old.clone();
        let prev_status = old.get("status").cloned().unwrap_or(Value::Null);
        let robj = receipt.as_object_mut().unwrap();
        robj.insert("status".to_owned(), Value::String("resolved".to_owned()));
        robj.insert("previousStatus".to_owned(), prev_status);
        robj.insert("resolvedAt".to_owned(), Value::String(resolved_at.clone()));
        robj.insert("resolvedBy".to_owned(), Value::String("human".to_owned()));

        let mut history = instruction_history(root, id)?;
        if let Some(slot) = history
            .iter_mut()
            .find(|r| r.get("id").and_then(Value::as_str) == Some(expected_id))
        {
            *slot = receipt.clone();
        }
        let path = metadata_dir(root, id)?.join("instructions.json");
        write_atomic(
            &path,
            format!("{}\n", serde_json::to_string_pretty(&history)?).as_bytes(),
        )?;

        let mut new_last = last.clone();
        let lobj = new_last.as_object_mut().unwrap();
        lobj.insert("status".to_owned(), Value::String("resolved".to_owned()));
        lobj.insert("resolvedAt".to_owned(), Value::String(resolved_at));
        q.as_object_mut()
            .unwrap()
            .insert("lastInstruction".to_owned(), new_last);
        Ok(receipt)
    })
}
