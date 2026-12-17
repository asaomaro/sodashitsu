use crate::model::{
    ARTIFACTS, MAX_LIBRARY_BYTES, STAGES, folder_within, project_dir, set_project_folder, update,
};
use crate::series::series_of;
use crate::{
    Result, StudioError, is_within_dir, now_iso, relative_path, resolve_path, write_new_file_0600,
};
use regex::Regex;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use uuid::Uuid;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct FoundProduction {
    pub series: String,
    pub slug: String,
    pub title: String,
    #[serde(rename = "workDir")]
    pub work_dir: String,
    pub prefix: String,
    pub available: Vec<String>,
    #[serde(rename = "artifactFiles")]
    pub artifact_files: HashMap<String, String>,
    #[serde(rename = "videoType")]
    pub video_type: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SkippedProduction {
    pub series: String,
    pub slug: String,
    pub reason: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ScanResult {
    pub found: Vec<FoundProduction>,
    pub skipped: Vec<SkippedProduction>,
}

fn production_key(root: &Path, work: &Path, prefix: &str, series: &str) -> String {
    let rel = relative_path(root, work)
        .to_string_lossy()
        .replace('\\', "/");
    if series == "mv"
        && let Some(rest) = rel.strip_prefix("videos/mv/")
    {
        let parts: Vec<&str> = rest.split('/').collect();
        let song = if parts.first() == Some(&"short") && parts.len() >= 2 {
            Some(format!("videos/mv/short/{}", parts[1]))
        } else if let Some(first) = parts.first().filter(|s| !s.is_empty()) {
            Some(format!("videos/mv/{first}"))
        } else {
            None
        };
        if let Some(s) = song {
            return format!("mv:{s}");
        }
    }
    serde_json::to_string(&[work.to_string_lossy().as_ref(), prefix]).unwrap_or_default()
}

fn is_regular(root: &Path, path: &Path, max_bytes: Option<u64>) -> bool {
    let Ok(base) = fs::canonicalize(root) else {
        return false;
    };
    let Ok(actual) = fs::canonicalize(path) else {
        return false;
    };
    let Ok(stat) = fs::symlink_metadata(path) else {
        return false;
    };
    stat.is_file() && max_bytes.is_none_or(|m| stat.len() <= m) && is_within_dir(&base, &actual)
}

fn read_regular_text(root: &Path, path: &Path) -> String {
    if is_regular(root, path, Some(1_048_576)) {
        fs::read_to_string(path).unwrap_or_default()
    } else {
        String::new()
    }
}

fn list_subdirs(path: &Path) -> Result<Vec<String>> {
    let entries = match fs::read_dir(path) {
        Ok(e) => e,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(e.into()),
    };
    let mut names = Vec::new();
    for entry in entries {
        let entry = entry?;
        if entry.file_type()?.is_dir() {
            names.push(entry.file_name().to_string_lossy().into_owned());
        }
    }
    names.sort();
    Ok(names)
}

struct Candidate {
    series: String,
    slug: String,
    video_type: Option<String>,
    work: PathBuf,
}

fn scan_mv(root: &Path, candidate: &Candidate) -> std::result::Result<FoundProduction, String> {
    let work = &candidate.work;
    let manifest_path = work.join("mv.studio.json");
    let mut manifest = Value::Object(Map::new());
    let mut config = Value::Object(Map::new());
    let mut has_manifest = false;
    let mut has_config = false;

    match fs::symlink_metadata(&manifest_path) {
        Ok(_) => {
            has_manifest = true;
            let raw = read_regular_text(root, &manifest_path);
            manifest = serde_json::from_str(&raw).map_err(|e| e.to_string())?;
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(e) => return Err(e.to_string()),
    }

    if has_manifest {
        let valid = manifest.is_object()
            && manifest.get("version").and_then(Value::as_u64) == Some(1)
            && manifest
                .get("title")
                .and_then(Value::as_str)
                .is_some_and(|t| !t.trim().is_empty() && t.chars().count() <= 120);
        if !valid {
            return Err("mv.studio.jsonの形式が不正です".to_owned());
        }
    }

    let config_path = work.join("mv.config.json");
    if !has_manifest && is_regular(root, &config_path, Some(1_048_576)) {
        config = serde_json::from_str(&read_regular_text(root, &config_path))
            .map_err(|e| e.to_string())?;
        has_config = true;
    }

    let mut artifact_files = HashMap::new();
    let mut available = Vec::new();
    let movie_val = manifest.get("movie");
    let movie_opt: Option<String> = match movie_val {
        Some(Value::Null) | None => {
            if is_regular(root, &work.join("index.html"), None) {
                Some("index.html".to_owned())
            } else if is_regular(root, &work.join("video.html"), None) {
                Some("video.html".to_owned())
            } else {
                None
            }
        }
        Some(Value::String(s)) => Some(s.clone()),
        Some(_) => return Err("MVのHTMLパスが不正です".to_owned()),
    };

    if let Some(ref movie) = movie_opt {
        if movie.is_empty() || movie.contains('\0') || !movie.ends_with(".html") {
            return Err("MVのHTMLパスが不正です".to_owned());
        }
        let path = resolve_path(work, movie);
        if !is_within_dir(work, &path) || !is_regular(root, &path, None) {
            return Err("MVのHTMLが見つからないか範囲外です".to_owned());
        }
        artifact_files.insert(
            "movie".to_owned(),
            relative_path(root, &path).to_string_lossy().into_owned(),
        );
        available.push("movie".to_owned());
    }

    if !has_manifest && !has_config && movie_opt.is_none() {
        return Err(
            "MVの登録設定または直下のHTMLが見つかりません（採用版はmv.studio.jsonで指定）"
                .to_owned(),
        );
    }

    let video_type = candidate
        .video_type
        .clone()
        .unwrap_or_else(|| "normal".to_owned());
    if let Some(mvt) = manifest.get("videoType")
        && !mvt.is_null()
        && mvt.as_str() != Some(video_type.as_str())
    {
        return Err("MVの動画種別と保存フォルダが一致しません".to_owned());
    }

    static RE_H1: OnceLock<Regex> = OnceLock::new();
    let re_h1 = RE_H1.get_or_init(|| Regex::new(r"(?m)^#\s+(.+)$").unwrap());
    let readme = read_regular_text(root, &work.join("README.md"));
    let title = manifest
        .get("title")
        .and_then(Value::as_str)
        .map(ToOwned::to_owned)
        .or_else(|| {
            config
                .get("title")
                .and_then(Value::as_str)
                .map(|s| s.trim().to_owned())
                .filter(|s| !s.is_empty())
        })
        .or_else(|| {
            re_h1
                .captures(&readme)
                .and_then(|c| c.get(1))
                .map(|m| m.as_str().trim().to_owned())
                .filter(|s| !s.is_empty())
        })
        .unwrap_or_else(|| candidate.slug.clone());

    Ok(FoundProduction {
        series: "mv".to_owned(),
        slug: candidate.slug.clone(),
        title: title.chars().take(120).collect(),
        work_dir: relative_path(root, work).to_string_lossy().into_owned(),
        prefix: "video".to_owned(),
        available,
        artifact_files,
        video_type,
    })
}

pub fn scan_productions(root: &Path) -> Result<ScanResult> {
    let root = fs::canonicalize(root)?;
    let mut found = Vec::new();
    let mut skipped = Vec::new();
    let mut candidates = Vec::new();

    for series in list_subdirs(&root.join("videos"))? {
        for slug in list_subdirs(&root.join("videos").join(&series))? {
            if slug == "short" {
                for child in list_subdirs(&root.join("videos").join(&series).join("short"))? {
                    candidates.push(Candidate {
                        series: series.clone(),
                        slug: child.clone(),
                        video_type: Some("short".to_owned()),
                        work: root.join("videos").join(&series).join("short").join(&child),
                    });
                }
            } else {
                candidates.push(Candidate {
                    series: series.clone(),
                    slug: slug.clone(),
                    video_type: None,
                    work: root.join("videos").join(&series).join(&slug),
                });
            }
        }
    }

    static RE_TITLE: OnceLock<Regex> = OnceLock::new();
    static RE_SHORT: OnceLock<Regex> = OnceLock::new();
    let re_title = RE_TITLE.get_or_init(|| Regex::new(r"(?m)^title:\s*(.+)$").unwrap());
    let re_short = RE_SHORT
        .get_or_init(|| Regex::new(r"(?mi)^format:\s*(short|shorts|ショート|縦)\s*$").unwrap());

    for candidate in &candidates {
        if found.len() + skipped.len() >= 500 {
            return Err(StudioError::new("制作の探索は500フォルダまでです"));
        }
        let mut work = candidate.work.clone();
        let mut prefix = candidate.slug.clone();
        if folder_within(&root, &work.to_string_lossy(), false).is_err() {
            skipped.push(SkippedProduction {
                series: candidate.series.clone(),
                slug: candidate.slug.clone(),
                reason: "フォルダが範囲外".to_owned(),
            });
            continue;
        }
        if candidate.series == "mv" {
            match scan_mv(&root, candidate) {
                Ok(v) => found.push(v),
                Err(reason) => skipped.push(SkippedProduction {
                    series: candidate.series.clone(),
                    slug: candidate.slug.clone(),
                    reason,
                }),
            }
            continue;
        }

        if !is_regular(&root, &work.join(format!("{prefix}.txt")), None) {
            if is_regular(&root, &work.join("video.txt"), None) {
                prefix = "video".to_owned();
            } else {
                let legacy = root.join("lab/thumb").join(&candidate.slug);
                if is_regular(&root, &legacy.join(format!("{}.txt", candidate.slug)), None) {
                    work = folder_within(&root, &legacy.to_string_lossy(), false)?;
                } else {
                    skipped.push(SkippedProduction {
                        series: candidate.series.clone(),
                        slug: candidate.slug.clone(),
                        reason: "台本が見つかりません".to_owned(),
                    });
                    continue;
                }
            }
        }

        let script = read_regular_text(&root, &work.join(format!("{prefix}.txt")));
        let mut title = re_title
            .captures(&script)
            .and_then(|c| c.get(1))
            .map(|m| m.as_str().trim().to_owned())
            .filter(|s| !s.is_empty());
        if title.is_none()
            && let Ok(info) = serde_json::from_str::<Value>(&read_regular_text(
                &root,
                &work.join(format!("{prefix}.info.json")),
            ))
            && let Some(t) = info
                .get("title")
                .and_then(Value::as_str)
                .map(|s| s.trim().to_owned())
                .filter(|s| !s.is_empty())
        {
            title = Some(t);
        }

        let mut available = Vec::new();
        for &(kind, tmpl) in ARTIFACTS {
            if kind == "brief" {
                continue;
            }
            let fname = if let Some(rest) = tmpl.strip_prefix("video") {
                format!("{prefix}{rest}")
            } else {
                tmpl.to_owned()
            };
            if is_regular(&root, &work.join(&fname), None) {
                available.push(kind.to_owned());
            }
        }
        let mut artifact_files = HashMap::new();
        let fallback_movie = root.join("output").join(format!("{}.html", candidate.slug));
        if !available.iter().any(|k| k == "movie") && is_regular(&root, &fallback_movie, None) {
            artifact_files.insert(
                "movie".to_owned(),
                format!("output/{}.html", candidate.slug),
            );
            available.push("movie".to_owned());
        }

        let video_type = if re_short.is_match(&script) {
            "short".to_owned()
        } else {
            "normal".to_owned()
        };
        found.push(FoundProduction {
            series: candidate.series.clone(),
            slug: candidate.slug.clone(),
            title: title
                .unwrap_or_else(|| candidate.slug.clone())
                .chars()
                .take(120)
                .collect(),
            work_dir: relative_path(&root, &work).to_string_lossy().into_owned(),
            prefix,
            available,
            artifact_files,
            video_type,
        });
    }

    Ok(ScanResult { found, skipped })
}

pub fn import_productions(root: &Path) -> Result<Value> {
    let root = fs::canonicalize(root)?;
    let scan = scan_productions(&root)?;
    update(&root, |state| {
        let mut existing: HashSet<String> = HashSet::new();
        if let Some(arr) = state.get("projects").and_then(Value::as_array) {
            for p in arr {
                let id = p.get("id").and_then(Value::as_str).unwrap_or("");
                if let Ok(dir) = project_dir(&root, id, Some(p)) {
                    let prefix = p
                        .get("artifactPrefix")
                        .and_then(Value::as_str)
                        .unwrap_or("video");
                    existing.insert(production_key(&root, &dir, prefix, &series_of(p)));
                }
            }
        }

        let fresh: Vec<&FoundProduction> = scan
            .found
            .iter()
            .filter(|c| {
                !existing.contains(&production_key(
                    &root,
                    &root.join(&c.work_dir),
                    &c.prefix,
                    &c.series,
                ))
            })
            .collect();

        let current_len = state
            .get("projects")
            .and_then(Value::as_array)
            .map_or(0, Vec::len);
        if current_len + fresh.len() > 500 {
            return Err(StudioError::new("制作は500件までです"));
        }

        let mut prepared = Vec::new();
        for candidate in fresh {
            let folder = folder_within(&root, &candidate.work_dir, false)?;
            let key = production_key(&root, &folder, &candidate.prefix, &candidate.series);
            if existing.contains(&key) {
                continue;
            }
            let mut stage_map = Map::new();
            for s in STAGES {
                stage_map.insert((*s).to_owned(), json!({ "status": "pending", "note": "" }));
            }
            let id = Uuid::new_v4().to_string();
            let now = now_iso();
            let mut p = json!({
                "id": id,
                "title": candidate.title,
                "theme": "既存の制作物から登録。工程とレビューは未確認です。",
                "updatedAt": now,
                "stages": stage_map,
                "review": { "status": "pending", "note": "" },
                "job": Value::Null,
                "videoType": candidate.video_type,
                "imported": {
                    "at": now,
                    "series": candidate.series,
                    "slug": candidate.slug,
                    "availableArtifacts": candidate.available,
                }
            });
            set_project_folder(&root, &mut p, &candidate.work_dir, &candidate.prefix)?;
            if candidate.series == "mv" {
                p.as_object_mut()
                    .unwrap()
                    .insert("series".to_owned(), Value::String("mv".to_owned()));
            }
            if !candidate.artifact_files.is_empty() {
                p.as_object_mut()
                    .unwrap()
                    .insert("artifactFiles".to_owned(), json!(candidate.artifact_files));
            }
            prepared.push(p);
            existing.insert(key);
        }

        let mut prospective = state.clone();
        prospective
            .get_mut("projects")
            .and_then(Value::as_array_mut)
            .unwrap()
            .extend(prepared.iter().cloned());
        let text = format!("{}\n", serde_json::to_string_pretty(&prospective)?);
        if text.len() > MAX_LIBRARY_BYTES {
            return Err(StudioError::new("制作台帳の1MiB上限を超えています"));
        }

        for p in &prepared {
            let id = p.get("id").and_then(Value::as_str).unwrap();
            let dir = folder_within(&root, &format!(".yukkuri-studio/projects/{id}"), true)?;
            let order = json!({
                "title": p.get("title"),
                "theme": p.get("theme"),
            });
            write_new_file_0600(
                &dir.join("order.json"),
                format!("{}\n", serde_json::to_string_pretty(&order)?).as_bytes(),
            )?;
        }

        let added = prepared.len();
        let arr = state
            .get_mut("projects")
            .and_then(Value::as_array_mut)
            .unwrap();
        arr.extend(prepared);
        let total = arr.len();

        Ok(json!({
            "added": added,
            "existing": scan.found.len().saturating_sub(added),
            "total": total,
            "skipped": scan.skipped,
        }))
    })
}
