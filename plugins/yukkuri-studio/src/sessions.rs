use crate::model::{load, update};
use crate::{Result, StudioError, format_iso_ms, is_uuid_ci, now_iso, now_ms};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::path::Path;

pub fn recorded_session(
    snapshot: &Value,
    assignment: Option<&Value>,
    root: &Path,
    workspace_id: &str,
) -> Option<Value> {
    let a = assignment?;
    let a_tab = a.get("tabId").and_then(Value::as_str)?;
    let a_pane = a.get("paneId").and_then(Value::as_str)?;
    let a_instance = a.get("instanceId").and_then(Value::as_str)?;
    let a_kind = a.get("kind").and_then(Value::as_str)?;
    let a_name = a.get("name").and_then(Value::as_str)?;

    let root_str = root.to_string_lossy();
    let ws = snapshot
        .get("workspaces")
        .and_then(Value::as_array)?
        .iter()
        .find(|w| {
            w.get("id").and_then(Value::as_str) == Some(workspace_id)
                && w.get("projectDir")
                    .or_else(|| w.get("project_dir"))
                    .and_then(Value::as_str)
                    == Some(root_str.as_ref())
        })?;
    let _ = ws;

    let tab = snapshot
        .get("tabs")
        .and_then(Value::as_array)?
        .iter()
        .find(|t| {
            t.get("id").and_then(Value::as_str) == Some(a_tab)
                && t.get("workspaceId")
                    .or_else(|| t.get("workspace_id"))
                    .and_then(Value::as_str)
                    == Some(workspace_id)
        })?;
    let tab_id = tab.get("id").and_then(Value::as_str)?;

    let pane = snapshot
        .get("panes")
        .and_then(Value::as_array)?
        .iter()
        .find(|p| {
            p.get("id").and_then(Value::as_str) == Some(a_pane)
                && p.get("tabId")
                    .or_else(|| p.get("tab_id"))
                    .and_then(Value::as_str)
                    == Some(tab_id)
                && p.get("virtual").and_then(Value::as_bool) != Some(true)
        })?;

    let agent = pane.get("agent")?;
    let ref_obj = pane.get("agentSession")?;
    let ref_kind = ref_obj.get("kind").and_then(Value::as_str)?;
    let session_id = ref_obj.get("sessionId").and_then(Value::as_str)?;

    if agent.get("instanceId").and_then(Value::as_str) != Some(a_instance)
        || agent.get("kind").and_then(Value::as_str) != Some(a_kind)
        || agent.get("name").and_then(Value::as_str) != Some(a_name)
        || ref_kind != a_kind
        || !matches!(ref_kind, "codex" | "claude")
        || !is_uuid_ci(session_id)
    {
        return None;
    }

    let reported_at = ref_obj
        .get("reportedAt")
        .and_then(Value::as_i64)
        .unwrap_or_else(now_ms);
    Some(json!({
        "kind": ref_kind,
        "sessionId": session_id,
        "paneId": a_pane,
        "tabId": tab_id,
        "workspaceId": workspace_id,
        "instanceId": a_instance,
        "recordedAt": format_iso_ms(reported_at),
    }))
}

pub fn capture_sessions(root: &Path, snapshot: &Value, workspace_id: &str) -> Result<()> {
    let state = load(root)?;
    let panes = snapshot
        .get("panes")
        .and_then(Value::as_array)
        .map(Vec::as_slice)
        .unwrap_or(&[]);

    let mut refs: HashMap<String, (Value, Option<String>)> = HashMap::new();
    if let Some(projects) = state.get("projects").and_then(Value::as_array) {
        for p in projects {
            let Some(a) = p.get("assignment").filter(|v| v.is_object()) else {
                continue;
            };
            let a_pane = a.get("paneId").and_then(Value::as_str);
            let pane = panes
                .iter()
                .find(|q| q.get("id").and_then(Value::as_str) == a_pane);
            let a_kind = a.get("kind").and_then(Value::as_str);
            let a_name = a.get("name").and_then(Value::as_str);
            let same_session = p
                .get("agentSession")
                .and_then(|s| s.get("sessionId"))
                .and_then(Value::as_str)
                .is_some_and(|sid| {
                    pane.and_then(|q| q.get("agentSession"))
                        .and_then(|s| s.get("sessionId"))
                        .and_then(Value::as_str)
                        == Some(sid)
                        && pane
                            .and_then(|q| q.get("agentSession"))
                            .and_then(|s| s.get("kind"))
                            .and_then(Value::as_str)
                            == a_kind
                        && pane
                            .and_then(|q| q.get("agent"))
                            .and_then(|ag| ag.get("kind"))
                            .and_then(Value::as_str)
                            == a_kind
                        && pane
                            .and_then(|q| q.get("agent"))
                            .and_then(|ag| ag.get("name"))
                            .and_then(Value::as_str)
                            == a_name
                });
            let mut bound = a.clone();
            if same_session
                && let Some(new_inst) = pane
                    .and_then(|q| q.get("agent"))
                    .and_then(|ag| ag.get("instanceId"))
                    .cloned()
            {
                bound
                    .as_object_mut()
                    .unwrap()
                    .insert("instanceId".to_owned(), new_inst);
            }
            let ws_id = a
                .get("workspaceId")
                .and_then(Value::as_str)
                .unwrap_or(workspace_id);
            if let Some(ref_val) = recorded_session(snapshot, Some(&bound), root, ws_id) {
                let expected_ok = a
                    .get("expectedSessionId")
                    .and_then(Value::as_str)
                    .is_none_or(|exp| {
                        ref_val.get("sessionId").and_then(Value::as_str) == Some(exp)
                    });
                if expected_ok && p.get("agentSession") != Some(&ref_val) {
                    let pid = p.get("id").and_then(Value::as_str).unwrap_or("").to_owned();
                    let prev_inst = a
                        .get("instanceId")
                        .and_then(Value::as_str)
                        .map(ToOwned::to_owned);
                    refs.insert(pid, (ref_val, prev_inst));
                }
            }
        }
    }

    let main_ref = if let Some(main) = state.get("supervisor").filter(|v| v.is_object()) {
        let main_pane_id = main.get("paneId").and_then(Value::as_str);
        let main_pane = panes
            .iter()
            .find(|q| q.get("id").and_then(Value::as_str) == main_pane_id);
        let main_kind = main.get("kind").and_then(Value::as_str);
        let main_name = main.get("name").and_then(Value::as_str);
        let same_main = state
            .get("supervisorSession")
            .and_then(|s| s.get("sessionId"))
            .and_then(Value::as_str)
            .is_some_and(|sid| {
                main_pane
                    .and_then(|q| q.get("agentSession"))
                    .and_then(|s| s.get("sessionId"))
                    .and_then(Value::as_str)
                    == Some(sid)
                    && main_pane
                        .and_then(|q| q.get("agentSession"))
                        .and_then(|s| s.get("kind"))
                        .and_then(Value::as_str)
                        == main_kind
                    && main_pane
                        .and_then(|q| q.get("agent"))
                        .and_then(|ag| ag.get("kind"))
                        .and_then(Value::as_str)
                        == main_kind
                    && main_pane
                        .and_then(|q| q.get("agent"))
                        .and_then(|ag| ag.get("name"))
                        .and_then(Value::as_str)
                        == main_name
            });
        let mut bound = main.clone();
        if same_main
            && let Some(new_inst) = main_pane
                .and_then(|q| q.get("agent"))
                .and_then(|ag| ag.get("instanceId"))
                .cloned()
        {
            bound
                .as_object_mut()
                .unwrap()
                .insert("instanceId".to_owned(), new_inst);
        }
        let ws_id = main
            .get("workspaceId")
            .and_then(Value::as_str)
            .unwrap_or(workspace_id);
        let prev_main_inst = main
            .get("instanceId")
            .and_then(Value::as_str)
            .map(ToOwned::to_owned);
        recorded_session(snapshot, Some(&bound), root, ws_id).map(|r| (r, prev_main_inst))
    } else {
        None
    };

    if refs.is_empty() && main_ref.is_none() {
        return Ok(());
    }

    update(root, |s| {
        if let Some((ref mref, ref prev_inst)) = main_ref
            && let Some(sup) = s.get_mut("supervisor").and_then(Value::as_object_mut)
            && sup.get("paneId") == mref.get("paneId")
            && sup.get("instanceId").and_then(Value::as_str) == prev_inst.as_deref()
        {
            if let Some(new_inst) = mref.get("instanceId").cloned() {
                sup.insert("instanceId".to_owned(), new_inst);
            }
            s.as_object_mut()
                .unwrap()
                .insert("supervisorSession".to_owned(), mref.clone());
        }
        if let Some(projects) = s.get_mut("projects").and_then(Value::as_array_mut) {
            for p in projects {
                let pid = p.get("id").and_then(Value::as_str).unwrap_or("");
                if let Some((captured_ref, prev_inst)) = refs.get(pid)
                    && let Some(assign) = p.get_mut("assignment").and_then(Value::as_object_mut)
                    && assign.get("instanceId").and_then(Value::as_str) == prev_inst.as_deref()
                    && assign.get("paneId") == captured_ref.get("paneId")
                {
                    if let Some(new_inst) = captured_ref.get("instanceId").cloned() {
                        assign.insert("instanceId".to_owned(), new_inst);
                    }
                    p.as_object_mut()
                        .unwrap()
                        .insert("agentSession".to_owned(), captured_ref.clone());
                }
            }
        }
        Ok(())
    })
}

pub fn register_session(root: &Path, id: &str, session_id: &str) -> Result<Value> {
    if !is_uuid_ci(session_id) {
        return Err(StudioError::new("会話IDはUUID形式で入力してください"));
    }
    update(root, |s| {
        let p = s
            .get_mut("projects")
            .and_then(Value::as_array_mut)
            .and_then(|arr| {
                arr.iter_mut()
                    .find(|p| p.get("id").and_then(Value::as_str) == Some(id))
            })
            .ok_or_else(|| StudioError::new("担当エージェントを確認してください"))?;
        let assign = p
            .get("assignment")
            .filter(|v| v.is_object())
            .ok_or_else(|| StudioError::new("担当エージェントを確認してください"))?;
        let kind = assign.get("kind").and_then(Value::as_str).unwrap_or("");
        if !matches!(kind, "codex" | "claude") {
            return Err(StudioError::new("担当エージェントを確認してください"));
        }
        let status = assign.get("status").and_then(Value::as_str).unwrap_or("");
        if matches!(status, "queued" | "starting" | "submitted") {
            return Err(StudioError::new("稼働中の担当は会話IDを自動記録します"));
        }
        let ws_id = assign.get("workspaceId").cloned().unwrap_or(Value::Null);
        let session = json!({
            "kind": kind,
            "sessionId": session_id,
            "workspaceId": ws_id,
            "recordedAt": now_iso(),
            "source": "user",
        });
        p.as_object_mut()
            .unwrap()
            .insert("agentSession".to_owned(), session);
        Ok(p.clone())
    })
}
