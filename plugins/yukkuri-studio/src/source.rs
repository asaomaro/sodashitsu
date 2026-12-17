use crate::model::artifact_name;
use crate::{is_within_dir, relative_path, resolve_path};
use regex::Regex;
use serde_json::{Value, json};
use std::fs;
use std::path::Path;
use std::sync::OnceLock;

pub fn short_source(
    root: &Path,
    work: &Path,
    project: &Value,
    projects: &[Value],
    script: Option<&str>,
) -> Option<Value> {
    if project.get("videoType").and_then(Value::as_str) != Some("short") {
        return None;
    }
    static RE_HEADER: OnceLock<Regex> = OnceLock::new();
    static RE_BASE: OnceLock<Regex> = OnceLock::new();
    static RE_TITLE: OnceLock<Regex> = OnceLock::new();

    let re_header =
        RE_HEADER.get_or_init(|| Regex::new(r"(?s)^---\s*\r?\n(.*?)\r?\n---(?:\r?\n|$)").unwrap());
    let re_base = RE_BASE.get_or_init(|| Regex::new(r"(?m)^base:[ \t]*(.+)$").unwrap());
    let re_title =
        RE_TITLE.get_or_init(|| Regex::new(r"(?ms)^---\s*\r?\n.*?^title:[ \t]*(.+)$").unwrap());

    let stripped = script?.strip_prefix('\u{feff}').unwrap_or(script?);
    let header = re_header
        .captures(stripped)
        .and_then(|c| c.get(1))
        .map(|m| m.as_str());
    let mut reference = match header
        .and_then(|h| re_base.captures(h))
        .and_then(|c| c.get(1))
        .map(|m| m.as_str().trim().to_owned())
    {
        Some(r) if !r.is_empty() => r,
        _ => return Some(json!({ "status": "unknown" })),
    };

    if (reference.starts_with('"') && reference.ends_with('"') && reference.len() >= 2)
        || (reference.starts_with('\'') && reference.ends_with('\'') && reference.len() >= 2)
    {
        reference = reference[1..reference.len() - 1].to_owned();
    }
    let (file_part, chapter) = match reference.find('#') {
        Some(idx) => (&reference[..idx], reference[idx + 1..].trim().to_owned()),
        None => (reference.as_str(), String::new()),
    };

    let Ok(base) = fs::canonicalize(root) else {
        return Some(json!({ "status": "unknown" }));
    };
    let Ok(target) = fs::canonicalize(resolve_path(work, file_part)) else {
        return Some(json!({ "status": "unknown" }));
    };
    if !is_within_dir(&base, &target) {
        return Some(json!({ "status": "unknown" }));
    }
    let Ok(st) = fs::symlink_metadata(&target) else {
        return Some(json!({ "status": "unknown" }));
    };
    if !st.is_file() || st.len() > 1_048_576 {
        return Some(json!({ "status": "unknown" }));
    }

    let proj_id = project.get("id").and_then(Value::as_str).unwrap_or("");
    let matches: Vec<&Value> = projects
        .iter()
        .filter(|p| {
            if p.get("id").and_then(Value::as_str) == Some(proj_id) {
                return false;
            }
            let wdir = p.get("workDir").and_then(Value::as_str).unwrap_or("");
            let Ok(sname) = artifact_name(p, "script") else {
                return false;
            };
            let cand = resolve_path(&base, wdir).join(sname);
            cand == target
        })
        .collect();

    let rel_file = relative_path(&base, &target).to_string_lossy().into_owned();
    if matches.len() == 1 {
        let m = matches[0];
        return Some(json!({
            "status": "linked",
            "projectId": m.get("id").cloned().unwrap_or(Value::Null),
            "title": m.get("title").cloned().unwrap_or(Value::Null),
            "file": rel_file,
            "chapter": chapter,
        }));
    }

    let Ok(text) = fs::read_to_string(&target) else {
        return Some(json!({ "status": "unknown" }));
    };
    let title = re_title
        .captures(&text)
        .and_then(|c| c.get(1))
        .map(|m| m.as_str().trim().to_owned())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| rel_file.clone());
    Some(json!({
        "status": "reference",
        "title": title,
        "file": rel_file,
        "chapter": chapter,
    }))
}
