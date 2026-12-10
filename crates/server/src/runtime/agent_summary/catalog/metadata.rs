//! Project only the model fields used by the summary settings.
use crate::runtime::agent_summary::record::Settings;
use serde::Serialize;
use serde_json::Value;
use sodashitsu_protocol::agent_report::Engine;
use std::collections::HashSet;

pub(super) const MAX_ROWS: usize = 512;

#[derive(Clone, Copy)]
pub(super) enum Format {
    Claude,
    Codex,
    CodexCache,
}

#[derive(Clone, Serialize)]
pub(super) struct Model {
    pub(super) id: String,
    label: String,
    efforts: Vec<String>,
}

pub(super) fn models(input: &Value, format: Format) -> Option<Vec<Model>> {
    let rows = input.as_array().filter(|rows| rows.len() <= MAX_ROWS)?;
    let (engine, id_key, label_key, levels_key, effort_key) = match format {
        Format::Claude => (
            Engine::Claude,
            "value",
            "displayName",
            "supportedEffortLevels",
            None,
        ),
        Format::Codex => (
            Engine::Codex,
            "model",
            "displayName",
            "supportedReasoningEfforts",
            Some("reasoningEffort"),
        ),
        Format::CodexCache => (
            Engine::Codex,
            "slug",
            "display_name",
            "supported_reasoning_levels",
            Some("effort"),
        ),
    };
    let mut seen = HashSet::new();
    let mut result = Vec::new();
    for row in rows {
        let entry = row.as_object()?;
        if match format {
            Format::Claude => false,
            Format::Codex => row["hidden"].as_bool() == Some(true),
            Format::CodexCache => row["visibility"].as_str() == Some("hide"),
        } {
            continue;
        }
        let id = entry.get(id_key)?.as_str()?.to_owned();
        let mut settings = Settings {
            engine: engine.into(),
            model: id.clone(),
            effort: String::new(),
        };
        if id.is_empty() || !settings.valid() {
            return None;
        }
        if !seen.insert(id.clone()) {
            if matches!(format, Format::Claude) {
                return None;
            }
            continue;
        }
        let label = row[label_key].as_str();
        if label.is_none() && effort_key.is_some() {
            return None;
        }
        let label: String = label
            .unwrap_or(&id)
            .chars()
            .map(|ch| if ch.is_ascii_control() { ' ' } else { ch })
            .collect::<String>()
            .trim()
            .chars()
            .take(200)
            .collect();
        let levels = row[levels_key].as_array();
        if levels.is_none() && effort_key.is_some() {
            return None;
        }
        let mut efforts = Vec::new();
        if effort_key.is_some() || row["supportsEffort"].as_bool() == Some(true) {
            for tier in levels.into_iter().flatten() {
                let tier = effort_key.map_or(tier, |key| &tier[key]);
                if let Some(effort) = tier.as_str().filter(|value| !value.is_empty()) {
                    settings.effort = effort.to_owned();
                    if settings.normalized().is_ok() && !efforts.contains(&settings.effort) {
                        efforts.push(settings.effort.clone());
                    }
                }
            }
        }
        result.push(Model {
            label: if label.is_empty() { id.clone() } else { label },
            id,
            efforts,
        });
    }
    Some(result)
}

pub(super) fn candidate(
    engine: sodashitsu_protocol::agent_summary::RunnerKind,
    id: &str,
    label: &str,
    levels: &[String],
) -> Option<Model> {
    let mut settings = Settings {
        engine,
        model: id.to_owned(),
        effort: String::new(),
    };
    if id.is_empty() || !settings.valid() {
        return None;
    }
    let label: String = label
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .take(200)
        .collect::<String>()
        .trim()
        .to_owned();
    let mut efforts = Vec::new();
    for level in levels {
        settings.effort = level.clone();
        if !level.is_empty() && settings.normalized().is_ok() && !efforts.contains(level) {
            efforts.push(level.clone());
        }
    }
    Some(Model {
        id: id.to_owned(),
        label: if label.is_empty() {
            id.to_owned()
        } else {
            label
        },
        efforts,
    })
}
