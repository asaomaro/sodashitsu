use crate::model::{load, project_of};
use crate::requests::SodaRunner;
use crate::{Result, StudioError, parse_iso_ms};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::path::Path;

pub const COMMAND_ACTIONS: &[&str] = &[
    "manual-delivery",
    "instruction",
    "start-agent",
    "job",
    "youtube-draft-request",
];

pub const QUIET_ACTIONS: &[&str] = &[
    "navigate",
    "select",
    "detail-section",
    "search",
    "search-reset",
    "search-page",
    "artifact",
    "audit-evidence",
    "youtube-comments-page",
];

pub fn is_command_action(action: &str) -> bool {
    COMMAND_ACTIONS.contains(&action)
}

pub fn is_quiet_action(action: &str) -> bool {
    QUIET_ACTIONS.contains(&action)
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct WorkerInfo {
    pub id: String,
    #[serde(rename = "tabId")]
    pub tab_id: String,
    #[serde(rename = "tabLabel", default)]
    pub tab_label: Option<String>,
    #[serde(default)]
    pub label: Option<String>,
    #[serde(default)]
    pub agent: Option<String>,
    #[serde(default)]
    pub state: String,
    #[serde(rename = "observedAt", default)]
    pub observed_at: Option<i64>,
}

pub fn operation_block(project: &Value, workers: &[WorkerInfo]) -> &'static str {
    if project
        .get("job")
        .and_then(|j| j.get("status"))
        .and_then(Value::as_str)
        == Some("working")
    {
        return "この動画の制作ジョブを実行中です。完了後に次の指示を送ってください。";
    }
    let last = project.get("lastInstruction");
    let last_status = last.and_then(|l| l.get("status")).and_then(Value::as_str);
    let assignment = project.get("assignment");
    let assign_status = assignment
        .and_then(|a| a.get("status"))
        .and_then(Value::as_str);

    if matches!(last_status, Some("sending" | "resuming")) {
        return "この動画への指示を送信・再開中です。受信状況が確定するまで次の指示は送れません。";
    }
    if last_status == Some("attention") {
        return "前の指示の受信状況が不明です。担当の終了・受信状況を確認してください。";
    }

    let last_at = last
        .and_then(|l| l.get("at"))
        .and_then(Value::as_str)
        .and_then(parse_iso_ms);
    let finished_at = assignment
        .and_then(|a| a.get("finishedAt"))
        .and_then(Value::as_str)
        .and_then(parse_iso_ms);
    let finished = assign_status == Some("completed")
        && matches!((finished_at, last_at), (Some(f), Some(l)) if f >= l);

    if last_status == Some("delegated") && !finished {
        return "監督へ依頼した指示の完了を確認できていません。担当の終了・受信状況を確認してください。";
    }
    if matches!(assign_status, Some("queued" | "starting" | "attention")) {
        return "担当の起動待ち・起動中、または状態の確認が必要です。次の指示はまだ送れません。";
    }

    let assign_tab = assignment
        .and_then(|a| a.get("tabId"))
        .and_then(Value::as_str);
    let assign_pane = assignment
        .and_then(|a| a.get("paneId"))
        .and_then(Value::as_str);

    let peers: Vec<&WorkerInfo> = workers
        .iter()
        .filter(|w| {
            w.agent.is_some() && assign_tab.is_some() && Some(w.tab_id.as_str()) == assign_tab
        })
        .collect();

    if peers.iter().any(|w| w.state == "working") {
        return "この動画の担当が作業中です。完了後に次の指示を送ってください。";
    }
    if peers.iter().any(|w| w.state == "blocked") {
        return "担当が入力待ちです。担当パネルの質問に回答してください。";
    }
    if peers.iter().any(|w| w.state != "idle") {
        return "担当の稼働状態を確認できません。次の指示は送れません。";
    }
    if last_status == Some("sent")
        && !finished
        && let Some(lat) = last_at
        && peers
            .iter()
            .any(|w| w.observed_at.is_some_and(|obs| obs <= lat))
    {
        return "指示を受け付けました。担当の最新の稼働状態を確認しています。";
    }
    if last_status == Some("sent")
        && !finished
        && !peers
            .iter()
            .any(|w| Some(w.id.as_str()) == assign_pane && w.state == "idle")
    {
        return "前の指示を送信済みですが、担当の終了を確認できません。担当の終了・受信状況を確認してください。";
    }
    ""
}

pub fn snapshot_workers(snap: &Value) -> Vec<WorkerInfo> {
    snap.get("panes")
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter(|p| p.get("virtual").and_then(Value::as_bool) != Some(true))
                .map(|p| {
                    let agent_obj = p.get("agent");
                    let agent_name = agent_obj.and_then(|a| {
                        a.as_str().map(ToOwned::to_owned).or_else(|| {
                            a.get("name")
                                .or_else(|| a.get("kind"))
                                .and_then(Value::as_str)
                                .map(ToOwned::to_owned)
                        })
                    });
                    let state = agent_obj
                        .and_then(|a| a.get("state"))
                        .and_then(Value::as_str)
                        .unwrap_or("unknown")
                        .to_owned();
                    WorkerInfo {
                        id: p.get("id").and_then(Value::as_str).unwrap_or("").to_owned(),
                        tab_id: p
                            .get("tabId")
                            .or_else(|| p.get("tab_id"))
                            .and_then(Value::as_str)
                            .unwrap_or("")
                            .to_owned(),
                        tab_label: p
                            .get("tabLabel")
                            .or_else(|| p.get("tab_label"))
                            .and_then(Value::as_str)
                            .map(ToOwned::to_owned),
                        label: p
                            .get("label")
                            .and_then(Value::as_str)
                            .map(ToOwned::to_owned),
                        agent: agent_name,
                        state,
                        observed_at: None,
                    }
                })
                .collect()
        })
        .unwrap_or_default()
}

pub fn assert_operation_available(root: &Path, id: &str, soda: &dyn SodaRunner) -> Result<()> {
    let state = load(root)?;
    let p = project_of(&state, id)?;
    let workers = if p.get("assignment").is_some_and(|a| !a.is_null()) {
        snapshot_workers(&soda.run(&["snapshot"])?)
    } else {
        Vec::new()
    };
    let reason = operation_block(p, &workers);
    if !reason.is_empty() {
        return Err(StudioError::new(reason));
    }
    Ok(())
}
