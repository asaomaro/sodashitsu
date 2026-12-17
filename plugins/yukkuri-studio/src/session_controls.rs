use crate::instructions::{PostInstructionOptions, post_instruction};
use crate::model::{load, project_of, project_of_mut, update};
use crate::requests::{SodaRunner, start_supervisor, worker_launches};
use crate::sessions::capture_sessions;
use crate::{Result, StudioError, now_iso};
use serde_json::{Value, json};
use std::path::Path;
use uuid::Uuid;

pub fn resume_session(
    root: &Path,
    workspace_id: &str,
    tab_id: &str,
    id: &str,
    soda: &dyn SodaRunner,
    memory_fn: Option<&dyn Fn() -> u64>,
) -> Result<Value> {
    if id != "supervisor" {
        let mut opts = PostInstructionOptions::new(soda);
        if let Some(m) = memory_fn {
            opts.memory = m;
        }
        opts.resume_only = true;
        return post_instruction(
            root,
            workspace_id.to_owned(),
            id,
            "保存したセッションを再開してください。",
            &Uuid::new_v4().to_string(),
            opts,
        );
    }
    let state = load(root)?;
    let main = state.get("supervisor").filter(|v| v.is_object());
    let ref_obj = state.get("supervisorSession").filter(|v| v.is_object());
    if main.is_none() && ref_obj.is_none() {
        return Err(StudioError::new(
            "監督画面で監督エージェントを選んで起動してください",
        ));
    }
    let snap = soda.run(&["snapshot"])?;
    let saved_tab = snap
        .get("tabs")
        .and_then(Value::as_array)
        .and_then(|tabs| {
            tabs.iter().find(|t| {
                t.get("id").and_then(Value::as_str)
                    == main.and_then(|m| m.get("tabId")).and_then(Value::as_str)
                    && t.get("workspaceId")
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
        .unwrap_or(tab_id);
    let kind = ref_obj
        .and_then(|r| r.get("kind"))
        .and_then(Value::as_str)
        .or_else(|| main.and_then(|m| m.get("kind")).and_then(Value::as_str))
        .unwrap_or("codex");
    start_supervisor(root, workspace_id, saved_tab, kind, soda)
}

pub fn end_session(
    root: &Path,
    workspace_id: &str,
    id: &str,
    soda: &dyn SodaRunner,
) -> Result<Value> {
    {
        let mut guard = worker_launches().lock().unwrap();
        if !guard.insert(root.to_path_buf()) {
            return Err(StudioError::new(
                "エージェントの起動処理中です。終了後に操作してください",
            ));
        }
    }
    let res = end_session_inner(root, workspace_id, id, soda);
    worker_launches().lock().unwrap().remove(root);
    res
}

fn end_session_inner(
    root: &Path,
    workspace_id: &str,
    id: &str,
    soda: &dyn SodaRunner,
) -> Result<Value> {
    let snap = soda.run(&["snapshot"])?;
    capture_sessions(root, &snap, workspace_id)?;
    let state = load(root)?;
    let a = if id == "supervisor" {
        state.get("supervisor").filter(|v| v.is_object()).cloned()
    } else {
        project_of(&state, id)?
            .get("assignment")
            .filter(|v| v.is_object())
            .cloned()
    };
    let Some(a) = a else {
        return Err(StudioError::new("関連するセッションがありません"));
    };
    if matches!(
        a.get("status").and_then(Value::as_str),
        Some("starting" | "queued")
    ) {
        return Err(StudioError::new(
            "起動準備中です。完了してから終了してください",
        ));
    }
    if id != "supervisor"
        && matches!(
            project_of(&state, id)?
                .get("lastInstruction")
                .and_then(|l| l.get("status"))
                .and_then(Value::as_str),
            Some("sending" | "resuming")
        )
    {
        return Err(StudioError::new(
            "指示の送信・再開処理中です。完了してから終了してください",
        ));
    }

    let root_str = root.to_string_lossy();
    let ws_ok = snap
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
    let a_tab = a.get("tabId").and_then(Value::as_str);
    let tab = snap.get("tabs").and_then(Value::as_array).and_then(|arr| {
        arr.iter().find(|t| {
            t.get("id").and_then(Value::as_str) == a_tab
                && t.get("workspaceId")
                    .or_else(|| t.get("workspace_id"))
                    .and_then(Value::as_str)
                    == Some(workspace_id)
        })
    });
    if !ws_ok || tab.is_none() {
        return Err(StudioError::new("セッションの所属を確認できません"));
    }
    let tid = tab.unwrap().get("id").and_then(Value::as_str).unwrap();

    let a_pane = a.get("paneId").and_then(Value::as_str);
    let panes = snap
        .get("panes")
        .and_then(Value::as_array)
        .map(Vec::as_slice)
        .unwrap_or(&[]);
    let pane = panes.iter().find(|p| {
        p.get("id").and_then(Value::as_str) == a_pane
            && p.get("virtual").and_then(Value::as_bool) != Some(true)
            && p.get("tabId")
                .or_else(|| p.get("tab_id"))
                .and_then(Value::as_str)
                == Some(tid)
    });

    if let Some(pn) = pane
        && let Some(ag) = pn.get("agent").filter(|v| v.is_object())
    {
        if ag.get("instanceId") != a.get("instanceId")
            || ag.get("kind") != a.get("kind")
            || ag.get("name") != a.get("name")
        {
            return Err(StudioError::new("担当エージェントが入れ替わっています"));
        }
        let aname = a.get("name").and_then(Value::as_str).unwrap_or("");
        let fetched = soda
            .run(&["agent", "get", aname])?
            .get("agent")
            .cloned()
            .ok_or_else(|| StudioError::new("終了対象が変更されています"))?;
        if fetched.get("instanceId") != a.get("instanceId")
            || fetched.get("paneId") != a.get("paneId")
            || fetched.get("tabId") != a.get("tabId")
            || fetched.get("kind") != a.get("kind")
        {
            return Err(StudioError::new("終了対象が変更されています"));
        }
        let pn_id = pn.get("id").and_then(Value::as_str).unwrap();
        let tab_panes = panes
            .iter()
            .filter(|p| {
                p.get("tabId")
                    .or_else(|| p.get("tab_id"))
                    .and_then(Value::as_str)
                    == Some(tid)
                    && p.get("virtual").and_then(Value::as_bool) != Some(true)
            })
            .count();
        if id == "supervisor" && tab_panes == 1 {
            let made = soda.run(&["pane", "split", pn_id, "--direction", "right"])?;
            let mp = made.get("pane");
            if mp
                .and_then(|x| x.get("id"))
                .and_then(Value::as_str)
                .is_none()
                || mp.and_then(|x| x.get("tabId")).and_then(Value::as_str) != Some(tid)
            {
                return Err(StudioError::new("監督タブの端末を保持できません"));
            }
        }
        soda.run(&["pane", "close", pn_id])?;
    }

    update(root, |s| {
        let current = if id == "supervisor" {
            s.get_mut("supervisor")
        } else {
            project_of_mut(s, id)?.get_mut("assignment")
        };
        let Some(cobj) = current.and_then(Value::as_object_mut) else {
            return Err(StudioError::new("セッション設定が変更されています"));
        };
        if cobj.get("instanceId") != a.get("instanceId") || cobj.get("paneId") != a.get("paneId") {
            return Err(StudioError::new("セッション設定が変更されています"));
        }
        let now = now_iso();
        cobj.insert("status".to_owned(), Value::String("stopped".to_owned()));
        cobj.insert("stoppedAt".to_owned(), Value::String(now));
        let updated_val = Value::Object(cobj.clone());
        if id == "supervisor" {
            s.as_object_mut()
                .unwrap()
                .insert("supervisorLaunch".to_owned(), updated_val);
        }
        Ok(())
    })?;

    Ok(json!({ "status": "stopped" }))
}
