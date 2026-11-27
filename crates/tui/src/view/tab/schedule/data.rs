use super::{Draft, HistoryRow, Row, ScheduleView, Target};
use crate::connection::schedules::{self, Targets};
use sodashitsu_schedules::{
    Action, Document, Draft as Definition, Id, RunState, Trigger, UtcMillis,
};
use std::time::{SystemTime, UNIX_EPOCH};
use uuid::Uuid;

pub(in crate::view::tab) fn apply_targets(view: &mut ScheduleView, targets: Targets) {
    fn convert(target: schedules::Target) -> Target {
        Target {
            id: target.id.uuid(),
            label: match target.engine {
                Some(engine) => format!("{} ({engine})", target.label),
                None => target.label,
            },
        }
    }
    view.workspaces = targets.workspaces.into_iter().map(convert).collect();
    view.agents = targets.agents.into_iter().map(convert).collect();
}

pub(in crate::view::tab) fn apply_document(view: &mut ScheduleView, document: &Document) {
    let rows = document
        .jobs()
        .map(|job| Row {
            id: job.id().uuid(),
            label: job.draft().label().to_owned(),
            enabled: job.draft().enabled(),
            detail: match job.next_ms() {
                Some(ms) => schedules::format_time(ms).unwrap_or_else(|_| "invalid time".into()),
                None => "no next run".into(),
            },
        })
        .collect();
    let history = document
        .runs()
        .rev()
        .map(|run| {
            let state = match run.state() {
                RunState::Running {} => "running".to_owned(),
                RunState::Finished {
                    kind,
                    at_ms,
                    exit_code,
                    output,
                    ..
                } => format!(
                    "Finished: {}\nState: {kind:?}\nExit: {exit_code:?}\nOutput: {output}",
                    schedules::format_time(*at_ms).unwrap_or_default()
                ),
            };
            let draft = run.draft();
            let action = match draft.action() {
                Action::Agent { pane_id, text } => format!("pane {pane_id}: {text}"),
                Action::Command {
                    workspace_id,
                    command,
                } => format!("workspace {workspace_id}: {command}"),
            };
            HistoryRow {
                id: run.id().uuid(),
                label: draft.label().to_owned(),
                detail: format!(
                    "Started: {}\n{action}\n{state}",
                    schedules::format_time(run.started_ms()).unwrap_or_default()
                ),
            }
        })
        .collect();
    view.update(rows, history);
}

pub(in crate::view::tab) fn editor(
    definition: Option<(Id, &Definition)>,
    focused_pane: Option<Uuid>,
    workspace: Uuid,
    agents: &[Target],
) -> Result<Draft, &'static str> {
    match definition {
        Some((id, original)) => {
            let (at, interval, every_minutes) = match original.trigger() {
                Trigger::Once { at_ms } => (at_ms, false, 60),
                Trigger::Interval {
                    start_ms,
                    every_minutes,
                } => (start_ms, true, every_minutes),
            };
            let (agent, target, body) = match original.action() {
                Action::Agent { pane_id, text } => (true, pane_id.uuid(), text.clone()),
                Action::Command {
                    workspace_id,
                    command,
                } => (false, workspace_id.uuid(), command.clone()),
            };
            Ok(Draft {
                id: Some(id.uuid()),
                label: original.label().to_owned(),
                at: schedules::format_time(at).map_err(|_| "invalid time")?,
                original_ms: Some(at.value()),
                time_edited: false,
                interval,
                every_minutes: every_minutes.to_string(),
                timeout_seconds: original.timeout().as_secs().to_string(),
                agent,
                target: Some(target),
                body,
                enabled: original.enabled(),
            })
        }
        None => {
            let now = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map_err(|_| "invalid clock")?
                .as_millis();
            let time = u64::try_from(now)
                .ok()
                .and_then(|n| n.checked_add(300_000))
                .and_then(|n| UtcMillis::new(n).ok())
                .ok_or("invalid clock")?;
            let agent = !agents.is_empty();
            let target = if agent {
                focused_pane
                    .filter(|id| agents.iter().any(|t| t.id == *id))
                    .or_else(|| agents.first().map(|t| t.id))
            } else {
                Some(workspace)
            };
            Ok(Draft {
                id: None,
                label: String::new(),
                at: schedules::format_time(time).map_err(|_| "invalid time")?,
                original_ms: Some(time.value()),
                time_edited: false,
                interval: false,
                every_minutes: "60".into(),
                timeout_seconds: "600".into(),
                agent,
                target,
                body: String::new(),
                enabled: true,
            })
        }
    }
}

pub(in crate::view::tab) fn definition(
    draft: &Draft,
    targets: &[Target],
) -> Result<Definition, &'static str> {
    let target = draft
        .target
        .filter(|id| targets.iter().any(|candidate| candidate.id == *id))
        .ok_or("Select an available target")?;
    let original = if draft.time_edited {
        None
    } else {
        draft.original_ms.and_then(|ms| UtcMillis::new(ms).ok())
    };
    let at = schedules::parse_time(&draft.at, original).map_err(|_| "Invalid date or time")?;
    let trigger = if draft.interval {
        Trigger::Interval {
            start_ms: at,
            every_minutes: draft
                .every_minutes
                .parse()
                .map_err(|_| "Invalid interval")?,
        }
    } else {
        Trigger::Once { at_ms: at }
    };
    let id = Id::new(target).map_err(|_| "Invalid target")?;
    let action = if draft.agent {
        Action::Agent {
            pane_id: id,
            text: draft.body.clone(),
        }
    } else {
        Action::Command {
            workspace_id: id,
            command: draft.body.clone(),
        }
    };
    Definition::new(
        draft.label.clone(),
        draft.enabled,
        trigger,
        action,
        draft
            .timeout_seconds
            .parse()
            .map_err(|_| "Invalid timeout")?,
    )
    .map_err(|_| "Invalid schedule definition")
}
